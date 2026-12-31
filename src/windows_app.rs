use crate::overlay::Overlay;
use crate::digitizer::{self, Scroll};
use crate::handle::{self, Hand};
use crate::machine::{self, Toast};
use crate::scout::{self, Answer, Ask};
use crate::seeker;
use spider_core::brain::Brain;
use spider_core::carry::GRASP;
use spider_core::api::{self, AgentState, Board, Desk, Errand, Order, Target, When};
use spider_core::config::{self, Config};
use spider_core::draw::Painter;
use spider_core::finding::Found;
use spider_core::mind::{Act, Button, Health, Mind, Mood, Rect, Senses};
use spider_core::profiles::{Shelf, Soul, Wish};
use spider_core::reminders;
use spider_core::popups::Popups;
use spider_core::scenery::{mark_covered, Window};
use spider_core::shortcut;
use spider_core::style::Style;
use spider_core::vec2::{v, V};
use spider_core::watcher::{Pointer, Presence, Report, Watcher};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};
use std::time::Instant;
use tiny_skia::{Color, Pixmap};
use windows_sys::w;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{CreateMutexW, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, RegisterHotKey, LASTINPUTINFO, MOD_NOREPEAT};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TRAY: u32 = WM_APP + 1;
const TAP_KEY: i32 = 1;
const STOP_KEY: i32 = 1 + 1;
/// On/off entries of the tray menu; the position in this list is also the bit that ticks it.
const SWITCHES: [(*const u16, fn(&mut Config) -> &mut bool); 11] = [
    (w!("Act out remote control"), |c| &mut c.auto),
    (w!("Think for itself"), |c| &mut c.think),
    (w!("Look where it steps"), |c| &mut c.look),
    (w!("Stalk the mouse"), |c| &mut c.stalk),
    (w!("Climb on windows"), |c| &mut c.climb),
    (w!("Let flies in"), |c| &mut c.flies),
    (w!("Show how the PC is doing"), |c| &mut c.health),
    (w!("Kick notifications away"), |c| &mut c.kick_notifications),
    (w!("Help me scroll"), |c| &mut c.follow_scroll),
    (w!("Tap on misspelled words"), |c| &mut c.tap_typos),
    (w!("Let me pick it up"), |c| &mut c.pick_up),
];
const MENU_STARTUP: usize = 20;
const MENU_SHOW: usize = 21;
const MENU_QUIT: usize = 22;
const MENU_DESIGN: usize = 23;
const MENU_BACK: usize = 24;
/// The first of the saved personalities.
const MENU_LOAD: usize = 100;
const MAX_GUESTS: usize = handle::PATCHES - 1;

static TICKED: AtomicU32 = AtomicU32::new(0);
thread_local! {
    static MENU_CHOICE: Cell<usize> = const { Cell::new(0) };
    /// The personalities the menu had to offer when it was opened.
    static OFFERED: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
}
static POINTER_REPORTS: OnceLock<Sender<(Report, u32)>> = OnceLock::new();

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        TRAY if lp as u32 == WM_RBUTTONUP || lp as u32 == WM_LBUTTONUP => {
            let mut at = POINT { x: 0, y: 0 };
            GetCursorPos(&mut at);
            let menu = CreatePopupMenu();
            let tick = |on: bool| MF_STRING | if on { MF_CHECKED } else { 0 };
            for (i, (label, _)) in SWITCHES.iter().enumerate() {
                AppendMenuW(menu, tick(TICKED.load(Relaxed) >> i & 1 == 1), i + 1, *label);
            }
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, tick(machine::starts_with_windows()), MENU_STARTUP, w!("Start with Windows"));
            AppendMenuW(menu, MF_STRING, MENU_DESIGN, w!("Change its looks..."));
            AppendMenuW(menu, MF_POPUP, personalities() as usize, w!("Personality"));
            AppendMenuW(menu, MF_STRING, MENU_SHOW, w!("Show / hide"));
            AppendMenuW(menu, MF_STRING, MENU_QUIT, w!("Quit"));
            // The menu opens right where the spider likes to sit.
            handle::step_aside();
            SetForegroundWindow(hwnd);
            let choice = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_BOTTOMALIGN, at.x, at.y, 0, hwnd, null());
            DestroyMenu(menu);
            MENU_CHOICE.set(choice as usize);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// The part of the menu with the saved ones to choose from.
unsafe fn personalities() -> HMENU {
    let menu = CreatePopupMenu();
    let shelf = Shelf::open(&config::home_dir());
    let names = shelf.names().0;
    for (i, name) in names.iter().enumerate() {
        let label: Vec<u16> = name.encode_utf16().chain([0]).collect();
        AppendMenuW(menu, MF_STRING | if shelf.loaded() == Some(name) { MF_CHECKED } else { 0 }, MENU_LOAD + i, label.as_ptr());
    }
    if names.is_empty() {
        AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, w!("To save this one: spider profile save <name>"));
    }
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING | if shelf.can_go_back() { 0 } else { MF_GRAYED }, MENU_BACK, w!("Back to what it was before"));
    OFFERED.set(names);
    menu
}

unsafe extern "system" fn mouse_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let m = &*(lp as *const MSLLHOOKSTRUCT);
        let injected = m.flags & LLMHF_INJECTED != 0;
        handle::before(wp as u32, m.pt, injected);
        let what = match wp as u32 {
            WM_MOUSEMOVE => Some(Pointer::Move),
            WM_LBUTTONDOWN => Some(Pointer::Down(Button::Left)),
            WM_LBUTTONUP => Some(Pointer::Up(Button::Left)),
            WM_RBUTTONDOWN => Some(Pointer::Down(Button::Right)),
            WM_RBUTTONUP => Some(Pointer::Up(Button::Right)),
            WM_MBUTTONDOWN => Some(Pointer::Down(Button::Middle)),
            WM_MBUTTONUP => Some(Pointer::Up(Button::Middle)),
            WM_MOUSEWHEEL => Some(Pointer::Wheel(-((m.mouseData >> 16) as i16) as f32 / 120.0)),
            _ => None,
        };
        if let (Some(what), Some(tx)) = (what, POINTER_REPORTS.get()) {
            let _ = tx.send((Report { what, at: v(m.pt.x as f32, m.pt.y as f32), injected }, m.time));
        }
    }
    CallNextHookEx(null_mut(), code, wp, lp)
}

/// The hook gets its own thread so drawing can never make the user's mouse lag.
fn listen_to_mouse(tx: Sender<(Report, u32)>) {
    let _ = POINTER_REPORTS.set(tx);
    std::thread::spawn(|| unsafe {
        handle::create();
        let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), GetModuleHandleW(null()), 0);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
        UnhookWindowsHookEx(hook);
    });
}

