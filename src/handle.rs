//! What a person takes hold of: an invisible patch over each spider's body that catches the left
//! button, a finger or a pen. All other windows here let everything through, and so does this one
//! for the wheel, the other buttons and anything software sends.
//!
//! The patches live on the mouse hook's thread. The hook runs before Windows decides which window
//! an event is for, so it can take them away in time.
use spider_core::vec2::{v, V};
use std::cell::Cell;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::sync::OnceLock;
use windows_sys::w;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// The resident and its guests.
pub const PATCHES: usize = 6;

#[derive(Clone, Copy, Debug)]
pub enum Hand {
    Grab(V),
    Drag(V),
    Release,
}

static WINDOWS: [AtomicIsize; PATCHES] = [const { AtomicIsize::new(0) }; PATCHES];
static HANDS: OnceLock<Sender<Hand>> = OnceLock::new();
static MAIN_THREAD: AtomicU32 = AtomicU32::new(0);
static HELD: AtomicBool = AtomicBool::new(false);
/// The person is dragging something else, which must not catch on a spider.
static HANDS_FULL: AtomicBool = AtomicBool::new(false);
thread_local! {
    /// The finger or pen that has hold of it; None for the mouse.
    static FINGER: Cell<Option<u32>> = const { Cell::new(None) };
}

fn windows() -> impl Iterator<Item = HWND> {
    WINDOWS.iter().map(|w| w.load(Relaxed) as HWND).filter(|w| !w.is_null())
}
fn shown(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd) != 0 }
}
fn frame(hwnd: HWND) -> RECT {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { GetWindowRect(hwnd, &mut r) };
    r
}

/// Call before starting the thread that will own the patches.
pub fn report_to(hands: Sender<Hand>) {
    let _ = HANDS.set(hands);
    MAIN_THREAD.store(unsafe { GetCurrentThreadId() }, Relaxed);
}
/// Makes the patches, all hidden, on the calling thread, which has to dispatch messages.
pub fn create() {
    unsafe {
        let class = w!("DesktopSpiderHandle");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(patch_proc);
        wc.hInstance = GetModuleHandleW(null());
        wc.hCursor = LoadCursorW(null_mut(), IDC_HAND);
        wc.lpszClassName = class;
        RegisterClassW(&wc);
        for slot in &WINDOWS {
            let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let hwnd = CreateWindowExW(style, class, null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), wc.hInstance, null());
            // As faint as can be while Windows still lets it catch anything.
            SetLayeredWindowAttributes(hwnd, 0, 1, LWA_ALPHA);
            slot.store(hwnd as isize, Relaxed);
        }
    }
}

/// Puts a patch of radius `r` around a spider's body, or takes it away.
pub fn place(slot: usize, around: Option<(V, f32)>) {
    let hwnd = WINDOWS[slot].load(Relaxed) as HWND;
    if hwnd.is_null() || HELD.load(Relaxed) {
        return;
    }
    // Asynchronous, so neither thread ever waits for the other.
    unsafe {
        match around.filter(|_| !HANDS_FULL.load(Relaxed)) {
            Some((at, r)) => {
                let (x, y, d) = ((at.x - r) as i32, (at.y - r) as i32, (r * 2.0) as i32);
                let now = frame(hwnd);
                if !shown(hwnd) || (now.left, now.top, now.right - now.left) != (x, y, d) {
                    SetWindowPos(hwnd, HWND_TOPMOST, x, y, d, d, SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_ASYNCWINDOWPOS);
                }
            }
            None if shown(hwnd) => {
                SetWindowPos(hwnd, null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW | SWP_ASYNCWINDOWPOS);
            }
            None => {}
        }
    }
}
pub fn raise() {
    for hwnd in windows().filter(|w| shown(*w)) {
        unsafe { SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
    }
}
/// Out of the way at once, until next placed.
pub fn step_aside() {
    if !HELD.load(Relaxed) {
        windows().filter(|w| shown(*w)).for_each(|w| unsafe {
            ShowWindow(w, SW_HIDE);
        });
    }
}

/// Whether the person is dragging something that is not a spider.
pub fn hands_full() -> bool {
    HANDS_FULL.load(Relaxed)
}

/// Told of every mouse event before it is delivered.
pub fn before(event: u32, at: POINT, injected: bool) {
    match event {
        _ if injected => step_aside(),
        WM_MOUSEMOVE => {}
        WM_LBUTTONDOWN => {
            let on_patch = windows().filter(|w| shown(*w)).any(|w| {
                let r = frame(w);
                let (middle, radius) = (v((r.left + r.right) as f32, (r.top + r.bottom) as f32) * 0.5, (r.right - r.left) as f32 * 0.5);
                middle.dist(v(at.x as f32, at.y as f32)) <= radius
            });
            HANDS_FULL.store(!on_patch, Relaxed);
            if !on_patch {
                step_aside();
            }
        }
        WM_LBUTTONUP => HANDS_FULL.store(false, Relaxed),
        _ => step_aside(),
    }
}

fn tell(hand: Hand) {
    if let Some(tx) = HANDS.get() {
        let _ = tx.send(hand);
    }
    // The main loop naps while nothing moves.
    unsafe { PostThreadMessageW(MAIN_THREAD.load(Relaxed), WM_NULL, 0, 0) };
}
fn grab(at: V) {
    if !HELD.swap(true, Relaxed) {
        tell(Hand::Grab(at));
    }
}
fn release() {
    FINGER.set(None);
    if HELD.swap(false, Relaxed) {
        tell(Hand::Release);
    }
}

unsafe extern "system" fn patch_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let spot = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
    let on_screen = || {
        let mut p = spot;
        ClientToScreen(hwnd, &mut p);
        v(p.x as f32, p.y as f32)
    };
    let finger = wp as u32 & 0xffff;
    match msg {
        WM_LBUTTONDOWN => {
            SetCapture(hwnd);
            SetCursor(LoadCursorW(null_mut(), IDC_SIZEALL));
            grab(on_screen());
        }
        WM_MOUSEMOVE if HELD.load(Relaxed) && FINGER.get().is_none() => tell(Hand::Drag(on_screen())),
        // Losing the mouse for any other reason ends it the same way.
        WM_LBUTTONUP => {
            ReleaseCapture();
        }
        WM_CAPTURECHANGED if FINGER.get().is_none() => release(),
        // Touch and pen; positions are already the screen's. Not passed on, or they would come again as a mouse.
        WM_POINTERDOWN if !HELD.load(Relaxed) => {
            FINGER.set(Some(finger));
            grab(v(spot.x as f32, spot.y as f32));
        }
        WM_POINTERUPDATE if FINGER.get() == Some(finger) => tell(Hand::Drag(v(spot.x as f32, spot.y as f32))),
        WM_POINTERUP | WM_POINTERCAPTURECHANGED if FINGER.get() == Some(finger) => release(),
        WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP | WM_POINTERCAPTURECHANGED => {}
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_POINTERACTIVATE => return PA_NOACTIVATE as LRESULT,
        WM_SIZE => {
            SetWindowRgn(hwnd, CreateEllipticRgn(0, 0, spot.x + 1, spot.y + 1), 0);
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}
