//! A short decaying chime. The game thread only publishes a trigger.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
#[cfg(any(windows, target_os = "android", target_os = "macos"))]
use std::sync::Arc;
#[derive(Default)]
pub struct Bell {
    pub hit: AtomicBool,
    pub played: AtomicBool,
    cursor: AtomicU32,
    #[cfg(target_os = "android")]
    rate: AtomicU32,
    #[cfg(target_os = "android")]
    pause: AtomicU32,
}
impl Bell {
    fn render(&self, rate: u32, frames: usize, mut write: impl FnMut(usize, f32)) {
        let mut n = if self.hit.swap(false, Relaxed) {
            1
        } else {
            self.cursor.load(Relaxed)
        };
        for i in 0..frames {
            let sample = if n == 0 || n >= rate / 7 {
                0.
            } else {
                let t = n as f32 / rate as f32;
                n += 1;
                let s = 0.14 * (1. - 7. * t) * (t * std::f32::consts::TAU * 660.).sin();
                if n == 3 {
                    self.played.store(true, Relaxed);
                }
                s
            };
            write(i, sample);
        }
        self.cursor.store(n, Relaxed);
    }
}

#[cfg(any(windows, target_os = "macos"))]
pub fn open(bell: Arc<Bell>) -> super::Result<cpal::Stream> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("missing audio device")?;
    let config = device.default_output_config()?.config();
    let channels = config.channels as usize;
    let rate = config.sample_rate;
    let stream = device.build_output_stream(
        config,
        move |out: &mut [f32], _: &cpal::OutputCallbackInfo| {
            bell.render(rate, out.len() / channels, |i, value| {
                out[i * channels..(i + 1) * channels].fill(value)
            });
        },
        |err| eprintln!("Audio output: {err}"),
        None,
    )?;
    stream.play()?;
    Ok(stream)
}

#[cfg(target_os = "android")]
pub fn open(bell: Arc<Bell>) -> exact_game_android::MobileAudioController {
    exact_game_android::MobileAudioController::new(bell, |source| {
        exact_game_android_surface_ffi::open_aaudio_stream(source, Arc::new(|| {})).map(Some)
    })
}
#[cfg(target_os = "android")]
impl exact_game_host::AudioPull for Bell {
    fn configure(&self, hz: u32) -> Result<(), exact_game_host::Refusal> {
        self.rate.store(hz, Relaxed);
        Ok(())
    }
    fn active_sample_rate(&self) -> u32 {
        self.rate.load(Relaxed)
    }
    fn set_pause_bit(&self, bit: u32, paused: bool) {
        if paused {
            self.pause.fetch_or(bit, Relaxed);
        } else {
            self.pause.fetch_and(!bit, Relaxed);
        }
    }
    fn pause_bits(&self) -> u32 {
        self.pause.load(Relaxed)
    }
    fn render_interleaved_realtime(&self, out: &mut [f32], rate: u32) -> u32 {
        out.fill(0.);
        if rate != self.active_sample_rate() {
            return rate;
        }
        if self.pause_bits() == 0 {
            self.render(rate, out.len() / 2, |i, v| {
                out[2 * i] = v;
                out[2 * i + 1] = v;
            });
        }
        0
    }
    fn render_planar_realtime(&self, left: &mut [f32], right: &mut [f32], rate: u32) -> u32 {
        left.fill(0.);
        right.fill(0.);
        if rate != self.active_sample_rate() {
            return rate;
        }
        if self.pause_bits() == 0 {
            self.render(rate, left.len().min(right.len()), |i, v| {
                left[i] = v;
                right[i] = v;
            });
        }
        0
    }
}

#[cfg(test)]
#[test]
fn silent_until_triggered_then_decays() {
    let bell = Bell::default();
    bell.render(48000, 128, |_, v| assert_eq!(v, 0.));
    bell.hit.store(true, Relaxed);
    let mut peak = 0f32;
    bell.render(48000, 8000, |_, v| peak = peak.max(v.abs()));
    assert!(peak > 0.1);
    bell.render(48000, 128, |_, v| assert_eq!(v, 0.));
}
