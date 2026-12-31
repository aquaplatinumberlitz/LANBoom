//! Waiting-room character, team and Ready changes under the packet dispatch lock.
use super::*;
use std::ops::ControlFlow;

impl Runtime {
    fn awaiting_roster(&self, member: &Member) -> bool {
        self.rules.c2_c3.utilities
            && self.model.phase == Phase::Idle
            && !member.setup
            && self.requested.contains(&member.key)
    }

    pub(super) fn choice_effects(
        &self,
        next: &Room,
        key: Membership,
        effects: &mut Vec<(u32, Batch)>,
    ) -> io::Result<()> {
        // Reserve all recipient queues before publishing any choice or
        // Ready clear. Each batch carries the current subject fence.
        for peer in
            Runtime::transport_representatives(next.members.values().filter(|peer| peer.setup))
        {
            let slots = next
                .members
                .values()
                .filter(|subject| subject.setup)
                .map(|subject| {
                    Ok((
                        format!("choice110-{}", subject.slot),
                        self.slot_for(next, subject, next.host)?,
                    ))
                })
                .collect::<io::Result<Vec<_>>>()?;
            let mut batch = Runtime::member_batch(peer.key, None, 0, slots);
            batch.subject = Some(key);
            effects.push((peer.key.identity, batch));
        }
        Ok(())
    }
}

impl Session {
    fn validate_character(runtime: &Runtime, member: Membership, character: u16) -> io::Result<()> {
        if !runtime.rules.player_choices {
            return Err(err("character choice disabled"));
        }
        let catalog = runtime
            .managed_round
            .as_ref()
            .and_then(|p| p.characters.as_ref())
            .ok_or_else(|| err("character persistence needs measured catalog"))?;
        catalog.get(character)?;
        if !runtime.model.current(member) {
            return Err(err("stale character membership"));
        }
        Ok(())
    }
    pub(crate) fn restore_character(&self, character: u16) -> io::Result<()> {
        let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
        let member = runtime.member(self.identity, self.connection)?;
        Self::validate_character(&runtime, member.key, 0)?;
        let effective = match Self::validate_character(&runtime, member.key, character) {
            Ok(()) => character,
            Err(_) if runtime.rules.c2_c3.utilities => 0,
            Err(e) => return Err(e),
        };
        if effective == 0 || effective == 1 {
            runtime.model.restore_character(member.key, effective)
        } else if runtime.rules.c2_c3.utilities
            || (runtime.rules.allow_class_c_characters && crate::characters::is_class_c(effective))
        {
            // Use the baseline restore fence to validate pre-setup ownership
            // and phase before installing any catalog-admitted character key.
            runtime.model.restore_character(member.key, 0)?;
            runtime
                .model
                .members
                .get_mut(&self.identity)
                .expect("current member")
                .character = Some(effective);
            Ok(())
        } else {
            runtime.model.restore_character(member.key, effective)
        }
    }

    pub(super) fn is_class_c_auto_reset(
        rules: &rules::RoomRules,
        phase: &Phase,
        member: &crate::room::Member,
        character: u16,
    ) -> bool {
        rules.allow_class_c_characters
            && matches!(*phase, Phase::Idle | Phase::Ending { .. })
            && member
                .pending_character
                .or(member.character)
                .is_some_and(crate::characters::is_class_c)
            && character == 0
    }
    pub(crate) fn prepare_character(&self, body: &[u8]) -> io::Result<Option<(Membership, u16)>> {
        let runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
        if runtime.f2_fences_packet(92) {
            return Ok(None);
        }
        let member = runtime.member(self.identity, self.connection)?;
        let character = wire::character92(body)?;
        if !runtime.rules.player_choices {
            return Err(err("character choice disabled"));
        }
        if Self::is_class_c_auto_reset(&runtime.rules, &runtime.model.phase, &member, character) {
            return Ok(None);
        }
        // Validate phase/setup/current membership before a soft rejection. This
        // preview never clears Ready in the published room or touches the DB.
        let mut preview = runtime.model.clone();
        if runtime.awaiting_roster(&member) {
            preview.setup(member.key)?;
        }
        preview.choose(member.key, member.character, None)?;
        let catalog = runtime
            .managed_round
            .as_ref()
            .and_then(|p| p.characters.as_ref())
            .ok_or_else(|| err("character persistence needs measured catalog"))?;
        if catalog.get(character).is_err() {
            return Ok(None);
        }
        Self::validate_character(&runtime, member.key, character)?;
        Ok(Some((member.key, character)))
    }
    pub(crate) fn persisted_character(
        &self,
        member: Membership,
        body: &[u8],
    ) -> io::Result<Observation> {
        self.packet_owned(92, body, Some(member), None)
    }

