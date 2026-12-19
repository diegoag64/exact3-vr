#![deny(unsafe_op_in_unsafe_fn)]
#[cfg(any(windows, target_os = "android", target_os = "macos", test))]
mod audio;
#[cfg(any(windows, target_os = "android", target_os = "macos", test))]
mod game;
#[cfg(any(windows, target_os = "android", target_os = "macos"))]
mod scene;
#[cfg(any(windows, target_os = "macos"))]
mod simulator;
#[cfg(any(windows, target_os = "macos"))]
pub use simulator::desktop;

#[cfg(any(windows, target_os = "android", target_os = "macos"))]
use {
    exact_game_quest_vulkan as host,
    exact_gpu_device::ShaderKey,
    exact_vr_blocks::{frames, Output},
    std::sync::{atomic::Ordering::Relaxed, Arc},
};
#[cfg(any(windows, target_os = "android"))]
use {exact_game_quest_vulkan::Headset, exact_game_xr::XrHand};
#[cfg(any(windows, target_os = "android", target_os = "macos"))]
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cfg(any(windows, target_os = "android"))]
fn key(bytes: &[u8]) -> Result<ShaderKey> {
    let bundle = exact_gpu_manifest::decode_vulkan_manifest(bytes)?;
    let [shader] = bundle.as_slice() else {
        return Err("expected one workshop shader".into());
    };
    Ok(shader.reflection.key)
}

#[cfg(any(windows, target_os = "android"))]
pub fn run(mut headset: Headset, bytes: &[u8]) -> Result<()> {
    let scripted = option_env!("EXACT_VK_SCRIPTED") == Some("1");
    #[cfg(windows)]
    if scripted {
        return Err("use the simulator for Windows automation".into());
    }
    let shader = key(bytes)?;
    headset.register_manifest(bytes)?;
    let bell = Arc::new(audio::Bell::default());
    #[cfg(windows)]
    let _stream = audio::open(bell.clone())?;
    #[cfg(target_os = "android")]
    let output = std::cell::RefCell::new(audio::open(bell.clone()));
    let mut session = game::Session::new()?;
    let mut vertices = Vec::new();
    let mut first = true;
    let mut n = 0;
    let mut pulses = 0;
    let mut epoch = None;
    headset.run_with_focus(
        |_active| {
            #[cfg(target_os = "android")]
            output.borrow_mut().set_foreground(_active);
        },
        |mut pair, haptic| {
            #[cfg(target_os = "android")]
            output.borrow_mut().poll();
            if scripted && n == 270 {
                return Ok(None);
            }
            if epoch != Some(pair.focus_epoch) {
                session.focus_changed();
                epoch = Some(pair.focus_epoch);
            }
            let time = if scripted {
                if n > 0 && !pair.focused {
                    return Err("lost focus during scripted action".into());
                }
                pair.input = game::sample(n.min(179));
                for (view, dx) in pair.views.iter_mut().zip([-0.032, 0.032]) {
                    view.pose.position.x = dx;
                    view.pose.position.y = 1.6;
                    view.pose.position.z = 0.;
                    view.pose.orientation.x = 0.;
                    view.pose.orientation.y = 0.;
                    view.pose.orientation.z = 0.;
                    view.pose.orientation.w = 1.;
                }
                n as i64 * 1_000_000_000 / 90
            } else {
                pair.time.as_nanos()
            };
            if pair.focused {
                if let Some(hand) = session.update(pair.input, time)? {
                    bell.hit.store(true, Relaxed);
                    haptic(match hand {
                        XrHand::Left => r#"{"xr":{"hand":"left","amplitude":0.35,"seconds":0.04}}"#,
                        XrHand::Right => {
                            r#"{"xr":{"hand":"right","amplitude":0.35,"seconds":0.04}}"#
                        }
                    });
                    pulses += 1;
                }
                n += 1;
                if scripted && n == 180 && (session.sim.hash() != 0x44cd6a89357f8c91 || pulses != 3)
                {
                    return Err(format!(
                        "workshop mismatch {:016x} events={pulses}",
                        session.sim.hash()
                    )
                    .into());
                }
            }
            scene::draw(&mut vertices, session.board(), pair.input);
            let views = pair.cameras(0.035)?.map(|c| (*c.matrix(), c.size()));
            let pair = frames(shader, views, &vertices, first, Output::Shared);
            first = false;
            Ok(Some(pair))
        },
    )?;
    if scripted {
        if n != 270 || !bell.played.load(Relaxed) || pulses != 3 {
            return Err(format!("incomplete workshop run: {n} pairs, {pulses} actions").into());
        }
        host::log(false, "WORKSHOP_OK pairs=270 actions=3 audio=nonzero");
    }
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
        android::run(env, activity, shaders, Default::default(), run)
    }) {
        Ok(Ok(())) => host::log(false, "Workshop closed"),
        Ok(Err(error)) => host::log(true, &format!("Workshop failed: {error}")),
        Err(_) => host::log(true, "Workshop panicked"),
    }
}
