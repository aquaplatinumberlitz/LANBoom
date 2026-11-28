use kr_service::f6_policy::{F6EventPolicy, F6QuotaTracker, QuotaRejection};
use serde_json::{Value, json};

const DISABLED_PROFILE: &str = include_str!("../../../../server/profiles/f6-events-disabled.json");
const START_UTC: i64 = 1_798_761_600;

fn disabled_profile() -> Value {
    serde_json::from_str(DISABLED_PROFILE).unwrap()
}

fn with_extended_systems(mut profile: Value) -> Value {
    profile["extended_systems"] = Value::Object(
        F6EventPolicy::extended_system_names()
            .iter()
            .map(|&name| {
                (
                    name.to_owned(),
                    json!({
                        "enabled": false,
                        "start_utc": null,
                        "end_utc": null,
                        "rate_caps": {"per_account_per_hour": 0, "global_per_minute": 0},
                        "max_grants_per_day": 0,
                        "max_grants_per_season": 0
                    }),
                )
            })
            .collect(),
    );
    profile
}

fn core_opt_in() -> Value {
    json!({
        "enabled": true,
        "start_utc": "2027-01-01T00:00:00Z",
        "end_utc": "2027-01-02T00:00:00Z",
        "rate_caps": {"per_account_per_hour": 60, "global_per_minute": 600}
    })
}

fn extended_opt_in() -> Value {
    let mut system = core_opt_in();
    system["season_key"] = json!("audit-2027");
    system["max_grants_per_day"] = json!(1440);
    system["max_grants_per_season"] = json!(1_000_000);
    system
}

fn load(profile: &Value) -> F6EventPolicy {
    F6EventPolicy::from_json_str(&profile.to_string()).unwrap()
}

#[test]
fn default_summary_is_fail_closed() {
    let summary = F6EventPolicy::disabled_default().audit_summary();
    assert_eq!(summary.total_core_systems, 19);
    assert_eq!(summary.total_extended_systems, 25);
    assert_eq!(summary.enabled_core_count, 0);
    assert_eq!(summary.enabled_extended_count, 0);
    assert!(summary.enabled_core_names.is_empty());
    assert!(summary.enabled_extended_names.is_empty());
    assert!(summary.pc_room_benefit_excluded);
    assert!(summary.config_sane);
    assert_eq!(load(&disabled_profile()).audit_summary(), summary);
}

#[test]
fn core_only_summary_counts_opt_ins_even_outside_their_schedules() {
    let mut profile = disabled_profile();
    profile["systems"]["Pet"] = core_opt_in();
    profile["systems"]["Câu cá"] = core_opt_in();
    let policy = load(&profile);
    assert!(!policy.is_system_enabled_at("Pet", START_UTC - 1));

    let summary = policy.audit_summary();
    assert_eq!(summary.enabled_core_count, 2);
    assert_eq!(summary.enabled_core_names, ["Câu cá", "Pet"]);
    assert_eq!(summary.enabled_extended_count, 0);
    assert!(summary.enabled_extended_names.is_empty());
    assert!(summary.config_sane);
}

#[test]
fn extended_opt_ins_keep_specification_order_and_separate_counts() {
    let mut profile = with_extended_systems(disabled_profile());
    profile["extended_systems"]["attendance"] = extended_opt_in();
    profile["extended_systems"]["pet-care"] = extended_opt_in();

    let summary = load(&profile).audit_summary();
    assert_eq!(summary.enabled_core_count, 0);
    assert!(summary.enabled_core_names.is_empty());
    assert_eq!(summary.enabled_extended_count, 2);
    assert_eq!(summary.enabled_extended_names, ["pet-care", "attendance"]);
    assert!(summary.config_sane);

    profile["systems"]["Pet"] = core_opt_in();
    let summary = load(&profile).audit_summary();
    assert_eq!(summary.enabled_core_count, 1);
    assert_eq!(summary.enabled_core_names, ["Pet"]);
    assert_eq!(summary.enabled_extended_count, 2);
    assert_eq!(summary.enabled_extended_names, ["pet-care", "attendance"]);
    assert!(summary.config_sane);
}

#[test]
fn pc_room_benefit_stays_excluded_with_other_systems_enabled() {
    let mut profile = with_extended_systems(disabled_profile());
    profile["systems"]["Pet"] = core_opt_in();
    profile["extended_systems"]["pet-care"] = extended_opt_in();
    let policy = load(&profile);
    assert!(policy.audit_summary().pc_room_benefit_excluded);
    let mut tracker = F6QuotaTracker::default();
    for name in ["PCRoomBenefit", "pcroombenefit"] {
        assert!(!policy.is_system_enabled_at(name, START_UTC));
        assert_eq!(
            policy.check_operation(&mut tracker, name, 1, START_UTC),
            Err(QuotaRejection::ExcludedSystem)
        );
        for (section, entry) in [
            ("systems", core_opt_in()),
            ("extended_systems", extended_opt_in()),
        ] {
            let mut invalid = profile.clone();
            invalid[section][name] = entry;
            let error = F6EventPolicy::from_json_str(&invalid.to_string()).unwrap_err();
            assert!(error.to_string().contains("PCRoomBenefit is excluded"));
        }
        let mut invalid = profile.clone();
        invalid["extended_systems"]["pet-care"]["season_key"] = json!(name);
        let error = F6EventPolicy::from_json_str(&invalid.to_string()).unwrap_err();
        assert!(error.to_string().contains("PCRoomBenefit is excluded"));
    }
}

#[test]
fn summary_serializes_only_audit_fields() {
    let mut profile = with_extended_systems(disabled_profile());
    profile["systems"]["Câu cá"] = core_opt_in();
    profile["extended_systems"]["attendance"] = extended_opt_in();
    let summary = load(&profile).audit_summary();

    assert_eq!(
        serde_json::to_value(summary).unwrap(),
        json!({
            "total_core_systems": 19,
            "total_extended_systems": 25,
            "enabled_core_count": 1,
            "enabled_extended_count": 1,
            "enabled_core_names": ["Câu cá"],
            "enabled_extended_names": ["attendance"],
            "pc_room_benefit_excluded": true,
            "config_sane": true
        })
    );
}
