//! Company-owned account backend. No KR wire adapter or network authentication.
//! Synchronous: call from an isolated bounded worker, never a Tokio room task.
use crate::platform;
use argon2::{Algorithm, Argon2, Params, PasswordHasher, PasswordVerifier, Version};
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};
use zeroize::Zeroizing;

mod economy;
mod guests;
mod local_login;
mod management;
mod matches;
pub(crate) use management::Management;
mod preferences;
mod snapshots;
pub use snapshots::{restore, snapshot, verify_snapshot};
mod operator;
mod social;
pub use economy::*;
pub use matches::*;
pub use operator::{AccountSummary, AuditFilter, AuditRow, utc};
pub use preferences::CharacterPreference;
pub use social::*;

const MIGRATION: &str = include_str!("../migrations/0001_accounts.sql");
const MIGRATION_IDLE: &str = include_str!("../migrations/0002_session_idle.sql");
const MIGRATION_MATCHES: &str = include_str!("../migrations/0003_match_history.sql");
const MIGRATION_GUESTS: &str = include_str!("../migrations/0004_guest_accounts.sql");
const MIGRATION_RECOVERY: &str = include_str!("../migrations/0005_account_recovery.sql");
const MIGRATION_AUDIT: &str = include_str!("../migrations/0006_operator_audit.sql");
const MIGRATION_ECONOMY: &str =
    include_str!("../migrations/0007_f4_progression_inventory_shop.sql");
const MIGRATION_MATCH_CONSUMPTIONS: &str =
    include_str!("../migrations/0008_f4_match_consumptions.sql");
const MIGRATION_SOCIAL: &str = include_str!("../migrations/0009_f5_social_foundation.sql");
const MIGRATION_GM_ACCOUNTS: &str = include_str!("../migrations/0010_gm_accounts.sql");
const MIGRATION_SOCIAL_COUPLE_GUILD_EXT: &str =
    include_str!("../migrations/0011_social_couple_guild_ext.sql");
const MIGRATION_DEEP_F4_PROFILE_EXT: &str =
    include_str!("../migrations/0012_deep_f4_profile_ext.sql");
const MIGRATION_ADMIN_CASH_VOUCHERS_UNLOCK: &str =
    include_str!("../migrations/0013_admin_cash_vouchers_unlock.sql");
const MIGRATION_F6_DAILY_MISSIONS: &str =
    include_str!("../migrations/0014_f6_daily_missions.sql");
const MIGRATION_F6_DROPTHE_TEM: &str =
    include_str!("../migrations/0015_f6_dropthetem.sql");
const MIGRATION_F6_CAPASS: &str =
    include_str!("../migrations/0016_f6_capass.sql");
const MIGRATION_F6_EXCHANGE_MAGICBOOK: &str =
    include_str!("../migrations/0017_f6_exchange_magicbook.sql");
const MIGRATION_F6_MINIGAMES: &str = include_str!("../migrations/0018_f6_minigames.sql");
const MIGRATION_F6_CCFESTA: &str = include_str!("../migrations/0019_f6_ccfesta.sql");
const SCRIPTS: [&str; 19] = [
    MIGRATION,
    MIGRATION_IDLE,
    MIGRATION_MATCHES,
    MIGRATION_GUESTS,
    MIGRATION_RECOVERY,
    MIGRATION_AUDIT,
    MIGRATION_ECONOMY,
    MIGRATION_MATCH_CONSUMPTIONS,
    MIGRATION_SOCIAL,
    MIGRATION_GM_ACCOUNTS,
    MIGRATION_SOCIAL_COUPLE_GUILD_EXT,
    MIGRATION_DEEP_F4_PROFILE_EXT,
    MIGRATION_ADMIN_CASH_VOUCHERS_UNLOCK,
    MIGRATION_F6_DAILY_MISSIONS,
    MIGRATION_F6_DROPTHE_TEM,
    MIGRATION_F6_CAPASS,
    MIGRATION_F6_EXCHANGE_MAGICBOOK,
    MIGRATION_F6_MINIGAMES,
    MIGRATION_F6_CCFESTA,
];
pub const SCHEMA_VERSION: i32 = SCRIPTS.len() as i32;
const APPLICATION_ID: i32 = 0x4b524143;
const TTL_MAX: i64 = 86_400;
static HASH_WORK: AtomicUsize = AtomicUsize::new(0);
#[cfg(test)]
pub(crate) static TEST_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Redacted errors: SQL/PHC/token/password values never become user diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidInput,
    InvalidCredentials,
    InvalidSession,
    ActiveSession,
    Conflict,
    Busy,
    Storage,
    Schema,
    ClockRollback,
    Entropy,
    InstanceRequired,
    Exhausted,
    /// Redacted: never carries the balance or the price.
    InsufficientFunds,
    /// Redacted: the player has no stack or it has too few units.
    InsufficientQuantity,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for Error {}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        match e.sqlite_error_code() {
            Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked) => {
                Self::Busy
            }
            Some(rusqlite::ErrorCode::ConstraintViolation) => Self::Conflict,
            _ => Self::Storage,
        }
    }
}
pub type Result<T> = std::result::Result<T, Error>;

