use kr_service::{
    accounts::{CHAT_MAX_BYTES, FRIEND_CAP, FRIEND_REQUEST_CAP, GUILD_MEMBER_CAP},
    choco_chat::{CHAT_PLAYER_CAP, F5PlazaLimits, F5PlazaZone, F5SocialPolicy},
    f5_choco_router::{
        F5ChocoCommand as Command, F5ChocoNote, F5ChocoReply as Reply, F5ChocoRouter as Router,
        F5ChocoRouterError as Error, plaza_dispatch_anchor,
    },
};
use std::num::NonZeroU16;

const SQUARE: F5PlazaZone = F5PlazaZone::LobbySquare;
const CAFE: F5PlazaZone = F5PlazaZone::LobbyCaffe;

fn plaza_limits(max_occupants: u16) -> F5PlazaLimits {
    F5PlazaLimits {
        max_occupants: NonZeroU16::new(max_occupants).unwrap(),
        seats: 0,
    }
}

fn policy() -> F5SocialPolicy {
    F5SocialPolicy {
        whisper: true,
        guild_chat: true,
        note_inbox_cap: NonZeroU16::new(2),
        plaza_zones: [(SQUARE, plaza_limits(2)), (CAFE, plaza_limits(1))].into(),
        ..Default::default()
    }
}

fn router(players: impl IntoIterator<Item = i64>) -> Router {
    let mut router = Router::new(policy()).unwrap();
    for id in players {
        router.register_player(id).unwrap();
        router.set_online(id, true).unwrap();
    }
    router
}

#[test]
fn whisper_reaches_only_a_distinct_online_target_and_validates_text() {
    fn whisper(target: i64, text: &str) -> Command<'_> {
        Command::Whisper { target, text }
    }

    let mut router = router([1, 2, 3, 4]);
    router.set_online(3, false).unwrap();
    assert_eq!(
        router.route(1, whisper(2, "Chào")),
        Ok(Reply::Chat {
            sender: 1,
            recipients: vec![2],
            text: "Chào".into(),
        })
    );
    for target in [-1, 0, 1, 3, 99] {
        assert_eq!(
            router.route(1, whisper(target, "hi")),
            Err(Error::TargetUnavailable)
        );
    }
    assert_eq!(
        router.route(99, whisper(2, "hi")),
        Err(Error::UnknownPlayer)
    );
    assert_eq!(router.route(3, whisper(2, "hi")), Err(Error::ActorOffline));

    let max = "é".repeat(CHAT_MAX_BYTES / 2);
    assert!(router.route(1, whisper(2, &max)).is_ok());
    let too_long = max + "a";
    for text in ["", " \u{3000}", "a\0b", "a\nb", &too_long] {
        assert_eq!(router.route(1, whisper(2, text)), Err(Error::InvalidText));
    }
}

fn friends(accepted: &[i64], incoming: &[i64], outgoing: &[i64]) -> Reply {
    Reply::Friends {
        accepted: accepted.into(),
        incoming: incoming.into(),
        outgoing: outgoing.into(),
    }
}

#[test]
fn friends_require_explicit_acceptance_and_removal_is_symmetric() {
    let mut router = router([3, 2, 1]);
    let add = |target| Command::FriendAdd { target };
    let accept = |requester| Command::FriendAccept { requester };
    let remove = |target| Command::FriendRemove { target };
    for command in [add(99), accept(99), remove(99), add(1)] {
        assert_eq!(router.route(1, command), Err(Error::TargetUnavailable));
    }

    router.set_online(2, false).unwrap();
    assert_eq!(router.route(1, add(2)), Ok(Reply::Applied));
    assert_eq!(router.route(1, add(2)), Err(Error::FriendConflict));
    assert_eq!(router.route(1, accept(2)), Err(Error::NoFriendRequest));
    assert_eq!(router.route(3, accept(1)), Err(Error::NoFriendRequest));
    assert_eq!(router.route(1, remove(2)), Err(Error::NotFriends));
    assert_eq!(router.route(2, accept(1)), Err(Error::ActorOffline));

    router.set_online(2, true).unwrap();
    assert_eq!(router.route(2, add(1)), Err(Error::FriendConflict));
    assert_eq!(
        router.route(2, Command::FriendList),
        Ok(friends(&[], &[1], &[]))
    );
    assert_eq!(
        router.route(1, Command::FriendList),
        Ok(friends(&[], &[], &[2]))
    );
    assert_eq!(router.route(2, accept(1)), Ok(Reply::Applied));
    assert_eq!(router.route(2, accept(1)), Err(Error::NoFriendRequest));
    assert_eq!(
        router.route(2, Command::FriendList),
        Ok(friends(&[1], &[], &[]))
    );
    assert_eq!(
        router.route(1, Command::FriendList),
        Ok(friends(&[2], &[], &[]))
    );
    assert_eq!(router.route(2, remove(1)), Ok(Reply::Applied));
    for actor in [1, 2] {
        assert_eq!(
            router.route(actor, Command::FriendList),
            Ok(friends(&[], &[], &[]))
        );
    }
}

