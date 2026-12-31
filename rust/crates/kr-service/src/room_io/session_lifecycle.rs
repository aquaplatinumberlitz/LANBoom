use super::*;

impl Session {
    pub(crate) fn sync_audit_summary(&self) -> Option<serde_json::Value> {
        self.shared.lock().ok()?.model.sync_audit.summary_json()
    }
    pub(crate) fn ai_battle_player(&self) -> bool {
        self.shared.lock().is_ok_and(|r| {
            r.model.waiting.ai_battle
                && r.member(self.identity, self.connection)
                    .is_ok_and(|m| m.slot < 4)
        })
    }

    pub(crate) fn public_room_key(&self) -> Option<crate::room_registry::RoomKey> {
        self.shared.lock().ok()?.public_key
    }

    pub(crate) fn waiting_mode(&self) -> Option<u8> {
        self.shared.lock().ok()?.room_mode()
    }

    pub(crate) fn room_password(&self) -> io::Result<Vec<u8>> {
        Ok(self
            .shared
            .lock()
            .map_err(|_| err("room unavailable"))?
            .model
            .waiting
            .password
            .clone())
    }

    pub(crate) async fn wait_journal(&self) -> io::Result<()> {
        let ticket = {
            self.shared
                .lock()
                .map_err(|_| err("room unavailable"))?
                .journal
                .as_ref()
                .and_then(|j| j.ticket())
        };
        if let Some(ticket) = ticket {
            ticket.wait().await?;
        }
        Ok(())
    }
    /// Companion control is independent of native loading. Do not publish 153
    /// before every authenticated peer has bound its current loopback snapshot.
    /// No room lock crosses the wait; packet() rechecks membership afterwards.
    pub(crate) async fn wait_peer_ready(&self) -> io::Result<()> {
        let round = {
            let r = self.shared.lock().map_err(|_| err("room unavailable"))?;
            r.member(self.identity, self.connection)?;
            if r.authenticated.is_none() || r.model.solo_round() {
                return Ok(());
            }
            match r.model.phase {
                Phase::Loading { round, .. } => round,
                _ => return Ok(()),
            }
        };
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                {
                    let r = self.shared.lock().map_err(|_| err("room unavailable"))?;
                    r.member(self.identity, self.connection)?;
                    if !matches!(r.model.phase, Phase::Loading { round: current, .. } if current == round) {
                        return Err(err("loading changed during peer readiness"));
                    }
                    if r.authenticated.as_ref().is_some_and(|owner| owner.ready()) {
                        return Ok(());
                    }
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }).await.map_err(|_| err("authenticated peer readiness deadline"))?
    }
    /// Inspect every account without a room lock or idle renewal. A late DB
    /// completion cannot authorize a different room/round/channel generation.
    pub(crate) async fn pump_relay(&self) -> io::Result<crate::udp_relay::PumpStats> {
        if self
            .shared
            .lock()
            .map_err(|_| err("room unavailable"))?
            .authenticated
            .is_some()
        {
            return self.pump_authenticated().await;
        }
        let authorization = {
            let r = self.shared.lock().map_err(|_| err("room unavailable"))?;
            if r.channels
                .get(&self.identity)
                .is_none_or(|c| c.connection != self.connection)
            {
                return Err(err("stale relay channel"));
            }
            r.relay
                .as_ref()
                .and_then(|relay| relay.authorization(&r.model))
        };
        let Some((scope, authorities)) = authorization else {
            return Ok(crate::udp_relay::PumpStats::default());
        };
        for authority in authorities {
            if authority.check_idle().await.is_err() {
                let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
                if let Some(relay) = &mut r.relay {
                    relay.invalidate_scope(scope);
                }
                return Ok(crate::udp_relay::PumpStats::default());
            }
        }
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        if r.channels
            .get(&self.identity)
            .is_none_or(|c| c.connection != self.connection)
        {
            return Ok(crate::udp_relay::PumpStats::default());
        }
        let model = r.model.clone();
        r.relay
            .as_mut()
            .map_or(Ok(crate::udp_relay::PumpStats::default()), |relay| {
                relay.pump(scope, &model)
            })
    }
    async fn pump_authenticated(&self) -> io::Result<crate::udp_relay::PumpStats> {
        let authorization = {
            let r = self.shared.lock().map_err(|_| err("room unavailable"))?;
            if r.channels
                .get(&self.identity)
                .is_none_or(|c| c.connection != self.connection)
            {
                return Err(err("stale authenticated relay channel"));
            }
            r.authenticated
                .as_ref()
                .and_then(|owner| owner.authorization(&r.model))
        };
        let Some((scope, authorities)) = authorization else {
            return Ok(crate::udp_relay::PumpStats::default());
        };
        for authority in authorities {
            // check_idle invalidates only the denied generation. Survivors are
            // retained after the await; a denied peer cannot authorize sends.
            let _ = authority.check_idle().await;
        }
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        if r.channels
            .get(&self.identity)
            .is_none_or(|c| c.connection != self.connection)
        {
            return Ok(crate::udp_relay::PumpStats::default());
        }
        let model = r.model.clone();
        r.authenticated
            .as_mut()
            .map_or(Ok(crate::udp_relay::PumpStats::default()), |owner| {
                owner.pump(scope, &model)
            })
    }
    pub fn open(shared: &Shared, identity: u32, connection: u64) -> io::Result<Self> {
        Self::open_with_peer(shared, identity, connection, None)
    }
    pub fn open_with_peer(
        shared: &Shared,
        identity: u32,
        connection: u64,
        peer: Option<std::net::Ipv4Addr>,
    ) -> io::Result<Self> {
        Self::open_with_authority(shared, identity, connection, peer, None)
    }
    pub(crate) fn open_with_authority(
        shared: &Shared,
        identity: u32,
        connection: u64,
        peer: Option<std::net::Ipv4Addr>,
        relay_authority: Option<crate::account_bridge::RelayAuthority>,
    ) -> io::Result<Self> {
        let mut runtime = shared.lock().map_err(|_| err("room unavailable"))?;
        runtime.model.validate_emit_f3_spawn_203_204()?;
        if runtime.channels.contains_key(&identity) {
            return Err(err("duplicate room channel"));
        }
        let (sender, inbox) = mpsc::channel(rules::recipient_queue_for(
            runtime.model.capacity(),
            runtime.rules.allow_f1e_dynamic_scripts
                || runtime.model.enable_f2_special_mode_authority()
                || runtime.model.hidden_catch.is_some()
                || runtime.room_mode() == Some(12),
        ));
        let endpoint = peer
            .map(u32::from)
            .or_else(|| runtime.ips.get(&identity).copied())
            .unwrap_or(0);
        runtime.channels.insert(
            identity,
            Channel {
                connection,
                sender,
                endpoint,
                relay_authority,
            },
        );
        if runtime.public_key.is_none() && runtime.model.host.is_some() {
            let batch = runtime.lobby_batch(
                identity,
                connection,
                0,
                vec![("listing91".into(), runtime.reply(Template::Listing91, None))],
            );
            let unchanged = runtime.model.clone();
            if runtime.publish(unchanged, vec![(identity, batch)]).is_err() {
                runtime.channels.remove(&identity);
                return Err(err("initial listing queue unavailable"));
            }
        }
        Ok(Self {
            shared: shared.clone(),
            inbox,
            identity,
            connection,
            last_table238_sent: std::sync::Mutex::new(None),
        })
    }
    pub(crate) fn channel_current(&self) -> bool {
        self.shared.lock().is_ok_and(|runtime| {
            runtime
                .channels
                .get(&self.identity)
                .is_some_and(|channel| channel.connection == self.connection)
        })
    }
    pub(crate) fn allows_f1e_dynamic_scripts(&self) -> bool {
        self.shared.lock().is_ok_and(|runtime| {
            runtime.rules.allow_f1e_dynamic_scripts
                || runtime.model.enable_f2_special_mode_authority()
                || runtime.model.hidden_catch.is_some()
                || runtime.room_mode() == Some(12)
        })
    }
    /// Ancillary lobby observations must not be accepted during room/Battle.
    pub fn in_lobby(&self) -> bool {
        self.shared.lock().is_ok_and(|runtime| {
            runtime
                .channels
                .get(&self.identity)
                .is_some_and(|channel| channel.connection == self.connection)
                && !runtime.model.members.contains_key(&self.identity)
        })
    }
    pub(crate) fn in_waiting_room(&self) -> bool {
        self.shared.lock().is_ok_and(|runtime| {
            runtime
                .channels
                .get(&self.identity)
                .is_some_and(|channel| channel.connection == self.connection)
                && runtime.model.members.contains_key(&self.identity)
                && runtime.model.phase == Phase::Idle
        })
    }

    pub(crate) fn in_ending(&self) -> bool {
        self.shared.lock().is_ok_and(|runtime| {
            runtime
                .channels
                .get(&self.identity)
                .is_some_and(|channel| channel.connection == self.connection)
                && runtime.model.members.contains_key(&self.identity)
                && matches!(runtime.model.phase, Phase::Ending { .. })
        })
    }
    pub fn tick(&self) -> io::Result<()> {
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        if r.f2_armed() {
            return Ok(());
        }
        if r.model.f2_special_mode().is_some() {
            if let Some(decision) = r.model.poll_f2_special_timeout(Instant::now())
                && r.validate_f2_command_roster(decision.round).is_ok()
            {
                let (round, sequence, winner) =
                    (decision.round, decision.sequence, decision.winner);
                let mut next = r.model.clone();
                let result = next.settle_f2_special_mode(round, sequence, winner, r.selector)?;
                let rank175_body = if r.maps.is_some() {
                    let roster = next
                        .participants
                        .values()
                        .map(|p| (p.member.slot, p.member.team))
                        .collect::<Vec<_>>();
                    match winner {
                        Some(w) => {
                            wire::rank175_players_outcome(&roster, w, next.team_result_perfect(w))?
                        }
                        None => wire::rank175_draw_players(&roster)?,
                    }
                } else {
                    result.rank175
                };
                let effects = r.outcome_batches(
                    &next,
                    round,
                    packet(wire::f2_result175::RESULT175_OPCODE, rank175_body),
                    packet(wire::f2_result175::RETURN180_OPCODE, result.return180),
                )?;
                r.publish_outcome(
                    next,
                    effects,
                    Some(match winner {
                        Some(w) if decision.timed_out => crate::four_results::Outcome::TimedWin(w),
                        Some(w) => crate::four_results::Outcome::Team(w),
                        None => crate::four_results::Outcome::TimedDraw,
                    }),
                )?;
            }
            return Ok(());
        }
        if let Phase::Armed { round } = r.model.phase
            && r.model.hidden_catch.is_some()
        {
            let roster = r
                .model
                .members
                .values()
                .map(|m| (m.slot, m.team))
                .collect::<Vec<_>>();
            let selector = r.selector;
            if let Some((hc_packets, winner_slot)) = r
                .model
                .hidden_catch
                .as_mut()
                .expect("hc")
                .poll_timeout(&roster, selector, Instant::now())?
            {
                let win_team = roster
                    .iter()
                    .find_map(|&(s, t)| (s == winner_slot).then_some(t))
                    .unwrap_or(0);
                let mut next = r.model.clone();
                next.end(round)?;
                let rank_payload = hc_packets
                    .iter()
                    .find_map(|&(_, op, ref b)| {
                        (op == wire::f2_result175::RESULT175_OPCODE).then(|| b.clone())
                    })
                    .unwrap_or_default();
                let returning = packet(
                    wire::f2_result175::RETURN180_OPCODE,
                    wire::return180(selector as u8)?,
                );
                let mut effects =
                    r.outcome_batches(&next, round, packet(175, rank_payload), returning)?;
                let pre_packets: Vec<(String, Reply)> = hc_packets
                    .into_iter()
                    .filter(|&(_, op, _)| op != wire::f2_result175::RESULT175_OPCODE)
                    .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                    .collect();
                if !pre_packets.is_empty() {
                    for peer in Runtime::transport_representatives(next.members.values()) {
                        let mut pre_batch =
                            Runtime::member_batch(peer.key, Some(round), 0, pre_packets.clone());
                        pre_batch.guard = Guard::Outcome(peer.key, round);
                        effects.insert(0, (peer.key.identity, pre_batch));
                    }
                }
                r.publish_outcome(
                    next,
                    effects,
                    Some(crate::four_results::Outcome::Team(win_team)),
                )?;
            }
            return Ok(());
        }
        if r.journal
            .as_ref()
            .map(|j| j.ready())
            .transpose()?
            .is_some_and(|ready| !ready)
        {
            return Ok(());
        }
        if r.abort.is_some() {
            return r.abort_refresh();
        }
        if let Some(barrier) = r
            .model
            .stage_clear
            .as_ref()
            .and_then(|stage| stage.pending.as_ref())
        {
            return if barrier.expired(Instant::now()) {
                Err(err("StageClear ACK deadline"))
            } else {
                Ok(())
            };
        }
        if r.rules.result == ResultPolicy::Disabled {
            return Ok(());
        }
        let Phase::Armed { round } = r.model.phase else {
            return Ok(());
        };
        if !r.model.valid_round_roster() {
            return Ok(());
        }
        if r.model.coop_single_team_round_active() && !r.rules.team_results() {
            return Ok(());
        }
        let now = Instant::now();
        let rank = if r.rules.team_results() {
            let Some(outcome) = crate::four_results::outcome(&r.model, now) else {
                return Ok(());
            };
            if outcome == crate::four_results::Outcome::CoopVictory
                && r.model
                    .stage_clear
                    .as_ref()
                    .is_some_and(|stage| stage.index + 1 < r.model.stage_maps.len())
            {
                return r.advance_stage_clear(round, now);
            }
            let body = if r.rules.result == ResultPolicy::Players {
                let roster = r
                    .model
                    .participants
                    .values()
                    .map(|p| (p.member.slot, p.member.team))
                    .collect::<Vec<_>>();
                match outcome {
                    crate::four_results::Outcome::Team(team)
                    | crate::four_results::Outcome::TimedWin(team) => {
                        let winner_perfect = r.model.team_result_perfect(team);
                        wire::rank175_players_outcome(&roster, team, winner_perfect)?
                    }
                    crate::four_results::Outcome::AllDead
                        if !r.model.coop_single_team_round_active() =>
                    {
                        // A managed PvP round with no surviving team is a draw.
                        // The journal already settles this case as `draw`; use
                        // the same result code in the client rows so the result
                        // panel does not show the all-dead loss banner.
                        wire::rank175_draw_players(&roster)?
                    }
                    crate::four_results::Outcome::AllDead
                    | crate::four_results::Outcome::CoopTimeout => {
                        wire::f3_pve::rank175_coop_all_dead_players(&roster)?
                    }
                    crate::four_results::Outcome::TimedDraw => wire::rank175_draw_players(&roster)?,
                    crate::four_results::Outcome::CoopVictory => {
                        wire::f3_pve::rank175_coop_victory_players(
                            &roster,
                            r.model.team_result_perfect(roster[0].1),
                        )?
                    }
                }
            } else if let crate::four_results::Outcome::Team(team)
            | crate::four_results::Outcome::TimedWin(team) = outcome
            {
                crate::four_results::rank_body(r.model.round_teams(), team)?
            } else {
                return Err(err("all-dead outside managed player result policy"));
            };
            packet(175, body)
        } else {
            if matches!(
                crate::four_results::outcome(&r.model, now),
                Some(
                    crate::four_results::Outcome::TimedDraw | crate::four_results::Outcome::AllDead
                )
            ) {
                let roster = r
                    .model
                    .members
                    .values()
                    .map(|m| (m.slot, m.team))
                    .collect::<Vec<_>>();
                let body = if matches!(
                    crate::four_results::outcome(&r.model, now),
                    Some(crate::four_results::Outcome::AllDead)
                ) {
                    wire::rank175_all_dead_players(&roster)?
                } else {
                    wire::rank175_draw_players(&roster)?
                };
                packet(175, body)
            } else {
                let members: Vec<_> = r.model.members.values().collect();
                let dead: Vec<_> = members
                    .iter()
                    .filter_map(|m| m.life.death.map(|at| (m.slot, at)))
                    .collect();
                let settle_window = r.model.settle_window();
                let alias = if dead.len() == 2 {
                    if dead
                        .iter()
                        .any(|(_, at)| now.duration_since(*at) < settle_window)
                    {
                        return Ok(());
                    }
                    Template::AllDead175
                } else if let Some(&(slot, at)) = dead.first() {
                    if now.duration_since(at) < settle_window {
                        return Ok(());
                    }
                    // Full-game mode mirrors BnbEmu: once <= 1 team remains alive
                    // for `settle_window` (1.0s), end immediately without blocking on
                    // remaining bombs or a post-blast `survivor21` witness packet.
                    if !r.model.full_game_fast_timing
                        && (r.model.bombs.pending()
                            || !members.iter().any(|m| {
                                m.slot != slot
                                    && m.life.survivor.is_some_and(|s| {
                                        s > at && m.life.current_survivor(s, r.model.last_blast)
                                    })
                            }))
                    {
                        return Ok(());
                    }
                    if slot == 0 {
                        Template::SlotOneWins175
                    } else {
                        Template::SlotZeroWins175
                    }
                } else {
                    return Ok(());
                };
                r.reply(alias, None)
            }
        };
        let mut next = r.model.clone();
        next.end(round)?;
        if next.stage_clear.take().is_some() {
            next.terrain = r.maps.as_ref().expect("StageClear catalog").choices[r.selected_map]
                .terrain
                .clone();
        }
        // 180 keeps the known selector byte and the existing mode in the room
        // context. The other two bytes are flags, not a room-mode carrier.
        let returning = if r.rules.team_results() {
            packet(180, crate::four_results::return_body(r.selector as u8)?)
        } else {
            r.reply(
                Template::Return180,
                Some(wire::selector_reply(
                    r.body(Template::Return180),
                    180,
                    r.selector as u8,
                )?),
            )
        };
        let effects = r.outcome_batches(&next, round, rank, returning)?;
        r.publish(next, effects)
    }
    pub fn handles(opcode: u32) -> bool {
        matches!(
            opcode,
            44 | 59
                | 79
                | 81
                | 82
                | 585
                | 86
                | 95
                | 92
                | 97
                | 104
                | 99
                | 528
                | 127
                | 96
                | 266
                | 190
                | 124
                | 123
                | 118
                | 119
                | 122
                | 108
                | 126
                | 138
                | 139
                | 142
                | 148
                | 167
                | 172
                | 202
                | 228
        ) || is_f3_probe_opcode(opcode)
    }
    pub(crate) fn handles_room_packet(&self, opcode: u32) -> bool {
        Self::handles(opcode)
            || (matches!(opcode, 90 | 101 | 102 | 103 | 105 | 147)
                && self.shared.lock().is_ok_and(|r| {
                    if opcode == 147 {
                        r.model.stage_clear.is_some()
                    } else {
                        r.rules.c2_c3.utilities
                    }
                }))
            || (is_f2_inround_opcode(opcode)
                && self
                    .shared
                    .lock()
                    .is_ok_and(|r| r.model.handles_f2_inround(opcode)))
            || (is_hidden_catch_opcode(opcode)
                && self
                    .shared
                    .lock()
                    .is_ok_and(|r| r.model.hidden_catch.is_some()))
    }
    pub fn valid(&self, batch: &Batch) -> bool {
        let Ok(r) = self.shared.lock() else {
            return false;
        };
        if let Some((source, round, ref digest, _)) = batch.action_complete
            && (!r.model.current(source)
                || r.model.phase != (Phase::Armed { round })
                || !r.model.members[&source.identity]
                    .life
                    .clear_deliverable(digest))
        {
            return false;
        }
        if batch
            .map_revision
            .is_some_and(|revision| revision != r.map_revision)
        {
            return false;
        }
        if !batch
            .origin
            .as_ref()
            .is_some_and(|(scope, identity, connection)| {
                Arc::ptr_eq(scope, &r.scope)
                    && *identity == self.identity
                    && *connection == self.connection
            })
        {
            return false;
        }
        if r.channels
            .get(&self.identity)
            .is_none_or(|c| c.connection != self.connection)
        {
            return false;
        }
        if batch.subject.is_some_and(|key| !r.model.current(key)) {
            return false;
        }
        if batch.setup_partner.is_some_and(|key| !r.model.current(key)) {
            return false;
        }
        match batch.guard {
            Guard::Channel => true,
            Guard::StageClear {
                member,
                round,
                index,
            } => {
                r.model.deliverable(member, Some(round))
                    && r.model.stage_clear.as_ref().is_some_and(|stage| {
                        stage.round == round && stage.index == index && stage.pending.is_some()
                    })
            }
            Guard::RoomChat {
                recipient,
                source,
                round,
                in_battle,
            } => {
                ((in_battle && r.model.phase != Phase::Idle)
                    || (!in_battle && r.model.phase == Phase::Idle))
                    && r.model.round_generation() == round
                    && r.model.current(recipient)
                    && r.model.current(source)
                    && [recipient, source].iter().all(|key| {
                        r.channels.get(&key.identity).is_some_and(|channel| {
                            channel.connection == key.connection
                                && channel.relay_authority.as_ref().is_some_and(|authority| {
                                    authority.owns(key.identity, key.connection)
                                })
                        })
                    })
            }
            Guard::Departure {
                recipient,
                source,
                round,
            } => r.model.departure_deliverable(source, recipient, round),
            Guard::Bomb { member, ref ticket } => {
                r.model.deliverable(member, Some(ticket.round))
                    && r.model.bombs.deliverable(ticket, member)
            }
            Guard::ScriptBomb { member, round } => {
                r.model.current(member) && r.model.phase == Phase::Armed { round }
            }
            Guard::Member(key, round) => r.model.deliverable(key, round),
            Guard::Outcome(key, round) => {
                r.model.outcome_deliverable(key, round)
                    && !(batch.packets.iter().any(|(_, reply)| reply.opcode == 180)
                        && r.model.outcome_return_requested(key))
            }
            Guard::OutcomeReturn(key, round) => r.model.outcome_deliverable(key, round),
            Guard::Life {
                recipient,
                source,
                round,
                ref clear21,
            } => {
                r.model.deliverable(recipient, Some(round))
                    && r.model.current(source)
                    && matches!(r.model.phase,Phase::Armed { round:current } if current==round)
                    && clear21.as_ref().is_none_or(|(digest, at)| {
                        r.model.members[&source.identity].life.forward21_valid(
                            digest,
                            *at,
                            r.model.last_blast,
                        )
                    })
            }
            Guard::Lobby {
                identity,
                connection,
                visit,
            } => {
                identity == self.identity
                    && connection == self.connection
                    && !r.model.members.contains_key(&identity)
                    && *r.last_visits.get(&identity).unwrap_or(&0) == visit
            }
        }
    }
    pub fn project(&self, reply: &Reply) -> io::Result<Option<Reply>> {
        let r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        match reply.opcode {
            106 => {
                let id =
                    read_uint(&reply.payload[1..5], Width::U32).map_err(io::Error::other)? as u32;
                match r.model.members.get(&id) {
                    Some(m) => Ok(Some(r.player(m, r.model.host)?)),
                    None => Ok(None),
                }
            }
            110 => {
                let slot =
                    read_uint(&reply.payload[..1], Width::U8).map_err(io::Error::other)? as u8;
                match r.model.members.values().find(|m| m.slot == slot) {
                    Some(m) => Ok(Some(r.slot(m, r.model.host)?)),
                    None => Ok(None),
                }
            }
            117 => Ok(Some(r.reply(Template::Map117, None))),
            _ => Ok(Some(reply.clone())),
        }
    }
    /// Prepare under the room owner before any158 socket write. A moved bomb
    /// receives the measured short158 before its existing explosion deadline.
    pub fn prepare_delivery(&self, batch: &mut Batch) -> io::Result<bool> {
        if !self.valid(batch) {
            return Ok(false);
        }
        if let Some((ticket, recipient)) = &batch.bomb_complete {
            let valid_blast = batch.packets.len() == 1 && batch.packets[0].1.opcode == 158
                || batch.packets.len() == 2
                    && batch.packets[0].1.opcode == 138
                    && batch.packets[1].1.opcode == 158;
            if !valid_blast {
                return Err(err("invalid bomb deadline batch"));
            }
            let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
            if !runtime.model.deliverable(*recipient, Some(ticket.round))
                || !runtime.model.bombs.deliverable(ticket, *recipient)
            {
                return Ok(false);
            }
            let rebind = runtime.model.bombs.prepare_blast(ticket, *recipient)?;
            if let Some(partner) = batch.bomb_partner
                && (!runtime.model.deliverable(partner, Some(ticket.round))
                    || !runtime.model.bombs.deliverable(ticket, partner)
                    || runtime.model.bombs.prepare_blast(ticket, partner)? != rebind)
            {
                return Err(err("invalid shared-client blast delivery"));
            }
            if rebind {
                batch.packets.insert(
                    0,
                    (
                        "bomb_rebind158".into(),
                        packet(158, wire::rebind158(ticket.id)?),
                    ),
                );
            }
        }
        Ok(true)
    }
    pub fn finish(&self, batch: &Batch) -> io::Result<()> {
        if let Guard::StageClear {
            member,
            round,
            index,
        } = batch.guard
        {
            let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
            if r.model.current(member)
                && let Some(stage) = r
                    .model
                    .stage_clear
                    .as_mut()
                    .filter(|stage| stage.round == round && stage.index == index)
                && let Some(barrier) = stage.pending.as_mut()
            {
                barrier.delivered(member);
            }
        }
        if let Some((source, round, ref digest, recipient)) = batch.needle_credit_complete {
            let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
            if r.model.current(source) && r.model.phase == (Phase::Armed { round }) {
                r.model
                    .members
                    .get_mut(&source.identity)
                    .expect("current source")
                    .life
                    .needle_credit_delivered(digest, recipient);
            }
        }
        if let Some((source, round, ref digest, recipient)) = batch.action_complete {
            let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
            if r.model.current(source) && r.model.phase == (Phase::Armed { round }) {
                r.model
                    .members
                    .get_mut(&source.identity)
                    .expect("current source")
                    .life
                    .action_delivered(digest, recipient);
            }
        }

        if let Some((source, recipient, round)) = batch.departure_complete {
            self.shared
                .lock()
                .map_err(|_| err("room unavailable"))?
                .model
                .departure_delivered(source, recipient, round)?;
        }
        if let Some((source, round, digest, recipient)) = &batch.life_complete {
            let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
            if runtime.model.current(*source)
                && runtime.model.current(*recipient)
                && runtime.model.phase == (Phase::Armed { round: *round })
            {
                runtime
                    .model
                    .members
                    .get_mut(&source.identity)
                    .expect("current source")
                    .life
                    .report_delivered(digest, *recipient);
            }
        }
        if let Some((recipient, round)) = batch.abort_return_complete {
            let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
            if !runtime.model.outcome_deliverable(recipient, round) {
                return Err(err("stale abort return completion"));
            }
            let job = runtime
                .abort
                .as_mut()
                .filter(|j| j.round == round && !j.completed)
                .ok_or_else(|| err("missing abort return job"))?;
            if !job.returned.insert(recipient) {
                return Err(err("duplicate abort return completion"));
            }
        }
        if let Some((recipient, round)) = batch.outcome_complete {
            let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
            let mut next = runtime.model.clone();
            next.refreshed(recipient, round)?;
            if let Some(partner) = batch.outcome_partner {
                next.refreshed(partner, round)?;
            }
            runtime.model = next;
            if runtime.model.phase == Phase::Idle
                && let Some(job) = runtime.abort.as_mut()
            {
                job.completed = true;
            }
        }
        if let Some((ticket, recipient)) = &batch.bomb_complete {
            let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
            if !runtime.model.bombs.delivered(ticket, *recipient)
                || batch
                    .bomb_partner
                    .is_some_and(|p| !runtime.model.bombs.delivered(ticket, p))
            {
                return Err(err("stale bomb delivery completion"));
            }
            if !runtime.model.bombs.active(ticket) {
                let now = Instant::now();
                let blast = runtime
                    .model
                    .commit_blast_wave(ticket.round, ticket.id, now);
                if runtime.rules.c2_c3.utilities {
                    for (row, col) in blast.cleared {
                        if let Some(terrain) = &mut runtime.model.terrain {
                            terrain.mark_box_breaking(
                                row,
                                col,
                                now,
                                crate::item_timing::DEFAULT_BOX_BREAK_MS,
                            );
                        }
                        runtime.model.pickups.reveal(ticket.round, row, col);
                    }
                    // Emit immediate S->C 158 for every secondary bomb caught in the
                    // BFS chain wave (matching BnbEmu `drainChainDetonationQueue`),
                    // preventing same-row tail bombs from stalling on clients.
                    let chain_ids: Vec<u16> = blast
                        .processed
                        .into_iter()
                        .filter(|&other| other != ticket.id)
                        .collect();
                    let reps: Vec<Membership> =
                        Runtime::transport_representatives(runtime.model.members.values())
                            .into_iter()
                            .map(|m| m.key)
                            .collect();
                    let all_keys: Vec<Membership> =
                        runtime.model.members.values().map(|m| m.key).collect();
                    for chain_id in chain_ids {
                        let Some(chain_ticket) = runtime
                            .model
                            .bombs
                            .trigger_chain_detonation(ticket.round, chain_id)
                        else {
                            continue;
                        };
                        let Ok(body) = bombs::explode158(chain_id) else {
                            continue;
                        };
                        let owner_slot = runtime
                            .model
                            .members
                            .get(&chain_ticket.owner.identity)
                            .map(|m| m.slot);
                        runtime
                            .model
                            .sync_audit
                            .record(crate::battle_telemetry::SyncAuditEvent {
                                kind: crate::battle_telemetry::SyncAuditKind::ChainWaveEmitted,
                                slot: owner_slot,
                                opcode: Some(158),
                                detail: u32::from(chain_id),
                            });
                        let reply = packet(158, body);
                        for &peer_key in &reps {
                            let Some(channel) = runtime.channels.get(&peer_key.identity) else {
                                continue;
                            };
                            let mut due = Runtime::member_batch(
                                peer_key,
                                Some(ticket.round),
                                0,
                                vec![("bomb158_chain".into(), reply.clone())],
                            );
                            due.origin = Some((
                                runtime.scope.clone(),
                                peer_key.identity,
                                channel.connection,
                            ));
                            due.guard = Guard::Bomb {
                                member: peer_key,
                                ticket: chain_ticket.clone(),
                            };
                            due.subject =
                                (!runtime.model.player_round()).then_some(chain_ticket.owner);
                            due.bomb_complete = Some((chain_ticket.clone(), peer_key));
                            due.bomb_partner = all_keys
                                .iter()
                                .copied()
                                .find(|&k| k != peer_key && k.connection == peer_key.connection);
                            let _ = channel.sender.try_send(due);
                        }
                    }
                    if !blast.hit_solids.is_empty()
                        && let Some(go_at) = runtime.model.lucci_round_go_at
                        && let Some((grid_w, grid_h)) =
                            runtime.model.terrain.as_ref().map(|t| t.grid_size())
                    {
                        let elapsed_ms = now.saturating_duration_since(go_at).as_millis() as u64;
                        let terrain_kinds = runtime
                            .model
                            .terrain
                            .as_ref()
                            .map(|t| t.kinds_slice().to_vec())
                            .unwrap_or_default();
                        let actions = runtime.model.lucci_towers.on_blast_solids(
                            ticket.round,
                            elapsed_ms,
                            &blast.hit_solids,
                            grid_w,
                            grid_h,
                            &terrain_kinds,
                        );
                        for act in actions {
                            let mut now_pkts = Vec::new();
                            if let Some(body) = crate::lucci_towers::LucciTowerRound::encode_state(
                                act.tower.0,
                                act.tower.1,
                                crate::lucci_towers::STATE_GOLD_DROP,
                                1,
                            ) {
                                now_pkts.push((
                                    "lucci_tower_drop".into(),
                                    packet(wire::TILE_STATE_149_OPCODE, body),
                                ));
                            }
                            let drop_item = [(
                                act.item_kind,
                                act.item_index,
                                act.drop_cell.0,
                                act.drop_cell.1,
                            )];
                            runtime.model.pickups.register_airplane_drops(
                                ticket.round,
                                std::iter::once((
                                    act.drop_cell.0,
                                    act.drop_cell.1,
                                    act.item_index,
                                    act.item_kind,
                                )),
                            );
                            if let Ok(air_body) =
                                wire::airplane_drop(elapsed_ms as u32, 0, &drop_item)
                            {
                                now_pkts.push((
                                    "lucci_tower_coin199".into(),
                                    packet(wire::AIRPLANE_DROP_199_OPCODE, air_body),
                                ));
                            }
                            let wait_body = runtime
                                .model
                                .lucci_towers
                                .is_lit_at(
                                    elapsed_ms.saturating_add(crate::lucci_towers::DROP_ANIM_MS),
                                    act.tower,
                                )
                                .then(|| {
                                    crate::lucci_towers::LucciTowerRound::encode_state(
                                        act.tower.0,
                                        act.tower.1,
                                        crate::lucci_towers::STATE_GOLD_WAIT,
                                        0,
                                    )
                                })
                                .flatten();
                            for &peer_key in &reps {
                                let Some(channel) = runtime.channels.get(&peer_key.identity) else {
                                    continue;
                                };
                                let mut b_now = Runtime::member_batch(
                                    peer_key,
                                    Some(ticket.round),
                                    0,
                                    now_pkts.clone(),
                                );
                                b_now.origin = Some((
                                    runtime.scope.clone(),
                                    peer_key.identity,
                                    channel.connection,
                                ));
                                let _ = channel.sender.try_send(b_now);
                                if let Some(ref wb) = wait_body {
                                    let mut b_wait = Runtime::member_batch(
                                        peer_key,
                                        Some(ticket.round),
                                        crate::lucci_towers::DROP_ANIM_MS,
                                        vec![(
                                            "lucci_tower_wait".into(),
                                            packet(wire::TILE_STATE_149_OPCODE, wb.clone()),
                                        )],
                                    );
                                    b_wait.origin = Some((
                                        runtime.scope.clone(),
                                        peer_key.identity,
                                        channel.connection,
                                    ));
                                    let _ = channel.sender.try_send(b_wait);
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some((round, wave, recipient)) = batch.script_blast_complete {
            let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
            let now = Instant::now();
            let mut cleared = runtime
                .model
                .finish_script_blast(round, wave, recipient, now);
            if let Some(partner) = batch.script_blast_partner {
                cleared.extend(runtime.model.finish_script_blast(round, wave, partner, now));
            }
            if runtime.rules.c2_c3.utilities {
                for (row, col) in cleared {
                    runtime.model.pickups.reveal(round, row, col);
                }
            }
        }

        if let Some(key) = batch.setup {
            let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
            let mut next = r.model.clone();
            let mut changed = None;
            let mut ready = None;
            for member in [Some(key), batch.setup_partner].into_iter().flatten() {
                if r.rules.c2_c3.utilities
                    && next.current(member)
                    && next.members[&member.identity].setup
                {
                    continue;
                }
                if next
                    .members
                    .get(&member.identity)
                    .is_some_and(|m| m.pending_team.is_some() || m.pending_character.is_some())
                {
                    changed = Some(member);
                }
                // Only the writer may commit Ready. The fast 104 setup path
                // must still reject a start before this roster has flushed.
                let requested_ready = next
                    .members
                    .get(&member.identity)
                    .is_some_and(|m| m.pending_ready);
                next.setup(member)?;
                if requested_ready && next.host != Some(member.identity) {
                    next.ready(member)?;
                    ready = Some(member);
                }
            }
            if let Some(subject) = changed {
                // The choice update already includes every final slot.
                let mut effects = Vec::new();
                r.choice_effects(&next, subject, &mut effects)?;
                r.publish(next, effects)?;
            } else if let Some(subject) = ready {
                let mut effects = Vec::new();
                for peer in
                    Runtime::transport_representatives(next.members.values().filter(|p| p.setup))
                {
                    let mut notify = Runtime::member_batch(
                        peer.key,
                        None,
                        0,
                        vec![(
                            "ready110".into(),
                            r.slot(&next.members[&subject.identity], next.host)?,
                        )],
                    );
                    notify.subject = Some(subject);
                    effects.push((peer.key.identity, notify));
                }
                r.publish(next, effects)?;
            } else {
                r.model = next;
            }
        }
        Ok(())
    }
    pub(crate) fn set_accessories(
        &self,
        accessories: kr_wire::kr00967::SlotAccessoryPacket,
        fanfare: Option<u16>,
    ) -> io::Result<()> {
        let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
        let member = runtime.member(self.identity, self.connection)?;
        if !runtime.model.current(member.key) || !matches!(runtime.model.phase, Phase::Idle) {
            return Err(err("accessories require idle room membership"));
        }
        let current = runtime
            .model
            .members
            .get_mut(&self.identity)
            .expect("current member");
        current.accessories = accessories;
        current.fanfare = fanfare;
        Ok(())
    }
    pub(crate) fn set_pet(&self, pet: Option<kr_wire::kr00967::PetInfo>) -> io::Result<()> {
        let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
        let member = runtime.member(self.identity, self.connection)?;
        if !runtime.model.current(member.key) || !matches!(runtime.model.phase, Phase::Idle) {
            return Err(err("pet requires idle room membership"));
        }
        runtime
            .model
            .members
            .get_mut(&self.identity)
            .expect("current member")
            .pet = pet;
        Ok(())
    }
    pub(crate) fn set_level(&self, level: u16) -> io::Result<()> {
        let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
        let member = runtime.member(self.identity, self.connection)?;
        if !runtime.model.current(member.key) || !matches!(runtime.model.phase, Phase::Idle) {
            return Err(err("level requires idle room membership"));
        }
        runtime
            .model
            .members
            .get_mut(&self.identity)
            .expect("current member")
            .level = level;
        Ok(())
    }
    pub(crate) fn set_id_deco(&self, id_deco: u32) -> io::Result<()> {
        let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
        let member = runtime.member(self.identity, self.connection)?;
        if !runtime.model.current(member.key) || !matches!(runtime.model.phase, Phase::Idle) {
            return Err(err("id_deco requires idle room membership"));
        }
        runtime
            .model
            .members
            .get_mut(&self.identity)
            .expect("current member")
            .id_deco = id_deco;
        Ok(())
    }
    pub(crate) fn set_bot_carried_needle(&self, enabled: bool) -> io::Result<()> {
        let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
        let member = runtime.member(self.identity, self.connection)?;
        if !runtime.model.current(member.key) || !matches!(runtime.model.phase, Phase::Idle) {
            return Err(err("bot carried needle requires idle room membership"));
        }
        runtime
            .model
            .members
            .get_mut(&self.identity)
            .expect("current member")
            .bot_carried_needle = enabled;
        Ok(())
    }

    pub(crate) fn select_custom_map(&self, sel: CustomMapRoomSelection<'_>) -> io::Result<()> {
        let CustomMapRoomSelection {
            wire_id,
            code,
            table_index,
            width,
            height,
            spawn_count,
            block_cells,
            broadcast_117,
        } = sel;
        let (_, _, map_name) = wire::custom_map::custom_map_spec_by_code(code)
            .ok_or_else(|| err("invalid custom map code"))?;
        if (width, height)
            != wire::custom_map::custom_map_spec_by_code(code)
                .map(|(w, h, _)| (w, h))
                .unwrap_or_default()
        {
            return Err(err("custom map dimensions mismatch"));
        }
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        let member = r.member(self.identity, self.connection)?;
        if !matches!(r.model.phase, Phase::Idle) || r.model.host != Some(member.key.identity) {
            return Err(err("custom map selection requires idle room host"));
        }
        if r.model.members.len() > spawn_count {
            return Err(err("roster exceeds custom map spawns"));
        }
        let w_u8 = u8::try_from(width).map_err(|_| err("custom map width"))?;
        let h_u8 = u8::try_from(height).map_err(|_| err("custom map height"))?;
        let terrain = crate::terrain::Terrain::from_custom_map_blocks(w_u8, h_u8, block_cells)?;
        let (floor, floor_body) =
            pickups::Catalog::from_custom_map_blocks(w_u8, h_u8, block_cells)?;
        let start_template = r
            .maps
            .as_ref()
            .and_then(|m| m.choices[0].bodies.get(&Template::Start121))
            .or_else(|| {
                r.managed_round
                    .as_ref()
                    .and_then(|p| p.bodies.get(&Template::Start121))
            })
            .or_else(|| r.bodies.get(&Template::Start121))
            .ok_or_else(|| err("missing Start121 template"))?
            .clone();
        let play_template = r
            .maps
            .as_ref()
            .and_then(|m| m.choices[0].bodies.get(&Template::Play196))
            .or_else(|| r.bodies.get(&Template::Play196))
            .ok_or_else(|| err("missing Play196 template"))?
            .clone();
        let map117_body = wire::custom_map::encode_custom_map_117(code, table_index)?;
        let start121_body = wire::custom_map::project_custom_map_start121(
            &start_template,
            code,
            map_name.as_bytes(),
            table_index,
        )?;
        let play196_body = wire::custom_map::project_custom_map_play196(&play_template, code)?;

        let mut next = r.model.clone();
        next.choose_map(member.key)?;
        next.enable_custom_map_solo_start(spawn_count);
        next.custom_map_id = Some(wire_id);
        next.terrain = Some(terrain);
        next.pickups.finish();
        next.last_blast = None;
        next.waiting.random_map = false;
        next.waiting.random_theme_gt1 = None;

        let revision = r
            .map_revision
            .checked_add(1)
            .ok_or_else(|| err("map revision exhausted"))?;
        let mut effects = Vec::new();
        if broadcast_117 {
            let map_pkt = packet(117, map117_body.clone());
            for peer in next
                .members
                .values()
                .filter(|m| m.key == member.key || m.setup || r.requested.contains(&m.key))
            {
                let mut packets = vec![("selected117".into(), map_pkt.clone())];
                for subject in next.members.values().filter(|m| m.setup) {
                    packets.push((
                        format!("map-ready110-{}", subject.slot),
                        r.slot(subject, next.host)?,
                    ));
                }
                let mut batch = Runtime::member_batch(peer.key, None, 0, packets);
                batch.map_revision = Some(revision);
                effects.push((peer.key.identity, batch));
            }
        }
        r.bodies.insert(Template::Map117, map117_body);
        r.bodies.insert(Template::Start121, start121_body);
        r.bodies.insert(Template::Play196, play196_body);
        r.bodies.insert(Template::Floor582, floor_body);
        r.selected_map = usize::MAX;
        r.map_revision = revision;
        r.floor_catalog = floor;
        r.publish(next, effects)
    }

    pub(crate) fn set_initial_no_items(&self, enabled: bool) -> io::Result<()> {
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        if r.rules.c2_c3.utilities && r.model.phase == Phase::Idle {
            r.model.waiting.no_items = enabled;
        }
        Ok(())
    }

    pub(crate) fn apply_initial_map_by_code(&self, code: u16) -> io::Result<(u16, String)> {
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        if !r.rules.c2_c3.utilities || r.model.phase != Phase::Idle {
            return Err(err("initial map requires idle C2 room"));
        }
        let host = r.member(self.identity, self.connection)?;
        let mut next = r.model.clone();
        let catalog = r
            .maps
            .as_ref()
            .ok_or_else(|| err("initial map requires a map catalog"))?;
        let found = catalog
            .choices
            .iter()
            .position(|choice| choice.code == code)
            .ok_or_else(|| err("unknown initial map code"))?;
        if next.members.len() > catalog.choices[found].spawn_count {
            return Err(err("roster exceeds selected map spawns"));
        }
        let mut effects = Vec::new();
        let (selected_idx, revision) =
            r.select_waiting_map(&mut next, host.key, found, &mut effects)?;
        next.waiting.random_map = false;
        next.waiting.random_theme_gt1 = None;
        let (map_code, map_name, floor, map117_body) = {
            let choice = &r.maps.as_ref().expect("catalog").choices[selected_idx];
            let name = choice
                .bodies
                .get(&Template::Start121)
                .and_then(|b| wire::start121_map_context(b).ok())
                .map(|ctx| String::from_utf8_lossy(&ctx.name).into_owned())
                .unwrap_or_else(|| format!("Map{}", choice.code));
            (
                choice.code,
                name,
                choice.floor.clone(),
                choice.bodies[&Template::Map117].clone(),
            )
        };
        if effects.is_empty() {
            let mut batch = Runtime::member_batch(
                host.key,
                None,
                0,
                vec![("selected117".into(), packet(117, map117_body))],
            );
            batch.map_revision = Some(revision);
            effects.push((host.key.identity, batch));
        }
        r.publish(next, effects)?;
        let waiting_mode = r.model.waiting.mode;
        r.model.clear_custom_map_solo_start(waiting_mode);
        r.selected_map = selected_idx;
        r.map_revision = revision;
        r.floor_catalog = floor;
        Ok((map_code, map_name))
    }

    pub(crate) fn note_shop_return(&self) {
        if let Ok(mut r) = self.shared.lock() {
            r.model.note_shop_return(Instant::now());
        }
    }

    pub(crate) fn host_set_no_items(&self, explicit: Option<bool>) -> io::Result<bool> {
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        if !r.rules.c2_c3.utilities {
            return Err(err("No-Item toggle requires C2 room utilities"));
        }
        let host = r.member(self.identity, self.connection)?;
        let mut next = r.model.clone();
        next.host_utility(host.key)?;
        let target = explicit.unwrap_or(!next.waiting.no_items);
        let mut effects = Vec::new();
        if next.waiting.no_items != target {
            next.waiting.no_items = target;
            next.choose_map(host.key)?;
            for subject in next.members.values().filter(|m| m.setup) {
                effects.extend(r.waiting_effects(
                    &next,
                    "options-ready110",
                    r.slot(subject, next.host)?,
                ));
            }
        }
        r.publish(next, effects)?;
        Ok(target)
    }

    pub(crate) fn host_select_map_by_name(&self, query: &str) -> io::Result<(u16, String, bool)> {
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        if !r.rules.c2_c3.utilities {
            return Err(err("map command requires C2 room utilities"));
        }
        let host = r.member(self.identity, self.connection)?;
        let mut next = r.model.clone();
        next.host_utility(host.key)?;
        let trimmed = query.trim();
        let (chosen, is_random) = if trimmed.eq_ignore_ascii_case("random") {
            (r.random_waiting_map(next.members.len(), None)?, true)
        } else {
            let catalog = r
                .maps
                .as_ref()
                .ok_or_else(|| err("map command requires a map catalog"))?;
            let maybe_code = trimmed.parse::<u16>().ok();
            let found = catalog
                .choices
                .iter()
                .enumerate()
                .find(|(_, choice)| {
                    if maybe_code == Some(choice.code) {
                        return true;
                    }
                    choice
                        .bodies
                        .get(&Template::Start121)
                        .and_then(|b| wire::start121_map_context(b).ok())
                        .is_some_and(|ctx| {
                            String::from_utf8_lossy(&ctx.name).eq_ignore_ascii_case(trimmed)
                        })
                })
                .map(|(idx, _)| idx)
                .ok_or_else(|| err("unknown map name or code"))?;
            if next.members.len() > catalog.choices[found].spawn_count {
                return Err(err("roster exceeds selected map spawns"));
            }
            (found, false)
        };
        let mut effects = Vec::new();
        let (selected_idx, revision) =
            r.select_waiting_map(&mut next, host.key, chosen, &mut effects)?;
        next.waiting.random_map = is_random;
        next.waiting.random_theme_gt1 = None;
        let (code, name, floor) = {
            let choice = &r.maps.as_ref().expect("catalog").choices[selected_idx];
            let name = choice
                .bodies
                .get(&Template::Start121)
                .and_then(|b| wire::start121_map_context(b).ok())
                .map(|ctx| String::from_utf8_lossy(&ctx.name).into_owned())
                .unwrap_or_else(|| format!("Map{}", choice.code));
            (choice.code, name, choice.floor.clone())
        };
        r.publish(next, effects)?;
        let waiting_mode = r.model.waiting.mode;
        r.model.clear_custom_map_solo_start(waiting_mode);
        r.selected_map = selected_idx;
        r.map_revision = revision;
        r.floor_catalog = floor;
        Ok((code, name, is_random))
    }
    pub fn packet(&self, opcode: u32, body: &[u8]) -> io::Result<Observation> {
        self.packet_owned(opcode, body, None, None)
    }
    pub(crate) fn is_active_member(&self) -> bool {
        self.shared
            .lock()
            .is_ok_and(|r| r.member(self.identity, self.connection).is_ok())
    }
    pub(crate) fn selected_custom_map_id(&self) -> Option<u32> {
        self.shared.lock().ok()?.model.custom_map_id
    }

    /// A preview or stale lobby load must never turn a normal round into a Festa reward.
    pub(crate) fn festa_duration(&self, round: u64) -> Option<u32> {
        let runtime = self.shared.lock().ok()?;
        let room = &runtime.model;
        if room.round_generation() != round
            || !crate::f6_ccfesta::is_curated_festa_map_id(room.custom_map_id?)
        {
            return None;
        }
        Some(u32::try_from(room.armed_at?.elapsed().as_secs()).unwrap_or(u32::MAX))
    }

    pub(crate) fn owns_slot(&self, slot: u8) -> io::Result<bool> {
        let runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
        Ok(runtime.member(self.identity, self.connection)?.slot == slot)
    }
    pub(crate) fn select_local_roster(
        &self,
        opcode: u32,
        body: &[u8],
        roster: &[u32],
        bot: bool,
    ) -> io::Result<Observation> {
        if !matches!(opcode, 81 | 82)
            || !(1..=2).contains(&roster.len())
            || roster.first() != Some(&self.identity)
        {
            return Err(err("invalid local room selection"));
        }
        self.packet_owned(opcode, body, None, Some((roster, bot)))
    }
    /// Room-wide native commands on the waiting-room transport. The two
    /// accounts are checked and mutated together before any batch is visible.
    pub(crate) fn local_waiting_room(&self, opcode: u32, body: &[u8]) -> io::Result<()> {
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        let primary = r.member(self.identity, self.connection)?.key;
        let members = r.local_members(primary)?;
        if opcode == 585 && members.iter().all(|m| r.requested.contains(&m.key)) {
            drop(r);
            return self.packet(585, body).map(|_| ());
        }
        if r.model.phase != Phase::Idle {
            return Err(err("local waiting room command outside idle phase"));
        }
        match opcode {
            585 if wire::zero585_setup(body)?
                && members.iter().all(|m| !r.requested.contains(&m.key)) =>
            {
                let mut effects = Vec::new();
                let mut pairs = Vec::new();
                let mut roster: Vec<_> = r.model.members.values().collect();
                roster.sort_by_key(|m| m.slot);
                for member in roster {
                    let mut batch = Runtime::member_batch(
                        primary,
                        None,
                        0,
                        vec![
                            ("local106".into(), r.player(member, r.model.host)?),
                            ("local110".into(), r.slot(member, r.model.host)?),
                        ],
                    );
                    batch.subject = Some(member.key);
                    effects.push((primary.identity, batch));
                    if member.key != primary {
                        pairs.push((primary, member.key));
                    }
                }
                for peer in Runtime::transport_representatives(r.model.members.values()) {
                    if peer.key.connection == primary.connection || !r.requested.contains(&peer.key)
                    {
                        continue;
                    }
                    for member in &members {
                        let mut batch = Runtime::member_batch(
                            peer.key,
                            None,
                            0,
                            vec![("peer106".into(), r.player(member, r.model.host)?)],
                        );
                        batch.subject = Some(member.key);
                        effects.push((peer.key.identity, batch));
                        pairs.push((peer.key, member.key));
                    }
                }
                let mut final_batch = Runtime::member_batch(
                    primary,
                    None,
                    0,
                    vec![
                        ("table238".into(), r.reply(Template::Table238, None)),
                        ("map117".into(), r.reply(Template::Map117, None)),
                    ],
                );
                final_batch.setup = Some(primary);
                final_batch.setup_partner = Some(members[1].key);
                effects.push((primary.identity, final_batch));
                let model = r.model.clone();
                r.publish(model, effects)?;
                r.requested.extend(members.iter().map(|member| member.key));
                r.rostered.extend(pairs);
            }
            86 if body.is_empty() => {
                let mut next = r.model.clone();
                for member in &members {
                    next.leave(member.key)?;
                }
                let mut effects = Vec::new();
                for peer in Runtime::transport_representatives(next.members.values()) {
                    let mut packets = Vec::new();
                    for member in &members {
                        packets
                            .push(("remove107".into(), packet(107, room_wire::removal(member)?)));
                    }
                    for member in next
                        .members
                        .values()
                        .filter(|m| m.key.connection == peer.key.connection)
                    {
                        packets.push(("survivor110".into(), r.slot(member, next.host)?));
                    }
                    effects.push((
                        peer.key.identity,
                        Runtime::member_batch(peer.key, None, 0, packets),
                    ));
                }
                effects.push((
                    primary.identity,
                    r.lobby_batch(
                        primary.identity,
                        self.connection,
                        1000,
                        vec![("return241".into(), r.ready.clone())],
                    ),
                ));
                r.publish(next, effects)?;
                for member in &members {
                    r.requested.remove(&member.key);
                    r.rostered.retain(|(recipient, subject)| {
                        *recipient != member.key && *subject != member.key
                    });
                }
            }
            _ => return Err(err("unsupported local waiting-room request")),
        }
        Ok(())
    }
    /// Opt-in patched949x room-waiting chat. Caller authorizes account and rate;
    /// sender identity comes only from its current DB-backed channel owner.
    pub(crate) fn room_chat(&self, body: &[u8]) -> io::Result<()> {
        self.room_chat_with_mode(body, false)
    }
    pub(crate) fn room_chat_with_mode(&self, body: &[u8], allow_in_battle: bool) -> io::Result<()> {
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        if r.public_key.is_none() || (!allow_in_battle && r.model.phase != Phase::Idle) {
            return Err(err("room chat requires managed waiting room"));
        }
        let in_battle = r.model.phase != Phase::Idle;
        let source = r.member(self.identity, self.connection)?;
        if !source.setup {
            return Err(err("room chat before setup"));
        }
        let authority = r
            .channels
            .get(&self.identity)
            .filter(|channel| channel.connection == self.connection)
            .and_then(|channel| channel.relay_authority.as_ref())
            .filter(|authority| authority.owns(self.identity, self.connection))
            .ok_or_else(|| err("room chat has no current account owner"))?;
        let reply = packet(
            28,
            wire::chat28_from18(&authority.player().display_name, body)?,
        );
        let mut effects = Vec::new();
        for recipient in Runtime::transport_representatives(
            r.model.members.values().filter(|member| member.setup),
        ) {
            let mut batch = Runtime::member_batch(
                recipient.key,
                None,
                0,
                vec![("room-chat28".into(), reply.clone())],
            );
            batch.guard = Guard::RoomChat {
                recipient: recipient.key,
                source: source.key,
                round: r.model.round_generation(),
                in_battle,
            };
            effects.push((recipient.key.identity, batch));
        }
        let next = r.model.clone();
        r.publish(next, effects)
    }
    /// Source revocation/expiry is checked at the recipient's write boundary.
    /// No room lock crosses the database wait. The ordinary serving loop also
    /// reauthorizes the recipient and rechecks the complete membership guard.
    pub(crate) async fn authorize_batch_source(&self, batch: &Batch) -> io::Result<bool> {
        let Guard::RoomChat { source, .. } = batch.guard else {
            return Ok(true);
        };
        if !self.valid(batch) {
            return Ok(false);
        }
        let authority = {
            let r = self.shared.lock().map_err(|_| err("room unavailable"))?;
            r.channels
                .get(&source.identity)
                .and_then(|channel| channel.relay_authority.clone())
                .ok_or_else(|| err("chat source channel unavailable"))?
        };
        Ok(authority.check_idle().await.is_ok() && self.valid(batch))
    }
}
