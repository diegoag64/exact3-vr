use crate::room::{room, CENTRE};
use crate::timings;
use exact_game_core::math::{tan, Pose, Vec3};
use exact_game_quest_vulkan::{
    gpu::{Capabilities, Device, ReplyBody, SubmissionId},
    EyeCamera,
};
use exact_gpu_vulkan::VulkanDevice;
use exact_vr_native::{Output, Projection};
use std::path::Path;
pub fn run(bytes: &[u8], out: &Path) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(out)?;
    materials(bytes, out)?;
    let desktop = dark_ramp(bytes, out, Output::Desktop)?;
    let shared = dark_ramp(bytes, out, Output::Shared)?;
    assert!(
        desktop
            .iter()
            .zip(&shared)
            .all(|(a, b)| a.abs_diff(*b) <= 2),
        "shared and desktop dark ramps differ"
    );
    let (mut scene, models) = room()?;
    let mut gpu =
        VulkanDevice::with_validation(timings::capabilities(Capabilities::BASE_INSTANCE))?;
    gpu.register_manifest(bytes)?;
    let mut serial = 0;
    for (label, size, n) in [
        ("reference", [640, 480], 0),
        ("quest", [1680, 1760], 0),
        ("right", [1680, 1760], 45),
        ("left", [1680, 1760], 135),
        ("pcvr", [2112, 2304], 0),
    ] {
        let eyes = [-1., 1.].map(|sign| {
            let pose = Pose {
                translation: Vec3::new(crate::room::motion(n) + 0.032 * sign, 0., 0.),
                ..Pose::IDENTITY
            };
            let offset = 0.04 * sign;
            let slopes = if label == "reference" {
                [-1. + offset, 1. + offset, -0.72, 0.78]
            } else {
                let [l, r] = if sign < 0. {
                    [-0.94247776, 0.6981317]
                } else {
                    [-0.6981317, 0.94247776]
                };
                [l, r, -0.9599311, 0.7679449].map(tan)
            };
            EyeCamera::frustum(pose, slopes, 0.04, size).unwrap()
        });
        for (i, frame) in scene
            .frames(eyes, &models, Output::Readback)?
            .into_iter()
            .enumerate()
        {
            serial += 1;
            gpu.submit(SubmissionId(serial), &frame);
            gpu.drain_images()?;
            let mut got = false;
            for msg in gpu.poll() {
                match msg.body {
                    ReplyBody::Readback {
                        width,
                        height,
                        bytes,
                        ..
                    } => {
                        let eye = eyes[i];
                        assert_eq!([width, height], Projection::fit(eye)?.pixels);
                        let marker = centroid(&bytes, width);
                        let projected = eye.project(CENTRE + Vec3::Z * 0.17).unwrap();
                        for axis in 0..2 {
                            let actual =
                                marker[axis] * size[axis] as f32 / [width, height][axis] as f32;
                            assert!(
                                (actual - projected[axis]).abs() < 1.,
                                "{label} eye {i} axis {axis}: {actual} vs {}",
                                projected[axis]
                            );
                        }
                        println!("{label} eye {i} {width}x{height} marker {marker:?}");
                        let path = out.join(format!("{label}-{i}.png"));
                        let mut enc =
                            png::Encoder::new(std::fs::File::create(path)?, width, height);
                        enc.set_color(png::ColorType::Rgba);
                        enc.set_depth(png::BitDepth::Eight);
                        enc.write_header()?.write_image_data(&bytes)?;
                        got = true;
                    }
                    ReplyBody::Fault { reason, .. } => return Err(reason.into()),
                    ReplyBody::Refused(r) => return Err(format!("refused {r:?}").into()),
                    _ => {}
                }
            }
            assert!(got);
        }
        if label == "reference" {
            benchmark(
                &mut gpu,
                &mut serial,
                &mut scene,
                eyes,
                &models,
                &["post.scene", "post_fragment_6"],
            )?;
        }
    }
    let messages = gpu.close_with_validation_messages()?;
    if !messages.is_empty() {
        return Err(format!("validation {messages:?}").into());
    }
    Ok(())
}

