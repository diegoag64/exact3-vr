#![deny(unsafe_op_in_unsafe_fn)]
#![cfg(any(windows, target_os = "android"))]
#[cfg(windows)]
mod probe;
mod room;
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
                    Capabilities::BASE_INSTANCE,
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
fn run(mut headset: Headset, bytes: &[u8]) -> Result<()> {
    #[cfg(target_os = "android")]
    if option_env!("EXACT_VK_SCRIPTED") != Some("1") {
        return Err("requires isolated scripted APK".into());
    }
    let (mut scene, models) = room::room()?;
    #[cfg(target_os = "android")]
    headset.prefer_refresh_rate(90.)?;
    headset.register_manifest(bytes)?;
    let mut n = 0u32;
    let mut costs = Vec::with_capacity(900);
    headset.run_stereo(|mut pair| {
        for reply in &pair.replies {
            match &reply.body {
                ReplyBody::Fault { reason, .. } => return Err(reason.clone().into()),
                ReplyBody::Refused(r) => return Err(format!("native frame refused {r:?}").into()),
                _ => {}
            }
        }
        if n == 1080 {
            return Ok(None);
        }
        if n > 0 && !pair.focused {
            return Err("lost focus during native probe".into());
        }
        let start = std::time::Instant::now();
        let x = (n as f32 * std::f32::consts::TAU / 180.).sin() * 0.14;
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
        let frames = scene.frames(eyes, &models, Output::Shared)?;
        if pair.focused {
            if n == 180 {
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
                costs.push(start.elapsed().as_micros())
            }
            n += 1;
        }
        Ok(Some(frames))
    })?;
    if n != 1080 {
        return Err(format!("incomplete native run {n}").into());
    }
    costs.sort_unstable();
    host::log(
        false,
        &format!(
            "NATIVE_OK focused={n} build_p50_us={} build_p95_us={}",
            costs[449], costs[854]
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
        android::run(env, activity, shaders, Capabilities::BASE_INSTANCE, run)
    }) {
        Ok(Ok(())) => host::log(false, "Native closed"),
        Ok(Err(error)) => host::log(true, &format!("Native failed: {error}")),
        Err(_) => host::log(true, "Native panicked"),
    }
}
