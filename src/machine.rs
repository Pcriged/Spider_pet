//! The PC itself: how loaded it is, its clock, its pop-ups, and whether the spider starts with it.
use crate::windows_app::{frame_of, on_show, screen_size};
use serde_json::{json, Value};
use spider_core::mind::{Health, Rect};
use spider_core::popups::{Notice, Outcome, Popups};
use spider_core::vec2::V;
use std::ptr::{null, null_mut};
use spider_core::vitals::Vitals;
use windows_sys::w;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::Performance::*;
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::GetSystemTimes;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// "2026-12-25 09:00"
pub fn local_time() -> String {
    let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02} {:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute)
}

/// Hours since midnight, and whether it is a weekend.
pub fn time_of_day() -> (f32, bool) {
    let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    (t.wHour as f32 + t.wMinute as f32 / 60.0, t.wDayOfWeek == 0 || t.wDayOfWeek == 6)
}

const RUN_KEY: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_NAME: *const u16 = w!("DesktopSpider");

pub fn starts_with_windows() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME, RRF_RT_REG_SZ, null_mut(), null_mut(), null_mut()) == ERROR_SUCCESS }
}
/// For this user only, in the same place Task Manager's Startup page lists.
pub fn start_with_windows(on: bool) {
    unsafe {
        if on {
            let exe = std::env::current_exe().unwrap_or_default();
            let line: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain([0]).collect();
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME, REG_SZ, line.as_ptr().cast(), line.len() as u32 * 2);
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME);
        }
    }
}

const BUSY: f32 = 85.0;
/// How long the load has to last before it counts: opening an app is not a workout.
const SUSTAINED_SECS: f32 = 12.0;
const EXAM_SECS: f32 = 3.0;

#[derive(Default)]
pub struct Doctor {
    cpu_times: Option<(u64, u64)>,
    gpu: Option<(isize, isize)>,
    gpu_tried: bool,
    strained: f32,
    was: Health,
    cpu: f32,
    gpu_load: f32,
    memory: f32,
    battery: Option<(u8, bool)>,
    free_gb: f32,
    disk_gb: f32,
    /// Loads are measured from one exam to the next, so the first knows nothing of them.
    exams: u32,
}

impl Doctor {
    /// How the PC is, and something to say about it when that has just got worse.
    pub fn examine(&mut self) -> (Health, Option<String>) {
        self.cpu = self.read_cpu();
        self.gpu_load = self.read_gpu();
        let power = power();
        self.battery = power;
        self.memory = memory();
        self.exams += 1;
        let (free, total) = disk();
        (self.free_gb, self.disk_gb) = (free, total);
        self.strained = if self.cpu.max(self.gpu_load) > BUSY { (self.strained + EXAM_SECS).min(SUSTAINED_SECS * 2.0) } else { (self.strained - EXAM_SECS * 2.0).max(0.0) };
        let now = Health {
            hot: self.strained >= SUSTAINED_SECS || (self.was.hot && self.strained > 0.0),
            tired: power.is_some_and(|(percent, plugged)| !plugged && percent <= 20),
            loaded: total > 0.0 && (free < 15.0 || free / total < 0.06),
        };
        let complaint = if now.tired && !self.was.tired {
            Some(format!("So tired... {}% battery", power.map_or(0, |p| p.0)))
        } else if now.loaded && !self.was.loaded {
            Some(format!("Only {free:.0} GB of disk left"))
        } else {
            None
        };
        self.was = now;
        (now, complaint)
    }
    pub fn vitals(&self) -> Option<Vitals> {
        (self.exams > 1).then_some(Vitals { cpu: self.cpu, gpu: self.gpu_load, memory: self.memory, battery: self.battery, free_gb: self.free_gb, disk_gb: self.disk_gb })
    }
    pub fn readings(&self) -> Value {
        json!({"cpu": self.cpu.round(), "gpu": self.gpu_load.round(), "memory": self.memory.round(), "battery": self.battery.map(|b| b.0), "disk_free_gb": self.free_gb.round(), "hot": self.was.hot, "tired": self.was.tired, "loaded": self.was.loaded})
    }

