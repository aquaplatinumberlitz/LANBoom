use super::*;
use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuditFilter {
    pub actor: Option<String>,
    pub operation: Option<String>,
    pub target_kind: Option<String>,
    pub target_id: Option<String>,
    pub result: Option<String>,
    pub since_utc: Option<i64>,
    pub before_id: Option<i64>,
    pub limit: Option<u8>,
}

#[derive(Debug, Serialize)]
pub struct AuditRow {
    pub id: i64,
    pub request_id: String,
    pub actor: String,
    pub operation: String,
    pub account_id: Option<i64>,
    pub target_kind: Option<String>,
    pub target_id: Option<String>,
    pub reason: String,
    pub at_utc: i64,
    pub result: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AccountSummary {
    pub account_id: i64,
    pub player_id: i64,
    pub wire_id: u32,
    pub login: String,
    pub display_name: String,
    pub disabled: bool,
    pub is_gm: bool,
    pub profile_version: i64,
    pub created_at: i64,
    pub has_active_session: bool,
    pub level: i64,
    pub lucci: i64,
    pub cash: u64,
    pub exp: i64,
}

pub fn utc() -> Result<i64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|time| i64::try_from(time.as_secs()).ok())
        .ok_or(Error::ClockRollback)
}

impl Store {
    /// Audit a local operator query, denial or intent. Do not include secrets
    /// in the fields. Account mutations audit successes in their own transaction.
    pub fn operator_event(
        &mut self,
        admin: &Admin<'_>,
        op: &str,
        target: (&str, &str),
        result: &str,
    ) -> Result<String> {
        admin.validate()?;
        let request = hex(&self.random::<32>()?);
        let now = utc()?;
        self.db.execute(
            "INSERT INTO admin_audit(request_id,actor,operation,reason,at_utc,details,target_kind,target_id,result)
             VALUES(?1,?2,?3,?4,?5,'{}',?6,?7,?8)",
            params![request,admin.actor,op,admin.reason,now,target.0,target.1,result],
        )?;
        Ok(request)
    }
    pub(crate) fn finish_operator_event(&mut self, request: &str, result: &str) -> Result<()> {
        if self.db.execute(
            "UPDATE admin_audit SET result=?1 WHERE request_id=?2 AND result='pending'",
            params![result, request],
        )? != 1
        {
            return Err(Error::Conflict);
        }
        Ok(())
    }
    pub fn operator_audit(&self, f: AuditFilter) -> Result<Vec<AuditRow>> {
        let limit = f.limit.unwrap_or(50);
        if !(1..=100).contains(&limit) {
            return Err(Error::InvalidInput);
        }
        let mut query = self.db.prepare(
            "SELECT id,request_id,actor,operation,account_id,target_kind,target_id,reason,at_utc,result
             FROM admin_audit
             WHERE (?1 IS NULL OR actor=?1) AND (?2 IS NULL OR operation=?2)
               AND (?3 IS NULL OR target_kind=?3) AND (?4 IS NULL OR target_id=?4)
               AND (?5 IS NULL OR result=?5) AND (?6 IS NULL OR at_utc>=?6)
               AND (?7 IS NULL OR id<?7)
             ORDER BY id DESC LIMIT ?8",
        )?;
        Ok(query
            .query_map(
                params![
                    f.actor,
                    f.operation,
                    f.target_kind,
                    f.target_id,
                    f.result,
                    f.since_utc,
                    f.before_id,
                    limit
                ],
                |r| {
                    Ok(AuditRow {
                        id: r.get(0)?,
                        request_id: r.get(1)?,
                        actor: r.get(2)?,
                        operation: r.get(3)?,
                        account_id: r.get(4)?,
                        target_kind: r.get(5)?,
                        target_id: r.get(6)?,
                        reason: r.get(7)?,
                        at_utc: r.get(8)?,
                        result: r.get(9)?,
                    })
                },
            )?
            .collect::<std::result::Result<_, _>>()?)
    }

