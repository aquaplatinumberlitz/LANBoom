//! Local trusted-administrator interface. JSON credentials are stdin-only.
#![forbid(unsafe_code)]
use kr_service::{
    accounts::{self, Admin, Error, ItemGrant, SCHEMA_VERSION, Store},
    admin_ops::{
        self, AdminRequest as Request, Command, F4EraseRecordParams, F4EvaluateTitleParams,
        F4RedeemCouponParams, F4UpgradeItemParams, F6_RUNTIME_ACTOR, F6ClaimEventParams,
        check_f6_claim_history, f2_modes_status, f3_policy_check, f4_coupon_catalog,
        f4_erase_record_in_store, f4_evaluate_title_in_store, f4_policy_check,
        f4_redeem_coupon_in_store, f4_security_kits_status, f4_upgrade_item_in_store,
        f5_policy_check, f6_claim_event_in_store, f6_claim_event_preflight, f7_policy_check,
        load_f3_policy, load_f4_policy, load_f6_policy, load_f7_policy, policy_audit_paths,
        validate_label,
    },
    custom_map_store::{CustomMapStore, CustomMapStoreError},
    f3_pve_policy::PveModeFamily,
    f3_pve_runtime::{DispatchEvidence, F3PveRuntime, MonsterAttack, MonsterSpawn, RuntimeError},
    f6_policy::F6EventPolicy,
    f6_runtime::F6Reward,
    operations::{self, LiveCommand},
};

use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    fs,
    io::{self, Read},
    path::Path,
};
use zeroize::Zeroizing;

