use kr_service::room::{Phase, Room};

fn ready_two_player_room(allow: bool) -> (Room, kr_service::room::Membership) {
    let mut room = Room::default();
    room.set_player_round();
    let host = room.enter(1, 11, true).unwrap();
    let guest = room.enter(2, 22, false).unwrap();
    room.setup(host).unwrap();
    room.setup(guest).unwrap();
    room.ready(guest).unwrap();
    room.members.get_mut(&guest.identity).unwrap().team = 0;
    room.set_allow_coop_single_team_start(allow);
    (room, host)
}

#[test]
fn default_single_team_start_still_rejects_an_invalid_roster() {
    let (mut room, host) = ready_two_player_room(false);
    assert!(room.begin(host).is_err());
}

#[test]
fn opt_in_two_team_zero_players_reach_armed_without_immediate_end() {
    let (mut room, host) = ready_two_player_room(true);
    let round = room.begin(host).unwrap();
    let guest = *room
        .members
        .keys()
        .find(|identity| **identity != host.identity)
        .unwrap();
    let guest = room.members[&guest].key;
    assert!(!room.ack(host, round).unwrap());
    assert!(room.ack(guest, round).unwrap());
    assert_eq!(room.phase, Phase::Armed { round });
}

#[test]
fn opt_in_does_not_bypass_the_two_player_roster_requirement() {
    let mut room = Room::default();
    room.set_player_round();
    let host = room.enter(1, 11, true).unwrap();
    room.setup(host).unwrap();
    room.set_allow_coop_single_team_start(true);
    assert!(room.begin(host).is_err());
}
