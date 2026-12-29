//! Server-side temporal gates and state machine for active battle items.
//!
//! All durations and transition rules in this module are **`source=emu_choice`**
//! (`status=candidate` or `design`) aligned with BnbEmu / `CA.exe` analysis
//! until each value is confirmed by a KR 00967 runtime capture.
//!
//! Compatibility note:
//! - Existing LANBoom wire/charge contracts (`pickups::Policy`, `life_actions::Policy`)
//!   remain authoritative when `Room::emu_item_timing` is `false`.
//! - When `Room::emu_item_timing` is `true` (full-game runtime), re-activation
//!   lockouts (shield overlap, spring airborne, dart cooldown, release lock) are
//!   additionally enforced here without changing any KR 00967 opcode or payload.
use std::time::{Duration, Instant};

/// Arm flame damage window (`source=emu_choice`, `status=candidate`, BnbEmu `DEFAULT_FLAME_WINDOW_MS`).
#[allow(dead_code)]
pub(crate) const FLAME_WINDOW_MS: u64 = 570;
/// Center flame base duration at power 1 (`source=emu_choice`, `status=candidate`, 9 frames * 30 ms).
#[allow(dead_code)]
pub(crate) const CENTER_FLAME_BASE_MS: u64 = 270;
/// Fallback destroyed-box `Broken` collision duration (`source=emu_choice`, `status=candidate`, 12 frames * 30 ms).
pub(crate) const DEFAULT_BOX_BREAK_MS: u64 = 360;
/// `ItemSuperMan` full-stats buff duration (`source=emu_choice`, `status=candidate`, 144 frames * 30 ms).
#[allow(dead_code)]
pub(crate) const SUPERMAN_DURATION_MS: u64 = 4_320;
/// Vehicle mount animation lock (`source=emu_choice`, `status=candidate`, BnbEmu `DEFAULT_MOUNT_LOCK_MS`).
pub(crate) const MOUNT_LOCK_MS: u64 = 450;
/// Vehicle dismount animation lock (`source=emu_choice`, `status=candidate`, BnbEmu `DEFAULT_DISMOUNT_LOCK_MS`).
pub(crate) const DISMOUNT_LOCK_MS: u64 = 1_500;
/// Slow movement cadence inside a bubble (`source=emu_choice`, `status=candidate`, 1 px / 60 ms).
#[allow(dead_code)]
pub(crate) const TRAPPED_MOVE_TICK_MS: u64 = 60;
/// Minimum bubble touch overlap area (`source=emu_choice`, `status=candidate`, `40x40` boxes -> `400 px^2`).
#[allow(dead_code)]
pub(crate) const TOUCH_MIN_OVERLAP_AREA_PX2: i32 = 400;

/// Center flame duration scaling with bomb power (`270 ms` at power 1, `+30 ms` per power, cap `540 ms`).
/// Matches BnbEmu `docs/client/physics.md` (`FireC01..10`). `source=emu_choice`, `status=candidate`.
#[allow(dead_code)]
pub(crate) fn center_flame_ms(power: u8) -> u64 {
    CENTER_FLAME_BASE_MS + u64::from(power.clamp(1, 10) - 1) * CLIENT_TICK_MS
}

