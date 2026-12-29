//! Server-side temporal gates for active battle items.
//!
//! These defaults are `emu_choice` values copied from the BnbEmu simulation
//! and remain centralized until each value is confirmed by a KR 00967 capture.
use std::time::{Duration, Instant};

#[allow(dead_code)]
pub(crate) const FLAME_WINDOW_MS: u64 = 570;
#[allow(dead_code)]
pub(crate) const TRAPPED_TIMEOUT_MS: u64 = 7_000;
#[allow(dead_code)]
pub(crate) const BUBBLE_TOUCH_LOCK_MS: u64 = 840;
pub(crate) const RESCUE_INVULN_MS: u64 = 990;
pub(crate) const RELEASE_ANIM_LOCK_MS: u64 = 480;
pub(crate) const DART_COOLDOWN_MS: u64 = 250;
pub(crate) const SHIELD_DURATION_MS: u64 = 2_000;
pub(crate) const SHIELD_FLASH_MS: u64 = 1_000;

#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    shield_until: Option<Instant>,
    shield_flash_until: Option<Instant>,
    shield_hit: bool,
    dart_last_used: Option<Instant>,
    spring_until: Option<Instant>,
    rescue_invuln_until: Option<Instant>,
    release_lock_until: Option<Instant>,
}

impl State {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn dart_ready(&self, now: Instant) -> bool {
        self.dart_last_used.is_none_or(|last| {
            now.saturating_duration_since(last) >= Duration::from_millis(DART_COOLDOWN_MS)
        })
    }

    pub(crate) fn mark_dart_used(&mut self, now: Instant) {
        self.dart_last_used = Some(now);
    }

    pub(crate) fn spring_ready(&self, now: Instant) -> bool {
        self.spring_until.is_none_or(|until| now >= until)
    }

    pub(crate) fn mark_spring(&mut self, now: Instant, duration_ms: u64) {
        self.spring_until = Some(now + Duration::from_millis(duration_ms));
    }

    pub(crate) fn shield_ready(&self, now: Instant) -> bool {
        self.shield_until.is_none_or(|until| now >= until)
    }

    pub(crate) fn activate_shield(&mut self, now: Instant) {
        self.shield_until = Some(now + Duration::from_millis(SHIELD_DURATION_MS));
        self.shield_flash_until = Some(now + Duration::from_millis(SHIELD_FLASH_MS));
        self.shield_hit = false;
    }

    pub(crate) fn absorb_flame(&mut self, now: Instant) -> bool {
        let Some(until) = self.shield_until else {
            return false;
        };
        if now >= until {
            return false;
        }
        if !self.shield_hit {
            self.shield_hit = true;
            let flash_until = now + Duration::from_millis(SHIELD_FLASH_MS);
            self.shield_flash_until = Some(flash_until);
            self.shield_until = Some(until.min(flash_until));
        }
        true
    }

    pub(crate) fn mark_rescue(&mut self, now: Instant) {
        self.rescue_invuln_until = Some(now + Duration::from_millis(RESCUE_INVULN_MS));
        self.release_lock_until = Some(now + Duration::from_millis(RELEASE_ANIM_LOCK_MS));
    }

    pub(crate) fn rescue_invulnerable(&self, now: Instant) -> bool {
        self.rescue_invuln_until.is_some_and(|until| now < until)
    }

    pub(crate) fn release_locked(&self, now: Instant) -> bool {
        self.release_lock_until.is_some_and(|until| now < until)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dart_cooldown_and_spring_lock_are_monotonic() {
        let start = Instant::now();
        let mut state = State::default();
        assert!(state.dart_ready(start));
        state.mark_dart_used(start);
        assert!(!state.dart_ready(start + Duration::from_millis(DART_COOLDOWN_MS - 1)));
        assert!(state.dart_ready(start + Duration::from_millis(DART_COOLDOWN_MS)));
        state.mark_spring(start, 300);
        assert!(!state.spring_ready(start + Duration::from_millis(299)));
        assert!(state.spring_ready(start + Duration::from_millis(300)));
    }

    #[test]
    fn shield_hit_shrinks_and_rescue_sets_locks() {
        let start = Instant::now();
        let mut state = State::default();
        state.activate_shield(start);
        assert!(state.absorb_flame(start + Duration::from_millis(500)));
        assert!(state.absorb_flame(start + Duration::from_millis(1_400)));
        assert!(!state.absorb_flame(start + Duration::from_millis(1_501)));
        state.mark_rescue(start);
        assert!(state.rescue_invulnerable(start + Duration::from_millis(989)));
        assert!(state.release_locked(start + Duration::from_millis(479)));
        assert!(!state.release_locked(start + Duration::from_millis(480)));
    }
}
