#[cfg(any(windows, target_os = "linux"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use exact_game_quest_vulkan::gpu::Command;
    use exact_vr_native::{bake_frames, shader_source, Output};
    let path = std::env::args_os()
        .nth(1)
        .ok_or("provide a manifest output path")?;
    let validator = exact_gpu_bake::SpirvValidator::open(
        std::env::var_os("SPIRV_VAL").unwrap_or_else(|| "spirv-val".into()),
    )?;
    let mut entries = std::collections::BTreeMap::new();
    for output in [Output::Shared, Output::Readback] {
        for frame in bake_frames(output)? {
            for cmd in &frame.commands {
                if let Command::CreateShaderModule(h, span, _) = cmd {
                    let i = span.offset as usize;
                    let source = shader_source(
                        std::str::from_utf8(&frame.bytes[i..i + span.length as usize])?,
                        output,
                    )?;
                    let layouts = frame
                        .commands
                        .iter()
                        .filter_map(|c| match c {
                            Command::CreateRenderPipeline(_, d) if d.shader == *h => {
                                Some(d.vertices.as_slice())
                            }
                            _ => None,
                        })
                        .collect::<Vec<_>>();
                    let shader = exact_gpu_bake::bake_vulkan(&source, &layouts, &validator)?;
                    entries.insert(shader.reflection.key, shader);
                }
            }
        }
    }
    if entries.len() != 3 {
        return Err("expected one lit shader and two post variants".into());
    }
    std::fs::write(
        path,
        exact_gpu_manifest::encode_vulkan_manifest(&entries.into_values().collect::<Vec<_>>())?,
    )?;
    Ok(())
}
#[cfg(not(any(windows, target_os = "linux")))]
fn main() {
    panic!("bake on Windows or Linux")
}
