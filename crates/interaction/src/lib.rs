//! Fixed-tick interactions for a simulated hand. Keep ownership, eligible targets,
//! world transforms and any effects in the game's rollback state.
#![forbid(unsafe_code)]
mod motion;
use exact_game_xr::{XrButton, XrController};
pub use motion::{ray_hit, Attachment, RayHit, Throw};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grab {
    Idle,
    Start,
    Hold,
    Release,
    Cancel,
}

/// Supply the pressed edge separately so even a press and release in the
/// same simulation tick can initiate a grab. Set interrupted on focus loss.
#[derive(Clone, Copy, Debug, Default)]
pub struct Grip {
    pub pressed: bool,
    pub holding: bool,
    pub interrupted: bool,
    /// Another control may sustain an existing grip, but cannot start one.
    pub alternate_hold: bool,
}

impl Grip {
    pub fn decide(self, controller: &XrController) -> Grab {
        let Self {
            pressed,
            holding,
            interrupted,
            alternate_hold,
        } = self;
        if interrupted || !controller.active || !controller.tracked {
            return if holding { Grab::Cancel } else { Grab::Idle };
        }
        if holding {
            if controller.down(XrButton::Squeeze) || alternate_hold {
                Grab::Hold
            } else {
                Grab::Release
            }
        } else if pressed {
            Grab::Start
        } else {
            Grab::Idle
        }
    }
}

/// Choose the closest eligible socket within reach in metres. Feed candidates
/// in stable order after filtering occupied or incompatible slots. The first
/// candidate wins ties. Use f32::MAX for a surface already bounded by the game.
pub fn nearest_socket<T>(candidates: impl IntoIterator<Item = (T, f32)>, reach: f32) -> Option<T> {
    candidates
        .into_iter()
        .filter(|(_, d)| d.is_finite() && *d >= 0. && *d <= reach)
        .min_by(|a, b| a.1.partial_cmp(&b.1).expect("finite distances"))
        .map(|(key, _)| key)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn grab(
        c: &XrController,
        pressed: bool,
        holding: bool,
        interrupted: bool,
        alternate_hold: bool,
    ) -> Grab {
        Grip {
            pressed,
            holding,
            interrupted,
            alternate_hold,
        }
        .decide(c)
    }
    #[test]
    fn ownership_follows_edges_and_interruptions() {
        let mut c = XrController {
            active: true,
            tracked: true,
            ..Default::default()
        };
        assert_eq!(grab(&c, false, false, false, true), Grab::Idle);
        assert_eq!(grab(&c, true, false, false, false), Grab::Start);
        assert_eq!(grab(&c, false, true, false, true), Grab::Hold);
        assert_eq!(grab(&c, false, true, false, false), Grab::Release);
        c.buttons = XrButton::Squeeze.bit();
        assert_eq!(grab(&c, false, true, false, false), Grab::Hold);
        assert_eq!(grab(&c, false, true, true, false), Grab::Cancel);
        c.tracked = false;
        assert_eq!(grab(&c, true, true, false, false), Grab::Cancel);
        assert_eq!(grab(&c, true, false, false, false), Grab::Idle);
        c.tracked = true;
        assert_eq!(grab(&c, false, false, false, false), Grab::Idle);
    }
    #[test]
    fn filter_before_selecting_and_keep_stable_ties() {
        let slots = [(0, f32::NAN), (1, 0.01), (2, 0.2), (3, 0.2), (4, -1.)];
        assert_eq!(
            nearest_socket(slots.into_iter().filter(|(i, _)| *i != 1), 0.2),
            Some(2)
        );
        assert_eq!(nearest_socket(slots, 0.001), None);
        assert_eq!(nearest_socket(slots, f32::NAN), None);
    }
}
