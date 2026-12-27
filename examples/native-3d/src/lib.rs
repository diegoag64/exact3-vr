#![deny(unsafe_op_in_unsafe_fn)]
#![cfg(any(windows, target_os = "android"))]
mod counter;
mod fixture;
#[cfg(windows)]
mod probe;
mod room;
mod timings;
use exact_game_quest_vulkan::{
    self as host,
    gpu::{Capabilities, ReplyBody},
    Headset,
};
use exact_vr_native::Output;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cfg(windows)]
pub fn desktop() -> Result<()> {
    let exe = std::env::current_exe()?;
    let bytes = std::fs::read(exe.with_file_name("native.vk"))?;
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [mode] if mode == "--offscreen-counter" => probe::counter(&bytes),
        [mode, path] if mode == "--offscreen" => probe::run(&bytes, std::path::Path::new(path)),
        [tracking, unworn]
            if tracking == "--tracking"
                && unworn == "--unworn"
                && std::env::var("EXACT_XR_VALIDATE").as_deref() == Ok("1") =>
        {
            // SAFETY: the launcher stages the pinned loader beside this process.
            let headset = unsafe {
                host::windows::open(
                    &exe.with_file_name("openxr_loader.dll"),
                    "Native Stereo",
                    timings::capabilities(Capabilities::BASE_INSTANCE),
                    true,
                )?
            };
            run(headset, &bytes)?;
            host::log(false, "Native closed");
            Ok(())
        }
        _ => Err("use tools/native.mjs".into()),
    }
}
// Focus may be lost and regained while OpenXR skips rendering. Check the
// epoch before accepting even the frame that ends a timed run.
#[derive(Default)]
struct ContinuousFocus(Option<u64>);

impl ContinuousFocus {
    fn observe(&mut self, focused: bool, epoch: u64) -> Result<()> {
        match self.0 {
            None if focused => self.0 = Some(epoch),
            Some(start) if !focused || epoch != start => {
                return Err("lost focus during native probe".into())
            }
            _ => {}
        }
        Ok(())
    }
}

#[test]
fn focus_must_remain_unbroken_after_startup() {
    let mut focus = ContinuousFocus::default();
    focus.observe(false, 0).unwrap();
    focus.observe(true, 1).unwrap();
    focus.observe(true, 1).unwrap();
    assert!(focus.observe(true, 3).is_err());
    assert!(focus.observe(false, 2).is_err());
}

fn observe_replies(replies: &[host::gpu::Reply], gpu: &mut Option<timings::Timings>) -> Result<()> {
    for reply in replies {
        match &reply.body {
            ReplyBody::Fault { reason, .. } => return Err(reason.clone().into()),
            ReplyBody::Refused(r) => return Err(format!("native frame refused {r:?}").into()),
            ReplyBody::DeviceLost { .. } => return Err("native GPU device lost".into()),
            _ => {}
        }
        if let Some(timings) = gpu {
            timings.observe(reply);
        }
    }
    Ok(())
}

