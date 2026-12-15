#[cfg(any(windows, target_os = "linux"))]
#[path = "../fixtures/source.rs"]
mod source;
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
    let mut variants = std::collections::BTreeMap::new();
    use exact_game_quest_vulkan::gpu::SampleCount;
    use exact_vr_native::{bake_variant, Assets};
    let fixture = source::fixture();
    let records = fixture
        .records
        .iter()
        .map(|(hash, data)| (*hash, data.as_ref()))
        .collect::<Vec<_>>();
    let pack = Assets {
        catalogue: &fixture.catalogue,
        records: &records,
        groups: &["start"],
    };
    use exact_game_core::math::{Pose, Vec3};
    let objects = [exact_vr_native::Rigid::named(
        "tin.glb",
        Pose {
            translation: Vec3::new(1., 0., -3.),
            ..Pose::IDENTITY
        },
    )];
    for output in [Output::Shared, Output::Readback] {
        for frame in bake_frames(output)?
            .into_iter()
            .chain(bake_variant(
                output,
                Some(pack),
                SampleCount::One,
                &objects,
            )?)
            .chain(bake_variant(
                output,
                Some(pack),
                SampleCount::Two,
                &objects,
            )?)
            .chain(bake_variant(
                output,
                Some(pack),
                SampleCount::Four,
                &objects,
            )?)
        {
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
                                Some(d.vertices.clone())
                            }
                            _ => None,
                        })
                        .collect::<Vec<_>>();
                    let all = variants.entry(source.into_owned()).or_insert_with(Vec::new);
                    for layout in layouts {
                        if !all.contains(&layout) {
                            all.push(layout);
                        }
                    }
                }
            }
        }
    }
    let mut entries = std::collections::BTreeMap::new();
    for (source, layouts) in variants {
        let refs = layouts.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let shader = exact_gpu_bake::bake_vulkan(&source, &refs, &validator)?;
        entries.insert(shader.reflection.key, shader);
    }
    if entries.len() < 4 {
        return Err("missing native material or post shader variants".into());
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
