use kr_service::{
    operations::{F2Command, F2Event, F2Setup},
    room,
};
use kr_wire::kr00967::{
    BulaGroupRecordTail, F2_MODE_ANCHORS, F2_MODE_FAMILIES, F2AnchorSite, F2AnchorStatus,
    RoomTeamSelector, Start121Map,
};
use serde_json::json;
use std::io::ErrorKind;

// Compile the private policy and adapter here so the integration target can
// exercise them without giving diagnostics or policy a new public entry point.
#[allow(dead_code)]
#[path = "../src"]
mod source {
    pub(crate) mod room_modes;
}

#[allow(dead_code)]
#[path = "../src/room_packets.rs"]
mod room_packets;

// The private packet builder needs this type; these tests don't send packets.
#[allow(dead_code)]
struct Reply {
    header: [u8; kr_wire::HEADER_LEN],
    opcode: u32,
    payload: Vec<u8>,
}

use source::room_modes;
use source::room_modes::{
    Config, Policy,
    adapter::{inspect_bula_group_record_tail, lookup_f2_mode_anchor, lookup_f2_mode_family},
};

// Bula00 tail_hex from the KR00967 pack evidence in #810.
fn bula00_tail() -> Vec<u8> {
    let evidence: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../docs/evidence/content/f2-bula-tail-and-mode-wire-re.json"
    ))
    .unwrap();
    let hex = evidence["bula_tail"]["maps"]["Bula00"]["tail_hex"]
        .as_str()
        .unwrap();
    let (pairs, remainder) = hex.as_bytes().as_chunks::<2>();
    assert!(remainder.is_empty());
    pairs
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

#[test]
fn f2_anchor_metadata_is_exact_and_read_only() {
    for anchor in F2_MODE_ANCHORS {
        assert!(std::ptr::eq(
            lookup_f2_mode_anchor(anchor.name).unwrap(),
            anchor
        ));
    }
    let ghost = lookup_f2_mode_anchor("RebirthToGhost").unwrap();
    assert_eq!(ghost.status, F2AnchorStatus::KrStaticConfirmed);
    assert_eq!(
        ghost.site,
        F2AnchorSite::ServerToClientHandler {
            va: 0xE67470,
            opcode: 185,
        }
    );
    for unknown in ["", "rebirthtoghost", "RebirthToGhost ", "185", "Bula"] {
        assert!(lookup_f2_mode_anchor(unknown).is_none(), "{unknown:?}");
    }
}

#[test]
fn baseball_kart_and_bula_remain_unmeasured_for_admission() {
    for row in F2_MODE_FAMILIES {
        assert!(std::ptr::eq(
            lookup_f2_mode_family(row.family).unwrap(),
            row
        ));
    }
    for unknown in ["", "baseball", "Kart ", "Bula00", "RebirthToGhost"] {
        assert!(lookup_f2_mode_family(unknown).is_none(), "{unknown:?}");
    }

    inspect_bula_group_record_tail(&bula00_tail()).unwrap();
    for family in ["Baseball", "Kart", "Bula"] {
        let row = lookup_f2_mode_family(family).unwrap();
        assert_eq!(row.wire_mode, F2AnchorStatus::UnmeasuredPendingWineCapture);
        assert_eq!(
            row.round_objective_wire,
            F2AnchorStatus::UnmeasuredPendingWineCapture
        );
        assert!(row.static_game_type_candidates.is_empty());

        let cfg: Config = serde_json::from_value(json!({
            "candidate_map_family": family,
            "runtime_overrides": {"free": {"game_type_id": 0}}
        }))
        .unwrap();
        assert_eq!(
            Policy::load(&cfg).err().unwrap().to_string(),
            "unknown F2 candidate map family",
            "{family} must not fall back to default"
        );
    }

    // Baseball has a named descriptor, but even a census match cannot start.
    let cfg = serde_json::from_value(json!({
        "create_overrides": {"free": "baseball"},
        "runtime_overrides": {"manner": "baseball"}
    }))
    .unwrap();
    let policy = Policy::load(&cfg).unwrap().unwrap();
    assert_eq!(
        policy.check_start(RoomTeamSelector::Free, &start_map(b"Baseball01", 0), (7, 3)),
        Err("f2_start_dispatch_unmeasured"),
    );
    assert_eq!(
        policy
            .room_mode(RoomTeamSelector::Manner)
            .err()
            .unwrap()
            .to_string(),
        "F2 runtime: UnsupportedMode"
    );
    for name in ["kart", "bula"] {
        for override_kind in ["create_overrides", "runtime_overrides"] {
            assert!(
                serde_json::from_value::<Config>(json!({(override_kind): {"free": name}})).is_err(),
                "{override_kind}: {name}"
            );
        }
    }
}

