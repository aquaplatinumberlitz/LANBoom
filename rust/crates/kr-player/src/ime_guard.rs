//! Infer chat mode from key edges in the focused game window.
#![deny(unsafe_code)]

#[derive(Default)]
pub(crate) struct ChatInputState {
    chatting: bool,
    focused: bool,
    enter_down: bool,
}

impl ChatInputState {
    /// Return whether IME input should be allowed in the current sample.
    pub(crate) fn update(&mut self, focused: bool, enter_down: bool, escape_down: bool) -> bool {
        if !focused || !self.focused || escape_down {
            self.chatting = false;
        } else if enter_down && !self.enter_down {
            self.chatting = !self.chatting;
        }
        self.focused = focused;
        self.enter_down = enter_down;
        self.chatting
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_toggles_chat_once_per_press_and_escape_closes_it() {
        let mut state = ChatInputState::default();
        assert!(!state.update(true, false, false));
        assert!(state.update(true, true, false));
        assert!(state.update(true, true, false));
        assert!(state.update(true, false, false));
        assert!(!state.update(true, true, false));
        state.update(true, false, false);
        assert!(state.update(true, true, false));
        assert!(!state.update(true, true, true));
        assert!(!state.update(true, true, false));
    }

    #[test]
    fn focus_loss_resets_chat_and_ignores_enter_held_when_returning() {
        let mut state = ChatInputState::default();
        assert!(!state.update(true, true, false));
        state.update(true, false, false);
        assert!(state.update(true, true, false));
        assert!(!state.update(false, false, false));
        assert!(!state.update(false, true, false));
        assert!(!state.update(true, true, false));
        state.update(true, false, false);
        assert!(state.update(true, true, false));
    }
}
