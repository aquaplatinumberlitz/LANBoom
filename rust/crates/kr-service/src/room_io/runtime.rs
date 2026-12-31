use super::*;

impl Runtime {
    pub(super) fn validate_f2_command_roster(&self, round: u64) -> io::Result<()> {
        if self.model.phase != (Phase::Armed { round })
            || !self.model.valid_round_roster()
            || self.model.members.values().any(|m| {
                self.channels.get(&m.key.identity).is_none_or(|channel| {
                    channel.connection != m.key.connection
                        || channel
                            .relay_authority
                            .as_ref()
                            .is_some_and(|owner| !owner.owns(m.key.identity, m.key.connection))
                })
            })
        {
            return Err(err(
                "F2 runtime requires the current armed round and roster",
            ));
        }
        Ok(())
    }

    pub(super) fn allow_coop_single_team_start(&self) -> bool {
        #[cfg(not(test))]
        {
            self.allow_coop_single_team_start
        }
        #[cfg(test)]
        {
            self.model.allow_coop_single_team_start
        }
    }

    pub(super) fn emit_f3_monhost_132(&self) -> bool {
        #[cfg(not(test))]
        {
            self.emit_f3_monhost_132
        }
        #[cfg(test)]
        {
            self.model.emit_f3_monhost_132
        }
    }

    pub(super) fn emit_f3_spawn_203_204(&self) -> bool {
        #[cfg(not(test))]
        {
            self.emit_f3_spawn_203_204
        }
        #[cfg(test)]
        {
            self.model.emit_f3_spawn_203_204()
        }
    }

    pub(super) fn configured_room_mode(&self) -> Option<u8> {
        self.f2_modes
            .as_ref()
            .and_then(|f2| f2.diagnostic_coop_room_mode)
    }

    pub(super) fn room_mode(&self) -> Option<u8> {
        self.model
            .waiting
            .mode
            .or_else(|| self.configured_room_mode())
    }

    /// Client-projected room mode for `S->C 86/87/121`:
    /// - `15` when a Custom Map (`custom_map_spawns.is_some()`) is selected projects `0` (Normal PvP)
    ///   so `CA.exe` enables Teams A/B/C/D for 2P–8P Custom Map PvP battles instead of locking the
    ///   room in `S02` Solo Practice mode (`22`) with disabled team buttons.
    /// - `15` (`LUYỆN TẬP` Practice) in non-custom selectable catalog rooms projects `22` (`(1, 1)`
    ///   threshold with normal PvP map filter so Solo 1P can practice on `Forest07` / normal maps).
    pub(super) fn wire_room_mode(&self) -> Option<u8> {
        match self.room_mode() {
            Some(15) if self.model.custom_map_spawns.is_some() => Some(0),
            Some(15) if self.maps.is_some() => Some(22),
            other => other,
        }
    }

    pub(super) fn requested_room_mode(&self, request: &wire::Create81) -> io::Result<Option<u8>> {
        if !request.password.is_empty() && !self.rules.c2_c3.utilities {
            return Err(err("passworded create81 requires room utilities"));
        }
        if !self.rules.c2_c3.selected_mode {
            return Ok(None);
        }
        match request.room_mode {
            0 => Ok(Some(0)),
            6 | 8 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20 | 21 | 22 | 25 | 27
            | 28 | 29 | 31 | 32 | 33 | 36 | 39 | 43 => Ok(Some(request.room_mode as u8)),
            _ => Err(err("unsupported selected room mode")),
        }
    }

    pub(super) fn join_access(&self, body: &[u8]) -> io::Result<(wire::JoinSelection, bool)> {
        if self.rules.c2_c3.utilities {
            let (selection, password) = wire::join82_with_password(body)?;
            Ok((selection, password == self.model.waiting.password))
        } else {
            Ok((wire::join82_selection(body)?, true))
        }
    }

    pub(super) fn has_vacancy(&self, additional: usize) -> bool {
        self.has_vacancy_on_side(additional, false)
    }
    pub(super) fn has_vacancy_on_side(&self, additional: usize, bot: bool) -> bool {
        self.model.members.len().saturating_add(additional) <= self.admission_capacity()
            && (0..self.model.capacity())
                .filter(|&slot| {
                    self.model.slot_available(slot as u8) && self.model.allows_side(slot as u8, bot)
                })
                .take(additional)
                .count()
                == additional
    }

    pub(super) fn native_role_start(&self, solo: bool) -> io::Result<bool> {
        Ok(self.maps.is_some()
            && !solo
            && self.wire_room_mode().unwrap_or(0) == 0
            && matches!(
                self.f2_special_mode_for_map()?,
                Some(SpecialMode::Zombie | SpecialMode::Gumiho)
            ))
    }