#[test]
fn bula_inspection_returns_raw_pack_metadata() {
    let raw = bula00_tail();
    let tail = inspect_bula_group_record_tail(&raw).unwrap();
    assert_eq!(tail.groups.len(), 1);
    assert_eq!(tail.groups[0].0, [(14, 12), (0, 12), (0, 0), (14, 0)]);
    assert_eq!(tail.records.len(), 4);
    assert_eq!(tail.records[0].raw_cp949_name, b"OuterSoul\0");
    assert_eq!((tail.records[0].x, tail.records[0].y), (14, 12));
    assert_eq!(tail.records[0].fields, [0, 3, 1]);
    assert_eq!(tail.records[1].raw_cp949_name, b"InnerSoul\0");
    assert!(tail.script.is_empty());
    assert_eq!(tail.encode().unwrap(), raw);
}

#[test]
fn bula_inspection_rejects_bad_framing_and_allocations() {
    let mut raw = bula00_tail();
    type Tail = BulaGroupRecordTail;
    for (offset, cap) in [
        (0, Tail::MAX_GROUPS),
        (4, Tail::MAX_POINTS_PER_GROUP),
        (40, Tail::MAX_RECORDS),
        (44, Tail::MAX_NAME_BYTES),
    ] {
        for number in [-1, (cap + 1) as i32] {
            let mut bad = raw.clone();
            bad[offset..offset + 4].copy_from_slice(&number.to_le_bytes());
            assert_eq!(
                inspect_bula_group_record_tail(&bad).unwrap_err().kind(),
                ErrorKind::InvalidData,
                "offset {offset}, count {number}",
            );
        }
    }
    let mut empty_name = raw.clone();
    empty_name[44..48].fill(0);
    assert_eq!(
        inspect_bula_group_record_tail(&empty_name)
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidData
    );

    for end in 0..raw.len() {
        assert_eq!(
            inspect_bula_group_record_tail(&raw[..end])
                .unwrap_err()
                .kind(),
            ErrorKind::UnexpectedEof,
            "prefix length {end}",
        );
    }
    raw.push(0);
    assert_eq!(
        inspect_bula_group_record_tail(&raw).unwrap_err().kind(),
        ErrorKind::InvalidData
    );

    let mut script_only = vec![0; 8];
    script_only.extend_from_slice(&(Tail::MAX_SCRIPT_BYTES as u32).to_le_bytes());
    script_only.resize(12 + Tail::MAX_SCRIPT_BYTES, 0xa5);
    assert_eq!(
        inspect_bula_group_record_tail(&script_only).unwrap().script,
        script_only[12..]
    );
    script_only.push(0xa5);
    script_only[8..12].copy_from_slice(&(Tail::MAX_SCRIPT_BYTES as u32 + 1).to_le_bytes());
    assert_eq!(
        inspect_bula_group_record_tail(&script_only)
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidData
    );
}

fn start_map(name: &[u8], roomtype: u8) -> Start121Map {
    Start121Map {
        name: name.to_vec(),
        map_code: 7,
        dynamic_index: 3,
        roomtype,
    }
}

#[test]
fn f1_default_has_no_f2_runtime_and_keeps_normal_start_guards() {
    assert!(Policy::load(&Config::default()).unwrap().is_none());
    let cfg = serde_json::from_value(json!({
        "create_overrides": {"free": {"game_type_id": 0}},
        "runtime_overrides": {"free": {"game_type_id": 0}},
    }))
    .unwrap();
    assert!(Policy::load(&cfg).unwrap().is_none());

    let cfg = serde_json::from_value(json!({"extended_rules": {"no_item": true}})).unwrap();
    assert_eq!(
        Policy::load(&cfg).err().unwrap().to_string(),
        "F2 no_item policy is unmeasured"
    );

    let cfg = serde_json::from_value(json!({
        "runtime_overrides": {"manner": "revive"}
    }))
    .unwrap();
    let policy = Policy::load(&cfg).unwrap().unwrap();
    assert!(policy.room_mode(RoomTeamSelector::Free).unwrap().is_none());
    assert!(
        policy
            .room_mode(RoomTeamSelector::Manner)
            .unwrap()
            .is_some()
    );
    assert_eq!(
        policy.check_start(RoomTeamSelector::Free, &start_map(b"Factory07", 0), (7, 3)),
        Ok(())
    );
    assert_eq!(
        policy.check_start(RoomTeamSelector::Free, &start_map(b"Factory07", 1), (7, 3)),
        Err("start_roomtype_unmeasured")
    );
    assert_eq!(
        policy.check_start(RoomTeamSelector::Free, &start_map(b"Factory07", 0), (7, 4)),
        Err("start_map_selection_mismatch")
    );
}

#[test]
fn existing_operator_command_contract_stays_strict() {
    let start = F2Command::Start {
        round: 1,
        setup: F2Setup::Evaluate,
    };
    let value = serde_json::to_value(start).unwrap();
    assert_eq!(
        value,
        json!({"command": "start", "round": 1, "setup": {"mode": "evaluate"}})
    );

    let unknown = json!({
        "command": "apply",
        "round": 1,
        "sequence": 1,
        "event": {"action": "advance_to", "milliseconds": 10, "authority": "client"}
    });
    assert!(serde_json::from_value::<F2Command>(unknown).is_err());

    let event = F2Event::Objective { winner: None };
    let encoded = serde_json::to_value(event).unwrap();
    assert_eq!(encoded, json!({"action": "objective", "winner": null}));
}
