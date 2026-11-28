use kr_service::f3_monaction_relay::{
    ActorLoss, ActorSlot, BombDamage, MAX_ACTORS, MonAction204, MonActionRelay, MonHost, Phase,
    RelayError, Spawn203, StagePlan, StageTransition180,
};
use kr_service::f3_pve_runtime::{MAX_MONSTER_HP, MAX_MONSTERS_PER_WAVE, MAX_WAVES};

const ROUND: u64 = 42;
const STAGE: u8 = 3;
// Deliberately in neither slot order nor actor ID order.
const ROSTER: [ActorSlot; 3] = [actor(15, 7), actor(99, 1), actor(80, 4)];

const fn actor(actor_id: u32, slot: u8) -> ActorSlot {
    ActorSlot { actor_id, slot }
}

fn plan(wave_count: u16, boss_required: bool) -> StagePlan {
    StagePlan {
        stage: STAGE,
        wave_count,
        boss_required,
    }
}

fn spawn(object_id: u16, max_hp: u32, boss: bool) -> Spawn203 {
    Spawn203 {
        object_id,
        max_hp,
        boss,
    }
}

fn action(actor_id: u32, host_generation: u64, object_id: u16) -> MonAction204 {
    MonAction204 {
        actor_id,
        round_epoch: ROUND,
        stage: STAGE,
        host_generation,
        object_id,
    }
}

fn hit(actor_id: u32, sequence: u64, object_id: u16, damage: u32) -> BombDamage {
    BombDamage {
        actor_id,
        round_epoch: ROUND,
        stage: STAGE,
        sequence,
        object_id,
        damage,
    }
}

fn active(spawns: &[Spawn203]) -> MonActionRelay {
    let mut relay = MonActionRelay::new(ROUND, &ROSTER).unwrap();
    relay.begin_stage(plan(1, false)).unwrap();
    relay.spawn_wave(STAGE, 1, spawns).unwrap();
    relay
}

#[test]
fn host_election_and_failover_follow_slot_order() {
    let mut relay = active(&[spawn(33, 2, false), spawn(31, 1, false)]);
    assert_eq!(MonHost::OPCODE, 132);
    assert_eq!(
        relay.mon_host(),
        Some(MonHost {
            actor: actor(99, 1),
            generation: 1,
        })
    );
    relay.apply_bomb_damage(hit(15, 1, 31, 1)).unwrap();

    let death = relay.lose_actor(99, ActorLoss::Died).unwrap().unwrap();
    assert_eq!(
        death.event.mon_host,
        Some(MonHost {
            actor: actor(80, 4),
            generation: 2,
        })
    );
    assert_eq!(death.recipients.as_slice(), &[99, 80, 15]);
    assert_eq!(death.event.delegations.len(), 1);
    assert_eq!(death.event.delegations[0].object_id, 33);
    assert_eq!(death.event.delegations[0].owner_slot, 4);
    assert_eq!(
        relay.lose_actor(99, ActorLoss::Died),
        Err(RelayError::InactiveActor)
    );

    let leave = relay.lose_actor(80, ActorLoss::Left).unwrap().unwrap();
    assert_eq!(
        leave.event.mon_host,
        Some(MonHost {
            actor: actor(15, 7),
            generation: 3,
        })
    );
    assert_eq!(leave.recipients.as_slice(), &[99, 15]);
    assert_eq!(leave.event.delegations[0].owner_slot, 7);

    let revoked = relay.lose_actor(15, ActorLoss::Died).unwrap().unwrap();
    assert_eq!(relay.mon_host(), None);
    assert_eq!(revoked.event.mon_host, None);
    assert!(revoked.event.delegations.is_empty());
    assert_eq!(
        relay.relay_mon_action(action(15, 3, 33)),
        Err(RelayError::NoHost)
    );
    assert_eq!(relay.lose_actor(99, ActorLoss::Left), Ok(None));
    assert_eq!(
        relay.lose_actor(80, ActorLoss::Left),
        Err(RelayError::UnknownActor)
    );
}