    fn read_cpu(&mut self) -> f32 {
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut idle, mut kernel, mut user) = (zero, zero, zero);
        if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
            return 0.0;
        }
        let n = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
        // Kernel time includes idle time.
        let (idle, all) = (n(idle), n(kernel) + n(user));
        let Some((idle0, all0)) = self.cpu_times.replace((idle, all)) else { return 0.0 };
        let span = all.saturating_sub(all0).max(1) as f32;
        (1.0 - idle.saturating_sub(idle0) as f32 / span).clamp(0.0, 1.0) * 100.0
    }

    /// The same counter Task Manager uses, which does not wake a sleeping graphics card.
    fn read_gpu(&mut self) -> f32 {
        unsafe {
            if !self.gpu_tried {
                self.gpu_tried = true;
                let (mut query, mut counter) = (std::mem::zeroed(), std::mem::zeroed());
                if PdhOpenQueryW(null(), 0, &mut query) == 0 && PdhAddEnglishCounterW(query, w!("\\GPU Engine(*engtype_3D)\\Utilization Percentage"), 0, &mut counter) == 0 {
                    PdhCollectQueryData(query);
                    self.gpu = Some((query, counter));
                }
                return 0.0;
            }
            let Some((query, counter)) = self.gpu else { return 0.0 };
            if PdhCollectQueryData(query) != 0 {
                return 0.0;
            }
            let (mut bytes, mut count) = (0u32, 0u32);
            PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, null_mut());
            if bytes == 0 {
                return 0.0;
            }
            // Items are followed by their names in the same block, so it is sized in bytes but aligned for items.
            let mut items: Vec<PDH_FMT_COUNTERVALUE_ITEM_W> = Vec::with_capacity(bytes as usize / std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() + 1);
            if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, items.as_mut_ptr()) != 0 {
                return 0.0;
            }
            items.set_len((count as usize).min(items.capacity()));
            items.iter().filter(|i| i.FmtValue.CStatus <= 1).map(|i| i.FmtValue.Anonymous.doubleValue).sum::<f64>().clamp(0.0, 100.0) as f32
        }
    }
}

/// Battery percentage and whether it is plugged in; None on a PC without one.
fn power() -> Option<(u8, bool)> {
    let mut p: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetSystemPowerStatus(&mut p) } != 0;
    (ok && p.BatteryLifePercent <= 100 && p.BatteryFlag & 128 == 0).then_some((p.BatteryLifePercent, p.ACLineStatus != 0))
}
/// How much of the memory is in use, in percent.
fn memory() -> f32 {
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    unsafe { GlobalMemoryStatusEx(&mut m) };
    m.dwMemoryLoad as f32
}
/// Free and total space of the system drive, in GB.
fn disk() -> (f32, f32) {
    let (mut free, mut total) = (0u64, 0u64);
    unsafe { GetDiskFreeSpaceExW(w!("C:\\"), &mut free, &mut total, null_mut()) };
    (free as f32 / 1e9, total as f32 / 1e9)
}

/// Shows a real notification from the tray icon.
pub fn show_toast(tray: &NOTIFYICONDATAW, title: &str, text: &str) {
    let mut note = *tray;
    note.uFlags = NIF_INFO;
    let (mut words, mut heading) = ([0u16; 256], [0u16; 64]);
    for (o, c) in words.iter_mut().take(255).zip(text.encode_utf16()) {
        *o = c;
    }
    for (o, c) in heading.iter_mut().take(63).zip(title.encode_utf16()) {
        *o = c;
    }
    note.szInfo = words;
    note.szInfoTitle = heading;
    note.dwInfoFlags = NIIF_NONE;
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &note) };
}

/// Opens a web page in whatever browser is set for that.
pub fn open_page(address: &str) {
    let address: Vec<u16> = address.encode_utf16().chain([0]).collect();
    unsafe { ShellExecuteW(null_mut(), w!("open"), address.as_ptr(), null(), null(), SW_SHOWNORMAL) };
}

const READING_SECS: f32 = 3.6;
/// How often to look whose pop-up it is, since the next one may take its place.
const LOOK_SECS: f32 = 0.2;
const FLIGHT_SECS: f32 = 0.38;
/// A pop-up that outlives this is waiting for an answer, so it comes back and is left alone.
const RETURN_SECS: f32 = 6.0;