fn cursor() -> V {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    v(p.x as f32, p.y as f32)
}
fn last_input_tick() -> u32 {
    let mut i = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe { GetLastInputInfo(&mut i) };
    i.dwTime
}
fn untouched_secs() -> f32 {
    unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount() }.wrapping_sub(last_input_tick()) as f32 / 1000.0
}
/// Whether the window in front really fills the main screen. Windows' own "busy" signal is
/// fooled by invisible overlays, including those of remote-control tools.
fn fullscreen_app() -> bool {
    unsafe {
        let front = GetForegroundWindow();
        if front.is_null() || front == GetDesktopWindow() || front == GetShellWindow() || GetWindowLongPtrW(front, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION {
            return false;
        }
        let mut name = [0u16; 32];
        let n = GetClassNameW(front, name.as_mut_ptr(), name.len() as i32).max(0) as usize;
        if ["Progman", "WorkerW"].contains(&String::from_utf16_lossy(&name[..n]).as_str()) {
            return false;
        }
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(front, &mut r);
        let screen = screen_size();
        r.left <= 0 && r.top <= 0 && r.right as f32 >= screen.x && r.bottom as f32 >= screen.y
    }
}
/// The size of a window's minimise, maximise and close buttons.
fn buttons_of(hwnd: HWND, style: u32, frame: &Rect) -> V {
    if style & WS_SYSMENU == 0 || style & WS_CAPTION != WS_CAPTION {
        return V::default();
    }
    let (mut b, mut w) = (RECT { left: 0, top: 0, right: 0, bottom: 0 }, RECT { left: 0, top: 0, right: 0, bottom: 0 });
    let told = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CAPTION_BUTTON_BOUNDS as u32, (&raw mut b).cast(), std::mem::size_of::<RECT>() as u32) == 0 && GetWindowRect(hwnd, &mut w) != 0 };
    if told && b.right > b.left {
        return v(frame.max.x - (w.left + b.left) as f32, (w.top + b.bottom) as f32 - frame.min.y);
    }
    // Browsers and the like draw their own, and nobody can say where. They all look much the same.
    let count = 1 + if style & (WS_MINIMIZEBOX | WS_MAXIMIZEBOX) != 0 { 2 } else { 0 };
    v(count as f32 * 47.0, 40.0) * (unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.0)
}
pub fn frame_of(hwnd: HWND) -> Option<Rect> {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // The visible frame; the plain window rectangle includes an invisible border.
    let ok = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS as u32, (&raw mut r).cast(), std::mem::size_of::<RECT>() as u32) } == 0
        || unsafe { GetWindowRect(hwnd, &mut r) } != 0;
    (ok && r.right > r.left && r.bottom > r.top).then(|| Rect { min: v(r.left as f32, r.top as f32), max: v(r.right as f32, r.bottom as f32) })
}
pub fn on_show(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    unsafe {
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);
        IsWindow(hwnd) != 0 && IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 && cloaked == 0
    }
}
fn title_of(id: isize) -> String {
    let mut title = [0u16; 60];
    let n = unsafe { GetWindowTextW(id as HWND, title.as_mut_ptr(), title.len() as i32) }.max(0) as usize;
    String::from_utf16_lossy(&title[..n])
}
/// The file name of the program a window belongs to.
pub fn program_of(hwnd: HWND) -> Option<String> {
    unsafe {
        let mut id = 0u32;
        GetWindowThreadProcessId(hwnd, &mut id);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if process.is_null() {
            return None;
        }
        let (mut path, mut len) = ([0u16; 520], 520u32);
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(process);
        (ok != 0).then(|| String::from_utf16_lossy(&path[..len as usize]).rsplit('\\').next().unwrap_or_default().to_string())
    }
}
/// Whether the pointer is the one for text.
fn over_text() -> bool {
    unsafe {
        let mut info: CURSORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<CURSORINFO>() as u32;
        GetCursorInfo(&mut info) != 0 && info.hCursor == LoadCursorW(null_mut(), IDC_IBEAM)
    }
}
/// The frontmost visible window whose title contains `wanted`, ignoring case.
fn window_titled(wanted: &str) -> Option<HWND> {
    struct Search {
        wanted: String,
        found: HWND,
    }
    unsafe extern "system" fn visit(hwnd: HWND, lp: LPARAM) -> BOOL {
        let search = &mut *(lp as *mut Search);
        let mut title = [0u16; 512];
        let n = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32).max(0) as usize;
        let clickable = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT == 0;
        if clickable && on_show(hwnd) && String::from_utf16_lossy(&title[..n]).to_lowercase().contains(&search.wanted) {
            search.found = hwnd;
            return 0;
        }
        1
    }
    let mut search = Search { wanted: wanted.trim().to_lowercase(), found: null_mut() };
    unsafe { EnumWindows(Some(visit), &raw mut search as LPARAM) };
    (!search.found.is_null()).then_some(search.found)
}
/// Where to look for something with a name: the windows with this in their title, or all of them, front to
/// back. A terminal in front is where that was typed, so it is left out unless it is asked for.
fn windows_to_search(title: Option<&str>) -> Vec<isize> {
    unsafe extern "system" fn visit(hwnd: HWND, lp: LPARAM) -> BOOL {
        let mut owner = 0;
        GetWindowThreadProcessId(hwnd, &mut owner);
        if on_show(hwnd) && GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT == 0 && owner != std::process::id() {
            (*(lp as *mut Vec<HWND>)).push(hwnd);
        }
        1
    }
    let mut all: Vec<HWND> = vec![];
    unsafe { EnumWindows(Some(visit), &raw mut all as LPARAM) };
    let class = |w: HWND| {
        let mut name = [0u16; 64];
        let n = unsafe { GetClassNameW(w, name.as_mut_ptr(), name.len() as i32) }.max(0) as usize;
        String::from_utf16_lossy(&name[..n])
    };
    let front = unsafe { GetForegroundWindow() };
    let typed_in = |w: HWND| w == front && ["CASCADIA_HOSTING_WINDOW_CLASS", "ConsoleWindowClass"].contains(&class(w).as_str());
    let text = |w: HWND| {
        let mut title = [0u16; 512];
        let n = unsafe { GetWindowTextW(w, title.as_mut_ptr(), title.len() as i32) }.max(0) as usize;
        String::from_utf16_lossy(&title[..n]).to_lowercase()
    };
    let mut fit: Vec<HWND> = match title.map(|t| t.trim().to_lowercase()) {
        Some(title) => {
            let fit: Vec<HWND> = all.into_iter().filter(|w| text(*w).contains(&title)).collect();
            let others: Vec<HWND> = fit.iter().copied().filter(|w| !typed_in(*w)).collect();
            if others.is_empty() { fit } else { others }
        }
        None => {
            // The taskbar is in front of everything, but seldom what is meant.
            let (bar, rest): (Vec<HWND>, Vec<HWND>) = all.into_iter().partition(|w| ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&class(*w).as_str()));
            rest.into_iter().filter(|w| !typed_in(*w) && !text(*w).is_empty()).chain(bar).collect()
        }
    };
    fit.truncate(16);
    fit.into_iter().map(|w| w as isize).collect()
}
/// Every ordinary window on screen, front to back.
fn survey() -> Vec<Window> {
    unsafe extern "system" fn visit(hwnd: HWND, lp: LPARAM) -> BOOL {
        let found = &mut *(lp as *mut Vec<Window>);
        let (style, ex) = (GetWindowLongPtrW(hwnd, GWL_STYLE) as u32, GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32);
        if !on_show(hwnd) || ex & (WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW) != 0 || GetWindowTextLengthW(hwnd) == 0 {
            return 1;
        }
        let mut name = [0u16; 40];
        let n = GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32).max(0) as usize;
        if ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Windows.UI.Core.CoreWindow", "DesktopSpider"].contains(&String::from_utf16_lossy(&name[..n]).as_str()) {
            return 1;
        }
        let Some(frame) = frame_of(hwnd) else { return 1 };
        let (size, screen) = (frame.max - frame.min, screen_size());
        let whole = size.x >= screen.x && size.y >= screen.y;
        // Overlays that cover the screen without being a window anyone would recognise as one.
        if size.x < 140.0 || size.y < 80.0 || (whole && style & WS_CAPTION != WS_CAPTION) {
            return 1;
        }
        found.push(Window { id: hwnd as isize, frame, filled: IsZoomed(hwnd) != 0, covered: false, buttons: buttons_of(hwnd, style, &frame) });
        1
    }
    let mut found: Vec<Window> = vec![];
    unsafe { EnumWindows(Some(visit), &raw mut found as LPARAM) };
    mark_covered(&mut found);
    found
}
/// Brings what is known up to date without searching again, which is cheap enough for every frame.
fn refresh(windows: &mut Vec<Window>) {
    windows.retain_mut(|w| {
        let hwnd = w.id as HWND;
        w.filled = unsafe { IsZoomed(hwnd) } != 0;
        on_show(hwnd) && frame_of(hwnd).map(|f| w.frame = f).is_some()
    });
    mark_covered(windows);
}
/// Whether the spider could walk along this window's top edge.
fn climbable(hwnd: HWND) -> bool {
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
    let area = work_area();
    let room = 45.0 * display_scale();
    on_show(hwnd)
        && style & WS_CAPTION == WS_CAPTION
        && unsafe { IsZoomed(hwnd) } == 0
        && frame_of(hwnd).is_some_and(|r| r.min.y > area.min.y + room && r.min.y < area.max.y - room && r.max.x - r.min.x > room * 6.0 && r.min.x > area.min.x - room && r.max.x < area.max.x + room)
}
/// Turns a request to point into a box on screen, the window to keep an eye on, and whether that
/// box is the window itself, to be followed when it moves.
fn locate(target: &Target) -> Result<(Rect, HWND, bool), String> {
    handle::step_aside();
    let under = |p: V| unsafe { GetAncestor(WindowFromPoint(POINT { x: p.x as i32, y: p.y as i32 }), GA_ROOT) };
    match target {
        Target::Window(title) => {
            let hwnd = window_titled(title).ok_or(format!("no visible window titled \"{title}\""))?;
            Ok((frame_of(hwnd).ok_or("that window has no size")?, hwnd, true))
        }
        Target::Box { min, max } => Ok((Rect { min: *min, max: *max }, under((*min + *max) * 0.5), false)),
        Target::Spot(p) => {
            let hwnd = under(*p);
            let screen = screen_size();
            // A dialog-sized window is what was meant; in a big one, just the spot itself.
            let small = frame_of(hwnd).filter(|r| (r.max.x - r.min.x) * (r.max.y - r.min.y) < screen.x * screen.y * 0.4);
            let around = v(110.0, 45.0) * display_scale();
            Ok((small.unwrap_or(Rect { min: *p - around, max: *p + around }), hwnd, small.is_some()))
        }
    }
}
fn brain_file() -> PathBuf {
    config::home_dir().join("brain.bin")
}
fn call_after(cfg: &Config) -> Option<f32> {
    (cfg.point_web_after_secs > 0.0).then_some(cfg.point_web_after_secs)
}
fn weave_after(cfg: &Config) -> Option<f32> {
    (cfg.web_after_mins > 0.0).then_some(cfg.web_after_mins * 60.0)
}
fn work_area() -> Rect {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut r).cast(), 0) };
    Rect { min: v(r.left as f32, r.top as f32), max: v(r.right as f32, r.bottom as f32) }
}
/// The same for every other monitor, from left to right.
fn other_screens() -> Vec<Rect> {
    unsafe extern "system" fn note(monitor: HMONITOR, _: HDC, _: *mut RECT, found: LPARAM) -> i32 {
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) != 0 && info.dwFlags & MONITORINFOF_PRIMARY == 0 {
            let r = info.rcWork;
            (*(found as *mut Vec<Rect>)).push(Rect { min: v(r.left as f32, r.top as f32), max: v(r.right as f32, r.bottom as f32) });
        }
        1
    }
    let mut found: Vec<Rect> = vec![];
    unsafe { EnumDisplayMonitors(null_mut(), null(), Some(note), &raw mut found as LPARAM) };
    found.sort_by(|a, b| a.min.x.total_cmp(&b.min.x).then(a.min.y.total_cmp(&b.min.y)));
    found
}
pub fn screen_size() -> V {
    unsafe { v(GetSystemMetrics(SM_CXSCREEN) as f32, GetSystemMetrics(SM_CYSCREEN) as f32) }
}
/// Bounds of the monitor the spider is on, so speech bubbles stay readable.
fn monitor_at(p: V) -> Rect {
    unsafe {
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromPoint(POINT { x: p.x as i32, y: p.y as i32 }, MONITOR_DEFAULTTONEAREST), &mut info);
        let r = info.rcMonitor;
        Rect { min: v(r.left as f32, r.top as f32), max: v(r.right as f32, r.bottom as f32) }
    }
}
/// The part of the nearest monitor that is not taken up by the taskbar.
fn room_at(p: V) -> Rect {
    unsafe {
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromPoint(POINT { x: p.x as i32, y: p.y as i32 }, MONITOR_DEFAULTTONEAREST), &mut info);
        let r = info.rcWork;
        Rect { min: v(r.left as f32, r.top as f32), max: v(r.right as f32, r.bottom as f32) }
    }
}
/// The same spot, or the nearest one on screen if that monitor is gone.
fn still_there(p: V) -> V {
    room_at(p).clamp(p, 34.0 * display_scale())
}
fn display_scale() -> f32 {
    unsafe { GetDpiForSystem() as f32 / 96.0 }
}

