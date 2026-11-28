use kr_service::choco_chat::{
    ChocoChatError, F5ChocoAnchorSummary, F5NoteRecord, f5_choco_anchor_provenance,
    f5_choco_anchor_summary,
};
use kr_service::choco_chat::{
    F5CoupleRuntime, F5Message, F5NoteInbox, F5PlazaLimits, F5PlazaRuntime, F5PlazaZone,
    F5SocialError, F5SocialPolicy, F5SocialRuntimeSnapshot,
};
use kr_wire::kr00967::{F5AnchorSite, F5Direction, F5SocialGroup, F5WireContract};
use serde_json::Value;
use std::{collections::BTreeMap, num::NonZeroU16};

fn plaza_policy() -> F5SocialPolicy {
    let mut plaza_zones = BTreeMap::new();
    for zone in [
        F5PlazaZone::LobbySquare,
        F5PlazaZone::LobbyCaffe,
        F5PlazaZone::LobbyClothing,
        F5PlazaZone::LobbyJewelry,
        F5PlazaZone::LobbyPet,
        F5PlazaZone::Square,
    ] {
        plaza_zones.insert(
            zone,
            F5PlazaLimits {
                max_occupants: NonZeroU16::new(2).expect("constant is non-zero"),
                seats: if zone == F5PlazaZone::LobbyCaffe {
                    1
                } else {
                    0
                },
            },
        );
    }
    F5SocialPolicy {
        note_inbox_cap: NonZeroU16::new(2),
        couple: true,
        plaza_zones,
        ..Default::default()
    }
}

#[test]
fn disabled_defaults_fail_closed() {
    let policy = F5SocialPolicy::default();
    assert_eq!(F5NoteInbox::new(&policy, 7), Err(F5SocialError::Disabled));
    assert_eq!(
        F5CoupleRuntime::new(&policy).pair(1, 2),
        Err(F5SocialError::Disabled)
    );
    assert_eq!(
        F5PlazaRuntime::new(&policy).occupants(F5PlazaZone::LobbySquare),
        Err(F5SocialError::Disabled)
    );
}

#[test]
fn inbox_bounds_and_read_delete() {
    let policy = plaza_policy();
    let mut inbox = F5NoteInbox::new(&policy, 2).unwrap();
    assert_eq!(inbox.enqueue(&policy, 1, F5Message::Utf8("hello")), Ok(5));
    assert_eq!(inbox.enqueue(&policy, 1, F5Message::Utf8("again")), Ok(5));
    assert_eq!(
        inbox.enqueue(&policy, 1, F5Message::Utf8("full")),
        Err(F5SocialError::InboxFull)
    );
    assert_eq!(
        inbox.enqueue(&policy, 2, F5Message::Utf8("self")),
        Err(F5SocialError::Chat(
            kr_service::choco_chat::ChocoChatError::TargetUnavailable
        ))
    );
    assert_eq!(inbox.unread, 2);
    inbox.mark_read(1).unwrap();
    assert_eq!(inbox.unread, 1);
    inbox.delete(1).unwrap();
    assert_eq!((inbox.messages, inbox.unread), (1, 1));
    inbox.delete_all();
    assert_eq!((inbox.messages, inbox.unread), (0, 0));
}

#[test]
fn couple_lifecycle_is_mutually_unique() {
    let policy = plaza_policy();
    let mut runtime = F5CoupleRuntime::new(&policy);
    runtime.pair(1, 2).unwrap();
    assert_eq!(runtime.partner(1), Some(2));
    assert_eq!(runtime.pair(1, 3), Err(F5SocialError::PartnerOccupied));
    runtime.equip_ring(1).unwrap();
    assert!(runtime.has_ring(2));
    runtime.divorce(2).unwrap();
    assert_eq!(runtime.couple_count(), 0);
    assert_eq!(runtime.divorce(2), Err(F5SocialError::NotPaired));
}

