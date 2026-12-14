//! Map-owned monster setup, host motion relay and hit updates.
//! The caller owns the room lock and publishes the staged effects.
use super::*;

pub(super) const F3_MONHOST_MAX_PAYLOAD: usize = 4096;

pub(super) fn is_f3_probe_opcode(opcode: u32) -> bool {
    matches!(opcode, 129 | 130 | 132 | 180 | 186..=188 | 199 | 203..=205 | 306)
}

pub(super) fn f3_monhost_132() -> io::Result<Reply> {
    use kr_wire::kr00967::f3_pve::{MonActionStep132Candidate, MonActionStep132Payload};

    let body = MonActionStep132Candidate {
        session_or_owner: 0,
        object_id: 1,
        payload: MonActionStep132Payload::Kind1(0),
    }
    .encode()
    .map_err(io::Error::other)?;
    Ok(packet(132, body))
}

pub(super) fn is_f3_pve_map(map: Option<(u16, &[u8])>) -> bool {
    let Some((_, name)) = map else {
        return false;
    };
    name.starts_with(b"Mon")
        || name.starts_with(b"Fm_Mon")
        || name.starts_with(b"Fm_AIBtl")
        || matches!(name, b"PopcadeB01" | b"PopcadeC01" | b"Zzolman01")
}

pub(super) fn f3_spawn_selector_and_key(map: Option<(u16, &[u8])>) -> (i16, u32) {
    match map {
        // p373: 0x1165A10 selector 26 = minigolem (0xF389A0); MonGolem01 class=1 in FxMap.
        Some((501, b"MonGolem01")) => (26, 1),
        // p457: 0x4355D0/0x1165A10 selector 3 = bossmon1; MonWarsBBR class=1 in FxMap.
        Some((774, b"MonWarsBBR")) => (3, 1),
        // p373: 0x1165A10 selector 33 = zzolman (0xF40D30); PopcadeB01/Zzolman01 class=201.
        Some((910, b"PopcadeB01")) | Some((1146, b"Zzolman01")) => (33, 201),
        // Default CGONpcBasicMon fallback for synthetic unit tests / unpinned maps.
        _ => (4, 201),
    }
}

pub(super) fn f3_spawn_pos_and_boss_hp(map: Option<(u16, &[u8])>) -> ((i16, i16), Option<u8>) {
    match map {
        Some((774, b"MonWarsBBR")) => ((6, 6), Some(crate::room::WARS_HP)),

        Some((_, name)) if name.starts_with(b"Fm_AIBtl") => ((4, 4), Some(2)),
        _ => ((4, 4), None),
    }
}

// These objects already exist on the client. Assign AI to the host, never
// spawn an extra object on top of the map (also applies after StageClear).
pub(super) fn map_monsters(
    room: &mut Room,
    map: Option<(u16, &[u8])>,
    host: u8,
) -> io::Result<Option<Vec<Reply>>> {
    use crate::room::{GOLEM_COUNT, MonsterObjective, WARS_HP};
    if !room.coop_single_team_round_active() {
        return Ok(None);
    }
    // KR 00967 FxMap: Pen and Seal have no optional or delayed objects.
    let (count, optional) = match map {
        Some((501, b"MonGolem01")) => (GOLEM_COUNT, 4),
        // IDs cover the active objects, not every XML entry. The four
        // optional bridge stars start before the 24 required purple stars.
        Some((737, b"MonTurtle01")) => (28, 4),
        // The snow columns have 15 initial enemies and six listeners.
        Some((666, b"MonSnowBear07")) => {
            room.set_f3_boss_hp(None);
            room.monsters = Some(MonsterObjective::snow_bear());
            return (0..21)
                .map(|id| f3_delegate_only_204(id, host))
                .collect::<io::Result<Vec<_>>>()
                .map(Some);
        }
        Some((536, b"MonPen01")) => (10, 0),
        Some((623, b"MonSeal01")) => (8, 0),
        Some((774, b"MonWarsBBR")) => {
            room.set_f3_boss_hp(Some(WARS_HP));
            room.monsters = Some(MonsterObjective::Wars);
            return Ok(Some(vec![f3_delegate_only_204(0, host)?]));
        }
        _ => return Ok(None),
    };
    room.set_f3_boss_hp(None);
    room.monsters = Some(MonsterObjective::single_wave(count, optional));
    (0..count)
        .map(|id| f3_delegate_only_204(id, host))
        .collect::<io::Result<Vec<_>>>()
        .map(Some)
}