    pub fn reset_recovery(
        &mut self,
        admin: &Admin<'_>,
        account: i64,
        now: impl Into<Option<i64>>,
    ) -> Result<Zeroizing<String>> {
        admin.validate()?;
        let request = hex(&self.random::<32>()?);
        let code = self.new_recovery_code()?;
        let digest = Sha256::digest(code.as_bytes());
        self.at_admin(now, |tx, now| {
            Self::fence_registered_account(tx, account, now)?;
            tx.execute(
                "INSERT INTO account_recovery VALUES(?1,?2)
                 ON CONFLICT(account_id) DO UPDATE SET digest=excluded.digest",
                params![account, &digest[..]],
            )?;
            Self::audit(tx, &request, admin, "reset_recovery", Some(account), now)
        })?;
        Ok(code)
    }

    pub fn delete_account(
        &mut self,
        admin: &Admin<'_>,
        account: i64,
        now: impl Into<Option<i64>>,
    ) -> Result<()> {
        admin.validate()?;
        let request = hex(&self.random::<32>()?);
        let random = Zeroizing::new(self.random::<32>()?);
        let phc = password_hash(random.as_ref(), &self.random::<16>()?)?;
        self.at_admin(now, |tx, now| {
            Self::fence_registered_account(tx, account, now)?;
            tx.execute(
                "UPDATE accounts SET password_phc=?1 WHERE id=?2",
                params![phc, account],
            )?;
            Self::tombstone(tx, account)?;
            Self::audit(tx, &request, admin, "delete_account", Some(account), now)
        })
    }

    pub(super) fn fence_registered_account(
        tx: &Transaction<'_>,
        account: i64,
        now: i64,
    ) -> Result<()> {
        if tx.execute(
            "UPDATE accounts SET credential_version=credential_version+1
             WHERE id=?1 AND login NOT GLOB '~deleted_*'
               AND NOT EXISTS(SELECT 1 FROM guest_accounts WHERE account_id=?1)",
            [account],
        )? != 1
        {
            return Err(Error::InvalidInput);
        }
        tx.execute(
            "UPDATE sessions SET revoked_at=?1 WHERE account_id=?2 AND revoked_at IS NULL",
            params![now, account],
        )?;
        Ok(())
    }

    pub(super) fn tombstone(tx: &Transaction<'_>, account: i64) -> Result<()> {
        // Keep FK identities for match and audit history; the old login can be
        // registered again with entirely new account/player IDs.
        tx.execute(
            "UPDATE accounts SET login=?1,disabled=1,is_gm=0 WHERE id=?2",
            params![format!("~deleted_{account}"), account],
        )?;
        tx.execute("UPDATE players SET display_name='Deleted',profile_version=profile_version+1 WHERE account_id=?1", [account])?;
        tx.execute("DELETE FROM player_preferences WHERE player_id=(SELECT id FROM players WHERE account_id=?1)", [account])?;
        tx.execute(
            "DELETE FROM account_recovery WHERE account_id=?1",
            [account],
        )?;
        Ok(())
    }

    pub fn set_gm_role(
        &mut self,
        admin: &Admin<'_>,
        account_id: i64,
        is_gm: bool,
        now: impl Into<Option<i64>>,
    ) -> Result<()> {
        admin.validate()?;
        if account_id <= 0 {
            return Err(Error::InvalidInput);
        }
        let request = hex(&self.random::<32>()?);
        self.at_admin(now, |tx, now| {
            if tx.execute(
                "UPDATE accounts SET is_gm=?1
                 WHERE id=?2 AND login NOT GLOB '~deleted_*'
                   AND NOT EXISTS(SELECT 1 FROM guest_accounts WHERE account_id=?2)",
                params![i32::from(is_gm), account_id],
            )? != 1
            {
                return Err(Error::InvalidInput);
            }
            let details = serde_json::json!({"is_gm": is_gm}).to_string();
            tx.execute(
                "INSERT INTO admin_audit(request_id,actor,operation,account_id,reason,at_utc,details,target_kind,target_id)
                 VALUES(?1,?2,'set_gm',?3,?4,?5,?6,'account',CAST(?3 AS TEXT))",
                params![request, admin.actor, account_id, admin.reason, now, details],
            )?;
            Ok(())
        })
    }