#[test]
fn plaza_presence_and_cafe_seating_are_bounded() {
    let policy = plaza_policy();
    let mut runtime = F5PlazaRuntime::new(&policy);
    runtime.enter(F5PlazaZone::LobbyCaffe, 1).unwrap();
    runtime.enter(F5PlazaZone::LobbyCaffe, 2).unwrap();
    assert_eq!(
        runtime.enter(F5PlazaZone::LobbyCaffe, 3),
        Err(F5SocialError::PlazaFull)
    );
    runtime.sit(F5PlazaZone::LobbyCaffe, 1, 0).unwrap();
    assert_eq!(
        runtime.sit(F5PlazaZone::LobbyCaffe, 2, 0),
        Err(F5SocialError::SeatUnavailable)
    );
    runtime.leave(F5PlazaZone::LobbyCaffe, 1).unwrap();
    assert_eq!(runtime.seated(F5PlazaZone::LobbyCaffe), Ok(0));
    runtime.sit(F5PlazaZone::LobbyCaffe, 2, 0).unwrap();
    assert_eq!(runtime.occupants(F5PlazaZone::LobbyCaffe), Ok(1));
}

#[test]
fn snapshot_serializes_counts_without_private_state() {
    let policy = plaza_policy();
    let mut inbox = F5NoteInbox::new(&policy, 2).unwrap();
    inbox.enqueue(&policy, 1, F5Message::Utf8("hello")).unwrap();
    let mut couple = F5CoupleRuntime::new(&policy);
    couple.pair(1, 2).unwrap();
    couple.equip_ring(1).unwrap();
    let mut plaza = F5PlazaRuntime::new(&policy);
    plaza.enter(F5PlazaZone::LobbyCaffe, 1).unwrap();
    plaza.sit(F5PlazaZone::LobbyCaffe, 1, 0).unwrap();
    let snapshot = F5SocialRuntimeSnapshot::new(&policy, &[inbox], &couple, &plaza);
    assert_eq!(snapshot.couples, 1);
    assert_eq!(snapshot.ringed_couples, 1);
    assert_eq!(snapshot.unread_notes, 1);
    let value: Value = serde_json::to_value(snapshot).unwrap();
    assert_eq!(value["plaza_occupants"], 1);
    assert!(value.get("sender_id").is_none());
}

#[test]
fn choco_anchor_lookup_reports_static_provenance_only() {
    assert_eq!(
        f5_choco_anchor_summary(),
        F5ChocoAnchorSummary {
            choco_chat_anchors: 7,
            choco_packet_anchors: 6,
            note_anchors: 1,
            plaza_anchors: 6,
            unmeasured_wire_anchors: 14,
        }
    );
    let whisper = f5_choco_anchor_provenance("P_CHOCO_WHISPERMSG").unwrap();
    assert_eq!(whisper.group, F5SocialGroup::ChocoChat);
    assert_eq!(whisper.direction, F5Direction::Unknown);
    assert_eq!(
        whisper.site,
        F5AnchorSite::PacketRtti {
            namespace: "CHOCOPacket"
        }
    );
    let connect = f5_choco_anchor_provenance("CChattingStage::OnResConnectToSvr").unwrap();
    assert_eq!(connect.group, F5SocialGroup::ChocoChat);
    let note = f5_choco_anchor_provenance("Note").unwrap();
    assert_eq!(note.site, F5AnchorSite::CatalogSystem("Mail"));
    let plaza = f5_choco_anchor_provenance("LobbyCaffe").unwrap();
    assert!(matches!(plaza.site, F5AnchorSite::PlazaMapFamily(_)));
    for anchor in [whisper, connect, note, plaza] {
        assert_eq!(anchor.opcode, None);
        assert_eq!(anchor.wire_contract, F5WireContract::UnmeasuredWireContract);
    }
    assert!(f5_choco_anchor_provenance("GuildInvite").is_none());
    assert!(f5_choco_anchor_provenance("P_CHOCO_UNKNOWN").is_none());
}

fn note_record(note_id: u64, body: &str) -> F5NoteRecord {
    F5NoteRecord {
        note_id,
        recipient_id: 2,
        sender_id: 1,
        created_unix: 10,
        expires_unix: None,
        unread: true,
        body: body.to_owned(),
    }
}