/// A small portrait for the tray.
fn small_icon(painter: &Painter) -> HICON {
    const N: u32 = 32;
    let Some(pm) = painter.portrait(0.36, N, -std::f32::consts::FRAC_PI_2) else { return null_mut() };
    let pixels: Vec<u8> = pm.pixels().iter().map(|p| p.demultiply()).flat_map(|c| [c.blue(), c.green(), c.red(), c.alpha()]).collect();
    let mask = [0u8; (N * N / 8) as usize];
    unsafe { CreateIcon(null_mut(), N as i32, N as i32, 1, 32, mask.as_ptr(), pixels.as_ptr()) }
}
fn tray_icon(hwnd: HWND, painter: &Painter) -> NOTIFYICONDATAW {
    unsafe {
        let mut tray: NOTIFYICONDATAW = std::mem::zeroed();
        tray.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        tray.hWnd = hwnd;
        tray.uID = 1;
        tray.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        tray.uCallbackMessage = TRAY;
        tray.hIcon = small_icon(painter);
        for (o, c) in tray.szTip.iter_mut().zip("Spider".encode_utf16()) {
            *o = c;
        }
        Shell_NotifyIconW(NIM_ADD, &tray);
        tray
    }
}

/// A vertical silk thread as its own one-column window.
fn silk_strip(length: u32, s: f32) -> Option<Pixmap> {
    let mut pm = Pixmap::new((2.0 * s).ceil().max(2.0) as u32, length)?;
    pm.fill(Color::from_rgba8(214, 216, 226, 205));
    Some(pm)
}

/// A spider and the windows it is drawn in.
struct Creature {
    name: Option<String>,
    mind: Mind,
    painter: Painter,
    loom: Overlay,
    silk: Overlay,
    skin: Overlay,
    toy: Overlay,
    toy_canvas: Pixmap,
    canvas: Pixmap,
    web_canvas: Pixmap,
    web_shown: bool,
    since_web_frame: f32,
    /// The window being pointed at, and whether to follow it when it moves.
    asking: Option<(HWND, bool)>,
    point_problem: Option<String>,
    since_look: f32,
    /// The window it is climbing or may climb.
    ledge: Option<HWND>,
    since_order: f32,
    leaving: bool,
}

