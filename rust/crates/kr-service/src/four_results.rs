//! CP202/210 measured fixed four/eight rank layout; outcome/zero economy/settle are design.
use crate::room::{Phase, Room};
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

/// Standard PvP round clock (`3:00`) per namu.wiki (`일반모드` / `대장잡기` / `고슴도치` / `래더`).
pub(crate) const PVP_ROUND_CLOCK_MS: u32 = 180_000;

/// Draw deadline matching `pvp-clock198` (`1s` delayed start + `180_000ms` HUD clock).
pub(crate) const PVP_ROUND_TIMEOUT_DRAW: Duration = Duration::from_secs(181);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Team(u8),
    TimedWin(u8),
    TimedDraw,
    AllDead,
    CoopVictory,
    CoopTimeout,
}
#[cfg(test)]
pub(crate) fn winner(room: &Room, now: Instant) -> Option<u8> {
    match outcome(room, now)? {
        Outcome::Team(team) | Outcome::TimedWin(team) => Some(team),
        Outcome::TimedDraw | Outcome::AllDead | Outcome::CoopVictory | Outcome::CoopTimeout => None,
    }
}
pub(crate) fn outcome(room: &Room, now: Instant) -> Option<Outcome> {
    if (!room.player_round() && !matches!(room.round_size(), 4 | 8))
        || !room.valid_round_roster()
        || !matches!(room.phase, Phase::Armed { .. })
        || room.departure_pending()
        || (!room.player_round() && !room.fixed_teams_match())
    {
        return None;
    }
    // The departure notification must reach every remaining seat first.
    // A surviving teammate does not replace a captain mid-round.
    if room.player_round()
        && let Some(team) = room.winner_on_captain_departure()
    {
        return Some(Outcome::Team(team));
    }
    if room.player_round()
        && !room.coop_single_team_round_active()
        && room.armed_at.is_some_and(|at| {
            now.checked_duration_since(at)
                .is_some_and(|elapsed| elapsed >= room.pvp_draw_after)
        })
    {
        let alive: BTreeSet<_> = room
            .members
            .values()
            .filter(|m| m.life.death.is_none())
            .map(|m| m.team)
            .collect();
        if alive.len() >= 2 {
            return Some(Outcome::TimedDraw);
        }
    }
    if room.bombs.pending() || room.members.values().any(|m| m.life.delivery_pending()) {
        return None;
    }
    if room.coop_single_team_round_active()
        && let Some(won_at) = room.coop_victory
    {
        return (now.checked_duration_since(won_at)? >= Duration::from_secs(2))
            .then_some(Outcome::CoopVictory);
    }
    if room.coop_single_team_round_active() && room.monster_timeout(now) {
        return Some(Outcome::CoopTimeout);
    }
    let alive: BTreeSet<_> = room
        .members
        .values()
        .filter(|m| m.life.death.is_none())
        .map(|m| m.team)
        .collect();
    let all_dead = alive.is_empty() && room.player_round();
    if room.coop_single_team_round_active() {
        if !all_dead {
            return None;
        }
    } else if alive.len() != 1 && !all_dead {
        return None;
    } // Legacy fixed teams retain their original all-dead restriction.
    // Simultaneous bubble trap: if every un-dead member of the last remaining
    // team is currently trapped (`17`), hold outcome until they either pop
    // (AllDead / Draw) or escape (Needle / rescue), bounded at 6s failsafe.
    if room.player_round() && !room.coop_single_team_round_active() && alive.len() == 1 {
        let win_team = *alive.first().expect("single alive team");
        let survivors: Vec<_> = room
            .members
            .values()
            .filter(|m| m.team == win_team && m.life.death.is_none())
            .collect();
        if !survivors.is_empty()
            && survivors.iter().all(|m| {
                m.life.trap.as_ref().is_some_and(|t| {
                    now.checked_duration_since(t.at)
                        .is_some_and(|d| d < Duration::from_secs(6))
                })
            })
        {
            return None;
        }
    }
    let latest_death = room
        .members
        .values()
        .filter_map(|m| m.life.death)
        .chain(room.participants.values().filter_map(|p| p.departed))
        .max()?;
    let latest = if room.full_game_fast_timing {
        latest_death
    } else {
        room.last_blast
            .map_or(latest_death, |b| b.max(latest_death))
    };
    if now.checked_duration_since(latest)? < room.settle_window() {
        return None;
    }
    if all_dead {
        return Some(Outcome::AllDead);
    }
    if !room.full_game_fast_timing
        && !room.members.values().any(|m| {
            m.life.death.is_none()
                && m.life
                    .survivor
                    .is_some_and(|at| at > latest && m.life.current_survivor(at, room.last_blast))
        })
    {
        return None;
    }
    alive.first().copied().map(Outcome::Team)
}

