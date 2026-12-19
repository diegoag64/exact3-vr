//! Platform-neutral button latches shared by OpenXR and the desktop simulator.
use exact_game_xr::{XrButton, XrController};

// Synthetic releases during tracking or focus loss cannot rearm a press.
// Require an observed up sample per button, independently for each hand.
pub(crate) struct Buttons(pub(crate) [u32; 2]);

impl Default for Buttons {
    fn default() -> Self {
        // A session can enter FOCUSED before its first action sample.
        Self([u32::MAX; 2])
    }
}

impl Buttons {
    pub(crate) fn interrupt(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn filter(&mut self, i: usize, hand: &mut XrController, observed: u32) {
        let valid = if hand.active && hand.tracked {
            observed
        } else {
            0
        };
        self.0[i] = (self.0[i] & hand.buttons) | !valid;
        self.mask(i, hand);
    }

    pub(crate) fn mask(&self, i: usize, hand: &mut XrController) {
        hand.buttons &= !self.0[i];
        if self.0[i] & XrButton::Trigger.bit() != 0 {
            hand.trigger = 0.;
        }
        if self.0[i] & XrButton::Squeeze.bit() != 0 {
            hand.squeeze = 0.;
        }
    }
}