    pub fn is_account_gm(&self, account_id: i64) -> Result<bool> {
        if account_id <= 0 {
            return Err(Error::InvalidInput);
        }
        let row: Option<(i64, bool, bool)> = self
            .db
            .query_row(
                "SELECT is_gm, disabled,
                        EXISTS(SELECT 1 FROM guest_accounts WHERE account_id=accounts.id)
                 FROM accounts
                 WHERE id=?1 AND login NOT GLOB '~deleted_*'",
                [account_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((is_gm, disabled, is_guest)) = row else {
            return Err(Error::InvalidInput);
        };
        Ok(is_gm != 0 && !disabled && !is_guest)
    }

    pub fn player_for_account(&self, account_id: i64) -> Result<Player> {
        if account_id <= 0 {
            return Err(Error::InvalidInput);
        }
        Self::player(&self.db, account_id)
    }

    pub fn search_accounts(&self, query: Option<&str>, limit: u8) -> Result<Vec<AccountSummary>> {
        self.search_accounts_at(query, limit, utc()?)
    }

    pub fn search_accounts_at(
        &self,
        query: Option<&str>,
        limit: u8,
        now: i64,
    ) -> Result<Vec<AccountSummary>> {
        if !(1..=50).contains(&limit) || now < 0 {
            return Err(Error::InvalidInput);
        }
        let trimmed = query.map(str::trim).filter(|q| !q.is_empty());
        if let Some(q) = trimmed
            && (q.len() > 64 || q.chars().any(char::is_control))
        {
            return Err(Error::InvalidInput);
        }
        let escape_like = |s: &str| {
            let mut out = String::with_capacity(s.len() + 4);
            out.push('%');
            for ch in s.chars() {
                if matches!(ch, '\\' | '%' | '_') {
                    out.push('\\');
                }
                out.push(ch);
            }
            out.push('%');
            out
        };
        let like_pattern = trimmed.map(escape_like);
        let like_title = trimmed.map(|q| {
            let mut chars = q.chars();
            match chars.next() {
                Some(first) => {
                    let mut s = first.to_uppercase().collect::<String>();
                    s.push_str(chars.as_str());
                    escape_like(&s)
                }
                None => escape_like(q),
            }
        });
        let exact_id = trimmed
            .and_then(|q| q.parse::<i64>().ok())
            .filter(|&id| id > 0);
        let mut stmt = self.db.prepare(
            "SELECT a.id, p.id, p.wire_id, a.login, p.display_name, a.disabled, a.is_gm,
                    p.profile_version, a.created_at,
                    EXISTS(
                        SELECT 1 FROM sessions s
                        JOIN runtime_state r ON r.id = 1
                        WHERE s.account_id = a.id
                          AND s.revoked_at IS NULL
                          AND s.expires_at > ?3
                          AND s.issued_at <= ?3
                          AND s.boot_epoch = r.epoch
                          AND s.credential_version = a.credential_version
                          AND a.disabled = 0
                          AND (s.idle_timeout_seconds IS NULL OR s.last_seen_at > ?3 - s.idle_timeout_seconds)
                    ),
                    coalesce(pp.level, 1),
                    coalesce(pp.lucci, 0),
                    coalesce(pc.cash, 0),
                    coalesce(pp.exp, 0)
             FROM accounts a
             JOIN players p ON p.account_id = a.id
             LEFT JOIN player_profiles pp ON pp.player_id = p.id
             LEFT JOIN player_cash pc ON pc.player_id = p.id
             WHERE a.login NOT GLOB '~deleted_*'
               AND NOT EXISTS(SELECT 1 FROM guest_accounts g WHERE g.account_id = a.id)
               AND (
                   ?1 IS NULL
                   OR (?2 IS NOT NULL AND (a.id = ?2 OR p.id = ?2))
                   OR a.login LIKE ?1 ESCAPE '\\'
                   OR p.display_name LIKE ?1 ESCAPE '\\'
                   OR p.display_name LIKE ?5 ESCAPE '\\'
               )
             ORDER BY a.id ASC
             LIMIT ?4",
        )?;
        stmt.query_map(
            params![like_pattern, exact_id, now, limit, like_title],
            |r| {
                Ok(AccountSummary {
                    account_id: r.get(0)?,
                    player_id: r.get(1)?,
                    wire_id: r.get(2)?,
                    login: r.get(3)?,
                    display_name: r.get(4)?,
                    disabled: r.get::<_, i64>(5)? != 0,
                    is_gm: r.get::<_, i64>(6)? != 0,
                    profile_version: r.get(7)?,
                    created_at: r.get(8)?,
                    has_active_session: r.get(9)?,
                    level: r.get(10)?,
                    lucci: r.get(11)?,
                    cash: u64::try_from(r.get::<_, i64>(12)?.max(0)).unwrap_or(0),
                    exp: r.get(13)?,
                })
            },
        )?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(Error::from)
    }

    pub fn resolve_target_player(&self, target: &str) -> Result<Player> {
        let target = target.trim();
        if target.is_empty() || target.len() > 64 || target.chars().any(char::is_control) {
            return Err(Error::InvalidInput);
        }
        let mut stmt = self.db.prepare(
            "SELECT p.account_id, p.id, p.wire_id, p.display_name, p.profile_version
             FROM players p
             JOIN accounts a ON a.id = p.account_id
             WHERE a.login NOT GLOB '~deleted_*'
               AND p.display_name = ?1 COLLATE NOCASE
             LIMIT 2",
        )?;
        let mut matches = stmt
            .query_map([target], |r| {
                Ok(Player {
                    account_id: r.get(0)?,
                    player_id: r.get(1)?,
                    wire_id: r.get(2)?,
                    display_name: r.get(3)?,
                    profile_version: r.get(4)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if matches.is_empty() && !target.is_ascii() {
            let folded = target.to_lowercase();
            let mut uni_stmt = self.db.prepare(
                "SELECT p.account_id, p.id, p.wire_id, p.display_name, p.profile_version
                 FROM players p
                 JOIN accounts a ON a.id = p.account_id
                 WHERE a.login NOT GLOB '~deleted_*'",
            )?;
            let rows = uni_stmt.query_map([], |r| {
                Ok(Player {
                    account_id: r.get(0)?,
                    player_id: r.get(1)?,
                    wire_id: r.get(2)?,
                    display_name: r.get(3)?,
                    profile_version: r.get(4)?,
                })
            })?;
            for row in rows {
                let player = row?;
                if player.display_name.to_lowercase() == folded {
                    matches.push(player);
                    if matches.len() > 1 {
                        break;
                    }
                }
            }
        }
        if matches.len() == 1 {
            return Ok(matches.remove(0));
        }
        if let Ok(login) = login_name(target)
            && let Some(account_id) = self
                .db
                .query_row(
                    "SELECT id FROM accounts WHERE login=?1 AND login NOT GLOB '~deleted_*'",
                    [login],
                    |r| r.get::<_, i64>(0),
                )
                .optional()?
        {
            return Self::player(&self.db, account_id);
        }
        if matches.len() > 1 {
            return Err(Error::Conflict);
        }
        Err(Error::InvalidCredentials)
    }

    pub fn get_unlock_all_override(&self) -> Result<Option<bool>> {
        let raw: Option<Option<i64>> = self
            .db
            .query_row(
                "SELECT unlock_all_override FROM server_runtime_settings WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        Ok(raw.flatten().map(|v| v != 0))
    }

    pub fn set_unlock_all_override(
        &mut self,
        admin: &Admin<'_>,
        unlock_all: bool,
        now: impl Into<Option<i64>>,
    ) -> Result<bool> {
        admin.validate()?;
        let request = hex(&self.random::<32>()?);
        self.at_admin(now, |tx, now| {
            tx.execute(
                "INSERT INTO server_runtime_settings(id, unlock_all_override, updated_at, updated_by)
                 VALUES (1, ?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET
                   unlock_all_override = excluded.unlock_all_override,
                   updated_at = excluded.updated_at,
                   updated_by = excluded.updated_by",
                params![i64::from(u8::from(unlock_all)), now, admin.actor],
            )?;
            let details = serde_json::json!({"unlock_all": unlock_all}).to_string();
            tx.execute(
                "INSERT INTO admin_audit(request_id,actor,operation,reason,at_utc,details,target_kind,target_id)
                 VALUES(?1,?2,'server_set_unlock_all',?3,?4,?5,'server','unlock_all')",
                params![request, admin.actor, admin.reason, now, details],
            )?;
            Ok(())
        })?;
        Ok(unlock_all)
    }
}