#[test]
fn pending_request_caps_apply_to_both_sides() {
    let hub = FRIEND_REQUEST_CAP + 2;
    let last = hub + 1;
    let mut router = router(1..=last);

    for other in 2..hub {
        assert_eq!(
            router.route(1, Command::FriendAdd { target: other }),
            Ok(Reply::Applied)
        );
        assert_eq!(
            router.route(other, Command::FriendAdd { target: hub }),
            Ok(Reply::Applied)
        );
    }
    assert_eq!(
        router.route(1, Command::FriendAdd { target: last }),
        Err(Error::RequestCapacity)
    );
    assert_eq!(
        router.route(last, Command::FriendAdd { target: hub }),
        Err(Error::RequestCapacity)
    );
    let peers: Vec<_> = (2..hub).collect();
    assert_eq!(
        router.route(1, Command::FriendList),
        Ok(friends(&[], &[], &peers))
    );
    assert_eq!(
        router.route(hub, Command::FriendList),
        Ok(friends(&[], &peers, &[]))
    );
    assert_eq!(
        router.route(last, Command::FriendList),
        Ok(friends(&[], &[], &[]))
    );
}

#[test]
fn accepting_at_the_friend_cap_preserves_the_pending_request() {
    let pending = FRIEND_CAP + 2;
    let mut router = router(1..=pending + 1);
    router
        .route(1, Command::FriendAdd { target: pending })
        .unwrap();
    for other in 2..pending {
        router
            .route(1, Command::FriendAdd { target: other })
            .unwrap();
        router
            .route(other, Command::FriendAccept { requester: 1 })
            .unwrap();
    }
    assert_eq!(
        router.route(pending, Command::FriendAccept { requester: 1 }),
        Err(Error::FriendCapacity)
    );
    assert_eq!(
        router.route(pending, Command::FriendList),
        Ok(friends(&[], &[1], &[]))
    );
    assert_eq!(
        router.route(
            1,
            Command::FriendAdd {
                target: pending + 1
            }
        ),
        Err(Error::FriendCapacity)
    );
    router
        .route(1, Command::FriendRemove { target: 2 })
        .unwrap();
    assert_eq!(
        router.route(pending, Command::FriendAccept { requester: 1 }),
        Ok(Reply::Applied)
    );
    let accepted: Vec<_> = (3..=pending).collect();
    assert_eq!(
        router.route(1, Command::FriendList),
        Ok(friends(&accepted, &[], &[]))
    );
}

#[test]
fn guild_routes_use_owner_membership_and_exclude_offline_chat_recipients() {
    let mut router = router([6, 5, 4, 3, 2, 1]);
    let chat = Command::GuildChat { text: "guild only" };
    assert_eq!(router.route(1, Command::GuildList), Err(Error::NoGuild));
    assert_eq!(router.route(1, chat), Err(Error::NoGuild));
    assert_eq!(router.set_guild(99, Some(7)), Err(Error::UnknownPlayer));
    assert_eq!(router.set_guild(6, Some(0)), Err(Error::InvalidGuild));
    router.set_guild(4, Some(8)).unwrap();
    for id in [5, 3, 2, 1] {
        router.set_guild(id, Some(7)).unwrap();
    }
    router.set_online(2, false).unwrap();
    assert_eq!(
        router.route(1, Command::GuildList),
        Ok(Reply::GuildRoster {
            guild_id: 7,
            members: vec![1, 2, 3, 5]
        })
    );
    assert_eq!(
        router.route(1, chat),
        Ok(Reply::Chat {
            sender: 1,
            recipients: vec![3, 5],
            text: "guild only".into()
        })
    );
    router.set_guild(1, None).unwrap();
    assert_eq!(router.route(1, chat), Err(Error::NoGuild));
}

