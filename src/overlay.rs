//! Click-through, always-on-top windows with per-pixel transparency.
use std::ptr::{null, null_mut};
use tiny_skia::Pixmap;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub struct Overlay {
    pub hwnd: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u8,
    size: (i32, i32),
}

impl Overlay {
    pub fn new(class: *const u16) -> Self {
        unsafe {
            let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let hwnd = CreateWindowExW(style, class, windows_sys::w!("Spider"), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), null_mut(), null());
            Overlay { hwnd, dc: CreateCompatibleDC(null_mut()), bitmap: null_mut(), bits: null_mut(), size: (0, 0) }
        }
    }

    fn fit(&mut self, w: i32, h: i32) {
        if self.size == (w, h) {
            return;
        }
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut bits = null_mut();
            let fresh = CreateDIBSection(self.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if fresh.is_null() {
                return;
            }
            SelectObject(self.dc, fresh);
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            self.bitmap = fresh;
            self.bits = bits.cast();
            self.size = (w, h);
        }
    }

    pub fn show(&mut self, pm: &Pixmap, x: i32, y: i32) {
        let (w, h) = (pm.width() as i32, pm.height() as i32);
        self.fit(w, h);
        if self.size != (w, h) {
            return;
        }
        unsafe {
            let out = std::slice::from_raw_parts_mut(self.bits, (w * h * 4) as usize);
            for (o, i) in out.chunks_exact_mut(4).zip(pm.data().chunks_exact(4)) {
                o.copy_from_slice(&[i[2], i[1], i[0], i[3]]);
            }
            let (at, size, zero) = (POINT { x, y }, SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            UpdateLayeredWindow(self.hwnd, null_mut(), &at, &size, self.dc, &zero, 0, &blend, ULW_ALPHA);
            ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
    }
    pub fn hide(&self) {
        unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }
    /// Menus and the taskbar are topmost too; the last one raised wins.
    pub fn raise(&self) {
        unsafe { SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER) };
    }
    /// True when Windows accepted the change.
    pub fn hide_from_capture(&self, hide: bool) -> bool {
        unsafe { SetWindowDisplayAffinity(self.hwnd, if hide { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) != 0 }
    }
}
