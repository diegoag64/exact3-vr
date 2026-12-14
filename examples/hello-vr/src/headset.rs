use host::gpu;

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let loader = std::env::current_exe()?.with_file_name("openxr_loader.dll");
    // SAFETY: tools/hello.mjs stages the verified loader next to the app.
    let headset = unsafe { host::windows::open(&loader, "Hello VR", Default::default(), false) }?;
    let mut shown = 0;
    headset.run_stereo(|_| {
        if shown == 180 {
            return Ok(None);
        }
        shown += 1;
        Ok(Some([marker(0, shown == 1), marker(1, shown == 1)]))
    })?;
    if shown != 180 {
        return Err("The session ended before 180 stereo pairs".into());
    }
    Ok(())
}

fn marker(eye: u32, create: bool) -> gpu::Frame {
    use gpu::*;
    let h = Handle::new(eye, 1);
    let mut commands = Vec::new();
    let mut bytes = Vec::new();
    if create {
        let glyph = if eye == 0 {
            [4, 4, 4, 4, 7]
        } else {
            [6, 5, 6, 5, 5]
        };
        for y in 0..32usize {
            for x in 0..32usize {
                let lit = (14..17).contains(&x)
                    && (13..18).contains(&y)
                    && glyph[y - 13] & (1 << (16 - x)) != 0;
                let c = if lit { 160 } else { 32 };
                bytes.extend([c, c, c, 255]);
            }
        }
        commands.push(Command::CreateTexture(
            h,
            TextureDesc {
                size: Size {
                    width: 32,
                    height: 32,
                },
                format: Format::Rgba8UnormSrgb,
                usage: TextureUsage::COPY_DST | TextureUsage::TEXTURE_BINDING,
                samples: SampleCount::One,
                layers: 0,
            },
        ));
        commands.push(Command::WriteTexture(
            h,
            Rect {
                x: 0,
                y: 0,
                width: 32,
                height: 32,
            },
            ByteRange {
                offset: 0,
                length: 4096,
            },
            128,
            0,
        ));
    }
    commands.push(Command::Present {
        target: PresentTarget::SharedTexture(h),
    });
    Frame { commands, bytes }
}

#[cfg(all(windows, test))]
#[test]
#[ignore = "requires a Vulkan driver"]
fn both_eye_markers_can_be_submitted_and_reused() {
    use gpu::{Device, ReplyBody, SubmissionId};
    let mut device = exact_gpu_vulkan::VulkanDevice::new(Default::default()).unwrap();
    assert_ne!(marker(0, true).bytes, marker(1, true).bytes);
    for n in 0..4 {
        let id = SubmissionId(n + 1);
        device.submit(id, &marker((n % 2) as u32, n < 2));
        let replies = device.poll();
        assert!(
            replies
                .iter()
                .any(|r| r.submission == id && matches!(r.body, ReplyBody::Committed)),
            "{replies:?}"
        );
    }
    device.drain_images().unwrap();
}