fn f6_policy_check(policy_path: Option<&Path>, at_unix_secs: Option<i64>) -> io::Result<Value> {
    let policy = load_f6_policy(policy_path)?;
    let evaluated_at_unix_secs = match at_unix_secs {
        Some(at) => at,
        None => accounts::utc().map_err(|error| io::Error::other(error.to_string()))?,
    };
    let systems = F6EventPolicy::system_names()
        .iter()
        .map(|name| {
            json!({
                "name": name,
                "enabled": policy.is_system_enabled_at(name, evaluated_at_unix_secs),
            })
        })
        .collect::<Vec<_>>();
    let extended_systems = F6EventPolicy::extended_system_names()
        .iter()
        .map(|name| {
            json!({
                "name": name,
                "enabled": policy.is_system_enabled_at(name, evaluated_at_unix_secs),
            })
        })
        .collect::<Vec<_>>();
    let enabled_systems = policy
        .enabled_systems()
        .map(|(name, system)| {
            json!({
                "name": name,
                "start_unix_secs": system.start_utc,
                "end_unix_secs": system.end_utc,
                "active": evaluated_at_unix_secs >= 0
                    && policy.is_system_enabled_at(name, evaluated_at_unix_secs),
                "rate_caps": system.rate_caps,
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({
        "schema": "kre.f6-events-policy.v1",
        "default_enabled": false,
        "excluded_systems": ["PCRoomBenefit"],
        "evaluated_at_unix_secs": evaluated_at_unix_secs,
        "systems": systems,
        "enabled_systems": enabled_systems,
        "extended_systems": extended_systems,
    }))
}

fn f6_events_summary(policy_path: Option<&Path>) -> io::Result<Value> {
    let policy = load_f6_policy(policy_path)?;
    let systems = policy
        .enabled_systems()
        .map(|(name, _)| name)
        .collect::<Vec<_>>();
    let extended_systems = policy
        .enabled_extended_systems()
        .map(|(name, _)| name)
        .collect::<Vec<_>>();
    Ok(json!({
        "schema": "kre.f6-events-policy.v1",
        "enabled": systems.len(),
        "extended": extended_systems.len(),
        "systems": systems,
        "extended_systems": extended_systems,
        "system_names": F6EventPolicy::system_names(),
        "extended_system_names": F6EventPolicy::extended_system_names(),
        "pc_room_benefit_excluded": !F6EventPolicy::system_names()
            .contains(&"PCRoomBenefit"),
    }))
}

const POLICY_AUDIT_USAGE: &str = "usage: kr-admin policy-audit [--f3-policy PATH] [--f4-policy PATH] [--f5-policy PATH] [--f6-policy PATH] [--f7-policy PATH]";
const F4_COUPON_USAGE: &str = "usage: kr-admin f4-redeem-coupon --db PATH --f4-policy PATH [--account LOGIN] [--player-id ID] --coupon-id ID --request-id ID --offer OFFER --issued-to ACCOUNT_ID --issued-at-unix SECS --now-unix SECS --operator NAME --reason TEXT [--shop-catalog PATH]";
const F4_TITLE_USAGE: &str = "usage: kr-admin f4-evaluate-title --db PATH --f4-policy PATH [--account LOGIN] [--player-id ID] --title TITLE --now-unix SECS --operator NAME --reason TEXT";
const F4_ERASE_USAGE: &str = "usage: kr-admin f4-erase-record --db PATH --f4-policy PATH [--account LOGIN] [--player-id ID] --request-id ID --sku SKU --scope level|win_loss --now-unix SECS --operator NAME --reason TEXT";
const F4_UPGRADE_USAGE: &str = "usage: kr-admin f4-upgrade-item --db PATH --f4-policy PATH [--account LOGIN] [--player-id ID] --request-id ID --sku SKU --family item|pet|water_balloon|rpg_gear --level N --roll-bps 0..9999 --now-unix SECS --operator NAME --reason TEXT";
const F6_CLAIM_USAGE: &str = "usage: kr-admin f6-claim-event --db PATH --f6-policy PATH [--account LOGIN] [--player-id ID] --event-id ID --now-unix SECS --operator NAME --reason TEXT [--claim-id ID] (--lucci AMOUNT | --sku-id SKU [--quantity N] [--max-stack N | --duration-seconds SECS])";
const F3_DRY_RUN_USAGE: &str = "usage: kr-admin f3-pve-dry-run --f3-policy PATH --mode FAMILY [--host-player-id ID] [--guest-player-id ID]";
const F7_MAPS_LIST_USAGE: &str =
    "usage: kr-admin f7-custom-maps-list --f7-policy PATH --custom-maps-dir DIR [--owner ID]";
const F2_MODES_STATUS_USAGE: &str = "usage: kr-admin f2-modes-status";
const F4_SECURITY_KITS_STATUS_USAGE: &str =
    "usage: kr-admin f4-security-kits-status [--policy PATH]";
const F6_EVENTS_SUMMARY_USAGE: &str = "usage: kr-admin f6-events-summary [--policy PATH]";

type CliResult<T> = admin_ops::OpsResult<T>;

struct Options<'a>(BTreeMap<&'a str, &'a OsStr>);

impl<'a> Options<'a> {
    fn parse(args: &'a [OsString], allowed: &[&str], usage: &'static str) -> CliResult<Self> {
        let mut options = BTreeMap::new();
        for pair in args.chunks(2) {
            let [flag, value] = pair else {
                return Err(usage.into());
            };
            let flag = flag.to_str().ok_or(usage)?;
            if !allowed.contains(&flag) || options.insert(flag, value.as_os_str()).is_some() {
                return Err(usage.into());
            }
        }
        Ok(Self(options))
    }

    fn path(&'a self, flag: &str) -> Option<&'a Path> {
        self.0.get(flag).map(Path::new)
    }

    fn value<T: std::str::FromStr>(&self, flag: &str) -> CliResult<Option<T>> {
        self.0
            .get(flag)
            .map(|value| {
                value
                    .to_str()
                    .and_then(|value| value.parse().ok())
                    .ok_or_else(|| format!("invalid {flag}").into())
            })
            .transpose()
    }

    fn text(&self, flag: &str) -> CliResult<Option<&'a str>> {
        self.0
            .get(flag)
            .map(|value| {
                value
                    .to_str()
                    .ok_or_else(|| format!("invalid {flag}").into())
            })
            .transpose()
    }
}

struct F4Operator<'a> {
    db: &'a Path,
    policy: &'a Path,
    account: Option<&'a str>,
    player_id: Option<i64>,
    now: i64,
    admin: Admin<'a>,
}

impl<'a> F4Operator<'a> {
    fn parse(options: &'a Options<'a>, usage: &'static str) -> CliResult<Self> {
        let db = options.path("--db").ok_or(usage)?;
        let policy = options.path("--f4-policy").ok_or(usage)?;
        let account = options.text("--account")?;
        let player_id = options.value("--player-id")?;
        if account.is_none() && player_id.is_none() {
            return Err(usage.into());
        }
        if player_id.is_some_and(|id| id <= 0) {
            return Err("invalid --player-id".into());
        }
        let now = options.value("--now-unix")?.ok_or(usage)?;
        if now < 0 {
            return Err("invalid --now-unix".into());
        }
        let admin = Admin {
            actor: options.text("--operator")?.ok_or(usage)?,
            reason: options.text("--reason")?.ok_or(usage)?,
        };
        admin.validate()?;
        Ok(Self {
            db,
            policy,
            account,
            player_id,
            now,
            admin,
        })
    }
}

fn f4_label<'a>(options: &Options<'a>, flag: &str, usage: &'static str) -> CliResult<&'a str> {
    let label = options.text(flag)?.ok_or(usage)?;
    validate_label(label, flag)
}

fn f4_redeem_coupon(args: &[OsString]) -> CliResult<Value> {
    let options = Options::parse(
        args,
        &[
            "--db",
            "--f4-policy",
            "--account",
            "--player-id",
            "--coupon-id",
            "--request-id",
            "--offer",
            "--issued-to",
            "--issued-at-unix",
            "--now-unix",
            "--operator",
            "--reason",
            "--shop-catalog",
        ],
        F4_COUPON_USAGE,
    )?;
    let operator = F4Operator::parse(&options, F4_COUPON_USAGE)?;
    let offer = f4_label(&options, "--offer", F4_COUPON_USAGE)?;
    let nonzero = |flag| match options.value(flag)?.ok_or(F4_COUPON_USAGE)? {
        0 => Err(format!("invalid {flag}").into()),
        value => Ok::<u64, Box<dyn std::error::Error + Send + Sync>>(value),
    };
    let issued_to = nonzero("--issued-to")?;
    let coupon_id = nonzero("--coupon-id")?;
    let request_id = nonzero("--request-id")?;
    let issued_at: u64 = options.value("--issued-at-unix")?.ok_or(F4_COUPON_USAGE)?;
    let now_u64 = u64::try_from(operator.now)?;
    if issued_at > now_u64 {
        return Err("--issued-at-unix must not exceed --now-unix".into());
    }
    let (policy, _) = load_f4_policy(Some(operator.policy))?;
    if !policy.gift_coupons.enabled {
        return Err("F4 gift coupon policy is disabled".into());
    }
    let catalog = f4_coupon_catalog(options.path("--shop-catalog"))?;
    let _instance = operations::lock_database(operator.db)?;
    let mut store = Store::open_existing(operator.db)?;
    f4_redeem_coupon_in_store(
        &mut store,
        &operator.admin,
        &policy,
        &catalog,
        F4RedeemCouponParams {
            account: operator.account,
            player_id: operator.player_id,
            coupon_id,
            request_id,
            offer,
            issued_to,
            issued_at,
            now: operator.now,
        },
    )
}

fn f4_evaluate_title(args: &[OsString]) -> CliResult<Value> {
    let options = Options::parse(
        args,
        &[
            "--db",
            "--f4-policy",
            "--account",
            "--player-id",
            "--title",
            "--now-unix",
            "--operator",
            "--reason",
        ],
        F4_TITLE_USAGE,
    )?;
    let operator = F4Operator::parse(&options, F4_TITLE_USAGE)?;
    let title = f4_label(&options, "--title", F4_TITLE_USAGE)?;
    let (policy, _) = load_f4_policy(Some(operator.policy))?;
    if !policy.titles.enabled {
        return Err("F4 title policy is disabled".into());
    }
    let _instance = operations::lock_database(operator.db)?;
    let mut store = Store::open_existing(operator.db)?;
    f4_evaluate_title_in_store(
        &mut store,
        &operator.admin,
        &policy,
        F4EvaluateTitleParams {
            account: operator.account,
            player_id: operator.player_id,
            title,
            now: operator.now,
        },
    )
}

fn f4_request_id(options: &Options<'_>, usage: &'static str) -> CliResult<u64> {
    match options.value("--request-id")?.ok_or(usage)? {
        0 => Err("invalid --request-id".into()),
        id => Ok(id),
    }
}

fn f4_erase_record(args: &[OsString]) -> CliResult<Value> {
    let options = Options::parse(
        args,
        &[
            "--db",
            "--f4-policy",
            "--account",
            "--player-id",
            "--request-id",
            "--sku",
            "--scope",
            "--now-unix",
            "--operator",
            "--reason",
        ],
        F4_ERASE_USAGE,
    )?;
    let operator = F4Operator::parse(&options, F4_ERASE_USAGE)?;
    let request_id = f4_request_id(&options, F4_ERASE_USAGE)?;
    let sku = f4_label(&options, "--sku", F4_ERASE_USAGE)?;
    let scope = options.text("--scope")?.ok_or(F4_ERASE_USAGE)?;
    if !matches!(scope, "level" | "win_loss") {
        return Err("invalid --scope (expected level or win_loss)".into());
    }
    let (policy, _) = load_f4_policy(Some(operator.policy))?;
    if !policy.record_erasers.enabled {
        return Err("F4 record eraser policy is disabled".into());
    }
    let _instance = operations::lock_database(operator.db)?;
    let mut store = Store::open_existing(operator.db)?;
    f4_erase_record_in_store(
        &mut store,
        &operator.admin,
        &policy,
        F4EraseRecordParams {
            account: operator.account,
            player_id: operator.player_id,
            request_id,
            sku,
            scope,
            now: operator.now,
        },
    )
}

fn f4_upgrade_item(args: &[OsString]) -> CliResult<Value> {
    let options = Options::parse(
        args,
        &[
            "--db",
            "--f4-policy",
            "--account",
            "--player-id",
            "--request-id",
            "--sku",
            "--family",
            "--level",
            "--roll-bps",
            "--now-unix",
            "--operator",
            "--reason",
        ],
        F4_UPGRADE_USAGE,
    )?;
    let operator = F4Operator::parse(&options, F4_UPGRADE_USAGE)?;
    let request_id = f4_request_id(&options, F4_UPGRADE_USAGE)?;
    let sku = f4_label(&options, "--sku", F4_UPGRADE_USAGE)?;
    let family = options.text("--family")?.ok_or(F4_UPGRADE_USAGE)?;
    let level = options.value("--level")?.ok_or(F4_UPGRADE_USAGE)?;
    let roll_bps = options.value("--roll-bps")?.ok_or(F4_UPGRADE_USAGE)?;
    if roll_bps >= kr_service::f4_extended_policy::BASIS_POINTS {
        return Err("invalid --roll-bps (expected 0..9999)".into());
    }
    if !matches!(family, "item" | "pet" | "water_balloon" | "rpg_gear") {
        return Err("invalid --family (expected item, pet, water_balloon or rpg_gear)".into());
    }
    let (policy, _) = load_f4_policy(Some(operator.policy))?;
    if !policy.upgrades.enabled {
        return Err("F4 upgrade policy is disabled".into());
    }
    let _instance = operations::lock_database(operator.db)?;
    let mut store = Store::open_existing(operator.db)?;
    f4_upgrade_item_in_store(
        &mut store,
        &operator.admin,
        &policy,
        F4UpgradeItemParams {
            account: operator.account,
            player_id: operator.player_id,
            request_id,
            sku,
            family,
            level,
            roll_bps,
            now: operator.now,
        },
    )
}

fn parse_pve_family(mode: &str) -> CliResult<PveModeFamily> {
    use PveModeFamily::*;
    Ok(match mode {
        "MonsterS1" | "monster_s1" => MonsterS1,
        "MonsterS2" | "monster_s2" => MonsterS2,
        "Mission" | "mission" => Mission,
        "RPG" | "rpg" => RPG,
        "CAHero" | "ca_hero" => CAHero,
        "HiddenCatch" | "hidden_catch" => HiddenCatch,
        "Bonus" | "bonus" => Bonus,
        "AIBattle" | "ai_battle" => AIBattle,
        "Popcade" | "popcade" => Popcade,
        "SandBox" | "sand_box" => SandBox,
        "IamBoss" | "iam_boss" => IamBoss,
        "Tutorial" | "tutorial" => Tutorial,
        "Antarctic" | "antarctic" => Antarctic,
        "DragonPalace" | "dragon_palace" => DragonPalace,
        "EscapeMaze" | "escape_maze" => EscapeMaze,
        "GolemRun" | "golem_run" => GolemRun,
        "IamWriggle" | "iam_wriggle" => IamWriggle,
        "MineExp" | "mine_exp" => MineExp,
        "Minibot" | "minibot" => Minibot,
        "SavetheEarth" | "save_the_earth" => SavetheEarth,
        _ => return Err("invalid --mode: expected an F3 PvE family".into()),
    })
}

fn check_f3_dry_run(
    check: &str,
    result: Result<(), RuntimeError>,
    expected: Result<(), RuntimeError>,
) -> CliResult<()> {
    if result != expected {
        return Err(format!("F3 dry run {check}: expected {expected:?}, got {result:?}").into());
    }
    Ok(())
}

fn f3_pve_dry_run(args: &[OsString]) -> CliResult<Value> {
    let options = Options::parse(
        args,
        &[
            "--f3-policy",
            "--mode",
            "--host-player-id",
            "--guest-player-id",
        ],
        F3_DRY_RUN_USAGE,
    )?;
    let policy = load_f3_policy(Some(options.path("--f3-policy").ok_or(F3_DRY_RUN_USAGE)?))?;
    if !policy.enabled {
        return Err("F3 PvE policy is disabled".into());
    }
    let family = parse_pve_family(options.text("--mode")?.ok_or(F3_DRY_RUN_USAGE)?)?;
    let host: u32 = options.value("--host-player-id")?.unwrap_or(1);
    let guest: u32 = options.value("--guest-player-id")?.unwrap_or(2);
    if host == 0 || guest == 0 || host == guest {
        return Err("F3 dry run requires distinct, nonzero player IDs".into());
    }

    let missing = DispatchEvidence::missing();
    let mut unmeasured = F3PveRuntime::new(policy, family, missing);
    check_f3_dry_run(
        "unmeasured session start",
        unmeasured.begin_briefing(1, host, 1),
        Err(RuntimeError::WineDispatchEvidenceRequired),
    )?;

    // The positive control uses a synthetic evidence bit in an isolated
    // in-memory session. It supplies no measured evidence to the service.
    let mut fixture = F3PveRuntime::new(
        policy,
        family,
        DispatchEvidence::present(missing.provenance),
    );
    check_f3_dry_run("session start", fixture.begin_briefing(1, host, 1), Ok(()))?;
    check_f3_dry_run(
        "wave start",
        fixture.start_wave(1, &[MonsterSpawn { id: 1, hp: 10 }]),
        Ok(()),
    )?;
    let attack = MonsterAttack {
        actor_id: host,
        round_epoch: 1,
        attack_sequence: 2,
        monster_id: 1,
        damage: 1,
    };
    check_f3_dry_run("host attack", fixture.monster_attack(attack), Ok(()))?;
    check_f3_dry_run(
        "guest attack",
        fixture.monster_attack(MonsterAttack {
            actor_id: guest,
            attack_sequence: 3,
            ..attack
        }),
        Err(RuntimeError::NotHost),
    )?;
    for sequence in [2, 1] {
        check_f3_dry_run(
            "non-increasing attack sequence",
            fixture.monster_attack(MonsterAttack {
                attack_sequence: sequence,
                ..attack
            }),
            Err(RuntimeError::NonIncreasingSequence),
        )?;
    }

    Ok(json!({
        "mode": format!("{family:?}"),
        "host_player_id": host,
        "guest_player_id": guest,
        "checks": {
            "session_start": "accepted",
            "host_attack": "accepted",
            "guest_attack": "not_host",
            "non_monotonic_sequence": "non_increasing_sequence",
            "missing_dispatch_evidence": "wine_dispatch_evidence_required",
        },
        "dispatch": {
            "fixture_evidence": "synthetic",
            "status": "static_candidate_pending_live_wine_capture",
            "jump_table_va": format!("0x{:X}", missing.provenance.jump_table_va),
            "opcode_index_subtrahend": missing.provenance.opcode_index_subtrahend,
        },
    }))
}

fn custom_map_owners(root: &Path) -> Result<Vec<String>, CustomMapStoreError> {
    // CustomMapStore has no global listing. Enumerate owner directories only;
    // map discovery and verification still go through the store.
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut owners = Vec::new();
    for entry in entries {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(CustomMapStoreError::Symlink);
        }
        if !kind.is_dir() {
            return Err(CustomMapStoreError::InvalidPath);
        }
        owners.push(
            entry
                .file_name()
                .into_string()
                .map_err(|_| CustomMapStoreError::InvalidOwnerId)?,
        );
    }
    owners.sort_unstable();
    Ok(owners)
}

fn f7_custom_maps_list(args: &[OsString]) -> CliResult<Value> {
    let options = Options::parse(
        args,
        &["--f7-policy", "--custom-maps-dir", "--owner"],
        F7_MAPS_LIST_USAGE,
    )?;
    let path = options.path("--f7-policy").ok_or(F7_MAPS_LIST_USAGE)?;
    let root = options
        .path("--custom-maps-dir")
        .ok_or(F7_MAPS_LIST_USAGE)?;
    // JSON parser diagnostics can quote values from the policy file.
    let policy =
        load_f7_policy(Some(path)).map_err(|_| "invalid or unreadable f7_custom_map_policy")?;
    if !policy.enabled {
        return Err(CustomMapStoreError::Disabled.into());
    }
    let store = CustomMapStore::new(root, policy)?;
    let owners = match options.text("--owner")? {
        Some(owner) => vec![owner.to_owned()],
        None => custom_map_owners(root)?,
    };
    let mut maps = Vec::new();
    for owner in owners {
        for metadata in store.list_by_owner(&owner)? {
            let record = store
                .get(&owner, &metadata.map_id)?
                .ok_or(CustomMapStoreError::Integrity)?;
            // The normalized format has no display name; use its public ID.
            maps.push(json!({
                "id": record.metadata.map_id,
                "owner": record.metadata.owner_id,
                "name": record.metadata.map_id,
                "bytes": record.payload.len(),
                "sha256": record.metadata.sha256,
            }));
        }
    }
    Ok(json!({ "maps": maps }))
}

fn policy_audit(args: &[OsString]) -> CliResult<Value> {
    let flags = [
        "--f3-policy",
        "--f4-policy",
        "--f5-policy",
        "--f6-policy",
        "--f7-policy",
    ];
    let options = Options::parse(args, &flags, POLICY_AUDIT_USAGE)?;
    let [f3, f4, f5, f6, f7] = flags.map(|flag| options.path(flag));
    policy_audit_paths(f3, f4, f5, f6, f7)
}

fn f6_reward<'a>(options: &Options<'a>) -> CliResult<F6Reward<'a>> {
    let lucci = options.value("--lucci")?;
    let sku_id = options.text("--sku-id")?;
    let quantity = options.value("--quantity")?;
    let max_stack = options.value("--max-stack")?;
    let duration_seconds = options.value("--duration-seconds")?;
    match (lucci, sku_id, quantity, max_stack, duration_seconds) {
        (Some(amount), None, None, None, None) => Ok(F6Reward::Lucci { amount }),
        (None, Some(sku_id), quantity, max_stack, duration_seconds) => Ok(F6Reward::Item {
            sku_id,
            quantity: quantity.unwrap_or(1),
            grant: match (max_stack, duration_seconds) {
                (None, None) => ItemGrant::Permanent,
                (Some(max_stack), None) => ItemGrant::Stackable { max_stack },
                (None, Some(duration_seconds)) => ItemGrant::Timed { duration_seconds },
                _ => return Err(F6_CLAIM_USAGE.into()),
            },
        }),
        _ => Err(F6_CLAIM_USAGE.into()),
    }
}