impl Creature {
    fn new(name: Option<String>, den: usize, accent: [u8; 3], font: &Option<Vec<u8>>, cfg: &Config) -> Self {
        let class = w!("DesktopSpider");
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.subsec_nanos());
        let mut mind = Mind::new(work_area(), display_scale() * cfg.size, seed);
        mind.name = name.clone();
        mind.den = den as f32;
        mind.roost = cfg.home.filter(|_| name.is_none()).map(|[x, y]| still_there(v(x, y)));
        mind.arrive();
        mind.call_after = call_after(cfg);
        let mut c = Creature {
            name,
            mind,
            painter: Painter::new(accent, font.clone()),
            loom: Overlay::new(class),
            silk: Overlay::new(class),
            skin: Overlay::new(class),
            toy: Overlay::new(class),
            toy_canvas: Pixmap::new(1, 1).unwrap(),
            canvas: Pixmap::new(1, 1).unwrap(),
            web_canvas: Pixmap::new(1, 1).unwrap(),
            web_shown: false,
            since_web_frame: 0.0,
            asking: None,
            point_problem: None,
            since_look: 0.0,
            ledge: None,
            since_order: 0.0,
            leaving: false,
        };
        c.hide_from_capture(cfg.hide_from_capture);
        c.obey(cfg);
        c
    }
    fn resident(&self) -> bool {
        self.name.is_none()
    }
    /// Takes over the settings that shape its habits. Guests come to work, so they have none.
    fn obey(&mut self, cfg: &Config) {
        let resident = self.resident();
        self.mind.weave_after = if resident { weave_after(cfg) } else { None };
        self.mind.hunt.on = cfg.stalk && resident;
        self.mind.climbs = cfg.climb && resident;
        self.mind.flies_on = cfg.flies && resident;
        if resident && cfg.think && self.mind.wits.brain.is_none() {
            self.mind.wits.brain = Some(Box::new(Brain::load(&brain_file())));
        } else if !cfg.think && self.mind.wits.brain.is_some() {
            self.keep_brain();
            self.mind.wits.brain = None;
        }
    }
    /// Writes down what it has learned. Everything it did so far is settled first.
    fn keep_brain(&mut self) {
        self.mind.close_the_day();
        if let Some(brain) = self.mind.wits.brain.as_mut().filter(|b| b.changed) {
            let _ = brain.save(&brain_file());
        }
    }
    fn hide_from_capture(&self, hide: bool) -> bool {
        [&self.loom, &self.silk, &self.skin, &self.toy].map(|o| o.hide_from_capture(hide)).iter().all(|ok| *ok)
    }
    fn raise(&self) {
        // Bottom to top: the spider walks on its web.
        self.loom.raise();
        self.silk.raise();
        self.skin.raise();
        self.toy.raise();
    }
    fn hide(&self) {
        self.skin.hide();
        self.silk.hide();
        self.loom.hide();
        self.toy.hide();
    }

    fn point(&mut self, target: &Target, text: String, cfg: &Config) {
        match locate(target) {
            Ok((at, hwnd, follow)) => {
                self.point_problem = None;
                self.asking = (!hwnd.is_null()).then_some((hwnd, follow));
                self.mind.call_after = call_after(cfg);
                self.mind.point_at(at, text);
            }
            Err(e) => self.point_problem = Some(e),
        }
    }
    fn agent(&mut self, state: AgentState, text: String, window: Option<String>, cfg: &Config) {
        match state {
            AgentState::Working => self.mind.agent_works(text),
            AgentState::Done => self.mind.agent_finished(text),
            AgentState::Needs => {
                self.mind.agent = None;
                let text = if text.is_empty() { "Needs you".to_string() } else { text };
                if let Some(title) = window {
                    self.point(&Target::Window(title), text.clone(), cfg);
                    if self.point_problem.is_none() {
                        return;
                    }
                }
                // No window to go to: make a stand in the middle of the screen.
                let screen = screen_size();
                let half = v(120.0, 24.0) * display_scale();
                let middle = v(screen.x * 0.5, screen.y * 0.42);
                self.point(&Target::Box { min: middle - half, max: middle + half }, text, cfg);
                self.asking = None;
                if let Some(alert) = &mut self.mind.alert {
                    alert.anywhere = true;
                }
            }
        }
    }

    /// Keeps up with the window it points at and the one it climbs on.
    fn look_around(&mut self, dt: f32) -> Option<Rect> {
        self.since_look += dt;
        let glance = self.since_look > 0.25;
        if glance {
            self.since_look = 0.0;
        }
        if self.mind.alert.is_none() {
            self.asking = None;
        } else if let (true, Some((hwnd, follow))) = (glance, self.asking) {
            if !on_show(hwnd) {
                // Closed: whoever it was waiting for has dealt with it.
                self.mind.answered();
            } else if let (true, Some(now), Some(alert)) = (follow, frame_of(hwnd), &self.mind.alert) {
                if now.min.dist(alert.target.min) + now.max.dist(alert.target.max) > 12.0 {
                    let text = alert.text.clone();
                    self.mind.point_at(now, text);
                }
            }
        }
        if self.mind.riding() {
            // Maximised counts as gone: there is no edge left to stand on.
            return self.ledge.filter(|&w| on_show(w) && unsafe { IsZoomed(w) } == 0).and_then(frame_of);
        }
        if glance {
            let front = unsafe { GetForegroundWindow() };
            self.ledge = (self.mind.climbs && climbable(front)).then_some(front);
        }
        self.ledge.and_then(frame_of)
    }

    fn draw(&mut self, dt: f32, visible: bool) {
        if !visible {
            self.hide();
            self.web_shown = false;
            return;
        }
        let s = self.mind.body.s;
        let n = Painter::canvas_px(s);
        if self.canvas.width() != n {
            self.canvas = Pixmap::new(n, n).unwrap();
        }
        self.painter.paint(&mut self.canvas, &self.mind, monitor_at(self.mind.body.pos));
        let o = Painter::origin(&self.mind);
        self.skin.show(&self.canvas, o.x as i32, o.y as i32);

        self.since_web_frame += dt;
        let weaving = self.mind.doing() == "weave";
        if let Some(web) = &mut self.mind.web {
            // Weaving is slow enough to draw at a lower rate.
            let pause = if web.size.x > 1000.0 { 0.045 } else { 0.028 };
            if (web.changed || weaving || !self.web_shown) && (!weaving || self.since_web_frame > pause) {
                self.since_web_frame = 0.0;
                web.changed = false;
                let (at, size) = (web.min, web.size);
                let (w, h) = (size.x.ceil() as u32, size.y.ceil() as u32);
                if (self.web_canvas.width(), self.web_canvas.height()) != (w, h) {
                    self.web_canvas = Pixmap::new(w, h).unwrap();
                }
                let web = self.mind.web.as_ref().unwrap();
                self.painter.paint_web(&mut self.web_canvas, web, weaving.then(|| self.painter.spinneret(&self.mind)), s);
                self.loom.show(&self.web_canvas, at.x as i32, at.y as i32);
                self.web_shown = true;
            }
        } else if self.web_shown {
            self.loom.hide();
            self.web_shown = false;
        }

        match &self.mind.ball {
            Some(ball) => {
                let n = Painter::ball_canvas_px(s);
                if self.toy_canvas.width() != n {
                    self.toy_canvas = Pixmap::new(n, n).unwrap();
                }
                self.painter.paint_ball(&mut self.toy_canvas, ball, s);
                self.toy.show(&self.toy_canvas, (ball.pos.x - n as f32 / 2.0) as i32, (ball.pos.y - n as f32 / 2.0) as i32);
            }
            None => self.toy.hide(),
        }

        let pos = self.mind.body.pos;
        let thread = self.mind.silk.and_then(|top| {
            let from = top.y.max(self.mind.work_area.min.y);
            // Attached at whichever end of the spider faces up.
            let to = pos.y - if self.mind.body.heading.sin() < 0.0 { 24.0 } else { 34.0 } * s;
            silk_strip((to - from).max(0.0) as u32, s).map(|pm| (pm, pos.x - s, from))
        });
        match thread {
            Some((pm, x, y)) => self.silk.show(&pm, x as i32, y as i32),
            None => self.silk.hide(),
        }
    }

    fn report(&self) -> serde_json::Value {
        let m = &self.mind;
        serde_json::json!({
            "doing": m.doing(), "queued": m.queued(), "at": [m.body.pos.x.round(), m.body.pos.y.round()],
            "web_threads": m.web.as_ref().map_or(0, |w| w.threads_left()),
            "web_up_secs": m.web.as_ref().filter(|w| w.intact()).map(|w| w.up.round()),
            "pointing_at": m.alert.as_ref().map(|a| [a.target.min.x, a.target.min.y, a.target.max.x - a.target.min.x, a.target.max.y - a.target.min.y]),
            "point_problem": self.point_problem, "standing_on": m.stands_on().map(title_of),
            "brain": m.wits.brain.as_ref().map(|b| serde_json::json!({
                "petted": b.tally.petted, "treated": b.tally.treated, "moved": b.tally.moved, "sent_away": b.tally.sent_away, "choices": b.tally.choices, "lessons": b.lessons().0, "telling_lessons": b.lessons().1,
                "last": m.wits.thought.map(|t| serde_json::json!({"did": t.deed.name(), "onto": format!("{:?}", t.onto).to_lowercase(), "hoped_for": t.hopes, "staying_put": t.staying, "ideas": t.considered})),
                "lately": b.diary.latest().map(|p| serde_json::json!({"did": spider_core::diary::NAMES[p.deed], "secs_ago": p.since_begin.round(), "taken": (p.felt * 100.0).round() / 100.0})).collect::<Vec<_>>(),
                "since_response": b.diary.ignored(),
                "webs": {"ended": b.webs.spun, "broken_within_2_min": b.webs.broken, "up_5_min_or_more": b.webs.lasted, "average_secs": (b.webs.secs / b.webs.spun.max(1) as f32).round(), "longest_secs": b.webs.longest.round(), "last_secs": b.webs.last.round()},
                "words": {"fixed": b.words.fixed, "left": b.words.left},
                "warnings": {"fixed": b.warnings.fixed, "left": b.warnings.left},
                "stops": {"felt": b.stops.felt, "ignored": b.stops.ignored},
            })),
            "job": m.job.as_ref().map(|j| serde_json::json!({"label": j.label, "value": j.value})),
        })
    }
}

/// A steady colour for a name, away from the resident's orange and not already on another spider.
fn colour_for(name: &str, taken: &[[u8; 3]]) -> [u8; 3] {
    const COLOURS: [[u8; 3]; 7] = [[90, 176, 255], [122, 222, 128], [214, 130, 255], [255, 110, 150], [255, 222, 92], [84, 226, 214], [170, 160, 255]];
    let first = name.bytes().fold(7usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize)) % COLOURS.len();
    (0..COLOURS.len()).map(|i| COLOURS[(first + i) % COLOURS.len()]).find(|c| !taken.contains(c)).unwrap_or(COLOURS[first])
}

/// Something being looked for by name, and for whom.
struct Search {
    who: Option<String>,
    name: String,
    window: Option<String>,
    reply: Option<Sender<Result<serde_json::Value, String>>>,
    found: Receiver<Found>,
}
/// Asked for the same again within so many seconds, it goes to the next one.
const TURN_SECS: f32 = 60.0;

struct Terrarium {
    home: PathBuf,
    popups: Popups,
    shelf: Shelf,
    cfg: Config,
    font: Option<Vec<u8>>,
    /// The resident first, then guests.
    all: Vec<Creature>,
    visible: bool,
    /// Overrides the PC's real condition for a while.
    pretending: Option<(Health, f32)>,
    tray: NOTIFYICONDATAW,
    search: Option<Search>,
    /// What it was last asked to show, in which window, where that was, and when.
    shown: Option<(String, Option<String>, Rect, Instant)>,
}

