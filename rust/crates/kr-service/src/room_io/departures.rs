//! Room departures, forfeits and refreshes for remaining members.
use super::*;

impl Runtime {
    pub(super) fn departure(&self, key: Membership, next: &Room) -> io::Result<Vec<(u32, Batch)>> {
        let departed = self
            .model
            .members
            .get(&key.identity)
            .ok_or_else(|| err("missing departure"))?;
        let remove = packet(107, room_wire::removal(departed)?);
        let mut effects = Vec::new();
        for peer in Self::transport_representatives(next.members.values()) {
            let mut packets = vec![("remove107".into(), remove.clone())];
            for member in next
                .members
                .values()
                .filter(|m| self.room_mode() == Some(12) || m.key.connection == peer.key.connection)
            {
                packets.push((
                    "survivor110".into(),
                    self.slot_for(next, member, next.host)?,
                ));
            }
            effects.push((
                peer.key.identity,
                Self::member_batch(peer.key, None, 0, packets),
            ));
        }
        Ok(effects)
    }

    fn forfeit_departure(
        &self,
        key: Membership,
        next: &Room,
        round: u64,
    ) -> io::Result<Vec<(u32, Batch)>> {
        let departed = self
            .model
            .members
            .get(&key.identity)
            .ok_or_else(|| err("missing forfeit departure"))?;
        let removal = packet(107, room_wire::removal(departed)?);
        let alias = if departed.slot == 0 {
            Template::SlotOneWins175
        } else {
            Template::SlotZeroWins175
        };
        let returning = self.reply(
            Template::Return180,
            Some(wire::selector_reply(
                self.body(Template::Return180),
                180,
                self.selector as u8,
            )?),
        );
        let mut effects = Vec::new();
        for peer in next.members.values() {
            // The existing Python recipe waits12s after EOF, then5s rank and3s
            // return. No fabricated19/death report and no reply to the closed peer.
            for (delay, packets, complete) in [
                (
                    12000,
                    vec![("forfeit175".into(), self.reply(alias, None))],
                    false,
                ),
                (17000, vec![("forfeit180".into(), returning.clone())], false),
                (
                    20000,
                    vec![
                        ("forfeit107".into(), removal.clone()),
                        ("forfeit110".into(), self.slot(peer, next.host)?),
                    ],
                    true,
                ),
            ] {
                let mut batch = Self::member_batch(peer.key, Some(round), delay, packets);
                batch.guard = Guard::Outcome(peer.key, round);
                if complete {
                    batch.outcome_complete = Some((peer.key, round));
                }
                effects.push((peer.key.identity, batch));
            }
        }
        Ok(effects)
    }
    pub(super) fn abort_refresh(&mut self) -> io::Result<()> {
        let Some(job) = self.abort.as_ref() else {
            return Ok(());
        };
        if job.completed
            || job.refresh_queued
            || self.model.members.len() != 3
            || !self
                .model
                .members
                .values()
                .all(|m| job.returned.contains(&m.key) && job.setups.contains(&m.key))
        {
            return Ok(());
        }
        let round = job.round;
        let remove = packet(107, room_wire::removal(&job.departed)?);
        let mut packets = vec![("abort107".into(), remove)];
        for peer in self.model.members.values() {
            packets.push((
                format!("abort110-{}", peer.slot),
                self.slot(peer, self.model.host)?,
            ));
        }
        let mut effects = Vec::new();
        for peer in self.model.members.values() {
            let mut batch = Self::member_batch(peer.key, Some(round), 0, packets.clone());
            batch.guard = Guard::Outcome(peer.key, round);
            batch.outcome_complete = Some((peer.key, round));
            effects.push((peer.key.identity, batch));
        }
        self.publish(self.model.clone(), effects)?;
        self.abort.as_mut().expect("abort job").refresh_queued = true;
        Ok(())
    }
    pub(super) fn detach(&mut self, id: u32, connection: u64) {
        if self
            .channels
            .get(&id)
            .is_none_or(|c| c.connection != connection)
        {
            // A failed departure publication can retire all recipient channels
            // before their owning tasks drop. Exact old membership keys still
            // need removal; they must not leave a ghost room indefinitely.
            if !self.channels.contains_key(&id)
                && let Ok(member) = self.member(id, connection)
            {
                self.journal_departed(member.key, crate::accounts::MatchExit::Disconnected);
                let _ = self.model.leave(member.key);
                self.requested.remove(&member.key);
                self.rostered.retain(|(recipient, subject)| {
                    *recipient != member.key && *subject != member.key
                });
                self.ports.remove(&member.key);
            }
            return;
        }
        if let Some(relay) = &mut self.relay {
            relay.invalidate();
        }
        if let Ok(m) = self.member(id, connection) {
            if self.f2_fences_packet(86) {
                // No F2 departure or return contract. Revoke all queued work
                // without passing through normal battle forfeit or rewards.
                let _ = self.model.fence_active(m.key);
                if let Some(authenticated) = &mut self.authenticated {
                    authenticated.invalidate();
                }
                self.requested.remove(&m.key);
                self.rostered
                    .retain(|(recipient, subject)| *recipient != m.key && *subject != m.key);
                self.ports.remove(&m.key);
                self.channels.clear();
                return;
            }
            self.journal_departed(m.key, crate::accounts::MatchExit::Disconnected);
            let mut next = self.model.clone();
            if self.rules.departure == DeparturePolicy::ContinuePlayers
                && matches!(next.phase, Phase::Ending { .. })
            {
                // No native partial-rank/return recovery contract yet. Revoke
                // every queued owner instead of exposing an idle ghost roster.
                let _ = next.leave(m.key);
                if let Some(authenticated) = &mut self.authenticated {
                    authenticated.invalidate();
                }
                self.model = next;
                if let Some(journal) = &mut self.journal {
                    let _ = journal.cancel(crate::accounts::MatchEndReason::NoPlayers);
                }
                self.channels.clear();
                return;
            }
            if self.abort.as_ref().is_some_and(|job| !job.completed) {
                // Invalidate all queued recovery on a second loss. Preserve the
                // first job for provenance; do not claim multi-loss room recovery.
                let _ = next.leave(m.key);
                if let Some(authenticated) = &mut self.authenticated {
                    authenticated.invalidate();
                }
                self.model = next;
                if let Some(journal) = &mut self.journal {
                    let _ = journal.cancel(crate::accounts::MatchEndReason::NoPlayers);
                }
                self.channels.clear();
                return;
            }
            if self.rules.departure == DeparturePolicy::UnrankedReturn
                && matches!(next.phase, Phase::Armed { .. })
            {
                let result = (|| -> io::Result<AbortTransition> {
                    let round = next.abort_four(m.key)?;
                    let returning =
                        packet(180, crate::four_results::return_body(self.selector as u8)?);
                    let mut effects = Vec::new();
                    for peer in next.members.values() {
                        let mut batch = Self::member_batch(
                            peer.key,
                            Some(round),
                            0,
                            vec![("abort180".into(), returning.clone())],
                        );
                        batch.guard = Guard::Outcome(peer.key, round);
                        batch.abort_return_complete = Some((peer.key, round));
                        effects.push((peer.key.identity, batch));
                    }
                    let job = FourAbort {
                        round,
                        departed: m.clone(),
                        returned: HashSet::new(),
                        setups: HashSet::new(),
                        refresh_queued: false,
                        completed: false,
                    };
                    Ok((next.clone(), job, effects))
                })();
                match result {
                    Ok((next, job, effects)) => {
                        if self.publish(next.clone(), effects).is_err() {
                            if let Some(authenticated) = &mut self.authenticated {
                                authenticated.invalidate();
                            }
                            self.model = next;
                            if let Some(journal) = &mut self.journal {
                                let _ = journal.cancel(crate::accounts::MatchEndReason::NoPlayers);
                            }
                            self.channels.clear();
                        }
                        self.abort = Some(job);
                    }
                    Err(_) => {
                        if let Some(journal) = &mut self.journal {
                            let _ = journal.cancel(crate::accounts::MatchEndReason::NoPlayers);
                        }
                        self.channels.clear();
                    }
                }
                self.requested.remove(&m.key);
                self.rostered
                    .retain(|(recipient, subject)| *recipient != m.key && *subject != m.key);
                self.ports.remove(&m.key);
                self.channels.remove(&id);
                return;
            }
            if self.rules.departure == DeparturePolicy::ContinuePlayers
                && matches!(next.phase, Phase::Armed { .. })
            {
                let result = next
                    .depart_player(m.key, Instant::now())
                    .and_then(|round| self.continuing_departure(m.key, &next, round))
                    .and_then(|effects| self.publish(next.clone(), effects));
                if result.is_err() {
                    if let Some(authenticated) = &mut self.authenticated {
                        authenticated.invalidate();
                    }
                    self.model = next;
                    if let Some(journal) = &mut self.journal {
                        let _ = journal.cancel(crate::accounts::MatchEndReason::NoPlayers);
                    }
                    self.channels.clear();
                }
                self.requested.remove(&m.key);
                self.rostered
                    .retain(|(recipient, subject)| *recipient != m.key && *subject != m.key);
                self.ports.remove(&m.key);
                self.channels.remove(&id);
                return;
            }
            if matches!(
                self.rules.departure,
                DeparturePolicy::FenceActive | DeparturePolicy::ContinuePlayers
            ) && matches!(next.phase, Phase::Loading { .. } | Phase::Armed { .. })
            {
                if (if self.managed_round.is_some() {
                    next.fence_active(m.key)
                } else {
                    next.fence_eight(m.key)
                })
                .is_ok()
                {
                    let result = self
                        .departure(m.key, &next)
                        .and_then(|effects| self.publish(next.clone(), effects));
                    if result.is_err() {
                        if let Some(authenticated) = &mut self.authenticated {
                            authenticated.invalidate();
                        }
                        self.model = next;
                        if let Some(journal) = &mut self.journal {
                            let _ = journal.cancel(crate::accounts::MatchEndReason::NoPlayers);
                        }
                        self.channels.clear();
                    }
                } else {
                    if let Some(journal) = &mut self.journal {
                        let _ = journal.cancel(crate::accounts::MatchEndReason::NoPlayers);
                    }
                    self.channels.clear();
                }
                self.requested.remove(&m.key);
                self.rostered
                    .retain(|(recipient, subject)| *recipient != m.key && *subject != m.key);
                self.ports.remove(&m.key);
                self.channels.remove(&id);
                return;
            }
            let closing_active = self.rules.departure == DeparturePolicy::Forfeit
                && matches!(next.phase, Phase::Armed { .. });
            let transition = if closing_active {
                next.abort_play(m.key).map(Some)
            } else {
                next.leave(m.key).map(|_| None)
            };
            if let Ok(forfeit_round) = transition {
                let effects = if let Some(round) = forfeit_round {
                    self.forfeit_departure(m.key, &next, round)
                } else {
                    self.departure(m.key, &next)
                };
                match effects.and_then(|effects| self.publish(next.clone(), effects)) {
                    Ok(()) => {}
                    Err(_) => {
                        if let Some(authenticated) = &mut self.authenticated {
                            authenticated.invalidate();
                        }
                        self.model = next;
                        if let Some(journal) = &mut self.journal {
                            let _ = journal.cancel(crate::accounts::MatchEndReason::NoPlayers);
                        }
                        self.channels.clear();
                    }
                }
                self.requested.remove(&m.key);
                self.rostered
                    .retain(|(recipient, subject)| *recipient != m.key && *subject != m.key);
                self.ports.remove(&m.key);
            }
        }
        self.channels.remove(&id);
    }
    pub(super) fn continuing_departure(
        &self,
        source: Membership,
        next: &Room,
        round: u64,
    ) -> io::Result<Vec<(u32, Batch)>> {
        if next.phase != (Phase::Armed { round }) {
            return Ok(Vec::new());
        }
        let participant = next
            .participants
            .get(&source)
            .ok_or_else(|| err("missing departed round row"))?;
        // Forfeit places only the dead departed actor at the neutral origin;
        // it never depends on receiving a gameplay report before the loss.
        let notice = packet(170, wire::departure170(participant.member.slot)?);
        let mut packets = vec![("departure170-19".into(), notice)];
        if self.model.host == Some(source.identity) {
            packets.extend(monsters::transfer_packets(next)?);
        }
        Ok(next
            .members
            .values()
            .map(|member| {
                let mut batch = Self::member_batch(member.key, Some(round), 0, packets.clone());
                batch.guard = Guard::Departure {
                    recipient: member.key,
                    source,
                    round,
                };
                batch.departure_complete = Some((source, member.key, round));
                (member.key.identity, batch)
            })
            .collect())
    }
}
