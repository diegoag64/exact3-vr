#[cfg(all(feature = "vr", windows))]
mod headset;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let forward = -exact_game_core::math::Vec3::Z;
    println!("Exact3 forward {forward:?}");
    #[cfg(all(feature = "vr", windows))]
    headset::run()?;
    Ok(())
}