impl Terrarium {
    /// The spider with this name, brought in if there is room; otherwise the resident.
    fn find(&mut self, who: &Option<String>, bring: bool) -> Option<usize> {
        let Some(name) = who else { return Some(0) };
        if let Some(i) = self.all.iter().position(|c| c.name.as_ref() == Some(name) && !c.leaving) {
            return Some(i);
        }
        if !bring {
            return None;
        }
        if self.all.len() > MAX_GUESTS {
            return Some(0);
        }
        let den = (1..).find(|d| self.all.iter().all(|c| c.mind.den != *d as f32)).unwrap_or(1);
        let taken: Vec<[u8; 3]> = self.all.iter().map(|c| c.painter.style.accent).collect();
        self.all.push(Creature::new(Some(name.clone()), den, colour_for(name, &taken), &self.font, &self.cfg));
        Some(self.all.len() - 1)
    }

    fn resize(&mut self, size: f32) {
        self.cfg.size = size;
        for c in &mut self.all {
            c.mind.body.s = display_scale() * size;
            c.mind.body.plant_all();
        }
    }

    fn apply_settings(&mut self) {
        let mut ticks = 0;
        for (i, (_, field)) in SWITCHES.iter().enumerate() {
            ticks |= (*field(&mut self.cfg) as u32) << i;
        }
        TICKED.store(ticks, Relaxed);
        for c in &mut self.all {
            c.obey(&self.cfg);
        }
    }

    /// Changes what it looks like, for good.
    fn dress(&mut self, style: Style, size: Option<f32>) {
        self.cfg.style = style;
        self.all[0].painter.style = style;
        // A walk in the middle of a step is not interrupted when only the colours change.
        if let Some(size) = size.filter(|s| *s != self.cfg.size) {
            self.resize(size);
        }
        let mut saved = config::load(&self.home);
        (saved.style, saved.size) = (style, size.unwrap_or(saved.size));
        config::save(&self.home, &saved);
        unsafe {
            let old = std::mem::replace(&mut self.tray.hIcon, small_icon(&self.all[0].painter));
            let mut note = self.tray;
            note.uFlags = NIF_ICON;
            Shell_NotifyIconW(NIM_MODIFY, &note);
            DestroyIcon(old);
        }
    }

    /// Who it is at the moment. With its thinking switched off, its brain is on disk.
    fn soul(&mut self) -> Soul {
        let brain = self.all[0].mind.brain_to_keep().unwrap_or_else(|| Brain::load(&brain_file()));
        Soul { brain: brain.bytes(), tally: brain.tally, style: self.cfg.style, size: self.cfg.size }
    }
    fn change_brain(&mut self, mut brain: Brain) {
        // Written down at once. What it was is safe with the profiles by now.
        let _ = brain.save(&brain_file());
        let mind = &mut self.all[0].mind;
        if mind.wits.brain.is_some() {
            mind.change_mind(brain);
        }
    }
    /// Saves it, or makes it another one. Fails before anything has changed, or not at all.
    fn profile(&mut self, wish: Wish) -> Result<serde_json::Value, String> {
        let at = machine::local_time();
        let present = if matches!(wish, Wish::List | Wish::Delete(_)) { None } else { Some(self.soul()) };
        let (soul, said, cheer) = match (wish, &present) {
            (Wish::Save(name), Some(now)) => (None, self.shelf.save(&name, now, &at)?, None),
            (Wish::Load(name), Some(now)) => {
                let (soul, said) = self.shelf.load(&name, now, &at)?;
                (Some(soul), said, Some(self.shelf.loaded().map_or("Somebody else now".into(), |n| format!("I am {n} now"))))
            }
            (Wish::Back, Some(now)) => {
                let (soul, said) = self.shelf.back(now, &at)?;
                (Some(soul), said, Some("Back to who I was".into()))
            }
            (Wish::New, Some(now)) => {
                let said = self.shelf.start_over(now, &at)?;
                self.change_brain(Brain::hatch());
                (None, said, Some("Who are you?".into()))
            }
            (Wish::Delete(name), _) => (None, self.shelf.delete(&name)?, None),
            _ => return Ok(self.shelf.list()),
        };
        if let Some(soul) = soul {
            // It was read once already, so it is sound.
            self.change_brain(Brain::from_bytes(&soul.brain).ok_or("its brain is damaged")?);
            self.dress(soul.style, Some(soul.size));
        }
        if let Some(text) = cheer {
            self.all[0].mind.push(Act::Say { text, secs: 4.0 });
        }
        Ok(serde_json::json!({ "said": said }))
    }

    /// Begins to look for it, or says why not.
    fn look_for(&mut self, name: &str, window: Option<&str>) -> Result<Receiver<Found>, String> {
        if !self.visible {
            return Err("the spider is hidden; \"Show / hide\" in the tray brings it back".into());
        }
        if !self.cfg.look {
            return Err("I am not to look at other programs; \"Look where it steps\" in the tray allows it".into());
        }
        let windows = windows_to_search(window);
        match window {
            Some(title) if windows.is_empty() => Err(format!("no visible window titled \"{}\"", title.trim())),
            _ => Ok(seeker::seek(name.into(), windows)),
        }
    }
    /// Once what it was looking for is found, it is off to show it. True while it is still looking.
    fn looking(&mut self) -> bool {
        let Some(search) = &self.search else { return false };
        let found = match search.found.try_recv() {
            Err(TryRecvError::Empty) => return true,
            other => other.unwrap_or_default(),
        };
        let Some(Search { who, name, window, reply, .. }) = self.search.take() else { return false };
        let last = self.shown.as_ref().filter(|(n, w, _, at)| *n == name && *w == window && at.elapsed().as_secs_f32() < TURN_SECS).map(|s| &s.2);
        let next = found.next(last);
        let Some(mind) = self.find(&who, true).map(|i| &mut self.all[i].mind) else { return false };
        let answer = match next {
            Some((i, r)) => {
                mind.show_where(r, cursor());
                self.shown = Some((name, window, r, Instant::now()));
                Ok(serde_json::json!({"nth": i + 1, "of": found.spots.len(), "box": [r.min.x, r.min.y, r.max.x - r.min.x, r.max.y - r.min.y]}))
            }
            None => {
                let text = found.problem(&name);
                mind.push(Act::Say { text: text.clone(), secs: 4.0 });
                Err(text)
            }
        };
        reply.map(|r| r.send(answer));
        false
    }