fn f6_claim_event(args: &[OsString]) -> CliResult<Value> {
    let options = Options::parse(
        args,
        &[
            "--db",
            "--f6-policy",
            "--account",
            "--player-id",
            "--event-id",
            "--now-unix",
            "--operator",
            "--reason",
            "--claim-id",
            "--lucci",
            "--sku-id",
            "--quantity",
            "--max-stack",
            "--duration-seconds",
        ],
        F6_CLAIM_USAGE,
    )?;
    let db = options.path("--db").ok_or(F6_CLAIM_USAGE)?;
    let policy_path = options.path("--f6-policy").ok_or(F6_CLAIM_USAGE)?;
    let event_id = options.text("--event-id")?.ok_or(F6_CLAIM_USAGE)?;
    let now = options.value("--now-unix")?.ok_or(F6_CLAIM_USAGE)?;
    let admin = Admin {
        actor: options.text("--operator")?.ok_or(F6_CLAIM_USAGE)?,
        reason: options.text("--reason")?.ok_or(F6_CLAIM_USAGE)?,
    };
    admin.validate()?;
    if admin.actor == F6_RUNTIME_ACTOR {
        return Err("reserved F6 runtime operator".into());
    }
    let account = options.text("--account")?;
    let player_id = options.value("--player-id")?;
    if account.is_none() && player_id.is_none() {
        return Err(F6_CLAIM_USAGE.into());
    }
    let claim_id = options.text("--claim-id")?;
    let reward = f6_reward(&options)?;
    let policy = load_f6_policy(Some(policy_path))?;
    // Check policy before touching the database; offline CLI acquires `.instance.lock`.
    f6_claim_event_preflight(&policy, &admin, event_id, claim_id, now)?;
    let _ = check_f6_claim_history;
    let _instance = operations::lock_database(db)?;
    let mut store = Store::open_existing(db)?;
    f6_claim_event_in_store(
        &mut store,
        &admin,
        policy,
        F6ClaimEventParams {
            account,
            player_id,
            event_id,
            claim_id,
            reward,
            now,
        },
    )
}