// Moving ownership must not rerun map_monsters: it resets boss HP and
// reintroduces enemies that were removed before the previous host left.
pub(super) fn transfer_packets(room: &Room) -> io::Result<Vec<(String, Reply)>> {
    use crate::room::MonsterObjective;
    let Some(host) = room.host.and_then(|id| room.members.get(&id)) else {
        return Ok(Vec::new());
    };
    if room.coop_victory.is_some() || !room.coop_single_team_round_active() {
        return Ok(Vec::new());
    }
    let live = match &room.monsters {
        None => return Ok(Vec::new()),
        Some(MonsterObjective::Wars) => 1,
        Some(MonsterObjective::SingleWave { remaining, .. }) => *remaining,
        Some(MonsterObjective::SnowBear { hp }) => {
            let mut mask = 0;
            for (id, &life) in hp.iter().enumerate() {
                // Each column ends with two live, non-damageable listeners.
                if life > 0 || id % 7 >= 5 {
                    mask |= 1 << id;
                }
            }
            mask
        }
    };
    (0..32)
        .filter(|&id| live & (1 << id) != 0)
        .map(|id| {
            Ok((
                "mon-transfer204".into(),
                f3_delegate_only_204(id, host.slot)?,
            ))
        })
        .collect()
}

pub(super) fn f3_delegate_only_204(object_id: u16, owner_slot: u8) -> io::Result<Reply> {
    use wire::f3_monaction::MonActionDelegationCandidate;

    let body = MonActionDelegationCandidate::encode_for_object_id(object_id, owner_slot)
        .map_err(io::Error::other)?;
    Ok(packet(MonActionDelegationCandidate::OPCODE, body))
}

pub(super) fn f3_spawn_203_204_at(
    class_selector: i16,
    def_key: u32,
    pos_x: i16,
    pos_y: i16,
) -> io::Result<[Reply; 2]> {
    use wire::f3_monaction::{MonActionDelegationCandidate, SpawnMonsterCandidate};

    let mut raw = [0u8; 28];
    raw[0..2].copy_from_slice(&pos_x.to_le_bytes());
    raw[2..4].copy_from_slice(&pos_y.to_le_bytes());
    raw[20..24].copy_from_slice(&def_key.to_le_bytes());

    let spawn = SpawnMonsterCandidate::new(0, 1, 0, class_selector, raw);
    let delegation = MonActionDelegationCandidate::new(MonActionDelegationCandidate::OPCODE, 1, 0)
        .map_err(io::Error::other)?;
    Ok([
        packet(
            SpawnMonsterCandidate::OPCODE,
            spawn.encode().map_err(io::Error::other)?,
        ),
        packet(
            delegation.opcode,
            delegation.encode().map_err(io::Error::other)?,
        ),
    ])
}

pub(super) fn start_packets(
    r: &Runtime,
    next: &mut Room,
    map_ref: Option<(u16, &[u8])>,
    host_slot: u8,
) -> io::Result<Vec<(&'static str, Reply)>> {
    Ok(
        if r.emit_f3_spawn_203_204()
            && let Some(packets) = map_monsters(next, map_ref, host_slot)?
        {
            packets.into_iter().map(|p| ("monhost204", p)).collect()
        } else if next.stage_clear.is_some() {
            let first = next.stage_maps[0];
            next.set_f3_boss_hp(Some(first.boss_hp));
            vec![(
                "monhost204",
                f3_delegate_only_204(first.boss_object_id, host_slot)?,
            )]
        } else if r.emit_f3_spawn_203_204() && !next.waiting.ai_battle {
            let should_spawn = r.maps.is_none()
                || matches!(r.room_mode(), Some(14 | 16 | 19 | 22 | 32 | 33))
                || is_f3_pve_map(map_ref);
            if !should_spawn {
                Vec::new()
            } else {
                let (selector, def_key) = f3_spawn_selector_and_key(map_ref);
                let ((pos_x, pos_y), boss_hp) = f3_spawn_pos_and_boss_hp(map_ref);
                if next.coop_single_team_round_active() {
                    next.set_f3_boss_hp(boss_hp);
                }
                if map_ref == Some((774, b"MonWarsBBR")) {
                    vec![("monhost204", f3_delegate_only_204(0, host_slot)?)]
                } else {
                    let [spawn, delegation] = f3_spawn_203_204_at(selector, def_key, pos_x, pos_y)?;
                    vec![("spawn203", spawn), ("monhost204", delegation)]
                }
            }
        } else {
            Vec::new()
        },
    )
}

