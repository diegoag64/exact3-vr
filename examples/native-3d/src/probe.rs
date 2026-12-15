//! Desktop feasibility check. A single Exact simulation presents two native
//! lit views. Bake their WGSL before opening the Vulkan device.
use core::math::{Pose, Vec2, Vec3};
use core::{
    Camera, Game, Input, Lens, Present, Read, Registration, Settings, View, ViewTick, World,
};
use exact_game_3d::{Material, Shape, Solid, Solids, Sun};
use exact_game_core as core;
use exact_game_quest_vulkan::EyeCamera;
use exact_game_render_core::{Place, Renderer, ViewMath, TARGET_FORMAT};
use exact_gpu_device::{
    Capabilities, Command, Device, Frame, Handle, PresentTarget, ReplyBody, SubmissionId,
};
use exact_gpu_vulkan::VulkanDevice;
use std::path::Path;

const SIZE: [u32; 2] = [640, 480];
const NEAR: f32 = 0.04;
const CENTER: Vec3 = Vec3::new(0., 0., -1.5);
fn eye(i: usize) -> (Pose, [f32; 4]) {
    let sign = if i == 0 { -1. } else { 1. };
    let offset = 0.04 * sign;
    (
        Pose {
            translation: Vec3::new(0.032 * sign, 0., 0.),
            ..Pose::IDENTITY
        },
        [-1. + offset, 1. + offset, -0.72, 0.78],
    )
}

fn camera(pose: Pose, slopes: [f32; 4], pixels: [u32; 2]) -> Option<Camera> {
    let [l, r, b, t] = slopes;
    EyeCamera::frustum(pose, slopes, NEAR, pixels)?;
    let aspect = pixels[0] as f32 / pixels[1] as f32;
    if ((r - l) / (t - b) - aspect).abs() > 1e-5 {
        return None;
    }
    let shift = Vec2::new(-(r + l) / (r - l), -(t + b) / (t - b));
    Some(Camera::new(
        pose,
        Lens::perspective(2. * ((t - b) / 2.).atan(), NEAR).with_shift(shift),
    ))
}
struct Room;
impl Game for Room {
    type Args = ();
    fn registration() -> Registration {
        Registration::new()
            .list(exact_game_3d::list())
            .list(exact_game_render_core::list())
    }
    fn setup(_: &mut World, _: &()) {}
    fn tick(_: &mut World, _: &Input, _: &()) {}
    fn present(_: &Read, p: &mut Present, _: &Settings) {
        p.global(|out| {
            out.instance("sun")
                .look(Sun::new(Vec3::new(-0.3, -0.7, -1.).normalize_or_zero(), 4.));
            for (i, position) in [
                CENTER,
                Vec3::new(0., -0.36, -2.),
                Vec3::new(-0.65, -0.07, -2.1),
                Vec3::new(0.65, -0.07, -2.1),
            ]
            .into_iter()
            .enumerate()
            {
                out.instance(&(i as u32))
                    .look(Place(Pose {
                        translation: position,
                        ..Pose::IDENTITY
                    }))
                    .look(Solid::new(
                        exact_game_3d::ShapeId(i.min(2) as u32),
                        exact_game_3d::MaterialId(i.min(2) as u32),
                    ));
            }
        });
    }
    fn view(_: &Read, v: &mut ViewTick) {
        let (pose, slopes) = eye(usize::from(v.anchor("right").is_some()));
        v.camera(camera(pose, slopes, v.size_pixels()).unwrap());
    }
}

