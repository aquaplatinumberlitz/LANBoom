//! Plaza Pond Fishing (`CFishingMan` `C->S 664 tag 0..2/4` <-> `S->C 651 tag 0..8`)
//! state machine for `CLobbySquareStage` (`LobbySquare01`).
#![deny(unsafe_code)]

use kr_wire::kr00967::f2_special::{
    FISHING_BASIC_ROD_SYS_ID, FISHING_DEFAULT_FISH_SYS_ID, FISHING_EVT_OPCODE,
    FISHING_PASTE_BAIT_SYS_ID, FishingEvt651, FishingReq664,
};
use std::io;
use std::time::{Duration, Instant};

pub const FISHING_BITE_DELAY: Duration = Duration::from_millis(2_000);
pub const FISHING_ESCAPE_DELAY: Duration = Duration::from_secs(12);
pub const FISHING_CATCH_LUCCI_REWARD: u64 = 500;

#[derive(Clone, Debug)]
struct ActiveCast {
    cast_at: Instant,
    bite_sent: bool,
}

#[derive(Clone, Debug)]
pub struct PlazaFishingState {
    bait_remain: u32,
    active: Option<ActiveCast>,
}

impl Default for PlazaFishingState {
    fn default() -> Self {
        Self {
            bait_remain: 200,
            active: None,
        }
    }
}

#[derive(Debug, Default)]
pub struct FishingOutcome {
    /// `(opcode, payload)` replies to send on the active stream.
    pub replies: Vec<(u32, Vec<u8>)>,
    /// Lucci reward earned when a fish is caught (`tag 8`).
    pub lucci_earned: u64,
    pub fish_caught: bool,
}

impl PlazaFishingState {
    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    pub fn on_request_664(&mut self, body: &[u8], now: Instant) -> io::Result<FishingOutcome> {
        let req = FishingReq664::decode(body)?;
        let mut outcome = FishingOutcome::default();
        match req {
            FishingReq664::Start {
                slot,
                rod_sys_id,
                bait_sys_id,
                cork_x,
                cork_y,
                dir,
                ..
            } => {
                let effective_rod = if rod_sys_id == 0 {
                    FISHING_BASIC_ROD_SYS_ID
                } else {
                    rod_sys_id
                };
                let effective_bait = if bait_sys_id == 0 {
                    FISHING_PASTE_BAIT_SYS_ID
                } else {
                    bait_sys_id
                };
                self.bait_remain = self.bait_remain.saturating_sub(1).max(1);
                self.active = Some(ActiveCast {
                    cast_at: now,
                    bite_sent: false,
                });
                outcome.replies.push((
                    FISHING_EVT_OPCODE,
                    FishingEvt651::SpawnCast {
                        slot,
                        rod_sys_id: effective_rod,
                        bait_sys_id: effective_bait,
                        bait_remain: self.bait_remain,
                        cork_x,
                        cork_y,
                        dir: dir.min(3),
                        state: 1,
                    }
                    .encode()?,
                ));
            }
            FishingReq664::CancelCast { .. } => {
                self.active = None;
                outcome
                    .replies
                    .push((FISHING_EVT_OPCODE, FishingEvt651::Cancel.encode()?));
            }
            FishingReq664::PullRod { .. } => {
                if let Some(cast) = self.active.take() {
                    if cast.bite_sent || now.duration_since(cast.cast_at) >= FISHING_BITE_DELAY {
                        outcome.fish_caught = true;
                        outcome.lucci_earned = FISHING_CATCH_LUCCI_REWARD;
                        outcome.replies.push((
                            FISHING_EVT_OPCODE,
                            FishingEvt651::FishCaught {
                                fish_sys_id: FISHING_DEFAULT_FISH_SYS_ID,
                                reward_kind: 1,
                                size_units: 350,
                                extra: FISHING_CATCH_LUCCI_REWARD as u32,
                                auto_continue: 0,
                            }
                            .encode()?,
                        ));
                    } else {
                        outcome.replies.push((
                            FISHING_EVT_OPCODE,
                            FishingEvt651::CatchFail {
                                fail_code: 1,
                                auto_restart: 0,
                            }
                            .encode()?,
                        ));
                        outcome
                            .replies
                            .push((FISHING_EVT_OPCODE, FishingEvt651::Cancel.encode()?));
                    }
                } else {
                    outcome
                        .replies
                        .push((FISHING_EVT_OPCODE, FishingEvt651::Cancel.encode()?));
                }
            }
            FishingReq664::BoardQuery { .. } => {}
        }
        Ok(outcome)
    }

