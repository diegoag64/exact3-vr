#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    vr_workshop::desktop()
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Launch the activity on Quest or use Windows x64.");
}