fn run(mut headset: Headset, bytes: &[u8]) -> Result<()> {
    #[cfg(target_os = "android")]
    if option_env!("EXACT_VK_SCRIPTED") != Some("1") {
        return Err("requires isolated scripted APK".into());
    }
    let samples = option_env!("EXACT_NATIVE_COUNTER");
    let counter = samples.is_some() && cfg!(target_os = "android");
    let mut ticket = counter::Ticket::default();
    let (mut scene, models) = if counter {
        counter::build(if samples == Some("1") {
            host::gpu::SampleCount::One
        } else {
            host::gpu::SampleCount::Two
        })?
    } else {
        let (scene, models) = room::room()?;
        (scene, [models, Vec::new()])
    };
    let mut refresh = host::TestRefresh::configure(&mut headset)?;
    headset.register_manifest(bytes)?;
    let mut n = 0u32;
    let soak = cfg!(target_os = "android") && option_env!("EXACT_NATIVE_SOAK") == Some("1");
    let mut focus = ContinuousFocus::default();
    let mut steady = None;
    let mut costs = Vec::with_capacity(900);
    let mut gpu = timings::enabled().then(|| {
        scene.record_pass_names();
        timings::Timings::new(headset.gpu_generation())
    });
    let final_replies = headset.run_stereo_with_replies(|mut pair| {
        observe_replies(&pair.replies, &mut gpu)?;
        focus.observe(pair.focused, pair.focus_epoch)?;
        if soak && steady.is_some_and(|t: std::time::Instant| t.elapsed().as_secs() >= 600) {
            host::log(
                false,
                &format!(
                    "NATIVE_SOAK steady_ms={}",
                    steady.unwrap().elapsed().as_millis()
                ),
            );
            return Ok(None);
        }
        if !soak && n == 1080 {
            return Ok(None);
        }
        refresh.observe(&pair);
        let start = std::time::Instant::now();
        let x = room::motion(n);
        for (view, dx) in pair.views.iter_mut().zip([-0.032, 0.032]) {
            view.pose.position.x = x + dx;
            view.pose.position.y = 0.;
            view.pose.position.z = 0.;
            view.pose.orientation.x = 0.;
            view.pose.orientation.y = 0.;
            view.pose.orientation.z = 0.;
            view.pose.orientation.w = 1.;
        }
        let eyes = pair.cameras(0.04)?;
        if counter && pair.focused {
            ticket.script(n);
        }
        let frames = scene.frames(eyes, &models[usize::from(ticket.ready)], Output::Shared)?;
        if pair.focused {
            if n == 180 {
                steady = Some(std::time::Instant::now());
                host::log(
                    false,
                    &format!(
                        "NATIVE_STEADY eyes={:?} period_ns={}",
                        eyes.map(|e| e.size()),
                        pair.period.as_nanos()
                    ),
                );
            }
            if n >= 180 {
                costs.push(start.elapsed().as_micros());
                if let Some(timings) = &mut gpu {
                    timings.track(pair.submissions, scene.pass_names().unwrap())?;
                }
            }
            n += 1;
        }
        Ok(Some(frames))
    })?;
    observe_replies(&final_replies, &mut gpu)?;
    if (!soak && n != 1080) || costs.is_empty() {
        return Err(format!("incomplete native run {n}").into());
    }
    if counter {
        if !ticket.ready {
            return Err("script missed ticket".into());
        }
        let actual = match scene.verified_samples() {
            Some(host::gpu::SampleCount::One) => 1,
            Some(host::gpu::SampleCount::Two) => 2,
            _ => return Err("unverified counter attachments".into()),
        };
        host::log(
            false,
            &format!("NATIVE_COUNTER verified_samples={actual} ticket=done"),
        );
    }
    if let Some(timings) = gpu {
        timings.report()?;
    }
    costs.sort_unstable();
    host::log(
        false,
        &format!(
            "NATIVE_OK focused={n} build_p50_us={} build_p95_us={}",
            costs[(costs.len() - 1) / 2],
            costs[(costs.len() * 95).div_ceil(100) - 1]
        ),
    );
    Ok(())
}
#[cfg(target_os = "android")]
use host::android::{self, jni};
#[cfg(target_os = "android")]
/// # Safety
/// The Android activity owns the JNI arguments for this entire render call.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_exact_quest_QuestActivity_run(
    env: *mut jni::JNIEnv,
    activity: jni::jobject,
    shaders: jni::jbyteArray,
) {
    // SAFETY: Called on the attached activity thread. Nothing escapes the call.
    match std::panic::catch_unwind(|| unsafe {
        let mut caps = Capabilities::BASE_INSTANCE;
        if option_env!("EXACT_NATIVE_COUNTER") == Some("2") {
            caps = caps | Capabilities::SAMPLE_COUNT_TWO;
        }
        android::run(env, activity, shaders, timings::capabilities(caps), run)
    }) {
        Ok(Ok(())) => host::log(false, "Native closed"),
        Ok(Err(error)) => host::log(true, &format!("Native failed: {error}")),
        Err(_) => host::log(true, "Native panicked"),
    }
}
