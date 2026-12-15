use crate::room::{room, CENTRE};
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
    let (mut scene, models) = room()?;
    let mut gpu = VulkanDevice::with_validation(Capabilities::BASE_INSTANCE)?;
    gpu.register_manifest(bytes)?;
    let mut serial = 0;
    for (label, size) in [
        ("reference", [640, 480]),
        ("quest", [1680, 1760]),
        ("pcvr", [2112, 2304]),
    ] {
        let eyes = [-1., 1.].map(|sign| {
            let pose = Pose {
                translation: Vec3::new(0.032 * sign, 0., 0.),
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
            // No PNG encoding, texture readbacks or pipeline creation in this loop.
            let mut timings = Vec::new();
            for n in 0..65 {
                let start = std::time::Instant::now();
                for f in scene.frames(eyes, &models, Output::Desktop)?.into_iter() {
                    assert!(!f.commands.is_empty());
                    gpu.submit(
                        SubmissionId({
                            serial += 1;
                            serial
                        }),
                        &f,
                    );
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
        }
    }
    let messages = gpu.close_with_validation_messages()?;
    if !messages.is_empty() {
        return Err(format!("validation {messages:?}").into());
    }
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
