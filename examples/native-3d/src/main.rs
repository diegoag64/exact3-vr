#[cfg(windows)]
mod probe;

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    probe::run()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The native stereo probe requires Windows and Vulkan validation layers.");
    std::process::exit(1);
}