pub(crate) use kr_wire::kr00967::{rank175 as rank_body, return180 as return_body};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{life::Report, room::Membership};
    fn armed() -> (Room, [Membership; 4]) {
        let mut room = Room::with_capacity(4).unwrap();
        let members = std::array::from_fn(|i| {
            let m = room.enter(i as u32 + 1, i as u64 + 10, i == 0).unwrap();
            room.setup(m).unwrap();
            if i > 0 {
                room.ready(m).unwrap();
            }
            m
        });
        let round = room.begin(members[0]).unwrap();
        for m in members {
            room.ack(m, round).unwrap();
        }
        (room, members)
    }
    pub(super) fn report(slot: u8, kind: u8, tick: u32) -> Report {
        Report {
            subtype: kind,
            slot,
            tick,
            digest: format!("{slot}:{kind}:{tick}"),
            forward: None,
        }
    }
    fn kill(room: &mut Room, slot: u8, at: Instant) {
        let p = &mut room.members.get_mut(&(slot as u32 + 1)).unwrap().life;
        assert!(p.apply(slot, &report(slot, 17, 100), at, None).accepted);
        assert!(p.apply(slot, &report(slot, 19, 101), at, None).accepted);
    }
    pub(super) fn managed_armed(count: usize) -> (Room, Vec<Membership>) {
        let mut room = Room::with_capacity(8).unwrap();
        room.round_roster = crate::rules::RoundRoster::Players;
        let mut members = Vec::new();
        for index in 0..count {
            let key = room
                .enter(index as u32 + 1, index as u64 + 10, index == 0)
                .unwrap();
            room.setup(key).unwrap();
            room.choose(key, None, Some(if index % 2 == 0 { 0 } else { 3 }))
                .unwrap();
            members.push(key);
        }
        for &key in &members[1..] {
            room.ready(key).unwrap();
        }
        let round = room.begin(members[0]).unwrap();
        for &key in &members {
            room.ack(key, round).unwrap();
        }
        (room, members)
    }
    #[test]
    fn captain_departure_waits_for_notifications_and_does_not_eliminate_normal_teams() {
        for (captain, transfer, leaving, expected) in [
            (false, false, 0, None),
            (true, false, 2, None),
            (true, false, 0, Some(Outcome::Team(3))),
            (true, false, 1, Some(Outcome::Team(0))),
            (true, true, 0, None),
            (true, true, 2, Some(Outcome::Team(3))),
        ] {
            let (mut room, keys) = managed_armed(4);
            let Phase::Armed { round } = room.phase else {
                unreachable!()
            };
            if transfer {
                room.nominate_captain(0, Some(2));
            }
            if captain {
                room.arm_captain_mode(round).unwrap();
            }
            let now = Instant::now();
            let source = keys[leaving];
            room.depart_player(source, now).unwrap();
            for target in keys.into_iter().filter(|key| *key != source) {
                assert_eq!(outcome(&room, now), None);
                room.departure_delivered(source, target, round).unwrap();
            }
            assert_eq!(outcome(&room, now), expected);
        }
    }

    #[test]
    fn managed_all_dead_waits_latest_blast_grace_and_every_forwarded_life_receipt_without_witness()
    {
        for count in [2, 4, 8] {
            let (mut room, keys) = managed_armed(count);
            let at = Instant::now();
            for slot in 0..count {
                kill(&mut room, slot as u8, at);
            }
            let targets = keys[1..].to_vec();
            room.members
                .get_mut(&1)
                .unwrap()
                .life
                .forward_report_targets("all-dead-last", &targets)
                .unwrap();
            assert_eq!(outcome(&room, at + Duration::from_secs(30)), None);
            for key in targets {
                room.members
                    .get_mut(&1)
                    .unwrap()
                    .life
                    .report_delivered("all-dead-last", key);
            }
            room.last_blast = Some(at + Duration::from_secs(7));
            assert_eq!(outcome(&room, at + Duration::from_millis(14999)), None);
            assert_eq!(
                outcome(&room, at + Duration::from_secs(15)),
                Some(Outcome::AllDead)
            );
            assert_eq!(winner(&room, at + Duration::from_secs(15)), None); // no invented winning team
            assert!(room.members.values().all(|m| m.life.survivor.is_none()));
            let Phase::Armed { round } = room.phase else {
                panic!("expected active test round")
            };
            room.end(round).unwrap();
            assert_eq!(outcome(&room, at + Duration::from_secs(30)), None);
            for key in &keys {
                room.refreshed(*key, round).unwrap();
            }
            for key in &keys[1..] {
                room.ready(*key).unwrap();
            }
            let next = room.begin(keys[0]).unwrap();
            for key in keys {
                room.ack(key, next).unwrap();
            }
            assert_eq!(outcome(&room, at + Duration::from_secs(30)), None);
        }
    }
    #[test]
    fn wire_hashes_match_independent_native_accepted_cp202_fixtures() {
        // CP202 sealed175 bodies, source paths/digests retained in source-first.
        // This is wire regression, never substitutes for Rust native acceptance.
        for (team, expected) in [
            (
                0,
                "e595541e876c726aebf4071a648d2fe8a07028a797971a93249f3d149cb31583",
            ),
            (
                1,
                "794354ab76dda5547052ba3b31a3418a2055a1d664a05883a852d75633d00d66",
            ),
        ] {
            let body = rank_body(&[0, 1, 0, 1], team).unwrap();
            assert_eq!(body.len(), 562);
            assert_eq!(crate::sha256_hex(&body), expected);
        }
        assert!(rank_body(&[0, 1, 0, 1], 2).is_err());
        assert!(return_body(2).is_err());
    }
    #[test]
    fn result_and_barriers_use_four_current_members_in_an_eight_slot_room() {
        let mut room = Room::with_allocation(8, crate::rules::SlotAllocation::FirstVacant).unwrap();
        room.round_roster = crate::rules::RoundRoster::Contiguous(4);
        let mut keys = Vec::new();
        for id in 1..=4 {
            let key = room.enter(id, u64::from(id) + 100, id == 1).unwrap();
            room.setup(key).unwrap();
            if id != 1 {
                room.ready(key).unwrap();
            }
            keys.push(key);
        }
        assert_eq!(room.round_teams(), &[0, 1, 0, 1]);
        assert!(room.balanced_teams());
        let round = room.begin(keys[0]).unwrap();
        for key in &keys[..3] {
            assert!(!room.ack(*key, round).unwrap());
        }
        assert!(room.ack(keys[3], round).unwrap());
        let at = Instant::now();
        kill(&mut room, 0, at);
        kill(&mut room, 2, at);
        room.members.get_mut(&2).unwrap().life.apply(
            1,
            &report(1, 21, 1),
            at + Duration::from_secs(1),
            None,
        );
        assert_eq!(winner(&room, at + Duration::from_secs(8)), Some(1));
        assert_eq!(rank_body(room.round_teams(), 1).unwrap().len(), 562);
        let mut sparse = room.clone();
        sparse.members.get_mut(&4).unwrap().slot = 6;
        assert_eq!(winner(&sparse, at + Duration::from_secs(8)), None);
        room.end(round).unwrap();
        for key in &keys[..3] {
            room.refreshed(*key, round).unwrap();
        }
        assert!(matches!(room.phase, Phase::Ending { .. }));
        room.refreshed(keys[3], round).unwrap();
        assert_eq!(room.phase, Phase::Idle);
    }
    #[test]
    fn team_result_waits_for_settle_witness_all_life_writes_and_post_blast_freshness() {
        let (mut room, keys) = armed();
        let at = Instant::now();
        assert_eq!(winner(&room, at + Duration::from_secs(30)), None);
        kill(&mut room, 0, at);
        kill(&mut room, 2, at);
        assert_eq!(winner(&room, at + Duration::from_secs(30)), None); // no witness
        let b = &mut room.members.get_mut(&2).unwrap().life;
        b.apply(1, &report(1, 21, 1), at + Duration::from_secs(1), None);
        assert_eq!(winner(&room, at + Duration::from_millis(7999)), None);
        assert_eq!(winner(&room, at + Duration::from_secs(8)), Some(1));
        let targets = [keys[1], keys[2], keys[3]];
        room.members
            .get_mut(&1)
            .unwrap()
            .life
            .forward_report_targets("deathA", &targets)
            .unwrap();
        for target in &targets[..2] {
            room.members
                .get_mut(&1)
                .unwrap()
                .life
                .report_delivered("deathA", *target);
            assert_eq!(winner(&room, at + Duration::from_secs(8)), None);
        }
        room.members
            .get_mut(&1)
            .unwrap()
            .life
            .report_delivered("deathA", targets[1]);
        assert_eq!(winner(&room, at + Duration::from_secs(8)), None); // duplicate not third
        room.members
            .get_mut(&1)
            .unwrap()
            .life
            .report_delivered("deathA", targets[2]);
        assert_eq!(winner(&room, at + Duration::from_secs(8)), Some(1));
        room.last_blast = Some(at + Duration::from_secs(7));
        assert_eq!(winner(&room, at + Duration::from_secs(30)), None); // old witness
        room.members.get_mut(&2).unwrap().life.apply(
            1,
            &report(1, 21, 2),
            at + Duration::from_secs(8),
            room.last_blast,
        );
        assert_eq!(winner(&room, at + Duration::from_millis(14999)), None);
        assert_eq!(winner(&room, at + Duration::from_secs(15)), Some(1));
        kill(&mut room, 1, at + Duration::from_secs(16));
        kill(&mut room, 3, at + Duration::from_secs(16));
        assert_eq!(winner(&room, at + Duration::from_secs(30)), None); // unsupported all-dead
    }
}