/// Check if two `40x40` actor boxes meet BnbEmu's `>= 400 px^2` bubble-touch overlap rule.
/// `source=emu_choice`, `status=candidate` (`CA.exe 0x0054E4EC`).
#[allow(dead_code)]
pub(crate) fn is_bubble_touch_overlap(ax: i32, ay: i32, bx: i32, by: i32) -> bool {
    let ow = (CELL_PX - (ax - bx).abs()).max(0);
    let oh = (CELL_PX - (ay - by).abs()).max(0);
    ow * oh >= TOUCH_MIN_OVERLAP_AREA_PX2
}
/// Bubble trap auto-pop timeout (`source=emu_choice`, `status=candidate`, BnbEmu `DEFAULT_TRAPPED_TIMEOUT_MS`).
#[allow(dead_code)]
pub(crate) const TRAPPED_TIMEOUT_MS: u64 = 7_000;
/// Initial bubble touch protection lock (`source=emu_choice`, `status=candidate`, BnbEmu `bubbleTouchLockMs`).
#[allow(dead_code)]
pub(crate) const BUBBLE_TOUCH_LOCK_MS: u64 = 840;
/// Post-rescue invulnerability for self-needle / couple rescue (`source=emu_choice`, `status=candidate`, 33 frames).
pub(crate) const RESCUE_INVULN_MS: u64 = 990;
/// Post-rescue release animation lock (`source=emu_choice`, `status=candidate`, 16 frames).
/// Blocks Dart, Spring, Shield, and bomb placement until expired.
pub(crate) const RELEASE_ANIM_LOCK_MS: u64 = 480;
/// Dart throw cooldown (`source=emu_choice`, `status=candidate`, BnbEmu `dartCooldownMs`).
pub(crate) const DART_COOLDOWN_MS: u64 = 250;
/// Shield active duration (`source=emu_choice`, `status=candidate`, BnbEmu `DEFAULT_SHIELD_DURATION_MS`).
pub(crate) const SHIELD_DURATION_MS: u64 = 2_000;
/// Shield hit flash window (`source=emu_choice`, `status=candidate`, BnbEmu `DEFAULT_SHIELD_FLASH_MS`).
pub(crate) const SHIELD_FLASH_MS: u64 = 1_000;
/// Client tick duration in ms used for Spring jump arc (`source=emu_choice`, `status=candidate`).
pub(crate) const CLIENT_TICK_MS: u64 = 30;
/// Grid cell pixel width/height (`source=kr_static`, `status=confirmed`).
pub(crate) const CELL_PX: i32 = 40;

/// Compute Spring airborne duration from launch pixels to target cell.
/// Matches BnbEmu `tryUseSpring` (`sub_45D1D9` 7 px / 30 ms tick, `sub_45D572` +2 ticks for UP).
/// `source=emu_choice`, `status=candidate`.
pub(crate) fn spring_duration_ms(
    from_x: u16,
    from_y: u16,
    dst_row: u8,
    dst_col: u8,
    dir: u8,
) -> u64 {
    let dst_x = i32::from(dst_col) * CELL_PX;
    let dst_y = i32::from(dst_row) * CELL_PX + (CELL_PX - 1);
    let dist_px = (dst_x - i32::from(from_x))
        .abs()
        .max((dst_y - i32::from(from_y)).abs());
    let base_ticks = (dist_px.max(0) as u64).div_ceil(7);
    let total_ticks = base_ticks.max(1) + u64::from(dir == 1) * 2;
    total_ticks * CLIENT_TICK_MS
}

/// Recorded server-side result of a validated Dart throw ray (`source=emu_choice`, `status=candidate`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DartRecord {
    pub origin_row: u8,
    pub origin_col: u8,
    pub dir: u8,
    pub range_px: u16,
    pub hit_bomb_id: Option<u16>,
    pub at: Instant,
}

/// Pending airborne Spring jump awaiting landing snap (`source=emu_choice`, `status=candidate`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PendingSpring {
    pub dst_row: u8,
    pub dst_col: u8,
    pub until: Instant,
}

/// Reason a rescue window was applied (`source=emu_choice`, `status=candidate`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RescueKind {
    /// Self-needle (`127/sub0`): grants 990 ms invulnerability + 480 ms release lock.
    SelfNeedle,
    /// Couple rescue (reserved): grants 990 ms invulnerability + 480 ms release lock.
    #[allow(dead_code)]
    Couple,
    /// Teammate touch rescue (`127/sub18`): 480 ms release lock only, NO invulnerability
    /// (aligned with BnbEmu `rescueActor(..., grantInvuln = false)`).
    TeammateTouch,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    shield_until: Option<Instant>,
    shield_flash_until: Option<Instant>,
    shield_hit: bool,
    dart_last_used: Option<Instant>,
    last_dart: Option<DartRecord>,
    spring: Option<PendingSpring>,
    landed_cell: Option<(u8, u8)>,
    rescue_invuln_until: Option<Instant>,
    release_lock_until: Option<Instant>,
    superman_until: Option<Instant>,
    mount_lock_until: Option<Instant>,
    dismount_lock_until: Option<Instant>,
}

impl State {
    /// Reset all active item timers and pending states on round start/end.
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    // ---- Dart (`source=emu_choice`, `status=candidate`) ----

