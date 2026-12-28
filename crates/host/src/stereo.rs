//! Primary stereo projection from independent eye swapchains.
use super::{controls, vk, xr, Headset, VulkanDevice};
use ash::vk::Handle;
use exact_game_xr::XrInput;
use exact_gpu_device::{Device, Frame, Reply, ReplyBody, Size, SubmissionId};

mod layers;
pub use layers::Layers;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const STEREO: xr::ViewConfigurationType = xr::ViewConfigurationType::PRIMARY_STEREO;
const OPAQUE: xr::EnvironmentBlendMode = xr::EnvironmentBlendMode::OPAQUE;

/// One simulation update supplies two render frames, in left/right order.
/// Both frames share a resource table. Replies refer to earlier submissions.
pub struct StereoFrame {
    pub time: xr::Time,
    /// Runtime prediction for this frame. It may span several display refreshes.
    pub period: xr::Duration,
    /// Last runtime report, independent of the requested rate and app cadence.
    pub display_hz: Option<f32>,
    /// Poses share the views' reference space and predicted time. Unfocused
    /// sessions report no active hands, even during a short tracking hold.
    pub input: XrInput,
    pub focused: bool,
    /// Includes focus transitions that occurred between rendered frames.
    pub focus_epoch: u64,
    pub views: [xr::View; 2],
    pub sizes: [Size; 2],
    pub submissions: [SubmissionId; 2],
    pub replies: Vec<Reply>,
}

struct Eye {
    chain: xr::Swapchain<xr::Vulkan>,
    images: Vec<vk::Image>,
    size: Size,
    format: vk::Format,
}

fn color(formats: &[vk::Format]) -> Result<vk::Format> {
    formats
        .iter()
        .copied()
        .find(|f| matches!(*f, vk::Format::R8G8B8A8_SRGB | vk::Format::B8G8R8A8_SRGB))
        .ok_or_else(|| "OpenXR requires an RGBA8 or BGRA8 sRGB swapchain for this renderer".into())
}

fn prepared(replies: Vec<Reply>) -> Result<()> {
    let mut committed = false;
    for reply in replies {
        match reply.body {
            ReplyBody::Committed => committed = true,
            ReplyBody::PipelineReady { .. } => {}
            other => return Err(format!("Vulkan preparation failed: {other:?}").into()),
        }
    }
    if !committed {
        return Err("Vulkan preparation did not commit".into());
    }
    Ok(())
}

impl Eye {
    fn new(host: &Headset, view: &xr::ViewConfigurationView, format: vk::Format) -> Result<Self> {
        let width = view.recommended_image_rect_width;
        let height = view.recommended_image_rect_height;
        Self::allocate(&host.session, Size { width, height }, format)
    }
    fn allocate(
        session: &xr::Session<xr::Vulkan>,
        Size { width, height }: Size,
        format: vk::Format,
    ) -> Result<Self> {
        let chain = session.create_swapchain(&xr::SwapchainCreateInfo {
            create_flags: xr::SwapchainCreateFlags::EMPTY,
            usage_flags: xr::SwapchainUsageFlags::COLOR_ATTACHMENT,
            format: format.as_raw() as _,
            sample_count: 1,
            width,
            height,
            face_count: 1,
            array_size: 1,
            mip_count: 1,
        })?;
        let images = chain
            .enumerate_images()?
            .into_iter()
            .map(vk::Image::from_raw)
            .collect();
        Ok(Self {
            chain,
            images,
            size: Size { width, height },
            format,
        })
    }

    #[allow(unsafe_code)]
    fn draw(&mut self, device: &mut VulkanDevice, id: SubmissionId, frame: &Frame) -> Result<()> {
        let index = self.chain.acquire_image()? as usize;
        self.chain.wait_image(xr::Duration::INFINITE)?;
        let submitted = self
            .images
            .get(index)
            .ok_or_else(|| "invalid OpenXR image index".to_string())
            .and_then(|target| {
                let image = *target;
                // SAFETY: The runtime has handed this exact image to our queue.
                // Its chain stays live through the final GPU drain. Release
                // synchronizes subsequent runtime use on that same queue.
                unsafe { device.submit_to_image(id, frame, image, self.format, self.size) }
            });
        let released = self.chain.release_image();
        submitted?;
        released?;
        Ok(())
    }

