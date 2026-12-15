#![cfg(any(target_os = "android", test))]
//! Android may report a valid size later than InitWindow. Only presentation
//! waits for the window. The game loop and its LAN server can still run.
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct WindowState {
    active: bool,
    retry_at: Option<Instant>,
}

impl WindowState {
    pub(super) fn active(&self) -> bool {
        self.active
    }

    pub(super) fn set_active(&mut self, active: bool) {
        if self.active != active {
            self.active = active;
            self.retry_at = None;
        }
    }

    pub(super) fn should_restore(&self, now: Instant, detached: bool) -> bool {
        self.active && detached && self.retry_at.is_none_or(|at| now >= at)
    }

    pub(super) fn size_ready(&mut self, now: Instant, width: u32, height: u32) -> bool {
        let ready = width != 0 && height != 0;
        self.retry_at = (!ready).then(|| now + Duration::from_millis(100));
        ready
    }

    pub(super) fn failed(&mut self, now: Instant) {
        self.retry_at = Some(now + Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suspend_blocks_restore_and_new_window_clears_old_retry() {
        let now = Instant::now();
        let mut state = WindowState::default();
        state.set_active(true);
        state.failed(now);
        state.set_active(false);
        assert!(!state.active());
        assert!(!state.should_restore(now + Duration::from_secs(1), true));
        state.set_active(true);
        assert!(state.should_restore(now, true));
        assert!(!state.should_restore(now, false));
    }

    #[test]
    fn zero_sized_window_and_failed_creation_retry_without_another_resume() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut state = WindowState::default();
        state.set_active(true);
        assert!(!state.size_ready(start, 0, 1080));
        assert!(!state.should_restore(at(99), true));
        assert!(state.should_restore(at(100), true));
        assert!(!state.size_ready(at(100), 2400, 0));
        assert!(state.should_restore(at(200), true));
        assert!(state.size_ready(at(200), 2400, 1080));
        state.failed(at(200));
        state.set_active(true);
        assert!(!state.should_restore(at(699), true));
        assert!(state.should_restore(at(700), true));
        assert!(state.size_ready(at(700), 2400, 1080));
        state.set_active(true);
        assert!(!state.should_restore(at(701), false));
    }
}
