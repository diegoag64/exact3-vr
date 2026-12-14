use exact_vr_blocks as draw;
mod room;

use exact_game_quest_vulkan::Headset;
use exact_game_quest_vulkan::StereoFrame;
#[cfg(windows)]
use exact_game_xr::XrInput;
use exact_gpu_device::*;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cfg(windows)]
fn bundle() -> Result<Vec<u8>> {
    Ok(std::fs::read(
        std::env::current_exe()?.with_file_name("tracking.vk"),
    )?)
}

fn shader_key(bytes: &[u8]) -> Result<ShaderKey> {
    let shaders = exact_gpu_manifest::decode_vulkan_manifest(bytes)?;
    let [shader] = shaders.as_slice() else {
        return Err("expected one tracking shader".into());
    };
    Ok(shader.reflection.key)
}

#[cfg(windows)]
pub fn run(headset: Headset) -> Result<()> {
    run_with_manifest(headset, &bundle()?)
}

pub fn run_with_manifest(mut headset: Headset, bytes: &[u8]) -> Result<()> {
    let key = shader_key(bytes)?;
    headset.register_manifest(bytes)?;
    let scripted = option_env!("EXACT_VK_SCRIPTED") == Some("1");
    #[cfg(windows)]
    if scripted && !std::env::args().any(|arg| arg == "--unworn") {
        return Err("scripted probe requires an unworn headset".into());
    }
    let mut room = room::Room::new()?;
    let mut shown = 0;
    let mut focused = 0;
    let mut head = 0;
    let mut tracked = [0; 2];
    let mut triggered = [0; 2];
    let mut first = None;
    let mut elapsed = false;
    let render = |mut pair: StereoFrame| -> Result<Option<[Frame; 2]>> {
        let time = if scripted {
            if focused as usize == room::PAIRS {
                elapsed = true;
                return Ok(None);
            }
            if shown >= focused + 450 {
                return Err("scripted session lost focus".into());
            }
            let (input, time) = room::scripted(focused as usize);
            pair.input = input;
            for (view, offset) in pair.views.iter_mut().zip([-0.032, 0.032]) {
                view.pose = openxr::Posef::IDENTITY;
                view.pose.position.x = input.head.position.x + offset;
            }
            time
        } else {
            pair.time.as_nanos()
        };
        if !scripted && first.is_none() && pair.focused && pair.input.head_tracked {
            first = Some(time);
            exact_game_quest_vulkan::log(false, "Tracking check started (20 seconds)");
        }
        if first.is_some_and(|start| time - start >= 20_000_000_000) {
            elapsed = true;
            return Ok(None);
        }
        focused += u32::from(pair.focused);
        head += u32::from(pair.input.head_tracked);
        let cameras = pair.cameras(0.035)?;
        for (i, h) in pair.input.hands.iter().enumerate() {
            tracked[i] += u32::from(h.tracked && h.active);
            triggered[i] += u32::from(h.tracked && h.active && h.trigger > 0.5);
        }
        let vertices = room.update(pair.input, time)?;
        let frames = draw::frames(
            key,
            cameras.map(|c| (*c.matrix(), c.size())),
            vertices,
            shown == 0,
            draw::Output::Shared,
        );
        if scripted && pair.focused {
            if let Some(hash) = room.checkpoint(focused as usize)? {
                exact_game_quest_vulkan::log(false, &format!("XR_CHECK n={focused} hash={hash}"));
            }
        }
        shown += 1;
        Ok(Some(frames))
    };
    headset.run_stereo(render)?;
    if scripted {
        if !elapsed {
            return Err("scripted session ended before all checkpoints".into());
        }
        exact_game_quest_vulkan::log(
            false,
            &format!("XR_SCRIPTED complete pairs={shown} focused={focused} mode=TwoPass"),
        );
        return Ok(());
    }
    exact_game_quest_vulkan::log(
        false,
        &format!(
            "{shown} stereo pairs, {focused} focused, {head} head tracked, \
             tracked hands {tracked:?}, trigger over half {triggered:?} (left, right)"
        ),
    );
    exact_game_quest_vulkan::log(false, "Tracking mode TwoPass");
    if !elapsed {
        return Err("tracking session ended before the 20-second check completed".into());
    }
    if focused == 0 || head == 0 || tracked.contains(&0) || triggered.contains(&0) {
        return Err(
            "incomplete tracking check: wear the headset, focus the scene and press both triggers"
                .into(),
        );
    }
    Ok(())
}

