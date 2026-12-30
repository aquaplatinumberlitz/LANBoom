//! Placement and motion within packet_owned's existing room lock.
//! Some(observation) returns immediately, discarding the candidate room.
//! None leaves publication and queued deliveries to the caller.
use super::*;

impl Session {
    pub(super) fn place_bomb(
        &self,
        r: &Runtime,
        next: &mut Room,
        body: &[u8],
        effects: &mut Vec<(u32, Batch)>,
        bomb: &mut Option<BombObservation>,
    ) -> io::Result<Option<Observation>> {
        let map_allows_bombs = rules::RoomRules::map_allows_bombs(next.terrain.as_ref());
        if map_allows_bombs && r.rules.bomb == rules::BombPolicy::Disabled {
            return Err(err("four-player gameplay not ported"));
        }
        let member = r.member(self.identity, self.connection)?;
        let request =
            match bombs::Request::parse_with_remote(body, r.rules.item_policy.f1b_remote_drill()) {
                Ok(req) => req,
                Err(_) if r.rules.c2_c3.utilities => {
                    return Ok(Some(Observation {
                        soft_guard_ignored: Some(("bomb118_parse", 118, body.len(), None)),
                        soft_guard_hex: Some(
                            body.iter().take(32).map(|b| format!("{b:02x}")).collect(),
                        ),
                        ..Observation::default()
                    }));
                }
                Err(error) => return Err(error),
            };
        if !map_allows_bombs {
            return Ok(Some(Observation {
                bomb: Some(BombObservation {
                    accepted: false,
                    id: None,
                    reason: "map_bombs_disabled",
                }),
                ..Observation::default()
            }));
        }
        let wrong_profile_power = if r.rules.item_policy.enabled() {
            next.members[&self.identity]
                .item_stats
                .is_none_or(|stats| stats.power != request.power())
        } else if let Some(profile) = &r.managed_round {
            if let Some(catalog) = &profile.characters {
                catalog
                    .get(
                        member
                            .character
                            .ok_or_else(|| err("missing chosen character"))?,
                    )?
                    .power
                    != request.power()
            } else {
                profile.limits.power.get(usize::from(member.slot)) != Some(&request.power())
            }
        } else {
            false
        };
        let now = Instant::now();
        let member_action_locked = if next.emu_item_timing {
            let timing = &mut next
                .members
                .get_mut(&self.identity)
                .expect("current bomb actor")
                .item_timing;
            let _ = timing.poll_spring_landing(now);
            timing.action_locked(now)
        } else {
            false
        };
        let start_gate = next.armed_at.is_some_and(|armed| {
            armed.elapsed()
                < std::time::Duration::from_millis(crate::battle_clock::ROUND_START_FREEZE_MS)
        });
        let result = if next.full_game_fast_timing
            && start_gate
            && matches!(next.phase, Phase::Armed { .. })
        {
            // Do not let a 2600 ms fuse expire while the bot brain is still in
            // its 3 s spawn freeze.  This also keeps human pre-GO prediction
            // from creating a real server-side bomb.
            Err("round_start_freeze")
        } else if wrong_profile_power {
            Err("unsupported_profile_power")
        } else if r.managed_round.is_none()
            && ((next.capacity() == 4 && request.power() != 1)
                || (next.capacity() == 8
                    && request.power() != [1, 1, 1, 1, 1, 1, 2, 2][usize::from(member.slot)]))
        {
            Err("unsupported_four_power")
        } else if matches!(next.phase, Phase::Armed { .. })
            && next.members[&self.identity].life.death.is_some()
        {
            Err("dead_owner")
        } else if matches!(next.phase, Phase::Armed { .. }) && member_action_locked {
            // emu_choice: block bomb placement while airborne (Spring) or in post-rescue release lock.
            Err("item_action_locked")
        } else if let Phase::Armed { round } = next.phase {
            let roster: Vec<_> = next.members.values().map(|m| m.key).collect();
            let capacity = next.bomb_capacity[usize::from(member.slot)];
            let captain_team_eliminated = next.captain_team_eliminated(member.team);
            let cancel_on_map = r.bomb_cancellation_cells().is_some_and(|cells| {
                let (row, column) = request.cell();
                cells.contains(row, column)
            });
            if request.remote()
                && (next.members[&self.identity].life.blocked_pickup()
                    || !next
                        .pickups
                        .has_action_charge(round, member.key, wire::REMOTE_BOMB_KIND))
            {
                Err("remote_bomb_ineligible")
            } else if r.rules.item_policy.enabled() {
                let stats = member
                    .item_stats
                    .ok_or_else(|| err("missing current item stats"))?;
                next.bombs.admit(
                    round,
                    member.key,
                    member.slot,
                    &request,
                    &roster,
                    bombs::Admission {
                        limits: bombs::Limits {
                            capacity,
                            maximum_power: stats.maximum_power,
                        },
                        cancel_on_map,
                        captain_team_eliminated,
                        solo: next.single_bomb_recipient(),
                    },
                )?
            } else {
                next.bombs.admit(
                    round,
                    member.key,
                    member.slot,
                    &request,
                    &roster,
                    bombs::Admission {
                        limits: bombs::Limits {
                            capacity,
                            maximum_power: 2,
                        },
                        cancel_on_map,
                        captain_team_eliminated,
                        solo: next.single_bomb_recipient(),
                    },
                )?
            }
        } else {
            Err("inactive_round")
        };
        match result {
            Err(reason) => {
                if let Some(kind) = match reason {
                    "owner_capacity_reserved" => {
                        Some(crate::battle_telemetry::SyncAuditKind::BombPoolFull)
                    }
                    "round_key_mismatch" | "slot_mismatch" | "action_actor_mismatch" => {
                        Some(crate::battle_telemetry::SyncAuditKind::BombTokenMismatch)
                    }
                    _ => None,
                } {
                    next.sync_audit
                        .record(crate::battle_telemetry::SyncAuditEvent {
                            kind,
                            slot: Some(member.slot),
                            opcode: Some(118),
                            detail: body.len() as u32,
                        });
                }
                // KR predicts locally before 159. A rejected placement can
                // otherwise occupy the owner's slot until the round ends.
                // Never undo an accepted serial on a duplicate or stale request.
                if let Phase::Armed { round } = next.phase
                    && r.rules.c2_c3.utilities
                    && !request.remote()
                    && matches!(
                        reason,
                        "occupied_cell"
                            | "owner_capacity_reserved"
                            | "motion_path_reserved"
                            | "captain_team_eliminated"
                            | "round_start_freeze"
                    )
                {
                    effects.push((
                        member.key.identity,
                        Runtime::member_batch(
                            member.key,
                            Some(round),
                            0,
                            vec![("cancel160".into(), packet(160, request.cancel160()?))],
                        ),
                    ));
                }
                *bomb = Some(BombObservation {
                    accepted: false,
                    id: None,
                    reason,
                })
            }
            Ok(bombs::Placement::Cancelled) => {
                *bomb = Some(BombObservation {
                    accepted: false,
                    id: None,
                    reason: "map_cell_cancelled",
                });
            }
            Ok(bombs::Placement::Allocated(ticket)) => {
                if let Some(terrain) = &mut next.terrain
                    && terrain.place(request.terrain_bomb(ticket.id)).is_err()
                {
                    // Discard every candidate allocation/serial/reservation.
                    return Ok(Some(Observation {
                        bomb: Some(BombObservation {
                            accepted: false,
                            id: None,
                            reason: "terrain_placement",
                        }),
                        ..Observation::default()
                    }));
                }
                if request.remote()
                    && !next.pickups.take_action_charge(
                        ticket.round,
                        member.key,
                        wire::REMOTE_BOMB_KIND,
                    )
                {
                    if r.rules.c2_c3.utilities {
                        return Ok(Some(Observation {
                            bomb: Some(BombObservation {
                                accepted: false,
                                id: None,
                                reason: "remote_charge_missing",
                            }),
                            soft_guard_ignored: Some((
                                "remote_charge_missing",
                                118,
                                body.len(),
                                Some(wire::REMOTE_BOMB_KIND),
                            )),
                            ..Observation::default()
                        }));
                    }
                    return Err(err("remote bomb charge disappeared"));
                }
                let spawn = packet(159, request.spawn159(ticket.id)?);
                let blast = (!request.remote())
                    .then(|| bombs::explode158(ticket.id).map(|b| packet(158, b)))
                    .transpose()?;
                let (b_row, b_col) = request.cell();
                let coloring_replies: Vec<(String, Reply)> =
                    if next.f2_special_mode() == Some(SpecialMode::Coloring) {
                        next.paint_f2_coloring_blast(
                            ticket.round,
                            member.team,
                            (b_row.min(12)) as u8,
                            (b_col.min(14)) as u8,
                            request.power(),
                        )?
                        .into_iter()
                        .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                        .collect()
                    } else {
                        Vec::new()
                    };
                let ai_s2_defeat205: Option<Reply> = if r.room_mode() == Some(33)
                    && next.monsters.is_none()
                    && b_row.abs_diff(4) + b_col.abs_diff(4) <= 6
                    && next.coop_single_team_round_active()
                    && next.damage_f3_boss(1, Instant::now())
                {
                    Some(packet(
                        wire::f3_pve::RemoveSyncObject205::OPCODE,
                        wire::f3_pve::RemoveSyncObject205::new(1, 0, 0)
                            .encode()
                            .map_err(io::Error::other)?,
                    ))
                } else {
                    None
                };
                for peer in Runtime::transport_representatives(next.members.values()) {
                    let mut immediate_pkts = vec![("bomb159".into(), spawn.clone())];
                    immediate_pkts.extend(coloring_replies.clone());
                    if let Some(ref remove205) = ai_s2_defeat205 {
                        immediate_pkts.push(("boss_defeat205".into(), remove205.clone()));
                    }
                    let mut immediate =
                        Runtime::member_batch(peer.key, Some(ticket.round), 0, immediate_pkts);
                    immediate.subject = (!next.player_round()).then_some(member.key);
                    effects.push((peer.key.identity, immediate));
                    if let Some(blast) = &blast {
                        let fuse_ms = bombs::DEFAULT_BOMB_FUSE_MS;
                        let mut due = Runtime::member_batch(
                            peer.key,
                            Some(ticket.round),
                            fuse_ms,
                            vec![("bomb158".into(), blast.clone())],
                        );
                        due.guard = Guard::Bomb {
                            member: peer.key,
                            ticket: ticket.clone(),
                        };
                        due.subject = (!next.player_round()).then_some(member.key);
                        due.bomb_complete = Some((ticket.clone(), peer.key));
                        due.bomb_partner = next
                            .members
                            .values()
                            .find(|m| m.key != peer.key && m.key.connection == peer.key.connection)
                            .map(|m| m.key);
                        effects.push((peer.key.identity, due));
                    }
                }
                *bomb = Some(BombObservation {
                    accepted: true,
                    id: Some(ticket.id),
                    reason: "accepted",
                });
            }
        }
        Ok(None)
    }

