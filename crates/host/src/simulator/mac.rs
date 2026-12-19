//! macOS simulator window. winit delivers keyboard and mouse events and
//! softbuffer shows the application's RGBA image without a GPU surface.
use super::{Image, Keyboard, Result};
use std::{num::NonZeroU32, rc::Rc, time::Duration};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, ModifiersState, PhysicalKey},
    platform::pump_events::{EventLoopExtPumpEvents, PumpStatus},
    window::{Window as Native, WindowId},
};

type Surface = softbuffer::Surface<Rc<Native>, Rc<Native>>;

pub(super) struct Window {
    events: EventLoop<()>,
    state: State,
}

struct State {
    window: Option<(Rc<Native>, Surface)>,
    error: Option<String>,
    keys: [bool; 128],
    cursor: [f64; 2],
    modifiers: ModifiersState,
    /// The key code a left press set, so Control-click releases correctly.
    left: Option<u8>,
    focused: bool,
    closed: bool,
}

impl Window {
    pub fn new() -> Result<Self> {
        let events = EventLoop::new()?;
        let mut window = Self {
            events,
            state: State {
                window: None,
                error: None,
                keys: [false; 128],
                cursor: [0.; 2],
                modifiers: ModifiersState::empty(),
                left: None,
                focused: false,
                closed: false,
            },
        };
        // The first pump delivers `resumed`, which creates the window.
        while window.state.window.is_none() {
            if window.closed() {
                let error = window.state.error.take();
                return Err(error
                    .unwrap_or_else(|| "simulator window closed".into())
                    .into());
            }
        }
        Ok(window)
    }
    pub fn active(&self) -> bool {
        self.state.focused
    }
    pub fn sample(&self) -> Option<Keyboard> {
        self.state.focused.then_some(Keyboard {
            keys: self.state.keys,
            cursor: self.state.cursor,
        })
    }
    pub fn set_title(&self, title: &str) {
        if let Some((window, _)) = &self.state.window {
            window.set_title(title);
        }
    }
    pub fn present(&mut self, image: Image) -> Result<()> {
        image.check()?;
        let Some((window, surface)) = &mut self.state.window else {
            return Err("lost simulator window".into());
        };
        let size = window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return Ok(());
        };
        surface.resize(w, h)?;
        let mut buffer = surface.buffer_mut()?;
        blit(&image, size.width, size.height, &mut buffer);
        window.pre_present_notify();
        buffer.present()?;
        Ok(())
    }
    pub(super) fn closed(&mut self) -> bool {
        let status = self
            .events
            .pump_app_events(Some(Duration::ZERO), &mut self.state);
        matches!(status, PumpStatus::Exit(_)) || self.state.closed
    }
}

/// Letterbox the image into a 0RGB buffer with nearest sampling.
fn blit(image: &Image, width: u32, height: u32, out: &mut [u32]) {
    let scale = (width as f32 / image.width as f32).min(height as f32 / image.height as f32);
    let (dw, dh) = (
        (scale * image.width as f32) as u32,
        (scale * image.height as f32) as u32,
    );
    let (x0, y0) = ((width - dw) / 2, (height - dh) / 2);
    out.fill(0);
    if dw == 0 || dh == 0 {
        return;
    }
    for y in 0..dh {
        let sy = (y as u64 * image.height as u64 / dh as u64) as usize;
        let row = &mut out[((y0 + y) * width + x0) as usize..][..dw as usize];
        for (x, pixel) in row.iter_mut().enumerate() {
            let sx = x * image.width as usize / dw as usize;
            let i = (sy * image.width as usize + sx) * 4;
            let [r, g, b] = [0, 1, 2].map(|c| u32::from(image.rgba[i + c]));
            *pixel = r << 16 | g << 8 | b;
        }
    }
}

/// Map physical keys to the Windows virtual-key codes the rig reads.
fn virtual_key(code: KeyCode) -> Option<u8> {
    use KeyCode::*;
    const LETTERS: [KeyCode; 26] = [
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO,
        KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
    ];
    const DIGITS: [KeyCode; 10] = [
        Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
    ];
    if let Some(i) = LETTERS.iter().position(|&k| k == code) {
        return Some(b'A' + i as u8);
    }
    if let Some(i) = DIGITS.iter().position(|&k| k == code) {
        return Some(b'0' + i as u8);
    }
    Some(match code {
        Escape => 27,
        ShiftLeft | ShiftRight => 16,
        ArrowLeft => 37,
        ArrowUp => 38,
        ArrowRight => 39,
        ArrowDown => 40,
        F5 => 116,
        F9 => 120,
        F12 => 123,
        _ => return None,
    })
}

impl ApplicationHandler for State {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let created = (|| -> Result<(Rc<Native>, Surface)> {
            let window = Rc::new(
                events.create_window(
                    Native::default_attributes()
                        .with_title("Exact3 VR")
                        .with_inner_size(LogicalSize::new(1010., 850.)),
                )?,
            );
            let context = softbuffer::Context::new(window.clone())?;
            let surface = Surface::new(&context, window.clone())?;
            Ok((window, surface))
        })();
        match created {
            Ok(window) => {
                window.0.focus_window();
                self.window = Some(window);
            }
            Err(error) => {
                self.error = Some(error.to_string());
                self.closed = true;
                events.exit();
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested | WindowEvent::Destroyed => {
                self.closed = true;
                events.exit();
            }
            WindowEvent::Focused(focused) => {
                self.focused = focused;
                if !focused {
                    // Releases go to another app while unfocused.
                    self.keys = [false; 128];
                    self.left = None;
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    if let Some(k) = virtual_key(code) {
                        self.keys[k as usize] = event.state == ElementState::Pressed;
                    }
                }
            }
            // Match the Windows turn rate on Retina displays by using points.
            WindowEvent::CursorMoved { position, .. } => {
                let scale = self.window.as_ref().map_or(1., |(w, _)| w.scale_factor());
                let position = position.to_logical::<f64>(scale);
                self.cursor = [position.x, position.y];
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                match button {
                    // Control-click is the standard secondary click on a Mac.
                    MouseButton::Left if pressed => {
                        let k = if self.modifiers.control_key() { 2 } else { 1 };
                        self.keys[k] = true;
                        self.left = Some(k as u8);
                    }
                    MouseButton::Left => {
                        if let Some(k) = self.left.take() {
                            self.keys[k as usize] = false;
                        }
                    }
                    MouseButton::Right => self.keys[2] = pressed,
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

#[test]
fn keys_match_the_windows_bindings() {
    assert_eq!(virtual_key(KeyCode::KeyW), Some(b'W'));
    assert_eq!(virtual_key(KeyCode::Digit3), Some(b'3'));
    assert_eq!(virtual_key(KeyCode::Escape), Some(27));
    assert_eq!(virtual_key(KeyCode::F12), Some(123));
    assert_eq!(virtual_key(KeyCode::ArrowDown), Some(40));
    assert_eq!(virtual_key(KeyCode::Tab), None);
}

#[test]
fn blit_letterboxes_and_converts_to_0rgb() {
    let image = Image {
        width: 2,
        height: 1,
        rgba: vec![255, 0, 0, 255, 0, 0, 255, 255],
    };
    let mut out = vec![7; 4 * 4];
    blit(&image, 4, 4, &mut out);
    let rows: Vec<_> = out.chunks(4).collect();
    assert_eq!(rows[0], [0; 4]);
    assert_eq!(rows[1], [0xff0000, 0xff0000, 0xff, 0xff]);
    assert_eq!(rows[2], [0xff0000, 0xff0000, 0xff, 0xff]);
    assert_eq!(rows[3], [0; 4]);
}