#[test]
fn guild_capacity_includes_offline_players_and_a_failed_move_preserves_membership() {
    let extra = GUILD_MEMBER_CAP + 1;
    let mut router = router(1..=extra);
    for id in 1..extra {
        router.set_guild(id, Some(7)).unwrap();
    }
    router.set_online(1, false).unwrap();
    router.set_guild(extra, Some(8)).unwrap();
    assert_eq!(router.set_guild(2, Some(7)), Ok(()));
    assert_eq!(router.set_guild(extra, Some(7)), Err(Error::GuildCapacity));
    assert_eq!(
        router.route(extra, Command::GuildList),
        Ok(Reply::GuildRoster {
            guild_id: 8,
            members: vec![extra]
        })
    );
    router.set_guild(1, None).unwrap();
    assert_eq!(router.set_guild(extra, Some(7)), Ok(()));
}

#[test]
fn notes_are_private_bounded_and_delivered_to_known_offline_players() {
    let mut router = router([1, 2, 3]);
    let send = |target, text| Command::NoteSend { target, text };
    router.set_online(2, false).unwrap();
    for target in [1, 99] {
        assert_eq!(
            router.route(1, send(target, "hi")),
            Err(Error::TargetUnavailable)
        );
    }
    assert_eq!(router.route(1, send(2, "")), Err(Error::InvalidText));
    assert_eq!(
        router.route(1, send(2, "first")),
        Ok(Reply::NoteSent { id: 1 })
    );
    assert_eq!(
        router.route(3, send(2, "second")),
        Ok(Reply::NoteSent { id: 2 })
    );
    assert_eq!(router.route(1, send(2, "full")), Err(Error::InboxFull));
    assert_eq!(
        router.route(1, Command::NoteRead { id: 1 }),
        Err(Error::UnknownNote)
    );
    assert_eq!(
        router.route(3, Command::NoteDelete { id: 2 }),
        Err(Error::UnknownNote)
    );
    assert_eq!(router.route(2, Command::NoteList), Err(Error::ActorOffline));

    router.set_online(2, true).unwrap();
    let first = F5ChocoNote {
        id: 1,
        sender: 1,
        text: "first".into(),
        unread: true,
    };
    let second = F5ChocoNote {
        id: 2,
        sender: 3,
        text: "second".into(),
        unread: true,
    };
    assert_eq!(
        router.route(2, Command::NoteList),
        Ok(Reply::Notes(vec![first.clone(), second.clone()]))
    );
    let first_read = F5ChocoNote {
        unread: false,
        ..first
    };
    assert_eq!(
        router.route(2, Command::NoteRead { id: 1 }),
        Ok(Reply::Note(first_read.clone()))
    );
    assert_eq!(
        router.route(2, Command::NoteList),
        Ok(Reply::Notes(vec![first_read, second]))
    );
    assert_eq!(
        router.route(2, Command::NoteDelete { id: 1 }),
        Ok(Reply::Applied)
    );
    assert_eq!(
        router.route(2, Command::NoteRead { id: 1 }),
        Err(Error::UnknownNote)
    );
    assert_eq!(
        router.route(1, send(2, "new")),
        Ok(Reply::NoteSent { id: 3 })
    );
}