/// The notification pop-up on screen now. Kicking only moves its window; Windows still files the
/// notification in the notification centre. The same window is used for all of them, and stays
/// open in between when they follow each other closely.
pub struct Toast {
    pub hwnd: HWND,
    pub frame: Rect,
    /// Where the window itself starts, which may be larger than what is visible.
    home: i32,
    pub notice: Notice,
    pub aimed: bool,
    gone_for: Option<f32>,
    spared: bool,
    /// Somebody has looked whose it is.
    known: bool,
    /// The last one is over, and the next is not there yet.
    between: bool,
    until_look: f32,
}

impl Toast {
    pub fn find() -> Option<Toast> {
        let hwnd = unsafe { FindWindowW(w!("Windows.UI.Core.CoreWindow"), w!("New notification")) };
        if hwnd.is_null() || !on_show(hwnd) {
            return None;
        }
        let frame = frame_of(hwnd)?;
        Some(Toast { hwnd, frame, home: place_of(hwnd).left, notice: Notice::default(), aimed: false, gone_for: None, spared: false, known: false, between: false, until_look: 0.0 })
    }
    /// Time to have another look at whose it is. Not again before the last look was answered.
    pub fn look_now(&mut self, dt: f32) -> bool {
        self.until_look -= dt;
        let now = self.until_look <= 0.0;
        if now {
            self.until_look = 1.0;
        }
        now
    }
    /// What a look at it found. Hands back the one before when that is over.
    pub fn seen(&mut self, shown: bool, from: Option<String>, close: Option<Rect>) -> Option<Notice> {
        self.until_look = LOOK_SECS;
        let over = (self.known && (!shown || from != self.notice.from)).then(|| {
            self.put_back();
            (self.aimed, self.gone_for, self.spared, self.known, self.between) = (false, None, false, false, true);
            std::mem::take(&mut self.notice)
        });
        if shown && !self.known {
            (self.known, self.between) = (true, false);
            self.notice.from = from;
            self.notice.age = 0.0;
        }
        if shown && self.gone_for.is_none() {
            self.notice.close = close;
        }
        over
    }
    /// Time to go: it has been up long enough to read, nobody is reaching for it, and it is not
    /// from an app whose pop-ups are wanted.
    pub fn ready(&self, learned: &Popups) -> bool {
        let wanted = self.spared || learned.leaves(self.notice.from.as_deref());
        !wanted && !self.aimed && !self.between && self.gone_for.is_none() && self.notice.age > READING_SECS
    }
    pub fn fly_off(&mut self) {
        if self.aimed && !self.spared && self.gone_for.is_none() {
            self.gone_for = Some(0.0);
            self.notice.kicked();
        }
    }
    fn move_to(&self, x: i32) {
        unsafe { SetWindowPos(self.hwnd, null_mut(), x, place_of(self.hwnd).top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
    }
    pub fn put_back(&self) {
        if self.gone_for.is_some() {
            self.move_to(self.home);
        }
    }
    /// False once this pop-up is over. `away` is as for `Notice::tick`.
    pub fn tick(&mut self, dt: f32, pointer: V, away: Option<f32>) -> bool {
        if !on_show(self.hwnd) {
            self.put_back();
            return false;
        }
        if self.gone_for.is_none() && place_of(self.hwnd).left == self.home {
            self.frame = frame_of(self.hwnd).unwrap_or(self.frame);
        }
        self.notice.tick(dt, self.frame, pointer, away);
        if self.frame.contains(pointer) && away.is_some_and(|a| a < 5.0) && self.gone_for.is_none() {
            self.spared = true;
        }
        if let Some(t) = &mut self.gone_for {
            let before = *t;
            *t += dt;
            let now = *t;
            if now > RETURN_SECS || self.notice.outcome() == Some(Outcome::Reached) {
                self.put_back();
                self.gone_for = None;
                self.spared = true;
            } else if before < FLIGHT_SECS {
                let k = (now / FLIGHT_SECS).min(1.0);
                let far = screen_size().x - self.home as f32 + 40.0;
                self.move_to(self.home + (far * k * k) as i32);
            }
        }
        true
    }
}
fn place_of(hwnd: HWND) -> RECT {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { GetWindowRect(hwnd, &mut r) };
    r
}