#[test]
fn non_host_and_stale_actions_do_not_change_the_state() {
    let mut relay = active(&[spawn(22, 6, true)]);
    assert_eq!(
        relay.relay_mon_action(action(80, 1, 22)),
        Err(RelayError::NotHost)
    );
    assert_eq!(
        relay.relay_mon_action(action(42, 1, 22)),
        Err(RelayError::UnknownActor)
    );
    assert_eq!(
        relay.relay_mon_action(action(99, 1, 21)),
        Err(RelayError::UnknownMonster)
    );
    assert_eq!(
        relay.relay_mon_action(MonAction204 {
            round_epoch: ROUND - 1,
            ..action(99, 1, 22)
        }),
        Err(RelayError::StaleRound)
    );
    assert_eq!(
        relay.relay_mon_action(MonAction204 {
            stage: STAGE - 1,
            ..action(99, 1, 22)
        }),
        Err(RelayError::InvalidStage)
    );
    assert_eq!(relay.lose_actor(15, ActorLoss::Left), Ok(None));
    assert_eq!(relay.mon_host().unwrap().generation, 1);
    relay.lose_actor(99, ActorLoss::Died).unwrap();
    assert_eq!(
        relay.relay_mon_action(action(80, 1, 22)),
        Err(RelayError::StaleHostGeneration)
    );
    assert_eq!(
        relay.relay_mon_action(action(99, 2, 22)),
        Err(RelayError::NotHost)
    );
    let accepted = relay.relay_mon_action(action(80, 2, 22)).unwrap();
    assert_eq!(accepted.recipients.as_slice(), &[99, 80]);
    assert_eq!(accepted.event.opcode, 204);
    assert_eq!(accepted.event.object_id, 22);
    assert_eq!(accepted.event.owner_slot, 4);
    assert_eq!(relay.monster(22).unwrap().hp, 6);
    assert_eq!(
        relay.phase(),
        Phase::Active {
            stage: STAGE,
            wave: 1
        }
    );
}

#[test]
fn boss_stage_clears_once_after_final_wave_is_defeated() {
    let mut relay = MonActionRelay::new(ROUND, &ROSTER).unwrap();
    relay.begin_stage(plan(2, true)).unwrap();
    relay.spawn_wave(STAGE, 1, &[spawn(9, 1, false)]).unwrap();
    assert_eq!(
        relay.spawn_wave(STAGE, 2, &[spawn(20, 11, true)]),
        Err(RelayError::InvalidTransition)
    );
    assert!(
        relay
            .apply_bomb_damage(hit(80, 1, 9, 1))
            .unwrap()
            .transition
            .is_none()
    );
    assert_eq!(
        relay.phase(),
        Phase::AwaitingWave {
            stage: STAGE,
            wave: 2
        }
    );
    assert_eq!(
        relay.spawn_wave(STAGE, 2, &[spawn(18, 3, false)]),
        Err(RelayError::BossRequired)
    );
    assert!(relay.monster(18).is_none());
    let spawns = [spawn(20, 11, true), spawn(18, 3, false)];
    let batch = relay.spawn_wave(STAGE, 2, &spawns).unwrap();
    assert_eq!(
        batch
            .event
            .iter()
            .map(|event| event.object_id)
            .collect::<Vec<_>>(),
        [20, 18]
    );
    assert_eq!(
        relay.relay_mon_action(action(99, 1, 9)),
        Err(RelayError::MonsterDefeated)
    );

    let partial = relay.apply_bomb_damage(hit(80, 2, 20, 4)).unwrap();
    assert_eq!(partial.remaining_hp, 7);
    assert!(partial.transition.is_none());
    let mob = relay.apply_bomb_damage(hit(80, 3, 18, 3)).unwrap();
    assert!(mob.transition.is_none());
    let lethal = relay.apply_bomb_damage(hit(80, 4, 20, 10)).unwrap();
    assert_eq!(lethal.remaining_hp, 0);
    let boss = relay.monster(20).unwrap();
    assert!(boss.boss && boss.defeated());
    assert_eq!(boss.max_hp, 11);

    let transition = lethal.transition.unwrap();
    assert_eq!(StageTransition180::OPCODE, 180);
    assert_eq!(transition.event.cleared_stage, STAGE);
    assert_eq!(transition.recipients.as_slice(), &[99, 80, 15]);
    assert_eq!(relay.phase(), Phase::Cleared { stage: STAGE });
    assert_eq!(
        relay.apply_bomb_damage(hit(80, 4, 20, 10)),
        Err(RelayError::InvalidTransition)
    );
    assert_eq!(
        relay.begin_stage(plan(1, false)),
        Err(RelayError::InvalidStage)
    );

    let next_stage = STAGE + 1;
    relay
        .begin_stage(StagePlan {
            stage: next_stage,
            ..plan(1, false)
        })
        .unwrap();
    assert!(relay.monster(20).is_none());
    relay.spawn_wave(next_stage, 1, &spawns).unwrap();
    assert_eq!(
        relay.relay_mon_action(action(99, 1, 20)),
        Err(RelayError::InvalidStage)
    );
    assert_eq!(
        relay.apply_bomb_damage(hit(80, 5, 20, 10)),
        Err(RelayError::InvalidStage)
    );
    assert_eq!(relay.monster(20).unwrap().hp, 11);
}

#[test]
fn boss_defeat_does_not_skip_surviving_monsters() {
    let mut relay = active(&[spawn(9, 1, true), spawn(20, 1, false)]);
    assert!(
        relay
            .apply_bomb_damage(hit(99, 1, 9, 1))
            .unwrap()
            .transition
            .is_none()
    );
    assert_eq!(
        relay.apply_bomb_damage(hit(99, 2, 9, 1)),
        Err(RelayError::MonsterDefeated)
    );
    assert!(
        relay
            .apply_bomb_damage(hit(99, 2, 20, 1))
            .unwrap()
            .transition
            .is_some()
    );
}