    pub(super) fn move_bomb(
        &self,
        r: &Runtime,
        next: &mut Room,
        body: &[u8],
        effects: &mut Vec<(u32, Batch)>,
        bomb: &mut Option<BombObservation>,
    ) -> io::Result<Option<Observation>> {
        let member = r.member(self.identity, self.connection)?;
        let request = wire::BombAction119::decode(body)?;
        let motion = request.motion;
        let shoe = motion.selector > 3;
        let result = if if shoe {
            !r.rules.item_policy.shoe()
        } else {
            !r.rules.item_policy.punch()
        } {
            Err("motion_disabled")
        } else if shoe && !member.shoe {
            Err("missing_shoe")
        } else if !shoe && !member.punch {
            Err("missing_punch")
        } else if member.life.blocked_pickup() {
            Err("report_ineligible")
        } else if let Phase::Armed { round } = next.phase {
            if shoe {
                next.bombs
                    .move_shoe(round, member.key, member.slot, request, Instant::now())
            } else {
                next.bombs
                    .move_punch(round, member.key, member.slot, request, Instant::now())
            }
        } else {
            Err("inactive_round")
        };
        match result {
            Err(reason) => {
                *bomb = Some(BombObservation {
                    accepted: false,
                    id: None,
                    reason,
                })
            }
            Ok(ticket) => {
                let target = (motion.target_row, motion.target_column);
                let forbidden = r.bomb_cancellation_cells().is_some_and(|cells| {
                    if shoe {
                        bombs::motion_cells(motion)
                            .into_iter()
                            .any(|(row, column)| cells.contains(u16::from(row), u16::from(column)))
                    } else if matches!(motion.selector, 0 | 2) {
                        // Horizontal Punch reserves every possible column
                        // while its wrapped native path remains unmeasured.
                        (0..15).any(|column| cells.contains(u16::from(target.0), column))
                    } else {
                        // Vertical Punch can wrap too: quarantine the
                        // entire column, including cancellation cells.
                        (0..13).any(|row| cells.contains(row, u16::from(target.1)))
                    }
                });
                if forbidden
                    || next.terrain.as_mut().is_none_or(|terrain| {
                        let source = (motion.source_row, motion.source_column);
                        if shoe {
                            terrain.move_shoe(ticket.round, ticket.id, source, target)
                        } else {
                            terrain.move_bomb(ticket.round, ticket.id, source, target)
                        }
                        .is_err()
                    })
                {
                    // Discard the candidate ledger change together with terrain.
                    return Ok(Some(Observation {
                        bomb: Some(BombObservation {
                            accepted: false,
                            id: None,
                            reason: "motion_terrain",
                        }),
                        ..Observation::default()
                    }));
                }
                let reply = packet(162, motion.encode()?);
                let activated = packet(138, wire::bomb_state138(ticket.id, 1, 0)?);
                let blast = packet(158, bombs::explode158(ticket.id)?);
                for peer in next.members.values() {
                    let mut batch = Runtime::member_batch(
                        peer.key,
                        Some(ticket.round),
                        0,
                        vec![("bomb162".into(), reply.clone())],
                    );
                    // In player rounds an admitted bomb remains in the
                    // current allocation after its actor departs, just as
                    // spawn159/deadline158 do. Dropping only motion162
                    // would leave the peer at the old terrain root.
                    batch.subject = (!next.player_round()).then_some(member.key);
                    // Even if the actor remains, a retired allocation cannot
                    // deliver an old motion to a recipient or later round.
                    batch.guard = Guard::Bomb {
                        member: peer.key,
                        ticket: ticket.clone(),
                    };
                    effects.push((peer.key.identity, batch));

                    // BnbEmu keeps a launched/moved bomb inactive for at least
                    // 600 ms, then gives it a 2 s landing fuse. The old
                    // placement deadline carries the previous ticket revision
                    // and is rejected by the ledger after move_action().
                    let mut activation = Runtime::member_batch(
                        peer.key,
                        Some(ticket.round),
                        bombs::LAUNCHED_BOMB_ACTIVATION_DELAY_MS,
                        vec![("bomb_state138_active".into(), activated.clone())],
                    );
                    activation.subject = (!next.player_round()).then_some(member.key);
                    activation.guard = Guard::Bomb {
                        member: peer.key,
                        ticket: ticket.clone(),
                    };
                    effects.push((peer.key.identity, activation));

                    let mut due = Runtime::member_batch(
                        peer.key,
                        Some(ticket.round),
                        bombs::LAUNCHED_BOMB_ACTIVATION_DELAY_MS + bombs::DEFAULT_LANDING_FUSE_MS,
                        vec![("bomb158_landing".into(), blast.clone())],
                    );
                    due.subject = (!next.player_round()).then_some(member.key);
                    due.guard = Guard::Bomb {
                        member: peer.key,
                        ticket: ticket.clone(),
                    };
                    due.bomb_complete = Some((ticket.clone(), peer.key));
                    due.bomb_partner = next
                        .members
                        .values()
                        .find(|m| m.key != peer.key && m.key.connection == peer.key.connection)
                        .map(|m| m.key);
                    effects.push((peer.key.identity, due));
                }
                *bomb = Some(BombObservation {
                    accepted: true,
                    id: Some(ticket.id),
                    reason: "accepted_motion",
                });
            }
        }
        Ok(None)
    }
}