    fn projection(
        &self,
        view: xr::View,
        layer: u32,
    ) -> xr::CompositionLayerProjectionView<'_, xr::Vulkan> {
        let rect = xr::Rect2Di {
            offset: xr::Offset2Di { x: 0, y: 0 },
            extent: xr::Extent2Di {
                width: self.size.width as _,
                height: self.size.height as _,
            },
        };
        xr::CompositionLayerProjectionView::new()
            .pose(view.pose)
            .fov(view.fov)
            .sub_image(
                xr::SwapchainSubImage::new()
                    .swapchain(&self.chain)
                    .image_array_index(layer)
                    .image_rect(rect),
            )
    }
}

struct Active {
    pool: layers::Pool,
    eyes: Vec<Eye>,
    space: xr::Space,
    host: Headset,
}

// Last in Headset so session handles go away before closing the device.
// Cover early returns before Guard exists, including session creation.
pub(super) struct Gpu {
    pub(super) device: Option<VulkanDevice>,
    pub(super) lifecycle: Lifecycle,
}

impl Gpu {
    pub(super) fn device(&mut self) -> &mut VulkanDevice {
        self.device.as_mut().expect("open headset")
    }

    fn drain(&mut self) -> Result<()> {
        self.lifecycle
            .complete(|| self.device.as_mut().unwrap().drain_images())
    }

    fn close(&mut self) -> Result<Vec<String>> {
        let Some(device) = self.device.take() else {
            return Ok(Vec::new());
        };
        if self.lifecycle.failed {
            // Startup failed before acquiring any runtime images. Retain the
            // device and its pending uploads without another driver call.
            std::mem::forget(device);
            return Ok(Vec::new());
        }
        self.lifecycle
            .complete(|| device.close_with_validation_messages())
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        if let Err(e) = self.close() {
            super::log(true, &e.to_string());
        }
    }
}

// Never retry an uncertain completion, even from Guard::drop.
pub(super) struct Lifecycle {
    pub(super) failed: bool,
    #[cfg(target_os = "android")]
    pub(super) activity: Option<super::android::Activity>,
}

impl Lifecycle {
    fn ensure_live(&self) -> Result<()> {
        if self.failed {
            return Err("Vulkan session quarantined until process exit".into());
        }
        Ok(())
    }

    fn complete<T>(&mut self, wait: impl FnOnce() -> std::result::Result<T, String>) -> Result<T> {
        self.ensure_live()?;
        Ok(wait().inspect_err(|_| {
            self.failed = true;
            #[cfg(target_os = "android")]
            if let Some(activity) = self.activity.take() {
                activity.quarantine();
                // The abandoned device can still reference the loader.
                std::mem::forget(activity);
            }
        })?)
    }
}

// Drain on ordinary return, callback error and unwinding. If completion is
// unknowable, quarantine the entire generation rather than freeing live images.
struct Guard(Option<Active>);
impl Guard {
    fn finish(&mut self, final_replies: Option<&mut Vec<Reply>>) -> Result<()> {
        if let Some(mut active) = self.0.take() {
            if let Err(e) = active.host.gpu.drain() {
                std::mem::forget(active);
                return Err(format!("Vulkan teardown failed ({e}). The session remains allocated until process exit.").into());
            }
            if let Some(replies) = final_replies {
                *replies = active.host.gpu.device().poll();
            }
            // A generation can be abandoned at close even after a clean
            // drain, e.g. if a pipeline compiler is still inside the driver.
            let Active {
                eyes,
                pool,
                space,
                host,
            } = active;
            drop((eyes, pool, space));
            let Headset {
                session,
                waiter,
                stream,
                mut gpu,
                validation,
                ..
            } = host;
            drop((session, waiter, stream));
            let messages = gpu.close()?;
            if validation {
                check_messages(messages)?;
            }
        }
        Ok(())
    }
}