#[test]
fn prune_expired_updates_counts_and_frees_capacity_at_the_exact_expiry() {
    let policy = F5SocialPolicy {
        note_inbox_cap: NonZeroU16::new(4),
        ..Default::default()
    };
    let mut notes = vec![
        F5NoteRecord {
            expires_unix: Some(21),
            ..note_record(4, "later")
        },
        F5NoteRecord {
            expires_unix: Some(19),
            unread: false,
            ..note_record(1, "already read")
        },
        note_record(2, "no expiry"),
        F5NoteRecord {
            expires_unix: Some(20),
            ..note_record(3, "at expiry")
        },
    ];
    let mut inbox = F5NoteInbox::new(&policy, 2).unwrap();
    for note in &notes {
        inbox.push(&policy, note.sender_id, &note.body).unwrap();
    }
    inbox.mark_read(1).unwrap();

    assert_eq!(inbox.prune_expired(&policy, 2, &mut notes, 20), Ok(2));
    assert_eq!((inbox.len(), inbox.unread_count()), (2, 2));
    assert_eq!(
        notes.iter().map(|note| note.note_id).collect::<Vec<_>>(),
        [4, 2]
    );
    assert_eq!(inbox.prune_expired(&policy, 2, &mut notes, 20), Ok(0));
    assert_eq!(inbox.prune_expired(&policy, 2, &mut notes, 21), Ok(1));
    assert_eq!((inbox.len(), inbox.unread_count()), (1, 1));
    assert_eq!(inbox.push(&policy, 1, "new note"), Ok(8));
}

#[test]
fn inbox_pages_are_capped_and_search_pages_use_filtered_order() {
    let policy = F5SocialPolicy {
        note_inbox_cap: NonZeroU16::new(70),
        ..Default::default()
    };
    let notes: Vec<_> = (1..=70)
        .rev()
        .map(|id| F5NoteRecord {
            created_unix: if id == 70 { 9 } else { 10 },
            ..note_record(id, if id % 2 == 0 { "match" } else { "other" })
        })
        .collect();
    let inbox = F5NoteInbox {
        recipient_id: 2,
        messages: notes.len(),
        unread: notes.len(),
    };
    let first = inbox
        .list_notes_page(&policy, 2, &notes, 0, usize::MAX)
        .unwrap();
    assert_eq!(first.len(), 64);
    assert_eq!(
        (first[0].note_id, first[1].note_id, first[63].note_id),
        (70, 1, 63)
    );
    let rest = inbox
        .list_notes_page(&policy, 2, &notes, 64, usize::MAX)
        .unwrap();
    assert_eq!(
        rest.iter().map(|note| note.note_id).collect::<Vec<_>>(),
        [64, 65, 66, 67, 68, 69]
    );
    assert!(
        inbox
            .list_notes_page(&policy, 2, &notes, usize::MAX, 2)
            .unwrap()
            .is_empty()
    );
    assert!(
        inbox
            .list_notes_page(&policy, 2, &notes, 0, 0)
            .unwrap()
            .is_empty()
    );

    let matches = inbox
        .search_notes_page(&policy, 2, &notes, "match", 1, 2)
        .unwrap();
    assert_eq!(
        matches.iter().map(|note| note.note_id).collect::<Vec<_>>(),
        [2, 4]
    );
    assert_eq!(
        inbox.search_notes_page(&policy, 2, &notes, &"x".repeat(65), 0, 1),
        Err(F5SocialError::Chat(ChocoChatError::InvalidLength))
    );
}

#[test]
fn inbox_helpers_reject_disabled_policy_and_cross_account_or_inconsistent_rows() {
    let policy = plaza_policy();
    let disabled = F5SocialPolicy::default();
    let mut inbox = F5NoteInbox::new(&policy, 2).unwrap();
    inbox.push(&policy, 1, "local note").unwrap();
    let mut notes = vec![F5NoteRecord {
        expires_unix: Some(10),
        ..note_record(1, "local note")
    }];
    assert_eq!(
        inbox.prune_expired(&disabled, 2, &mut notes, 10),
        Err(F5SocialError::Disabled)
    );
    assert_eq!(
        inbox.list_notes_page(&disabled, 2, &notes, 0, 0),
        Err(F5SocialError::Disabled)
    );
    let unavailable = F5SocialError::Chat(ChocoChatError::TargetUnavailable);
    assert_eq!(
        inbox.list_notes_page(&policy, 3, &notes, 0, 2),
        Err(unavailable)
    );
    notes[0].recipient_id = 3;
    assert_eq!(
        inbox.search_notes_page(&policy, 2, &notes, "local", 0, 2),
        Err(unavailable)
    );
    let before = (inbox, notes.clone());
    assert_eq!(
        inbox.prune_expired(&policy, 2, &mut notes, 10),
        Err(unavailable)
    );
    assert_eq!((inbox, notes.clone()), before);

    notes[0].recipient_id = 2;
    notes[0].unread = false;
    assert_eq!(
        inbox.prune_expired(&policy, 2, &mut notes, 10),
        Err(F5SocialError::InvalidTransition)
    );
    assert_eq!((inbox.len(), inbox.unread_count(), notes.len()), (1, 1, 1));
}