struct HashPermit;
impl HashPermit {
    fn acquire() -> Result<Self> {
        HASH_WORK
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < 2).then_some(n + 1)
            })
            .map(|_| Self)
            .map_err(|_| Error::Busy)
    }
}
impl Drop for HashPermit {
    fn drop(&mut self) {
        HASH_WORK.fetch_sub(1, Ordering::AcqRel);
    }
}
fn argon() -> Argon2<'static> {
    Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(19_456, 2, 1, Some(32)).expect("fixed valid Argon2id parameters"),
    )
}
fn password_bounds(password: &[u8]) -> Result<()> {
    if !(12..=128).contains(&password.len()) {
        return Err(Error::InvalidInput);
    }
    Ok(())
}
fn verify_password_bounds(password: &[u8]) -> Result<()> {
    if !(6..=128).contains(&password.len()) {
        return Err(Error::InvalidInput);
    }
    Ok(())
}
fn password_hash(password: &[u8], salt: &[u8]) -> Result<String> {
    password_bounds(password)?;
    let _permit = HashPermit::acquire()?;
    argon()
        .hash_password_with_salt(password, salt)
        .map(|s| s.to_string())
        .map_err(|_| Error::Storage)
}
pub(crate) fn password_hash_ingame_6_to_8(password: &[u8], salt: &[u8]) -> Result<String> {
    if !(6..=8).contains(&password.len()) || !password.iter().all(u8::is_ascii_graphic) {
        return Err(Error::InvalidInput);
    }
    let _permit = HashPermit::acquire()?;
    argon()
        .hash_password_with_salt(password, salt)
        .map(|s| s.to_string())
        .map_err(|_| Error::Storage)
}
fn verify(password: &[u8], phc: Option<&str>) -> Result<bool> {
    verify_password_bounds(password)?;
    let _permit = HashPermit::acquire()?;
    let Some(phc) = phc else {
        // Same configured KDF work for unknown principal; this is not a password salt.
        argon()
            .hash_password_with_salt(password, b"KR-dummy-salt-01")
            .map_err(|_| Error::Storage)?;
        return Ok(false);
    };
    // Never let a corrupt/untrusted PHC request unbounded memory/iterations.
    let fields: Vec<_> = phc.split('$').collect();
    if fields.len() != 6
        || fields[..4] != ["", "argon2id", "v=19", "m=19456,t=2,p=1"]
        || fields[4].len() != 22
        || fields[5].len() != 43
    {
        return Err(Error::Schema);
    }
    Ok(argon().verify_password(password, phc).is_ok())
}
fn entropy(out: &mut [u8]) -> Result<()> {
    getrandom::fill(out).map_err(|_| Error::Entropy)
}
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        write!(&mut out, "{b:02x}").expect("String formatting");
    }
    out
}

