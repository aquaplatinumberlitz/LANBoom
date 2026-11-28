#![deny(unsafe_code)]

use kr_service::room::{Phase, Room};
use kr_wire::kr00967::f3_pve::{
    MonActionDelegationCandidate, MonActionStep132Candidate, MonActionStep132Payload,
    MonActionStep180Candidate, MonActionStep180Payload,
};

fn player_room(allow: bool, emit: bool) -> (Room, kr_service::room::Membership) {
    let mut room = Room::default();
    room.set_player_round();
    room.set_allow_coop_single_team_start(allow);
    room.set_emit_f3_monhost_132(emit);
    let host = room.enter(1, 11, true).expect("host enters");
    let guest = room.enter(2, 22, false).expect("guest enters");
    room.setup(host).expect("host setup");
    room.setup(guest).expect("guest setup");
    room.ready(guest).expect("guest ready");
    (room, host)
}

#[test]
fn default_false_rejects_monhost_frames_and_emits_nothing() {
    let mut room = Room::default();
    let member = room.enter(1, 11, true).expect("member enters");
    assert!(!room.emit_f3_monhost_132());
    assert!(room.observe_f3_monhost_frame(member).is_err());
}

#[test]
fn monhost_opt_in_requires_coop_single_team_start() {
    let mut room = Room::default();
    room.set_emit_f3_monhost_132(true);
    assert_eq!(
        room.validate_emit_f3_monhost_132()
            .expect_err("missing allow flag must fail closed")
            .to_string(),
        "emit_f3_monhost_132 requires allow_coop_single_team_start"
    );
    room.set_allow_coop_single_team_start(true);
    assert_eq!(
        room.validate_emit_f3_monhost_132()
            .expect_err("missing player-round profile must fail closed")
            .to_string(),
        "emit_f3_monhost_132 requires player_round"
    );
}

#[test]
fn opted_in_room_accepts_bounded_monhost_frames_after_loading() {
    let (mut room, host) = player_room(true, true);
    room.validate_emit_f3_monhost_132()
        .expect("player-round opt-in validates");
    let round = room.begin(host).expect("round begins");
    let guest = room
        .members
        .values()
        .find(|member| member.key != host)
        .expect("guest remains")
        .key;
    assert!(!room.ack(host, round).expect("host loading ack"));
    assert!(room.ack(guest, round).expect("guest loading ack"));
    assert_eq!(room.phase, Phase::Armed { round });

    let body132 = MonActionStep132Candidate {
        session_or_owner: 0,
        object_id: 1,
        payload: MonActionStep132Payload::Kind1(0),
    }
    .encode()
    .expect("132 encodes");
    let body180 = MonActionStep180Candidate {
        object_id: 1,
        payload: MonActionStep180Payload::Kind8,
    }
    .encode()
    .expect("180 encodes");
    let body204 = MonActionDelegationCandidate::new(204, 1, 0)
        .expect("204 encodes")
        .encode()
        .expect("204 body encodes");
    for body in [&body132, &body180, &body204] {
        assert!(body.len() <= 4096);
        room.observe_f3_monhost_frame(host)
            .expect("bounded frame accepted in armed round");
    }
}