#[cfg(test)]
mod fixed_team_tests {
    use super::*;
    use crate::room::{EightTeamLayout, Room};
    #[test]
    fn fixed_free_one_seven_uses_cp213_native_accepted_rank_vectors() {
        let teams = [0, 1, 1, 1, 1, 1, 1, 1];
        for (winner, expected) in [
            (
                0,
                "238487c646446d32a2b61a5a4e0800e2f164ad7e0ce3c3cc11e19a507281465b",
            ),
            (
                1,
                "d91afbcfe3d01f6b97448e116c196001d39e4a0e4fd2ab1ca6fce97377a68205",
            ),
        ] {
            // Historical accepted frame body hashes, not encoder-generated goldens.
            assert_eq!(
                crate::sha256_hex(&rank_body(&teams, winner).unwrap()),
                expected
            );
        }
        assert!(rank_body(&[0; 8], 0).is_err());
        assert!(rank_body(&[0, 1, 1, 1], 0).is_err());
    }
    #[test]
    fn one_seven_requires_all_seven_deaths_and_rejects_roster_drift() {
        let mut room = Room::with_capacity(8).unwrap();
        room.set_eight_layout(EightTeamLayout::OneSeven).unwrap();
        let keys: [_; 8] = std::array::from_fn(|i| {
            let k = room.enter(i as u32 + 1, i as u64 + 20, i == 0).unwrap();
            room.setup(k).unwrap();
            if i > 0 {
                room.ready(k).unwrap();
            }
            k
        });
        assert!(!room.balanced_teams());
        assert!(room.fixed_teams_match());
        assert!(room.set_eight_layout(EightTeamLayout::Balanced).is_err());
        let round = room.begin(keys[0]).unwrap(); // Free permits unbalanced teams.
        for k in keys {
            room.ack(k, round).unwrap();
        }
        let at = Instant::now();
        for slot in 1..8 {
            let player = &mut room.members.get_mut(&(slot as u32 + 1)).unwrap().life;
            for (kind, tick) in [(17, 1), (19, 2)] {
                let report = crate::life::Report {
                    subtype: kind,
                    slot,
                    tick,
                    digest: format!("{slot}:{kind}"),
                    forward: None,
                };
                assert!(player.apply(slot, &report, at, None).accepted);
            }
            assert_eq!(winner(&room, at + Duration::from_secs(20)), None);
        }
        let witness = crate::life::Report {
            subtype: 21,
            slot: 0,
            tick: 1,
            digest: "current-A".into(),
            forward: None,
        };
        room.members.get_mut(&1).unwrap().life.apply(
            0,
            &witness,
            at + Duration::from_secs(1),
            None,
        );
        assert_eq!(winner(&room, at + Duration::from_secs(8)), Some(0));
        // A roster change must never be accepted as the same configured team family.
        room.members.get_mut(&8).unwrap().team = 0;
        assert_eq!(winner(&room, at + Duration::from_secs(20)), None);
        assert!(
            Room::with_capacity(4)
                .unwrap()
                .set_eight_layout(EightTeamLayout::OneSeven)
                .is_err()
        );
    }

