use super::{C4CoupleCommand, C4Delivery, C4Error, C4Result};
use crate::{
    accounts::{Player, SocialCoupleView, Store},
    choco_chat::{CHAT_PLAYER_CAP, F5CoupleRuntime, F5SocialPolicy},
    f5_choco_bridge::F5BridgeError,
};
use kr_wire::kr00967::{
    self as w,
    inventory::{Inventory316, InventoryTail},
    text949x::clamp_utf8_box_text,
};
use std::collections::BTreeMap;

const PROPOSAL_TTL: i64 = 120;
const LOCAL_INDEX: u8 = 0;

/// Approved inventory projection from the service. Never infer an inventory
/// key or selector from the untrusted 551 payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoupleRingGrant {
    pub inventory_key: u32,
    pub selector: u8,
}

struct Proposal {
    proposer: i64,
    proposer_name: String,
    ring_sys_id: u32,
    ring_type: u8,
    consume_sku: Option<String>,
    from_grant: Option<CoupleRingGrant>,
    request: w::CoupleProposal,
    expires: i64,
}

struct RingPrompt {
    issuer: i64,
    selector: u8,
    text_a: String,
}

#[derive(Default)]
pub(crate) struct CoupleSessions {
    pairs: F5CoupleRuntime,
    unlock_all: bool,
    grants: BTreeMap<i64, CoupleRingGrant>,
    proposals: BTreeMap<i64, Proposal>,
    prompts: BTreeMap<i64, RingPrompt>,
    ring_names: BTreeMap<i64, String>,
}

impl CoupleSessions {
    pub(crate) fn new(policy: &F5SocialPolicy) -> Self {
        Self {
            pairs: F5CoupleRuntime::new(policy),
            ..Self::default()
        }
    }

    pub(crate) fn set_unlock_all(&mut self, unlock_all: bool) {
        self.unlock_all = unlock_all;
    }

    pub(crate) fn disconnect(&mut self, player: i64) {
        self.grants.remove(&player);
        self.prompts.retain(|_, prompt| prompt.issuer != player);
        self.proposals
            .retain(|&target, request| target != player && request.proposer != player);
    }

    fn sync_from_store(
        &mut self,
        store: &mut Store,
        player: i64,
        now: i64,
    ) -> C4Result<Option<SocialCoupleView>> {
        let view = store.social_couple_for_player(player, now)?;
        if let Some(ref current) = view {
            if self.pairs.partner(player) != Some(current.partner_id) {
                let _ = self.pairs.divorce(player);
                let _ = self.pairs.divorce(current.partner_id);
                let recipient = if current.proposer_id == player {
                    current.partner_id
                } else {
                    player
                };
                if self.pairs.pair(current.proposer_id, recipient).is_ok() {
                    let _ = self.pairs.equip_ring(recipient);
                }
            }
            if !current.ring_name.is_empty() {
                self.ring_names
                    .insert(player.min(current.partner_id), current.ring_name.clone());
            }
        } else if let Some(stale_partner) = self.pairs.partner(player) {
            let _ = self.pairs.divorce(player);
            let key = player.min(stale_partner);
            self.prompts.remove(&key);
            self.ring_names.remove(&key);
        }
        Ok(view)
    }

    pub(crate) fn grant(
        &mut self,
        store: &mut Store,
        player: i64,
        grant: CoupleRingGrant,
        now: i64,
    ) -> C4Result<()> {
        if grant.inventory_key == 0 || self.sync_from_store(store, player, now)?.is_some() {
            return Err(C4Error::InvalidTransition);
        }
        self.grants.insert(player, grant);
        Ok(())
    }

    pub(crate) fn proposer(&self, player: i64, now: i64) -> Option<i64> {
        self.proposals
            .get(&player)
            .filter(|proposal| proposal.expires > now)
            .map(|proposal| proposal.proposer)
    }

    pub(crate) fn status(
        &mut self,
        store: &mut Store,
        player: i64,
        now: i64,
    ) -> C4Result<C4Delivery> {
        let view = self.sync_from_store(store, player, now)?;
        Self::project_status(
            player,
            view.map(|v| (v.ring_type.clamp(1, 30), v.partner_name)),
        )
    }