    pub(crate) fn dart_ready(&self, now: Instant) -> bool {
        self.dart_last_used.is_none_or(|last| {
            now.saturating_duration_since(last) >= Duration::from_millis(DART_COOLDOWN_MS)
        })
    }

    pub(crate) fn record_dart(
        &mut self,
        now: Instant,
        origin_row: u8,
        origin_col: u8,
        dir: u8,
        range_px: u16,
        hit_bomb_id: Option<u16>,
    ) {
        self.dart_last_used = Some(now);
        self.last_dart = Some(DartRecord {
            origin_row,
            origin_col,
            dir,
            range_px,
            hit_bomb_id,
            at: now,
        });
    }

    #[cfg(test)]
    pub(crate) fn last_dart(&self) -> Option<DartRecord> {
        self.last_dart
    }

    // ---- Spring (`source=emu_choice`, `status=candidate`) ----

    pub(crate) fn spring_airborne(&self, now: Instant) -> bool {
        self.spring.is_some_and(|pending| now < pending.until)
    }

    pub(crate) fn spring_ready(&self, now: Instant) -> bool {
        !self.spring_airborne(now)
    }

    pub(crate) fn mark_spring(&mut self, now: Instant, dst_row: u8, dst_col: u8, duration_ms: u64) {
        self.spring = Some(PendingSpring {
            dst_row,
            dst_col,
            until: now + Duration::from_millis(duration_ms),
        });
        self.landed_cell = None;
    }

    /// Finalize an airborne Spring jump once `now >= until`, snapping the
    /// actor's recorded position to `(dst_row, dst_col)` for collision/pickup.
    pub(crate) fn poll_spring_landing(&mut self, now: Instant) -> Option<(u8, u8)> {
        let pending = self.spring?;
        if now < pending.until {
            return None;
        }
        self.spring = None;
        let cell = (pending.dst_row, pending.dst_col);
        self.landed_cell = Some(cell);
        Some(cell)
    }

    #[cfg(test)]
    pub(crate) fn landed_cell(&self) -> Option<(u8, u8)> {
        self.landed_cell
    }

    // ---- Shield (`source=emu_choice`, `status=candidate`) ----

    pub(crate) fn shield_active(&self, now: Instant) -> bool {
        self.shield_until.is_some_and(|until| now < until)
    }

    pub(crate) fn shield_ready(&self, now: Instant) -> bool {
        !self.shield_active(now)
    }

    #[cfg(test)]
    pub(crate) fn shield_flash_active(&self, now: Instant) -> bool {
        self.shield_flash_until.is_some_and(|until| now < until)
    }

    #[cfg(test)]
    pub(crate) fn shield_hit_consumed(&self) -> bool {
        self.shield_hit
    }

    pub(crate) fn activate_shield(&mut self, now: Instant) {
        self.shield_until = Some(now + Duration::from_millis(SHIELD_DURATION_MS));
        self.shield_flash_until = Some(now + Duration::from_millis(SHIELD_FLASH_MS));
        self.shield_hit = false;
    }

