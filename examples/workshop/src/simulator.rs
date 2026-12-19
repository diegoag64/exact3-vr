use super::*;
use exact_game_core::math::Pose;
use exact_game_xr::XrInput;
use exact_gpu_device::{Device, Reply, ReplyBody, SubmissionId};
#[cfg(target_os = "macos")]
use exact_gpu_metal::MetalDevice as Gpu;
#[cfg(windows)]
use exact_gpu_vulkan::VulkanDevice as Gpu;
use host::{
    simulator::{self, Application, Image},
    EyeCamera,
};

struct Desktop {
    session: game::Session,
    shader: ShaderKey,
    gpu: Gpu,
    serial: u64,
    buffer: Vec<u8>,
    bell: Arc<audio::Bell>,
}
impl Application for Desktop {
    fn id(&self) -> &str {
        "workshop-v1"
    }
    fn focus(&mut self, _: bool) {
        self.session.focus_changed();
    }
    fn update(&mut self, time: i64, input: XrInput, _: bool) -> Result<()> {
        if self.session.update(input, time)?.is_some() {
            self.bell.hit.store(true, Relaxed);
        }
        Ok(())
    }
    fn state(&self) -> (&str, u64, u64) {
        (
            self.session.scene(),
            self.session.sim.world().tick().0,
            self.session.sim.hash(),
        )
    }
    fn draw(&mut self, input: XrInput) -> Result<Image> {
        scene::draw(&mut self.buffer, self.session.board(), input);
        let view = EyeCamera::frustum(
            Pose {
                translation: input.head.position,
                rotation: input.head.rotation,
                ..Pose::IDENTITY
            },
            [-1., 1., -0.75, 0.75],
            0.035,
            [960, 720],
        )
        .ok_or("invalid view")?;
        let [frame, _] = frames(
            self.shader,
            [(*view.matrix(), view.size()); 2],
            &self.buffer,
            self.serial == 0,
            Output::Readback,
        );
        self.serial += 1;
        self.gpu.submit(SubmissionId(self.serial), &frame);
        let mut image = None;
        for reply in finish(&mut self.gpu)? {
            match reply.body {
                ReplyBody::Readback {
                    width,
                    height,
                    bytes,
                    ..
                } => {
                    image = Some(Image {
                        width,
                        height,
                        rgba: bytes.to_vec(),
                    })
                }
                ReplyBody::Fault { reason, .. } => return Err(reason.into()),
                ReplyBody::Refused(r) => return Err(format!("rejected {r:?}").into()),
                _ => {}
            }
        }
        image.ok_or_else(|| "no readback".into())
    }
}
// The Windows simulator uses the headset's Vulkan bundle. macOS has no
// Vulkan executor, so its launcher bakes the same shader for Metal.
#[cfg(windows)]
const BUNDLE: &str = "workshop.vk";
#[cfg(target_os = "macos")]
const BUNDLE: &str = "workshop.metal";

#[cfg(windows)]
fn open(bytes: &[u8]) -> Result<(Gpu, ShaderKey)> {
    let mut gpu = if std::env::var_os("EXACT_VK_VALIDATE").is_some() {
        Gpu::with_validation(Default::default())?
    } else {
        Gpu::new(Default::default())?
    };
    gpu.register_manifest(bytes)?;
    Ok((gpu, key(bytes)?))
}
#[cfg(target_os = "macos")]
fn open(bytes: &[u8]) -> Result<(Gpu, ShaderKey)> {
    let bundle = exact_gpu_manifest::decode_metal_manifest(bytes)?;
    let [shader] = bundle.as_slice() else {
        return Err("expected one workshop shader".into());
    };
    let key = shader.key;
    let mut gpu = Gpu::new(Default::default())?;
    gpu.register_shaders(bundle)?;
    Ok((gpu, key))
}

#[cfg(windows)]
fn finish(gpu: &mut Gpu) -> Result<Vec<Reply>> {
    gpu.drain_images()?;
    Ok(gpu.poll())
}
// Metal completes asynchronously. Poll until the readback or a fault arrives.
#[cfg(target_os = "macos")]
fn finish(gpu: &mut Gpu) -> Result<Vec<Reply>> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut replies = Vec::new();
    loop {
        replies.extend(gpu.poll());
        if replies.iter().any(|r| {
            matches!(
                r.body,
                ReplyBody::Readback { .. } | ReplyBody::Fault { .. } | ReplyBody::Refused(_)
            )
        }) {
            return Ok(replies);
        }
        if std::time::Instant::now() > deadline {
            return Err("Metal readback timed out".into());
        }
        std::thread::yield_now();
    }
}

#[cfg(windows)]
fn close(gpu: Gpu) -> Result<()> {
    let messages = gpu.close_with_validation_messages()?;
    if !messages.is_empty() {
        return Err(format!("validation {messages:?}").into());
    }
    Ok(())
}
#[cfg(target_os = "macos")]
fn close(_: Gpu) -> Result<()> {
    Ok(())
}

pub fn desktop() -> Result<()> {
    let exe = std::env::current_exe()?;
    let bytes = std::fs::read(exe.with_file_name(BUNDLE))?;
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        #[cfg(windows)]
        Some("--pcvr") if args.len() == 0 => {
            // SAFETY: The launcher stages the pinned loader beside this executable.
            let headset = unsafe {
                host::windows::open(
                    &exe.with_file_name("openxr_loader.dll"),
                    "Workshop",
                    Default::default(),
                    std::env::var_os("EXACT_XR_VALIDATE").is_some(),
                )
            }?;
            return run(headset, &bytes);
        }
        Some("--sim") => {}
        #[cfg(windows)]
        _ => return Err("use --sim or --pcvr".into()),
        #[cfg(target_os = "macos")]
        _ => return Err("use --sim. macOS has no OpenXR runtime for --pcvr".into()),
    }
    let args = args.collect::<Vec<_>>();
    let (gpu, shader) = open(&bytes)?;
    let bell = Arc::new(audio::Bell::default());
    let _audio = if args
        .iter()
        .any(|s| matches!(s.as_str(), "--script" | "--replay"))
    {
        None
    } else {
        Some(audio::open(bell.clone())?)
    };
    let mut app = Desktop {
        session: game::Session::new()?,
        shader,
        gpu,
        serial: 0,
        buffer: vec![],
        bell,
    };
    let result = simulator::run(&mut app, &args);
    close(app.gpu)?;
    result
}
