use super::{C4CoupleCommand, C4Delivery, C4Error, C4Result};
use crate::{
    accounts::{Player, Store},
    choco_chat::{CHAT_PLAYER_CAP, F5CoupleRuntime, F5SocialPolicy},
    f5_choco_bridge::F5BridgeError,
};
use kr_wire::kr00967 as w;
use std::collections::BTreeMap;

const PROPOSAL_TTL: i64 = 120;
const LOCAL_INDEX: u8 = 0;
const GRADE: u8 = 1;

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
    grant: CoupleRingGrant,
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

    pub(crate) fn disconnect(&mut self, player: i64) {
        self.grants.remove(&player);
        self.prompts.retain(|_, prompt| prompt.issuer != player);
        self.proposals
            .retain(|&target, request| target != player && request.proposer != player);
    }

    pub(crate) fn grant(&mut self, player: i64, grant: CoupleRingGrant) -> C4Result<()> {
        if grant.inventory_key == 0 || self.pairs.is_paired(player) {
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

    pub(crate) fn status(&self, store: &mut Store, player: i64, now: i64) -> C4Result<C4Delivery> {
        Self::project_status(
            player,
            self.pairs
                .partner(player)
                .map(|id| store.social_player(id, now).map(|peer| peer.display_name))
                .transpose()?,
        )
    }

    fn project_status(player: i64, partner: Option<String>) -> C4Result<C4Delivery> {
        let record = w::CoupleStatusRecord {
            state: u8::from(partner.is_some()),
            partner: partner.map(|name| (GRADE, name)),
            notice: 0,
            notice_text: None,
        };
        Ok(C4Delivery::packet(
            player,
            w::CoupleStatus::OPCODE,
            w::CoupleStatus(vec![record]).encode()?,
        ))
    }

    pub(crate) fn ring_name(&self, player: i64) -> Option<&str> {
        let key = player.min(self.pairs.partner(player)?);
        self.ring_names.get(&key).map(String::as_str)
    }

    /// A trusted item/UI action opens the naming dialog. 552 can only answer
    /// this outstanding challenge for the current pair.
    pub(crate) fn prompt_ring(
        &mut self,
        player: i64,
        prompt: w::CoupleRingPrompt,
    ) -> C4Result<C4Delivery> {
        let partner = self
            .pairs
            .partner(player)
            .ok_or(C4Error::InvalidTransition)?;
        if prompt.local_index != LOCAL_INDEX || !self.pairs.has_ring(player) {
            return Err(C4Error::InvalidTransition);
        }
        let key = player.min(partner);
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
            C4CoupleCommand::Propose(req) => {
                local(req.local_index)?;
                let grant = self
                    .grants
                    .get(&player)
                    .filter(|grant| grant.inventory_key == req.ring_key)
                    .ok_or(C4Error::InvalidTransition)?;
                let target = peer.ok_or(C4Error::TargetUnavailable)?;
                let target_id = target.player_id;
                if player == target_id
                    || self.pairs.is_paired(player)
                    || self.pairs.is_paired(target_id)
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
                check_text(&req.message, 512, true)?;
                if let Some(extra) = req.extra.as_deref() {
                    check_text(extra, 512, true)?;
                }
                let request = w::CoupleProposal {
                    local_index: LOCAL_INDEX,
                    proposer: actor.display_name.clone(),
                    message: req.message,
                    ring_selector: grant.selector,
                    extra: req.extra,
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
                        grant: *grant,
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
                    || self.grants.get(&proposer) != Some(&pending.grant)
                    || self.pairs.couple_count() >= CHAT_PLAYER_CAP / 2
                {
                    return Err(C4Error::InvalidTransition);
                }
                let current_proposer = store.social_player(proposer, now)?;
                if current_proposer.display_name != pending.proposer_name {
                    return Err(C4Error::InvalidTransition);
                }
                let mut out = Vec::new();
                for (id, name) in [
                    (player, &pending.proposer_name),
                    (proposer, &actor.display_name),
                ] {
                    let success = w::CoupleResult {
                        local_index: LOCAL_INDEX,
                        result: w::CoupleResult::PAIRED,
                        partner: name.clone(),
                        message: pending.request.message.clone(),
                        grade: Some(GRADE),
                    };
                    out.push(C4Delivery::packet(
                        id,
                        w::CoupleResult::OPCODE,
                        success.encode()?,
                    ));
                    out.push(Self::project_status(id, Some(name.clone()))?);
                }
                self.pairs
                    .pair(proposer, player)
                    .map_err(F5BridgeError::from)?;
                self.pairs.equip_ring(player).map_err(F5BridgeError::from)?;
                self.proposals.remove(&player);
                self.grants.remove(&proposer);
                self.grants.remove(&player);
                Ok(out)
            }
            C4CoupleCommand::Breakup(req) => {
                local(req.local_index)?;
                let partner = self
                    .pairs
                    .partner(player)
                    .ok_or(C4Error::InvalidTransition)?;
                let body = w::CoupleBroken {
                    local_index: LOCAL_INDEX,
                }
                .encode()?;
                self.pairs.divorce(player).map_err(F5BridgeError::from)?;
                let key = player.min(partner);
                self.prompts.remove(&key);
                self.ring_names.remove(&key);
                Ok(vec![
                    C4Delivery::packet(player, w::CoupleBroken::OPCODE, body.clone()),
                    C4Delivery::packet(partner, w::CoupleBroken::OPCODE, body),
                ])
            }
            C4CoupleCommand::RingName(req) => {
                local(req.local_index)?;
                let partner = self
                    .pairs
                    .partner(player)
                    .ok_or(C4Error::InvalidTransition)?;
                let key = player.min(partner);
                let prompt = self.prompts.get(&key).ok_or(C4Error::InvalidTransition)?;
                if prompt.issuer != player
                    || prompt.selector != req.selector
                    || prompt.text_a != req.text_a
                {
                    return Err(C4Error::InvalidTransition);
                }
                check_text(&req.ring_name, 64, false)?;
                self.ring_names.insert(key, req.ring_name);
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
