use kr_service::Config;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const RULES: &str = include_str!("../src/room_modes/rules.json");
const CATALOG: &str = include_str!("../../../../docs/evidence/content/f2-mode-catalog.json");
const CENSUS: &str = include_str!("../../../../docs/evidence/content/f2-f3-tile-grid-census.json");

#[test]
fn summary_matches_shipped_rules_catalog_and_terrain_census() {
    let summary = Config::f2_rules_parity_summary().unwrap();
    let rules: Vec<Value> = serde_json::from_str(RULES).unwrap();
    let groups: BTreeSet<_> = rules
        .iter()
        .map(|row| row["group"].as_str().unwrap())
        .collect();
    assert_eq!(rules.len(), 25);
    assert_eq!(groups.len(), rules.len());
    assert_eq!(summary.rule_group_count, groups.len());

    let catalog: Value = serde_json::from_str(CATALOG).unwrap();
    let families: BTreeSet<_> = catalog["families"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["family"].as_str().unwrap())
        .collect();
    assert_eq!(families.len(), 18);
    assert_eq!(summary.catalog_family_count, families.len());

    let census: Value = serde_json::from_str(CENSUS).unwrap();
    let ready: BTreeSet<_> = census["families"]["F2"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["priority"] == "terrain_ready")
        .map(|row| row["family"].as_str().unwrap())
        .collect();
    assert_eq!(summary.terrain_ready_family_count, 15);
    assert_eq!(
        summary
            .terrain_ready_families
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ready.iter().copied().collect::<Vec<_>>()
    );
    assert_eq!(summary.fail_closed_family_count, 3);
    assert_eq!(
        summary
            .fail_closed_families
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        families.difference(&ready).copied().collect::<Vec<_>>()
    );
    assert_eq!(summary, Config::f2_rules_parity_summary().unwrap());
}

#[test]
fn fail_closed_diagnostics_distinguish_a_candidate_rule_from_missing_rules() {
    let summary = Config::f2_rules_parity_summary().unwrap();
    assert_eq!(
        summary
            .fail_closed_families
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["Baseball", "Bula", "Kart"]
    );

    for (family, group, has_descriptor, blocker, reason) in [
        (
            "Baseball",
            "baseball",
            true,
            "f2_start_dispatch_unmeasured",
            "wave/bomb script",
        ),
        ("Bula", "bula", false, "mode_outside_f2", "Soul records"),
        ("Kart", "kart", false, "mode_outside_f2", "tire collisions"),
    ] {
        let diagnostic = summary.fail_closed_diagnostic(family).unwrap();
        assert_eq!(diagnostic.rule_group, group);
        assert_eq!(diagnostic.has_shipped_rule_descriptor, has_descriptor);
        assert_eq!(diagnostic.rule_start_blocker, Some(blocker));
        assert!(diagnostic.reason.contains(reason), "{family}");
    }

    for name in ["baseball", "Kart02", "Clover", "Unknown"] {
        assert!(summary.fail_closed_diagnostic(name).is_none(), "{name}");
    }
}

#[test]
fn shipped_rule_descriptors_preserve_stateful_contracts_and_wave_boundaries() {
    let rules: Vec<Value> = serde_json::from_str(RULES).unwrap();
    let rules: BTreeMap<_, _> = rules
        .iter()
        .map(|row| (row["group"].as_str().unwrap(), row))
        .collect();

    let revive = rules["revive"];
    assert_eq!(revive["win"], "revive_outcome");
    assert_eq!(revive["respawn"], "required");
    assert_eq!(revive["reset"], "round_and_respawn");

    let timebomb = rules["timebomb"];
    assert_eq!(timebomb["win"], "bomb_outcome");
    assert_eq!(timebomb["timer"], "bomb_countdown");
    assert_eq!(timebomb["reset"], "round_and_bomb");

    let leader = rules["leader_capture"];
    assert_eq!(leader["win"], "leader_objective");
    assert_eq!(leader["reset"], "round_and_leader");

    assert_eq!(
        rules["matchmaking"],
        &json!({
            "group": "matchmaking",
            "wave": "F2",
            "win": "not_applicable",
            "tie": "not_applicable",
            "respawn": "not_applicable",
            "timer": "not_applicable",
            "reset": "queue_handoff"
        })
    );
    assert_eq!(rules["popcade"]["wave"], "F3");
    assert_eq!(rules["baseball"]["wave"], "F2?");
}
