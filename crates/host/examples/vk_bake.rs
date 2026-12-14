//! Bake the tracking example offline with the engine's pinned validator.

#[cfg(not(target_os = "android"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or("provide a manifest output path")?;
    let validator = exact_gpu_bake::SpirvValidator::open(
        std::env::var_os("SPIRV_VAL").unwrap_or_else(|| "spirv-val".into()),
    )?;
    let source = exact_vr_blocks::SOURCE;
    let shader = exact_gpu_bake::bake_vulkan(source, &[&exact_vr_blocks::vertices()], &validator)?;
    std::fs::write(path, exact_gpu_manifest::encode_vulkan_manifest(&[shader])?)?;
    Ok(())
}

#[cfg(target_os = "android")]
fn main() {}