fn manage(database: &Path) -> CliResult<Value> {
    let mut input = Zeroizing::new(Vec::new());
    io::stdin()
        .lock()
        .take(4097)
        .read_to_end(&mut input)
        .map_err(|_| Error::InvalidInput)?;
    if input.len() > 4096 {
        return Err(Error::InvalidInput.into());
    }
    let r: Request = serde_json::from_slice(&input).map_err(|_| Error::InvalidInput)?;
    let admin = Admin {
        actor: &r.actor,
        reason: &r.reason,
    };
    admin.validate()?;
    let cmd = match r.command {
        Command::ListRooms {} => {
            return Ok(operations::live_command(
                database,
                &admin,
                LiveCommand::ListRooms,
            )?);
        }
        Command::CloseRoom { target } => {
            return Ok(operations::live_command(
                database,
                &admin,
                LiveCommand::CloseRoom { target },
            )?);
        }
        Command::F2Runtime { target, command } => {
            return Ok(operations::live_command(
                database,
                &admin,
                LiveCommand::F2Runtime { target, command },
            )?);
        }
        command => command,
    };
    let (op, kind, id, _) = cmd.audit_context();
    let _instance = matches!(cmd, Command::Init {} | Command::BeginInstance {})
        .then(|| operations::lock_database(database))
        .transpose()?;
    let mut s = if matches!(cmd, Command::Init {}) {
        match std::fs::symlink_metadata(database) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Store::open(database)?,
            Ok(_) => {
                if let Ok(mut store) = Store::open_existing(database) {
                    store.operator_event(&admin, op, (kind, &id), "Conflict")?;
                }
                return Err(Error::Conflict.into());
            }
            Err(error) => return Err(error.into()),
        }
    } else {
        Store::open_existing(database)?
    };
    Ok(admin_ops::execute_with_audit(
        &mut s,
        &admin,
        cmd,
        Some(f6_policy_check),
    )?)
}
fn run(args: &[OsString]) -> CliResult<Value> {
    Ok(match args {
        [flag, options @ ..] if flag == "f2-modes-status" => match options {
            [] => f2_modes_status()?,
            _ => return Err(F2_MODES_STATUS_USAGE.into()),
        },
        [flag, options @ ..] if flag == "f4-security-kits-status" => match options {
            [] => f4_security_kits_status(None)?,
            [option, path] if option == "--policy" => {
                f4_security_kits_status(Some(Path::new(path)))?
            }
            _ => return Err(F4_SECURITY_KITS_STATUS_USAGE.into()),
        },
        [flag, options @ ..] if flag == "f6-events-summary" => match options {
            [] => f6_events_summary(None)?,
            [option, path] if option == "--policy" => {
                f6_events_summary(Some(Path::new(path)))?
            }
            _ => return Err(F6_EVENTS_SUMMARY_USAGE.into()),
        },
        [flag, options @ ..] if flag == "f3-policy-check" => match options {
            [] => f3_policy_check(None)?,
            [option, path] if option == "--policy" => f3_policy_check(Some(Path::new(path)))?,
            _ => return Err("usage: kr-admin f3-policy-check [--policy PATH]".into()),
        },
        [flag, options @ ..] if flag == "f4-policy-check" => match options {
            [] => f4_policy_check(None)?,
            [option, path] if option == "--policy" => f4_policy_check(Some(Path::new(path)))?,
            _ => return Err("usage: kr-admin f4-policy-check [--policy PATH]".into()),
        },
        [flag, options @ ..] if flag == "f7-policy-check" => match options {
            [] => f7_policy_check(None)?,
            [option, path] if option == "--policy" => f7_policy_check(Some(Path::new(path)))?,
            _ => return Err("usage: kr-admin f7-policy-check [--policy PATH]".into()),
        },
        [flag, options @ ..] if flag == "f5-policy-check" => match options {
            [] => f5_policy_check(None)?,
            [option, path] if option == "--policy" => f5_policy_check(Some(Path::new(path)))?,
            _ => return Err("usage: kr-admin f5-policy-check [--policy PATH]".into()),
        },
        [flag, options @ ..] if flag == "f4-redeem-coupon" => f4_redeem_coupon(options)?,
        [flag, options @ ..] if flag == "f4-evaluate-title" => f4_evaluate_title(options)?,
        [flag, options @ ..] if flag == "f4-erase-record" => f4_erase_record(options)?,
        [flag, options @ ..] if flag == "f4-upgrade-item" => f4_upgrade_item(options)?,
        [flag, options @ ..] if flag == "f6-claim-event" => f6_claim_event(options)?,
        [flag, options @ ..] if flag == "f3-pve-dry-run" => f3_pve_dry_run(options)?,
        [flag, options @ ..] if flag == "f7-custom-maps-list" => f7_custom_maps_list(options)?,
        [flag, options @ ..] if flag == "policy-audit" => policy_audit(options)?,
        [flag, dir] if flag == "private-dir" => {
            kr_service::platform::provision_private_dir(Path::new(dir))?;
            json!({"ok":true})
        }
        [flag, run] if flag == "health" => kr_service::monitoring::check(Path::new(run))?,
        [flag, source, destination] if flag == "backup" =>
            json!({"schema": accounts::snapshot(Path::new(source), Path::new(destination))?}),
        [flag, snapshot] if flag == "verify-backup" =>
            json!({"schema": accounts::verify_snapshot(Path::new(snapshot))?}),
        [flag, source, destination] if flag == "restore" => {
            let destination = Path::new(destination);
            let _instance = operations::lock_database(destination)?;
            json!({"schema": accounts::restore(Path::new(source), destination)?})
        }
        [flag, db] if flag == "migrate" => {
            let db = Path::new(db);
            let _instance = operations::lock_database(db)?;
            if !std::fs::symlink_metadata(db)?.is_file() {
                return Err(Error::InvalidInput.into());
            }
            Store::open(db)?;
            json!({"schema": SCHEMA_VERSION})
        }
        [database] => manage(Path::new(database))?,
        _ => return Err(format!("usage: kr-admin DATABASE | backup SOURCE DESTINATION | verify-backup SNAPSHOT | restore SNAPSHOT DATABASE | migrate DATABASE | health RUN_DIRECTORY | private-dir DIRECTORY | f3-policy-check [--policy PATH] | f4-policy-check [--policy PATH] | f5-policy-check [--policy PATH] | f7-policy-check [--policy PATH]\n{F2_MODES_STATUS_USAGE}\n{F4_SECURITY_KITS_STATUS_USAGE}\n{F6_EVENTS_SUMMARY_USAGE}\n{F3_DRY_RUN_USAGE}\n{F4_COUPON_USAGE}\n{F4_TITLE_USAGE}\n{F4_ERASE_USAGE}\n{F4_UPGRADE_USAGE}\n{F6_CLAIM_USAGE}\n{F7_MAPS_LIST_USAGE}\n{POLICY_AUDIT_USAGE}").into()),
    })
}
fn main() {
    match run(&std::env::args_os().skip(1).collect::<Vec<_>>()) {
        Ok(value) => println!("{value}"),
        Err(e) => {
            eprintln!("kr-admin: {e}");
            std::process::exit(1);
        }
    }
}