#[test]
fn damage_rejects_unknown_inactive_and_replayed_inputs_without_consuming_sequence() {
    let mut relay = active(&[spawn(20, 4, false)]);
    relay.lose_actor(15, ActorLoss::Died).unwrap();
    assert_eq!(
        relay.apply_bomb_damage(hit(100, 1, 20, 1)),
        Err(RelayError::UnknownActor)
    );
    assert_eq!(
        relay.apply_bomb_damage(hit(15, 1, 20, 1)),
        Err(RelayError::InactiveActor)
    );
    assert_eq!(
        relay.apply_bomb_damage(hit(80, 9, 0, 1)),
        Err(RelayError::UnknownMonster)
    );
    assert_eq!(
        relay.apply_bomb_damage(hit(80, 9, 20, 0)),
        Err(RelayError::InvalidDamage)
    );
    assert_eq!(
        relay.apply_bomb_damage(BombDamage {
            round_epoch: ROUND + 1,
            ..hit(80, 9, 20, 1)
        }),
        Err(RelayError::StaleRound)
    );
    assert_eq!(
        relay
            .apply_bomb_damage(hit(80, 1, 20, 1))
            .unwrap()
            .remaining_hp,
        3
    );
    assert_eq!(
        relay.apply_bomb_damage(hit(80, 1, 20, 1)),
        Err(RelayError::StaleDamageSequence)
    );
    assert_eq!(relay.monster(20).unwrap().hp, 3);
}

#[test]
fn spawn_validation_is_atomic_and_stage_object_ids_cannot_be_reused() {
    let mut relay = MonActionRelay::new(ROUND, &ROSTER).unwrap();
    assert_eq!(
        relay.begin_stage(plan(MAX_WAVES + 1, false)),
        Err(RelayError::InvalidWave)
    );
    relay.begin_stage(plan(2, false)).unwrap();
    assert_eq!(
        relay.spawn_wave(STAGE, 2, &[spawn(9, 1, false)]),
        Err(RelayError::InvalidWave)
    );
    for invalid in [
        spawn(0, 1, false),
        spawn(8, 0, false),
        spawn(8, MAX_MONSTER_HP + 1, false),
    ] {
        assert_eq!(
            relay.spawn_wave(STAGE, 1, &[spawn(9, 1, false), invalid]),
            Err(RelayError::InvalidSpawn)
        );
        assert!(relay.monster(9).is_none());
    }
    assert_eq!(
        relay.spawn_wave(STAGE, 1, &[]),
        Err(RelayError::InvalidSpawn)
    );
    let oversized = [spawn(9, 1, false); MAX_MONSTERS_PER_WAVE + 1];
    assert_eq!(
        relay.spawn_wave(STAGE, 1, &oversized),
        Err(RelayError::InvalidSpawn)
    );
    let duplicate = [spawn(9, 1, false); 2];
    assert_eq!(
        relay.spawn_wave(STAGE, 1, &duplicate),
        Err(RelayError::DuplicateMonster)
    );

    relay.spawn_wave(STAGE, 1, &duplicate[..1]).unwrap();
    relay.apply_bomb_damage(hit(99, 1, 9, 1)).unwrap();
    assert_eq!(
        relay.spawn_wave(STAGE, 2, &duplicate[..1]),
        Err(RelayError::DuplicateMonster)
    );
    assert!(relay.monster(9).unwrap().defeated());
    assert_eq!(
        relay.phase(),
        Phase::AwaitingWave {
            stage: STAGE,
            wave: 2
        }
    );
}

#[test]
fn roster_rejects_invalid_entries_and_bounds_broadcasts_to_eight_slots() {
    assert!(matches!(
        MonActionRelay::new(0, &ROSTER),
        Err(RelayError::InvalidRoundEpoch)
    ));
    for invalid in [
        &[][..],
        &[actor(0, 1)],
        &[actor(1, MAX_ACTORS as u8)],
        &[actor(1, 0), actor(2, 0)],
        &[actor(1, 0), actor(1, 1)],
    ] {
        assert!(matches!(
            MonActionRelay::new(ROUND, invalid),
            Err(RelayError::InvalidRoster)
        ));
    }
    let actors = std::array::from_fn::<_, MAX_ACTORS, _>(|index| {
        let slot = (MAX_ACTORS - 1 - index) as u8;
        actor(30 + u32::from(slot), slot)
    });
    let mut relay = MonActionRelay::new(ROUND, &actors).unwrap();
    relay.begin_stage(plan(1, false)).unwrap();
    let broadcast = relay.spawn_wave(STAGE, 1, &[spawn(9, 1, false)]).unwrap();
    assert_eq!(
        broadcast.recipients.as_slice(),
        &[30, 31, 32, 33, 34, 35, 36, 37]
    );
    assert_eq!(broadcast.event[0].owner_slot, 0);
}