    #[test]
    fn coop_single_team_emits_all_dead_only_when_every_player_is_dead() {
        let mut room = Room::with_capacity(8).unwrap();
        room.round_roster = crate::rules::RoundRoster::Players;
        room.set_allow_coop_single_team_start(true);
        let a = room.enter(1, 10, true).unwrap();
        let b = room.enter(2, 11, false).unwrap();
        room.setup(a).unwrap();
        room.setup(b).unwrap();
        room.ready(b).unwrap();
        let round = room.begin(a).unwrap();
        room.ack(a, round).unwrap();
        room.ack(b, round).unwrap();
        assert!(room.coop_single_team_round_active());

        let at = Instant::now();
        for (kind, tick) in [(17, 100), (19, 101)] {
            let r = crate::life::Report {
                subtype: kind,
                slot: 0,
                tick,
                digest: format!("0:{kind}:{tick}"),
                forward: None,
            };
            assert!(
                room.members
                    .get_mut(&1)
                    .unwrap()
                    .life
                    .apply(0, &r, at, None)
                    .accepted
            );
        }
        let witness = crate::life::Report {
            subtype: 21,
            slot: 1,
            tick: 102,
            digest: "1:21:102".into(),
            forward: None,
        };
        room.members.get_mut(&2).unwrap().life.apply(
            1,
            &witness,
            at + Duration::from_secs(1),
            None,
        );
        // One survivor on team 0 must never trigger a PvP team win in co-op.
        assert_eq!(outcome(&room, at + Duration::from_secs(20)), None);

        for (kind, tick) in [(17, 103), (19, 104)] {
            let r = crate::life::Report {
                subtype: kind,
                slot: 1,
                tick,
                digest: format!("1:{kind}:{tick}"),
                forward: None,
            };
            assert!(
                room.members
                    .get_mut(&2)
                    .unwrap()
                    .life
                    .apply(1, &r, at + Duration::from_secs(2), None)
                    .accepted
            );
        }
        assert_eq!(outcome(&room, at + Duration::from_secs(9)), None);
        assert_eq!(
            outcome(&room, at + Duration::from_secs(10)),
            Some(Outcome::AllDead)
        );
    }

