//! Fail-closed dispatch for the measured KR 00967 F6 event envelopes.
//!
//! The client-side RE identifies the packet shapes, but not server authority.
//! Consequently this module only dispatches explicitly enabled policy systems;
//! reward writes are delegated to [`crate::f6_runtime::F6EventRuntime`].
#![deny(unsafe_code)]

use crate::f6_policy::{F6EventPolicy, QuotaRejection};
use crate::f6_runtime::{ClaimError, ClaimOutcome, F6Claim, F6EventRuntime, F6EventStatusSnapshot};
use kr_wire::{
    CodecError, Width,
    kr00967::{
        f6_events::Lobby418PrefixCandidate,
        f6_triggers::{LobbyReward, LobbyRewardOpcode, LuckyEvent553, StageTrigger321},
    },
    write_uint,
};

const MAX_EVENT_ID: u16 = 0x14e;
const MAX_AUXILIARY: u8 = 24;

/// The client fields read by the S→C 321 handler. Coordinates are supplied by
/// the trusted stage adapter after the entity accepts the event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F6Trigger321 {
    pub auxiliary_a: u8,
    pub auxiliary_b: u8,
    pub event_id: u16,
    pub x: u16,
    pub y: u16,
    pub cells: Vec<(u16, u16)>,
}

/// The bounded C→S 174 result produced after a 321 trigger is accepted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F6Trigger174 {
    pub auxiliary_a: u8,
    pub auxiliary_b: u8,
    pub event_id: u16,
    pub x: u16,
    pub y: u16,
    pub cells: Vec<(u16, u16)>,
}

impl F6Trigger174 {
    pub const OPCODE: u16 = 174;