    /// False when it is time to go.
    fn follow(&mut self, Errand { who, order }: Errand) -> bool {
        let bring = !matches!(order, Order::Leave | Order::Stop | Order::PointDone | Order::DropWeb | Order::Set { .. } | Order::Toggle { .. } | Order::Dress { .. } | Order::Profile { .. } | Order::Act(Act::Done(_)));
        let Some(i) = self.find(&who, bring) else { return true };
        let c = &mut self.all[i];
        if !matches!(order, Order::Act(Act::Done(_))) {
            c.since_order = 0.0;
        }
        if let Order::Tap { name, window, reply } = order {
            match self.look_for(&name, window.as_deref()) {
                Ok(found) => self.search = Some(Search { who, name, window, reply, found }),
                Err(e) => drop(reply.map(|r| r.send(Err(e)))),
            }
            return true;
        }
        let trick = matches!(order, Order::Act(Act::Wave | Act::Hop | Act::Weave) | Order::Climb { .. } | Order::Hang { .. } | Order::Check { .. } | Order::Cross | Order::CleanUp);
        match order {
            Order::Act(a) => c.mind.push(a),
            Order::Stop => c.mind.stop(),
            Order::Stalk(on) => c.mind.hunt.on = on,
            Order::Point { target, text } => c.point(&target, text, &self.cfg),
            Order::PointDone => c.mind.stop_pointing(),
            Order::Tap { .. } => {}
            Order::DropWeb => c.mind.drop_web(),
            Order::CleanUp => {
                if !c.mind.tidy() {
                    c.mind.push(Act::Say { text: "Still using this one".into(), secs: 3.0 });
                }
            }
            Order::Write { text, secs, speed } => {
                if !c.mind.write(text.clone(), secs, speed) {
                    c.mind.push(Act::Say { text, secs: 6.0 });
                }
            }
            Order::Hatch { accent } => {
                if let Some(hex) = accent {
                    c.painter.style.accent = config::parse_color(&hex);
                }
            }
            Order::Leave => {
                if !c.resident() {
                    c.mind.stop();
                    c.mind.push(Act::Leave);
                    c.leaving = true;
                }
            }
            Order::Progress { label, value, outcome, patience } => c.mind.progress(label, value, outcome, patience),
            Order::Agent { state, text, window } => c.agent(state, text, window, &self.cfg),
            Order::Climb { window } => {
                let wanted = match window {
                    Some(title) => window_titled(&title),
                    None => Some(unsafe { GetForegroundWindow() }),
                };
                match wanted.filter(|&w| climbable(w)) {
                    Some(w) => {
                        c.ledge = Some(w);
                        c.mind.push(Act::Ride);
                    }
                    None => c.mind.push(Act::Say { text: "Nothing to climb".into(), secs: 2.0 }),
                }
            }
            Order::Hang { window } => {
                let wanted = window.map_or(Some(unsafe { GetForegroundWindow() }), |title| window_titled(&title));
                if !wanted.is_some_and(|w| c.mind.hang_from(w as isize)) {
                    c.mind.push(Act::Say { text: "Nothing to hang from".into(), secs: 2.0 });
                }
            }
            Order::Check { about } => {
                if !c.mind.check_on_pc(about, cursor()) {
                    let text = if !self.cfg.health { "I am not watching the PC" } else if c.mind.vitals.is_none() { "Still finding out" } else { "This PC has none" };
                    c.mind.push(Act::Say { text: text.into(), secs: 3.0 });
                }
            }
            Order::Cross => c.mind.say_stop(cursor()),
            Order::Fly => c.mind.release_fly(),
            Order::Treat => c.mind.treat(),
            Order::Feel(health) => self.pretending = Some((health, 30.0)),
            Order::Remind { text, secs, when } => match when {
                When::Now => c.mind.push(Act::Remind { text, secs }),
                When::InMinutes(m) => reminders::add(&self.home, reminders::later(&machine::local_time(), m), text),
                When::At(at) => {
                    if let Some(at) = reminders::next_time(&at, &machine::local_time()) {
                        reminders::add(&self.home, at, text);
                    }
                }
            },
            Order::TestToast => machine::show_toast(&self.tray, "Test notification", "The spider should boot this one off the screen."),
            Order::Startup(on) => machine::start_with_windows(on),
            Order::Toggle { climb, flies, health, kick_notifications, follow_scroll, tap_typos, pick_up, think, look } => {
                self.cfg.tap_typos = tap_typos.unwrap_or(self.cfg.tap_typos);
                self.cfg.look = look.unwrap_or(self.cfg.look);
                self.cfg.think = think.unwrap_or(self.cfg.think);
                self.cfg.pick_up = pick_up.unwrap_or(self.cfg.pick_up);
                self.cfg.follow_scroll = follow_scroll.unwrap_or(self.cfg.follow_scroll);
                self.cfg.climb = climb.unwrap_or(self.cfg.climb);
                self.cfg.flies = flies.unwrap_or(self.cfg.flies);
                self.cfg.health = health.unwrap_or(self.cfg.health);
                self.cfg.kick_notifications = kick_notifications.unwrap_or(self.cfg.kick_notifications);
                self.apply_settings();
            }
            Order::Set { auto, hide_from_capture, size, visible, web_after_mins } => {
                self.cfg.web_after_mins = web_after_mins.unwrap_or(self.cfg.web_after_mins);
                self.cfg.auto = auto.unwrap_or(self.cfg.auto);
                self.visible = visible.unwrap_or(self.visible);
                if let Some(hide) = hide_from_capture {
                    self.cfg.hide_from_capture = hide;
                    self.all.iter().for_each(|c| {
                        c.hide_from_capture(hide);
                    });
                }
                if let Some(size) = size {
                    self.resize(size);
                }
                self.apply_settings();
            }
            Order::Dress { style, size } => self.dress(style, size),
            Order::Profile { wish, reply } => drop(reply.send(self.profile(wish))),
            Order::Forget => {
                self.popups.forget(&self.home);
                self.shelf.forget_name();
                let main = &mut self.all[0];
                if main.mind.wits.brain.is_some() {
                    let _ = std::fs::remove_file(brain_file());
                    main.mind.wits.brain = Some(Box::new(Brain::hatch()));
                }
            }
            Order::Quit => return false,
        }
        if trick {
            self.all[i].mind.asked_for();
        }
        true
    }
}