fn check_messages(messages: Vec<String>) -> Result<()> {
    let mut errors = 0;
    for message in messages {
        let fatal = !message.starts_with("WARNING:");
        if fatal {
            errors += 1;
        }
        super::log(fatal, &format!("Vulkan validation: {message}"));
    }
    if errors != 0 {
        return Err(format!("{errors} Vulkan validation errors").into());
    }
    Ok(())
}

#[test]
fn seeded_validation_error_is_fatal() {
    assert!(check_messages(vec!["WARNING: performance".into()]).is_ok());
    assert!(check_messages(vec!["ERROR: invalid resource".into()]).is_err());
}

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.finish(None);
    }
}

impl Headset {
    /// Own the render loop until the runtime exits or the callback returns
    /// None. Called once per renderable stereo pair in the session reference space. Each
    /// returned frame must present exactly one SharedTexture.
    pub fn run_stereo(
        self,
        mut render: impl FnMut(StereoFrame) -> Result<Option<[Frame; 2]>>,
    ) -> Result<()> {
        self.run_with_focus(|_| {}, |pair, _| render(pair))
    }

    /// The device generation used to match submissions with delayed replies.
    pub fn gpu_generation(&self) -> u32 {
        self.gpu.device.as_ref().expect("open headset").generation()
    }

    /// Like run_stereo, returning replies completed after the last callback.
    /// Poll once after the ordinary teardown drain, without waiting per frame.
    pub fn run_stereo_with_replies(
        self,
        mut render: impl FnMut(StereoFrame) -> Result<Option<[Frame; 2]>>,
    ) -> Result<Vec<Reply>> {
        let mut replies = Vec::new();
        self.run_layers(|_| {}, |pair, _, _| render(pair), Some(&mut replies))?;
        Ok(replies)
    }

    /// Upload persistent assets and build pipelines before the first frame.
    /// This waits for the queue and consumes setup replies before the session
    /// loop. Only resource creation and upload commands belong in this batch.
    pub fn prepare(&mut self, frame: &Frame) -> Result<()> {
        self.gpu.lifecycle.ensure_live()?;
        self.gpu.device().submit(SubmissionId(u64::MAX), frame);
        self.gpu.drain()?;
        prepared(self.gpu.device().poll())?;
        Ok(())
    }

    /// Receive focus changes even during skipped frames. Haptics apply only while focused.
    pub fn run_with_focus(
        self,
        focus: impl FnMut(bool),
        mut render: impl FnMut(StereoFrame, &mut dyn FnMut(&str)) -> Result<Option<[Frame; 2]>>,
    ) -> Result<()> {
        self.run_with_layers(focus, |frame, haptic, _| render(frame, haptic))
    }

    /// Like run_with_focus, with optional OpenXR quads sharing one texture atlas.
    pub fn run_with_layers(
        self,
        focus: impl FnMut(bool),
        render: impl FnMut(
            StereoFrame,
            &mut dyn FnMut(&str),
            &mut Layers<'_>,
        ) -> Result<Option<[Frame; 2]>>,
    ) -> Result<()> {
        self.run_layers(focus, render, None)
    }

    fn run_layers(
        self,
        focus: impl FnMut(bool),
        mut render: impl FnMut(
            StereoFrame,
            &mut dyn FnMut(&str),
            &mut Layers<'_>,
        ) -> Result<Option<[Frame; 2]>>,
        final_replies: Option<&mut Vec<Reply>>,
    ) -> Result<()> {
        self.run_eyes(
            focus,
            |pair, haptic, layers, submit| {
                let Some(frames) = render(pair, haptic, layers)? else {
                    return Ok(false);
                };
                frames.iter().try_for_each(submit)?;
                Ok(true)
            },
            final_replies,
        )
    }

    /// Like run_with_layers, but the callback submits the left eye and then the
    /// right itself, each as soon as it is built. The GPU can then work on the
    /// left eye while the CPU builds the right. Submit exactly two frames and
    /// return true, or return false to request exit.
    pub fn run_each_eye(
        self,
        focus: impl FnMut(bool),
        render: impl FnMut(
            StereoFrame,
            &mut dyn FnMut(&str),
            &mut Layers<'_>,
            &mut dyn FnMut(&Frame) -> Result<()>,
        ) -> Result<bool>,
    ) -> Result<()> {
        self.run_eyes(focus, render, None)
    }