/// Submit the same passes on a local Vulkan device with fixed head and hand poses.
#[cfg(windows)]
pub fn offscreen() -> Result<()> {
    use openxr as xr;
    let bytes = bundle()?;
    let key = shader_key(&bytes)?;
    let mut gpu = if std::env::var_os("EXACT_VK_VALIDATE").is_some() {
        exact_gpu_vulkan::VulkanDevice::with_validation(Default::default())?
    } else {
        exact_gpu_vulkan::VulkanDevice::new(Default::default())?
    };
    gpu.register_manifest(&bytes)?;
    let mut input = XrInput {
        head_tracked: true,
        ..Default::default()
    };
    for (i, hand) in input.hands.iter_mut().enumerate() {
        hand.active = true;
        hand.tracked = true;
        hand.grip.position =
            exact_game_core::math::Vec3::new(if i == 0 { -0.22 } else { 0.22 }, -0.18, -0.5);
        hand.aim = hand.grip;
    }
    input.hands[1].trigger = 1.;
    let mut pair = StereoFrame {
        focus_epoch: 1,
        input,
        focused: true,
        time: xr::Time::from_nanos(0),
        period: xr::Duration::from_nanos(11_111_111),
        display_hz: None,
        views: [-0.032, 0.032].map(|x| {
            let mut pose = xr::Posef::IDENTITY;
            pose.position.x = x;
            xr::View {
                pose,
                fov: xr::Fovf {
                    angle_left: -0.75,
                    angle_right: 0.75,
                    angle_down: -0.75,
                    angle_up: 0.75,
                },
            }
        }),
        sizes: [Size {
            width: 640,
            height: 640,
        }; 2],
        submissions: [SubmissionId(1), SubmissionId(2)],
        replies: vec![],
    };
    let mut room = room::Room::new()?;
    let start = readback(&mut gpu, key, &pair, &mut room, true)?;
    // Move both eyes right in the same room and release the trigger. The
    // fixed target must move left in both images without re-creating resources.
    pair.input.head.position.x += 0.1;
    pair.input.hands[1].trigger = 0.;
    pair.time = xr::Time::from_nanos(12_000_000);
    pair.submissions = [SubmissionId(3), SubmissionId(4)];
    for view in &mut pair.views {
        view.pose.position.x += 0.1;
    }
    let moved = readback(&mut gpu, key, &pair, &mut room, false)?;
    for (a, b) in start.into_iter().zip(moved) {
        if !(30..=40).contains(&a.saturating_sub(b)) {
            return Err(format!("unexpected head-motion response: {a} to {b}").into());
        }
    }
    println!("Amber target moved from {start:?} to {moved:?} pixels");
    let errors = gpu.close_with_validation_messages()?;
    if !errors.is_empty() {
        return Err(format!("Vulkan validation: {errors:?}").into());
    }
    Ok(())
}

#[cfg(windows)]
fn readback(
    gpu: &mut exact_gpu_vulkan::VulkanDevice,
    key: ShaderKey,
    pair: &StereoFrame,
    room: &mut room::Room,
    first: bool,
) -> Result<[usize; 2]> {
    let cameras = pair.cameras(0.035)?;
    let vertices = room.update(pair.input, pair.time.as_nanos())?;
    let frames = draw::frames(
        key,
        cameras.map(|c| (*c.matrix(), c.size())),
        vertices,
        first,
        draw::Output::Readback,
    );
    for (id, frame) in pair.submissions.into_iter().zip(&frames) {
        gpu.submit(id, frame);
    }
    gpu.drain_images()?;
    let mut centers = [None; 2];
    for reply in gpu.poll() {
        match reply.body {
            ReplyBody::Readback {
                id,
                width,
                height,
                bytes,
                ..
            } => {
                if width != pair.sizes[0].width || height != pair.sizes[0].height {
                    return Err("invalid stereo readback extent".into());
                }
                for (i, bytes) in bytes
                    .chunks_exact((width * height * 4) as usize)
                    .enumerate()
                {
                    let eye = id as usize + i;
                    let green = bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|p| p[1] > 170 && p[0] < 130 && p[2] < 165);
                    if green != first {
                        return Err("trigger highlight failed to switch on or release".into());
                    }
                    let mut sum = 0usize;
                    let mut count = 0;
                    for (i, p) in bytes.as_chunks::<4>().0.iter().enumerate() {
                        if p[0] > 175 && p[1] > 140 && p[2] < 125 {
                            sum += i % width as usize;
                            count += 1;
                        }
                    }
                    if count < 100 {
                        return Err("missing amber target in Vulkan readback".into());
                    }
                    centers[eye] = Some(sum / count);
                    let label = if first { "tracking" } else { "moved" };
                    let path =
                        std::env::current_exe()?.with_file_name(format!("{label}-{eye}.png"));
                    let mut png = png::Encoder::new(std::fs::File::create(&path)?, width, height);
                    png.set_color(png::ColorType::Rgba);
                    png.write_header()?.write_image_data(bytes)?;
                    println!("{}", path.display());
                }
            }
            ReplyBody::Refused(r) => return Err(r.reason.into()),
            ReplyBody::Fault { reason, .. } => return Err(reason.into()),
            _ => {}
        }
    }
    let [Some(left), Some(right)] = centers else {
        return Err("missing eye readback".into());
    };
    if !(18..=26).contains(&left.saturating_sub(right)) {
        return Err("reversed or absent stereo disparity".into());
    }
    println!("Amber target disparity: {} pixels", left - right);
    Ok([left, right])
}
