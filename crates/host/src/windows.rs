//! Windows loader setup for a local, trusted OpenXR loader.
use super::{xr, Capabilities, Headset};

// openxr 0.22 preserves unknown extension names including the trailing NUL.
const FRAME_EXTENSION: &[u8] = b"XR_VALVE_frame_controller_interaction\0";
pub(super) const FRAME_PROFILE: &str = "/interaction_profiles/valve/frame_controller_valve";

/// Live per-hand profile selection for presentation. An advertised extension
/// alone does not identify the controllers currently in use.
#[derive(Clone, Default)]
pub struct FrameControllers {
    hands: std::sync::Arc<[std::sync::atomic::AtomicBool; 2]>,
    x_only: bool,
    pub(super) separate_dpad: bool,
}

impl FrameControllers {
    pub(super) fn secondary_buttons(&self) -> &'static [&'static str] {
        if self.x_only {
            &["x"]
        } else {
            &["x", "y", "b"]
        }
    }

    pub fn active(&self) -> [bool; 2] {
        self.hands
            .each_ref()
            .map(|v| v.load(std::sync::atomic::Ordering::Relaxed))
    }

    pub(super) fn update(&self, index: usize, profile: &str) {
        self.hands[index].store(
            profile == FRAME_PROFILE,
            std::sync::atomic::Ordering::Relaxed,
        );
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

    /// Before starting the stereo loop, request four independent left Frame
    /// D-pad buttons instead of grouping them into Primary and Secondary.
    /// View remains Menu. Other profiles keep their normal bindings.
    pub fn use_frame_dpad(&mut self) {
        if let Some(frame) = &mut self.frame_controllers {
            frame.separate_dpad = true;
        }
    }

    /// Obtain before starting the stereo loop. Read inside the render callback.
    pub fn frame_controllers(&self) -> Option<FrameControllers> {
        self.frame_controllers.clone()
    }
}

fn enable_frame(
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

/// Open the current runtime with Vulkan and the supported controller profiles.
///
/// # Safety
/// The application must stage a trusted x64 OpenXR loader and its dependencies.
/// Loading a DLL executes native code.
pub unsafe fn open(
    loader: &std::path::Path,
    name: &str,
    requested: Capabilities,
    validation: bool,
) -> Result<Headset, Box<dyn std::error::Error>> {
    if !loader.is_absolute() {
        return Err("Use an absolute OpenXR loader path".into());
    }
    if !loader.is_file() {
        return Err(format!("stage the pinned Khronos loader at {}", loader.display()).into());
    }
    // SAFETY: Load the application-local Khronos library by absolute path.
    let entry = unsafe { xr::Entry::load_from(loader, &()) }?;
    let available = entry.enumerate_extensions()?;
    if !available.khr_vulkan_enable2 {
        return Err("active runtime does not support XR_KHR_vulkan_enable2".into());
    }
    let mut extensions = xr::ExtensionSet::default();
    extensions.khr_vulkan_enable2 = true;
    extensions.ext_local_floor = available.ext_local_floor;
    extensions.meta_touch_controller_plus = available.meta_touch_controller_plus;
    let frame_controllers = enable_frame(&available, &mut extensions);
    let instance = entry.create_instance(
        &xr::ApplicationInfo {
            application_name: name,
            application_version: 1,
            engine_name: "Exact",
            engine_version: 3,
            api_version: xr::Version::new(1, 0, 34),
        },
        &extensions,
        &[],
        &(),
    )?;
    eprintln!("OpenXR runtime: {}", instance.properties()?.runtime_name);
    let system = instance
        .system(xr::FormFactor::HEAD_MOUNTED_DISPLAY)
        .map_err(|e| {
            format!("OpenXR headset unavailable ({e}). Connect it to the active runtime and retry.")
        })?;

    let mut headset = Headset::open(&instance, system, requested, validation)?;
    headset.frame_controllers = frame_controllers;
    Ok(headset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_profile_requires_the_advertised_extension() {
        let mut enabled = xr::ExtensionSet::default();
        let unrelated = b"XR_VENDOR_other\0".as_slice();
        let available = [unrelated].into_iter().collect();
        assert!(enable_frame(&available, &mut enabled).is_none());
        assert!(enabled.other.is_empty());

        let available = [
            unrelated,
            c"XR_VALVE_frame_controller_interaction".to_bytes_with_nul(),
        ]
        .into_iter()
        .collect();
        let mut profiles = enable_frame(&available, &mut enabled).unwrap();
        assert_eq!(profiles.secondary_buttons(), &["x", "y", "b"]);
        profiles.x_only = true;
        assert_eq!(profiles.secondary_buttons(), &["x"]);
        assert_eq!(profiles.active(), [false, false]);
        profiles.update(0, "/interaction_profiles/valve/frame_controller_valve");
        assert_eq!(profiles.active(), [true, false]);
        assert_eq!(enabled.other, [FRAME_EXTENSION]);
    }
}