fn material_eyes() -> [EyeCamera; 2] {
    [-0.032, 0.032].map(|x| {
        EyeCamera::frustum(
            crate::fixture::at(x, 0., 0.),
            [-0.68, 0.68, -0.425, 0.425],
            0.04,
            [800, 500],
        )
        .unwrap()
    })
}

pub fn counter(bytes: &[u8]) -> crate::Result<()> {
    let (mut scene, [_, done]) =
        crate::counter::build(exact_game_quest_vulkan::gpu::SampleCount::Four)?;
    let mut gpu =
        VulkanDevice::with_validation(timings::capabilities(Capabilities::BASE_INSTANCE))?;
    gpu.register_manifest(bytes)?;
    let mut serial = 0;
    benchmark(
        &mut gpu,
        &mut serial,
        &mut scene,
        material_eyes(),
        &done,
        &["sun.0", "post.scene", "post_fragment_6"],
    )?;
    let messages = gpu.close_with_validation_messages()?;
    if !messages.is_empty() {
        return Err(format!("counter validation {messages:?}").into());
    }
    Ok(())
}

fn benchmark(
    gpu: &mut VulkanDevice,
    serial: &mut u64,
    scene: &mut exact_vr_native::Scene,
    eyes: [EyeCamera; 2],
    models: &[exact_vr_native::Model],
    expected: &[&str],
) -> crate::Result<()> {
    println!(
        "{} stereo benchmark, {:?} per eye",
        gpu.name(),
        eyes[0].size()
    );
    // The five warmups cover pipeline creation. No readbacks or PNG encoding.
    let mut timings = Vec::new();
    let mut profile = timings::enabled().then(|| {
        scene.record_pass_names();
        timings::Timings::new(gpu.generation())
    });
    for n in 0..65 {
        let start = std::time::Instant::now();
        let frames = scene.frames(eyes, models, Output::Desktop)?;
        let ids = [SubmissionId(*serial + 1), SubmissionId(*serial + 2)];
        *serial += 2;
        if n >= 5 {
            if let Some(profile) = &mut profile {
                let names = scene.pass_names().unwrap();
                if n == 5 && names.iter().any(|eye| eye != expected) {
                    return Err(format!("unexpected GPU passes: {names:?}").into());
                }
                profile.track(ids, names)?;
            }
        }
        for (id, f) in ids.into_iter().zip(&frames) {
            assert!(!f.commands.is_empty());
            gpu.submit(id, f);
        }
        gpu.drain_images()?;
        crate::observe_replies(&gpu.poll(), &mut profile)?;
        if n >= 5 {
            timings.push(start.elapsed());
        }
    }
    if let Some(profile) = profile {
        profile.report()?;
    }
    timings.sort_unstable();
    println!(
        "60 desktop pairs including drain, p50 {:?}, p95 {:?}",
        timings[29], timings[56]
    );
    Ok(())
}

fn centroid(bytes: &[u8], width: u32) -> [f32; 2] {
    let width = width as usize;
    let mut sum = [0_f64; 2];
    let mut count = 0;
    for (i, p) in bytes.as_chunks::<4>().0.iter().enumerate() {
        if p[0] > 200 && p[1] < 175 && p[2] < 100 {
            sum[0] += (i % width) as f64 + 0.5;
            sum[1] += (i / width) as f64 + 0.5;
            count += 1;
        }
    }
    assert!(count > 1000, "missing marker");
    sum.map(|v| (v / count as f64) as f32)
}

