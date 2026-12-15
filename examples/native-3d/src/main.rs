#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    vr_native_3d::desktop()
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Launch the activity on Quest or use Windows x64.");
}