    fn run_eyes(
        self,
        focus: impl FnMut(bool),
        mut render: impl FnMut(
            StereoFrame,
            &mut dyn FnMut(&str),
            &mut Layers<'_>,
            &mut dyn FnMut(&Frame) -> Result<()>,
        ) -> Result<bool>,
        final_replies: Option<&mut Vec<Reply>>,
    ) -> Result<()> {
        self.gpu.lifecycle.ensure_live()?;
        let instance = self.session.instance();
        if !instance
            .enumerate_environment_blend_modes(self.system, STEREO)?
            .contains(&OPAQUE)
        {
            return Err("opaque stereo projection unavailable".into());
        }
        let config = instance.enumerate_view_configuration_views(self.system, STEREO)?;
        let [left, right] = config.as_slice() else {
            return Err("expected two OpenXR views".into());
        };
        let formats = self.formats()?;
        let format = color(&formats)?;
        let eyes = vec![
            Eye::new(&self, left, format)?,
            Eye::new(&self, right, format)?,
        ];
        let (reference, space) = if self.floor {
            controls::floor_space(&self.session)?
        } else {
            let local = xr::ReferenceSpaceType::LOCAL;
            (
                local,
                self.session
                    .create_reference_space(local, xr::Posef::IDENTITY)?,
            )
        };
        super::log(false, &format!("reference {reference:?}"));
        let validation = self.validation;
        if validation {
            super::log(false, "Vulkan live validation enabled");
        }
        let mut guard = Guard(Some(Active {
            pool: layers::Pool::default(),
            eyes,
            space,
            host: self,
        }));
        let result = guard.0.as_mut().unwrap().run(reference, focus, &mut render);
        if let Err(close) = guard.finish(final_replies) {
            return match result {
                Err(run) => Err(format!("{run}. Teardown failed: {close}").into()),
                Ok(()) => Err(close),
            };
        }
        if validation && result.is_ok() {
            super::log(false, "Vulkan live validation complete");
        }
        result
    }
}

// A failed eye still owes the runtime one end call with no projection.
fn finish_frame<T>(
    rendered: Result<Option<T>>,
    end: impl FnOnce(Option<T>) -> Result<()>,
) -> Result<()> {
    match rendered {
        Ok(views) => end(views),
        Err(error) => {
            if let Err(close) = end(None) {
                return Err(format!("{error}; closing OpenXR frame also failed: {close}").into());
            }
            Err(error)
        }
    }
}

// Time the work between xrBeginFrame and xrEndFrame. Exclude waiting for
// the compositor and count only successfully submitted projections.
#[derive(Default)]
struct FrameTimings {
    epoch: u64,
    period: i64,
    frames: u32,
    over: u32,
    worst: u128,
}

impl FrameTimings {
    fn record(&mut self, elapsed: std::time::Duration, period: i64, epoch: u64) {
        // The runtime jitters the interval by nanoseconds at a steady rate.
        // Group by nominal Hz, but charge each frame its own predicted budget.
        let hz = |ns: i64| (1_000_000_000.0 / ns.max(1) as f64).round() as u64;
        if self.epoch != epoch || hz(self.period) != hz(period) {
            self.flush();
            self.epoch = epoch;
            self.period = period;
        }
        self.frames += 1;
        self.over += u32::from(elapsed.as_nanos() > period.max(1) as u128);
        self.worst = self.worst.max(elapsed.as_micros());
        if self.frames == 180 {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if self.frames == 0 {
            return;
        }
        super::log(
            false,
            &format!(
                "Vulkan projection frames={} period_ns={} cpu_over={} host_max_us={} focused={}",
                self.frames,
                self.period,
                self.over,
                self.worst,
                self.epoch % 2 == 1,
            ),
        );
        self.frames = 0;
        self.over = 0;
        self.worst = 0;
    }
}

impl Drop for FrameTimings {
    fn drop(&mut self) {
        self.flush();
    }
}

// OpenXR can report loss and regain before it offers another renderable frame.
struct Focus<F: FnMut(bool)> {
    current: bool,
    epoch: u64,
    notify: F,
}

impl<F: FnMut(bool)> Focus<F> {
    fn new(mut notify: F) -> Self {
        notify(false);
        Self {
            current: false,
            epoch: 0,
            notify,
        }
    }

