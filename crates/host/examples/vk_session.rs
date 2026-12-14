//! Windows session probe. Stage the pinned Khronos DLL as described in README.md.
#[cfg(windows)]
mod tracking;

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().any(|a| a == "--offscreen") {
        return tracking::offscreen();
    }
    let loader = std::env::current_exe()?.with_file_name("openxr_loader.dll");
    let validation = std::env::var("EXACT_XR_VALIDATE").as_deref() == Ok("1");
    // SAFETY: tools/pcvr.mjs stages the checksum-verified Khronos loader here.
    let headset = unsafe {
        exact_game_quest_vulkan::windows::open(
            &loader,
            "Exact VR tracking",
            Default::default(),
            validation,
        )
    }?;
    tracking::run(headset)
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Use this probe on Windows with an active OpenXR runtime.");
}
