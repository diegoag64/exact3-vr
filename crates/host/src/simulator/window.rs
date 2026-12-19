use super::{Image, Keyboard, Result};
use std::ptr::{null, null_mut};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::GetKeyState, WindowsAndMessaging::*},
    },
};

pub(super) struct Window(pub HWND);

impl Window {
    pub fn new() -> Result<Self> {
        Self::create(WS_VISIBLE)
    }
    fn create(visibility: WINDOW_STYLE) -> Result<Self> {
        // SAFETY: register a process-local class with standard non-client hit
        // testing and close handling. All window access stays on the owner thread.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(null());
            if instance.is_null() {
                return Err(std::io::Error::last_os_error().into());
            }
            let name = w!("Exact3VrSimulatorWindow");
            static CLASS: std::sync::OnceLock<ResultClass> = std::sync::OnceLock::new();
            type ResultClass = std::result::Result<u16, i32>;
            CLASS
                .get_or_init(|| {
                    let atom = RegisterClassW(&WNDCLASSW {
                        lpfnWndProc: Some(DefWindowProcW),
                        hInstance: instance,
                        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                        lpszClassName: name,
                        ..Default::default()
                    });
                    if atom == 0 {
                        Err(std::io::Error::last_os_error().raw_os_error().unwrap_or(1))
                    } else {
                        Ok(atom)
                    }
                })
                .map_err(std::io::Error::from_raw_os_error)?;
            CreateWindowExW(
                0,
                name,
                w!("Exact3 VR"),
                WS_OVERLAPPEDWINDOW | visibility,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                1010,
                850,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        };
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(Self(hwnd))
    }
    pub fn active(&self) -> bool {
        // SAFETY: compare handles without dereferencing them.
        unsafe { GetForegroundWindow() == self.0 }
    }
    /// Sample this window's keyboard and cursor state while it has focus.
    pub fn sample(&self) -> Option<Keyboard> {
        if !self.active() {
            return None;
        }
        let mut keys = [false; 128];
        for (i, v) in keys.iter_mut().enumerate() {
            // SAFETY: reads this thread's key state without side effects.
            *v = unsafe { GetKeyState(i as i32) } < 0;
        }
        let mut pt = POINT::default();
        // SAFETY: pt lives until the call returns.
        unsafe {
            GetCursorPos(&mut pt);
        }
        Some(Keyboard {
            keys,
            cursor: [pt.x.into(), pt.y.into()],
        })
    }
    pub fn set_title(&self, title: &str) {
        let wide: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
        // SAFETY: null-terminated title lives through the call.
        unsafe {
            SetWindowTextW(self.0, wide.as_ptr());
        }
    }
    pub fn present(&mut self, mut image: Image) -> Result<()> {
        image.check()?;
        for pixel in image.rgba.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        let (w, h) = (image.width as i32, image.height as i32);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: checked RGBA extent and contiguous top-down 32-bit pixels.
        // Release the borrowed DC before returning to the event loop.
        unsafe {
            let mut rect = RECT::default();
            if GetClientRect(self.0, &mut rect) == 0 {
                return Err("lost simulator window".into());
            }
            let scale = (rect.right as f32 / w as f32).min(rect.bottom as f32 / h as f32);
            let (dw, dh) = ((scale * w as f32) as i32, (scale * h as f32) as i32);
            if dw == 0 || dh == 0 {
                return Ok(());
            }
            let dc = GetDC(self.0);
            if dc.is_null() {
                return Err("cannot paint simulator".into());
            }
            let copied = StretchDIBits(
                dc,
                (rect.right - dw) / 2,
                (rect.bottom - dh) / 2,
                dw,
                dh,
                0,
                0,
                w,
                h,
                image.rgba.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            ReleaseDC(self.0, dc);
            if copied == 0 || copied == -1 {
                return Err("simulator blit failed".into());
            }
        }
        Ok(())
    }
    pub(super) fn closed(&mut self) -> bool {
        // SAFETY: only service messages for our own window on this thread.
        unsafe {
            let mut msg = MSG::default();
            if PeekMessageW(&mut msg, std::ptr::null_mut(), WM_QUIT, WM_QUIT, PM_REMOVE) != 0 {
                return true;
            }
            while PeekMessageW(&mut msg, self.0, 0, 0, PM_REMOVE) != 0 {
                if matches!(msg.message, WM_QUIT | WM_CLOSE) {
                    return true;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            // Sent messages can destroy the HWND without enqueuing WM_CLOSE.
            IsWindow(self.0) == 0
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the handle never leaves the thread that created the window.
        unsafe {
            if IsWindow(self.0) != 0 {
                DestroyWindow(self.0);
            }
        }
    }
}

#[test]
fn system_close_ends_the_loop_without_a_queued_close() -> Result<()> {
    let mut window = Window::create(0)?;
    assert!(!window.closed());
    // SAFETY: this thread owns the hidden test window. Ask the window
    // procedure to handle the same system command as the title bar.
    unsafe {
        let mut rect = RECT::default();
        assert_ne!(GetWindowRect(window.0, &mut rect), 0);
        let x = (rect.left + rect.right) / 2;
        let y = (rect.top + rect.bottom) / 2;
        let point = ((y << 16) | (x & 0xffff)) as isize;
        assert_eq!(
            SendMessageW(window.0, WM_NCHITTEST, 0, point),
            HTCLIENT as isize
        );
        assert_ne!(
            PostMessageW(window.0, WM_SYSCOMMAND, SC_CLOSE as usize, 0),
            0
        );
    }
    assert!(window.closed());
    Ok(())
}
