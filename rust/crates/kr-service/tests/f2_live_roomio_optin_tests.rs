use kr_service::{
    TwoLobbyConfig,
    f2_inround_bridge::SpecialMode,
    room::{Membership, Phase, Room},
};
use kr_wire::kr00967::{
    RoomTeamSelector, f2_inround::Return180, f2_result175::Result175, return180,
};
use serde_json::json;

fn player_room(enable: bool) -> (Room, Membership, Membership) {
    let mut room = Room::default();
    room.set_player_round();
    room.set_enable_f2_special_mode_authority(enable);
    let host = room.enter(1, 11, true).expect("host enters");
    let guest = room.enter(2, 22, false).expect("guest enters");
    room.members.get_mut(&guest.identity).expect("guest").team = 1;
    room.setup(host).expect("host setup");
    room.setup(guest).expect("guest setup");
    room.ready(guest).expect("guest ready");
    (room, host, guest)
}

#[test]
fn config_and_room_default_to_disabled() {
    let parse = |fixed_room| {
        serde_json::from_value::<TwoLobbyConfig>(json!({
            "wcp_ports": [],
            "login_port": 10000,
            "channel_port": 10001,
            "actors": [],
            "fixed_room": fixed_room,
        }))
        .unwrap()
        .fixed_room
        .unwrap()
        .enable_f2_special_mode_authority
    };
    assert!(!parse(json!({"title": "F2 probe", "packets": {}})));
    assert!(parse(json!({
        "title": "F2 probe",
        "packets": {},
        "enable_f2_special_mode_authority": true,
    })));
    assert!(!Room::default().enable_f2_special_mode_authority());

    let (mut room, host, guest) = player_room(false);
    let round = room.begin(host).unwrap();
    assert!(!room.ack(host, round).unwrap());
    assert!(room.ack(guest, round).unwrap());
    assert!(
        room.arm_f2_special_mode(round, SpecialMode::Coloring)
            .is_err()
    );
}

#[test]
fn enabling_requires_player_round_independently_of_f3() {
    let mut room = Room::default();
    room.set_enable_f2_special_mode_authority(true);
    assert_eq!(
        room.validate_enable_f2_special_mode_authority()
            .unwrap_err()
            .to_string(),
        "enable_f2_special_mode_authority requires player_round"
    );
    room.set_player_round();
    assert!(room.validate_enable_f2_special_mode_authority().is_ok());
    assert!(!room.emit_f3_monhost_132());
}

#[test]
fn bridge_and_settlement_are_scoped_to_the_armed_round() {
    let (mut room, host, guest) = player_room(true);
    let round = room.begin(host).unwrap();
    assert!(!room.ack(host, round).unwrap());
    assert!(
        room.arm_f2_special_mode(round, SpecialMode::Coloring)
            .is_err()
    );
    assert!(room.ack(guest, round).unwrap());
    room.arm_f2_special_mode(round, SpecialMode::Coloring)
        .unwrap();
    assert_eq!(room.f2_special_mode(), Some(SpecialMode::Coloring));
    assert!(
        room.arm_f2_special_mode(round, SpecialMode::Capong)
            .is_err()
    );

    for (epoch, sequence, winner) in [(round + 1, 1, 1), (round, 2, 1), (round, 1, 2)] {
        assert!(
            room.settle_f2_special_mode(epoch, sequence, Some(winner), RoomTeamSelector::Manner)
                .is_err()
        );
        assert_eq!(room.phase, Phase::Armed { round });
    }
    let result = room
        .settle_f2_special_mode(round, 1, Some(1), RoomTeamSelector::Manner)
        .unwrap();
    assert!(Result175::decode(&result.rank175).is_ok());
    assert_eq!(
        Return180::decode(&result.return180).unwrap(),
        Return180 {
            control: 0,
            policy: RoomTeamSelector::Manner as u8,
            mode: None,
        }
    );
    assert_eq!(
        result.return180,
        return180(RoomTeamSelector::Manner as u8).unwrap()
    );
    assert!(matches!(room.phase, Phase::Ending { round: current, .. } if current == round));
    assert!(
        room.settle_f2_special_mode(round, 1, Some(1), RoomTeamSelector::Manner)
            .is_err()
    );
    room.refreshed(host, round).unwrap();
    room.refreshed(guest, round).unwrap();
    assert_eq!(room.phase, Phase::Idle);
    assert_eq!(room.f2_special_mode(), None);

    room.ready(guest).unwrap();
    let next = room.begin(host).unwrap();
    assert!(!room.ack(host, next).unwrap());
    assert!(room.ack(guest, next).unwrap());
    room.arm_f2_special_mode(next, SpecialMode::Capong).unwrap();
    assert_eq!(room.f2_special_mode(), Some(SpecialMode::Capong));
    assert!(
        room.settle_f2_special_mode(next, 1, Some(0), RoomTeamSelector::Free)
            .is_ok()
    );
}