    fn project_status(player: i64, partner: Option<(u8, String)>) -> C4Result<C4Delivery> {
        let record = w::CoupleStatusRecord {
            state: u8::from(partner.is_some()),
            partner,
            notice: 0,
            notice_text: None,
        };
        Ok(C4Delivery::packet(
            player,
            w::CoupleStatus::OPCODE,
            w::CoupleStatus(vec![record]).encode()?,
        ))
    }

    pub(crate) fn ring_name(
        &mut self,
        store: &mut Store,
        player: i64,
        now: i64,
    ) -> C4Result<Option<&str>> {
        let Some(view) = self.sync_from_store(store, player, now)? else {
            return Ok(None);
        };
        let key = player.min(view.partner_id);
        Ok(self.ring_names.get(&key).map(String::as_str))
    }

    /// A trusted item/UI action opens the naming dialog. 552 can only answer
    /// this outstanding challenge for the current pair.
    pub(crate) fn prompt_ring(
        &mut self,
        store: &mut Store,
        player: i64,
        prompt: w::CoupleRingPrompt,
        now: i64,
    ) -> C4Result<C4Delivery> {
        let view = self
            .sync_from_store(store, player, now)?
            .ok_or(C4Error::InvalidTransition)?;
        if prompt.local_index != LOCAL_INDEX {
            return Err(C4Error::InvalidTransition);
        }
        let key = player.min(view.partner_id);
        if self.prompts.contains_key(&key) {
            return Err(C4Error::InvalidTransition);
        }
        let body = prompt.encode()?;
        self.prompts.insert(
            key,
            RingPrompt {
                issuer: player,
                selector: prompt.selector,
                text_a: prompt.text_a,
            },
        );
        Ok(C4Delivery::packet(
            player,
            w::CoupleRingPrompt::OPCODE,
            body,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn begin_proposal(
        &mut self,
        store: &mut Store,
        actor: &Player,
        target: &Player,
        local_index: u8,
        requested_ring_key: u32,
        allow_free: bool,
        message: String,
        extra: Option<String>,
        now: i64,
    ) -> C4Result<Vec<C4Delivery>> {
        local(local_index)?;
        let player = actor.player_id;
        let target_id = target.player_id;
        let (ring_sys_id, ring_type, consume_sku, from_grant) = if let Some(grant) = self
            .grants
            .get(&player)
            .copied()
            .filter(|grant| allow_free || grant.inventory_key == requested_ring_key)
        {
            let rt = grant.selector.clamp(1, 30);
            (50_000 + u32::from(rt), rt, None, Some(grant))
        } else if let Some((sys_id, rt, sku)) = store.social_couple_ring_eligibility(
            player,
            requested_ring_key,
            self.unlock_all || allow_free,
            now,
        )? {
            (sys_id, rt.clamp(1, 30), sku, None)
        } else {
            return Err(C4Error::InvalidTransition);
        };
        if player == target_id
            || self.sync_from_store(store, player, now)?.is_some()
            || self.sync_from_store(store, target_id, now)?.is_some()
            || self.proposals.iter().any(|(&id, proposal)| {
                id == player
                    || id == target_id
                    || proposal.proposer == player
                    || proposal.proposer == target_id
            })
            || self.pairs.couple_count() >= CHAT_PLAYER_CAP / 2
            || !store.can_receive_public_chat(player, target_id, now)?
        {
            return Err(C4Error::InvalidTransition);
        }
        check_text(&message, 512, true)?;
        if let Some(extra_text) = extra.as_deref() {
            check_text(extra_text, 512, true)?;
        }
        let safe_message = clamp_utf8_box_text(&message, 225, 2, 88, true);
        let safe_extra = extra.map(|e| clamp_utf8_box_text(&e, 225, 2, 88, true));
        let request = w::CoupleProposal {
            local_index: LOCAL_INDEX,
            proposer: actor.display_name.clone(),
            message: safe_message,
            ring_selector: ring_type,
            extra: safe_extra,
        };
        let body = request.encode()?;
        let expires = now
            .checked_add(PROPOSAL_TTL)
            .ok_or(C4Error::InvalidTransition)?;
        self.proposals.insert(
            target_id,
            Proposal {
                proposer: player,
                proposer_name: actor.display_name.clone(),
                ring_sys_id,
                ring_type,
                consume_sku,
                from_grant,
                request,
                expires,
            },
        );
        Ok(vec![C4Delivery::packet(
            target_id,
            w::CoupleProposal::OPCODE,
            body,
        )])
    }

    fn execute_breakup(
        &mut self,
        store: &mut Store,
        player: i64,
        local_index: u8,
        now: i64,
    ) -> C4Result<Vec<C4Delivery>> {
        local(local_index)?;
        let _ = self.sync_from_store(store, player, now)?;
        let partner = store
            .social_breakup_couple(player, now)?
            .or_else(|| self.pairs.partner(player))
            .ok_or(C4Error::InvalidTransition)?;
        let body = w::CoupleBroken {
            local_index: LOCAL_INDEX,
        }
        .encode()?;
        if self.pairs.is_paired(player) {
            self.pairs.divorce(player).map_err(F5BridgeError::from)?;
        }
        let key = player.min(partner);
        self.prompts.remove(&key);
        self.ring_names.remove(&key);
        Ok(vec![
            C4Delivery::packet(player, w::CoupleBroken::OPCODE, body.clone()),
            C4Delivery::packet(partner, w::CoupleBroken::OPCODE, body),
        ])
    }

    pub(crate) fn dispatch(
        &mut self,
        store: &mut Store,
        actor: &Player,
        command: C4CoupleCommand,
        peer: Option<&Player>,
        now: i64,
    ) -> C4Result<Vec<C4Delivery>> {
        let player = actor.player_id;
        self.proposals.retain(|_, request| request.expires > now);
        match command {
            C4CoupleCommand::InfoQuery(req) => {
                local(req.local_index)?;
                let target_id = if req.target.is_empty()
                    || req.target.eq_ignore_ascii_case(&actor.display_name)
                {
                    player
                } else {
                    store
                        .social_player_named(&req.target, now)?
                        .map(|p| p.player_id)
                        .unwrap_or(0)
                };
                let view = if target_id == player {
                    self.sync_from_store(store, player, now)?
                } else if target_id > 0 {
                    store.social_couple_for_player(target_id, now)?
                } else {
                    None
                };
                Ok(vec![Self::project_status(
                    player,
                    view.map(|v| (v.ring_type.clamp(1, 30), v.partner_name)),
                )?])
            }
            C4CoupleCommand::Memo(req) => {
                local(req.local_index)?;
                check_text(&req.memo, 256, true)?;
                let safe_memo = clamp_utf8_box_text(&req.memo, 225, 2, 88, true);
                if self.sync_from_store(store, player, now)?.is_some() {
                    store.social_set_couple_memo(player, &safe_memo, now)?;
                }
                Ok(vec![self.status(store, player, now)?])
            }
            C4CoupleCommand::SubAction540(w::CoupleSubAction540::Breakup { local_index }) => {
                self.execute_breakup(store, player, local_index, now)
            }
            C4CoupleCommand::SubAction540(w::CoupleSubAction540::TargetQuery { target }) => {
                let target_id =
                    if target.is_empty() || target.eq_ignore_ascii_case(&actor.display_name) {
                        player
                    } else {
                        store
                            .social_player_named(&target, now)?
                            .map(|p| p.player_id)
                            .unwrap_or(0)
                    };
                let view = if target_id > 0 {
                    store.social_couple_for_player(target_id, now)?
                } else {
                    None
                };
                Ok(vec![Self::project_status(
                    player,
                    view.map(|v| (v.ring_type.clamp(1, 30), v.partner_name)),
                )?])
            }
            C4CoupleCommand::FreePropose(req) => {
                let target = peer.ok_or(C4Error::TargetUnavailable)?;
                self.begin_proposal(
                    store,
                    actor,
                    target,
                    req.local_index,
                    0,
                    true,
                    req.message,
                    req.extra,
                    now,
                )
            }
            C4CoupleCommand::Propose(req) => {
                let target = peer.ok_or(C4Error::TargetUnavailable)?;
                self.begin_proposal(
                    store,
                    actor,
                    target,
                    req.local_index,
                    req.ring_key,
                    false,
                    req.message,
                    req.extra,
                    now,
                )
            }
            C4CoupleCommand::Answer(req) => {
                local(req.local_index)?;
                let pending = self
                    .proposals
                    .get(&player)
                    .ok_or(C4Error::InvalidTransition)?;
                let proposer = pending.proposer;
                if !req.accepted {
                    // Local refusal projection. Do not use 2: that result
                    // clears an existing pair in the client.
                    let body = w::CoupleOtherResult {
                        local_index: LOCAL_INDEX,
                        result: 1,
                        text: actor.display_name.clone(),
                    }
                    .encode()?;
                    self.proposals.remove(&player);
                    return Ok(vec![C4Delivery::packet(
                        proposer,
                        w::CoupleOtherResult::OPCODE,
                        body,
                    )]);
                }
                if !store.can_receive_public_chat(proposer, player, now)?
                    || pending
                        .from_grant
                        .is_some_and(|grant| self.grants.get(&proposer) != Some(&grant))
                    || self.pairs.couple_count() >= CHAT_PLAYER_CAP / 2
                {
                    return Err(C4Error::InvalidTransition);
                }
                let current_proposer = store.social_player(proposer, now)?;
                if current_proposer.display_name != pending.proposer_name {
                    return Err(C4Error::InvalidTransition);
                }
                let ring_type = pending.ring_type.clamp(1, 30);
                let ring_sys_id = pending.ring_sys_id;
                let proposer_name = pending.proposer_name.clone();
                let message = pending.request.message.clone();
                let consume_sku = pending.consume_sku.clone();
                store.social_create_couple(
                    proposer,
                    player,
                    ring_sys_id,
                    ring_type,
                    &message,
                    consume_sku.as_deref(),
                    now,
                )?;
                let mut out = Vec::new();
                if consume_sku.is_some() {
                    let inv316 = Inventory316 {
                        a: LOCAL_INDEX,
                        b: ring_sys_id,
                        c: 1,
                        tail: InventoryTail(Vec::new()),
                    }
                    .encode()?;
                    out.push(C4Delivery::packet(proposer, Inventory316::OPCODE, inv316));
                }
                for (id, name) in [(player, &proposer_name), (proposer, &actor.display_name)] {
                    let success = w::CoupleResult {
                        local_index: LOCAL_INDEX,
                        result: w::CoupleResult::PAIRED,
                        partner: name.clone(),
                        message: message.clone(),
                        grade: Some(ring_type),
                    };
                    out.push(C4Delivery::packet(
                        id,
                        w::CoupleResult::OPCODE,
                        success.encode()?,
                    ));
                    out.push(Self::project_status(id, Some((ring_type, name.clone())))?);
                }
                let _ = self.pairs.divorce(proposer);
                let _ = self.pairs.divorce(player);
                self.pairs
                    .pair(proposer, player)
                    .map_err(F5BridgeError::from)?;
                self.pairs.equip_ring(player).map_err(F5BridgeError::from)?;
                self.proposals.remove(&player);
                self.grants.remove(&proposer);
                self.grants.remove(&player);
                Ok(out)
            }
            C4CoupleCommand::Action554(w::CoupleAction554::Breakup { local_index }) => {
                self.execute_breakup(store, player, local_index, now)
            }
            C4CoupleCommand::Action554(w::CoupleAction554::Anniversary {
                local_index,
                year,
                month,
                day,
            }) => {
                local(local_index)?;
                let view = self
                    .sync_from_store(store, player, now)?
                    .ok_or(C4Error::InvalidTransition)?;
                store.social_set_couple_anniversary(player, year, month, day, now)?;
                Ok(vec![
                    C4Delivery::packet(
                        player,
                        w::CoupleRefresh273::OPCODE,
                        w::CoupleRefresh273.encode()?,
                    ),
                    Self::project_status(player, Some((view.ring_type, view.partner_name)))?,
                ])
            }
            C4CoupleCommand::UpgradeRing(req) => {
                local(req.local_index)?;
                let view = self
                    .sync_from_store(store, player, now)?
                    .ok_or(C4Error::InvalidTransition)?;
                let new_type = view.ring_type.saturating_add(1).clamp(1, 30);
                let new_sys = if (50_001..=50_030).contains(&req.ring_a) {
                    req.ring_a
                } else {
                    50_000 + u32::from(new_type)
                };
                let partner_id =
                    store.social_upgrade_couple_ring(player, new_sys, new_type, now)?;
                let ack = w::CoupleRingUpgradeAck283 {
                    local_index: LOCAL_INDEX,
                }
                .encode()?;
                Ok(vec![
                    C4Delivery::packet(player, w::CoupleRingUpgradeAck283::OPCODE, ack.clone()),
                    C4Delivery::packet(partner_id, w::CoupleRingUpgradeAck283::OPCODE, ack),
                ])
            }
            C4CoupleCommand::OneTimeReq(req) => {
                local(req.local_index)?;
                check_text(&req.message, 256, true)?;
                Ok(vec![self.status(store, player, now)?])
            }
            C4CoupleCommand::OneTimeRes(req) => {
                local(req.local_index)?;
                Ok(vec![self.status(store, player, now)?])
            }
            C4CoupleCommand::EventReq(req) => {
                local(req.local_index)?;
                Ok(vec![self.status(store, player, now)?])
            }
            C4CoupleCommand::EventRes(req) => {
                local(req.local_index)?;
                Ok(vec![self.status(store, player, now)?])
            }
            C4CoupleCommand::Breakup(req) => {
                self.execute_breakup(store, player, req.local_index, now)
            }
            C4CoupleCommand::PostBreakup519(req) => {
                local(req.local_index)?;
                if req.kind != 7 {
                    return Err(C4Error::InvalidTransition);
                }
                Ok(vec![self.status(store, player, now)?])
            }
            C4CoupleCommand::Days670(req) => {
                if let w::CoupleDaysRequest670::SubAction { local_index, .. } = req {
                    local(local_index)?;
                }
                let status = self.status(store, player, now)?;
                Ok(vec![
                    C4Delivery::packet(
                        player,
                        w::CoupleRefresh273::OPCODE,
                        w::CoupleRefresh273.encode()?,
                    ),
                    status,
                ])
            }
            C4CoupleCommand::RingName(req) => {
                local(req.local_index)?;
                let view = self
                    .sync_from_store(store, player, now)?
                    .ok_or(C4Error::InvalidTransition)?;
                let key = player.min(view.partner_id);
                if let Some(prompt) = self.prompts.get(&key)
                    && (prompt.issuer != player
                        || prompt.selector != req.selector
                        || prompt.text_a != req.text_a)
                {
                    return Err(C4Error::InvalidTransition);
                }
                check_text(&req.ring_name, 64, false)?;
                let safe_ring_name = clamp_utf8_box_text(&req.ring_name, 140, 1, 24, true);
                store.social_set_couple_ring_name(player, &safe_ring_name, now)?;
                self.ring_names.insert(key, safe_ring_name);
                self.prompts.remove(&key);
                Ok(Vec::new())
            }
        }
    }
}

fn local(index: u8) -> C4Result<()> {
    if index == LOCAL_INDEX {
        Ok(())
    } else {
        Err(C4Error::InvalidTransition)
    }
}

fn check_text(text: &str, max: usize, empty: bool) -> C4Result<()> {
    if text.len() > max || (!empty && text.trim().is_empty()) || text.chars().any(char::is_control)
    {
        return Err(C4Error::InvalidTransition);
    }
    Ok(())
}
