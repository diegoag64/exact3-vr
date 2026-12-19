//! Bake the block shader for the macOS simulator with Apple's Metal compiler.

#[cfg(target_os = "macos")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use exact_gpu_manifest::{MetalMathMode, MetalTarget};
    let path = std::env::args_os()
        .nth(1)
        .ok_or("provide a manifest output path")?;
    let shader = exact_gpu_bake::bake_metal(
        exact_vr_blocks::SOURCE,
        &exact_vr_blocks::vertices(),
        MetalTarget::MacOs,
        MetalMathMode::Safe,
    )?;
    std::fs::write(path, exact_gpu_manifest::encode_metal_manifest(&[shader])?)?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn main() {}
