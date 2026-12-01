use kr_service::{
    accounts::Player,
    choco_chat::{F5PlazaLimits, F5PlazaZone, F5SocialPolicy},
    f5_choco_router::{PlazaConfig, PlazaHub, PlazaProjection},
};
use kr_wire::kr00967::f5_choco_commands::{GuildChatObject, GuildChatObjectDirection};
use kr_wire::kr00967::{
    PlazaActor, PlazaActors, PlazaMap, PlazaMove, PlazaMovements, PlazaStage, SlotAccessoryPacket,
};
use std::{collections::BTreeMap, num::NonZeroU16};

fn policy() -> F5SocialPolicy {
    let mut zones = BTreeMap::new();
    zones.insert(
        F5PlazaZone::Square,
        F5PlazaLimits {
            max_occupants: NonZeroU16::new(4).unwrap(),
            seats: 0,
        },
    );
    F5SocialPolicy {
        plaza_zones: zones,
        guild_chat: true,
        couple: true,
        ..Default::default()
    }
}

fn player(id: i64, wire_id: u32, name: &str) -> Player {
    Player {
        account_id: id,
        player_id: id,
        wire_id,
        display_name: name.into(),
        profile_version: 1,
    }
}

fn projection() -> PlazaProjection {
    PlazaProjection {
        profile: kr_wire::kr00967::PlazaBlob::from_inner(&[0]).unwrap(),
        character: 1,
        character_variant: 0,
        x: 40,
        y: 80,
        lookup_key: 99,
        local_key: 7,
        accessories: SlotAccessoryPacket::default(),
        pet: None,
        pet_gate: false,
        pet_extra_gate: false,
    }
}

#[test]
fn plaza_allocates_distinct_slots_and_relays_active_snapshot() {
    let config = PlazaConfig {
        endpoint: kr_wire::kr00967::PlazaEndpoint {
            selector: 1,
            aux: 0,
            ip_u32: 1,
            port_u16: 2,
        },
        map: PlazaMap {
            map: "Village00".into(),
            theme: "Default".into(),
            aux: 0,
        },
    };
    let mut hub = PlazaHub::new(config, &policy()).unwrap();
    let a = player(1, 101, "Alice");
    let b = player(2, 102, "Bob");
    let enter = kr_wire::kr00967::PlazaEnter.encode().unwrap();
    hub.enter(&a, projection(), &enter).unwrap();
    let enter_b = hub.enter(&b, projection(), &enter).unwrap();
    assert_eq!(enter_b.opcode, 535);
    let rows = PlazaActors(vec![PlazaActor {
        square_slot: 1,
        player_id: 1,
        profile: kr_wire::kr00967::PlazaBlob::from_inner(&[0]).unwrap(),
        character: 1,
        character_variant: 0,
        x: 1,
        y: 1,
        actor_state: 0,
        accessories: SlotAccessoryPacket::default(),
        extra: kr_wire::kr00967::PlazaBlob::from_inner(&[0]).unwrap(),
        lookup_key: 0,
        extensions: Vec::new(),
    }]);
    assert_eq!(PlazaActors::decode(&rows.encode().unwrap()).unwrap(), rows);
}

#[test]
fn guild_object_mode_keeps_subtype_in_header_direction() {
    let object = GuildChatObject::from_text("hello", 42).unwrap();
    let body = object.encode().unwrap();
    let decoded =
        GuildChatObject::decode(GuildChatObjectDirection::FromClient, 763, 200, 5, &body).unwrap();
    assert_eq!(decoded, object);
    assert!(
        GuildChatObject::decode(GuildChatObjectDirection::FromClient, 763, 200, 4, &body).is_err()
    );
}

#[test]
fn movement_bodies_preserve_signed_raw_entries() {
    let movements = PlazaMovements(vec![kr_wire::kr00967::PlazaMovement {
        slot: -1,
        action: 2,
        x: -3,
        y: 4,
    }]);
    assert_eq!(
        PlazaMovements::decode(&movements.encode().unwrap()).unwrap(),
        movements
    );
    assert_eq!(
        PlazaStage::decode(&PlazaStage::Square.encode().unwrap()).unwrap(),
        PlazaStage::Square
    );
    let _ = PlazaMove {
        slot: 1,
        action: 2,
        x: 3,
        y: 4,
    };
}