    #[test]
    fn coop_single_team_victory_emits_after_two_second_grace_while_players_alive() {
        let mut room = Room::with_capacity(8).unwrap();
        room.round_roster = crate::rules::RoundRoster::Players;
        room.set_allow_coop_single_team_start(true);
        room.set_emit_f3_spawn_203_204(true);
        let a = room.enter(1, 10, true).unwrap();
        let b = room.enter(2, 11, false).unwrap();
        room.setup(a).unwrap();
        room.setup(b).unwrap();
        room.ready(b).unwrap();
        let round = room.begin(a).unwrap();
        room.ack(a, round).unwrap();
        room.ack(b, round).unwrap();
        room.set_f3_boss_hp(Some(2));

        let at = Instant::now();
        assert!(!room.damage_f3_boss(1, at));
        assert_eq!(outcome(&room, at + Duration::from_secs(5)), None);
        assert!(room.damage_f3_boss(1, at + Duration::from_secs(1)));
        assert_eq!(outcome(&room, at + Duration::from_millis(2999)), None);
        assert_eq!(
            outcome(&room, at + Duration::from_secs(3)),
            Some(Outcome::CoopVictory)
        );
        assert_eq!(winner(&room, at + Duration::from_secs(3)), None);
    }

    #[test]
    fn pvp_round_timeout_draw_settles_stalemate_even_with_multiple_teams_alive() {
        let mut room = Room::with_capacity(8).unwrap();
        room.round_roster = crate::rules::RoundRoster::Players;
        let mut members = Vec::new();
        for index in 0..3 {
            let key = room
                .enter(index as u32 + 1, index as u64 + 10, index == 0)
                .unwrap();
            room.setup(key).unwrap();
            room.members.get_mut(&key.identity).unwrap().team = index as u8;
            if index > 0 {
                room.ready(key).unwrap();
            }
            members.push(key);
        }
        let round = room.begin(members[0]).unwrap();
        for key in members {
            room.ack(key, round).unwrap();
        }
        let armed = room.armed_at.expect("armed_at set on Phase::Armed");
        assert_eq!(
            outcome(
                &room,
                armed + PVP_ROUND_TIMEOUT_DRAW - Duration::from_secs(1)
            ),
            None
        );
        assert_eq!(
            outcome(&room, armed + PVP_ROUND_TIMEOUT_DRAW),
            Some(Outcome::TimedDraw)
        );
    }

