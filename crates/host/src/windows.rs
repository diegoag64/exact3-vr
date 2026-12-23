//! Windows loader setup for a local, trusted OpenXR loader.
use super::{xr, Capabilities, Headset};

pub use super::frame::FrameControllers;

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
    let frame_controllers = super::frame::enable(&available, &mut extensions);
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