// Read the same intermediate the OpenXR presentation draw samples. The
// desktop Readback post variant alone cannot detect linear UNORM banding.
fn verify_materials(tag: &str, i: usize, width: u32, height: u32, bytes: &[u8]) {
    assert_eq!((width, height), (800, 500));
    let centre = [424usize, 376][i];
    let count = |left: usize, top: usize, w: usize, h: usize, test: fn(u8, u8, u8) -> bool| {
        (top..top + h)
            .flat_map(|y| (left..left + w).map(move |x| 4 * (800 * y + x)))
            .filter(|&j| test(bytes[j], bytes[j + 1], bytes[j + 2]))
            .count()
    };
    // The top of the centre rail crosses the same subpixel row in both
    // eyes. Single sampling jumps straight from the teal wall to cream.
    let mixed = count(centre - 60, 148, 121, 2, |r, _, _| (125..220).contains(&r));
    println!("materials {tag} eye {i}: {mixed} mixed rail pixels");
    match tag {
        "single" => assert_eq!(mixed, 0),
        "four" => assert!(mixed >= 100, "missing antialiased rail edge"),
        _ => unreachable!(),
    }
    assert!(
        count(centre - 40, 235, 80, 20, |r, g, b| r > 160
            && g < 120
            && b < 90)
            > 500,
        "red label"
    );
    assert!(
        count(centre - 60, 151, 120, 39, |r, g, b| r < 145
            && g > 110
            && b > 110)
            > 300,
        "rail holes"
    );
    assert!(
        count(centre - 60, 151, 120, 39, |r, g, b| r > 200
            && g > 185
            && b < 180)
            > 1500,
        "opaque rail"
    );
    assert!(
        count(centre + 160, 260, 65, 60, |r, g, b| r > 145
            && g > 170
            && b > 170)
            > 550,
        "label through pane"
    );
    assert!(
        count(centre - 88, 334, 22, 14, |r, g, b| r < 50
            && g < 50
            && b < 50)
            > 40,
        "cast shadow"
    );
}

