//! `handle_pause` (`0x19e3f`): what Esc and F1 do in a race.

// mm2_fn 0x19e3f  handle_pause
/// What a [`PauseState::update`] edge produced this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseAction {
    /// Nothing changed.
    None,
    /// The race was just paused (the caller then pauses the CD + stops sounds — seams).
    Paused,
    /// The race was just resumed (the caller resumes the CD + replays sfx/music — seams).
    Resumed,
    /// Esc while paused: quit the race back to the menu (`escape_pressed = 1`, `0x19fa8`).
    Quit,
}

/// The pause toggle of `handle_pause` (`0x19e3f`): `paused` (`0x81635`) flips on the **Esc** or
/// **F1** key edge, and **Esc while already paused quits** the race. Per `docs/menus.md`: "Esc in a
/// race opens PAUSE: Esc again quits the race, F1 goes on."
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PauseState {
    /// `paused` (`0x81635`).
    pub paused: bool,
}

impl PauseState {
    /// Apply one frame of input. `esc_edge` / `f1_edge` are the rising edges of Esc (`key_state`
    /// high byte, `0x826a3`) and F1 (`0x17ef1b`, tracked at `0x8163d`).
    ///
    /// - An F1 edge, or an Esc edge while **not** paused, toggles `paused` (`0x19ea2`): pausing
    ///   returns [`PauseAction::Paused`], unpausing [`PauseAction::Resumed`].
    /// - An Esc edge while **already paused** (and no F1) quits (`0x19fa8`): clears `paused` and
    ///   returns [`PauseAction::Quit`].
    ///
    /// The CD/sound work around each transition and the frame-hold spin are seams.
    pub fn update(&mut self, esc_edge: bool, f1_edge: bool) -> PauseAction {
        if (!self.paused && esc_edge) || f1_edge {
            self.paused = !self.paused;
            return if self.paused { PauseAction::Paused } else { PauseAction::Resumed };
        }
        if self.paused && esc_edge {
            self.paused = false;
            return PauseAction::Quit;
        }
        PauseAction::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_toggles_with_esc_and_f1() {
        let mut p = PauseState::default();
        // Esc opens the pause.
        assert_eq!(p.update(true, false), PauseAction::Paused);
        assert!(p.paused);
        // A frame with no edge does nothing.
        assert_eq!(p.update(false, false), PauseAction::None);
        assert!(p.paused);
        // F1 resumes.
        assert_eq!(p.update(false, true), PauseAction::Resumed);
        assert!(!p.paused);
        // F1 from unpaused toggles back to paused (faithful to the code's unconditional F1 edge).
        assert_eq!(p.update(false, true), PauseAction::Paused);
        assert!(p.paused);
    }

    #[test]
    fn esc_while_paused_quits() {
        let mut p = PauseState { paused: true };
        assert_eq!(p.update(true, false), PauseAction::Quit);
        assert!(!p.paused);
    }
}
