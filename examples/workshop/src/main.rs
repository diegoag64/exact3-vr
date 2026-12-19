#[cfg(any(windows, target_os = "macos"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    vr_workshop::desktop()
}
#[cfg(not(any(windows, target_os = "macos")))]
fn main() {
    eprintln!("Launch the activity on Quest or use Windows x64 or macOS.");
}