    // Break when input was ignored or recorded on the live membership.
    // Publishing the staged clone in that case would overwrite pending input.
    pub(super) fn player_control(
        &self,
        r: &mut Runtime,
        next: &mut Room,
        effects: &mut Vec<(u32, Batch)>,
        opcode: u32,
        body: &[u8],
    ) -> io::Result<ControlFlow<(), Option<&'static str>>> {
        let mut character_rejection = None;
        match opcode {
            92 | 97 => {
                if !r.rules.player_choices {
                    return Err(err("player choices disabled"));
                }
                let member = r.member(self.identity, self.connection)?;
                let (character, team) = if opcode == 92 {
                    (Some(wire::character92(body)?), None)
                } else {
                    let team = if next.free_multi_team {
                        wire::local_team97_extended(body, 1)?.1
                    } else if next.player_round() {
                        match wire::local_team97_extended(body, 1)?.1 {
                            t @ (0 | 1 | 3 | 5 | 6 | 7) => t,
                            2 => 1,
                            4 => 3,
                            _ => wire::team97(body)?,
                        }
                    } else {
                        wire::team97(body)?
                    };
                    (None, Some(team))
                };
                // Room controls can race Start121 into Loading or fire before final setup.
                if next.phase != Phase::Idle {
                    return Ok(ControlFlow::Break(()));
                }
                if next.waiting.ai_battle && team.is_some_and(|t| t != member.team) {
                    return Ok(ControlFlow::Break(()));
                }
                if let Some(key) = character
                    && Self::is_class_c_auto_reset(&r.rules, &next.phase, &member, key)
                {
                    character_rejection = Some("class_c_reset_ignored");
                } else {
                    let unsupported = character.is_some_and(|key| {
                        r.managed_round
                            .as_ref()
                            .and_then(|p| p.characters.as_ref())
                            .map_or(!matches!(key, 0 | 1), |catalog| catalog.get(key).is_err())
                    });
                    if r.awaiting_roster(&member) {
                        // A queued roster already restores an unsupported choice.
                        // Do not send a competing 110 or replace a valid pending pick.
                        let mut preview = next.clone();
                        preview.setup(member.key)?;
                        if unsupported {
                            return Ok(ControlFlow::Continue(Some("unmeasured_character")));
                        }
                        preview.choose(member.key, character, team)?;
                        let current = r
                            .model
                            .members
                            .get_mut(&member.key.identity)
                            .expect("current member");
                        current.pending_character = character.or(current.pending_character);
                        current.pending_team = team.or(current.pending_team);
                        current.pending_ready = false;
                        return Ok(ControlFlow::Break(()));
                    }
                    if unsupported {
                        let mut preview = next.clone();
                        preview.choose(member.key, member.character, None)?;
                        // Reuse measured 110 to restore the authoritative selection.
                        // No invented error packet, DB write, peer update or Ready clear.
                        effects.push((
                            member.key.identity,
                            Runtime::member_batch(
                                member.key,
                                None,
                                0,
                                vec![("character-rejected110".into(), r.slot(&member, next.host)?)],
                            ),
                        ));
                        character_rejection = Some("unmeasured_character");
                    } else {
                        if let Some(character) = character
                            && let Some(catalog) =
                                r.managed_round.as_ref().and_then(|p| p.characters.as_ref())
                        {
                            catalog.get(character)?;
                        }
                        next.choose(member.key, character, team)?;
                        r.choice_effects(next, member.key, effects)?;
                    }
                }
            }
            95 => {
                let m = r.member(self.identity, self.connection)?;
                if body.len() < 9 {
                    return Err(err("Ready95 envelope"));
                }
                let n = read_uint(&body[..4], Width::U32).map_err(io::Error::other)? as usize;
                let ready_flag = read_uint(&body[body.len() - 5..body.len() - 4], Width::U8)
                    .map_err(io::Error::other)?;
                let valid_flag = if r.rules.c2_c3.utilities {
                    matches!(ready_flag, 0 | 1)
                } else {
                    ready_flag == 1
                };
                if !(6..=8192).contains(&n)
                    || body.len() != n + 9
                    || !valid_flag
                    || read_uint(&body[body.len() - 4..], Width::U32).map_err(io::Error::other)?
                        != 0
                {
                    return Err(err("Ready95 shape"));
                }
                // Between return180 and final room-refresh completion, CA.exe
                // already renders the waiting room and Ready button while the
                // server is still in Phase::Ending. Consume softly without
                // disconnecting either player (same policy as C->S 96).
                if r.rules.c2_c3.utilities && matches!(next.phase, Phase::Ending { .. }) {
                    return Ok(ControlFlow::Break(()));
                }
                // Ready is clickable after 585, before the final roster write.
                // Retain the last valid intent on this guest membership only.
                if r.rules.c2_c3.utilities
                    && next.phase == Phase::Idle
                    && next.host != Some(self.identity)
                    && !m.setup
                    && r.requested.contains(&m.key)
                {
                    r.model
                        .members
                        .get_mut(&self.identity)
                        .expect("current guest")
                        .pending_ready = ready_flag == 1;
                    return Ok(ControlFlow::Break(()));
                }
                if ready_flag == 0 {
                    if let Some(member) = next.members.get_mut(&self.identity) {
                        member.ready = false;
                    }
                } else {
                    next.ready(m.key)?;
                }
                let member = next.members[&self.identity].clone();
                for peer in Runtime::transport_representatives(next.members.values()) {
                    effects.push((
                        peer.key.identity,
                        Runtime::member_batch(
                            peer.key,
                            None,
                            0,
                            vec![("ready110".into(), r.slot(&member, next.host)?)],
                        ),
                    ));
                }
            }
            _ => unreachable!("only character, team and Ready controls"),
        }
        Ok(ControlFlow::Continue(character_rejection))
    }
}