pub fn run() {
    let only_one = unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let handle = CreateMutexW(null(), 1, w!("Local\\DesktopSpider"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        handle
    };
    let home = config::home_dir();
    let cfg: Config = config::load(&home);
    unsafe {
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(window_proc);
        wc.hInstance = GetModuleHandleW(null());
        wc.lpszClassName = w!("DesktopSpider");
        RegisterClassW(&wc);
    }
    let fonts = std::env::var("WINDIR").unwrap_or("C:\\Windows".into()) + "\\Fonts\\";
    let font = ["segoeui.ttf", "arial.ttf", "tahoma.ttf"].iter().find_map(|f| std::fs::read(fonts.clone() + f).ok());
    let mut resident = Creature::new(None, 0, cfg.style.accent, &font, &cfg);
    resident.painter.style = cfg.style;
    let tray = tray_icon(resident.skin.hwnd, &resident.painter);
    let mut t = Terrarium { popups: Popups::load(&home), shelf: Shelf::open(&home), home: home.clone(), cfg, font, all: vec![resident], visible: true, pretending: None, tray, search: None, shown: None };
    t.apply_settings();
    let mut fly_window = Overlay::new(w!("DesktopSpider"));
    let mut fly_canvas = Pixmap::new(1, 1).unwrap();

    let (report_tx, reports) = channel();
    let (hand_tx, hands) = channel();
    handle::report_to(hand_tx);
    listen_to_mouse(report_tx);
    let (swipe_tx, swipes) = channel();
    digitizer::listen(swipe_tx, screen_size);
    let surfaces = digitizer::surfaces();
    let mut last_scroll: Option<(&str, f32, Instant)> = None;
    let (order_tx, orders) = channel();
    let board = Arc::new(Board::default());
    let desk = Desk { orders: order_tx, board: board.clone(), screen: screen_size() };
    let http_error = api::serve_http(t.cfg.port, desk.clone()).err().map(|e| e.to_string());

    // Windows only tells about these two combinations, and no other program.
    let mut works = [false; 2];
    for (i, (id, keys)) in [(TAP_KEY, t.cfg.tap_key.trim().to_string()), (STOP_KEY, t.cfg.stop_key.trim().to_string())].into_iter().enumerate() {
        let shortcut = shortcut::read(&keys);
        works[i] = shortcut.is_some_and(|(held, key)| unsafe { RegisterHotKey(null_mut(), id, held | MOD_NOREPEAT, key) } != 0);
        if !works[i] && !keys.is_empty() {
            let text = if shortcut.is_some() { format!("Another program already uses {keys}") } else { format!("I cannot use \"{keys}\" as a shortcut") };
            t.all[0].mind.push(Act::Say { text, secs: 6.0 });
        }
    }
    let [tap_key, stop_key] = works;

    let (ask, answers) = scout::start();
    let (mut ticket, mut look_ms, mut proof_ms) = (0u32, 0.0f32, 0.0f32);
    let (mut front, mut curious_where, mut since_focus, mut since_box, mut since_saved): (HWND, bool, f32, f32, f32) = (null_mut(), true, 0.0, 0.0, 0.0);
    let mut presence = Presence::default();
    let mut watcher = Watcher::default();
    watcher.forget();
    let mut doctor = machine::Doctor::default();
    let mut toast: Option<Toast> = None;
    let (mut then, mut housekeeping, mut checkup, mut quick) = (Instant::now(), 0.0f32, 0.0f32, false);
    let (mut mouse_tick, mut seen_tick) = (last_input_tick(), last_input_tick());
    let mut fullscreen = false;
    let (mut scenery, mut since_survey) = (survey(), 0.0f32);
    let mut inbox = Some(desk);

    'life: loop {
        let calm = t.all.iter().all(|c| c.mind.is_calm());
        let pause = match calm {
            _ if !t.visible => 100,
            false => 12,
            true if t.all.iter().all(|c| c.mind.mood == Mood::Asleep) => 110,
            true => 50,
        };
        // A finer system timer costs battery, so only hold it while moving.
        if (pause == 12) != quick {
            quick = !quick;
            unsafe { if quick { timeBeginPeriod(1) } else { timeEndPeriod(1) } };
        }
        unsafe {
            MsgWaitForMultipleObjects(0, null(), 0, pause, QS_ALLINPUT);
            let mut msg: MSG = std::mem::zeroed();
            let (mut typos, mut halt) = (false, false);
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    break 'life;
                }
                typos |= msg.message == WM_HOTKEY && msg.wParam == TAP_KEY as usize;
                halt |= msg.message == WM_HOTKEY && msg.wParam == STOP_KEY as usize;
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if halt && t.visible {
                t.all[0].mind.asked_to_stop(cursor());
            }
            if typos && t.visible {
                if t.cfg.look {
                    t.all[0].mind.asked_for_typos();
                } else {
                    t.all[0].mind.push(Act::Say { text: "I would have to look for that, and you turned that off".into(), secs: 4.0 });
                }
            }
        }
        let dt = then.elapsed().as_secs_f32().min(0.12);
        then = Instant::now();

        // Choices made in the tray are kept for next time; those made over the API are not.
        match MENU_CHOICE.take() {
            0 => {}
            MENU_DESIGN if http_error.is_some() => t.all[0].mind.push(Act::Say { text: "Another program has my port, so I cannot show the page".into(), secs: 5.0 }),
            MENU_DESIGN => machine::open_page(&format!("http://127.0.0.1:{}/design", t.cfg.port)),
            MENU_STARTUP => machine::start_with_windows(!machine::starts_with_windows()),
            choice if choice == MENU_BACK || choice >= MENU_LOAD => {
                let name = OFFERED.with_borrow(|o| o.get(choice.wrapping_sub(MENU_LOAD)).cloned());
                if let Err(e) = t.profile(name.map_or(Wish::Back, Wish::Load)) {
                    t.all[0].mind.push(Act::Say { text: e, secs: 6.0 });
                }
            }
            MENU_SHOW => {
                t.visible = !t.visible;
                if !t.visible {
                    t.all[0].mind.sent_away();
                    t.all[0].keep_brain();
                }
            }
            MENU_QUIT => {
                t.all[0].mind.sent_away();
                break 'life;
            }
            i => {
                if let Some((_, field)) = SWITCHES.get(i - 1) {
                    let mut saved = config::load(&home);
                    let on = !*field(&mut t.cfg);
                    let thought = t.cfg.think;
                    *field(&mut t.cfg) = on;
                    *field(&mut saved) = on;
                    if thought && !t.cfg.think {
                        t.all[0].mind.sent_away();
                    }
                    config::save(&home, &saved);
                    t.apply_settings();
                }
            }
        }

        watcher.tick(dt);
        presence.tick(dt);
        let mut scrolls: Vec<Scroll> = swipes.try_iter().collect();
        for (report, tick) in reports.try_iter() {
            if let (Pointer::Wheel(down), false) = (report.what, report.injected) {
                scrolls.push(Scroll { at: Some(report.at), down, by: "wheel" });
            }
            mouse_tick = tick;
            presence.pointer(report);
            if let (Pointer::Down(_), false) = (report.what, report.injected) {
                if let Some(pop_up) = &mut toast {
                    pop_up.notice.press(pop_up.frame, report.at);
                }
                let mind = &mut t.all[0].mind;
                // A hand on the spider itself is another matter.
                if report.at.dist(mind.body.pos) > GRASP * mind.body.s {
                    mind.person_clicked(report.at);
                }
                curious_where = true;
            }
            if matches!(report.what, Pointer::Up(_)) && !report.injected {
                for c in &mut t.all {
                    if c.mind.alert.as_ref().is_some_and(|a| a.anywhere || a.target.contains(report.at)) {
                        c.mind.answered();
                    }
                }
            }
            // An agent at work needs a clear view, unless the web is there for a reason.
            let mind = &mut t.all[0].mind;
            if report.injected && !matches!(report.what, Pointer::Move) && mind.alert.is_none() && mind.job.is_none() {
                mind.drop_web();
            }
            if t.cfg.auto || !report.injected {
                watcher.notice(report, mind);
            }
        }
        for Scroll { at, down, by } in scrolls {
            last_scroll = Some((by, down, Instant::now()));
            t.all[0].mind.person_scrolled();
            let at = at.unwrap_or_else(cursor);
            // A finger on a title bar drags the window.
            let on_title = by == "touch screen" && scenery.iter().find(|w| !w.covered && w.frame.contains(at)).is_some_and(|w| at.y < w.frame.min.y + 34.0 * display_scale());
            if t.cfg.follow_scroll && !fullscreen && t.visible && !on_title && down != 0.0 {
                t.all[0].mind.help_scroll(at, down);
            }
        }
        let tick = last_input_tick();
        if tick != seen_tick {
            seen_tick = tick;
            let since_mouse = tick.wrapping_sub(mouse_tick) as i32;
            if since_mouse > 30 {
                presence.keystroke();
                if presence.away == 0.0 {
                    t.all[0].mind.person_typed();
                }
                if t.cfg.auto {
                    watcher.notice_keystroke(&mut t.all[0].mind);
                }
            }
        }

        for hand in hands.try_iter() {
            match hand {
                Hand::Grab(at) => {
                    let near = |c: &&mut Creature| c.mind.body.pos.dist(at);
                    let taken = t.all.iter_mut().filter(|c| c.mind.graspable()).min_by(|a, b| near(a).total_cmp(&near(b)));
                    if let Some(c) = taken.filter(|c| near(c) < GRASP * 2.0 * c.mind.body.s) {
                        c.mind.pick_up(at);
                    }
                }
                Hand::Drag(at) => t.all.iter_mut().filter(|c| c.mind.carried()).for_each(|c| c.mind.carry_to(at)),
                Hand::Release => {
                    for c in t.all.iter_mut().filter(|c| c.mind.carried()) {
                        let room = room_at(c.mind.body.pos);
                        let home = c.mind.put_down(room);
                        c.mind.wits.range = Some(room);
                        c.since_order = 0.0;
                        if let (Some(at), true) = (home, c.resident()) {
                            let mut saved = config::load(&t.home);
                            saved.home = Some([at.x.round(), at.y.round()]);
                            config::save(&t.home, &saved);
                        }
                    }
                }
            }
        }

        // What was ordered after something to look for waits its turn.
        while !t.looking() {
            let Ok(errand) = orders.try_recv() else { break };
            if !t.follow(errand) {
                break 'life;
            }
        }

        housekeeping -= dt;
        if housekeeping <= 0.0 {
            housekeeping = 1.0;
            let mind = &mut t.all[0].mind;
            (mind.wits.scene.hour, mind.wits.scene.weekend) = machine::time_of_day();
            mind.wits.scene.over_text = over_text();
            mind.wits.range = Some(room_at(mind.body.pos));
            since_saved += 1.0;
            if since_saved > 300.0 {
                since_saved = 0.0;
                if let Some(brain) = mind.wits.brain.as_mut().filter(|b| b.changed) {
                    let _ = brain.save(&brain_file());
                }
            }
            fullscreen = fullscreen_app();
            for c in &mut t.all {
                c.mind.work_area = work_area();
                c.mind.other_screens = other_screens();
                c.mind.roost = c.mind.roost.map(still_there);
                c.raise();
            }
            handle::raise();
            fly_window.raise();
            // A message nobody is there to read can wait.
            let main = &mut t.all[0].mind;
            let free = main.alert.is_none() && !["remind", "climb", "kick"].contains(&main.doing());
            if presence.away < 60.0 && !fullscreen && free {
                if let Some(text) = reminders::take_due(&home, &machine::local_time()) {
                    main.push(Act::Remind { text, secs: 20.0 });
                }
            }
        }

        checkup -= dt;
        if checkup <= 0.0 {
            checkup = 3.0;
            let (mut health, complaint) = if t.cfg.health { doctor.examine() } else { Default::default() };
            if let Some((pretend, left)) = &mut t.pretending {
                health = *pretend;
                *left -= 3.0;
                if *left <= 0.0 {
                    t.pretending = None;
                }
            }
            t.all[0].mind.health = health;
            let vitals = doctor.vitals().filter(|_| t.cfg.health);
            t.all.iter_mut().for_each(|c| c.mind.vitals = vitals);
            if let (Some(text), true) = (complaint, presence.away < 60.0 && !fullscreen) {
                t.all[0].mind.push(Act::Say { text, secs: 5.0 });
            }
        }

        let main = &mut t.all[0].mind;
        let busy = main.carried() || main.alert.is_some() || main.riding() || main.queued() > 0;
        if t.cfg.kick_notifications || toast.is_some() {
            if toast.is_none() {
                toast = Toast::find();
            }
            if let Some(pop_up) = &mut toast {
                if t.cfg.look && pop_up.look_now(dt) {
                    let _ = ask.send(Ask::PopUp(pop_up.hwnd as isize));
                }
                if pop_up.ready(&t.popups) && !busy && !fullscreen && t.cfg.kick_notifications {
                    main.push(Act::Kick { target: pop_up.frame });
                    pop_up.aimed = true;
                }
                if main.kicked {
                    pop_up.fly_off();
                }
                let away = (watcher.human_has_pointer() && !fullscreen).then_some(presence.away);
                if !pop_up.tick(dt, cursor(), away) {
                    if t.popups.learn(&pop_up.notice) {
                        t.popups.save(&home);
                    }
                    toast = None;
                }
            }
        }

        since_survey += dt;
        if since_survey > 0.25 {
            since_survey = 0.0;
            scenery = survey();
        } else {
            refresh(&mut scenery);
        }
        let (pointer, human) = (cursor(), watcher.human_has_pointer());
        // What the resident is told about the moment, as long as somebody is there to please.
        for answer in answers.try_iter() {
            let mind = &mut t.all[0].mind;
            match answer {
                Answer::Sights { ticket: of, sights, millis } => {
                    look_ms += (millis - look_ms) * 0.2;
                    if of == ticket {
                        mind.saw(sights);
                    }
                }
                Answer::Focus { caret, field } => {
                    mind.wits.scene.caret = caret;
                    mind.wits.scene.field = field.unwrap_or(mind.wits.scene.field);
                }
                Answer::Proof { proof, millis } => {
                    proof_ms = millis;
                    mind.looked_over(proof);
                }
                Answer::Button(button) => mind.on_button(button),
                Answer::PopUp { shown, from, close } => {
                    let over = toast.as_mut().and_then(|pop_up| pop_up.seen(shown, from, close));
                    if over.is_some_and(|notice| t.popups.learn(&notice)) {
                        t.popups.save(&home);
                    }
                }
                Answer::Devices { microphone, camera } => (mind.wits.scene.microphone, mind.wits.scene.camera) = (microphone, camera),
            }
        }
        {
            let mind = &mut t.all[0].mind;
            mind.wits.hidden = !t.visible;
            mind.wits.scene.dragging = handle::hands_full();
            let watching = mind.wits.brain.is_some() && t.visible && !fullscreen && human && presence.away < 60.0;
            if watching {
                if unsafe { GetForegroundWindow() } != front {
                    if let Some((now, app)) = scout::front_program() {
                        front = now;
                        curious_where = true;
                        if app != mind.wits.scene.app {
                            mind.wits.scene.app = app;
                            mind.person_switched();
                        }
                    }
                }
                since_focus += dt;
                since_box += dt;
                // Only after something that may have moved the text cursor.
                if since_focus > 0.4 && (curious_where || mind.typed_just_now()) {
                    let box_too = curious_where || since_box > 4.0;
                    if box_too {
                        since_box = 0.0;
                    }
                    (since_focus, curious_where) = (0.0, false);
                    let _ = ask.send(Ask::Focus { box_too: box_too && t.cfg.look, closely: t.cfg.look });
                }
            }
            // Asked outright, it may look even if it is not to do so by itself.
            if t.cfg.look && t.visible && (watching && t.cfg.tap_typos || mind.on_typo_request()) {
                if mind.wants_to_look_over() {
                    let _ = ask.send(Ask::Proofread);
                }
                if watching && mind.wants_to_know_button(pointer) {
                    let _ = ask.send(Ask::Button(pointer));
                }
            } else if watching {
                mind.looked_over(None);
            }
        }
        for c in &mut t.all {
            let ledge = c.look_around(dt);
            c.mind.windows.clone_from(&scenery);
            c.since_order += dt;
            // Guests with nothing left to do see themselves out.
            let idle = c.mind.alert.is_none() && c.mind.job.is_none() && c.mind.agent.is_none();
            if !c.resident() && !c.leaving && idle && c.since_order > 90.0 {
                c.mind.push(Act::Leave);
                c.leaving = true;
            }
            c.mind.tick(dt, Senses { pointer, human, untouched: untouched_secs(), away: presence.away, fullscreen, ledge });
            if let Some(spots) = c.mind.wits.curious.take() {
                if t.cfg.look {
                    ticket = ticket.wrapping_add(1);
                    let _ = ask.send(Ask::Look { ticket, spots, radius: GRASP * c.mind.body.s });
                } else {
                    c.mind.wits.scene.field = None;
                    c.mind.saw(vec![]);
                }
            }
            c.draw(dt, t.visible);
        }
        // Software has the run of the screen while it is at work, and whoever wants to close a window
        // is not to end up with a spider in hand.
        let reachable = t.cfg.pick_up && t.visible && !fullscreen && !watcher.agent_active();
        for slot in 0..handle::PATCHES {
            let body = t.all.get(slot).filter(|c| reachable && c.mind.graspable() && !c.mind.over_buttons(c.mind.body.pos)).map(|c| &c.mind.body);
            handle::place(slot, body.map(|b| (b.pos, GRASP * b.s)));
        }
        let gone: Vec<Creature> = {
            let (gone, stay) = std::mem::take(&mut t.all).into_iter().partition(|c| c.mind.departed && !c.resident());
            t.all = stay;
            gone
        };
        gone.iter().for_each(Creature::hide);

        let s = t.all[0].mind.body.s;
        match t.all[0].mind.fly.as_ref().filter(|_| t.visible) {
            Some(fly) => {
                let n = Painter::fly_canvas_px(s);
                if fly_canvas.width() != n {
                    fly_canvas = Pixmap::new(n, n).unwrap();
                }
                t.all[0].painter.paint_fly(&mut fly_canvas, fly, s);
                fly_window.show(&fly_canvas, (fly.pos.x - n as f32 / 2.0) as i32, (fly.pos.y - n as f32 / 2.0) as i32);
            }
            None => fly_window.hide(),
        }

        let screen = screen_size();
        let finished: HashMap<Option<String>, u64> = t.all.iter().map(|c| (c.name.clone(), c.mind.finished)).collect();
        let mut report = t.all[0].report();
        let more = serde_json::json!({
            "guests": t.all[1..].iter().map(|c| (c.name.clone().unwrap_or_default(), c.report())).collect::<HashMap<_, _>>(),
            "screen": [screen.x, screen.y], "display_scale": display_scale(), "size": t.cfg.size, "style": t.cfg.style, "profile": t.shelf.loaded(), "visible": t.visible,
            "auto": t.cfg.auto, "stalking": t.all[0].mind.hunt.on, "climb": t.cfg.climb, "flies": t.cfg.flies, "health": t.cfg.health,
            "follow_scroll": t.cfg.follow_scroll, "touch_surfaces": surfaces, "last_scroll": last_scroll.map(|(by, down, when)| serde_json::json!({"by": by, "down": down > 0.0, "secs_ago": when.elapsed().as_secs()})),
            "kick_notifications": t.cfg.kick_notifications, "popups": t.popups.apps.iter().map(|(name, a)| (name, serde_json::json!({"left_alone": a.left_alone(), "wanted": (a.wanted * 100.0).round() / 100.0, "reached": a.reached, "closed": a.closed, "ignored": a.ignored}))).collect::<HashMap<_, _>>(), "pick_up": t.cfg.pick_up, "think": t.cfg.think, "look": t.cfg.look, "look_ms": (look_ms * 10.0).round() / 10.0, "tap_typos": t.cfg.tap_typos, "tap_key": {"keys": t.cfg.tap_key, "works": tap_key}, "stop_key": {"keys": t.cfg.stop_key, "works": stop_key}, "on_button": t.all[0].mind.minds_button(), "typos": {"in_sight": t.all[0].mind.typos_in_sight(), "look_ms": (proof_ms * 10.0).round() / 10.0}, "hidden_from_capture": t.cfg.hide_from_capture, "web_after_mins": t.cfg.web_after_mins,
            "remote_control_active": watcher.agent_active(), "untouched_secs": untouched_secs().round(), "person_away_secs": presence.away.round(),
            "windows": scenery.iter().filter(|w| w.solid()).count(), "fullscreen_app": fullscreen, "fly": t.all[0].mind.fly.as_ref().map(|f| format!("{:?}", f.flight)),
            "pc": doctor.readings(), "http_port": t.cfg.port, "http_error": http_error,
        });
        if let (Some(a), serde_json::Value::Object(b)) = (report.as_object_mut(), more) {
            a.extend(b);
        }
        board.post(finished, report);
        // Started only now, so the first status file already has something to say.
        if let Some(desk) = inbox.take() {
            api::watch_inbox(home.clone(), desk);
        }
    }
    // Removing the tray icon can stall, so be gone in every way that matters first.
    t.all.iter().for_each(Creature::hide);
    fly_window.hide();
    t.all[0].keep_brain();
    if let Some(pop_up) = &toast {
        pop_up.put_back();
    }
    let _ = std::fs::write(home.join("status.json"), r#"{"doing":"gone"}"#);
    unsafe {
        CloseHandle(only_one);
        Shell_NotifyIconW(NIM_DELETE, &t.tray);
        if quick {
            timeEndPeriod(1);
        }
    }
}