    pub fn poll_timer(&mut self, now: Instant) -> io::Result<Vec<(u32, Vec<u8>)>> {
        let Some(cast) = self.active.as_mut() else {
            return Ok(Vec::new());
        };
        let elapsed = now.duration_since(cast.cast_at);
        if !cast.bite_sent && elapsed >= FISHING_BITE_DELAY {
            cast.bite_sent = true;
            return Ok(vec![(
                FISHING_EVT_OPCODE,
                FishingEvt651::FishBite { bite_state: 0 }.encode()?,
            )]);
        }
        if cast.bite_sent && elapsed >= FISHING_ESCAPE_DELAY {
            self.active = None;
            return Ok(vec![
                (
                    FISHING_EVT_OPCODE,
                    FishingEvt651::CatchFail {
                        fail_code: 1,
                        auto_restart: 0,
                    }
                    .encode()?,
                ),
                (FISHING_EVT_OPCODE, FishingEvt651::Cancel.encode()?),
            ]);
        }
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plaza_fishing_cast_bite_and_pull_earns_lucci() {
        let mut fishing = PlazaFishingState::default();
        let t0 = Instant::now();
        let cast_req = FishingReq664::Start {
            slot: 0,
            rod_sys_id: FISHING_BASIC_ROD_SYS_ID,
            bait_sys_id: FISHING_PASTE_BAIT_SYS_ID,
            player_x: 360,
            player_y: 300,
            dir: 2,
            cork_x: 400,
            cork_y: 300,
        }
        .encode()
        .unwrap();

        let cast_out = fishing.on_request_664(&cast_req, t0).unwrap();
        assert_eq!(cast_out.replies.len(), 1);
        assert_eq!(cast_out.replies[0].0, FISHING_EVT_OPCODE);
        assert_eq!(
            kr_wire::read_uint(&cast_out.replies[0].1[..4], kr_wire::Width::U32).unwrap(),
            4
        );
        assert!(
            fishing
                .poll_timer(t0 + Duration::from_millis(500))
                .unwrap()
                .is_empty()
        );

        let bite = fishing
            .poll_timer(t0 + Duration::from_millis(2_100))
            .unwrap();
        assert_eq!(bite.len(), 1);
        assert_eq!(bite[0].1.len(), 5); // tag 7 + u8(0)

        let pull_req = FishingReq664::PullRod { slot: 0 }.encode().unwrap();
        let catch_out = fishing
            .on_request_664(&pull_req, t0 + Duration::from_millis(2_500))
            .unwrap();
        assert!(catch_out.fish_caught);
        assert_eq!(catch_out.lucci_earned, FISHING_CATCH_LUCCI_REWARD);
        assert_eq!(catch_out.replies.len(), 1);
        assert_eq!(
            kr_wire::read_uint(&catch_out.replies[0].1[..4], kr_wire::Width::U32).unwrap(),
            8
        );

        // A repeated pull after a successful catch must not grant a second
        // fish or Lucci reward until a new cast is started.
        let duplicate = fishing
            .on_request_664(&pull_req, t0 + Duration::from_millis(2_600))
            .unwrap();
        assert!(!duplicate.fish_caught);
        assert_eq!(duplicate.lucci_earned, 0);
        assert_eq!(duplicate.replies.len(), 1);
        assert_eq!(
            kr_wire::read_uint(&duplicate.replies[0].1[..4], kr_wire::Width::U32).unwrap(),
            2
        );
    }
}