// Return the reported ID even on a non-lethal hit: the caller must
// persist the damage after the observation budget is exhausted.
pub(super) fn apply_report(
    next: &mut Room,
    member: &Member,
    opcode: u32,
    body: &[u8],
    effects: &mut Vec<(u32, Batch)>,
) -> io::Result<Option<u16>> {
    let armed_round = match next.phase {
        Phase::Armed { round } => Some(round),
        _ => None,
    };
    let relay_label = if next.host == Some(member.key.identity) && armed_round.is_some() {
        match opcode {
            132 if wire::f3_pve::MonActionStep132Candidate::decode(body).is_ok() => {
                Some("mon132_relay")
            }
            180 if wire::f3_pve::MonActionStep180Candidate::decode(body).is_ok() => {
                Some("mon180_relay")
            }
            187 if wire::f3_pve::MonAction187::decode(body).is_ok() => Some("mon187_relay"),
            188 if wire::f3_pve::MonAction188::decode(body).is_ok() => Some("mon188_relay"),
            _ => None,
        }
    } else {
        None
    };
    if let (Some(label), Some(round)) = (relay_label, armed_round) {
        for peer in Runtime::transport_representatives(next.members.values()) {
            if peer.key.identity != member.key.identity {
                effects.push((
                    peer.key.identity,
                    Runtime::member_batch(
                        peer.key,
                        Some(round),
                        0,
                        vec![(label.into(), packet(opcode, body.to_vec()))],
                    ),
                ));
            }
        }
    }
    let map_owned = next.monsters.is_some();
    let boss_hit_object = if armed_round.is_some()
        && next.coop_single_team_round_active()
        && ((!map_owned && next.stage_clear.is_none()) || next.host == Some(member.key.identity))
    {
        match opcode {
            129 => wire::f3_pve::MonStateReport129::decode(body)
                .ok()
                .filter(|r| !map_owned || (r.state_a, r.state_b) == (1, 0))
                .map(|r| r.object_id),
            130 if !map_owned => wire::f3_pve::MonDamageReport130::decode(body)
                .ok()
                .map(|r| r.object_id),
            _ => None,
        }
    } else {
        None
    };
    if let (Some(round), Some(object_id)) = (armed_round, boss_hit_object) {
        let before = next.f3_boss_hp();
        let removed = if map_owned {
            next.monster_hit(object_id, Instant::now())
        } else {
            next.stage_clear
                .as_ref()
                .is_none_or(|stage| next.stage_maps[stage.index].boss_object_id == object_id)
                && next.damage_f3_boss(1, Instant::now())
        };
        let update = if removed {
            let body = wire::f3_pve::RemoveSyncObject205::new(object_id, 0, 0)
                .encode()
                .map_err(io::Error::other)?;
            Some((
                "boss_defeat205",
                packet(wire::f3_pve::RemoveSyncObject205::OPCODE, body),
            ))
        } else if matches!(next.monsters, Some(crate::room::MonsterObjective::Wars))
            && let (Some(old), Some(hp)) = (before, next.f3_boss_hp())
            && hp < old
        {
            let body = wire::f3_pve::wars_hit176(hp).map_err(io::Error::other)?;
            Some(("wars_hit176", packet(176, body)))
        } else {
            None
        };
        if let Some((label, reply)) = update {
            for peer in Runtime::transport_representatives(next.members.values()) {
                effects.push((
                    peer.key.identity,
                    Runtime::member_batch(
                        peer.key,
                        Some(round),
                        0,
                        vec![(label.into(), reply.clone())],
                    ),
                ));
            }
        }
    }
    Ok(boss_hit_object)
}
