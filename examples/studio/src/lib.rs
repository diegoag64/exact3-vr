#![deny(unsafe_op_in_unsafe_fn)]
// Workshop's tests cover the shared chime on every host.
#[cfg(any(windows, target_os = "android"))]
#[path = "../../workshop/src/audio.rs"]
mod audio;
#[cfg(any(windows, target_os = "android", test))]
mod game;
#[cfg(any(windows, target_os = "android"))]
mod scene;
#[cfg(windows)]
mod simulator;
#[cfg(windows)]
pub use simulator::desktop;

#[cfg(any(windows, target_os = "android"))]
use {
    exact_game_quest_vulkan::{self as host, Headset},
    exact_game_xr::XrHand,
    exact_gpu_device::Capabilities,
    exact_vr_native::Output,
    std::sync::{atomic::Ordering::Relaxed, Arc},
};
#[cfg(any(windows, target_os = "android"))]
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cfg(any(windows, target_os = "android"))]
fn run(mut headset: Headset, bytes: &[u8], scripted: bool) -> Result<()> {
    let mut lane = scene::Lane::new()?;
    let mut refresh = if scripted {
        Some(host::TestRefresh::configure(&mut headset)?)
    } else {
        #[cfg(target_os = "android")]
        headset.prefer_refresh_rate(90.)?;
        None
    };
    headset.register_manifest(bytes)?;
    let bell = Arc::new(audio::Bell::default());
    #[cfg(windows)]
    let _stream = audio::open(bell.clone())?;
    #[cfg(target_os = "android")]
    let output = std::cell::RefCell::new(audio::open(bell.clone()));
    let mut session = game::Session::new()?;
    let mut n = 0;
    let mut pulses = 0;
    let mut epoch = None;
    let mut times = Vec::new();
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
            if let Some(test) = refresh.as_mut() {
                test.observe(&pair);
            }
            let start = scripted.then(std::time::Instant::now);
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
                if scripted && n == 180 && (session.sim.hash() != 0x66ebc237294c3d23 || pulses != 3)
                {
                    return Err(format!(
                        "studio mismatch {:016x} events={pulses}",
                        session.sim.hash()
                    )
                    .into());
                }
            }
            if scripted && n == 141 && session.board().scene != 3 {
                return Err("missed landing".into());
            }
            lane.draw(session.board(), pair.input);
            let frames = lane
                .scene
                .frames(pair.cameras(0.035)?, &lane.models, Output::Shared)?;
            if let Some(start) = start {
                if pair.focused && n > 30 {
                    times.push(start.elapsed().as_micros());
                }
            }
            Ok(Some(frames))
        },
    )?;
    if scripted {
        if n != 270 || !bell.played.load(Relaxed) || pulses != 3 {
            return Err(format!("incomplete studio run: {n} pairs, {pulses} actions").into());
        }
        times.sort_unstable();
        host::log(
            false,
            &format!(
                "STUDIO_OK pairs=270 actions=3 audio=nonzero build_p95_us={}",
                times[227]
            ),
        );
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
        android::run(
            env,
            activity,
            shaders,
            Capabilities::BASE_INSTANCE,
            |headset, bytes| {
                run(
                    headset,
                    bytes,
                    option_env!("EXACT_VK_SCRIPTED") == Some("1"),
                )
            },
        )
    }) {
        Ok(Ok(())) => host::log(false, "Studio closed"),
        Ok(Err(error)) => host::log(true, &format!("Studio failed: {error}")),
        Err(_) => host::log(true, "Studio panicked"),
    }
}