    fn set(&mut self, value: bool) {
        if self.current != value {
            self.epoch += 1;
            self.current = value;
            (self.notify)(value);
        }
    }
}

impl<F: FnMut(bool)> Drop for Focus<F> {
    fn drop(&mut self) {
        self.set(false);
    }
}

fn visible_input(mut input: XrInput, focused: bool) -> XrInput {
    if !focused {
        input.hands = Default::default();
    }
    input
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod diagnostic;

impl Active {
    fn run(
        &mut self,
        reference: xr::ReferenceSpaceType,
        notify: impl FnMut(bool),
        render: &mut impl FnMut(
            StereoFrame,
            &mut dyn FnMut(&str),
            &mut Layers<'_>,
            &mut dyn FnMut(&Frame) -> Result<()>,
        ) -> Result<bool>,
    ) -> Result<()> {
        let validation = self.host.validation;
        #[cfg(windows)]
        #[allow(unsafe_code)]
        let _trace = if validation {
            let binding = self.host.gpu.device().binding()?;
            // SAFETY: the validated device outlives this scope, including on
            // callback failure and unwinding. Guard closes it after run returns.
            Some(unsafe { diagnostic::Trace::attach(binding.instance) }?)
        } else {
            None
        };
        let system = self.host.system;
        let Headset {
            session,
            waiter,
            stream,
            gpu,
            preferred_hz,
            frame_controllers,
            controller_models,
            ..
        } = &mut self.host;
        let instance = session.instance();
        let plus = instance
            .exts()
            .meta_touch_controller_plus
            .as_ref()
            .map(|_| "/interaction_profiles/meta/touch_controller_plus");
        let (mut actions, haptic) =
            controls::Controls::new(instance, session, plus, frame_controllers.clone())?;
        let mut models = controller_models
            .clone()
            .and_then(|shared| super::models::Source::new(instance, actions.hands, shared));
        let mut recenters = Vec::new();
        let mut focus = Focus::new(notify);
        let mut events = xr::EventDataBuffer::new();
        let mut running = false;
        let mut display_hz = None;
        let mut exiting = false;
        #[cfg(target_os = "android")]
        let mut exit_requested = None;
        let mut serial = 0;
        let mut first = true;
        let mut timing = FrameTimings::default();
        loop {
            while let Some(event) = session.instance().poll_event(&mut events)? {
                match event {
                    xr::Event::ReferenceSpaceChangePending(e)
                        if e.session() == session.as_raw()
                            && e.reference_space_type() == reference =>
                    {
                        recenters.push(e.change_time())
                    }
                    xr::Event::InteractionProfileChanged(e) if e.session() == session.as_raw() => {
                        actions.profile_changed(instance, session);
                        if let Some(models) = &mut models {
                            models.changed();
                        }
                    }
                    xr::Event::InteractionRenderModelsChangedEXT => {
                        if let Some(models) = &mut models {
                            models.changed();
                        }
                    }
                    xr::Event::DisplayRefreshRateChangedFB(e) => {
                        display_hz = super::refresh::valid(e.to_display_refresh_rate());
                    }
                    xr::Event::InstanceLossPending(_) => {
                        return Err("OpenXR instance loss pending".into());
                    }
                    xr::Event::SessionStateChanged(e) if e.session() == session.as_raw() => {
                        timing.flush();
                        super::log(false, &format!("session {:?}", e.state()));
                        let focused = !exiting && e.state() == xr::SessionState::FOCUSED;
                        if focus.current && !focused {
                            actions.unfocused();
                        }
                        focus.set(focused);
                        match e.state() {
                            xr::SessionState::READY => {
                                session.begin(STEREO)?;
                                super::refresh::request(session, *preferred_hz);
                                display_hz = super::refresh::current(session);
                                running = true;
                            }
                            xr::SessionState::FOCUSED => {
                                display_hz = super::refresh::current(session);
                            }
                            xr::SessionState::STOPPING => {
                                session.end()?;
                                running = false;
                                if exiting {
                                    return Ok(());
                                }
                            }
                            xr::SessionState::EXITING => return Ok(()),
                            xr::SessionState::LOSS_PENDING => {
                                return Err("OpenXR session loss pending".into());
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
            // A destroyed Activity can no longer supply renderable views.
            // Observe it here even before READY or during a system menu.
            #[cfg(target_os = "android")]
            if !exiting && gpu.lifecycle.activity.as_ref().is_some_and(|a| a.stopped()) {
                if !running {
                    return Ok(());
                }
                focus.set(false);
                session.request_exit()?;
                exit_requested = Some(std::time::Instant::now());
                exiting = true;
            }
            #[cfg(target_os = "android")]
            if exit_requested
                .is_some_and(|start| start.elapsed() >= std::time::Duration::from_secs(3))
            {
                return Err("OpenXR did not stop after exit was requested".into());
            }
            let focused = focus.current;
            if !running {
                std::thread::sleep(std::time::Duration::from_millis(10));
                continue;
            }
            if validation {
                check_messages(gpu.device().take_validation_messages())?;
            }
            let device = gpu.device();
            let state = waiter.wait()?;
            let time = state.predicted_display_time;
            stream.begin()?;
            let started = std::time::Instant::now();
            let rendered = (|| -> Result<Option<[xr::View; 2]>> {
                if !state.should_render || exiting {
                    return Ok(None);
                }
                controls::apply_recenters(&mut recenters, time, || actions.recentered());
                let input =
                    visible_input(actions.frame(session, &self.space, time, focused), focused);
                if let Some(models) = &mut models {
                    models.update(session, &actions.grip, time);
                }
                let (flags, views) = session.locate_views(STEREO, time, &self.space)?;
                if !flags.contains(
                    xr::ViewStateFlags::POSITION_VALID | xr::ViewStateFlags::ORIENTATION_VALID,
                ) {
                    return Ok(None);
                }
                let [left, right] = views.as_slice() else {
                    return Err("missing stereo view".into());
                };
                if !controls::valid_pose(left.pose) || !controls::valid_pose(right.pose) {
                    return Ok(None);
                }
                let views = [*left, *right];
                let submissions = [SubmissionId(serial + 1), SubmissionId(serial + 2)];
                let input = StereoFrame {
                    input,
                    focused,
                    focus_epoch: focus.epoch,
                    time,
                    period: state.predicted_display_period,
                    display_hz,
                    views,
                    sizes: [self.eyes[0].size, self.eyes[1].size],
                    submissions,
                    replies: device.poll(),
                };
                let mut layers = self.pool.begin(session, system, self.eyes[0].format);
                let mut drawn = 0;
                let eyes = &mut self.eyes;
                let going = render(
                    input,
                    &mut |request| {
                        if focused {
                            actions.vibrate(&haptic, session, request);
                        }
                    },
                    &mut layers,
                    &mut |frame| {
                        let eye = eyes.get_mut(drawn).ok_or("more than two eye frames")?;
                        eye.draw(device, submissions[drawn], frame)?;
                        drawn += 1;
                        Ok(())
                    },
                )?;
                serial += drawn as u64;
                if !going {
                    focus.set(false);
                    session.request_exit()?;
                    #[cfg(target_os = "android")]
                    {
                        exit_requested = Some(std::time::Instant::now());
                    }
                    exiting = true;
                    return Ok(None);
                }
                if drawn != 2 {
                    return Err("missing eye frame".into());
                }
                self.pool.upload(device, &mut serial)?;
                Ok(Some(views))
            })();
            finish_frame(rendered, |views| {
                if let Some(views) = views {
                    let projection =
                        std::array::from_fn::<_, 2, _>(|i| self.eyes[i].projection(views[i], 0));
                    let quads = self.pool.quads(&self.space);
                    let layer = xr::CompositionLayerProjection::new()
                        .space(&self.space)
                        .views(&projection)
                        .layer_flags(if quads.iter().any(|q| q.0) {
                            xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA
                        } else {
                            xr::CompositionLayerFlags::EMPTY
                        });
                    let host = started.elapsed();
                    let submitted = if quads.is_empty() {
                        stream.end(time, OPAQUE, &[&layer])
                    } else {
                        let mut layers: Vec<&xr::CompositionLayerBase<'_, xr::Vulkan>> =
                            Vec::with_capacity(quads.len() + 1);
                        for (under, quad) in &quads {
                            if *under {
                                layers.push(quad);
                            }
                        }
                        layers.push(&layer);
                        for (under, quad) in &quads {
                            if !under {
                                layers.push(quad);
                            }
                        }
                        stream.end(time, OPAQUE, &layers)
                    };
                    match submitted {
                        Err(
                            e @ (xr::sys::Result::ERROR_LAYER_INVALID
                            | xr::sys::Result::ERROR_LAYER_LIMIT_EXCEEDED
                            | xr::sys::Result::ERROR_POSE_INVALID
                            | xr::sys::Result::ERROR_VALIDATION_FAILURE),
                        ) if !quads.is_empty() => {
                            drop(quads);
                            self.pool.disable(e);
                            return Ok(());
                        }
                        result => result?,
                    }
                    drop(quads);
                    self.pool.submitted();
                    timing.record(host, state.predicted_display_period.as_nanos(), focus.epoch);
                    if first {
                        first = false;
                        super::log(false, "Vulkan stereo mode TwoPass");
                        super::log(false, "Vulkan stereo projection submitted");
                    }
                } else {
                    stream.end(time, OPAQUE, &[])?;
                }
                Ok(())
            })?;
        }
    }
}

#[cfg(test)]
#[test]
fn requires_srgb_and_preserves_runtime_preference() {
    use vk::Format as F;
    assert!(color(&[F::R8G8B8A8_UNORM]).is_err());
    assert_eq!(
        color(&[F::R8G8B8A8_UNORM, F::B8G8R8A8_SRGB, F::R8G8B8A8_SRGB]).unwrap(),
        F::B8G8R8A8_SRGB
    );
}

#[cfg(test)]
#[test]
fn failed_eye_and_skipped_frame_end_without_a_layer() {
    let mut layers = Vec::new();
    for result in [Ok(None), Ok(Some([0, 1])), Err("right eye failed".into())] {
        let failed = result.is_err();
        let finished = finish_frame(result, |pair| {
            layers.push(pair);
            Ok(())
        });
        assert_eq!(finished.is_err(), failed);
    }
    assert_eq!(layers, [None, Some([0, 1]), None]);
}

impl StereoFrame {
    /// Use the same predicted poses and asymmetric fields of view that the
    /// compositor receives. Coordinates are in metres in the session reference space.
    pub fn cameras(&self, near: f32) -> Result<[crate::EyeCamera; 2]> {
        Ok([
            camera(self.views[0], self.sizes[0], near)?,
            camera(self.views[1], self.sizes[1], near)?,
        ])
    }
}

fn camera(view: xr::View, size: Size, near: f32) -> Result<crate::EyeCamera> {
    use exact_game_core::math::{tan, Pose, Quat, Vec3};
    let p = view.pose.position;
    let q = view.pose.orientation;
    let pose = Pose {
        translation: Vec3::new(p.x, p.y, p.z),
        rotation: Quat {
            x: q.x,
            y: q.y,
            z: q.z,
            w: q.w,
        },
        ..Pose::IDENTITY
    };
    let f = view.fov;
    let angles = [f.angle_left, f.angle_right, f.angle_down, f.angle_up];
    if angles
        .iter()
        .any(|a| a.abs() >= std::f32::consts::FRAC_PI_2)
    {
        return Err("invalid OpenXR field of view".into());
    }
    crate::EyeCamera::frustum(pose, angles.map(tan), near, [size.width, size.height])
        .ok_or_else(|| "invalid OpenXR eye pose, frustum or target".into())
}

#[cfg(test)]
mod tests;