/// No Debug/Serialize: tokens may be revealed once by the explicit admin CLI.
pub struct Token(Zeroizing<String>);
impl Token {
    pub fn parse(secret: &str) -> Result<Self> {
        if secret.len() != 64
            || !secret
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(Error::InvalidSession);
        }
        Ok(Self(Zeroizing::new(secret.to_owned())))
    }
    pub fn expose_secret(&self) -> &str {
        &self.0
    }
    fn digest(&self) -> Vec<u8> {
        Sha256::digest(self.0.as_bytes()).to_vec()
    }
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Player {
    pub account_id: i64,
    pub player_id: i64,
    pub wire_id: u32,
    pub display_name: String,
    pub profile_version: i64,
}
pub struct Grant {
    pub player: Player,
    pub token: Token,
    pub expires_at: i64,
}
/// Trusted local administrator only; no claim of remote RBAC or client identity.
pub struct Admin<'a> {
    pub actor: &'a str,
    pub reason: &'a str,
}
impl Admin<'_> {
    pub fn validate(&self) -> Result<()> {
        if !(1..=64).contains(&self.actor.len())
            || !(1..=256).contains(&self.reason.len())
            || self
                .actor
                .chars()
                .chain(self.reason.chars())
                .any(char::is_control)
        {
            return Err(Error::InvalidInput);
        }
        Ok(())
    }
}
fn login_name(login: &str) -> Result<String> {
    if !(3..=32).contains(&login.len())
        || !login
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err(Error::InvalidInput);
    }
    Ok(login.to_ascii_lowercase())
}
fn display_name(name: &str) -> Result<()> {
    // Store the original UTF-8. The game adapter encodes at each wire boundary;
    // legacy admission still denies non-ASCII unless explicitly configured.
    kr_wire::kr00967::text949x::encode_name(name)
        .map(|_| ())
        .map_err(|_| Error::InvalidInput)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PetIdentity {
    pub kind: u32,
    pub item: u32,
    pub name: Vec<u8>,
}

pub(crate) type PetCatalog = std::sync::Arc<std::collections::HashMap<String, PetIdentity>>;

pub struct Store {
    pub(crate) pet_catalog: PetCatalog,
    db: Connection,
    random: fn(&mut [u8]) -> Result<()>,
    live_utc: i64,
}
impl Store {
    /// Parent must already be a private directory under a trusted administrator path.
    /// Opening the DB never starts a new instance or invalidates sessions.
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_mode(path, true)
    }
    pub(crate) fn probe_epoch(path: &Path) -> Result<i64> {
        let db = snapshots::read_database(path)?;
        db.busy_timeout(Duration::from_millis(60))?;
        if db.pragma_query_value(None, "user_version", |r| r.get::<_, i32>(0))? != SCHEMA_VERSION
            || db.pragma_query_value(None, "application_id", |r| r.get::<_, i32>(0))?
                != APPLICATION_ID
        {
            return Err(Error::Schema);
        }
        Ok(
            db.query_row("SELECT epoch FROM runtime_state WHERE id=1", [], |row| {
                row.get(0)
            })?,
        )
    }
    /// Live operator commands must never create or migrate a database.
    pub fn open_existing(path: &Path) -> Result<Self> {
        Self::open_mode(path, false)
    }
    fn open_mode(path: &Path, allow_migration: bool) -> Result<Self> {
        snapshots::private_parent(path)?;
        if allow_migration {
            match platform::private_options()
                .write(true)
                .create_new(true)
                .open(path)
            {
                Ok(_) => (),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(_) => return Err(Error::Storage),
            }
        }
        snapshots::check_database_file(path)?;
        let mut db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        db.busy_timeout(Duration::from_millis(250))?;
        db.pragma_update(None, "foreign_keys", true)?;
        db.pragma_update(None, "trusted_schema", false)?;
        if allow_migration {
            Self::migrate(&mut db, path)?;
        } else if db.pragma_query_value(None, "user_version", |r| r.get::<_, i32>(0))?
            != SCHEMA_VERSION
            || db.pragma_query_value(None, "application_id", |r| r.get::<_, i32>(0))?
                != APPLICATION_ID
        {
            return Err(Error::Schema);
        }
        db.pragma_update(None, "synchronous", "FULL")?;
        if allow_migration {
            db.pragma_update(None, "journal_mode", "WAL")?;
            let quick: String = db.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
            let broken_fk = db.prepare("PRAGMA foreign_key_check")?.exists([])?;
            if quick != "ok" || broken_fk {
                return Err(Error::Schema);
            }
        }
        Ok(Self {
            pet_catalog: Default::default(),
            live_utc: 0,
            db,
            random: entropy,
        })
    }
    fn migrate(db: &mut Connection, path: &Path) -> Result<()> {
        let version = db.pragma_query_value(None, "user_version", |r| r.get::<_, i32>(0))?;
        if version == SCHEMA_VERSION {
            Self::validate_schema(db)?;
            return Ok(());
        }
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let app: i32 = tx.pragma_query_value(None, "application_id", |r| r.get(0))?;
        let original: i32 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let fresh = app == 0 && original == 0;
        if fresh {
            let count: i64 = tx.query_row(
                "SELECT count(*) FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'",
                [],
                |r| r.get(0),
            )?;
            if count != 0 {
                return Err(Error::Schema);
            }
            tx.execute_batch(MIGRATION)?;
            tx.execute(
                "INSERT INTO schema_migrations VALUES(1,?1)",
                [hex(&Sha256::digest(MIGRATION.as_bytes()))],
            )?;
            tx.pragma_update(None, "application_id", APPLICATION_ID)?;
            tx.pragma_update(None, "user_version", 1)?;
        }
        let (mut version, expected) = Self::validate_schema(&tx)?;
        if !fresh && version < SCHEMA_VERSION {
            // BEGIN IMMEDIATE excludes writers until both the backup and migration
            // finish. A separate read-only connection sees the committed old DB.
            snapshots::before_migration(path, version)?;
        }
        while version < SCHEMA_VERSION {
            let script = SCRIPTS[version as usize];
            tx.execute_batch(script)?;
            tx.execute(
                "INSERT INTO schema_migrations VALUES(?1,?2)",
                params![version + 1, hex(&Sha256::digest(script.as_bytes()))],
            )?;
            expected.execute_batch(script)?;
            version += 1;
            tx.pragma_update(None, "user_version", version)?;
            if Self::schema(&tx)? != Self::schema(&expected)? {
                return Err(Error::Schema);
            }
        }
        tx.commit()?;
        Ok(())
    }
    fn validate_schema(db: &Connection) -> Result<(i32, Connection)> {
        let app: i32 = db.pragma_query_value(None, "application_id", |r| r.get(0))?;
        let version: i32 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if app != APPLICATION_ID || !(1..=SCHEMA_VERSION).contains(&version) {
            return Err(Error::Schema);
        }
        let migrations: Vec<(i32, String)> = db
            .prepare("SELECT version,sha256 FROM schema_migrations ORDER BY version")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<std::result::Result<_, _>>()?;
        let wanted: Vec<_> = SCRIPTS
            .iter()
            .map(|script| hex(&Sha256::digest(script.as_bytes())))
            .take(version as usize)
            .enumerate()
            .map(|(i, s)| (i as i32 + 1, s))
            .collect();
        if migrations != wanted {
            return Err(Error::Schema);
        }
        // Validate the old live schema BEFORE upgrading, so a migration cannot
        // conceal a pre-existing missing index/foreign trigger/altered constraint.
        let expected = Connection::open_in_memory()?;
        for script in SCRIPTS.iter().take(version as usize) {
            expected.execute_batch(script)?;
        }
        if Self::schema(db)? != Self::schema(&expected)? {
            return Err(Error::Schema);
        }
        let state: (i64, i64, i64) = db.query_row(
            "SELECT epoch,last_utc,next_wire_id FROM runtime_state WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let max_wire: i64 =
            db.query_row("SELECT coalesce(max(wire_id),0) FROM players", [], |r| {
                r.get(0)
            })?;
        if state.0 < 0 || state.1 < 0 || state.2 <= max_wire || state.2 > 4_294_967_296 {
            return Err(Error::Schema);
        }
        if version >= 7 {
            // F4: every profile EXP/Lucci balance must equal its append-only ledger.
            Self::validate_economy(db)?;
        }
        if version >= 13 {
            Self::validate_cash_economy(db)?;
        }
        Ok((version, expected))
    }
    fn schema(db: &Connection) -> Result<Vec<(String, String, String)>> {
        Ok(db.prepare("SELECT type,name,coalesce(sql,'') FROM sqlite_master WHERE name NOT LIKE 'sqlite_%' ORDER BY type,name")?
            .query_map([],|r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?
            .collect::<std::result::Result<_,_>>()?)
    }
    fn clock(tx: &Transaction<'_>, now: i64) -> Result<()> {
        let last: i64 = tx.query_row("SELECT last_utc FROM runtime_state WHERE id=1", [], |r| {
            r.get(0)
        })?;
        if now < 0 || now < last {
            return Err(Error::ClockRollback);
        }
        tx.execute("UPDATE runtime_state SET last_utc=?1 WHERE id=1", [now])?;
        Ok(())
    }
    #[cfg(test)]
    fn observe(&mut self, now: i64) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::clock(&tx, now)?;
        tx.commit()?;
        Ok(())
    }
    fn observe_clock(&mut self, clock: &mut impl FnMut() -> Result<i64>) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::clock(&tx, clock()?)?;
        tx.commit()?;
        Ok(())
    }
    fn at_clock<T>(
        &mut self,
        clock: &mut impl FnMut() -> Result<i64>,
        op: impl FnOnce(&Transaction<'_>, i64) -> Result<T>,
    ) -> Result<T> {
        // Persist observation even on denial. Sample inside each acquired writer
        // transaction: another connection may advance UTC during KDF or lock wait.
        self.observe_clock(clock)?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let now = clock()?;
        Self::clock(&tx, now)?;
        let out = op(&tx, now)?;
        tx.commit()?;
        Ok(out)
    }
    fn at<T>(&mut self, now: i64, op: impl FnOnce(&Transaction<'_>) -> Result<T>) -> Result<T> {
        self.at_clock(&mut || Ok(now), |tx, _| op(tx))
    }
    fn at_admin<T>(
        &mut self,
        now: impl Into<Option<i64>>,
        op: impl FnOnce(&Transaction<'_>, i64) -> Result<T>,
    ) -> Result<T> {
        match now.into() {
            Some(now) => self.at_clock(&mut || Ok(now), op),
            None => self.at_clock(&mut utc, op),
        }
    }
    fn random<const N: usize>(&self) -> Result<[u8; N]> {
        let mut bytes = [0; N];
        (self.random)(&mut bytes)?;
        Ok(bytes)
    }
    fn player_exists(db: &Connection, player: i64) -> Result<i64> {
        db.query_row(
            "SELECT account_id FROM players WHERE id=?1",
            [player],
            |r| r.get(0),
        )
        .optional()?
        .ok_or(Error::InvalidInput)
    }
    fn audit(
        tx: &Transaction<'_>,
        id: &str,
        admin: &Admin<'_>,
        op: &str,
        account: Option<i64>,
        now: i64,
    ) -> Result<()> {
        tx.execute("INSERT INTO admin_audit(request_id,actor,operation,account_id,reason,at_utc,details,target_kind,target_id)
            VALUES(?1,?2,?3,?4,?5,?6,'{}',CASE WHEN ?4 IS NOT NULL THEN 'account' WHEN ?3='begin_instance' THEN 'service' END,
            CASE WHEN ?4 IS NOT NULL THEN CAST(?4 AS TEXT) WHEN ?3='begin_instance' THEN 'instance' END)",
            params![id,admin.actor,op,account,admin.reason,now])?;
        Ok(())
    }
    pub fn begin_instance(&mut self, admin: &Admin<'_>, now: i64) -> Result<i64> {
        admin.validate()?;
        let request = hex(&self.random::<32>()?);
        self.at(now, |tx| {
            let epoch: i64 =
                tx.query_row("SELECT epoch FROM runtime_state WHERE id=1", [], |r| {
                    r.get(0)
                })?;
            let next = epoch.checked_add(1).ok_or(Error::Exhausted)?;
            tx.execute("UPDATE runtime_state SET epoch=?1 WHERE id=1", [next])?;
            tx.execute(
                "UPDATE sessions SET revoked_at=?1 WHERE revoked_at IS NULL",
                [now],
            )?;
            matches::cancel_running(tx, now)?;
            tx.execute(
                "UPDATE admin_audit SET result='interrupted' WHERE result='pending'",
                [],
            )?;
            Self::audit(tx, &request, admin, "begin_instance", None, now)?;
            Ok(next)
        })
    }
    pub fn create_account(
        &mut self,
        admin: &Admin<'_>,
        login: &str,
        name: &str,
        password: &[u8],
        now: impl Into<Option<i64>>,
    ) -> Result<Player> {
        admin.validate()?;
        let login = login_name(login)?;
        if crate::bot_ai::is_reserved_bot_login(&login) && admin.actor != "bot-manager" {
            return Err(Error::InvalidInput);
        }
        display_name(name)?;
        let phc = password_hash(password, &self.random::<16>()?)?;
        let request = hex(&self.random::<32>()?);
        self.at_admin(now, |tx, now| {
            Self::insert_account(tx, &login, name, &phc, admin, &request, now)
        })
    }
    fn insert_account(
        tx: &Transaction<'_>,
        login: &str,
        name: &str,
        phc: &str,
        actor: &Admin<'_>,
        request: &str,
        now: i64,
    ) -> Result<Player> {
        let wire: i64 = tx.query_row(
            "SELECT next_wire_id FROM runtime_state WHERE id=1",
            [],
            |r| r.get(0),
        )?;
        if wire > i64::from(u32::MAX) {
            return Err(Error::Exhausted);
        }
        tx.execute(
            "INSERT INTO accounts(login,password_phc,created_at) VALUES(?1,?2,?3)",
            params![login, phc, now],
        )?;
        let account = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO players(account_id,wire_id,display_name) VALUES(?1,?2,?3)",
            params![account, wire, name],
        )?;
        tx.execute(
            "UPDATE runtime_state SET next_wire_id=next_wire_id+1 WHERE id=1",
            [],
        )?;
        Self::audit(tx, request, actor, "create_account", Some(account), now)?;
        Self::player(tx, account)
    }
    fn player(db: &Connection, account: i64) -> Result<Player> {
        db.query_row("SELECT account_id,id,wire_id,display_name,profile_version FROM players WHERE account_id=?1", [account], |r| Ok(Player {
            account_id:r.get(0)?, player_id:r.get(1)?, wire_id:r.get(2)?, display_name:r.get(3)?, profile_version:r.get(4)?
        })).optional()?.ok_or(Error::InvalidCredentials)
    }
    pub fn lookup(&self, login: &str) -> Result<Player> {
        let login = login_name(login)?;
        let account: i64 = self
            .db
            .query_row("SELECT id FROM accounts WHERE login=?1", [login], |r| {
                r.get(0)
            })
            .optional()?
            .ok_or(Error::InvalidCredentials)?;
        Self::player(&self.db, account)
    }
    pub fn login(&mut self, login: &str, password: &[u8], ttl: i64, now: i64) -> Result<Grant> {
        self.issue_session(login, password, ttl, None, now)
    }
    /// Trusted live login: sample UTC after acquiring each writer transaction,
    /// including publication after password verification. Explicit-time APIs keep
    /// their supplied-time semantics for deterministic callers and policy tests.
    pub fn login_current(&mut self, login: &str, password: &[u8], ttl: i64) -> Result<Grant> {
        self.issue_session_clock(login, password, ttl, None, &mut || {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .and_then(|time| i64::try_from(time.as_secs()).ok())
                .ok_or(Error::ClockRollback)
        })
    }
    /// Company backend policy, opt-in for new sessions. Existing schema1 sessions
    /// retain absolute TTL after migration; only successful own-player auth renews.
    pub fn login_with_idle(
        &mut self,
        login: &str,
        password: &[u8],
        ttl: i64,
        idle: i64,
        now: i64,
    ) -> Result<Grant> {
        if !(1..=TTL_MAX).contains(&idle) {
            return Err(Error::InvalidInput);
        }
        self.issue_session(login, password, ttl, Some(idle), now)
    }
    pub(crate) fn login_with_idle_current(
        &mut self,
        login: &str,
        password: &[u8],
        ttl: i64,
        idle: i64,
    ) -> Result<Grant> {
        if !(1..=TTL_MAX).contains(&idle) {
            return Err(Error::InvalidInput);
        }
        self.issue_session_clock(login, password, ttl, Some(idle), &mut || {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .and_then(|time| i64::try_from(time.as_secs()).ok())
                .ok_or(Error::ClockRollback)
        })
    }
    fn issue_session(
        &mut self,
        login: &str,
        password: &[u8],
        ttl: i64,
        idle: Option<i64>,
        now: i64,
    ) -> Result<Grant> {
        self.issue_session_clock(login, password, ttl, idle, &mut || Ok(now))
    }
    fn issue_session_clock(
        &mut self,
        login: &str,
        password: &[u8],
        ttl: i64,
        idle: Option<i64>,
        clock: &mut impl FnMut() -> Result<i64>,
    ) -> Result<Grant> {
        let login = login_name(login)?;
        if !(1..=TTL_MAX).contains(&ttl) {
            return Err(Error::InvalidInput);
        }
        self.observe_clock(clock)?;
        let row: Option<(i64, String, i64, bool)> = self
            .db
            .query_row(
                "SELECT id,password_phc,credential_version,disabled FROM accounts WHERE login=?1 AND NOT EXISTS(SELECT 1 FROM guest_accounts WHERE account_id=accounts.id)",
                [&login],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let valid = verify(password, row.as_ref().map(|r| r.1.as_str()))?;
        let Some((account, phc, version, disabled)) = row else {
            return Err(Error::InvalidCredentials);
        };
        if !valid || disabled {
            return Err(Error::InvalidCredentials);
        }
        self.issue(account, phc, version, ttl, idle, clock)
    }
    fn issue(
        &mut self,
        account: i64,
        phc: String,
        version: i64,
        ttl: i64,
        idle: Option<i64>,
        clock: &mut impl FnMut() -> Result<i64>,
    ) -> Result<Grant> {
        let raw = Zeroizing::new(self.random::<32>()?);
        let token = Token(Zeroizing::new(hex(raw.as_ref())));
        let digest = token.digest();
        self.at_clock(clock, |tx, now| {
            let expires = now.checked_add(ttl).ok_or(Error::InvalidInput)?;
            let epoch: i64 = tx.query_row("SELECT epoch FROM runtime_state WHERE id=1", [], |r| r.get(0))?;
            if epoch==0 { return Err(Error::InstanceRequired); }
            // Verification happened outside the write transaction. Reset/ban must
            // win over an in-flight hash; never publish a session for old credentials.
            let current: (String,i64,bool) = tx.query_row("SELECT password_phc,credential_version,disabled FROM accounts WHERE id=?1", [account], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
            if current!=(phc,version,false) { return Err(Error::InvalidCredentials); }
            tx.execute("UPDATE sessions SET revoked_at=?1 WHERE revoked_at IS NULL AND (expires_at<=?1 OR (idle_timeout_seconds IS NOT NULL AND last_seen_at<=?1-idle_timeout_seconds))", [now])?;
            if tx.query_row("SELECT count(*) FROM sessions WHERE account_id=?1 AND revoked_at IS NULL", [account], |r| r.get::<_,i64>(0))? != 0 { return Err(Error::ActiveSession); }
            tx.execute("INSERT INTO sessions(account_id,token_hash,boot_epoch,credential_version,issued_at,expires_at,idle_timeout_seconds,last_seen_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)", params![account,digest,epoch,version,now,expires,idle,idle.map(|_|now)])?;
            Ok(Grant {player:Self::player(tx,account)?,token,expires_at:expires})
        })
    }
    pub fn authorize(&mut self, token: &Token, expected_player: i64, now: i64) -> Result<Player> {
        self.check_session(token, expected_player, now, true)
    }
    /// Check revocation/expiry without converting a server timer into player activity.
    pub fn inspect_session(
        &mut self,
        token: &Token,
        expected_player: i64,
        now: i64,
    ) -> Result<Player> {
        self.check_session(token, expected_player, now, false)
    }
    /// Live service lane: read the current WAL snapshot without taking the
    /// login/admin writer lock. Revocation, epoch, credentials, expiry, profile
    /// and idle validity still come from SQLite on every check; no cached grant.
    /// Optional idle/watermark writes are best effort only while a writer is busy.
    pub(crate) fn inspect_live(
        &mut self,
        token: &Token,
        expected_player: i64,
        now: i64,
        activity: bool,
    ) -> Result<Player> {
        self.inspect_live_clock(token, expected_player, activity, &mut || Ok(now))
    }

    pub(crate) fn inspect_live_current(
        &mut self,
        token: &Token,
        expected_player: i64,
        activity: bool,
    ) -> Result<Player> {
        self.inspect_live_clock(token, expected_player, activity, &mut || {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .and_then(|time| i64::try_from(time.as_secs()).ok())
                .ok_or(Error::ClockRollback)
        })
    }

    fn inspect_live_clock(
        &mut self,
        token: &Token,
        expected_player: i64,
        activity: bool,
        clock: &mut impl FnMut() -> Result<i64>,
    ) -> Result<Player> {
        self.db.busy_timeout(Duration::ZERO)?;
        let digest = token.digest();
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Deferred)?;
        let last: i64 = tx.query_row("SELECT last_utc FROM runtime_state WHERE id=1", [], |r| {
            r.get(0)
        })?;
        // Sample after the SELECT establishes the read snapshot; an independent
        // worker may have just committed a newer UTC while we were queued.
        let now = clock()?;
        if now < 0 || now < last || now < self.live_utc {
            return Err(Error::ClockRollback);
        }
        // Denials also advance the in-process watermark: a later clock rollback
        // cannot make an already observed expired session valid in this lane.
        self.live_utc = now;
        let account:Option<i64>=tx.query_row("SELECT a.id FROM sessions s JOIN accounts a ON a.id=s.account_id JOIN runtime_state r ON r.id=1 JOIN players p ON p.account_id=a.id WHERE s.token_hash=?1 AND p.id=?2 AND s.revoked_at IS NULL AND s.expires_at>?3 AND s.issued_at<=?3 AND s.boot_epoch=r.epoch AND s.credential_version=a.credential_version AND a.disabled=0 AND (s.idle_timeout_seconds IS NULL OR s.last_seen_at>?3-s.idle_timeout_seconds)",params![digest,expected_player,now],|r|r.get(0)).optional()?;
        let player = Self::player(&tx, account.ok_or(Error::InvalidSession)?)?;
        tx.commit()?;
        // Never wait behind an administrative/KDF writer. Session expiry remains
        // effective if an enabled idle deadline elapses during a prolonged lock.
        let update = (|| -> Result<()> {
            let tx = self
                .db
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            // The writer snapshot is separate: using the read timestamp here
            // can reject a healthy connection at a clock tick across DB lanes.
            let now = clock()?;
            if now < self.live_utc {
                return Err(Error::ClockRollback);
            }
            Self::clock(&tx, now)?;
            self.live_utc = now;
            let account = Self::session_account(&tx, &digest, expected_player, now)?;
            let current = Self::player(&tx, account)?;
            if current != player {
                return Err(Error::InvalidSession);
            }
            if activity {
                tx.execute("UPDATE sessions SET last_seen_at=?1 WHERE token_hash=?2 AND account_id=?3 AND idle_timeout_seconds IS NOT NULL AND revoked_at IS NULL AND expires_at>?1 AND last_seen_at<=?1",params![now,digest,player.account_id])?;
            }
            tx.commit()?;
            Ok(())
        })();
        match update {
            Ok(()) | Err(Error::Busy) => Ok(player),
            Err(error) => Err(error),
        }
    }
    /// Inspect a launcher session without touching its idle or clock state.
    /// Return absolute UTC deadlines for the derived in-memory capabilities.
    pub(crate) fn session_deadlines(
        &self,
        token: &Token,
        player: i64,
    ) -> Result<(i64, Option<i64>)> {
        let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Deferred)?;
        let last: i64 = tx.query_row("SELECT last_utc FROM runtime_state WHERE id=1", [], |r| {
            r.get(0)
        })?;
        let now = utc()?;
        if now < last {
            return Err(Error::ClockRollback);
        }
        let digest = token.digest();
        Self::session_account(&tx, &digest, player, now)?;
        let deadlines = tx.query_row(
            "SELECT expires_at,last_seen_at+idle_timeout_seconds FROM sessions WHERE token_hash=?1",
            [digest],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        tx.commit()?;
        Ok(deadlines)
    }
    fn session_account(
        db: &Connection,
        digest: &[u8],
        expected_player: i64,
        now: i64,
    ) -> Result<i64> {
        db.query_row("SELECT a.id FROM sessions s JOIN accounts a ON a.id=s.account_id JOIN runtime_state r ON r.id=1 JOIN players p ON p.account_id=a.id WHERE s.token_hash=?1 AND p.id=?2 AND s.revoked_at IS NULL AND s.expires_at>?3 AND s.issued_at<=?3 AND s.boot_epoch=r.epoch AND s.credential_version=a.credential_version AND a.disabled=0 AND (s.idle_timeout_seconds IS NULL OR s.last_seen_at>?3-s.idle_timeout_seconds)", params![digest,expected_player,now], |row|row.get(0)).optional()?.ok_or(Error::InvalidSession)
    }
    fn check_session(
        &mut self,
        token: &Token,
        expected_player: i64,
        now: i64,
        renew_idle: bool,
    ) -> Result<Player> {
        let digest = token.digest();
        self.at(now, |tx| {
            let account = Self::session_account(tx, &digest, expected_player, now)?;
            if renew_idle {
                tx.execute("UPDATE sessions SET last_seen_at=?1 WHERE token_hash=?2 AND account_id=?3 AND idle_timeout_seconds IS NOT NULL",params![now,digest,account])?;
            }
            Self::player(tx,account)
        })
    }
    /// Worker-only compensation for a committed login result never accepted by
    /// its caller. Revoke only that token, never a newer session of the account.
    pub(crate) fn release_undelivered(&mut self, grant: &Grant, now: i64) -> Result<()> {
        if now < 0 {
            return Err(Error::ClockRollback);
        }
        let request = hex(&self.random::<32>()?);
        let digest = grant.token.digest();
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let last: i64 = tx.query_row("SELECT last_utc FROM runtime_state WHERE id=1", [], |r| {
            r.get(0)
        })?;
        // Another DB connection may have observed a later UTC during KDF/result
        // handoff. Compensation must not turn the durable watermark backwards.
        let now = now.max(last);
        Self::clock(&tx, now)?;
        let changed = tx.execute("UPDATE sessions SET revoked_at=?1 WHERE token_hash=?2 AND account_id=?3 AND revoked_at IS NULL", params![now,digest,grant.player.account_id])?;
        if changed != 0 {
            Self::audit(
                &tx,
                &request,
                &Admin {
                    actor: "account-worker",
                    reason: "login result not accepted by caller",
                },
                "abandoned_login",
                Some(grant.player.account_id),
                now,
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    /// First-party launcher logout. Authorize and revoke only this exact token
    /// in one transaction; an old request can never revoke a newer session.
    pub fn logout(&mut self, token: &Token, expected_player: i64, now: i64) -> Result<()> {
        let digest = token.digest();
        let request = hex(&self.random::<32>()?);
        self.at(now, |tx| {
            let account = Self::session_account(tx, &digest, expected_player, now)?;
            tx.execute("UPDATE sessions SET revoked_at=?1 WHERE token_hash=?2 AND account_id=?3 AND revoked_at IS NULL",
                params![now, digest, account])?;
            Self::audit(tx, &request, &Admin {
                actor: "session-owner", reason: "first-party launcher logout",
            }, "logout", Some(account), now)
        })
    }
    /// Administrative revocation; not a client logout wire/API claim.
    pub fn revoke(
        &mut self,
        admin: &Admin<'_>,
        account: i64,
        now: impl Into<Option<i64>>,
    ) -> Result<()> {
        admin.validate()?;
        let request = hex(&self.random::<32>()?);
        self.at_admin(now, |tx, now| {
            Self::player(tx, account)?;
            tx.execute(
                "UPDATE sessions SET revoked_at=?1 WHERE account_id=?2 AND revoked_at IS NULL",
                params![now, account],
            )?;
            Self::audit(tx, &request, admin, "revoke", Some(account), now)
        })
    }
    pub fn set_disabled(
        &mut self,
        admin: &Admin<'_>,
        account: i64,
        disabled: bool,
        now: impl Into<Option<i64>>,
    ) -> Result<()> {
        admin.validate()?;
        let request = hex(&self.random::<32>()?);
        self.at_admin(now, |tx, now| {
            if tx.execute(
                "UPDATE accounts SET disabled=?1 WHERE id=?2 AND login NOT GLOB '~deleted_*'",
                params![disabled, account],
            )? != 1
            {
                return Err(Error::InvalidInput);
            }
            if disabled {
                tx.execute(
                    "UPDATE sessions SET revoked_at=?1 WHERE account_id=?2 AND revoked_at IS NULL",
                    params![now, account],
                )?;
            }
            Self::audit(
                tx,
                &request,
                admin,
                if disabled { "disable" } else { "enable" },
                Some(account),
                now,
            )
        })
    }
    pub fn rename_player(
        &mut self,
        admin: &Admin<'_>,
        account: i64,
        name: &str,
        expected_version: i64,
        now: impl Into<Option<i64>>,
    ) -> Result<Player> {
        admin.validate()?;
        display_name(name)?;
        let request = hex(&self.random::<32>()?);
        self.at_admin(now, |tx, now| {
            if tx.execute("UPDATE players SET display_name=?1,profile_version=profile_version+1 WHERE account_id=?2 AND profile_version=?3 AND EXISTS(SELECT 1 FROM accounts WHERE id=?2 AND login NOT GLOB '~deleted_*')", params![name,account,expected_version])?!=1 { return Err(Error::Conflict); }
            Self::audit(tx,&request,admin,"rename_player",Some(account),now)?;
            Self::player(tx,account)
        })
    }
    pub fn reset_password(
        &mut self,
        admin: &Admin<'_>,
        account: i64,
        password: &[u8],
        now: impl Into<Option<i64>>,
    ) -> Result<()> {
        admin.validate()?;
        let phc = password_hash(password, &self.random::<16>()?)?;
        let request = hex(&self.random::<32>()?);
        self.at_admin(now, |tx, now| {
            if tx.execute(
                "UPDATE accounts SET password_phc=?1,credential_version=credential_version+1
                 WHERE id=?2 AND login NOT GLOB '~deleted_*'",
                params![phc, account],
            )? != 1
            {
                return Err(Error::InvalidInput);
            }
            tx.execute(
                "UPDATE sessions SET revoked_at=?1 WHERE account_id=?2 AND revoked_at IS NULL",
                params![now, account],
            )?;
            tx.execute(
                "DELETE FROM account_recovery WHERE account_id=?1",
                [account],
            )?;
            Self::audit(tx, &request, admin, "reset_password", Some(account), now)
        })
    }
}

#[cfg(test)]
mod tests;
