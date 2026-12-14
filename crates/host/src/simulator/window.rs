use super::{Image, Result};
use std::ptr::{null, null_mut};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{HWND, RECT},
        Graphics::Gdi::*,
        UI::WindowsAndMessaging::*,
    },
};

pub(super) struct Window(pub HWND);

impl Window {
    pub fn new() -> Result<Self> {
        // SAFETY: standard static window class, owned and pumped by this thread.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                w!("STATIC"),
                w!("Exact3 VR"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                1010,
                850,
                null_mut(),
                null_mut(),
                null_mut(),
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
    pub fn present(&self, mut image: Image) -> Result<()> {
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
    pub(super) fn closed(&self) -> bool {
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
            false
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the handle never leaves the thread that created the window.
        unsafe {
            DestroyWindow(self.0);
        }
    }
}
