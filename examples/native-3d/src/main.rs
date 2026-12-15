#[cfg(windows)]
mod probe;
#[cfg(windows)]
mod room;

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = std::fs::read(std::env::current_exe()?.with_file_name("native.vk"))?;
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("--offscreen") {
        return Err("run bun tools/native.mjs".into());
    }
    probe::run(
        &bytes,
        std::path::Path::new(&args.next().ok_or("missing output")?),
    )
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The native stereo probe requires Windows and Vulkan validation layers.");
    std::process::exit(1);
}
