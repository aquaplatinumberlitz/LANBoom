use super::*;

fn hex_preview(body: &[u8]) -> String {
    body.iter().take(32).map(|b| format!("{b:02x}")).collect()
}

fn hex_preview_limit(body: &[u8], limit: usize) -> String {
    body.iter()
        .take(limit)
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Session {
    pub(super) fn packet_owned(
        &self,
        opcode: u32,
        body: &[u8],
        expected: Option<Membership>,
        selection_roster: Option<(&[u32], bool)>,
    ) -> io::Result<Observation> {
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        if r.channels
            .get(&self.identity)
            .is_none_or(|c| c.connection != self.connection)
        {
            return Err(err("stale room channel"));
        }
        if r.public_key.is_some()
            && r.managed_round.is_none()
            && !matches!(opcode, 81 | 82 | 585 | 86 | 528 | 96 | 266 | 205)
            && !(r.rules.player_choices && matches!(opcode, 92 | 95 | 97))
            && !(r.rules.c2_c3.utilities && matches!(opcode, 90 | 101 | 102 | 103 | 105 | 118))
        {
            return Err(err("managed room selection does not yet serve gameplay"));
        }
        let observe_f3_spawn = r.emit_f3_spawn_203_204() && is_f3_probe_opcode(opcode);
        if r.f2_fences_packet(opcode)
            && Self::handles(opcode)
            && !observe_f3_spawn
            && !matches!(opcode, 203 | 205 | 306)
        {
            if matches!(opcode, 81 | 82) {
                return Err(err("F2 runtime freezes admission during a round"));
            }
            r.member(self.identity, self.connection)?;
            // The carrier loaded through the normal KR barrier. Its client
            // reports grant no F2 event or legacy result authority.
            return Ok(Observation::default());
        }
        if expected.is_some_and(|key| {
            !r.model.current(key)
                || key.identity != self.identity
                || key.connection != self.connection
        }) {
            return Err(err("stale persisted character completion"));
        }
        if opcode == 44 {
            // Polite CA Hero / Lua quest trigger guard (`13B` `C->S 44`): consume with 0 disconnects.
            if wire::f2_special::LuaQuestTrigger44::decode(body).is_ok() || body.len() <= 64 {
                return Ok(Observation::default());
            }
            return Err(err("unsupported Lua trigger 44 envelope"));
        }
        if r.model.hidden_catch.is_some()
            && is_hidden_catch_opcode(opcode)
            && !is_hidden_catch_start_trigger(r.room_mode(), opcode)
        {
            let member = r.member(self.identity, self.connection)?;
            let selector = r.selector;
            match opcode {
                wire::hidden_catch::HC_C2S_READY_240 => {
                    let mut next = r.model.clone();
                    next.hidden_catch
                        .as_mut()
                        .expect("hc")
                        .record_ready_240(member.slot);
                    let mut effects = Vec::new();
                    if let Phase::Armed { round } = next.phase {
                        let roster = next
                            .members
                            .values()
                            .map(|m| (m.slot, m.team))
                            .collect::<Vec<_>>();
                        let hc_pkts = next
                            .hidden_catch
                            .as_mut()
                            .expect("hc")
                            .try_start_round(&roster, Instant::now())?;
                        let hc_replies: Vec<(String, Reply)> = hc_pkts
                            .into_iter()
                            .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                            .collect();
                        if !hc_replies.is_empty() {
                            for peer in Runtime::transport_representatives(next.members.values()) {
                                effects.push((
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(round),
                                        400,
                                        hc_replies.clone(),
                                    ),
                                ));
                            }
                        }
                    }
                    r.publish(next, effects)?;
                    return Ok(Observation::default());
                }
                wire::hidden_catch::HC_C2S_SPACE_CLICK_237
                | wire::hidden_catch::HC_C2S_ITEM_USE_245 => {
                    let Phase::Armed { round } = r.model.phase else {
                        return Ok(Observation::default());
                    };
                    let hc_pkts = r
                        .model
                        .hidden_catch
                        .as_mut()
                        .expect("hc")
                        .on_stamp_trigger_127(member.slot)?;
                    if !hc_pkts.is_empty() {
                        let replies: Vec<(String, Reply)> = hc_pkts
                            .into_iter()
                            .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                            .collect();
                        let effects = vec![(
                            member.key.identity,
                            Runtime::member_batch(member.key, Some(round), 0, replies),
                        )];
                        let next = r.model.clone();
                        r.publish(next, effects)?;
                    }
                    return Ok(Observation::default());
                }
                wire::hidden_catch::HC_C2S_CLICK_238 => {
                    let Phase::Armed { round } = r.model.phase else {
                        return Ok(Observation::default());
                    };
                    let roster = r
                        .model
                        .members
                        .values()
                        .map(|m| (m.slot, m.team))
                        .collect::<Vec<_>>();
                    let (hc_packets, settled_winner) =
                        r.model.hidden_catch.as_mut().expect("hc").on_click_238(
                            member.slot,
                            body,
                            &roster,
                            selector,
                            Instant::now(),
                        )?;
                    if let Some(winner_slot) = settled_winner {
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
                                let mut pre_batch = Runtime::member_batch(
                                    peer.key,
                                    Some(round),
                                    0,
                                    pre_packets.clone(),
                                );
                                pre_batch.guard = Guard::Outcome(peer.key, round);
                                effects.insert(0, (peer.key.identity, pre_batch));
                            }
                        }
                        r.publish_outcome(
                            next,
                            effects,
                            Some(crate::four_results::Outcome::Team(win_team)),
                        )?;
                        let reward = if member.slot == winner_slot {
                            crate::hidden_catch::HC_WIN_LUCCI_REWARD
                        } else {
                            0
                        };
                        return Ok(Observation {
                            hc_lucci_reward: reward,
                            ..Observation::default()
                        });
                    }
                    if !hc_packets.is_empty() {
                        let replies: Vec<(String, Reply)> = hc_packets
                            .into_iter()
                            .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                            .collect();
                        let effects = Runtime::transport_representatives(r.model.members.values())
                            .into_iter()
                            .map(|peer| {
                                (
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(round),
                                        0,
                                        replies.clone(),
                                    ),
                                )
                            })
                            .collect();
                        let next = r.model.clone();
                        r.publish(next, effects)?;
                    }
                    return Ok(Observation::default());
                }
                wire::hidden_catch::HC_C2S_HINT_231 => {
                    let Phase::Armed { round } = r.model.phase else {
                        return Ok(Observation::default());
                    };
                    let hc_packets = r
                        .model
                        .hidden_catch
                        .as_mut()
                        .expect("hc")
                        .on_hint_231(member.slot, body)?;
                    if !hc_packets.is_empty() {
                        let replies: Vec<(String, Reply)> = hc_packets
                            .into_iter()
                            .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                            .collect();
                        let effects = Runtime::transport_representatives(r.model.members.values())
                            .into_iter()
                            .map(|peer| {
                                (
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(round),
                                        0,
                                        replies.clone(),
                                    ),
                                )
                            })
                            .collect();
                        let next = r.model.clone();
                        r.publish(next, effects)?;
                    }
                    return Ok(Observation::default());
                }
                wire::hidden_catch::HC_C2S_RETURN_ROOM_248 => {
                    let mut next = r.model.clone();
                    let hc_packets = next
                        .hidden_catch
                        .as_mut()
                        .expect("hc")
                        .on_return_room_248(body, selector)?;
                    if let Phase::Ending { round, .. } = next.phase {
                        let keys: Vec<_> = next.members.values().map(|m| m.key).collect();
                        for k in keys {
                            let _ = next.refreshed(k, round);
                        }
                    }
                    let mut replies: Vec<(String, Reply)> = hc_packets
                        .into_iter()
                        .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                        .collect();
                    let mut slots: Vec<_> = next.members.values().collect();
                    slots.sort_unstable_by_key(|m| m.slot);
                    for (i, m) in slots.into_iter().enumerate() {
                        replies.push((format!("refresh110-{i}"), r.slot_for(&next, m, next.host)?));
                    }
                    let effects = Runtime::transport_representatives(next.members.values())
                        .into_iter()
                        .map(|peer| {
                            (
                                peer.key.identity,
                                Runtime::member_batch(peer.key, None, 0, replies.clone()),
                            )
                        })
                        .collect();
                    r.publish(next, effects)?;
                    return Ok(Observation::default());
                }
                _ => {
                    let hc_packets = r
                        .model
                        .hidden_catch
                        .as_mut()
                        .expect("hc")
                        .on_waiting_packet(opcode, body)?;
                    if !hc_packets.is_empty() {
                        let replies: Vec<(String, Reply)> = hc_packets
                            .into_iter()
                            .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                            .collect();
                        let effects = Runtime::transport_representatives(r.model.members.values())
                            .into_iter()
                            .map(|peer| {
                                (
                                    peer.key.identity,
                                    Runtime::member_batch(peer.key, None, 0, replies.clone()),
                                )
                            })
                            .collect();
                        let next = r.model.clone();
                        r.publish(next, effects)?;
                    }
                    return Ok(Observation::default());
                }
            }
        }
        if r.model.handles_f2_inround(opcode) {
            let member = r.member(self.identity, self.connection)?;
            let Phase::Armed { round } = r.model.phase else {
                return Ok(Observation::default());
            };
            let mut next = r.model.clone();
            let (live_packets, live_winner) =
                next.observe_f2_inround_live(member.key, opcode, body)?;
            let mut live_effects = Vec::new();
            if !live_packets.is_empty() {
                let replies: Vec<(String, Reply)> = live_packets
                    .into_iter()
                    .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                    .collect();
                for peer in Runtime::transport_representatives(next.members.values()) {
                    live_effects.push((
                        peer.key.identity,
                        Runtime::member_batch(peer.key, Some(round), 0, replies.clone()),
                    ));
                }
            }
            // Only auto-settle live rooms (`maps.is_some()` or Captain `219`) so non-catalog
            // operator F2 unit probes continue to wait for explicit `operator_f2` commands!
            let allow_auto_settle =
                r.maps.is_some() || opcode == wire::f2_special::CaptainEvent219::OPCODE;
            if allow_auto_settle && let Some(winner) = live_winner {
                if next.f2_special_mode().is_some()
                    && let Some(seq) = next.f2_special_next_sequence()
                {
                    let result =
                        next.settle_f2_special_mode(round, seq, Some(winner), r.selector)?;
                    let rank175_body = if r.maps.is_some() {
                        let roster = next
                            .participants
                            .values()
                            .map(|p| (p.member.slot, p.member.team))
                            .collect::<Vec<_>>();
                        wire::rank175_players_outcome(
                            &roster,
                            winner,
                            next.team_result_perfect(winner),
                        )?
                    } else {
                        result.rank175
                    };
                    let mut effects = live_effects;
                    // Settlement already changed Armed -> Ending. Deliver the
                    // final role change under the same round guard as rank175.
                    if matches!(opcode, 182 | 236) {
                        for (_, batch) in &mut effects {
                            if let Guard::Member(key, Some(_)) = batch.guard {
                                batch.guard = Guard::Outcome(key, round);
                            }
                        }
                    }
                    effects.extend(r.outcome_batches(
                        &next,
                        round,
                        packet(wire::f2_result175::RESULT175_OPCODE, rank175_body),
                        packet(wire::f2_result175::RETURN180_OPCODE, result.return180),
                    )?);
                    r.publish_outcome(
                        next,
                        effects,
                        Some(crate::four_results::Outcome::Team(winner)),
                    )?;
                    return Ok(Observation::default());
                }
                if opcode == wire::f2_special::CaptainEvent219::OPCODE {
                    let roster = next
                        .participants
                        .values()
                        .map(|p| (p.member.slot, p.member.team))
                        .collect::<Vec<_>>();
                    let rank = packet(
                        175,
                        wire::rank175_players_outcome(
                            &roster,
                            winner,
                            next.team_result_perfect(winner),
                        )?,
                    );
                    let returning =
                        packet(180, crate::four_results::return_body(r.selector as u8)?);
                    next.end(round)?;
                    let mut effects = live_effects;
                    effects.extend(r.outcome_batches(&next, round, rank, returning)?);
                    r.publish_outcome(
                        next,
                        effects,
                        Some(crate::four_results::Outcome::Team(winner)),
                    )?;
                    return Ok(Observation::default());
                }
            }
            r.publish(next, live_effects)?;
            return Ok(Observation::default());
        }
        if r.model
            .stage_clear
            .as_ref()
            .is_some_and(|stage| stage.pending.is_some())
            && !matches!(opcode, 147 | 86)
        {
            r.member(self.identity, self.connection)?;
            return Ok(Observation::default());
        }
        let mut next = r.model.clone();
        let mut effects = Vec::new();
        let mut new_keys = Vec::new();
        let mut map_choice = None;
        let mut character_rejection = None;
        let mut requested = None;
        let mut remove_requested = Vec::new();
        let mut loaded_endpoints = Vec::new();
        let mut roster_pairs = Vec::new();
        let mut room_choice = None;
        let mut listing_changed = false;
        let mut dropped_after_abort = false;
        let mut pickup = None;
        let mut character_stats = Vec::new();
        let mut bomb = None;
        let mut terrain_notice = None;
        let mut life = None;
        let mut f3_monhost = None;
        let mut soft_guard_ignored: Option<(&'static str, u32, usize, Option<u16>)> = None;
        let mut soft_guard_hex: Option<String> = None;
        let mut soft_guard_detail: Option<String> = None;
        match opcode {
            79 => {
                // Single-local-player observation after Start121.
                let member = r.member(self.identity, self.connection)?;
                let [0x5b, selected] = body else {
                    return Err(err("unsupported observed79 profile/body"));
                };
                let catalog = r
                    .managed_round
                    .as_ref()
                    .and_then(|p| p.characters.as_ref())
                    .ok_or_else(|| err("unsupported observed79 profile/body"))?;
                let selected = read_uint(&[*selected], Width::U8).map_err(io::Error::other)? as u8;
                if (r.rules.allow_class_c_characters
                    && member.character.is_some_and(|key| {
                        catalog.get(key).is_ok()
                            && crate::characters::class_c_loading79_matches(key, selected)
                    }))
                    || member.character.is_some_and(|key| {
                        matches!(key, 3000..=3004)
                            && catalog.get(key).is_ok()
                            && (selected == key.to_le_bytes()[0] || selected == 5 || selected == 0)
                    })
                    || (r.room_mode() == Some(12)
                        && member.character.is_some_and(|key| {
                            catalog.get(key).is_ok()
                                && (u16::from(selected) == key
                                    || selected == 0
                                    || selected
                                        == (wire::f2_special::captain_character_for_base(key)
                                            & 0xFF)
                                            as u8)
                        }))
                {
                    if selected == 0
                        && next.round_generation() > 0
                        && matches!(next.phase, Phase::Idle | Phase::Ending { .. })
                    {
                        // Ignore post-return Class C 79=(1,0) fallback emitted after round end.
                    } else {
                        // Adapt the staged member to the existing exact-match
                        // guard. Publish only its observation bit; the u16 choice
                        // stays intact even when the client reports its fallback.
                        let staged = next
                            .members
                            .get_mut(&self.identity)
                            .expect("current member");
                        staged.character = Some(u16::from(selected));
                        let observation = next.observe_loading79(member.key, selected);
                        next.members
                            .get_mut(&self.identity)
                            .expect("current member")
                            .character = member.character;
                        observation?;
                    }
                } else {
                    next.observe_loading79(member.key, selected)?;
                }
            }
            528 => {
                if !body.is_empty() {
                    return Err(err("cache528 must be empty"));
                }
                if r.rules.c2_c3.utilities {
                    let now = Instant::now();
                    if let Ok(mut guard) = self.last_table238_sent.lock() {
                        if guard.is_some_and(|prev| {
                            now.saturating_duration_since(prev) < Duration::from_secs(5)
                        }) {
                            return Ok(Observation::default());
                        }
                        *guard = Some(now);
                    }
                }
                let mut batch = r.lobby_batch(
                    self.identity,
                    self.connection,
                    0,
                    vec![("table238".into(), r.reply(Template::Table238, None))],
                );
                batch.guard = Guard::Channel;
                effects.push((self.identity, batch));
            }
            81 | 82 => {
                let (title, selector) = if opcode == 81 {
                    let (request, raw_selector) = if r.rules.c2_c3.utilities {
                        wire::create81_with_c2_utilities(body)?
                    } else {
                        let req = wire::create81(body)?;
                        let sel = req.team_selector as u8;
                        (req, sel)
                    };
                    r.check_create_mode(request.team_selector)?;
                    let mode = r.requested_room_mode(&request)?;
                    if r.public_key.is_some() && next.waiting.mode != mode {
                        return Err(err("selected room mode changed during creation"));
                    }
                    next.waiting.mode = mode;
                    next.waiting.password = request.password;
                    if r.rules.c2_c3.utilities && !matches!(mode, Some(28 | 29 | 31)) {
                        let random_sel = r.rules.c2_c3.random_map_selector.or(Some(2));
                        let no_item_sel = r.rules.c2_c3.no_item_selector.or(Some(3));
                        if Some(raw_selector) == random_sel {
                            next.waiting.random_map = true;
                        }
                        if Some(raw_selector) == no_item_sel {
                            next.waiting.no_items = true;
                        }
                    }
                    if let Some(m) = mode
                        && wire::hidden_catch::is_hidden_catch_room_mode(m)
                    {
                        let (diff, theme) = wire::hidden_catch::create81_hidden_catch_params(body)?;
                        next.hidden_catch = Some(HiddenCatchRoomState::new(m, diff, theme));
                        next.set_allow_coop_single_team_start(true);
                    }
                    if mode == Some(33) {
                        next.set_allow_coop_single_team_start(true);
                    }
                    if let Some(catalog) = r.maps.as_ref()
                        && let Some(chosen) = match mode {
                            Some(14) => catalog.choices.iter().position(|c| c.code == 774),
                            Some(15) => catalog
                                .choices
                                .iter()
                                .position(|c| c.code == 307)
                                .or_else(|| catalog.choices.iter().position(|c| c.code == 1126)),
                            Some(16) => catalog.choices.iter().position(|c| c.code == 288),
                            Some(33) => catalog
                                .choices
                                .iter()
                                .position(|c| c.code == 288)
                                .or_else(|| catalog.choices.iter().position(|c| c.code == 501)),
                            Some(28 | 29 | 31) => catalog
                                .choices
                                .iter()
                                .position(|c| c.code == 399)
                                .or_else(|| catalog.choices.iter().position(|c| c.code == 384)),
                            _ if next.waiting.random_map => {
                                r.random_waiting_map(1, next.waiting.random_theme_gt1).ok()
                            }
                            _ => None,
                        }
                    {
                        next.terrain = catalog.choices[chosen].terrain.clone();
                        if matches!(mode, Some(28 | 29 | 31)) {
                            next.waiting.random_map = false;
                            next.waiting.random_theme_gt1 = None;
                        }
                        map_choice = Some((chosen, r.map_revision.saturating_add(1)));
                    }
                    let effective_title = if request.title.is_empty() {
                        b"Practice".to_vec()
                    } else {
                        request.title
                    };
                    (effective_title, request.team_selector)
                } else {
                    if r.public_key.is_some() || r.rules.c2_c3.utilities {
                        let (selection, allowed) = r.join_access(body)?;
                        let (session, id) =
                            r.public_key.map_or((1, 1), |key| (key.session, key.id.0));
                        if selection.session != session || selection.room_id != id {
                            return Err(err("room selection context mismatch"));
                        }
                        if !allowed {
                            return Err(io::Error::new(
                                io::ErrorKind::PermissionDenied,
                                "room admission denied",
                            ));
                        }
                    } else {
                        wire::join82_context(body)?;
                    }
                    (r.title.clone(), r.selector)
                };
                if r.rules.ninth_admission_probe && self.identity == 9 {
                    // CP227 generic2 is native-confirmed, capacity is our design reason.
                    // This probe never acquires a room slot/visit/round. Vacancy and
                    // replacement admission remain outside this fixed diagnostic profile.
                    if opcode != 82 || next.members.len() != 8 || next.phase != Phase::Idle {
                        return Err(err("ninth probe requires full idle eight-room"));
                    }
                    let body = kr_wire::write_uint(2, Width::U8).map_err(io::Error::other)?;
                    let batch = r.lobby_batch(
                        self.identity,
                        self.connection,
                        0,
                        vec![("full87".into(), r.reply(Template::Join87, Some(body)))],
                    );
                    r.publish(next, vec![(self.identity, batch)])?;
                    return Ok(Observation {
                        admission_rejection: Some("diagnostic_eight_room_full"),
                        ..Observation::default()
                    });
                }
                let (roster, bot) =
                    selection_roster.unwrap_or((std::slice::from_ref(&self.identity), false));
                if !r.has_vacancy_on_side(roster.len(), bot) {
                    return Err(err("selected map admission capacity exhausted"));
                }
                let key = if selection_roster.is_some() {
                    for identity in roster {
                        if r.channels.get(identity).is_none_or(|channel| {
                            channel.connection != self.connection
                                || channel
                                    .relay_authority
                                    .as_ref()
                                    .is_none_or(|owner| !owner.owns(*identity, self.connection))
                        }) {
                            return Err(err("local room roster has no current account owner"));
                        }
                    }
                    new_keys =
                        next.enter_roster_on_side(roster, self.connection, opcode == 81, bot)?;
                    new_keys[0]
                } else {
                    let key = next.enter(self.identity, self.connection, opcode == 81)?;
                    new_keys.push(key);
                    key
                };
                let m = next.members[&self.identity].clone();
                let reply = if opcode == 81 {
                    r.reply(
                        Template::Create86,
                        Some(wire::selector_reply(
                            r.body(Template::Create86),
                            86,
                            selector as u8,
                        )?),
                    )
                } else {
                    r.reply(
                        Template::Join87,
                        Some(wire::selector_reply(
                            &room_wire::join(r.body(Template::Join87), &m)?,
                            87,
                            selector as u8,
                        )?),
                    )
                };
                let reply = if let Some(public) = r.public_key {
                    let payload = if opcode == 81 {
                        wire::create86_session(&reply.payload, public.session)?
                    } else {
                        wire::join87_session(&reply.payload, m.slot, public.session)?
                    };
                    Reply { payload, ..reply }
                } else {
                    reply
                };
                let projected_mode = match next.waiting.mode.or_else(|| r.configured_room_mode()) {
                    Some(15) if r.maps.is_some() => Some(22),
                    other => other,
                };
                let reply = if let Some(mode) = projected_mode {
                    let mut payload = if opcode == 81 {
                        wire::create86_room_mode(&reply.payload, mode)?
                    } else {
                        wire::join87_room_mode(&reply.payload, mode)?
                    };
                    if let Some(hc) = &next.hidden_catch
                        && wire::hidden_catch::is_hidden_catch_room_mode(mode)
                    {
                        payload = if opcode == 81 {
                            wire::hidden_catch::create86_hidden_catch(&payload, hc.meta)?
                        } else {
                            wire::hidden_catch::join87_hidden_catch(&payload, hc.meta)?
                        };
                    }
                    Reply { payload, ..reply }
                } else {
                    reply
                };
                effects.push((
                    self.identity,
                    Runtime::member_batch(
                        key,
                        None,
                        0,
                        vec![(
                            if opcode == 81 { "create86" } else { "join87" }.into(),
                            reply,
                        )],
                    ),
                ));
                if opcode == 81 {
                    for (&id, c) in &r.channels {
                        if id != self.identity && !next.members.contains_key(&id) {
                            effects.push((
                                id,
                                r.lobby_batch(
                                    id,
                                    c.connection,
                                    0,
                                    vec![(
                                        "listing91".into(),
                                        r.reply(
                                            Template::Listing91,
                                            Some(wire::listing91_replace_title(
                                                r.body(Template::Listing91),
                                                &title,
                                            )?),
                                        ),
                                    )],
                                ),
                            ));
                        }
                    }
                }
                room_choice = Some((
                    (title.clone(), selector),
                    wire::listing91_replace_title(r.body(Template::Listing91), &title)?,
                ));
            }
            585 => {
                if !wire::zero585_setup(body)? {
                    return Err(err("unsupported setup585"));
                }
                let m = r.member(self.identity, self.connection)?;
                if let Some(job) = r.abort.as_ref().filter(|j| !j.completed) {
                    if !job.returned.contains(&m.key) {
                        return Err(err("abort setup585 before completed return180"));
                    }
                    next.observe_closed(m.key)?; // bounded duplicate/tail budget
                    r.publish(next, vec![])?;
                    r.abort.as_mut().expect("abort job").setups.insert(m.key);
                    return Ok(Observation {
                        dropped_after_abort: true,
                        ..Observation::default()
                    });
                }
                if r.requested.contains(&m.key) {
                    // Native180 sends585 again. The retained Python profile ignores
                    // this tail;110 refresh owns the return. Raw585 has no epoch.
                    // In full-game mode, opening Shop/MyPage directly from the
                    // waiting room (Stage 12 -> Stage 14 -> Stage 12) tears down
                    // Stage 12 UI and emits a fresh zero585 while still seated in
                    // Phase::Idle: re-emit the waiting-room snapshot to the caller
                    // so all slots, avatar, pets, and map redraw cleanly.
                    if matches!(next.phase, Phase::Ending { .. }) {
                        next.observe_closed(m.key)?;
                        r.publish(next, vec![])?;
                        return Ok(Observation {
                            dropped_after_abort: true,
                            ..Observation::default()
                        });
                    } else if next.phase == Phase::Idle {
                        if r.rules.c2_c3.utilities {
                            let _ = next.observe_after_abort(m.key);
                            let resync_effects = self.waiting_room_snapshot(&r, &next, &m)?;
                            r.publish(next, resync_effects)?;
                            return Ok(Observation::default());
                        } else {
                            next.observe_after_abort(m.key)?;
                            r.publish(next, vec![])?;
                            return Ok(Observation {
                                dropped_after_abort: true,
                                ..Observation::default()
                            });
                        }
                    } else {
                        return Err(err("duplicate setup585"));
                    }
                }
                self.initial_room_setup(&r, &next, &m, &mut effects, &mut roster_pairs)?;
                requested = Some(m.key);
            }
            86 => {
                if !body.is_empty() {
                    return Err(err("leave86 must be empty"));
                }
                let m = r.member(self.identity, self.connection)?;
                // After a result (`175`) the native client closes its result
                // panel with `202`, then sends an empty `86` while the room is
                // still in `Ending`.  This is a return handshake, not a new
                // departure.  Treating it as `depart_player` retires the
                // membership and invalidates the queued `return180`/refresh
                // batches, which makes the client show error code 10.
                if matches!(next.phase, Phase::Ending { .. }) {
                    let round = next.round_generation();
                    if next.request_outcome_return(m.key)? {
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
                        let mut immediate = Runtime::member_batch(
                            m.key,
                            Some(round),
                            0,
                            vec![("return180-early".into(), returning)],
                        );
                        immediate.guard = Guard::OutcomeReturn(m.key, round);
                        effects.push((self.identity, immediate));
                    }
                    next.observe_closed(m.key)?;
                    dropped_after_abort = true;
                } else {
                    if !r.rules.c2_c3.utilities
                        && r.rules.departure == DeparturePolicy::ContinuePlayers
                        && matches!(next.phase, Phase::Loading { .. } | Phase::Ending { .. })
                    {
                        return Err(err("player leave outside measured idle/playing phase"));
                    }
                    if r.rules.departure == DeparturePolicy::ContinuePlayers
                        && matches!(next.phase, Phase::Armed { .. } | Phase::Ending { .. })
                    {
                        let round = next.depart_player(m.key, Instant::now())?;
                        effects.extend(r.continuing_departure(m.key, &next, round)?);
                    } else {
                        next.leave(m.key)?;
                        effects.extend(r.departure(m.key, &next)?);
                    }
                    effects.push((
                        self.identity,
                        r.lobby_batch(
                            self.identity,
                            self.connection,
                            1000,
                            vec![
                                ("return241".into(), r.ready.clone()),
                                ("return91".into(), r.reply(Template::Listing91, None)),
                            ],
                        ),
                    ));
                    remove_requested.push(m.key);
                }
            }
            101 if r.rules.c2_c3.utilities => {
                let host = r.member(self.identity, self.connection)?;
                let toggle = wire::SlotToggle::decode(body)?;
                if let Err(error) = next.set_slot_enabled(host.key, toggle.slot, toggle.enabled) {
                    if next.player_round() {
                        return Ok(Observation::default());
                    }
                    return Err(error);
                }
                effects.extend(r.waiting_effects(&next, "slot115", packet(115, toggle.encode()?)));
                listing_changed = true;
            }
            102 if r.rules.c2_c3.utilities => {
                let requester = r.member(self.identity, self.connection)?;
                let (identity, slot) = wire::kick102(body)?;
                if next.phase != Phase::Idle || !requester.setup || requester.slot != slot {
                    return Err(err("stale waiting room kick request"));
                }
                let Some(target) = next
                    .members
                    .get(&identity)
                    .filter(|peer| {
                        peer.setup
                            && peer.key.connection != requester.key.connection
                            && Some(identity) != next.host
                            && !next.members.values().any(|other| {
                                other.key != peer.key && other.key.connection == peer.key.connection
                            })
                    })
                    .map(|peer| peer.key)
                else {
                    if next.player_round() {
                        return Ok(Observation::default());
                    }
                    return Err(err("invalid kick target"));
                };
                if next.host == Some(self.identity) {
                    effects.extend(r.kick_guest(&mut next, target)?);
                    remove_requested.push(target);
                    listing_changed = true;
                } else {
                    // Server policy: a non-host kick request opens a vote among
                    // the other loaded transports. Prompt key is the target ID
                    // the client uses for its roster lookup.
                    let now = Instant::now();
                    if next
                        .waiting
                        .vote
                        .as_ref()
                        .is_some_and(|vote| vote.deadline > now)
                    {
                        return Err(err("vote kick already pending"));
                    }
                    let electorate = Runtime::transport_representatives(
                        next.members.values().filter(|m| m.setup && m.key != target),
                    )
                    .into_iter()
                    .map(|m| m.key)
                    .collect::<std::collections::BTreeSet<_>>();
                    if electorate.len() < 2 || !electorate.contains(&requester.key) {
                        return Err(err("vote kick requires two eligible voters"));
                    }
                    let prompt = packet(118, wire::vote_kick118(identity)?);
                    for &voter in &electorate {
                        effects.push((
                            voter.identity,
                            Runtime::member_batch(
                                voter,
                                None,
                                0,
                                vec![("vote118".into(), prompt.clone())],
                            ),
                        ));
                    }
                    next.waiting.vote = Some(KickVote {
                        target,
                        electorate,
                        yes: Default::default(),
                        answered: Default::default(),
                        deadline: now + Duration::from_secs(15),
                    });
                }
            }
            103 if r.rules.c2_c3.utilities => {
                let member = r.member(self.identity, self.connection)?;
                let (question, yes) = wire::vote_kick103(body)?;
                let Some(vote) = next.waiting.vote.as_mut().filter(|vote| {
                    next.phase == Phase::Idle
                        && vote.deadline > Instant::now()
                        && vote.target.identity == question
                        && vote.electorate.contains(&member.key)
                }) else {
                    return Ok(Observation::default());
                };
                if !vote.answered.insert(member.key) {
                    return Ok(Observation::default());
                }
                if yes {
                    vote.yes.insert(member.key);
                }
                if vote.yes.len() > vote.electorate.len() / 2 {
                    let target = vote.target;
                    effects.extend(r.kick_guest(&mut next, target)?);
                    remove_requested.push(target);
                    listing_changed = true;
                } else if vote.yes.len() + vote.electorate.len() - vote.answered.len()
                    <= vote.electorate.len() / 2
                {
                    next.waiting.vote = None;
                }
            }
            105 if r.rules.c2_c3.utilities => {
                let host = r.member(self.identity, self.connection)?;
                next.host_utility(host.key)?;
                let title = match wire::room_title105(body) {
                    Ok(t) => t,
                    Err(_) if next.player_round() => return Ok(Observation::default()),
                    Err(e) => return Err(e),
                };
                let listing = wire::listing91_replace_title(r.body(Template::Listing91), &title)?;
                effects.extend(r.waiting_effects(
                    &next,
                    "title122",
                    packet(122, wire::room_title122(&title)?),
                ));
                room_choice = Some(((title, r.selector), listing));
                listing_changed = true;
            }
            90 if r.rules.c2_c3.utilities => {
                let host = r.member(self.identity, self.connection)?;
                next.host_utility(host.key)?;
                let mut options = match wire::RoomOptions90::decode_allow_empty_title(body) {
                    Ok(opts) => opts,
                    Err(_) if next.player_round() => return Ok(Observation::default()),
                    Err(e) => return Err(e),
                };
                if options.title.is_empty() {
                    options.title = r.title.clone();
                }
                let mut team = r.selector;
                if let Some((selector, mode)) = options.options {
                    let policy = r.rules.c2_c3;
                    let random_sel = policy.random_map_selector.or(Some(2));
                    let no_item_sel = policy.no_item_selector.or(Some(3));
                    if mode != r.room_mode().unwrap_or(0) && Some(mode) != r.wire_room_mode() {
                        if next.player_round() && policy.selected_mode {
                            if matches!(
                                mode,
                                0 | 6
                                    | 8
                                    | 10
                                    | 11
                                    | 12
                                    | 13
                                    | 17
                                    | 18
                                    | 19
                                    | 20
                                    | 21
                                    | 22
                                    | 25
                                    | 27
                                    | 32
                                    | 36
                                    | 39
                                    | 43
                            ) {
                                next.waiting.mode = Some(mode);
                                if r.rules.c2_c3.solo_start {
                                    let effective = if mode == 15 && r.maps.is_some() {
                                        22
                                    } else {
                                        mode
                                    };
                                    if r.rules.c2_c3.solo_for(effective) {
                                        let gt = (effective == 15)
                                            .then_some(r.rules.c2_c3.tutorial_game_type)
                                            .flatten();
                                        let _ = next.set_solo_start_mode(effective, gt);
                                    }
                                }
                            } else {
                                return Ok(Observation::default());
                            }
                        } else if policy.selected_mode
                            && matches!(mode, 0 | 10 | 11 | 12 | 13)
                            && matches!(r.room_mode().unwrap_or(0), 0 | 10 | 11 | 12 | 13)
                        {
                            next.waiting.mode = Some(mode);
                        } else {
                            return Err(err("room options cannot change the configured room mode"));
                        }
                    }
                    next.waiting.random_map = Some(selector) == random_sel
                        || (next.player_round()
                            && Some(selector) != no_item_sel
                            && (selector & 0x02) != 0);
                    next.waiting.no_items = Some(selector) == no_item_sel;
                    team = match selector {
                        0 => wire::RoomTeamSelector::Free,
                        1 => wire::RoomTeamSelector::Manner,
                        _ if next.waiting.random_map || next.waiting.no_items => r.selector,
                        _ if next.player_round() => {
                            if (selector & 1) != 0 {
                                wire::RoomTeamSelector::Manner
                            } else {
                                wire::RoomTeamSelector::Free
                            }
                        }
                        _ => return Err(err("unsupported room option selector")),
                    };
                    if team != r.selector || next.waiting.no_items != r.model.waiting.no_items {
                        next.choose_map(host.key)?;
                    }
                    if next.waiting.random_map && !r.model.waiting.random_map {
                        let index = r.random_waiting_map(
                            next.members.len(),
                            next.waiting.random_theme_gt1,
                        )?;
                        map_choice =
                            Some(r.select_waiting_map(&mut next, host.key, index, &mut effects)?);
                    } else if team != r.selector
                        || next.waiting.no_items != r.model.waiting.no_items
                    {
                        for subject in next.members.values().filter(|m| m.setup) {
                            effects.extend(r.waiting_effects(
                                &next,
                                "options-ready110",
                                r.slot(subject, next.host)?,
                            ));
                        }
                    }
                }
                effects.extend(r.waiting_effects(
                    &next,
                    "options97",
                    packet(97, options.encode()?),
                ));
                if next.waiting.password != options.password {
                    next.waiting.password = options.password;
                    effects.push((
                        self.identity,
                        Runtime::member_batch(
                            host.key,
                            None,
                            0,
                            vec![("password260".into(), packet(260, wire::password260(true)?))],
                        ),
                    ));
                }
                let listing =
                    wire::listing91_replace_title(r.body(Template::Listing91), &options.title)?;
                room_choice = Some(((options.title, team), listing));
                listing_changed = true;
            }
            92 | 95 | 97 => {
                match self.player_control(&mut r, &mut next, &mut effects, opcode, body)? {
                    std::ops::ControlFlow::Break(()) => return Ok(Observation::default()),
                    std::ops::ControlFlow::Continue(reason) => character_rejection = reason,
                }
            }
            104 | 244 | 246 | 249
                if opcode == 104 || is_hidden_catch_start_trigger(r.room_mode(), opcode) =>
            {
                let m = r.member(self.identity, self.connection)?;
                if opcode == 104 && !(20..=8192).contains(&body.len()) {
                    return Err(err("unsupported Start104 envelope"));
                }
                if opcode != 104 && body.len() > 256 {
                    return Err(err("unsupported HiddenCatch start envelope"));
                }
                if let Err(reason) = r.check_start_dispatch(r.selector) {
                    return Ok(Observation {
                        start_rejection: Some(reason),
                        ..Observation::default()
                    });
                }
                let transport_count =
                    Runtime::transport_representatives(next.members.values()).len();
                let local_partner = if transport_count == next.members.len() {
                    None
                } else if transport_count == 1
                    && next.player_round()
                    && r.rules.endpoint == rules::EndpointPolicy::AuthenticatedRelay
                {
                    Some(r.local_members(m.key)?[1].key)
                } else {
                    return Ok(Observation {
                        start_rejection: Some("mixed_local_remote_round_unmeasured"),
                        ..Observation::default()
                    });
                };
                if r.rules.c2_c3.utilities {
                    // If `C->S 104` arrives immediately after `C->S 585` (e.g. `Chơi 1 mình`
                    // auto-start or fast host click) before the queued `final_batch.setup`
                    // has flushed, commit setup for any requested member so start succeeds
                    // cleanly instead of disconnecting the player.
                    let pending_setup: Vec<Membership> = next
                        .members
                        .values()
                        .filter(|mem| !mem.setup && r.requested.contains(&mem.key))
                        .map(|mem| mem.key)
                        .collect();
                    for key in pending_setup {
                        let _ = next.setup(key);
                    }
                }
                if next.waiting.ai_battle && !next.ai_sides_ready() {
                    return Ok(Observation {
                        start_rejection: Some("missing_ai_opponent"),
                        ..Observation::default()
                    });
                }
                let solo = next.allows_solo_start() && next.members.len() == 1;
                if r.rules.c2_c3.utilities {
                    if next.members.len() == 1 && !solo {
                        return Ok(Observation {
                            start_rejection: Some("solo_not_allowed"),
                            ..Observation::default()
                        });
                    }
                    if next.phase != Phase::Idle
                        || next.host != Some(m.key.identity)
                        || !next.members.values().all(|mem| {
                            mem.setup
                                && (Some(mem.key.identity) == next.host
                                    || local_partner.is_some_and(|p| p == mem.key)
                                    || mem.ready)
                        })
                    {
                        return Ok(Observation {
                            start_rejection: Some("start_precondition_not_ready"),
                            ..Observation::default()
                        });
                    }
                }
                if r.selector == wire::RoomTeamSelector::Manner
                    && !solo
                    && next.custom_map_spawns.is_none()
                    && match r.rules.teams {
                        TeamPolicy::Any => false,
                        TeamPolicy::BalancedManner => {
                            !(r.allow_coop_single_team_start() || next.allow_coop_single_team_start)
                                && !next.balanced_teams()
                        }
                        TeamPolicy::FreeMultiTeam => {
                            !((r.allow_coop_single_team_start()
                                || next.allow_coop_single_team_start)
                                && next.members.values().all(|m| m.team == 0))
                                && !next.balanced_free_buckets()
                        }
                    }
                {
                    return Ok(Observation {
                        start_rejection: Some("manner_fixed_teams_unbalanced"),
                        ..Observation::default()
                    });
                }
                let player_start = if let Some(catalog) =
                    r.managed_round.as_ref().and_then(|p| p.characters.as_ref())
                {
                    if next.members.len() > r.admission_capacity() {
                        return Ok(Observation {
                            start_rejection: Some("roster_exceeds_map_spawns"),
                            ..Observation::default()
                        });
                    }
                    let spawns = r.player_spawns(&next)?;
                    let mut players = next
                        .members
                        .values()
                        .map(|member| {
                            // Captain is a round role. Substituting 4000-series NPC
                            // keys in Start121 crashes every KR 00967 client at load.
                            let character = member
                                .character
                                .ok_or_else(|| err("missing chosen character"))?;
                            catalog.get(character)?;
                            Ok(wire::StartPlayer {
                                slot: member.slot,
                                spawn: spawns[&member.slot],
                                character,
                                team: member.team,
                            })
                        })
                        .collect::<io::Result<Vec<_>>>()?;
                    if next.waiting.ai_battle
                        && let Some(map) =
                            r.maps.as_ref().and_then(|m| m.choices.get(r.selected_map))
                        && let Some(terrain) = next.terrain.as_ref()
                    {
                        crate::bot_ai::spawns::place_ai_side(
                            &mut players,
                            &map.spawns,
                            terrain,
                            catalog,
                        );
                    }
                    let template = r.body(Template::Start121);
                    let map_is_superfighter = wire::start121_map(template)
                        .is_ok_and(|(_, name)| name.starts_with(b"SuperFighter"));
                    let projected;
                    let start_mode = if map_is_superfighter
                        && !r
                            .wire_room_mode()
                            .is_some_and(wire::is_superfighter_start121_mode)
                    {
                        Some(18)
                    } else if solo {
                        let solo_mode = match r.wire_room_mode() {
                            Some(0) if r.model.custom_map_spawns.is_some() => Some(22),
                            other => other,
                        };
                        Some(solo_mode.ok_or_else(|| err("missing solo room mode"))?)
                    } else {
                        r.wire_room_mode().filter(|&m| m != 0)
                    };
                    let template = if let Some(mode) = start_mode {
                        projected = wire::start121_room_mode(template, mode)?;
                        &projected
                    } else {
                        template
                    };
                    Some(wire::start121_players(template, &players)?)
                } else {
                    None
                };
                let round = if local_partner.is_some() {
                    next.begin_with_local_host(m.key, local_partner)?
                } else {
                    next.begin(m.key)?
                };
                if let Some(hc) = next.hidden_catch.as_mut() {
                    hc.begin_match(round);
                }
                if let Some(first) = next.stage_maps.first()
                    && matches!(r.room_mode(), Some(14 | 16 | 22))
                    && wire::start121_map(r.body(Template::Start121))?.0 == first.map_code
                {
                    if transport_count != next.members.len()
                        || !next.coop_single_team_round_active()
                        || next.stage_maps.iter().any(|entry| {
                            r.stage_map_choice(entry.map_code)
                                .map_or(true, |choice| choice.spawn_count < next.members.len())
                        })
                    {
                        return Ok(Observation {
                            start_rejection: Some("invalid_stage_clear_roster"),
                            ..Observation::default()
                        });
                    }
                    next.stage_clear = Some(StageClearRun {
                        round,
                        index: 0,
                        pending: None,
                    });
                }
                if let Some(terrain) = &next.terrain {
                    next.bombs.set_grid(terrain.grid_size());
                }
                let round_catalog = r.catalog_for_round(round, &r.floor_catalog);
                next.pickups = r.begin_pickups(round, &round_catalog)?;
                if let Some(profile) = &r.managed_round {
                    for member in next.members.values() {
                        next.bomb_capacity[usize::from(member.slot)] =
                            if let Some(catalog) = &profile.characters {
                                catalog
                                    .get(
                                        member
                                            .character
                                            .ok_or_else(|| err("missing chosen character"))?,
                                    )?
                                    .capacity
                            } else {
                                profile.initial_bomb_capacity[usize::from(member.slot)]
                            };
                    }
                }
                if r.rules.item_policy.enabled() {
                    let catalog = r
                        .managed_round
                        .as_ref()
                        .and_then(|profile| profile.characters.as_ref())
                        .ok_or_else(|| err("basic items require measured player characters"))?;
                    for member in next.members.values_mut() {
                        let character = member
                            .character
                            .ok_or_else(|| err("missing chosen character"))?;
                        let stats = catalog.get(character)?;
                        member.item_stats = Some(stats);
                        character_stats.push(CharacterStatsObservation {
                            round,
                            slot: member.slot,
                            character,
                            stats,
                        });
                    }
                }
                if r.rules.life_actions.needle() {
                    for member in next.members.values_mut() {
                        if member.bot_carried_needle {
                            member.life.grant_carried_needle_credit();
                        }
                    }
                }
                if !solo
                    && matches!(
                        r.rules.endpoint,
                        rules::EndpointPolicy::Relay | rules::EndpointPolicy::AuthenticatedRelay
                    )
                {
                    let rows = next
                        .members
                        .values()
                        .map(|member| {
                            let channel = r
                                .channels
                                .get(&member.key.identity)
                                .filter(|c| c.connection == member.key.connection)
                                .ok_or_else(|| err("missing relay channel owner"))?;
                            let authority = channel
                                .relay_authority
                                .clone()
                                .ok_or_else(|| err("relay requires account-owned channels"))?;
                            Ok((
                                member.slot,
                                member.key,
                                std::net::Ipv4Addr::from(channel.endpoint),
                                authority,
                            ))
                        })
                        .collect::<io::Result<Vec<_>>>()?;
                    if r.rules.endpoint == rules::EndpointPolicy::AuthenticatedRelay {
                        r.authenticated
                            .as_mut()
                            .ok_or_else(|| err("missing authenticated relay"))?
                            .prepare(&next, rows)?;
                    } else {
                        let relay = r.relay.as_mut().ok_or_else(|| err("missing relay pool"))?;
                        let reservation = relay.prepare(&next, rows)?;
                        relay.install(reservation);
                    }
                }
                let effective_wire_mode = {
                    let map_is_sf = wire::start121_map(r.body(Template::Start121))
                        .is_ok_and(|(_, name)| name.starts_with(b"SuperFighter"));
                    if map_is_sf
                        && r.maps.is_some()
                        && !r
                            .wire_room_mode()
                            .is_some_and(wire::is_superfighter_start121_mode)
                    {
                        Some(18)
                    } else if solo
                        && r.wire_room_mode() == Some(0)
                        && r.model.custom_map_spawns.is_some()
                    {
                        Some(22)
                    } else {
                        r.wire_room_mode()
                    }
                };
                let mut start_payload = if let Some(mode) = effective_wire_mode {
                    let source = player_start
                        .as_deref()
                        .unwrap_or_else(|| r.body(Template::Start121));
                    Some(wire::start121_room_mode(source, mode)?)
                } else {
                    player_start
                };
                // MonWarsBBR also needs the map component: 176 dispatches
                // the boss hit to StageClear (14), not the generic variant.
                // Direct PvP also needs the E575B0 [-1,-1,-1] reset triple:
                // otherwise E59F30 sets v31=1 and EEF020 instantiates
                // CAIBattleComponent (vt 0x177572c, +108 returns 1 blocking
                // C->S 127/21 survivor reports) instead of CDefaultComponent.
                let wars = r.emit_f3_spawn_203_204()
                    && r.wire_room_mode() == Some(14)
                    && r.body_opt(Template::Start121)
                        .and_then(|body| wire::start121_map(body).ok())
                        .is_some_and(|(code, name)| code == 774 && name == b"MonWarsBBR");
                let direct_pvp_reset = !solo
                    && !wars
                    && !next.waiting.ai_battle
                    && !r.native_role_start(solo)?
                    && next.monsters.is_none()
                    && next.hidden_catch.is_none();
                if wars || next.waiting.ai_battle || r.native_role_start(solo)? || direct_pvp_reset
                {
                    let source = start_payload
                        .as_deref()
                        .unwrap_or_else(|| r.body(Template::Start121));
                    start_payload = Some(wire::start121_map_component(source)?);
                }
                let slot_pets = if next.hidden_catch.is_some() {
                    Vec::new()
                } else {
                    next.members
                        .values()
                        .filter_map(|member| member.pet.as_ref().map(|pet| (member.slot, pet)))
                        .collect::<Vec<_>>()
                };
                if !slot_pets.is_empty() {
                    let source = start_payload
                        .as_deref()
                        .unwrap_or_else(|| r.body(Template::Start121));
                    if wire::start121_supports_pets(source) {
                        start_payload = Some(wire::start121_pets(source, &slot_pets)?);
                    }
                }
                for peer in Runtime::transport_representatives(next.members.values()) {
                    let mut start_packets =
                        vec![("floor582".into(), r.round_floor_reply(&round_catalog)?)];
                    if let Some(hc) = next.hidden_catch.as_ref() {
                        let puzzles_body = wire::hidden_catch::encode_puzzle_list_615(&hc.puzzles)?;
                        start_packets.push((
                            "hc615-puzzles".into(),
                            packet(
                                wire::hidden_catch::HC_S2C_PUZZLE_LIST_615,
                                puzzles_body.clone(),
                            ),
                        ));
                        start_packets.push((
                            "hc616-puzzles".into(),
                            packet(wire::hidden_catch::HC_S2C_MATCH_PUZZLES_616, puzzles_body),
                        ));
                    }
                    start_packets.push((
                        "start121".into(),
                        r.reply(Template::Start121, start_payload.clone()),
                    ));
                    effects.push((
                        peer.key.identity,
                        Runtime::member_batch(peer.key, Some(round), 0, start_packets),
                    ));
                }
            }
            147 if next.stage_clear.is_some() => {
                wire::f3_pve::stage_clear_ack147(body)?;
                let member = r.member(self.identity, self.connection)?;
                let stage = next.stage_clear.as_mut().expect("active stage");
                let Some(barrier) = stage.pending.as_mut() else {
                    return Ok(Observation::default());
                };
                if !matches!(next.phase, Phase::Armed { round } if round == stage.round) {
                    return Err(err("StageClear outside current round"));
                }
                match barrier.acknowledge(member.key, Instant::now()) {
                    Ok(true) => {
                        let round = stage.round;
                        let destination = next.stage_maps[stage.index];
                        stage.pending = None;
                        r.finish_stage_clear(&mut next, round, destination, &mut effects)?;
                    }
                    Ok(false) => {}
                    Err(_) => return Ok(Observation::default()),
                }
            }
            99 => {
                let m = r.member(self.identity, self.connection)?;
                let local = if Runtime::transport_representatives(next.members.values()).len() == 1
                    && next.members.len() > 1
                {
                    r.local_members(m.key)?
                        .into_iter()
                        .map(|p| p.key)
                        .collect::<Vec<_>>()
                } else {
                    vec![m.key]
                };
                let port = wire::loading99_port(body, local.len())?;
                if next.phase == Phase::Idle {
                    next.observe_after_abort(m.key)?;
                    dropped_after_abort = true;
                } else {
                    let Phase::Loading { round, .. } = next.phase else {
                        return Err(err("no loading barrier"));
                    };
                    let mut complete = false;
                    for &member in &local {
                        complete = next.ack(member, round)?;
                        loaded_endpoints.push((member, port));
                    }
                    if complete {
                        let mut f2_live_seed_packets: Vec<(String, Reply)> = Vec::new();
                        if let Some(mode) = r.f2_special_mode_for_map()? {
                            if r.has_f2_runtime() {
                                return Err(err(
                                    "F2 special probe conflicts with installed F2 runtime",
                                ));
                            }
                            next.arm_f2_special_mode(round, mode)?;
                            if r.maps.is_some() {
                                for (lbl, op, b) in
                                    next.arm_f2_special_live_packets(round, Instant::now())?
                                {
                                    f2_live_seed_packets.push((lbl.into(), packet(op, b)));
                                }
                            }
                        }
                        if r.room_mode() == Some(12) {
                            for (lbl, op, b) in next.arm_captain_mode(round)? {
                                f2_live_seed_packets.push((lbl.into(), packet(op, b)));
                            }
                        } else {
                            next.clear_captain_successor();
                        }
                        let mut endpoint_rows = Vec::with_capacity(next.round_size());
                        for peer in next.members.values() {
                            let p = if local.contains(&peer.key) {
                                port
                            } else {
                                *r.ports
                                    .get(&peer.key)
                                    .ok_or_else(|| err("missing current loading endpoint"))?
                            };
                            let channel = r
                                .channels
                                .get(&peer.key.identity)
                                .filter(|channel| channel.connection == peer.key.connection)
                                .ok_or_else(|| err("missing current endpoint channel"))?;
                            endpoint_rows.push((peer.key, peer.slot, channel.endpoint, p));
                        }
                        let solo = next.solo_round();
                        let plan = if solo {
                            None
                        } else if next.player_round() {
                            Some(crate::peer_routes::LegacyDirectPlan::from_players(
                                round,
                                next.capacity(),
                                endpoint_rows.iter().copied(),
                            )?)
                        } else {
                            Some(crate::peer_routes::LegacyDirectPlan::new(
                                round,
                                next.round_size(),
                                endpoint_rows.iter().copied(),
                            )?)
                        };
                        let key = crate::room::wire_key(round)?;
                        let monhost = r.emit_f3_monhost_132().then(f3_monhost_132).transpose()?;
                        let host_slot = next
                            .host
                            .and_then(|host| next.members.get(&host))
                            .map_or(m.slot, |host| host.slot);
                        let map = r
                            .body_opt(Template::Start121)
                            .and_then(|body| wire::start121_map(body).ok());
                        let map_ref = map.as_ref().map(|(c, n)| (*c, n.as_slice()));
                        // Direct PvP uses `pvp-clock198` (3:00 HUD / 181s draw deadline)
                        // matching namu.wiki (`일반모드` / `대장잡기` / `고슴도치` / `래더`)
                        // instead of the legacy `Go197` Forest 2:00 client default.
                        let _ = (solo, r.wire_room_mode());
                        let f3_start_packets =
                            monsters::start_packets(&r, &mut next, map_ref, host_slot)?;
                        let roster = next
                            .members
                            .values()
                            .map(|m| (m.slot, m.team))
                            .collect::<Vec<_>>();
                        let hc_start_replies: Vec<(String, Reply)> =
                            if let Some(hc) = &mut next.hidden_catch {
                                hc.try_start_round(&roster, Instant::now())?
                                    .into_iter()
                                    .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                                    .collect()
                            } else {
                                Vec::new()
                            };
                        // 197 -> 196/0 restores the saved stage (KR E78620 phase 3).
                        // On a direct role start there is no saved list. Start
                        // the clock in place so 212/357 reach the active component.
                        // Direct monster starts have no saved stage either.
                        // Restoring one lets players survive their own blasts
                        // and leaves the two clients disagreeing about traps.
                        let clock = if r.native_role_start(solo)? {
                            Some(("role-clock198", 90_000))
                        } else if next.monsters.is_some() {
                            Some(("monster-clock198", crate::room::MONSTER_CLOCK_MS))
                        } else {
                            None
                        };
                        let direct_pvp_clock198 = !solo
                            && !next.waiting.ai_battle
                            && clock.is_none()
                            && next.hidden_catch.is_none();
                        for peer in Runtime::transport_representatives(next.members.values()) {
                            if let Some((label, limit_ms)) = clock {
                                effects.push((
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(round),
                                        1000,
                                        vec![(
                                            label.into(),
                                            packet(
                                                198,
                                                wire::f3_pve::stage_clear198(
                                                    0, limit_ms, 30_000, 0,
                                                )?,
                                            ),
                                        )],
                                    ),
                                ));
                            } else if direct_pvp_clock198 {
                                // Direct PvP has no 196/1 waiting stage to save
                                // stage+0x6C68 into stage+0x6C4C. Sending Go197
                                // raises the TIME 0/score overlay and Play196/0
                                // calls E78620(3) which wipes CDefaultComponent
                                // (hiding WIN/LOSE/DRAW/PERFECT banners).
                                // Start in place with 198 (as role/monster do)
                                // and emit a non-destructive 196/3 barrier.
                                let limit_ms = next.pvp_draw_after.as_millis().min(300_000) as u32;
                                let limit_ms = if limit_ms > 1_000 {
                                    limit_ms.saturating_sub(1_000)
                                } else {
                                    crate::four_results::PVP_ROUND_CLOCK_MS
                                };
                                let mut play196 = r.reply(Template::Play196, None);
                                if play196.payload.len() == 7
                                    && kr_wire::read_uint(&play196.payload[..1], kr_wire::Width::U8)
                                        .ok()
                                        == Some(0)
                                {
                                    let sub_kind = kr_wire::write_uint(3, kr_wire::Width::U8)
                                        .map_err(io::Error::other)?;
                                    play196.payload[..1].copy_from_slice(&sub_kind);
                                }
                                effects.push((
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(round),
                                        1000,
                                        vec![
                                            (
                                                "pvp-clock198".into(),
                                                packet(
                                                    198,
                                                    wire::f3_pve::stage_clear198(
                                                        0, limit_ms, 30_000, 0,
                                                    )?,
                                                ),
                                            ),
                                            ("play196".into(), play196),
                                        ],
                                    ),
                                ));
                            } else {
                                effects.push((
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(round),
                                        0,
                                        vec![("go197".into(), r.reply(Template::Go197, None))],
                                    ),
                                ));
                                effects.push((
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(round),
                                        if next.hidden_catch.is_some() {
                                            400
                                        } else {
                                            1000
                                        },
                                        vec![(
                                            "play196".into(),
                                            if next.hidden_catch.is_some() {
                                                packet(
                                                    196,
                                                    wire::hidden_catch::encode_hc_play196()?,
                                                )
                                            } else {
                                                r.reply(Template::Play196, None)
                                            },
                                        )],
                                    ),
                                ));
                            }
                            if !hc_start_replies.is_empty() {
                                effects.push((
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(round),
                                        600,
                                        hc_start_replies.clone(),
                                    ),
                                ));
                            }
                            let mut packets = vec![(
                                "peer153".into(),
                                r.reply(
                                    Template::Peer153,
                                    Some(if solo {
                                        let (_, slot, ip, port) = endpoint_rows[0];
                                        wire::peer153_players(
                                            r.body(Template::Peer153),
                                            key,
                                            slot,
                                            &[(slot, ip, port)],
                                        )?
                                    } else if local.len() == 2 {
                                        let rows = plan
                                            .as_ref()
                                            .expect("non-solo plan")
                                            .for_player(round, peer.key)?;
                                        let own: Vec<_> = rows.iter().map(|row| row.0).collect();
                                        wire::peer153_for_local_slots(
                                            r.body(Template::Peer153),
                                            key,
                                            &own,
                                            &rows,
                                        )?
                                    } else if next.player_round() {
                                        wire::peer153_players(
                                            r.body(Template::Peer153),
                                            key,
                                            peer.slot,
                                            &if let Some(owner) = &r.authenticated {
                                                owner.decorate(
                                                    peer.key,
                                                    plan.as_ref()
                                                        .expect("non-solo plan")
                                                        .for_player(round, peer.key)?,
                                                )?
                                            } else {
                                                plan.as_ref()
                                                    .expect("non-solo plan")
                                                    .for_player(round, peer.key)?
                                            },
                                        )?
                                    } else {
                                        wire::peer153(
                                            r.body(Template::Peer153),
                                            key,
                                            peer.slot,
                                            &if r.rules.endpoint == rules::EndpointPolicy::Relay {
                                                r.relay
                                                    .as_ref()
                                                    .ok_or_else(|| {
                                                        err("missing relay reservation")
                                                    })?
                                                    .endpoints(peer.key)?
                                            } else {
                                                plan.as_ref()
                                                    .expect("non-solo plan")
                                                    .for_recipient(round, peer.key)?
                                                    .to_vec()
                                            },
                                        )?
                                    }),
                                ),
                            )];
                            for (label, reply) in &f3_start_packets {
                                packets.push(((*label).into(), reply.clone()));
                            }
                            if let Some(reply) = &monhost {
                                packets.push(("monhost132".into(), reply.clone()));
                            }
                            for (label, reply) in &f2_live_seed_packets {
                                packets.push((label.clone(), reply.clone()));
                            }
                            effects.push((
                                peer.key.identity,
                                Runtime::member_batch(peer.key, Some(round), 2000, packets),
                            ));
                        }
                        if direct_pvp_clock198 {
                            let air_reps: Vec<_> =
                                Runtime::transport_representatives(next.members.values())
                                    .into_iter()
                                    .map(|p| p.key)
                                    .collect();
                            let map_name_lower = map_ref
                                .and_then(|(_, n)| std::str::from_utf8(n).ok())
                                .unwrap_or("")
                                .to_ascii_lowercase();
                            let is_no_airplane_map = map_name_lower.contains("cemetery")
                                || map_name_lower.contains("tomb")
                                || map_name_lower.contains("grave");
                            if std::env::var("BOOM_LUCCI_TOWER_EVENT").ok().as_deref() != Some("0")
                                && let Some(sched) =
                                    crate::lucci_towers::schedule_for_map(&map_name_lower)
                            {
                                // Server-authoritative PangLand Lucci tower schedule (`FxMap.idd`
                                // `begingold`/`endgold`, `S->C 149` handled by patched `.lucci`
                                // clients and safely ignored by stock KR 00967 clients).
                                next.lucci_towers = crate::lucci_towers::LucciTowerRound::begin(
                                    round,
                                    &map_name_lower,
                                );
                                next.lucci_round_go_at = Some(
                                    std::time::Instant::now()
                                        + std::time::Duration::from_millis(2_000),
                                );
                                for (phase_idx, phase) in sched.phases.iter().enumerate() {
                                    let updates = next.lucci_towers.phase_updates(phase_idx);
                                    let mut pkts = Vec::with_capacity(updates.len());
                                    let label = if phase.begin_gold {
                                        "lucci_tower_on"
                                    } else {
                                        "lucci_tower_off"
                                    };
                                    for (row, col, state, sfx) in updates {
                                        if let Ok(body) = wire::tile_state_149(row, col, state, sfx)
                                        {
                                            pkts.push((
                                                label.into(),
                                                packet(wire::TILE_STATE_149_OPCODE, body),
                                            ));
                                        }
                                    }
                                    if pkts.is_empty() {
                                        continue;
                                    }
                                    let delay_ms = 2_000u64.saturating_add(phase.at_ms);
                                    for peer_key in &air_reps {
                                        effects.push((
                                            peer_key.identity,
                                            Runtime::member_batch(
                                                *peer_key,
                                                Some(round),
                                                delay_ms,
                                                pkts.clone(),
                                            ),
                                        ));
                                    }
                                }
                            }
                            if let Ok(op_str) = std::env::var("BOOM_AIRPLANE_PROBE_OP")
                                && let Ok(air_op) = op_str.parse::<u32>()
                                && matches!(
                                    air_op,
                                    wire::AIRPLANE_DROP_199_OPCODE
                                        | wire::AIRPLANE_DROP_355_OPCODE
                                        | wire::AIRPLANE_DROP_662_OPCODE
                                )
                            {
                                // Explicit Wine capture probe (`qa1230-airplane-probe-r3`/`r4`).
                                let delay_ms = std::env::var("BOOM_AIRPLANE_PROBE_DELAY_MS")
                                    .ok()
                                    .and_then(|s| s.parse::<u64>().ok())
                                    .unwrap_or(5_000);
                                let bird_type = std::env::var("BOOM_AIRPLANE_PROBE_TYPE")
                                    .ok()
                                    .and_then(|s| s.parse::<u8>().ok())
                                    .unwrap_or(0);
                                let items = [(0u16, 5001u32, 6u8, 5u8), (1u16, 5002u32, 6u8, 7u8)];
                                next.pickups.register_airplane_drops(
                                    round,
                                    items.iter().map(|&(k, i, row, col)| (row, col, i, k)),
                                );
                                let encoded = if air_op == wire::AIRPLANE_DROP_355_OPCODE {
                                    wire::airplane_drop_355(
                                        delay_ms as u32,
                                        bird_type,
                                        &[&items[..1], &items[1..]],
                                    )
                                } else {
                                    wire::airplane_drop(delay_ms as u32, bird_type, &items)
                                };
                                if let Ok(air_body) = encoded {
                                    let label = match air_op {
                                        wire::AIRPLANE_DROP_199_OPCODE => "airplane199",
                                        wire::AIRPLANE_DROP_355_OPCODE => "airplane355",
                                        _ => "airplane662",
                                    };
                                    for peer_key in &air_reps {
                                        effects.push((
                                            peer_key.identity,
                                            Runtime::member_batch(
                                                *peer_key,
                                                Some(round),
                                                delay_ms,
                                                vec![(
                                                    label.into(),
                                                    packet(air_op, air_body.clone()),
                                                )],
                                            ),
                                        ));
                                    }
                                }
                            } else if next.full_game_fast_timing
                                && r.rules.c2_c3.utilities
                                && next.hidden_catch.is_none()
                                && next.f2_special_mode().is_none()
                                && !is_no_airplane_map
                                && std::env::var("BOOM_AIRPLANE_DROPS").ok().as_deref() != Some("0")
                                && let Some(terrain) = next.terrain.as_ref()
                            {
                                // Namu Wiki schedule: 01:59, 01:36, 01:14, 00:51, 00:29, 00:07
                                // on a 3:00 PvP clock (absent on Cemetery/Tomb/Grave).
                                // Proven live on KR 00967 `CA.exe` via `qa1230-airplane-probe-r3`
                                // and `qa1230-airplane-claim-r4` (`S->C 199` + `C->S 124`).
                                const AIRPLANE_PASSES_MS: [u64; 6] =
                                    [61_000, 84_000, 106_000, 129_000, 151_000, 173_000];
                                const AIRPLANE_KINDS: [u16; 3] = [0, 1, 2]; // Bomb, Fire, Roller
                                let raw_limit = next.pvp_draw_after.as_millis().min(300_000) as u32;
                                let limit_ms = if raw_limit > 1_000 {
                                    raw_limit.saturating_sub(1_000)
                                } else {
                                    crate::four_results::PVP_ROUND_CLOCK_MS
                                };
                                let spawns = r
                                    .maps
                                    .as_ref()
                                    .and_then(|m| m.choices.get(r.selected_map))
                                    .map(|c| c.spawns.as_slice())
                                    .unwrap_or(&[]);
                                let open_cells: Vec<(u8, u8)> = terrain
                                    .empty_cells()
                                    .into_iter()
                                    .filter(|&(row, col)| {
                                        !spawns.contains(&[col, row])
                                            && !next.pickups.is_cell_occupied(row, col)
                                    })
                                    .collect();
                                if !open_cells.is_empty() {
                                    let mut used_cells: Vec<(u8, u8)> = Vec::new();
                                    let mut next_idx = next.pickups.next_dynamic_index(5_000);
                                    for (pass_idx, &pass_ms) in
                                        AIRPLANE_PASSES_MS.iter().enumerate()
                                    {
                                        if pass_ms >= u64::from(limit_ms).saturating_sub(2_000) {
                                            continue;
                                        }
                                        let mut state = round
                                            .wrapping_add((pass_idx as u64) << 32)
                                            .wrapping_add(0xA19E_1A4E_9E37_79B9);
                                        let mut items = Vec::with_capacity(2);
                                        for _ in 0..2 {
                                            let available: Vec<(u8, u8)> = open_cells
                                                .iter()
                                                .copied()
                                                .filter(|c| !used_cells.contains(c))
                                                .collect();
                                            if available.is_empty() {
                                                break;
                                            }
                                            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
                                            let mut z = state;
                                            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                                            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                                            z ^= z >> 31;
                                            let (row, col) =
                                                available[(z as usize) % available.len()];
                                            let kind = AIRPLANE_KINDS
                                                [((z >> 16) as usize) % AIRPLANE_KINDS.len()];
                                            used_cells.push((row, col));
                                            let idx = next_idx;
                                            next_idx = next_idx.saturating_add(1);
                                            items.push((kind, idx, row, col));
                                        }
                                        if items.is_empty() {
                                            continue;
                                        }
                                        next.pickups.register_airplane_drops(
                                            round,
                                            items.iter().map(|&(k, i, row, col)| (row, col, i, k)),
                                        );
                                        let delay_ms = 1_000 + pass_ms;
                                        if let Ok(air_body) =
                                            wire::airplane_drop(delay_ms as u32, 0, &items)
                                        {
                                            for peer_key in &air_reps {
                                                effects.push((
                                                    peer_key.identity,
                                                    Runtime::member_batch(
                                                        *peer_key,
                                                        Some(round),
                                                        delay_ms,
                                                        vec![(
                                                            "airplane199".into(),
                                                            packet(
                                                                wire::AIRPLANE_DROP_199_OPCODE,
                                                                air_body.clone(),
                                                            ),
                                                        )],
                                                    ),
                                                ));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            205 if body.len() == 9 => {
                let member = r.member(self.identity, self.connection)?;
                let mut say = wire::PetSay205::decode(body)?;
                let Some(pet) = member.pet.as_ref() else {
                    return Ok(Observation::default());
                };
                if pet.id != u32::from(say.pet_type) {
                    return Ok(Observation::default());
                }
                say.slot = u16::from(member.slot);
                let payload = say.encode()?;
                match (&next.phase, say.in_battle) {
                    (Phase::Idle, 0) => {
                        for peer in Runtime::transport_representatives(next.members.values()) {
                            if peer.setup && peer.key.identity != member.key.identity {
                                effects.push((
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        None,
                                        0,
                                        vec![(
                                            "pet_say425".into(),
                                            packet(wire::PetSay205::S2C_OPCODE, payload.clone()),
                                        )],
                                    ),
                                ));
                            }
                        }
                    }
                    (Phase::Armed { round }, 1) => {
                        for peer in Runtime::transport_representatives(next.members.values()) {
                            if peer.key.identity != member.key.identity {
                                effects.push((
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(*round),
                                        0,
                                        vec![(
                                            "pet_say425".into(),
                                            packet(wire::PetSay205::S2C_OPCODE, payload.clone()),
                                        )],
                                    ),
                                ));
                            }
                        }
                    }
                    _ => return Ok(Observation::default()),
                }
                if effects.is_empty() {
                    return Ok(Observation::default());
                }
            }
            opcode if is_f3_probe_opcode(opcode) => {
                let member = r.member(self.identity, self.connection)?;
                if observe_f3_spawn {
                    let maybe_frame = next.observe_f3_spawn_frame(member.key, body.len())?;
                    let boss_hit_object =
                        monsters::apply_report(&mut next, &member, opcode, body, &mut effects)?;
                    if let Some(frame) = maybe_frame {
                        f3_monhost = Some(F3MonhostObservation {
                            opcode,
                            payload_len: body.len(),
                            frame,
                        });
                    // Non-lethal damage must persist even after the diagnostic frame budget.
                    } else if effects.is_empty() && boss_hit_object.is_none() {
                        return Ok(Observation::default());
                    }
                } else {
                    if !r.emit_f3_monhost_132() || !matches!(opcode, 132 | 180 | 204) {
                        return Err(err("native_stage_guard"));
                    }
                    if next.host != Some(member.key.identity) {
                        return Err(err("F3 MonHost frame owner mismatch"));
                    }
                    if body.is_empty() || body.len() > F3_MONHOST_MAX_PAYLOAD {
                        return Err(err("F3 MonHost payload bound"));
                    }
                    match opcode {
                        132 => {
                            wire::f3_pve::MonActionStep132Candidate::decode(body)
                                .map_err(io::Error::other)?;
                        }
                        180 => {
                            wire::f3_pve::MonActionStep180Candidate::decode(body)
                                .map_err(io::Error::other)?;
                        }
                        204 => {
                            wire::f3_pve::MonActionDelegationCandidate::decode(body)
                                .map_err(io::Error::other)?;
                        }
                        _ => unreachable!("F3 MonHost opcode arm is bounded"),
                    }
                    let frame = next.observe_f3_monhost_frame(member.key)?;
                    f3_monhost = Some(F3MonhostObservation {
                        opcode,
                        payload_len: body.len(),
                        frame,
                    });
                }
            }
            190 => {
                let m = r.member(self.identity, self.connection)?;
                if !body.is_empty() {
                    return Err(err("known190 observation shape"));
                }
                if next.phase == Phase::Idle {
                    next.observe_after_abort(m.key)?;
                    dropped_after_abort = true;
                } else if matches!(next.phase, Phase::Ending { .. }) {
                    next.observe_closed(m.key)?;
                    dropped_after_abort = true;
                } else if !matches!(next.phase, Phase::Armed { .. }) {
                    return Err(err("known190 observation phase"));
                }
            }
            172 => {
                let m = r.member(self.identity, self.connection)?;
                if !(8..=4096).contains(&body.len()) {
                    return Err(err("known172 observation shape"));
                }
                let sub = read_uint(&body[..2], Width::U16).map_err(io::Error::other)?;
                let valid = match sub {
                    0 => body.len() == 8,
                    1 => body.len() >= 10 && (body.len() - 10).is_multiple_of(4),
                    2 | 3 => body.len() == 12,
                    _ => false,
                };
                if !valid {
                    return Err(err("known172 observation shape"));
                }
                if next.phase == Phase::Idle {
                    next.observe_after_abort(m.key)?;
                    dropped_after_abort = true;
                } else if matches!(next.phase, Phase::Ending { .. }) {
                    next.observe_closed(m.key)?;
                    dropped_after_abort = true;
                } else if !matches!(next.phase, Phase::Armed { .. }) {
                    return Err(err("known172 observation phase"));
                }
            }
            96 if r.maps.is_some() => {
                let member = r.member(self.identity, self.connection)?;
                if body.len() != 6 {
                    return Err(err("map choice96 shape"));
                }
                if r.rules.c2_c3.utilities && matches!(next.phase, Phase::Ending { .. }) {
                    // When the host returns to CWaitingRoomStage slightly ahead of a peer,
                    // CA.exe may emit an automatic map-table fallback C->S 96 while the room
                    // is still finishing Phase::Ending return180. Consume softly without teardown.
                    return Ok(Observation::default());
                }
                if r.selected_map == usize::MAX
                    && (next.hidden_catch.is_some() || matches!(r.room_mode(), Some(28 | 29 | 31)))
                {
                    return Ok(Observation::default());
                }
                let code = read_uint(&body[..2], Width::U16).map_err(io::Error::other)? as u16;
                let index = read_uint(&body[2..], Width::U32).map_err(io::Error::other)? as u32;
                let catalog = r.maps.as_ref().expect("catalog");
                // The native AI picker also lists Tutorial and Hidden Catch.
                // Keeping silent after Confirm leaves both room controls disabled.
                if next.waiting.ai_battle && !matches!(code, 287..=290) {
                    if member.setup && next.phase == Phase::Idle && next.host == Some(self.identity)
                    {
                        let mut batch = Runtime::member_batch(
                            member.key,
                            None,
                            0,
                            vec![("map117".into(), r.reply(Template::Map117, None))],
                        );
                        batch.map_revision = Some(r.map_revision);
                        r.publish(next, vec![(self.identity, batch)])?;
                    }
                    return Ok(Observation::default());
                }
                let is_random_group = code == u16::MAX;
                if is_random_group
                    && r.rules.c2_c3.utilities
                    && next.in_shop_return_guard(Instant::now())
                {
                    // Exiting Shop back to CWaitingRoomStage causes CA.exe to emit an
                    // automatic C->S 96 (0xFFFF) fallback. Keep the room's current map.
                    return Ok(Observation::default());
                }
                let random_theme_gt1 = if is_random_group {
                    catalog
                        .theme_group_for_header(index)
                        .filter(|&g| g != 0x00 && g != 0x0b)
                } else {
                    None
                };
                let chosen = if is_random_group {
                    r.random_waiting_map_for_mode(
                        next.members.len(),
                        random_theme_gt1,
                        r.wire_room_mode(),
                    )?
                } else {
                    match catalog.select(code, index) {
                        Ok(chosen) => chosen,
                        Err(error) => {
                            if next.hidden_catch.is_some()
                                || matches!(r.room_mode(), Some(28 | 29 | 31))
                            {
                                let Some(hc_idx) =
                                    catalog.choices.iter().position(|c| c.code == 399).or_else(
                                        || catalog.choices.iter().position(|c| c.code == 384),
                                    )
                                else {
                                    return Ok(Observation::default());
                                };
                                hc_idx
                            } else {
                                return Err(error);
                            }
                        }
                    }
                };
                // With instant setup the creator's automatic Forest07
                // fallback can arrive after map117. It is not a co-op map.
                if r.rules.c2_c3.utilities
                    && r.wire_room_mode() == Some(14)
                    && next.host == Some(self.identity)
                    && code == 328
                {
                    return Ok(Observation::default());
                }
                if !member.setup && matches!(r.room_mode(), Some(14 | 16 | 33)) && chosen == 0 {
                    return Ok(Observation::default());
                }
                if next.members.len() > catalog.choices[chosen].spawn_count {
                    return Ok(Observation {
                        map_rejection: Some("roster_exceeds_map_spawns"),
                        ..Observation::default()
                    });
                }
                map_choice =
                    Some(r.select_waiting_map(&mut next, member.key, chosen, &mut effects)?);
                next.waiting.random_map = is_random_group;
                next.waiting.random_theme_gt1 = random_theme_gt1;
            }
            96 | 266 => {
                r.member(self.identity, self.connection)?;
                if (opcode == 96 && body.len() != 6) || (opcode == 266 && body.len() != 12) {
                    return Err(err("known room ancillary shape mismatch"));
                }
                // CP019/020 known map-selection/setup traffic; Python leaves
                // these shapes unanswered. No new authority/side effect.
            }
            202 => {
                let member = r.member(self.identity, self.connection)?;
                // C2S202 after rank has one opaque five-word row per
                // authenticated local actor. In full-game mode, pressing Exit
                // mid-battle also emits C2S202 before leaving to the lobby.
                let count = next
                    .members
                    .values()
                    .filter(|peer| peer.key.connection == member.key.connection)
                    .count();
                if !matches!(count, 1 | 2)
                    || body.len() != 2 + 20 * count
                    || read_uint(&body[..1], Width::U8).map_err(io::Error::other)? != 0
                    || read_uint(&body[1..2], Width::U8).map_err(io::Error::other)? != count as u64
                {
                    return Err(err("unsupported closed-result202 envelope"));
                }
                if matches!(next.phase, Phase::Ending { .. }) {
                    next.observe_closed(member.key)?;
                    dropped_after_abort = true;
                } else if next.phase == Phase::Idle {
                    if r.rules.c2_c3.utilities {
                        let _ = next.observe_after_abort(member.key);
                    } else {
                        next.observe_after_abort(member.key)?;
                    }
                    dropped_after_abort = true;
                } else if r.rules.c2_c3.utilities
                    && matches!(next.phase, Phase::Armed { .. } | Phase::Loading { .. })
                {
                    let mut local_keys: Vec<_> = next
                        .members
                        .values()
                        .filter(|peer| peer.key.connection == member.key.connection)
                        .map(|peer| (peer.slot, peer.key))
                        .collect();
                    local_keys.sort_by_key(|(slot, _)| *slot);
                    for (_, key) in local_keys {
                        if r.rules.departure == DeparturePolicy::ContinuePlayers
                            && matches!(next.phase, Phase::Armed { .. })
                        {
                            let round = next.depart_player(key, Instant::now())?;
                            effects.extend(r.continuing_departure(key, &next, round)?);
                        } else {
                            next.leave(key)?;
                            effects.extend(r.departure(key, &next)?);
                        }
                        remove_requested.push(key);
                    }
                    effects.push((
                        self.identity,
                        r.lobby_batch(
                            self.identity,
                            self.connection,
                            0,
                            vec![
                                ("return241".into(), r.ready.clone()),
                                ("return91".into(), r.reply(Template::Listing91, None)),
                            ],
                        ),
                    ));
                    listing_changed = true;
                } else {
                    return Err(err("active battle exit202 not ported"));
                }
            }
            59 if r.managed_round.is_some() => {
                let member = r.member(self.identity, self.connection)?;
                crate::diagnostic59::measured(body)?;
                // Company observation policy only; no reply, authority, activity
                // or transition follows from the client's buffered records.
                next.observe_diagnostic59(member.key)?;
            }
            167 => {
                let member = r.member(self.identity, self.connection)?;
                if next.hidden_catch.is_some() {
                    r.publish(next, effects)?;
                    return Ok(Observation::default());
                }
                let measured = if let Some(profile) = &r.managed_round {
                    profile.limits.opaque167.contains(&body.len())
                        // Exact 8-byte envelope also occurs after needle165 in
                        // both CP037 and the current native capture. Semantics
                        // stay opaque: bounded observation, no ACK or mutation.
                        || (r.rules.life_actions.needle() && body.len() == 8)
                        // KR 1191DD0/B7A590/B7A650 (o8): Tank/Shark effect cleanup sends
                        // 4B C->S 167 ([u16 slot, u16 3|4]). Semantics stay bounded observation.
                        || (r.rules.item_policy.f1d_all_ships() && body.len() == 4)
                        // Full-game multi-event maps (e.g. PangLand16 sprinklers / multi-deaths)
                        // batch variable-length opaque167 records up to 512B.
                        || (r.rules.c2_c3.utilities && (4..=512).contains(&body.len()))
                } else if next.capacity() == 8 {
                    r.rules.owner_bombs() && [4, 22, 42].contains(&body.len())
                } else {
                    [4, 16, 32].contains(&body.len())
                        || (next.capacity() == 4 && r.rules.owner_bombs() && body.len() == 22)
                };
                if !measured {
                    return Err(err("opaque167 measured sizes"));
                }
                if matches!(next.phase, Phase::Ending { .. }) {
                    next.observe_closed(member.key)?;
                    dropped_after_abort = true;
                } else if next.phase == Phase::Idle {
                    next.observe_after_abort(member.key)?;
                    dropped_after_abort = true;
                } else if r.rules.c2_c3.utilities {
                    let _ = next.observe_opaque167(member.key);
                } else {
                    next.observe_opaque167(member.key)?;
                }
            }
            123 => {
                let m = r.member(self.identity, self.connection)?;
                if body.len() != 10 {
                    if r.rules.c2_c3.utilities {
                        soft_guard_ignored = Some(("opaque123_size", opcode, body.len(), None));
                        soft_guard_hex = Some(hex_preview(body));
                    } else {
                        return Err(err("opaque123 measured size"));
                    }
                } else if matches!(next.phase, Phase::Ending { .. }) {
                    match next.observe_closed(m.key) {
                        Ok(()) => dropped_after_abort = true,
                        Err(_) if r.rules.c2_c3.utilities => {
                            soft_guard_ignored =
                                Some(("opaque123_closed_budget", opcode, body.len(), None));
                        }
                        Err(e) => return Err(e),
                    }
                } else if next.phase == Phase::Idle {
                    match next.observe_after_abort(m.key) {
                        Ok(()) => dropped_after_abort = true,
                        Err(_) if r.rules.c2_c3.utilities => {
                            soft_guard_ignored = Some(("opaque123_idle", opcode, body.len(), None));
                        }
                        Err(e) => return Err(e),
                    }
                } else {
                    let mut pushed = false;
                    let now = Instant::now();
                    let actor_locked = {
                        let timing = &mut next
                            .members
                            .get_mut(&self.identity)
                            .expect("current box actor")
                            .item_timing;
                        let _ = timing.poll_spring_landing(now);
                        next.emu_item_timing && timing.action_locked(now)
                    };
                    let mut req_slot_mismatch = false;
                    if let Phase::Armed { round } = next.phase
                        && let Ok(req) = wire::decode_block_move123(body)
                    {
                        if req.slot != m.slot {
                            req_slot_mismatch = true;
                        } else if !next.members[&self.identity].life.blocked_pickup()
                            && !actor_locked
                            && next.terrain.as_mut().is_some_and(|t| {
                                t.push_box_checked(
                                    round,
                                    (req.from_row, req.from_col),
                                    (req.to_row, req.to_col),
                                    now,
                                    next.emu_item_timing,
                                )
                                .is_ok()
                            })
                        {
                            pushed = true;
                            for peer in Runtime::transport_representatives(next.members.values()) {
                                let payload = wire::block_move164(
                                    peer.slot,
                                    req.obj_id,
                                    req.from_row,
                                    req.from_col,
                                    req.to_row,
                                    req.to_col,
                                    req.flags,
                                )?;
                                effects.push((
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(round),
                                        0,
                                        vec![(
                                            "block_move164".into(),
                                            packet(wire::BLOCK_MOVE_S2C_OPCODE, payload),
                                        )],
                                    ),
                                ));
                            }
                        }
                    }
                    if !pushed {
                        next.sync_audit
                            .record(crate::battle_telemetry::SyncAuditEvent {
                                kind: if req_slot_mismatch {
                                    crate::battle_telemetry::SyncAuditKind::SlotMappingMismatch
                                } else {
                                    crate::battle_telemetry::SyncAuditKind::BoxPushRejected
                                },
                                slot: Some(m.slot),
                                opcode: Some(opcode),
                                detail: body.len() as u32,
                            });
                        match next.observe_opaque123(m.key) {
                            Ok(()) => {}
                            Err(_) if r.rules.c2_c3.utilities => {
                                soft_guard_ignored =
                                    Some(("opaque123_budget", opcode, body.len(), None));
                            }
                            Err(e) => return Err(e),
                        }
                    }
                }
            }
            122 => {
                let member = r.member(self.identity, self.connection)?;
                if r.rules.item_policy.f1b_remote_drill()
                    && let Ok(report) = wire::remote_detonation122(body)
                {
                    if matches!(next.phase, Phase::Ending { .. }) {
                        next.observe_closed(member.key)?;
                        dropped_after_abort = true;
                    } else if next.phase == Phase::Idle {
                        next.observe_after_abort(member.key)?;
                        dropped_after_abort = true;
                    } else if let Phase::Armed { round } = next.phase {
                        match next.bombs.trigger_remote_detonation(
                            round,
                            member.key,
                            member.slot,
                            report,
                        ) {
                            Ok(ticket) => {
                                let blast = packet(158, bombs::explode158(ticket.id)?);
                                for peer in
                                    Runtime::transport_representatives(next.members.values())
                                {
                                    let mut due = Runtime::member_batch(
                                        peer.key,
                                        Some(ticket.round),
                                        u64::from(report.delay),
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
                                        .find(|m| {
                                            m.key != peer.key
                                                && m.key.connection == peer.key.connection
                                        })
                                        .map(|m| m.key);
                                    effects.push((peer.key.identity, due));
                                }
                                bomb = Some(BombObservation {
                                    accepted: true,
                                    id: Some(ticket.id),
                                    reason: "remote_detonation_accepted",
                                });
                            }
                            Err(reason) => {
                                bomb = Some(BombObservation {
                                    accepted: false,
                                    id: None,
                                    reason,
                                });
                            }
                        }
                    } else {
                        bomb = Some(BombObservation {
                            accepted: false,
                            id: None,
                            reason: "inactive_round",
                        });
                    }
                } else if r.rules.item_policy.f1b_aux()
                    && let Ok(report) = wire::bomb_hit122(body)
                {
                    // KR 00967 reports dart / object early-detonation hits on C->S 122
                    // with reason=0 (EN CA.exe uses op 108). Emit proven S->C 158 only.
                    if matches!(next.phase, Phase::Ending { .. }) {
                        next.observe_closed(member.key)?;
                        dropped_after_abort = true;
                    } else if next.phase == Phase::Idle {
                        next.observe_after_abort(member.key)?;
                        dropped_after_abort = true;
                    } else if let Phase::Armed { round } = next.phase {
                        match next.bombs.trigger_hit(
                            round,
                            report.target_object_id,
                            report.row,
                            report.column,
                        ) {
                            Ok(ticket) => {
                                let delay = u64::from(
                                    report.delay_ms.min(bombs::DART_DETONATION_MAX_DELAY_MS),
                                );
                                let blast = packet(158, bombs::explode158(ticket.id)?);
                                for peer in
                                    Runtime::transport_representatives(next.members.values())
                                {
                                    let mut due = Runtime::member_batch(
                                        peer.key,
                                        Some(ticket.round),
                                        delay,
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
                                        .find(|m| {
                                            m.key != peer.key
                                                && m.key.connection == peer.key.connection
                                        })
                                        .map(|m| m.key);
                                    effects.push((peer.key.identity, due));
                                }
                                bomb = Some(BombObservation {
                                    accepted: true,
                                    id: Some(ticket.id),
                                    reason: "bomb_hit122_accepted",
                                });
                            }
                            Err(reason) => {
                                bomb = Some(BombObservation {
                                    accepted: false,
                                    id: None,
                                    reason,
                                });
                            }
                        }
                    } else {
                        bomb = Some(BombObservation {
                            accepted: false,
                            id: None,
                            reason: "inactive_round",
                        });
                    }
                } else {
                    if let Some(cells) = r.bomb_cancellation_cells() {
                        cells.measured_report(body)?;
                    } else if r.emit_f3_spawn_203_204() && next.coop_single_team_round_active() {
                        let report = wire::bomb_report122(body)?;
                        let (width, height) = next
                            .terrain
                            .as_ref()
                            .map_or(crate::terrain::STANDARD_SIZE, |terrain| terrain.grid_size());
                        if report.property != u32::MAX
                            || report.reason != 4
                            || report.auxiliary != u8::MAX
                            || report.trailing != 0
                            || report.row >= u16::from(height)
                            || report.column >= u16::from(width)
                        {
                            return Err(err("unsupported f3 bomb report122 variant"));
                        }
                    } else if r.rules.c2_c3.utilities {
                        soft_guard_ignored = Some(("report122_disabled", opcode, body.len(), None));
                        soft_guard_hex = Some(hex_preview(body));
                        dropped_after_abort = true;
                    } else {
                        return Err(err("map report122 disabled"));
                    }
                    if soft_guard_ignored.is_none() {
                        // No claimed bomb ID, serial or epoch is available in this
                        // measured variant. Observation cannot affect any allocation.
                        if matches!(next.phase, Phase::Ending { .. }) {
                            match next.observe_closed(member.key) {
                                Ok(()) => dropped_after_abort = true,
                                Err(_) if r.rules.c2_c3.utilities => {
                                    soft_guard_ignored =
                                        Some(("report122_closed_budget", opcode, body.len(), None));
                                }
                                Err(e) => return Err(e),
                            }
                        } else if next.phase == Phase::Idle {
                            match next.observe_after_abort(member.key) {
                                Ok(()) => dropped_after_abort = true,
                                Err(_) if r.rules.c2_c3.utilities => {
                                    soft_guard_ignored =
                                        Some(("report122_idle", opcode, body.len(), None));
                                }
                                Err(e) => return Err(e),
                            }
                        } else {
                            match next.observe_bomb122(member.key) {
                                Ok(()) => {}
                                Err(_) if r.rules.c2_c3.utilities => {
                                    soft_guard_ignored =
                                        Some(("report122_budget", opcode, body.len(), None));
                                }
                                Err(e) => return Err(e),
                            }
                        }
                    }
                }
            }
            118 => {
                if let Some(observation) =
                    self.place_bomb(&r, &mut next, body, &mut effects, &mut bomb)?
                {
                    return Ok(observation);
                }
            }
            119 => {
                if let Some(observation) =
                    self.move_bomb(&r, &mut next, body, &mut effects, &mut bomb)?
                {
                    return Ok(observation);
                }
            }
            142 => {
                if r.rules.bomb == rules::BombPolicy::Disabled {
                    return Err(err("four-player gameplay not ported"));
                }
                let member = r.member(self.identity, self.connection)?;
                if body.len() != 7 {
                    return Err(err("known142 size"));
                }
                let row = read_uint(&body[..1], Width::U8).map_err(io::Error::other)? as u8;
                let col = read_uint(&body[1..2], Width::U8).map_err(io::Error::other)? as u8;
                let (width, height) = next
                    .terrain
                    .as_ref()
                    .map_or(crate::terrain::STANDARD_SIZE, |t| t.grid_size());
                let outside_grid = row >= height || col >= width;
                let slot = read_uint(&body[2..3], Width::U8).map_err(io::Error::other)?;
                let aux = read_uint(&body[3..], Width::U32).map_err(io::Error::other)?;
                terrain_notice = Some(if r.rules.item_policy.enabled() {
                    if slot != u64::from(member.slot) || outside_grid {
                        return Err(err("unsupported current item142 report"));
                    }
                    if let Phase::Armed { round } = next.phase {
                        if aux != u64::from(u32::MAX) {
                            // Village10 actual reports use aux=0 for a configured
                            // hidden item. Its meaning remains opaque: do not
                            // derive an item, index or eligibility from it.
                            // Bound observations, then use the same current-cell
                            // clearance policy as the sentinel reports below.
                            // On large maps (e.g. CaJJ_Forest07), breaking 64+
                            // blocks naturally emits >64 C->S 142 packets: soft-
                            // guard budget exhaustion instead of disconnecting.
                            if let Err(e) = next.observe_opaque142(member.key) {
                                if r.rules.c2_c3.utilities {
                                    soft_guard_ignored =
                                        Some(("opaque142_budget", opcode, body.len(), None));
                                } else {
                                    return Err(e);
                                }
                            }
                        }
                        if !next.pickups.hidden_cell(row, col) {
                            "unknown_hidden_cell"
                        } else if next
                            .terrain
                            .as_ref()
                            .and_then(|t| t.clearance(round, row, col))
                            .is_none()
                        {
                            "no_current_committed_clearance"
                        } else if next.pickups.reveal(round, row, col) {
                            "revealed_current_hidden_cell"
                        } else {
                            "already_revealed"
                        }
                    } else {
                        "inactive_round"
                    }
                } else if matches!(next.capacity(), 4 | 8) {
                    // CP201/209 actual142 follows explosions, including aux37 and -1.
                    // Observe the measured shape only. No reveal/eligibility/item effect.
                    if slot != u64::from(member.slot)
                        || outside_grid
                        // Managed profiles treat aux as an opaque u32. Native
                        // values vary between identical round inputs; accepting
                        // the shape grants no reveal, item, world or ACK effect.
                        // Legacy profiles retain their original allowlists.
                        || (r.managed_round.is_none()
                            && !(if next.capacity() == 8 {
                                [33, 37, 39, 47, u64::from(u32::MAX)].contains(&aux)
                            } else {
                                [37, u64::from(u32::MAX)].contains(&aux)
                            }))
                    {
                        return Err(err("unsupported four bomb-only142 report"));
                    }
                    if let Err(e) = next.observe_opaque142(member.key) {
                        if r.rules.c2_c3.utilities {
                            soft_guard_ignored =
                                Some(("opaque142_budget", opcode, body.len(), None));
                        } else {
                            return Err(e);
                        }
                    }
                    "four_bomb_only_observed_no_reveal"
                } else if let Phase::Armed { round } = next.phase {
                    if slot != u64::from(member.slot) || outside_grid || aux != u64::from(u32::MAX)
                    {
                        "unsupported_report"
                    } else if !next.pickups.hidden_cell(row, col) {
                        "unknown_hidden_cell"
                    } else if next
                        .terrain
                        .as_ref()
                        .and_then(|t| t.clearance(round, row, col))
                        .is_none()
                    {
                        "no_current_committed_clearance"
                    } else if next.pickups.reveal(round, row, col) {
                        "revealed_current_hidden_cell"
                    } else {
                        "already_revealed"
                    }
                } else {
                    "inactive_round"
                });
            }
            228 => {
                if !r.rules.allow_f1e_dynamic_scripts {
                    return Err(err("f1e dynamic scripts disabled"));
                }
                let member = r.member(self.identity, self.connection)?;
                let payload = wire::space_change_tile350(body)?;
                if matches!(next.phase, Phase::Ending { .. }) {
                    next.observe_closed(member.key)?;
                    dropped_after_abort = true;
                } else if next.phase == Phase::Idle {
                    next.observe_after_abort(member.key)?;
                    dropped_after_abort = true;
                } else if let Phase::Armed { round } = next.phase
                    && next.host == Some(member.key.identity)
                    && next.script_events < 2048
                {
                    next.script_events += 1;
                    let reply = packet(350, payload);
                    for peer in Runtime::transport_representatives(next.members.values()) {
                        let mut batch = Runtime::member_batch(
                            peer.key,
                            Some(round),
                            0,
                            vec![("space350".into(), reply.clone())],
                        );
                        batch.subject = Some(member.key);
                        effects.push((peer.key.identity, batch));
                    }
                }
            }
            148 => {
                if !r.rules.allow_f1e_dynamic_scripts && !r.model.enable_f2_special_mode_authority()
                {
                    return Err(err("f1e dynamic scripts disabled"));
                }
                let member = r.member(self.identity, self.connection)?;
                // CA.exe can emit a stale/partial PangLand sprinkler report while
                // the round is already resolving (notably when every actor is in
                // a water bubble). In full-game utility mode this observation
                // must not tear down the room stream; preserve strict behavior
                // when the compatibility soft guards are disabled.
                let report = match wire::sprinkler148(body) {
                    Ok(report) => Some(report),
                    Err(_) if r.rules.c2_c3.utilities => {
                        let reason = wire::sprinkler148_error_reason(body);
                        soft_guard_ignored = Some((reason, opcode, body.len(), None));
                        soft_guard_hex = Some(hex_preview_limit(body, 512));
                        soft_guard_detail = Some(match wire::sprinkler148_header_fields(body) {
                            Some((count, power, x, y, damage, state)) => format!(
                                "count={count} power={power} x={x} y={y} damage={damage} state={state}"
                            ),
                            None => "header=unavailable".to_owned(),
                        });
                        None
                    }
                    Err(error) => return Err(error),
                };
                if report.is_none() {
                    // Soft-guarded malformed/stale report; leave room state untouched.
                } else if matches!(next.phase, Phase::Ending { .. }) {
                    next.observe_closed(member.key)?;
                    dropped_after_abort = true;
                } else if next.phase == Phase::Idle {
                    next.observe_after_abort(member.key)?;
                    dropped_after_abort = true;
                } else if let Phase::Armed { round } = next.phase
                    && next.host == Some(member.key.identity)
                    && let Some(report) = report.as_ref()
                    && next.script_events.saturating_add(report.cells.len()) <= 2048
                {
                    let report = report.clone();
                    let mut spawns = Vec::with_capacity(report.cells.len());
                    let mut blasts = Vec::with_capacity(report.cells.len());
                    let mut script_ids = Vec::with_capacity(report.cells.len());
                    for (row, col) in report.cells {
                        let id = next.bombs.allocate_script_id(round)?;
                        next.script_events += 1;
                        if let Some(terrain) = &mut next.terrain
                            && terrain.place_script(id, row, col, report.power)
                        {
                            script_ids.push(id);
                        }
                        let spawn = packet(
                            159,
                            wire::sprinkler_spawn159(
                                report.script_source,
                                u32::from(report.x),
                                u32::from(report.y),
                                row,
                                col,
                                report.power,
                                report.damage,
                                id,
                            )?,
                        );
                        let blast = packet(158, bombs::explode158(id)?);
                        spawns.push(("sprinkler159".into(), spawn));
                        blasts.push(("sprinkler158".into(), blast));
                    }
                    let wave = if !script_ids.is_empty() {
                        let recipients = next.members.values().map(|m| m.key).collect();
                        next.register_script_blast(round, script_ids, recipients)
                    } else {
                        None
                    };
                    for peer in Runtime::transport_representatives(next.members.values()) {
                        let mut immediate =
                            Runtime::member_batch(peer.key, Some(round), 0, spawns.clone());
                        immediate.subject = Some(member.key);
                        effects.push((peer.key.identity, immediate));
                        let mut due =
                            Runtime::member_batch(peer.key, Some(round), 2200, blasts.clone());
                        due.guard = Guard::ScriptBomb {
                            member: peer.key,
                            round,
                        };
                        due.subject = Some(member.key);
                        due.script_blast_complete = wave.map(|w| (round, w, peer.key));
                        due.script_blast_partner = wave.and_then(|_| {
                            next.members
                                .values()
                                .find(|m| {
                                    m.key != peer.key && m.key.connection == peer.key.connection
                                })
                                .map(|m| m.key)
                        });
                        effects.push((peer.key.identity, due));
                    }
                }
            }
            108 => {
                // In battle, C2S 108 is the object-hit report used by darts
                // and early bomb detonation. (The lobby uses the same opcode
                // for map selection, so scope it to an armed F1-b round.)
                let member = r.member(self.identity, self.connection)?;
                if !r.rules.item_policy.f1b_aux() {
                    return Err(err("unsupported bomb hit108 without F1-b aux policy"));
                }
                let report = match wire::bomb_hit108(body) {
                    Ok(report) => report,
                    Err(_) if r.rules.c2_c3.utilities => {
                        soft_guard_ignored = Some(("bomb_hit108_shape", opcode, body.len(), None));
                        soft_guard_hex = Some(hex_preview(body));
                        // Keep this packet bounded and leave room state untouched.
                        wire::BombHit108 {
                            target_object_id: u16::MAX,
                            row: u8::MAX,
                            column: u8::MAX,
                            delay_ms: 0,
                        }
                    }
                    Err(error) => return Err(error),
                };
                if report.row != u8::MAX
                    && let Phase::Armed { round } = next.phase
                {
                    match next.bombs.trigger_hit(
                        round,
                        report.target_object_id,
                        report.row,
                        report.column,
                    ) {
                        Ok(ticket) => {
                            let delay =
                                u64::from(report.delay_ms.min(bombs::DART_DETONATION_MAX_DELAY_MS));
                            let state = packet(138, wire::bomb_state138(ticket.id, 0, 0)?);
                            let blast = packet(158, bombs::explode158(ticket.id)?);
                            for peer in Runtime::transport_representatives(next.members.values()) {
                                let mut due = Runtime::member_batch(
                                    peer.key,
                                    Some(round),
                                    delay,
                                    vec![
                                        ("bomb_state138".into(), state.clone()),
                                        ("bomb158".into(), blast.clone()),
                                    ],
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
                                    .find(|m| {
                                        m.key != peer.key && m.key.connection == peer.key.connection
                                    })
                                    .map(|m| m.key);
                                effects.push((peer.key.identity, due));
                            }
                            bomb = Some(BombObservation {
                                accepted: true,
                                id: Some(ticket.id),
                                reason: "bomb_hit_accepted",
                            });
                        }
                        Err(reason) => {
                            bomb = Some(BombObservation {
                                accepted: false,
                                id: None,
                                reason,
                            });
                        }
                    }
                } else if matches!(next.phase, Phase::Armed { .. }) {
                    bomb = Some(BombObservation {
                        accepted: false,
                        id: None,
                        reason: "bomb_hit_outside_grid",
                    });
                } else {
                    bomb = Some(BombObservation {
                        accepted: false,
                        id: None,
                        reason: "inactive_round",
                    });
                }
            }
            124 => {
                let member = r.member(self.identity, self.connection)?;
                let request = pickups::Request::parse(body)?;
                let grid = next
                    .terrain
                    .as_ref()
                    .map_or(crate::terrain::STANDARD_SIZE, |t| t.grid_size());
                let needle = r.rules.life_actions.needle() && request.kind() == 145;
                let extended = pickups::f1b_pickup_amount(request.kind())
                    .or_else(|| pickups::f1b_aux_pickup_amount(request.kind()))
                    .or_else(|| pickups::f1b_remote_sensor_pickup_amount(request.kind()))
                    .or_else(|| pickups::f1b_remote_drill_pickup_amount(request.kind()))
                    .or_else(|| pickups::f1b_extra_active_pickup_amount(request.kind()));
                let allowed = r.rules.item_policy.allows(request.kind());
                let outside_profile = !needle
                    && !allowed
                    && (extended.is_some() || r.managed_round.is_some() || next.capacity() != 2);
                if !request.within_grid(grid) {
                    if r.rules.c2_c3.utilities {
                        soft_guard_ignored = Some((
                            "pickup124_outside_grid",
                            opcode,
                            body.len(),
                            Some(request.kind()),
                        ));
                        pickup = Some(request.decision("outside_grid"));
                    } else {
                        return Err(err("pickup124 outside current grid"));
                    }
                } else if outside_profile {
                    if r.rules.c2_c3.utilities {
                        soft_guard_ignored = Some((
                            "pickup124_outside_profile",
                            opcode,
                            body.len(),
                            Some(request.kind()),
                        ));
                        pickup = Some(request.decision("outside_profile"));
                    } else {
                        return Err(err("pickup outside measured profile"));
                    }
                } else {
                    let now = Instant::now();
                    let airborne = {
                        let timing = &mut next
                            .members
                            .get_mut(&self.identity)
                            .expect("current pickup actor")
                            .item_timing;
                        let _ = timing.poll_spring_landing(now);
                        next.emu_item_timing && timing.spring_airborne(now)
                    };
                    let decision = if next.members[&self.identity].life.blocked_pickup() {
                        request.decision("report_ineligible")
                    } else if airborne {
                        // emu_choice: airborne Spring actors cannot collect floor items until landing.
                        request.decision("spring_airborne")
                    } else if let Phase::Armed { round } = next.phase {
                        let cleared = next.terrain.as_ref().is_some_and(|t| {
                            t.clearance(round, request.row(), request.column())
                                .is_some()
                        });
                        if r.rules.c2_c3.utilities && cleared {
                            next.pickups.reveal(round, request.row(), request.column());
                        }
                        let mut d = next.pickups.claim(round, member.slot, &request);
                        d.has_clearance = Some(cleared);
                        d
                    } else {
                        request.decision("inactive_round")
                    };
                    if decision.accepted {
                        if allowed && pickups::is_any_vehicle_kind(request.kind()) {
                            next.pickups.mount_vehicle(member.key, request.kind());
                            if next.emu_item_timing {
                                next.members
                                    .get_mut(&self.identity)
                                    .expect("current mount actor")
                                    .item_timing
                                    .mark_mount(now);
                            }
                        } else if let Some(amount) = extended {
                            next.pickups.credit(member.key, &request, amount);
                        } else if allowed {
                            let member = next
                                .members
                                .get_mut(&self.identity)
                                .expect("current source");
                            let stats = member
                                .item_stats
                                .as_mut()
                                .ok_or_else(|| err("missing current item stats"))?;
                            if request.kind() == 4 {
                                member.punch = true;
                            } else if request.kind() == 3 {
                                member.shoe = true;
                            } else {
                                stats.basic_pickup(request.kind())?;
                            }
                            next.bomb_capacity[usize::from(member.slot)] = stats.capacity;
                            if matches!(request.kind(), 0 | 1 | 2 | 5)
                                && let Phase::Armed { round } = next.phase
                            {
                                character_stats.push(CharacterStatsObservation {
                                    round,
                                    slot: member.slot,
                                    character: member
                                        .character
                                        .ok_or_else(|| err("missing chosen character"))?,
                                    stats: *stats,
                                });
                            }
                        } else if request.kind() == 0 {
                            let slot = usize::from(member.slot);
                            let maximum = [10, 7][slot];
                            next.bomb_capacity[slot] = (next.bomb_capacity[slot] + 1).min(maximum);
                        }
                        let Phase::Armed { round } = next.phase else {
                            unreachable!("accepted only in armed round")
                        };
                        let credit_digest = crate::sha256_hex(body);
                        let mut staged_needle_grant = false;
                        if needle {
                            let targets: Vec<_> = next.members.values().map(|m| m.key).collect();
                            let solo = next.solo_round();
                            match next
                                .members
                                .get_mut(&self.identity)
                                .expect("current source")
                                .life
                                .stage_needle_credit_for_round(
                                    credit_digest.clone(),
                                    &targets,
                                    solo,
                                ) {
                                Ok(()) => staged_needle_grant = true,
                                Err(_) if r.rules.c2_c3.utilities => {
                                    // Full-game player or bot already holds a carried/prior needle
                                    // credit this round; confirm the floor pickup without disconnecting.
                                }
                                Err(error) => return Err(error),
                            }
                        }
                        let reply = packet(165, request.confirmation()?);
                        for peer in next.members.values() {
                            let mut batch = Runtime::member_batch(
                                peer.key,
                                Some(round),
                                0,
                                vec![("floor165".into(), reply.clone())],
                            );
                            batch.subject = Some(member.key);
                            if staged_needle_grant {
                                batch.needle_credit_complete =
                                    Some((member.key, round, credit_digest.clone(), peer.key));
                            }

                            effects.push((peer.key.identity, batch));
                        }
                    }
                    if !decision.accepted {
                        next.sync_audit
                            .record(crate::battle_telemetry::SyncAuditEvent {
                                kind: if decision.reason == "slot_mismatch" {
                                    crate::battle_telemetry::SyncAuditKind::SlotMappingMismatch
                                } else {
                                    crate::battle_telemetry::SyncAuditKind::PickupRejected
                                },
                                slot: Some(member.slot),
                                opcode: Some(opcode),
                                detail: decision.index,
                            });
                    }
                    pickup = Some(decision);
                }
            }
            126 => {
                let m = r.member(self.identity, self.connection)?;
                if !r.rules.item_policy.f1b_aux() {
                    return Err(err("unsupported trigger126 without F1-b aux policy"));
                }
                let trig = match wire::trigger_item126(body) {
                    Ok(v) => Some(v),
                    Err(_) if r.rules.c2_c3.utilities => {
                        soft_guard_ignored = Some(("trigger126_shape", opcode, body.len(), None));
                        soft_guard_hex = Some(hex_preview(body));
                        None
                    }
                    Err(e) => return Err(e),
                };
                if let Some(trig) = trig
                    && let Phase::Armed { round } = next.phase
                {
                    if trig.slot != m.slot {
                        next.sync_audit
                            .record(crate::battle_telemetry::SyncAuditEvent {
                                kind: crate::battle_telemetry::SyncAuditKind::SlotMappingMismatch,
                                slot: Some(m.slot),
                                opcode: Some(opcode),
                                detail: u32::from(trig.slot),
                            });
                    } else {
                        let result = next.pickups.trigger_cell(round, trig.row, trig.col);
                        if result == 0 {
                            next.sync_audit
                                .record(crate::battle_telemetry::SyncAuditEvent {
                                    kind: crate::battle_telemetry::SyncAuditKind::ObstacleMissing,
                                    slot: Some(m.slot),
                                    opcode: Some(opcode),
                                    detail: (u32::from(trig.row) << 8) | u32::from(trig.col),
                                });
                        }
                        let reply = packet(
                            168,
                            wire::trigger_item168(
                                result,
                                trig.world_index,
                                m.slot,
                                trig.row,
                                trig.col,
                            )?,
                        );
                        for recipient in next.members.values() {
                            let mut batch = Runtime::member_batch(
                                recipient.key,
                                Some(round),
                                0,
                                vec![("trigger-item168".into(), reply.clone())],
                            );
                            batch.subject = Some(m.key);
                            effects.push((recipient.key.identity, batch));
                        }
                    }
                }
            }
            138 => {
                let m = r.member(self.identity, self.connection)?;
                if !r.rules.item_policy.f1b_aux() {
                    return Err(err("unsupported dart138 without F1-b aux policy"));
                }
                let dart = match wire::dart138(body) {
                    Ok(v) => Some(v),
                    Err(_) if r.rules.c2_c3.utilities => {
                        soft_guard_ignored = Some(("dart138_shape", opcode, body.len(), None));
                        soft_guard_hex = Some(hex_preview(body));
                        None
                    }
                    Err(e) => return Err(e),
                };
                let now = Instant::now();
                let (dart_blocked, dart_cooldown) = {
                    let timing = &mut next
                        .members
                        .get_mut(&self.identity)
                        .expect("current dart actor")
                        .item_timing;
                    let _ = timing.poll_spring_landing(now);
                    (
                        timing.action_locked(now),
                        next.emu_item_timing && !timing.dart_ready(now),
                    )
                };
                if let Some(dart) = dart
                    && dart.dir <= 3
                    && let Phase::Armed { round } = next.phase
                    && !next.members[&self.identity].life.blocked_pickup()
                    && !dart_blocked
                    && !dart_cooldown
                    && next
                        .pickups
                        .take_action_charge(round, m.key, wire::DART_KIND)
                {
                    // emu_choice: trace grid ray server-side (honors wall/box/ray_ports masks).
                    // Misses and wall hits still consume charge per BnbEmu `tryUseDart`.
                    // KR opcode 138->172 and 122/108 fallback remain unchanged.
                    let origin_col = (dart.x_px / 40) as u8;
                    let origin_row = (dart.y_px / 40).saturating_sub(1) as u8;
                    let (range_px, hit_bomb_id) = match next.terrain.as_ref() {
                        Some(terrain) => match terrain.trace_dart_ray(
                            round,
                            origin_row,
                            origin_col,
                            dart.dir,
                            dart.distance_px,
                            |r, c| next.bombs.active_bomb_at(round, r, c),
                        ) {
                            crate::terrain::DartTrace::HitBomb { id, range_px, .. } => {
                                (range_px, Some(id))
                            }
                            crate::terrain::DartTrace::HitWall { range_px, .. }
                            | crate::terrain::DartTrace::Miss { range_px } => (range_px, None),
                            crate::terrain::DartTrace::InvalidDir
                            | crate::terrain::DartTrace::OutOfBounds => (dart.distance_px, None),
                        },
                        None => (dart.distance_px, None),
                    };
                    next.members
                        .get_mut(&self.identity)
                        .expect("current dart actor")
                        .item_timing
                        .record_dart(now, origin_row, origin_col, dart.dir, range_px, hit_bomb_id);
                    let reply = packet(172, wire::dart172(dart)?);
                    for peer in next.members.values().filter(|peer| peer.key != m.key) {
                        let mut batch = Runtime::member_batch(
                            peer.key,
                            Some(round),
                            0,
                            vec![("dart172".into(), reply.clone())],
                        );
                        batch.subject = Some(m.key);
                        effects.push((peer.key.identity, batch));
                    }
                }
            }
            139 => {
                let m = r.member(self.identity, self.connection)?;
                if !r.rules.item_policy.f1b_aux() {
                    return Err(err("unsupported place139 without F1-b aux policy"));
                }
                let place = match wire::place_item139(body) {
                    Ok(v) => Some(v),
                    Err(_) if r.rules.c2_c3.utilities => {
                        soft_guard_ignored = Some(("place139_shape", opcode, body.len(), None));
                        soft_guard_hex = Some(hex_preview(body));
                        None
                    }
                    Err(e) => return Err(e),
                };
                if let Some(place) = place
                    && place.slot == m.slot
                    && let Phase::Armed { round } = next.phase
                    && !next.members[&self.identity].life.blocked_pickup()
                    && let Some(kind) =
                        next.pickups
                            .take_group11_charge(round, m.key, place.selector())
                {
                    if next
                        .pickups
                        .place_cell(round, place.row, place.col, place.kind_flags)
                        .is_ok()
                    {
                        let reply = packet(
                            173,
                            wire::place_item173(place.kind_flags, place.row, place.col)?,
                        );
                        for peer in next.members.values().filter(|peer| peer.key != m.key) {
                            let mut batch = Runtime::member_batch(
                                peer.key,
                                Some(round),
                                0,
                                vec![("place-item173".into(), reply.clone())],
                            );
                            batch.subject = Some(m.key);
                            effects.push((peer.key.identity, batch));
                        }
                    } else {
                        next.pickups.refund_action_charge(m.key, kind);
                    }
                }
            }
            127 => {
                let m = r.member(self.identity, self.connection)?;
                if !(1..=4096).contains(&body.len()) {
                    return Err(err("report observation size"));
                }
                let subtype = read_uint(&body[..1], Width::U8).map_err(io::Error::other)? as u8;
                if next.hidden_catch.is_some() {
                    r.publish(next, effects)?;
                    return Ok(Observation::default());
                }
                if r.rules.item_policy.f1d_vehicles() && subtype == wire::VEHICLE_DISMOUNT_SUBTYPE {
                    let parsed = match wire::vehicle_dismount127(body) {
                        Ok(v) => Some(v),
                        Err(_) if r.rules.c2_c3.utilities => {
                            soft_guard_ignored =
                                Some(("dismount127_shape", opcode, body.len(), None));
                            soft_guard_hex = Some(hex_preview(body));
                            None
                        }
                        Err(e) => return Err(e),
                    };
                    if let Some(report) = parsed {
                        // emu_choice: p97b also saw a dismount shortly after 175.
                        // Consume valid unmounted or closed-round reports without a reply.
                        let (reason, forward) = if report.slot != m.slot {
                            ("slot_mismatch", false)
                        } else if let Phase::Armed { round } = next.phase
                            && next.pickups.dismount_vehicle(m.key).is_some()
                        {
                            if next.emu_item_timing {
                                next.members
                                    .get_mut(&self.identity)
                                    .expect("current dismount actor")
                                    .item_timing
                                    .mark_dismount(Instant::now());
                            }
                            let reply =
                                packet(170, wire::vehicle_dismount170(m.slot, report.x, report.y)?);
                            for peer in next.members.values().filter(|peer| peer.key != m.key) {
                                let mut batch = Runtime::member_batch(
                                    peer.key,
                                    Some(round),
                                    0,
                                    vec![("vehicle-dismount170".into(), reply.clone())],
                                );
                                batch.subject = Some(m.key);
                                effects.push((peer.key.identity, batch));
                            }
                            ("accepted", !effects.is_empty())
                        } else {
                            ("accepted", false)
                        };
                        life = Some(crate::life::Decision {
                            accepted: reason == "accepted",
                            reason,
                            subtype,
                            slot: report.slot,
                            tick: report.tick,
                            forward,
                        });
                    }
                } else if r.rules.item_policy.f1b_aux() && subtype == wire::SPRING_SUBTYPE {
                    let parsed = match wire::spring127(body) {
                        Ok(v) => Some(v),
                        Err(_) if r.rules.c2_c3.utilities => {
                            soft_guard_ignored =
                                Some(("spring127_shape", opcode, body.len(), Some(148)));
                            soft_guard_hex = Some(hex_preview(body));
                            None
                        }
                        Err(e) => return Err(e),
                    };
                    if let Some(report) = parsed {
                        let now = Instant::now();
                        let direction = report.packed_step & 0x0f;
                        // kr_static confirmed (`0x00B4B5A0 -> 0x00678F10 -> 0x00B4D710`):
                        // upper nibble carries Spring `jumpCount` (1..=3) consumed on jump.
                        let jump_count = (report.packed_step >> 4) & 0x0f;
                        // emu_choice: BnbEmu sub_45D1D9/sub_45D572 distance-based airborne arc.
                        let spring_duration_ms = crate::item_timing::spring_duration_ms(
                            report.x, report.y, report.row, report.col, direction,
                        );
                        let spring_eligible = {
                            let timing = &mut next
                                .members
                                .get_mut(&self.identity)
                                .expect("current spring actor")
                                .item_timing;
                            let _ = timing.poll_spring_landing(now);
                            timing.spring_ready(now) && !timing.release_locked(now)
                        };
                        let (reason, forward) = if report.slot != m.slot {
                            ("slot_mismatch", false)
                        } else if let Phase::Armed { round } = next.phase
                            && (1..=3).contains(&jump_count)
                            && !next.members[&self.identity].life.blocked_pickup()
                            && spring_eligible
                            && next.pickups.take_action_charges(
                                round,
                                m.key,
                                wire::SPRING_KIND,
                                u16::from(jump_count),
                            )
                        {
                            next.members
                                .get_mut(&self.identity)
                                .expect("current spring actor")
                                .item_timing
                                .mark_spring(now, report.row, report.col, spring_duration_ms);
                            let reply = packet(
                                170,
                                wire::spring170(
                                    m.slot,
                                    report.x,
                                    report.y,
                                    report.row,
                                    report.col,
                                    report.packed_step,
                                )?,
                            );
                            for peer in next.members.values().filter(|peer| peer.key != m.key) {
                                let mut batch = Runtime::member_batch(
                                    peer.key,
                                    Some(round),
                                    0,
                                    vec![("spring170".into(), reply.clone())],
                                );
                                batch.subject = Some(m.key);
                                effects.push((peer.key.identity, batch));
                            }
                            ("accepted", !effects.is_empty())
                        } else {
                            ("spring_ineligible", false)
                        };
                        life = Some(crate::life::Decision {
                            accepted: reason == "accepted",
                            reason,
                            subtype,
                            slot: report.slot,
                            tick: report.tick,
                            forward,
                        });
                    }
                } else if r.rules.item_policy.f1b_remote_drill() && subtype == wire::DRILL_SUBTYPE {
                    let parsed = match wire::drill127(body) {
                        Ok(v) => Some(v),
                        Err(_) if r.rules.c2_c3.utilities => {
                            soft_guard_ignored =
                                Some(("drill127_shape", opcode, body.len(), Some(149)));
                            soft_guard_hex = Some(hex_preview(body));
                            None
                        }
                        Err(e) => return Err(e),
                    };
                    if let Some(report) = parsed {
                        let now = Instant::now();
                        let drill_locked = {
                            let timing = &mut next
                                .members
                                .get_mut(&self.identity)
                                .expect("current drill actor")
                                .item_timing;
                            let _ = timing.poll_spring_landing(now);
                            next.emu_item_timing && timing.action_locked(now)
                        };
                        let (reason, forward) = if report.slot != m.slot {
                            ("slot_mismatch", false)
                        } else if let Phase::Armed { round } = next.phase
                            && report.dir <= 3
                            && !drill_locked
                            && !next.members[&self.identity].life.blocked_pickup()
                            && next
                                .pickups
                                .has_action_charge(round, m.key, wire::DRILL_KIND)
                            && next
                                .terrain
                                .as_mut()
                                .is_some_and(|t| t.clear_box(round, report.row, report.col))
                        {
                            let _ = next
                                .pickups
                                .take_action_charge(round, m.key, wire::DRILL_KIND);
                            let reply = packet(170, wire::drill170(report)?);
                            for peer in next.members.values().filter(|peer| peer.key != m.key) {
                                let mut batch = Runtime::member_batch(
                                    peer.key,
                                    Some(round),
                                    0,
                                    vec![("drill170".into(), reply.clone())],
                                );
                                batch.subject = Some(m.key);
                                effects.push((peer.key.identity, batch));
                            }
                            ("accepted", !effects.is_empty())
                        } else {
                            ("drill_ineligible", false)
                        };
                        life = Some(crate::life::Decision {
                            accepted: reason == "accepted",
                            reason,
                            subtype,
                            slot: report.slot,
                            tick: report.tick,
                            forward,
                        });
                    }
                } else if r.rules.item_policy.f1b_aux() && subtype == wire::SHIELD_SUBTYPE {
                    let parsed = match wire::shield127(body) {
                        Ok(v) => Some(v),
                        Err(_) if r.rules.c2_c3.utilities => {
                            soft_guard_ignored =
                                Some(("shield127_shape", opcode, body.len(), Some(151)));
                            soft_guard_hex = Some(hex_preview(body));
                            None
                        }
                        Err(e) => return Err(e),
                    };
                    if let Some(report) = parsed {
                        // Shield floor exists only under remote-sensor; it then needs a charge.
                        let uncharged = !r.rules.item_policy.f1b_remote_sensor();
                        let now = Instant::now();
                        let shield_timing_ok = {
                            let timing = &mut next
                                .members
                                .get_mut(&self.identity)
                                .expect("current shield actor")
                                .item_timing;
                            let _ = timing.poll_spring_landing(now);
                            if next.emu_item_timing {
                                // emu_choice: prevent overlapping active shields & activation during release lock.
                                timing.shield_ready(now) && !timing.action_locked(now)
                            } else {
                                // Existing LANBoom policy contract allows sequential charge relays without sleep.
                                true
                            }
                        };
                        let (reason, forward) = if report.slot != m.slot {
                            ("slot_mismatch", false)
                        } else if let Phase::Armed { round } = next.phase
                            && !next.members[&self.identity].life.blocked_pickup()
                            && (uncharged
                                || shield_timing_ok
                                    && next.pickups.take_action_charge(
                                        round,
                                        m.key,
                                        wire::SHIELD_KIND,
                                    ))
                        {
                            if !uncharged {
                                next.members
                                    .get_mut(&self.identity)
                                    .expect("current shield actor")
                                    .item_timing
                                    .activate_shield(now);
                            }
                            let reply = packet(170, wire::shield170(m.slot, report.x, report.y)?);
                            for peer in next.members.values().filter(|peer| peer.key != m.key) {
                                let mut batch = Runtime::member_batch(
                                    peer.key,
                                    Some(round),
                                    0,
                                    vec![("shield170".into(), reply.clone())],
                                );
                                batch.subject = Some(m.key);
                                effects.push((peer.key.identity, batch));
                            }
                            ("accepted", !effects.is_empty())
                        } else {
                            ("shield_ineligible", false)
                        };
                        life = Some(crate::life::Decision {
                            accepted: reason == "accepted",
                            reason,
                            subtype,
                            slot: report.slot,
                            tick: report.tick,
                            forward,
                        });
                    }
                } else if subtype == 0
                    && let Some(usage) = r
                        .rules
                        .item_policy
                        .f1b_extended()
                        .then(|| wire::item_use127(body).ok())
                        .flatten()
                        .filter(|u| {
                            r.rules.item_policy.charges_item_use(u.kind)
                                || (r.rules.c2_c3.utilities && u.count == 0 && u.bag_count > 0)
                        })
                {
                    let report = crate::life::Report::parse(body)?;
                    let from_bag = usage.count == 0 && usage.bag_count > 0;
                    let reason = if let Phase::Armed { round } = next.phase {
                        let player = &mut next
                            .members
                            .get_mut(&self.identity)
                            .expect("current member")
                            .life;
                        if let Some(reason) = player.check_report(m.slot, &report) {
                            reason
                        } else if player.blocked_pickup() {
                            "scanner_actor_ineligible"
                        } else if from_bag {
                            // Equipped/bag quickslot item (KR 00967 0x00AEE708): no floor charge to consume.
                            player.record_report(&report);
                            "accepted"
                        } else if let Err(reason) =
                            next.pickups
                                .consume_item(round, m.key, usage.kind as u16, report.tick)
                        {
                            reason
                        } else {
                            player.record_report(&report);
                            "accepted"
                        }
                    } else {
                        "inactive_round"
                    };
                    life = Some(report.decision(reason, false));
                } else if next.phase == Phase::Idle {
                    match next.observe_after_abort(m.key) {
                        Ok(()) => dropped_after_abort = true,
                        Err(_) if r.rules.c2_c3.utilities => {
                            soft_guard_ignored =
                                Some(("life_report_phase", opcode, body.len(), None));
                        }
                        Err(error) => return Err(error),
                    }
                } else if matches!(next.phase, Phase::Ending { .. }) {
                    // Closed-round transport observation only; no cursor, world or result mutation.
                    let repeated = if subtype == 19
                        && let Ok(report) = wire::report127(body)
                    {
                        next.observe_role_death_tail(m.key, report.slot)?
                    } else {
                        false
                    };
                    if !repeated {
                        match next.observe_closed(m.key) {
                            Ok(()) => dropped_after_abort = true,
                            Err(_) if r.rules.c2_c3.utilities => {
                                soft_guard_ignored =
                                    Some(("life_closed_budget", opcode, body.len(), None));
                            }
                            Err(e) => return Err(e),
                        }
                    } else {
                        dropped_after_abort = true;
                    }
                } else if let Phase::Armed { round } = next.phase {
                    if r.rules.life.reports_enabled() {
                        // The wire parser validates the whole report and builds
                        // the peer's 170 layout before life or cursor mutation.
                        let (report, contact) = crate::life::Report::parse_with_contact(body)?;
                        let now = Instant::now();
                        let last_blast = next.last_blast;
                        let action_enabled = (matches!(report.subtype, 0 | 1)
                            && r.rules.life_actions.needle())
                            || (report.subtype == 18 && r.rules.life_actions.rescue());
                        let mut action_forward = None;
                        let decision = if action_enabled {
                            let parsed = crate::life_actions::Action::parse(&report, body);
                            let action = match parsed {
                                Ok(action) => Some(action),
                                Err(_) if r.rules.c2_c3.utilities => {
                                    let kind_hint = (body.len() >= 17)
                                        .then(|| {
                                            read_uint(&body[15..17], Width::U16)
                                                .ok()
                                                .map(|v| v as u16)
                                        })
                                        .flatten();
                                    soft_guard_ignored = Some((
                                        "life_action127_shape",
                                        opcode,
                                        body.len(),
                                        kind_hint,
                                    ));
                                    soft_guard_hex = Some(
                                        body.iter().take(32).map(|b| format!("{b:02x}")).collect(),
                                    );
                                    None
                                }
                                Err(error) => return Err(error),
                            };
                            if let Some(action) = action {
                                let solo = next.solo_round();
                                let allow_bag_needle = r.rules.c2_c3.utilities;
                                if solo {
                                    next.members
                                        .get_mut(&self.identity)
                                        .expect("current source")
                                        .life
                                        .solo_needle_action(
                                            m.slot,
                                            &report,
                                            action,
                                            r.rules.life_actions,
                                            allow_bag_needle,
                                        )
                                } else {
                                    let eligible = if let crate::life_actions::Action::Rescue(
                                        aux,
                                        _,
                                    ) = &action
                                    {
                                        next.members.values().any(|peer| {
                                            peer.key != m.key
                                                && peer.slot == *aux
                                                && peer.team == m.team
                                                && !peer.life.blocked_pickup()
                                                && !peer.item_timing.spring_airborne(now)
                                        })
                                    } else {
                                        false
                                    };
                                    let targets: Vec<_> = next
                                        .members
                                        .values()
                                        .filter(|p| p.key != m.key)
                                        .map(|p| p.key)
                                        .collect();
                                    let (decision, forward) = next
                                        .members
                                        .get_mut(&self.identity)
                                        .expect("current source")
                                        .life
                                        .action_with_bag(
                                            m.slot,
                                            &report,
                                            action,
                                            r.rules.life_actions,
                                            eligible,
                                            &targets,
                                            allow_bag_needle,
                                        );
                                    action_forward = forward;
                                    decision
                                }
                            } else {
                                report.decision("unmeasured_life_action", false)
                            }
                        } else {
                            let airborne = {
                                let timing = &mut next
                                    .members
                                    .get_mut(&self.identity)
                                    .expect("current life actor")
                                    .item_timing;
                                let _ = timing.poll_spring_landing(now);
                                timing.spring_airborne(now)
                            };
                            if report.subtype == 17 && airborne {
                                // emu_choice: airborne Spring actors are immune to flame/touch until landing.
                                next.members
                                    .get_mut(&self.identity)
                                    .expect("current spring actor")
                                    .life
                                    .record_report(&report);
                                report.decision("spring_airborne", false)
                            } else if report.subtype == 17
                                && next.members.get(&self.identity).is_some_and(|member| {
                                    member.item_timing.rescue_invulnerable(now)
                                })
                            {
                                next.members
                                    .get_mut(&self.identity)
                                    .expect("current rescue actor")
                                    .life
                                    .record_report(&report);
                                report.decision("rescue_invulnerable", false)
                            } else if report.subtype == 17
                                && next
                                    .members
                                    .get_mut(&self.identity)
                                    .is_some_and(|member| member.item_timing.absorb_flame(now))
                            {
                                // emu_choice: an active shield consumes the
                                // flame report and does not create a trap.
                                next.members
                                    .get_mut(&self.identity)
                                    .expect("current shield actor")
                                    .life
                                    .record_report(&report);
                                report.decision("shield_absorbed", false)
                            } else if r.rules.life_enabled()
                                && !matches!(report.subtype, 17 | 19 | 21)
                            {
                                report.decision("unsupported_four_report_subtype", false)
                            } else if r.rules.life_enabled()
                                && next.members[&self.identity].life.death.is_some()
                            {
                                report.decision("report_after_accepted_death", false)
                            } else {
                                let allow_direct_death = r.rules.allow_f1e_dynamic_scripts
                                    || next.coop_single_team_round_active();
                                next.members
                                    .get_mut(&self.identity)
                                    .expect("current member")
                                    .life
                                    .apply_with_direct_death(
                                        m.slot,
                                        &report,
                                        now,
                                        last_blast,
                                        allow_direct_death,
                                    )
                            }
                        };
                        // emu_choice: self-needle grants 990 ms invulnerability + 480 ms release lock;
                        // teammate touch rescue (`sub=18`) grants 480 ms release lock ONLY (no invulnerability,
                        // aligned with BnbEmu `rescueActor(..., grantInvuln = false)`).
                        if decision.accepted {
                            if report.subtype == 0 && r.rules.life_actions.needle() {
                                next.members
                                    .get_mut(&self.identity)
                                    .expect("current rescue actor")
                                    .item_timing
                                    .mark_rescue_kind(
                                        now,
                                        crate::item_timing::RescueKind::SelfNeedle,
                                    );
                            } else if report.subtype == 18 && r.rules.life_actions.rescue() {
                                next.members
                                    .get_mut(&self.identity)
                                    .expect("current rescue actor")
                                    .item_timing
                                    .mark_rescue_kind(
                                        now,
                                        crate::item_timing::RescueKind::TeammateTouch,
                                    );
                            }
                        }
                        if decision.forward {
                            let recipients: Vec<_> = next
                                .members
                                .values()
                                .filter(|p| p.key != m.key)
                                .map(|p| p.key)
                                .collect();
                            if recipients.len() + 1 != next.round_size() {
                                return Err(err("incomplete life recipient roster"));
                            }
                            if recipients.is_empty() {
                                if report.subtype == 21 && action_forward.is_none() {
                                    next.members
                                        .get_mut(&self.identity)
                                        .expect("current source")
                                        .life
                                        .complete_solo_forward21(&report.digest)?;
                                }
                            } else if action_forward.is_some() {
                                // Action owns its distinct completion barrier in Player.
                            } else if report.subtype == 21 {
                                next.members
                                    .get_mut(&self.identity)
                                    .expect("current source")
                                    .life
                                    .forward21_targets(&report.digest, &recipients)?;
                            } else {
                                next.members
                                    .get_mut(&self.identity)
                                    .expect("current source")
                                    .life
                                    .forward_report_targets(&report.digest, &recipients)?;
                            }
                            if report.subtype == 19
                                && r.rules.c2_c3.utilities
                                && let Some(ref forward) = report.forward
                            {
                                let drops = pickups::Round::decode_death_drops_170(forward);
                                if !drops.is_empty() {
                                    let is_monster_mode = next.monsters.is_some();
                                    let terrain_kinds =
                                        next.terrain.as_ref().map(|t| t.kinds_slice());
                                    let active_bombs = next.bombs.active_cells(round);
                                    next.pickups.register_death_drops_checked(
                                        round,
                                        is_monster_mode,
                                        terrain_kinds,
                                        &active_bombs,
                                        None,
                                        drops,
                                    );
                                }
                            }
                            for recipient in recipients {
                                let mut batch = Runtime::member_batch(
                                    recipient,
                                    Some(round),
                                    0,
                                    vec![(
                                        format!("life170-{}", report.subtype),
                                        packet(
                                            170,
                                            action_forward
                                                .clone()
                                                .or_else(|| report.forward.clone())
                                                .ok_or_else(|| {
                                                    err("missing validated life170 body")
                                                })?,
                                        ),
                                    )],
                                );
                                batch.subject = Some(m.key);
                                batch.guard = Guard::Life {
                                    recipient,
                                    source: m.key,
                                    round,
                                    clear21: (report.subtype == 21)
                                        .then(|| (report.digest.clone(), now)),
                                };
                                if action_forward.is_some() {
                                    batch.action_complete =
                                        Some((m.key, round, report.digest.clone(), recipient));
                                } else {
                                    batch.life_complete =
                                        Some((m.key, round, report.digest.clone(), recipient));
                                }
                                effects.push((recipient.identity, batch));
                            }
                        }
                        let accepted_death = decision.accepted && report.subtype == 19;
                        if accepted_death
                            && matches!(r.room_mode(), Some(0 | 12))
                            && let Some(slot) = contact
                            && m.life.trap.as_ref().is_some_and(|t| t.subtype == 17)
                        {
                            next.record_contact(m.slot, slot);
                        }
                        life = Some(decision);
                        if next.members[&self.identity].life.death.is_some()
                            && let Some(winner) = next.winner_on_captain_death(m.slot)
                        {
                            if accepted_death {
                                next.nominate_captain(winner, contact);
                            }
                            let roster = next
                                .participants
                                .values()
                                .map(|p| (p.member.slot, p.member.team))
                                .collect::<Vec<_>>();
                            let rank = packet(
                                175,
                                wire::rank175_players_outcome(
                                    &roster,
                                    winner,
                                    next.team_result_perfect(winner),
                                )?,
                            );
                            let returning =
                                packet(180, crate::four_results::return_body(r.selector as u8)?);
                            next.end(round)?;
                            effects.extend(r.outcome_batches(&next, round, rank, returning)?);
                            r.publish_outcome(
                                next,
                                effects,
                                Some(crate::four_results::Outcome::Team(winner)),
                            )?;
                            return Ok(Observation {
                                life,
                                ..Observation::default()
                            });
                        }
                    }
                } else if r.rules.c2_c3.utilities {
                    soft_guard_ignored = Some(("life_report_phase", opcode, body.len(), None));
                } else {
                    return Err(err("report observation phase"));
                }
            }
            _ if r.rules.c2_c3.utilities => {
                soft_guard_ignored = Some(("unsupported_room_request", opcode, body.len(), None));
            }
            _ => return Err(err("unsupported room request")),
        }
        for &key in &remove_requested {
            r.journal_departed(key, crate::accounts::MatchExit::Left);
        }
        if let Err(error) = r.publish(next, effects) {
            if let Some(owner) = &mut r.authenticated {
                owner.invalidate();
            }
            return Err(error);
        }
        let mut selected_map_info = None;
        let mut selected_map_is_random = false;
        if let Some((chosen, revision)) = map_choice {
            let waiting_mode = r.model.waiting.mode;
            r.model.clear_custom_map_solo_start(waiting_mode);
            r.selected_map = chosen;
            r.map_revision = revision;
            let (floor, map_info) = {
                let choice = &r.maps.as_ref().expect("catalog").choices[chosen];
                let info = choice
                    .bodies
                    .get(&Template::Start121)
                    .and_then(|start_body| wire::start121_map_context(start_body).ok())
                    .map(|ctx| (choice.code, String::from_utf8_lossy(&ctx.name).into_owned()));
                (choice.floor.clone(), info)
            };
            r.floor_catalog = floor;
            selected_map_info = map_info;
            selected_map_is_random = r.model.waiting.random_map;
        }
        for key in new_keys {
            r.last_visits.insert(key.identity, key.visit);
        }
        if let Some(key) = requested {
            r.requested.insert(key);
        }
        for &key in &remove_requested {
            r.requested.remove(&key);
            r.ports.remove(&key);
        }
        if let Some(((title, selector), listing)) = room_choice {
            r.bodies.insert(Template::Listing91, listing);
            r.title = title;
            r.selector = selector;
        }
        if listing_changed && let Some(changes) = &r.model.waiting.listing_changes {
            changes.send_modify(|value| *value = value.wrapping_add(1));
        }
        for pair in roster_pairs {
            r.rostered.insert(pair);
        }
        for &key in &remove_requested {
            r.rostered
                .retain(|(recipient, subject)| *recipient != key && *subject != key);
        }
        for (key, port) in loaded_endpoints {
            r.ports.insert(key, port);
        }
        if let Some((_, op, len, _)) = soft_guard_ignored {
            let slot = r.model.members.get(&self.identity).map(|m| m.slot);
            r.model
                .sync_audit
                .record(crate::battle_telemetry::SyncAuditEvent {
                    kind: crate::battle_telemetry::SyncAuditKind::UnknownOpcode,
                    slot,
                    opcode: Some(op),
                    detail: len as u32,
                });
        }
        Ok(Observation {
            start_rejection: None,
            map_rejection: None,
            admission_rejection: None,
            dropped_after_abort,
            character_rejection,
            character_stats,
            pickup,
            bomb,
            terrain_notice,
            life,
            f3_monhost,
            hc_lucci_reward: 0,
            selected_map_info,
            selected_map_is_random,
            soft_guard_ignored,
            soft_guard_hex,
            soft_guard_detail,
        })
    }
}