    #[test]
    fn simultaneous_trap_waits_for_pop_into_draw_or_escape_into_win() {
        let (mut room, members) = tests::managed_armed(2);
        let at = room.armed_at.expect("armed_at");
        // Both players trapped (`17`) simultaneously!
        for (slot, m) in members.iter().enumerate() {
            let p = &mut room.members.get_mut(&m.identity).unwrap().life;
            assert!(
                p.apply(slot as u8, &tests::report(slot as u8, 17, 100), at, None)
                    .accepted
            );
        }
        // Player 0 pops dead (`19`) first while Player 1 is STILL trapped (`17`).
        let p0 = &mut room.members.get_mut(&members[0].identity).unwrap().life;
        assert!(
            p0.apply(
                0,
                &tests::report(0, 19, 101),
                at + Duration::from_millis(200),
                None
            )
            .accepted
        );
        // Must NOT award Player 1 a premature win during trap window!
        let p1 = &mut room.members.get_mut(&members[1].identity).unwrap().life;
        assert!(
            p1.apply(
                1,
                &tests::report(1, 21, 102),
                at + Duration::from_secs(3),
                None
            )
            .accepted
        );
        assert_eq!(outcome(&room, at + Duration::from_secs(3)), None);
        // If Player 1 ALSO pops dead (`19`), result MUST be AllDead (Draw)!
        let p1 = &mut room.members.get_mut(&members[1].identity).unwrap().life;
        assert!(
            p1.apply(
                1,
                &tests::report(1, 19, 103),
                at + Duration::from_millis(500),
                None
            )
            .accepted
        );
        assert_eq!(
            outcome(&room, at + Duration::from_secs(9)),
            Some(Outcome::AllDead)
        );
    }
}