fn scene() -> impl FnMut(bool) -> [Frame; 2] {
    let mut sim = core::Sim::new::<Room>((), 1, core::Identity::default()).unwrap();
    let view = |id| {
        View::new(
            core::ViewId(id),
            core::Size {
                width: SIZE[0] as f32,
                height: SIZE[1] as f32,
            },
            1.,
        )
        .lit()
    };
    let mut left = view(0);
    let mut right = view(1).with_anchor("right", core::Rect::default());
    let mut solids = Solids::new();
    for half in [
        Vec3::new(0.17, 0.17, 0.17),
        Vec3::new(1.35, 0.10, 0.85),
        Vec3::new(0.13, 0.19, 0.13),
    ] {
        solids.shape(Shape::cuboid(half));
    }
    for rgb in [[1., 0.21, 0.03], [0.1, 0.23, 0.4], [0.05, 0.7, 0.5]] {
        solids.material(Material::new(rgb).roughness(0.8));
    }
    let mut r = Renderer::new(Capabilities::BASE_INSTANCE, 1, 1);
    r.add(solids);
    r.add(exact_game_post::Post::builtins().lit());
    move |first| {
        r.advance(
            &mut sim,
            &mut [&mut left, &mut right],
            1,
            &Settings::default(),
        );
        std::array::from_fn(|i| {
            let v = [&left, &right][i];
            let (pose, slopes) = eye(i);
            let xr = EyeCamera::frustum(pose, slopes, NEAR, SIZE).unwrap();
            let vm = ViewMath::of(v.camera().unwrap().0, SIZE);
            for (a, b) in xr.matrix().iter().zip(vm.matrix()) {
                assert!((a - b).abs() < 0.00001, "projection {a} vs {b}");
            }
            let target = Handle::new(i as u32, 1);
            let mut frame = r.frame(&sim, v, 1., PresentTarget::SharedTexture(target));
            use exact_gpu_device::{SampleCount, Size, TextureDesc, TextureUsage};
            if first {
                frame.commands.insert(
                    0,
                    Command::CreateTexture(
                        target,
                        TextureDesc {
                            size: Size {
                                width: SIZE[0],
                                height: SIZE[1],
                            },
                            format: TARGET_FORMAT,
                            usage: TextureUsage::RENDER_ATTACHMENT
                                | TextureUsage::COPY_SRC
                                | TextureUsage::TEXTURE_BINDING,
                            samples: SampleCount::One,
                            layers: 0,
                        },
                    ),
                );
                frame.commands.push(Command::ReadTexture {
                    texture: target,
                    into: 1,
                });
            }
            frame
        })
    }
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/native".into());
    std::fs::create_dir_all(&out)?;
    let mut frames = scene();
    let mut pair = frames(true);
    let start = std::time::Instant::now();
    let validator = exact_gpu_bake::SpirvValidator::open(
        std::env::var_os("SPIRV_VAL").unwrap_or_else(|| "spirv-val".into()),
    )?;
    let mut shaders = Vec::new();
    for frame in &mut pair {
        for cmd in &mut frame.commands {
            if let Command::CreateRenderPipeline(_, d) = cmd {
                let i = d.vertex_entry.offset as usize;
                // The fullscreen triangle uses vertex_index. Keep the binding but omit
                // the unused location reported by Vulkan validation on this engine pin.
                if &frame.bytes[i..i + d.vertex_entry.length as usize] == b"post_vertex" {
                    assert_eq!(d.vertices.len(), 1);
                    d.vertices[0].attributes.clear();
                }
            }
        }
        let mut baked = Vec::new();
        for (index, cmd) in frame.commands.iter().enumerate() {
            if let Command::CreateShaderModule(h, span, caps) = cmd {
                let start = span.offset as usize;
                let src = std::str::from_utf8(&frame.bytes[start..start + span.length as usize])?;
                let layouts = frame
                    .commands
                    .iter()
                    .filter_map(|cmd| match cmd {
                        Command::CreateRenderPipeline(_, d) if d.shader == *h => {
                            Some(d.vertices.as_slice())
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                let shader = exact_gpu_bake::bake_vulkan(src, &layouts, &validator)?;
                baked.push((
                    index,
                    Command::CreateBakedShaderModule(*h, shader.reflection.key, *caps),
                ));
                shaders.push(shader);
            }
        }
        for (i, cmd) in baked {
            frame.commands[i] = cmd;
        }
    }
    println!("baked {} shaders in {:?}", shaders.len(), start.elapsed());
    let mut gpu = VulkanDevice::with_validation(Capabilities::BASE_INSTANCE)?;
    // SAFETY: the entries came directly from the engine baker and SPIR-V validator.
    unsafe {
        gpu.register_shaders(shaders)?;
    }
    for (i, f) in pair.into_iter().enumerate() {
        gpu.submit(SubmissionId(i as u64 + 1), &f);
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
                    assert_eq!([width, height], SIZE);
                    let marker = centroid(&bytes);
                    println!("eye {i} marker {marker:?}");
                    // The orange cube's front face is 1.33 m away.
                    let sign = if i == 0 { -1. } else { 1. };
                    let expected = 320. - sign * 320. * (0.04 + 0.032 / 1.33);
                    assert!((marker[0] - expected).abs() < 1. && (marker[1] - 249.6).abs() < 1.);
                    let path = Path::new(&out).join(format!("eye-{i}.png"));
                    let mut enc = png::Encoder::new(std::fs::File::create(path)?, width, height);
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
    // Time a complete pair, including CPU frame construction and queue drain.
    // No PNG encoding, texture readbacks or pipeline creation in this loop.
    let mut timings = Vec::new();
    for n in 0..65 {
        let start = std::time::Instant::now();
        for (i, f) in frames(false).into_iter().enumerate() {
            assert!(!f.commands.is_empty());
            gpu.submit(SubmissionId(3 + 2 * n + i as u64), &f);
        }
        gpu.drain_images()?;
        for msg in gpu.poll() {
            match msg.body {
                ReplyBody::Fault { reason, .. } => return Err(reason.into()),
                ReplyBody::Refused(r) => return Err(format!("refused {r:?}").into()),
                _ => {}
            }
        }
        if n >= 5 {
            timings.push(start.elapsed());
        }
    }
    timings.sort_unstable();
    println!(
        "60 desktop pairs including drain, p50 {:?}, p95 {:?}",
        timings[29], timings[56]
    );
    let messages = gpu.close_with_validation_messages()?;
    if !messages.is_empty() {
        return Err(format!("validation {messages:?}").into());
    }
    Ok(())
}
fn centroid(bytes: &[u8]) -> [f32; 2] {
    let mut sum = [0., 0.];
    let mut count = 0;
    for (index, pixel) in bytes.as_chunks::<4>().0.iter().enumerate() {
        if pixel[0] > 200 && pixel[1] < 175 && pixel[2] < 100 {
            let width = SIZE[0] as usize;
            sum[0] += (index % width) as f32 + 0.5;
            sum[1] += (index / width) as f32 + 0.5;
            count += 1;
        }
    }
    assert!(count > 1000, "missing marker");
    sum.map(|v| v / count as f32)
}

#[test]
fn refuses_a_frustum_that_would_stretch_the_image() {
    let (pose, slopes) = eye(0);
    assert!(camera(pose, slopes, [480, 480]).is_none());
    assert!(camera(pose, slopes, SIZE).is_some());
}

#[test]
fn translated_and_rotated_view_matches_xr() {
    let pose = Pose {
        translation: Vec3::new(1.4, 1.6, -0.3),
        rotation: core::math::Quat::from_axis_angle(Vec3::new(0., 1., 0.), 0.45),
        ..Pose::IDENTITY
    };
    for i in 0..2 {
        let slopes = eye(i).1;
        let view = ViewMath::of(&camera(pose, slopes, SIZE).unwrap(), SIZE);
        let xr = EyeCamera::frustum(pose, slopes, NEAR, SIZE).unwrap();
        for (a, b) in xr.matrix().iter().zip(view.matrix()) {
            assert!((a - b).abs() < 1e-5);
        }
    }
}
