//! Steam Frame's controller profile, for any runtime that offers it.
#[cfg(any(windows, target_os = "android", test))]
use super::xr;
use super::Headset;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

// openxr 0.22 preserves unknown extension names including the trailing NUL.
#[cfg(any(windows, target_os = "android", test))]
const FRAME_EXTENSION: &[u8] = b"XR_VALVE_frame_controller_interaction\0";
pub(crate) const FRAME_PROFILE: &str = "/interaction_profiles/valve/frame_controller_valve";

/// Live per-hand profile selection for presentation. An advertised extension
/// alone does not identify the controllers currently in use.
#[derive(Clone, Default)]
pub struct FrameControllers {
    hands: Arc<[AtomicBool; 2]>,
    x_only: bool,
}

impl FrameControllers {
    pub(crate) fn secondary_buttons(&self) -> &'static [&'static str] {
        if self.x_only {
            &["x"]
        } else {
            &["x", "y", "b"]
        }
    }

    pub fn active(&self) -> [bool; 2] {
        self.hands.each_ref().map(|v| v.load(Ordering::Relaxed))
    }

    pub(crate) fn update(&self, index: usize, profile: &str) {
        self.hands[index].store(profile == FRAME_PROFILE, Ordering::Relaxed);
    }
}

impl Headset {
    /// Restrict the right Frame secondary action to X before attaching inputs.
    /// Other profiles retain their usual bindings, including B on Touch.
    pub fn use_frame_x_for_secondary(&mut self) {
        if let Some(frame) = &mut self.frame_controllers {
            frame.x_only = true;
        }
    }

    /// Obtain before starting the stereo loop. Read inside the render callback.
    pub fn frame_controllers(&self) -> Option<FrameControllers> {
        self.frame_controllers.clone()
    }
}

#[cfg(any(windows, target_os = "android", test))]
pub(crate) fn enable(
    available: &xr::ExtensionSet,
    enabled: &mut xr::ExtensionSet,
) -> Option<FrameControllers> {
    let name = available
        .other
        .iter()
        .find(|name| name.as_slice() == FRAME_EXTENSION)?;
    enabled.other.push(name.clone());
    Some(FrameControllers::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_profile_requires_the_advertised_extension() {
        let mut enabled = xr::ExtensionSet::default();
        let unrelated = b"XR_VENDOR_other\0".as_slice();
        let available = [unrelated].into_iter().collect();
        assert!(enable(&available, &mut enabled).is_none());
        assert!(enabled.other.is_empty());

        let available = [
            unrelated,
            c"XR_VALVE_frame_controller_interaction".to_bytes_with_nul(),
        ]
        .into_iter()
        .collect();
        let mut profiles = enable(&available, &mut enabled).unwrap();
        assert_eq!(profiles.secondary_buttons(), &["x", "y", "b"]);
        profiles.x_only = true;
        assert_eq!(profiles.secondary_buttons(), &["x"]);
        assert_eq!(profiles.active(), [false, false]);
        profiles.update(0, "/interaction_profiles/valve/frame_controller_valve");
        assert_eq!(profiles.active(), [true, false]);
        assert_eq!(enabled.other, [FRAME_EXTENSION]);
    }
}
