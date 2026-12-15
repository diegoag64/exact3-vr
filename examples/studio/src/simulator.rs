use super::*;
use exact_game_core::math::Pose;
use exact_game_xr::XrInput;
use exact_gpu_device::{Device, ReplyBody, SubmissionId};
use exact_gpu_vulkan::VulkanDevice;
use host::{
    simulator::{self, Application, Image},
    EyeCamera,
};

struct Desktop {
    session: game::Session,
    lane: scene::Lane,
    gpu: VulkanDevice,
    serial: u64,
    bell: Arc<audio::Bell>,
}
impl Application for Desktop {
    fn id(&self) -> &str {
        "studio-v1"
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
        self.lane.draw(self.session.board(), input);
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
        let frames = self
            .lane
            .scene
            .frames([view; 2], &self.lane.models, Output::Readback)?;
        for frame in frames {
            self.serial += 1;
            self.gpu.submit(SubmissionId(self.serial), &frame);
        }
        self.gpu.drain_images()?;
        let mut image = None;
        for reply in self.gpu.poll() {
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
pub fn desktop() -> Result<()> {
    let exe = std::env::current_exe()?;
    let bytes = std::fs::read(exe.with_file_name("studio.vk"))?;
    let mut args = std::env::args().skip(1);
    let mode = args.next();
    let scripted = mode.as_deref() == Some("--tracking")
        && args.len() == 1
        && args.next().as_deref() == Some("--unworn")
        && std::env::var("EXACT_XR_VALIDATE").as_deref() == Ok("1");
    match mode.as_deref() {
        Some("--pcvr" | "--tracking")
            if scripted || (mode.as_deref() == Some("--pcvr") && args.len() == 0) =>
        {
            // SAFETY: The launcher stages the pinned loader beside this executable.
            let headset = unsafe {
                host::windows::open(
                    &exe.with_file_name("openxr_loader.dll"),
                    "Studio",
                    Capabilities::BASE_INSTANCE,
                    std::env::var_os("EXACT_XR_VALIDATE").is_some(),
                )
            }?;
            run(headset, &bytes, scripted)?;
            host::log(false, "Studio closed");
            return Ok(());
        }
        Some("--sim") => {}
        _ => return Err("use --sim or --pcvr".into()),
    }
    let args = args.collect::<Vec<_>>();
    let mut gpu = if std::env::var_os("EXACT_VK_VALIDATE").is_some() {
        VulkanDevice::with_validation(Capabilities::BASE_INSTANCE)?
    } else {
        VulkanDevice::new(Capabilities::BASE_INSTANCE)?
    };
    gpu.register_manifest(&bytes)?;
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
        lane: scene::Lane::new()?,
        gpu,
        serial: 0,
        bell,
    };
    let result = simulator::run(&mut app, &args);
    let messages = app.gpu.close_with_validation_messages()?;
    if !messages.is_empty() {
        return Err(format!("validation {messages:?}").into());
    }
    result
}