fn materials(bytes: &[u8], out: &Path) -> Result<(), Box<dyn std::error::Error>> {
    use exact_game_quest_vulkan::gpu::SampleCount;
    for (tag, samples) in [("single", SampleCount::One), ("four", SampleCount::Four)] {
        let (scene, models) = crate::fixture::display(samples)?;
        capture(bytes, out, scene, &[(tag, &models)])?;
    }
    let (scene, models) = crate::counter::build(SampleCount::Four)?;
    let mut ticket = crate::counter::Ticket::default();
    for n in 0..90 {
        ticket.script(n);
    }
    let before = usize::from(ticket.ready);
    ticket.script(90);
    let after = usize::from(ticket.ready);
    assert_eq!([before, after], [0, 1]);
    capture(
        bytes,
        out,
        scene,
        &[("prep", &models[before]), ("done", &models[after])],
    )
}
fn capture(
    bytes: &[u8],
    out: &Path,
    mut scene: exact_vr_native::Scene,
    stages: &[(&str, &[exact_vr_native::Model])],
) -> Result<(), Box<dyn std::error::Error>> {
    let eyes = material_eyes();
    let mut gpu = VulkanDevice::with_validation(Capabilities::BASE_INSTANCE)?;
    gpu.register_manifest(bytes)?;
    for (stage, &(tag, models)) in stages.iter().enumerate() {
        for (i, f) in scene
            .frames(eyes, models, Output::Readback)?
            .into_iter()
            .enumerate()
        {
            gpu.submit(SubmissionId((stage * 2 + i) as u64 + 1), &f);
            gpu.drain_images()?;
            let mut found = false;
            for r in gpu.poll() {
                match r.body {
                    ReplyBody::Readback {
                        width,
                        height,
                        bytes,
                        ..
                    } => {
                        if matches!(tag, "single" | "four") {
                            verify_materials(tag, i, width, height, &bytes);
                        } else {
                            let green = bytes
                                .as_chunks::<4>()
                                .0
                                .iter()
                                .filter(|p| p[1] > 150 && p[0] < 120 && p[1] > p[2])
                                .count();
                            assert_eq!(
                                green > 3000,
                                tag == "done",
                                "ticket colour {tag} eye {i} green={green}"
                            );
                        }
                        let mut enc = png::Encoder::new(
                            std::fs::File::create(out.join(format!("materials-{tag}-{i}.png")))?,
                            width,
                            height,
                        );
                        enc.set_color(png::ColorType::Rgba);
                        enc.set_depth(png::BitDepth::Eight);
                        enc.write_header()?.write_image_data(&bytes)?;
                        found = true;
                    }
                    ReplyBody::Fault { reason, .. } => return Err(reason.into()),
                    ReplyBody::Refused(r) => {
                        return Err(format!(
                            "materials refused {r:?} at {:?}",
                            f.commands.get(r.command_index as usize)
                        )
                        .into())
                    }
                    _ => {}
                }
            }
            assert!(found);
        }
    }
    let messages = gpu.close_with_validation_messages()?;
    if !messages.is_empty() {
        return Err(format!("materials validation {messages:?}").into());
    }
    Ok(())
}
fn dark_ramp(
    bundle: &[u8],
    out: &Path,
    output: Output,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    use exact_game_3d::{Material, Shape, Solids};
    use exact_game_quest_vulkan::gpu::{Command, PresentTarget};
    use exact_vr_native::{Model, Scene};
    let mut solids = Solids::new();
    const N: usize = 128;
    let shape = solids.shape(Shape::cuboid(Vec3::new(1. / N as f32, 0.3, 0.01)));
    let models = (0..N)
        .map(|i| {
            let x = (i as f32 + 0.5) * 2. / N as f32 - 1.;
            let level = i as f32 / (N - 1) as f32 * 0.055;
            Model::new(
                Pose {
                    translation: Vec3::new(x, 0., -1.01),
                    ..Pose::IDENTITY
                },
                shape,
                solids.material(Material::new([level; 3]).roughness(1.)),
            )
        })
        .collect::<Vec<_>>();
    let mut scene = Scene::new(solids)?;
    let eye = EyeCamera::frustum(Pose::IDENTITY, [-1., 1., -0.25, 0.25], 0.04, [512, 128]).unwrap();
    let mut gpu = VulkanDevice::with_validation(Capabilities::BASE_INSTANCE)?;
    gpu.register_manifest(bundle)?;
    let mut codes = Vec::new();
    for (index, mut frame) in scene
        .frames([eye; 2], &models, output)?
        .into_iter()
        .enumerate()
    {
        let texture = frame
            .commands
            .iter()
            .find_map(|cmd| match cmd {
                Command::Present {
                    target: PresentTarget::SharedTexture(t),
                } => Some(*t),
                _ => None,
            })
            .ok_or("missing ramp presentation")?;
        frame
            .commands
            .push(Command::ReadTexture { texture, into: 1 });
        gpu.submit(SubmissionId(index as u64 + 1), &frame);
        gpu.drain_images()?;
        for reply in gpu.poll() {
            match reply.body {
                ReplyBody::Readback {
                    width,
                    height,
                    bytes,
                    ..
                } => {
                    assert_eq!((width, height), (512, 128));
                    let line = (0..N)
                        .map(|i| bytes[(64 * 512 + 4 * i + 2) * 4])
                        .collect::<Vec<_>>();
                    let levels = line
                        .iter()
                        .copied()
                        .collect::<std::collections::BTreeSet<_>>();
                    let label = if output == Output::Shared {
                        "shared"
                    } else {
                        "desktop"
                    };
                    println!(
                        "{label} eye {index} dark ramp {} levels {:?}..{:?}",
                        levels.len(),
                        levels.first(),
                        levels.last()
                    );
                    let mut enc = png::Encoder::new(
                        std::fs::File::create(out.join(format!("ramp-{label}-{index}.png")))?,
                        width,
                        height,
                    );
                    enc.set_color(png::ColorType::Rgba);
                    enc.set_depth(png::BitDepth::Eight);
                    enc.write_header()?.write_image_data(&bytes)?;
                    assert!(levels.len() >= 32, "lost dark ramp precision");
                    codes.extend(line);
                }
                ReplyBody::Fault { reason, .. } => return Err(reason.into()),
                ReplyBody::Refused(r) => return Err(format!("ramp refused {r:?}").into()),
                _ => {}
            }
        }
    }
    assert_eq!(codes.len(), 2 * N);
    let messages = gpu.close_with_validation_messages()?;
    if !messages.is_empty() {
        return Err(format!("ramp validation {messages:?}").into());
    }
    Ok(codes)
}