    pub(super) fn f2_special_mode_for_map(&self) -> io::Result<Option<SpecialMode>> {
        if !self.model.enable_f2_special_mode_authority() {
            return Ok(None);
        }
        let (_, name) = wire::start121_map(self.body(Template::Start121))?;
        // The code is useful for diagnostics, but the KR component family is
        // encoded in the map name.  Matching only one numbered sample (for
        // example `Coloring01`) silently routed Fm/CaJJ/Retro variants to
        // normal PvP.  Keep a single family matcher so every shipped variant
        // uses the same explicit F2 authority route.
        Ok(special_mode_for_map_name(&name))
    }

    pub(super) fn has_f2_runtime(&self) -> bool {
        self.f2_modes
            .as_ref()
            .is_some_and(|f2| f2.installed.is_some())
    }

    pub(super) fn f2_armed(&self) -> bool {
        self.has_f2_runtime() && matches!(self.model.phase, Phase::Armed { .. })
    }

    pub(super) fn f2_fences_packet(&self, opcode: u32) -> bool {
        self.has_f2_runtime()
            && match self.model.phase {
                Phase::Loading { .. } => !matches!(opcode, 79 | 99),
                Phase::Armed { .. } => true,
                _ => false,
            }
    }

    pub(super) fn transport_representatives<'a>(
        members: impl Iterator<Item = &'a Member>,
    ) -> Vec<&'a Member> {
        let mut representatives = std::collections::BTreeMap::new();
        for member in members {
            let entry = representatives
                .entry(member.key.connection)
                .or_insert(member);
            if member.key.visit < entry.key.visit {
                *entry = member;
            }
        }
        representatives.into_values().collect()
    }

    pub(super) fn local_members(&self, primary: Membership) -> io::Result<Vec<Member>> {
        let mut members: Vec<_> = self
            .model
            .members
            .values()
            .filter(|member| member.key.connection == primary.connection)
            .cloned()
            .collect();
        members.sort_by_key(|member| member.key.visit);
        if members.len() != 2
            || members[0].key != primary
            || members.iter().any(|member| {
                self.channels
                    .get(&member.key.identity)
                    .is_none_or(|channel| {
                        channel.connection != primary.connection
                            || channel.relay_authority.as_ref().is_none_or(|owner| {
                                !owner.owns(member.key.identity, primary.connection)
                            })
                    })
            })
        {
            return Err(err("local room roster retired"));
        }
        Ok(members)
    }
    pub(super) fn admission_capacity(&self) -> usize {
        if let Some(spawns) = self.model.custom_map_spawns {
            return self
                .model
                .capacity()
                .min(spawns)
                .min(self.model.capacity() - usize::from(self.model.waiting.ai_slot.is_some()));
        }
        self.maps
            .as_ref()
            .and_then(|maps| maps.choices.get(self.selected_map))
            .map_or(self.model.capacity(), |choice| {
                self.model.capacity().min(choice.spawn_count)
            })
            .min(self.model.capacity() - usize::from(self.model.waiting.ai_slot.is_some()))
    }

    pub(super) fn bomb_cancellation_cells(&self) -> Option<&rules::BombCancellationCells> {
        if !self.rules.map_bomb_cancellation || self.selected_map == usize::MAX {
            return None;
        }
        self.maps.as_ref()?.choices[self.selected_map]
            .bomb_cancellation
            .as_ref()
    }

    pub(super) fn player_spawns(&self, model: &Room) -> io::Result<HashMap<u8, u8>> {
        let limit = self.admission_capacity();
        if model.members.len() > limit {
            return Err(err("current roster exceeds selected map spawn count"));
        }
        let mut slots: Vec<_> = model.members.values().map(|member| member.slot).collect();
        slots.sort_unstable();
        let compact = slots.iter().any(|slot| usize::from(*slot) >= limit);
        Ok(slots
            .into_iter()
            .enumerate()
            .map(|(ordinal, slot)| (slot, if compact { ordinal as u8 } else { slot }))
            .collect())
    }

    pub(super) fn member(&self, id: u32, connection: u64) -> io::Result<Member> {
        self.model
            .members
            .get(&id)
            .filter(|m| m.key.connection == connection)
            .cloned()
            .ok_or_else(|| err("missing/current room membership"))
    }
    pub(super) fn body_opt(&self, key: Template) -> Option<&[u8]> {
        if self.selected_map == usize::MAX {
            return self
                .bodies
                .get(&key)
                .or_else(|| {
                    self.managed_round
                        .as_ref()
                        .and_then(|profile| profile.bodies.get(&key))
                })
                .or_else(|| {
                    self.maps
                        .as_ref()
                        .and_then(|maps| maps.choices.first()?.bodies.get(&key))
                })
                .map(Vec::as_slice);
        }
        self.maps
            .as_ref()
            .and_then(|maps| maps.choices[self.selected_map].bodies.get(&key))
            .or_else(|| {
                self.managed_round
                    .as_ref()
                    .and_then(|profile| profile.bodies.get(&key))
            })
            .or_else(|| self.bodies.get(&key))
            .map(Vec::as_slice)
    }
    pub(super) fn body(&self, key: Template) -> &[u8] {
        self.body_opt(key).expect("validated room template")
    }
    pub(super) fn check_create_mode(&self, team: wire::RoomTeamSelector) -> io::Result<()> {
        if self.f2_modes.as_ref().is_some_and(|f2| {
            f2.policy
                .as_ref()
                .is_some_and(|policy| policy.has_create_override(team))
        }) {
            // A candidate map can refine the rejection, never admit an F2 room.
            self.check_start_dispatch(team).map_err(err)?;
        }
        Ok(())
    }
    pub(super) fn check_start_dispatch(
        &self,
        team: wire::RoomTeamSelector,
    ) -> Result<(), &'static str> {
        if self.selected_map == usize::MAX {
            return Ok(());
        }
        let Some(f2) = &self.f2_modes else {
            return Ok(());
        };
        let Some(policy) = f2.policy.as_ref() else {
            return Ok(());
        };
        if f2.installed.is_none() && !policy.checks_native_start() {
            return Ok(());
        }
        let map = self
            .body_opt(Template::Start121)
            .ok_or("start_map_context_unmeasured")?;
        let map = wire::start121_map_context(map).map_err(|_| "start_map_context_unmeasured")?;
        let selected = self
            .body_opt(Template::Map117)
            .ok_or("map_selection_context_unmeasured")?;
        let selected =
            wire::map117_selection(selected).map_err(|_| "map_selection_context_unmeasured")?;
        policy.check_start(team, &map, selected)
    }
    pub(super) fn reply(&self, key: Template, body: Option<Vec<u8>>) -> Reply {
        let mut payload = body.unwrap_or_else(|| self.body(key).to_vec());
        if key == Template::Map117
            && matches!(self.room_mode(), Some(28 | 29 | 31))
            && payload.len() == 8
            && let Ok(zero_idx) = kr_wire::write_uint(0, Width::U32)
        {
            payload[4..8].copy_from_slice(&zero_idx);
        }
        packet(key.opcode(), payload)
    }
    pub(super) fn player_with_captain(
        &self,
        m: &Member,
        host: Option<PlayerId>,
        is_captain: bool,
    ) -> io::Result<Reply> {
        let owner = self
            .channels
            .get(&m.key.identity)
            .filter(|channel| channel.connection == m.key.connection)
            .and_then(|channel| channel.relay_authority.as_ref())
            .filter(|authority| authority.owns(m.key.identity, m.key.connection));
        let reply = self
            .players
            .get(&m.key.identity)
            .or_else(|| owner.and_then(|_| self.players.values().next()))
            .ok_or_else(|| err("missing current player projection"))?
            .clone();
        let body = if let Some(authority) = owner {
            let tpl = crate::player_template::PlayerTemplate::parse(&reply.payload)?
                .without_room_partner();
            let name_949x =
                kr_wire::kr00967::text949x::encode_name(&authority.player().display_name)?;
            if tpl.supports_cosmetics() {
                tpl.project_account_with_profile(
                    m.key.identity,
                    &name_949x,
                    &m.accessories,
                    m.pet.as_ref(),
                    m.level,
                    m.id_deco,
                )?
            } else {
                tpl.project_account(m.key.identity, &name_949x)?
            }
        } else {
            reply.payload
        };
        Ok(packet(
            106,
            room_wire::player_with_captain(&body, m, host == Some(m.key.identity), is_captain)?,
        ))
    }
    pub(super) fn is_captain_for_model(&self, model: &Room, m: &Member) -> bool {
        self.room_mode() == Some(12) && model.waiting_captain_slots().get(&m.team) == Some(&m.slot)
    }
    pub(super) fn player_for(
        &self,
        model: &Room,
        m: &Member,
        host: Option<PlayerId>,
    ) -> io::Result<Reply> {
        self.player_with_captain(m, host, self.is_captain_for_model(model, m))
    }
    pub(super) fn slot_for(
        &self,
        model: &Room,
        m: &Member,
        host: Option<PlayerId>,
    ) -> io::Result<Reply> {
        self.slot_with_captain(m, host, self.is_captain_for_model(model, m))
    }
    pub(super) fn player(&self, m: &Member, host: Option<PlayerId>) -> io::Result<Reply> {
        self.player_for(&self.model, m, host)
    }
    pub(super) fn slot(&self, m: &Member, host: Option<PlayerId>) -> io::Result<Reply> {
        self.slot_for(&self.model, m, host)
    }
    pub(super) fn slot_with_captain(
        &self,
        m: &Member,
        host: Option<PlayerId>,
        is_captain: bool,
    ) -> io::Result<Reply> {
        let mut reply = self.player_with_captain(m, host, is_captain)?;
        reply.opcode = 110;
        reply.payload = room_wire::slot_with_captain(
            &reply.payload,
            m,
            host == Some(m.key.identity),
            is_captain,
        )?;
        Ok(reply)
    }
    pub(super) fn member_batch(
        key: Membership,
        round: Option<u64>,
        delay: u64,
        packets: Vec<(String, Reply)>,
    ) -> Batch {
        Batch {
            needle_credit_complete: None,
            action_complete: None,
            map_revision: None,
            journal: None,
            origin: None,
            guard: Guard::Member(key, round),
            due: Instant::now() + Duration::from_millis(delay),
            packets,
            setup: None,
            setup_partner: None,
            subject: None,
            bomb_complete: None,
            bomb_partner: None,
            script_blast_complete: None,
            script_blast_partner: None,
            life_complete: None,
            outcome_complete: None,
            outcome_partner: None,
            abort_return_complete: None,
            departure_complete: None,
        }
    }
    pub(super) fn lobby_batch(
        &self,
        id: u32,
        connection: u64,
        delay: u64,
        packets: Vec<(String, Reply)>,
    ) -> Batch {
        Batch {
            needle_credit_complete: None,
            action_complete: None,
            map_revision: None,
            journal: None,
            origin: None,
            guard: Guard::Lobby {
                identity: id,
                connection,
                visit: *self.last_visits.get(&id).unwrap_or(&0),
            },
            due: Instant::now() + Duration::from_millis(delay),
            packets,
            setup: None,
            setup_partner: None,
            subject: None,
            bomb_complete: None,
            bomb_partner: None,
            script_blast_complete: None,
            script_blast_partner: None,
            life_complete: None,
            outcome_complete: None,
            outcome_partner: None,
            abort_return_complete: None,
            departure_complete: None,
        }
    }
    pub(super) fn journal_start(
        &self,
        next: &Room,
    ) -> io::Result<Option<crate::accounts::MatchStart>> {
        if self.journal.is_none() || self.model.phase != Phase::Idle || next.solo_round() {
            return Ok(None);
        }
        let Phase::Loading { round, .. } = next.phase else {
            return Ok(None);
        };
        let room = self
            .public_key
            .ok_or_else(|| err("journal requires room key"))?;
        let (map_code, name) = wire::start121_map(self.body(Template::Start121))?;
        let players = next
            .participants
            .values()
            .map(|p| {
                let member = &p.member;
                let authority = self
                    .channels
                    .get(&member.key.identity)
                    .filter(|c| c.connection == member.key.connection)
                    .and_then(|c| c.relay_authority.as_ref())
                    .filter(|a| a.owns(member.key.identity, member.key.connection))
                    .ok_or_else(|| err("journal participant is not current account owner"))?;
                let player = authority.player();
                Ok(crate::accounts::MatchParticipant {
                    account_id: player.account_id,
                    player_id: player.player_id,
                    slot: member.slot,
                    character_key: member
                        .character
                        .ok_or_else(|| err("journal missing chosen character"))?,
                    team: member.team,
                })
            })
            .collect::<io::Result<Vec<_>>>()?;
        Ok(Some(crate::accounts::MatchStart {
            key: crate::accounts::MatchKey {
                boot_epoch: self.journal.as_ref().expect("journal").epoch(),
                room_session: room.session,
                room_id: room.id.0,
                room_generation: room.generation.try_into().map_err(io::Error::other)?,
                round: round.try_into().map_err(io::Error::other)?,
            },
            map_code,
            map_name: String::from_utf8(name).map_err(io::Error::other)?,
            started_at: crate::match_journal::utc()?,
            players,
        }))
    }
    pub(super) fn journal_departed(&mut self, key: Membership, exit: crate::accounts::MatchExit) {
        if let Some(slot) = self.model.participants.get(&key).map(|p| p.member.slot)
            && let Some(journal) = &mut self.journal
        {
            journal.departed(slot, exit);
        }
    }
    // Reserve every recipient queue entry before publishing any state or batch.
    // Physical TCP delivery can still fail; barrier/recipient fences remain required.
    pub(super) fn reserve_batches(
        &self,
        effects: impl IntoIterator<Item = (u32, Batch)>,
    ) -> io::Result<Vec<(mpsc::OwnedPermit<Batch>, Batch)>> {
        let mut reserved = Vec::new();
        for (id, mut batch) in effects {
            let channel = self
                .channels
                .get(&id)
                .ok_or_else(|| err("missing recipient channel"))?;
            let permit = channel
                .sender
                .clone()
                .try_reserve_owned()
                .map_err(|_| err("room recipient queue unavailable"))?;
            batch.origin = Some((self.scope.clone(), id, channel.connection));
            reserved.push((permit, batch));
        }
        Ok(reserved)
    }

    pub(super) fn publish(&mut self, next: Room, effects: Vec<(u32, Batch)>) -> io::Result<()> {
        self.publish_outcome(next, effects, None)
    }

    pub(super) fn outcome_batches(
        &self,
        next: &Room,
        round: u64,
        mut rank: Reply,
        returning: Reply,
    ) -> io::Result<Vec<(u32, Batch)>> {
        let contacts = next.elimination_contacts();
        let saves = if matches!(self.room_mode(), Some(0 | 12)) {
            next.rescue_counts()
        } else {
            [0; 8]
        };
        if !contacts.is_empty() || saves != [0; 8] {
            rank.payload = wire::patch_rank175_scores(&rank.payload, &contacts, &saves)?;
        }
        let mut effects = Vec::new();
        // Native return snapshots were observed in room slot order. Account
        // IDs can be allocated in a different order than room admission.
        let mut slots: Vec<_> = next.members.values().collect();
        slots.sort_unstable_by_key(|member| member.slot);
        let mut refresh = Vec::new();
        if next.player_round() {
            for participant in next.participants.values().filter(|p| p.departed.is_some()) {
                refresh.push((
                    "departure107".into(),
                    packet(107, room_wire::removal(&participant.member)?),
                ));
            }
        }
        for (i, member) in slots.into_iter().enumerate() {
            refresh.push((
                format!("refresh110-{i}"),
                self.slot_for(next, member, next.host)?,
            ));
        }
        if let Some(hc) = next.hidden_catch.as_ref() {
            for (lbl, op, body) in hc.waiting_sync_packets()? {
                refresh.push((lbl.into(), packet(op, body)));
            }
        }
        for peer in Runtime::transport_representatives(next.members.values()) {
            // Keep the measured 5s/8s KR result-screen hold in full-game mode too so
            // players have time to read EXP/Lucci/rank before returning to the waiting room.
            // (The 1.0s post-death settle before `rank175` handles ending the match promptly.)
            let schedule = [
                (0, vec![("rank175".into(), rank.clone())], false),
                (5000, vec![("return180".into(), returning.clone())], false),
                (8000, refresh.clone(), true),
            ];
            for (delay, packets, complete) in schedule {
                let mut batch = Runtime::member_batch(peer.key, Some(round), delay, packets);
                batch.guard = Guard::Outcome(peer.key, round);
                if complete {
                    batch.outcome_complete = Some((peer.key, round));
                    batch.outcome_partner = next
                        .members
                        .values()
                        .find(|m| m.key != peer.key && m.key.connection == peer.key.connection)
                        .map(|m| m.key);
                }
                effects.push((peer.key.identity, batch));
            }
        }
        Ok(effects)
    }

    pub(super) fn publish_outcome(
        &mut self,
        next: Room,
        effects: Vec<(u32, Batch)>,
        explicit_result: Option<crate::four_results::Outcome>,
    ) -> io::Result<()> {
        let reserved = self.reserve_batches(effects)?;
        // There is no remote endpoint or two-participant journal entry for
        // an opted-in one-player round.
        if !next.solo_round() {
            if let Some(relay) = &mut self.relay {
                relay.transition(&next)?;
            }
            if let Some(authenticated) = &mut self.authenticated {
                authenticated.transition(&next)?;
            }
        }
        let begun = self.journal_start(&next)?;
        let ending = self.journal.is_some()
            && !self.model.solo_round()
            && matches!(self.model.phase, Phase::Armed { .. })
            && matches!(next.phase, Phase::Ending { .. });
        let outcome = if ending {
            Some(
                explicit_result
                    .or_else(|| crate::four_results::outcome(&self.model, Instant::now()))
                    .ok_or_else(|| err("journal missing current outcome"))?,
            )
        } else {
            None
        };
        let aborting = self.journal.is_some()
            && (next.members.is_empty()
                || (matches!(
                    self.model.phase,
                    Phase::Loading { .. } | Phase::Armed { .. }
                ) && next.phase == Phase::Idle));
        if let Some(journal) = &mut self.journal {
            if let Some(start) = begun {
                journal.begin(start)?;
            }
            if let Some(result) = outcome {
                journal.set_pickup_lucci(self.model.pickups.lucci_by_slot());
                match result {
                    crate::four_results::Outcome::Team(team) => journal.finish(team)?,
                    crate::four_results::Outcome::TimedWin(team) => journal.timed_win(team)?,
                    crate::four_results::Outcome::TimedDraw => journal.timed_draw()?,
                    crate::four_results::Outcome::AllDead
                        if self.model.monsters.is_some()
                            && self.model.coop_single_team_round_active() =>
                    {
                        journal.coop_defeat(false)?
                    }
                    crate::four_results::Outcome::AllDead => journal.all_dead()?,
                    crate::four_results::Outcome::CoopTimeout => journal.coop_defeat(true)?,
                    crate::four_results::Outcome::CoopVictory => {
                        let coop_team = self
                            .model
                            .participants
                            .values()
                            .next()
                            .map_or(0, |p| p.member.team);
                        journal.finish(coop_team)?
                    }
                }
            } else if aborting {
                journal.cancel(if next.members.is_empty() {
                    crate::accounts::MatchEndReason::NoPlayers
                } else {
                    crate::accounts::MatchEndReason::LoadingAborted
                })?;
            }
        }
        self.model = next;
        for (permit, mut batch) in reserved {
            batch.journal = self.journal.as_ref().and_then(|j| j.ticket());
            permit.send(batch);
        }
        Ok(())
    }
    pub(super) fn waiting_effects(
        &self,
        next: &Room,
        label: &str,
        reply: Reply,
    ) -> Vec<(u32, Batch)> {
        Self::transport_representatives(
            next.members
                .values()
                .filter(|m| m.setup || self.requested.contains(&m.key)),
        )
        .into_iter()
        .map(|peer| {
            (
                peer.key.identity,
                Self::member_batch(peer.key, None, 0, vec![(label.into(), reply.clone())]),
            )
        })
        .collect()
    }

    pub(super) fn kick_guest(
        &self,
        next: &mut Room,
        target: Membership,
    ) -> io::Result<Vec<(u32, Batch)>> {
        if next.phase != Phase::Idle || !next.current(target) || next.host == Some(target.identity)
        {
            return Err(err("kick target must be a current idle guest"));
        }
        let member = &next.members[&target.identity];
        if next
            .members
            .values()
            .any(|peer| peer.key != target && peer.key.connection == target.connection)
        {
            return Err(err("kick of a shared transport is unsupported"));
        }
        let remove = packet(107, wire::kicked107(member.slot, target.identity)?);
        next.leave(target)?;
        let mut effects = self.waiting_effects(next, "kick107", remove.clone());
        effects.push((
            target.identity,
            self.lobby_batch(
                target.identity,
                target.connection,
                0,
                vec![
                    ("kick107".into(), remove),
                    ("return241".into(), self.ready.clone()),
                    ("return91".into(), self.reply(Template::Listing91, None)),
                ],
            ),
        ));
        for peer in Self::transport_representatives(next.members.values().filter(|m| m.setup)) {
            let slots = next
                .members
                .values()
                .filter(|m| m.setup)
                .map(|m| Ok(("kick-ready110".into(), self.slot(m, next.host)?)))
                .collect::<io::Result<Vec<_>>>()?;
            effects.push((
                peer.key.identity,
                Self::member_batch(peer.key, None, 0, slots),
            ));
        }
        Ok(effects)
    }

    pub(super) fn waiting_projections(&self, member: &Member) -> io::Result<Vec<(String, Reply)>> {
        let mut packets = Vec::new();
        if self.wire_room_mode() != self.room_mode()
            && let Some(mode) = self.wire_room_mode()
            && !self.title.is_empty()
        {
            // When the client's DlgCreateRoom selected mode (e.g. 16 HỢP SỨC or 15 Practice)
            // differs from wire_room_mode (14 Monster Co-op / 22 Solo PvP), CPrepareStage::OnEnter
            // skips SetFilterMode on the creator (0x006E4821: CreatedByMe == 1). Emitting S->C 97
            // right after Map117 runs OnRoomOptions97 (0x006F1974 -> 0x006F19E0 -> 0x00E00380)
            // unconditionally so cMapTable::filter_mode matches wire_room_mode on the host too.
            let opts = wire::RoomOptions90 {
                title: self.title.clone(),
                password: self.model.waiting.password.clone(),
                options: Some((self.selector as u8, mode)),
            };
            packets.push(("options97".into(), packet(97, opts.encode()?)));
        }
        for slot in 0..self.model.capacity() as u8 {
            if self.model.waiting.closed & (1 << slot) != 0 {
                let toggle = wire::SlotToggle {
                    slot,
                    enabled: false,
                };
                packets.push(("closed115".into(), packet(115, toggle.encode()?)));
            }
        }
        if let (Some(slot), Some(value)) = (self.model.waiting.ai_slot, self.rules.c2_c3.ai_value) {
            packets.push((
                "ai111".into(),
                packet(111, wire::ai_slot111(slot, true, member.slot, value)?),
            ));
        }
        if let Some(hc) = &self.model.hidden_catch {
            for (label, opcode, payload) in hc.waiting_sync_packets()? {
                packets.push((label.into(), packet(opcode, payload)));
            }
        }
        Ok(packets)
    }

    pub(super) fn select_waiting_map(
        &self,
        next: &mut Room,
        host: Membership,
        chosen: usize,
        effects: &mut Vec<(u32, Batch)>,
    ) -> io::Result<(usize, u64)> {
        next.choose_map(host)?;
        let choice = &self.maps.as_ref().expect("catalog").choices[chosen];
        next.terrain = choice.terrain.clone();
        next.pickups.finish();
        next.last_blast = None;
        let mut map_body = choice.bodies[&Template::Map117].clone();
        if matches!(next.waiting.mode, Some(28 | 29 | 31))
            && map_body.len() == 8
            && let Ok(zero_idx) = kr_wire::write_uint(0, Width::U32)
        {
            map_body[4..8].copy_from_slice(&zero_idx);
        }
        let map = packet(117, map_body);
        let revision = self
            .map_revision
            .checked_add(1)
            .ok_or_else(|| err("map revision exhausted"))?;
        for peer in next
            .members
            .values()
            .filter(|m| m.setup || self.requested.contains(&m.key))
        {
            let mut packets = vec![("selected117".into(), map.clone())];
            for subject in next.members.values().filter(|m| m.setup) {
                packets.push((
                    format!("map-ready110-{}", subject.slot),
                    self.slot(subject, next.host)?,
                ));
            }
            let mut batch = Self::member_batch(peer.key, None, 0, packets);
            batch.map_revision = Some(revision);
            effects.push((peer.key.identity, batch));
        }
        Ok((chosen, revision))
    }

    pub(super) fn begin_pickups(
        &self,
        round: u64,
        catalog: &pickups::Catalog,
    ) -> io::Result<pickups::Round> {
        if self.model.waiting.no_items {
            pickups::Round::begin(round, &pickups::Catalog::default())
        } else {
            pickups::Round::begin(round, catalog)
        }
    }

    pub(super) fn catalog_for_round(
        &self,
        round: u64,
        catalog: &pickups::Catalog,
    ) -> pickups::Catalog {
        if !self.item_layout.seeded() {
            return catalog.clone();
        }
        let seed =
            self.item_seed.wrapping_add(round).rotate_left(17) ^ self.map_revision.rotate_left(31);
        catalog.seeded_variant(seed)
    }

    pub(super) fn round_floor_reply(&self, catalog: &pickups::Catalog) -> io::Result<Reply> {
        if self.model.waiting.no_items {
            Ok(packet(582, wire::empty_floor582()?))
        } else if !self.item_layout.seeded() {
            Ok(self.reply(Template::Floor582, None))
        } else {
            Ok(packet(582, catalog.to_floor_body()?))
        }
    }

    pub(super) fn random_waiting_map(
        &self,
        players: usize,
        theme_gt1: Option<u8>,
    ) -> io::Result<usize> {
        self.random_waiting_map_for_mode(players, theme_gt1, self.room_mode())
    }

    pub(super) fn random_waiting_map_for_mode(
        &self,
        players: usize,
        theme_gt1: Option<u8>,
        mode: Option<u8>,
    ) -> io::Result<usize> {
        let catalog = self
            .maps
            .as_ref()
            .ok_or_else(|| err("Random Map requires a map catalog"))?;
        let monster_mode = mode == Some(14);
        let hidden_rows = if monster_mode {
            self.bodies
                .get(&Template::Table238)
                .map(|body| crate::map_profile::unselectable_table_rows(body))
                .unwrap_or_default()
        } else {
            std::collections::HashSet::new()
        };
        let is_monster_choice = |choice: &crate::map_profile::Choice| {
            !hidden_rows.contains(&choice.index)
                && choice
                    .bodies
                    .get(&Template::Start121)
                    .and_then(|b| wire::start121_map(b).ok())
                    .is_some_and(|(_, name)| {
                        let n = name.as_slice();
                        n.starts_with(b"Mon")
                            || n.starts_with(b"Fm_Mon")
                            || n.starts_with(b"CAhero")
                    })
        };
        let theme = theme_gt1.filter(|&g| g != 0x00 && g != 0x0b);
        let themed_eligible = theme
            .map(|gt1| {
                catalog
                    .choices
                    .iter()
                    .enumerate()
                    .filter(|(_, choice)| {
                        choice.theme_gt1 == gt1
                            && choice.spawn_count >= players
                            && (!monster_mode || is_monster_choice(choice))
                    })
                    .map(|(index, _)| index)
                    .collect::<Vec<_>>()
            })
            .filter(|v| !v.is_empty());
        let all_eligible = themed_eligible.unwrap_or_else(|| {
            catalog
                .choices
                .iter()
                .enumerate()
                .filter(|(_, choice)| {
                    choice.spawn_count >= players && (!monster_mode || is_monster_choice(choice))
                })
                .map(|(index, _)| index)
                .collect::<Vec<_>>()
        });
        let mut choices = if monster_mode {
            all_eligible
        } else if catalog.choices.len() > 16 {
            let pvp_only = all_eligible
                .iter()
                .copied()
                .filter(|&index| {
                    let choice = &catalog.choices[index];
                    let Some((_, name)) = choice
                        .bodies
                        .get(&Template::Start121)
                        .and_then(|b| wire::start121_map(b).ok())
                    else {
                        return false;
                    };
                    let n = name.as_slice();
                    !is_f3_pve_map(Some((choice.code, n)))
                        && !n.starts_with(b"Hidden")
                        && !n.starts_with(b"Hdn_")
                        && !n.starts_with(b"Fm_")
                        && !n.starts_with(b"RPG")
                        && !n.starts_with(b"Bonus")
                        && !n.starts_with(b"Ex")
                        && !n.starts_with(b"DarkKnight")
                        && !n.starts_with(b"WhiteAngel")
                        && !n.starts_with(b"DragonPalace")
                        && !n.starts_with(b"Alche_")
                        && !n.starts_with(b"Holloween")
                        && !n.starts_with(b"WS_")
                        && !n.starts_with(b"Tutorial")
                        && !n.starts_with(b"Practice")
                        && !n.starts_with(b"SuperFighter")
                        && !n.starts_with(b"CAhero")
                })
                .collect::<Vec<_>>();
            if pvp_only.is_empty() {
                all_eligible
            } else {
                pvp_only
            }
        } else {
            all_eligible
        };
        if choices.len() > 1 {
            choices.retain(|&index| index != self.selected_map);
        }
        if choices.is_empty() {
            return Err(err("no eligible Random Map choice"));
        }
        let random = getrandom::u64().map_err(io::Error::other)?;
        Ok(choices[(random % choices.len() as u64) as usize])
    }
}
/// Resolve every shipped KR map variant to its measured F2 component family.
/// Prefix matching is intentional: numbered suffixes and `Fm_`/`CaJJ_`/
/// `RetroWriggleN` variants share the same native component, while unknown
/// names remain on the normal PvP path.
pub fn special_mode_for_map_name(name: &[u8]) -> Option<SpecialMode> {
    let families: &[(&[u8], SpecialMode)] = &[
        (b"Baseball", SpecialMode::Baseball),
        (b"Bula", SpecialMode::Bula),
        (b"ExBula", SpecialMode::Bula),
        (b"CAhero", SpecialMode::Cahero),
        (b"CAPong", SpecialMode::Capong),
        (b"CaJJ_CAPong", SpecialMode::Capong),
        (b"Fm_CAPong", SpecialMode::Capong),
        (b"Coloring", SpecialMode::Coloring),
        (b"Fm_Coloring", SpecialMode::Coloring),
        (b"Clover", SpecialMode::Clover),
        (b"CaJJ_Clover", SpecialMode::Clover),
        (b"Fm_Clover", SpecialMode::Clover),
        (b"Gumiho", SpecialMode::Gumiho),
        (b"Hamster", SpecialMode::Hamster),
        (b"Rabbit", SpecialMode::Rabbit),
        (b"RescueET", SpecialMode::RescueEt),
        (b"Fm_RescueET", SpecialMode::RescueEt),
        (b"SnowyFields", SpecialMode::SnowyFields),
        (b"SuperFighter", SpecialMode::SuperFighter),
        (b"Zombie", SpecialMode::Zombie),
        (b"Kart", SpecialMode::Kart),
        (b"PopcadeA", SpecialMode::PopcadeA),
        (b"PopcadeB", SpecialMode::PopcadeB),
        (b"PopcadeC", SpecialMode::PopcadeC),
        (b"Wriggle", SpecialMode::Wriggle),
        (b"CaJJ_Wriggle", SpecialMode::Wriggle),
        (b"Fm_Wriggle", SpecialMode::Wriggle),
        (b"RetroWriggleN", SpecialMode::Wriggle),
        (b"Zzolman", SpecialMode::Zzolman),
    ];
    families
        .iter()
        .find_map(|(prefix, mode)| name.starts_with(prefix).then_some(*mode))
}