    /// Encode the measured body (10 + four bytes per coordinate pair).
    pub fn encode(&self) -> Result<Vec<u8>, CodecError> {
        let count = u16::try_from(self.cells.len()).map_err(|_| CodecError::FieldOutOfRange)?;
        let mut body = Vec::with_capacity(10 + self.cells.len().saturating_mul(4));
        for (value, width) in [
            (u64::from(self.auxiliary_a), Width::U8),
            (u64::from(self.auxiliary_b), Width::U8),
            (u64::from(self.event_id), Width::U16),
            (u64::from(self.x), Width::U16),
            (u64::from(self.y), Width::U16),
            (u64::from(count), Width::U16),
        ] {
            body.extend(write_uint(value, width)?);
        }
        for &(y_cell, x_cell) in &self.cells {
            body.extend(write_uint(u64::from(y_cell), Width::U16)?);
            body.extend(write_uint(u64::from(x_cell), Width::U16)?);
        }
        Ok(body)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F6EventState {
    pub system: String,
    pub event_id: u16,
    pub enabled: bool,
    pub kind: u8,
    pub value: u16,
    pub phase: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum F6DispatcherError {
    Disabled,
    ExcludedSystem,
    InvalidTrigger,
    InvalidSystem,
    Wire,
    Policy(QuotaRejection),
    Claim(ClaimError),
    RuntimeUnavailable,
}

/// F6 dispatcher. `runtime` is absent for the safe, default-disabled instance.
pub struct F6EventDispatcher<'a> {
    runtime: Option<F6EventRuntime<'a>>,
}

impl<'a> F6EventDispatcher<'a> {
    /// Validate only the static candidate shape. A peer's frame grants no
    /// system, trigger, or claim authority, and produces no outgoing packet.
    pub(crate) fn dispatch_live_probe(opcode: u32, body: &[u8]) -> Result<(), F6DispatcherError> {
        match opcode {
            321 => StageTrigger321::decode(body).map(|_| ()),
            553 => LuckyEvent553::decode(body).map(|_| ()),
            418 => LobbyReward::decode(LobbyRewardOpcode::PowerUpKit, body).map(|_| ()),
            419 => LobbyReward::decode(LobbyRewardOpcode::InstanceReward, body).map(|_| ()),
            _ => return Err(F6DispatcherError::InvalidSystem),
        }
        .map_err(|_| F6DispatcherError::Wire)
    }

    /// Construct an explicitly configured dispatcher. Invalid policy state is
    /// rejected before any packet can be accepted.
    pub fn new(
        store: &'a crate::accounts::Store,
        policy: F6EventPolicy,
    ) -> Result<Self, crate::accounts::Error> {
        if !policy.audit_summary().config_sane {
            return Err(crate::accounts::Error::InvalidInput);
        }
        Ok(Self {
            runtime: Some(F6EventRuntime::new(store, policy)?),
        })
    }

    /// Build the fail-closed dispatcher without a database or policy profile.
    pub const fn disabled() -> Self {
        Self { runtime: None }
    }

    pub fn is_enabled(&self, system: &str, now_utc: i64) -> bool {
        self.runtime.as_ref().is_some_and(|runtime| {
            runtime
                .status_snapshot(now_utc)
                .active_systems
                .contains(&system)
        })
    }

    pub fn status(&self, now_utc: i64) -> Option<F6EventStatusSnapshot> {
        self.runtime
            .as_ref()
            .map(|runtime| runtime.status_snapshot(now_utc))
    }

    fn gate(&self, system: &str, now_utc: i64) -> Result<(), F6DispatcherError> {
        if system.eq_ignore_ascii_case("PCRoomBenefit") {
            return Err(F6DispatcherError::ExcludedSystem);
        }
        let Some(runtime) = self.runtime.as_ref() else {
            return Err(F6DispatcherError::Disabled);
        };
        let snapshot = runtime.status_snapshot(now_utc);
        if !snapshot.active_systems.contains(&system) {
            return Err(if snapshot.configured_systems.contains(&system) {
                F6DispatcherError::Policy(QuotaRejection::OutsideSchedule)
            } else {
                F6DispatcherError::Disabled
            });
        }
        Ok(())
    }

    /// Evaluate a trusted 321 trigger and return the measured 174 result.
    pub fn trigger_321(
        &self,
        system: &str,
        trigger: F6Trigger321,
        now_utc: i64,
    ) -> Result<F6Trigger174, F6DispatcherError> {
        self.gate(system, now_utc)?;
        if trigger.auxiliary_a > MAX_AUXILIARY
            || trigger.event_id > MAX_EVENT_ID
            || trigger.cells.len() > usize::from(u16::MAX)
        {
            return Err(F6DispatcherError::InvalidTrigger);
        }
        Ok(F6Trigger174 {
            auxiliary_a: trigger.auxiliary_a,
            auxiliary_b: trigger.auxiliary_b,
            event_id: trigger.event_id,
            x: trigger.x,
            y: trigger.y,
            cells: trigger.cells,
        })
    }

    /// Opcode-named alias for callers that dispatch directly from a frame.
    pub fn handle_321(
        &self,
        system: &str,
        trigger: F6Trigger321,
        now_utc: i64,
    ) -> Result<F6Trigger174, F6DispatcherError> {
        self.trigger_321(system, trigger, now_utc)
    }

    /// Decode and dispatch the four-byte 553 event state notification.
    pub fn event_553(
        &self,
        system: &str,
        body: &[u8],
        now_utc: i64,
    ) -> Result<F6EventState, F6DispatcherError> {
        self.gate(system, now_utc)?;
        let candidate = crate::f6_runtime::decode_stage553_event_candidate(body)
            .map_err(|_| F6DispatcherError::Wire)?;
        Ok(F6EventState {
            system: system.to_owned(),
            event_id: candidate.value,
            enabled: true,
            kind: candidate.flag_a,
            value: candidate.value,
            phase: candidate.flag_b,
        })
    }

    pub fn handle_553(
        &self,
        system: &str,
        body: &[u8],
        now_utc: i64,
    ) -> Result<F6EventState, F6DispatcherError> {
        self.event_553(system, body, now_utc)
    }

    fn query_reward(
        &self,
        opcode: u16,
        system: &str,
        prefix: &[u8],
        now_utc: i64,
    ) -> Result<Lobby418PrefixCandidate, F6DispatcherError> {
        self.gate(system, now_utc)?;
        if opcode != 418 && opcode != 419 {
            return Err(F6DispatcherError::InvalidSystem);
        }
        Lobby418PrefixCandidate::decode_prefix(prefix).map_err(|_| F6DispatcherError::Wire)
    }

    /// Query the validated 418 reward state without mutating the claim ledger.
    pub fn query_418(
        &self,
        system: &str,
        prefix: &[u8],
        now_utc: i64,
    ) -> Result<Lobby418PrefixCandidate, F6DispatcherError> {
        self.query_reward(418, system, prefix, now_utc)
    }

    /// Query the validated 419 reward state without mutating the claim ledger.
    pub fn query_419(
        &self,
        system: &str,
        prefix: &[u8],
        now_utc: i64,
    ) -> Result<Lobby418PrefixCandidate, F6DispatcherError> {
        self.query_reward(419, system, prefix, now_utc)
    }

    fn claim(
        &mut self,
        opcode: u16,
        system: &str,
        prefix: &[u8],
        claim: F6Claim<'_>,
        now_utc: i64,
    ) -> Result<ClaimOutcome, F6DispatcherError> {
        self.gate(system, now_utc)?;
        if opcode != 418 && opcode != 419 {
            return Err(F6DispatcherError::InvalidSystem);
        }
        Lobby418PrefixCandidate::decode_prefix(prefix).map_err(|_| F6DispatcherError::Wire)?;
        if claim.system != system {
            return Err(F6DispatcherError::InvalidSystem);
        }
        let runtime = self
            .runtime
            .as_mut()
            .ok_or(F6DispatcherError::RuntimeUnavailable)?;
        runtime
            .claim(claim, now_utc)
            .map_err(F6DispatcherError::Claim)
    }

    pub fn claim_418(
        &mut self,
        system: &str,
        prefix: &[u8],
        claim: F6Claim<'_>,
        now_utc: i64,
    ) -> Result<ClaimOutcome, F6DispatcherError> {
        self.claim(418, system, prefix, claim, now_utc)
    }

    pub fn handle_418(
        &mut self,
        system: &str,
        prefix: &[u8],
        claim: F6Claim<'_>,
        now_utc: i64,
    ) -> Result<ClaimOutcome, F6DispatcherError> {
        self.claim_418(system, prefix, claim, now_utc)
    }

    pub fn claim_419(
        &mut self,
        system: &str,
        prefix: &[u8],
        claim: F6Claim<'_>,
        now_utc: i64,
    ) -> Result<ClaimOutcome, F6DispatcherError> {
        self.claim(419, system, prefix, claim, now_utc)
    }

    pub fn handle_419(
        &mut self,
        system: &str,
        prefix: &[u8],
        claim: F6Claim<'_>,
        now_utc: i64,
    ) -> Result<ClaimOutcome, F6DispatcherError> {
        self.claim_419(system, prefix, claim, now_utc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{Admin, Store};
    use crate::f6_runtime::F6Reward;
    use serde_json::{Value, json};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    const DISABLED: &str = include_str!("../../../../server/profiles/f6-events-disabled.json");
    const NOW: i64 = 1_798_761_600;
    static NEXT_DIR: AtomicU64 = AtomicU64::new(1);

    fn policy_json() -> String {
        let mut profile: Value = serde_json::from_str(DISABLED).expect("profile");
        profile["systems"]["CAPass"] = json!({
            "enabled": true,
            "start_utc": "2027-01-01T00:00:00Z",
            "end_utc": "2027-01-02T00:00:00Z",
            "rate_caps": {"per_account_per_hour": 60, "global_per_minute": 600}
        });
        profile.to_string()
    }

    fn runtime() -> (PathBuf, Store, i64) {
        let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("f6-dispatcher-{}-{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir).expect("dir");
        let mut store = Store::open(&dir.join("accounts.sqlite")).expect("store");
        let admin = Admin {
            actor: "test",
            reason: "f6",
        };
        let _serial = crate::accounts::TEST_SERIAL.lock().unwrap();
        let mut player = None;
        for _ in 0..50 {
            match store.create_account(&admin, "f6user", "F6User", b"test-only-password", Some(NOW))
            {
                Ok(created) => {
                    player = Some(created);
                    break;
                }
                Err(crate::accounts::Error::Busy) => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(err) => panic!("player: {err:?}"),
            }
        }
        let player = player.expect("player stayed Busy after retries");
        (dir, store, player.player_id)
    }

    #[test]
    fn default_disabled_is_fail_closed() {
        let dispatcher = F6EventDispatcher::disabled();
        assert_eq!(
            dispatcher.trigger_321(
                "CAPass",
                F6Trigger321 {
                    auxiliary_a: 0,
                    auxiliary_b: 0,
                    event_id: 1,
                    x: 0,
                    y: 0,
                    cells: Vec::new()
                },
                NOW
            ),
            Err(F6DispatcherError::Disabled)
        );
        assert_eq!(
            dispatcher.event_553("CAPass", &[1, 0, 1, 1], NOW),
            Err(F6DispatcherError::Disabled)
        );
    }

    #[test]
    fn pc_room_benefit_is_rejected_at_every_entry_point() {
        let dispatcher = F6EventDispatcher::disabled();
        let trigger = F6Trigger321 {
            auxiliary_a: 0,
            auxiliary_b: 0,
            event_id: 1,
            x: 0,
            y: 0,
            cells: Vec::new(),
        };
        assert_eq!(
            dispatcher.trigger_321("PCRoomBenefit", trigger, NOW),
            Err(F6DispatcherError::ExcludedSystem)
        );
        assert_eq!(
            dispatcher.event_553("PCRoomBenefit", &[1, 0, 1, 1], NOW),
            Err(F6DispatcherError::ExcludedSystem)
        );
    }

    #[test]
    fn trigger_321_produces_174_body() {
        let (dir, store, _player) = runtime();
        let policy = F6EventPolicy::from_json_str(&policy_json()).expect("policy");
        let dispatcher = F6EventDispatcher::new(&store, policy).expect("dispatcher");
        let result = dispatcher
            .trigger_321(
                "CAPass",
                F6Trigger321 {
                    auxiliary_a: 2,
                    auxiliary_b: 9,
                    event_id: 321,
                    x: 40,
                    y: 80,
                    cells: vec![(1, 2)],
                },
                NOW,
            )
            .expect("trigger");
        assert_eq!(result.event_id, 321);
        assert_eq!(result.encode().expect("wire").len(), 14);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn claim_lifecycle_rejects_duplicates() {
        let (dir, store, player_id) = runtime();
        let policy = F6EventPolicy::from_json_str(&policy_json()).expect("policy");
        let mut dispatcher = F6EventDispatcher::new(&store, policy).expect("dispatcher");
        let prefix = Lobby418PrefixCandidate {
            kind: 1,
            param: 1,
            value: 2,
        }
        .encode_prefix()
        .expect("prefix");
        let claim = F6Claim {
            key: "claim-1",
            system: "CAPass",
            player_id,
            reward: F6Reward::Lucci { amount: 10 },
        };
        assert_eq!(
            dispatcher.claim_418("CAPass", &prefix, claim, NOW),
            Ok(ClaimOutcome::Granted)
        );
        assert_eq!(
            dispatcher.claim_419("CAPass", &prefix, claim, NOW),
            Ok(ClaimOutcome::Replayed)
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}

use crate::f6_runtime::F6Reward;
use kr_wire::kr00967::{
    f6_events::{
        FishingReply651, MagicBookReply, MagicBookReplyKind, MagicMarketError673, SeasonalBuffer,
        SeasonalBufferRoute,
    },
    f6_triggers::SeasonalRequest,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum F6SeasonalReply {
    CAPass(SeasonalBuffer),
    MagicMarket(SeasonalBuffer),
    MagicMarketError(MagicMarketError673),
    MagicBook(MagicBookReplyKind, MagicBookReply),
    Fishing(FishingReply651),
}

#[derive(Debug, PartialEq, Eq)]
pub struct F6SeasonalPacket {
    pub opcode: u32,
    pub body: Vec<u8>,
}

impl F6SeasonalReply {
    fn encode_for(self, request: &SeasonalRequest) -> Result<F6SeasonalPacket, F6DispatcherError> {
        use SeasonalBufferRoute::{CAPassReply, MagicMarketReply};
        let (opcode, body) = match (self, request) {
            (Self::CAPass(reply), SeasonalRequest::CAPass(_)) => {
                (CAPassReply.opcode(), reply.encode(CAPassReply))
            }
            (Self::MagicMarket(reply), SeasonalRequest::MagicMarket(_)) => {
                (MagicMarketReply.opcode(), reply.encode(MagicMarketReply))
            }
            (Self::MagicMarketError(reply), SeasonalRequest::MagicMarket(_)) => {
                (MagicMarketError673::OPCODE, reply.encode())
            }
            (
                Self::MagicBook(kind, reply),
                SeasonalRequest::MagicBookOpen { .. }
                | SeasonalRequest::MagicBookQuery { .. }
                | SeasonalRequest::MagicBookFilter { .. },
            ) => (kind.opcode(), reply.encode(kind)),
            (
                Self::Fishing(reply),
                SeasonalRequest::FishingStart { .. } | SeasonalRequest::FishingActor { .. },
            ) => (FishingReply651::OPCODE, reply.encode()),
            _ => return Err(F6DispatcherError::InvalidTrigger),
        };
        Ok(F6SeasonalPacket {
            opcode,
            body: body.map_err(|_| F6DispatcherError::Wire)?,
        })
    }
}

#[derive(Clone, Copy)]
pub struct F6SeasonalSession {
    pub player_id: i64,
    pub profile: u8,
    pub now_utc: i64,
}

/// Rewards and idempotency keys come from trusted seasonal rules. In
/// particular a tag, actor key or counted buffer is not a claim identifier.
pub struct F6SeasonalAward<'a> {
    pub key: &'a str,
    pub reward: F6Reward<'a>,
}

#[derive(Default)]
pub struct F6SeasonalPlan<'a> {
    pub replies: Vec<F6SeasonalReply>,
    pub award: Option<F6SeasonalAward<'a>>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct F6SeasonalOutcome {
    pub packets: Vec<F6SeasonalPacket>,
    pub claim: Option<ClaimOutcome>,
}

fn seasonal_system(opcode: u32) -> Option<&'static str> {
    Some(match opcode {
        668 => "CAPass",
        667 => "MagicMarket",
        576 | 607 | 608 => "magic-book-market",
        664 => "Câu cá",
        549 => "attendance",
        216 => "LuckyCard",
        _ => return None,
    })
}

fn require_seasonal_policy(
    runtime: &F6EventRuntime<'_>,
    system: &str,
    now_utc: i64,
) -> Result<(), F6DispatcherError> {
    runtime
        .authorize_ui(system, now_utc)
        .map_err(|error| match error {
            QuotaRejection::Disabled => F6DispatcherError::Disabled,
            error => F6DispatcherError::Policy(error),
        })
}

impl F6EventDispatcher<'_> {
    /// Dispatch a measured C→S envelope on behalf of an authenticated player.
    /// The handler supplies a side-effect-free plan: opaque nested bytes must
    /// come from a separately verified server implementation. All responses
    /// are encoded before applying the optional quota/ledger transaction.
    pub fn dispatch_seasonal<'a>(
        &mut self,
        session: F6SeasonalSession,
        opcode: u32,
        body: &[u8],
        plan: impl FnOnce(&SeasonalRequest) -> Result<F6SeasonalPlan<'a>, F6DispatcherError>,
    ) -> Result<F6SeasonalOutcome, F6DispatcherError> {
        let mut system = seasonal_system(opcode).ok_or(F6DispatcherError::InvalidSystem)?;
        let runtime = self.runtime.as_mut().ok_or(F6DispatcherError::Disabled)?;
        require_seasonal_policy(runtime, system, session.now_utc)?;
        let request = SeasonalRequest::decode(opcode, body).map_err(|_| F6DispatcherError::Wire)?;
        if session.player_id <= 0
            || session.profile > 1
            || matches!(&request, SeasonalRequest::MagicBookOpen { profile, .. } if *profile != session.profile)
        {
            return Err(F6DispatcherError::InvalidTrigger);
        }
        let may_award = match &request {
            SeasonalRequest::CAPass(packet) => matches!(packet.tag, 2 | 3),
            SeasonalRequest::MagicMarket(packet) if packet.tag == 4 => {
                system = "magic-market-craft";
                require_seasonal_policy(runtime, system, session.now_utc)?;
                true
            }
            _ => false,
        };
        let F6SeasonalPlan { replies, award } = plan(&request)?;
        if replies.len() > 8 || (award.is_some() && !may_award) {
            return Err(F6DispatcherError::InvalidTrigger);
        }
        let packets = replies
            .into_iter()
            .map(|reply| reply.encode_for(&request))
            .collect::<Result<Vec<_>, _>>()?;
        let claim = award
            .map(|award| {
                runtime
                    .claim(
                        F6Claim {
                            system,
                            player_id: session.player_id,
                            key: award.key,
                            reward: award.reward,
                        },
                        session.now_utc,
                    )
                    .map_err(F6DispatcherError::Claim)
            })
            .transpose()?;
        Ok(F6SeasonalOutcome { packets, claim })
    }
}