#[test]
fn plaza_preserves_membership_on_failure_and_disconnect_frees_the_slot() {
    let mut router = router([3, 2, 1]);
    let enter = |zone| Command::PlazaEnter { zone };
    let list = |zone| Command::PlazaList { zone };
    let roster = |zone, occupants| Reply::PlazaRoster { zone, occupants };
    assert_eq!(router.route(99, enter(SQUARE)), Err(Error::UnknownPlayer));
    assert_eq!(router.route(1, Command::PlazaLeave), Err(Error::NotInPlaza));
    for command in [enter(F5PlazaZone::LobbyPet), list(F5PlazaZone::LobbyPet)] {
        assert_eq!(router.route(1, command), Err(Error::Disabled));
    }
    assert_eq!(router.route(2, enter(SQUARE)), Ok(Reply::Applied));
    assert_eq!(router.route(1, enter(SQUARE)), Ok(Reply::Applied));
    assert_eq!(router.route(1, enter(SQUARE)), Err(Error::AlreadyInPlaza));
    assert_eq!(router.route(1, enter(CAFE)), Err(Error::AlreadyInPlaza));
    assert_eq!(router.route(3, enter(SQUARE)), Err(Error::PlazaFull));
    assert_eq!(
        router.route(3, list(SQUARE)),
        Ok(roster(SQUARE, vec![1, 2]))
    );
    assert_eq!(router.route(3, list(CAFE)), Ok(roster(CAFE, vec![])));
    router.set_online(1, false).unwrap();
    assert_eq!(router.route(3, enter(SQUARE)), Ok(Reply::Applied));
    assert_eq!(router.route(2, Command::PlazaLeave), Ok(Reply::Applied));
    router.set_online(1, true).unwrap();
    assert_eq!(router.route(1, list(SQUARE)), Ok(roster(SQUARE, vec![3])));
    assert_eq!(router.route(1, enter(CAFE)), Ok(Reply::Applied));
    assert_eq!(router.route(2, enter(CAFE)), Err(Error::PlazaFull));
    assert_eq!(router.route(2, list(CAFE)), Ok(roster(CAFE, vec![1])));
}

#[test]
fn default_policy_disables_extended_paths_and_oversized_policy_is_rejected() {
    let mut router = Router::default();
    router.register_player(1).unwrap();
    assert_eq!(
        router.route(1, Command::FriendList),
        Err(Error::ActorOffline)
    );
    router.set_online(1, true).unwrap();
    for command in [
        Command::Whisper {
            target: 2,
            text: "hi",
        },
        Command::GuildChat { text: "hi" },
        Command::NoteList,
        Command::PlazaEnter { zone: SQUARE },
    ] {
        assert_eq!(router.route(1, command), Err(Error::Disabled));
    }

    let mut invalid = policy();
    invalid.note_inbox_cap = NonZeroU16::new(101);
    assert!(matches!(Router::new(invalid), Err(Error::InvalidPolicy)));
    let mut invalid = policy();
    invalid
        .plaza_zones
        .insert(SQUARE, plaza_limits(CHAT_PLAYER_CAP as u16 + 1));
    assert!(matches!(Router::new(invalid), Err(Error::InvalidPolicy)));
}

#[test]
fn known_player_registry_is_bounded_and_rejects_invalid_ids() {
    let mut router = Router::default();
    assert_eq!(router.register_player(0), Err(Error::InvalidPlayer));
    assert_eq!(router.register_player(-1), Err(Error::InvalidPlayer));
    assert_eq!(router.set_online(1, true), Err(Error::UnknownPlayer));
    for id in 1..=CHAT_PLAYER_CAP as i64 {
        router.register_player(id).unwrap();
    }
    assert_eq!(router.register_player(1), Err(Error::AlreadyKnown));
    assert_eq!(
        router.register_player(CHAT_PLAYER_CAP as i64 + 1),
        Err(Error::PlayerCapacity)
    );
}

#[test]
fn plaza_anchor_lookup_excludes_unmeasured_gaps_and_client_writers() {
    assert_eq!(plaza_dispatch_anchor(496), Some(0x82DA60));
    assert_eq!(plaza_dispatch_anchor(503), Some(0x8308B0));
    assert_eq!(plaza_dispatch_anchor(518), Some(0x833590));
    assert_eq!(plaza_dispatch_anchor(644), Some(0x82F6F0));
    for opcode in [495, 497, 519, 640, 645, 647, 648, 730, 763] {
        assert_eq!(plaza_dispatch_anchor(opcode), None);
    }
}