    /// Absorb a flame hit while shield is active. On the first hit, shrinks the
    /// remaining shield lifetime to at most `SHIELD_FLASH_MS` without consuming
    /// an extra charge or spawning a trap.
    pub(crate) fn absorb_flame(&mut self, now: Instant) -> bool {
        let Some(until) = self.shield_until else {
            return false;
        };
        if now >= until {
            self.shield_until = None;
            self.shield_flash_until = None;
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

    // ---- Rescue / Release lock (`source=emu_choice`, `status=candidate`) ----

    pub(crate) fn mark_rescue_kind(&mut self, now: Instant, kind: RescueKind) {
        self.release_lock_until = Some(now + Duration::from_millis(RELEASE_ANIM_LOCK_MS));
        match kind {
            RescueKind::SelfNeedle | RescueKind::Couple => {
                self.rescue_invuln_until = Some(now + Duration::from_millis(RESCUE_INVULN_MS));
            }
            RescueKind::TeammateTouch => {
                // BnbEmu does not grant invulnerability on teammate touch rescue.
                self.rescue_invuln_until = None;
            }
        }
    }

    pub(crate) fn rescue_invulnerable(&self, now: Instant) -> bool {
        self.rescue_invuln_until.is_some_and(|until| now < until)
    }

    pub(crate) fn release_locked(&self, now: Instant) -> bool {
        self.release_lock_until.is_some_and(|until| now < until)
    }

    /// True when the actor cannot use Dart, Spring, Shield, or place a bomb
    /// (`source=emu_choice`, `status=candidate`).
    pub(crate) fn action_locked(&self, now: Instant) -> bool {
        self.release_locked(now)
            || self.spring_airborne(now)
            || self.mount_locked(now)
            || self.dismount_locked(now)
    }

    // ---- Superman & Vehicle locks (`source=emu_choice`, `status=candidate`) ----

    #[allow(dead_code)]
    pub(crate) fn activate_superman(&mut self, now: Instant) {
        self.superman_until = Some(now + Duration::from_millis(SUPERMAN_DURATION_MS));
    }

    #[allow(dead_code)]
    pub(crate) fn superman_active(&self, now: Instant) -> bool {
        self.superman_until.is_some_and(|until| now < until)
    }

    pub(crate) fn mark_mount(&mut self, now: Instant) {
        self.mount_lock_until = Some(now + Duration::from_millis(MOUNT_LOCK_MS));
    }

    pub(crate) fn mount_locked(&self, now: Instant) -> bool {
        self.mount_lock_until.is_some_and(|until| now < until)
    }

    pub(crate) fn mark_dismount(&mut self, now: Instant) {
        self.dismount_lock_until = Some(now + Duration::from_millis(DISMOUNT_LOCK_MS));
    }

    pub(crate) fn dismount_locked(&self, now: Instant) -> bool {
        self.dismount_lock_until.is_some_and(|until| now < until)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dart_cooldown_and_record_are_monotonic() {
        let start = Instant::now();
        let mut state = State::default();
        assert!(state.dart_ready(start));
        state.record_dart(start, 4, 4, 2, 120, Some(7));
        assert!(!state.dart_ready(start + Duration::from_millis(DART_COOLDOWN_MS - 1)));
        assert!(state.dart_ready(start + Duration::from_millis(DART_COOLDOWN_MS)));
        let rec = state.last_dart().expect("dart record");
        assert_eq!(rec.hit_bomb_id, Some(7));
        assert_eq!((rec.origin_row, rec.origin_col, rec.range_px), (4, 4, 120));
        state.reset();
        assert!(state.last_dart().is_none());
        assert!(state.dart_ready(start));
    }

    #[test]
    fn spring_duration_lock_landing_snap_and_reset() {
        let start = Instant::now();
        let mut state = State::default();
        // Horizontal 2-cell jump (80 px): ceil(80 / 7) = 12 ticks * 30 ms = 360 ms.
        let horiz_ms = spring_duration_ms(40, 80, 2, 3, 2);
        assert!(horiz_ms >= 360);
        // Upward jump adds 2 extra ticks (+60 ms) for the same distance.
        let up_ms = spring_duration_ms(40, 119, 0, 1, 1);
        assert_eq!(up_ms, spring_duration_ms(40, 119, 0, 1, 3) + 60);

        state.mark_spring(start, 5, 7, 300);
        assert!(state.spring_airborne(start));
        assert!(!state.spring_ready(start + Duration::from_millis(299)));
        assert!(state.action_locked(start + Duration::from_millis(299)));
        assert_eq!(
            state.poll_spring_landing(start + Duration::from_millis(299)),
            None
        );
        assert!(state.landed_cell().is_none());

        assert!(state.spring_ready(start + Duration::from_millis(300)));
        assert_eq!(
            state.poll_spring_landing(start + Duration::from_millis(300)),
            Some((5, 7))
        );
        assert_eq!(state.landed_cell(), Some((5, 7)));
        // Landing event fires once.
        assert_eq!(
            state.poll_spring_landing(start + Duration::from_millis(301)),
            None
        );

        state.reset();
        assert!(!state.spring_airborne(start));
        assert!(state.landed_cell().is_none());
    }

    #[test]
    fn shield_hit_shrinks_once_expires_and_resets() {
        let start = Instant::now();
        let mut state = State::default();
        state.activate_shield(start);
        assert!(state.shield_active(start));
        assert!(!state.shield_ready(start + Duration::from_millis(100)));
        assert!(!state.shield_hit_consumed());

        // First hit at +500 ms shrinks remaining window from 2000 ms to 1500 ms (500 + 1000).
        assert!(state.absorb_flame(start + Duration::from_millis(500)));
        assert!(state.shield_hit_consumed());
        assert!(state.shield_flash_active(start + Duration::from_millis(1_499)));
        // Second hit inside flash window is absorbed without extending the window.
        assert!(state.absorb_flame(start + Duration::from_millis(1_400)));
        assert!(!state.absorb_flame(start + Duration::from_millis(1_501)));
        assert!(state.shield_ready(start + Duration::from_millis(1_501)));

        // Unhit shield expires at full 2000 ms.
        state.activate_shield(start);
        assert!(state.shield_active(start + Duration::from_millis(1_999)));
        assert!(!state.absorb_flame(start + Duration::from_millis(2_000)));
        assert!(state.shield_ready(start + Duration::from_millis(2_000)));

        // Round reset clears active shield immediately.
        state.activate_shield(start);
        state.reset();
        assert!(!state.shield_active(start));
        assert!(state.shield_ready(start));
    }

    #[test]
    fn rescue_invulnerability_applies_only_to_self_needle_and_couple_rescue() {
        let start = Instant::now();
        let mut state = State::default();

        // Self-needle: 990 ms invuln + 480 ms release lock.
        state.mark_rescue_kind(start, RescueKind::SelfNeedle);
        assert!(state.rescue_invulnerable(start + Duration::from_millis(989)));
        assert!(!state.rescue_invulnerable(start + Duration::from_millis(990)));
        assert!(state.release_locked(start + Duration::from_millis(479)));
        assert!(!state.release_locked(start + Duration::from_millis(480)));
        assert!(state.action_locked(start + Duration::from_millis(100)));

        // Couple rescue: 990 ms invuln + 480 ms release lock.
        state.reset();
        state.mark_rescue_kind(start, RescueKind::Couple);
        assert!(state.rescue_invulnerable(start + Duration::from_millis(989)));
        assert!(state.release_locked(start + Duration::from_millis(479)));

        // Teammate touch rescue: NO invulnerability, 480 ms release lock only.
        state.reset();
        state.mark_rescue_kind(start, RescueKind::TeammateTouch);
        assert!(!state.rescue_invulnerable(start));
        assert!(!state.rescue_invulnerable(start + Duration::from_millis(100)));
        assert!(state.release_locked(start + Duration::from_millis(479)));
        assert!(!state.release_locked(start + Duration::from_millis(480)));

        state.reset();
        assert!(!state.rescue_invulnerable(start));
        assert!(!state.release_locked(start));
    }

    #[test]
    fn center_flame_bubble_touch_superman_and_vehicle_locks() {
        assert_eq!(center_flame_ms(1), 270);
        assert_eq!(center_flame_ms(2), 300);
        assert_eq!(center_flame_ms(10), 540);
        assert_eq!(center_flame_ms(15), 540);

        // 40x40 boxes: dx=30, dy=0 -> 10*40=400 (touch); dx=31, dy=0 -> 9*40=360 (no touch).
        assert!(is_bubble_touch_overlap(0, 0, 30, 0));
        assert!(!is_bubble_touch_overlap(0, 0, 31, 0));
        // Diagonal 20,20 -> 20*20=400 (touch); 21,20 -> 19*20=380 (no touch).
        assert!(is_bubble_touch_overlap(0, 0, 20, 20));
        assert!(!is_bubble_touch_overlap(0, 0, 21, 20));

        let start = Instant::now();
        let mut state = State::default();
        state.activate_superman(start);
        assert!(state.superman_active(start + Duration::from_millis(4_319)));
        assert!(!state.superman_active(start + Duration::from_millis(4_320)));

        state.mark_mount(start);
        assert!(state.mount_locked(start + Duration::from_millis(449)));
        assert!(state.action_locked(start + Duration::from_millis(449)));
        assert!(!state.mount_locked(start + Duration::from_millis(450)));

        state.mark_dismount(start);
        assert!(state.dismount_locked(start + Duration::from_millis(1_499)));
        assert!(state.action_locked(start + Duration::from_millis(1_499)));
        assert!(!state.dismount_locked(start + Duration::from_millis(1_500)));

        state.reset();
        assert!(!state.superman_active(start));
        assert!(!state.mount_locked(start));
        assert!(!state.dismount_locked(start));
    }
}
