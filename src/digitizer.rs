//! Listens to touchpads and touch screens. Windows does not report their scrolling the way it
//! reports a mouse wheel, so this reads where the fingers are.
use spider_core::touch::{portion, Moment, Swipe};
use spider_core::vec2::{v, V};
use std::ptr::{null, null_mut};
use std::sync::mpsc::Sender;
use windows_sys::w;
use windows_sys::Win32::Devices::HumanInterfaceDevice::*;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Input::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub struct Scroll {
    /// Where on the screen, if it was touched itself; else wherever the pointer is.
    pub at: Option<V>,
    pub down: f32,
    pub by: &'static str,
}

const DIGITIZER: u16 = 0x0D;
const TOUCH_SCREEN: u16 = 0x04;
const TOUCH_PAD: u16 = 0x05;
const TOUCHING: u16 = 0x42;
const CONTACT_ID: u16 = 0x51;
const CONTACT_COUNT: u16 = 0x54;
const GENERIC: u16 = 0x01;
const X: u16 = 0x30;
const Y: u16 = 0x31;

/// One place for a finger in a device's reports.
struct Slot {
    link: u16,
    x: (i32, i32, u16),
    y: (i32, i32, u16),
    /// Width of the surface in heights.
    wide: f32,
}
struct Surface {
    device: HANDLE,
    /// Windows' own description of the reports; u64 for alignment.
    layout: Vec<u64>,
    slots: Vec<Slot>,
    screen: bool,
    moment: Moment,
    swipe: Swipe,
    began: Option<V>,
}

impl Surface {
    unsafe fn open(device: HANDLE) -> Option<Surface> {
        let mut size = 0u32;
        GetRawInputDeviceInfoW(device, RIDI_PREPARSEDDATA, null_mut(), &mut size);
        if size == 0 || size > 1 << 20 {
            return None;
        }
        let mut layout = vec![0u64; size as usize / 8 + 1];
        if GetRawInputDeviceInfoW(device, RIDI_PREPARSEDDATA, layout.as_mut_ptr().cast(), &mut size) as i32 <= 0 {
            return None;
        }
        let parsed = layout.as_ptr() as isize;
        let mut caps: HIDP_CAPS = std::mem::zeroed();
        if HidP_GetCaps(parsed, &mut caps) != HIDP_STATUS_SUCCESS {
            return None;
        }
        let mut count = caps.NumberInputValueCaps;
        let mut values: Vec<HIDP_VALUE_CAPS> = vec![std::mem::zeroed(); count as usize];
        if count == 0 || HidP_GetValueCaps(HidP_Input, values.as_mut_ptr(), &mut count, parsed) != HIDP_STATUS_SUCCESS {
            return None;
        }
        values.truncate(count as usize);
        let find = |link: u16, usage: u16| values.iter().find(|c| c.UsagePage == GENERIC && c.LinkCollection == link && c.IsRange == 0 && c.Anonymous.NotRange.Usage == usage);
        let mut slots: Vec<Slot> = vec![];
        for y in values.iter().filter(|c| c.UsagePage == GENERIC && c.IsRange == 0 && c.Anonymous.NotRange.Usage == Y) {
            let link = y.LinkCollection;
            let Some(x) = find(link, X).filter(|_| slots.iter().all(|s| s.link != link)) else { continue };
            let real = |c: &HIDP_VALUE_CAPS| (c.PhysicalMax as f32 - c.PhysicalMin as f32).max(0.0);
            let wide = if real(y) > 0.0 && real(x) > 0.0 { (real(x) / real(y)).clamp(0.3, 4.0) } else { 1.6 };
            slots.push(Slot { link, x: (x.LogicalMin, x.LogicalMax, x.BitSize), y: (y.LogicalMin, y.LogicalMax, y.BitSize), wide });
        }
        slots.sort_by_key(|s| s.link);
        let screen = caps.Usage == TOUCH_SCREEN;
        Some(Surface { device, layout, slots, screen, moment: Moment::default(), swipe: Swipe::new(if screen { 1 } else { 2 }), began: None })
    }

    unsafe fn value(&self, page: u16, link: u16, usage: u16, report: &[u8]) -> Option<u32> {
        let mut value = 0u32;
        (HidP_GetUsageValue(HidP_Input, page, link, usage, &mut value, self.layout.as_ptr() as isize, report.as_ptr(), report.len() as u32) == HIDP_STATUS_SUCCESS).then_some(value)
    }
    unsafe fn touches(&self, link: u16, report: &mut [u8]) -> bool {
        let mut on = [0u16; 16];
        let mut n = on.len() as u32;
        let ok = HidP_GetUsages(HidP_Input, DIGITIZER, link, on.as_mut_ptr(), &mut n, self.layout.as_ptr() as isize, report.as_mut_ptr(), report.len() as u32) == HIDP_STATUS_SUCCESS;
        ok && on.iter().take(n as usize).any(|u| *u == TOUCHING)
    }

    unsafe fn read(&mut self, report: &mut [u8], screen_size: V) -> Option<Scroll> {
        let count = self.value(DIGITIZER, 0, CONTACT_COUNT, report)? as usize;
        let mut fingers = vec![];
        for (i, s) in self.slots.iter().enumerate() {
            let (Some(x), Some(y)) = (self.value(GENERIC, s.link, X, report), self.value(GENERIC, s.link, Y, report)) else { continue };
            let id = self.value(DIGITIZER, s.link, CONTACT_ID, report).unwrap_or(i as u32);
            let at = v(portion(x, s.x.0, s.x.1, s.x.2) * s.wide, portion(y, s.y.0, s.y.1, s.y.2));
            fingers.push((id, self.touches(s.link, report), at));
        }
        let touching = self.moment.report(count, &fingers)?;
        if touching.is_empty() {
            self.began = None;
        } else if self.screen && self.began.is_none() {
            let wide = self.slots.first().map_or(1.6, |s| s.wide);
            self.began = Some(v(touching[0].1.x / wide * screen_size.x, touching[0].1.y * screen_size.y));
        }
        let down = self.swipe.fingers(&touching)?;
        Some(if self.screen {
            Scroll { at: self.began, down, by: "touch screen" }
        } else {
            Scroll { at: None, down: if swipes_reversed() { -down } else { down }, by: "touchpad" }
        })
    }
}

/// The touchpad setting "Down motion scrolls down". The default is the other way about.
fn swipes_reversed() -> bool {
    let (mut value, mut size) = (0u32, 4u32);
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\PrecisionTouchPad"), w!("ScrollDirection"), RRF_RT_REG_DWORD, null_mut(), (&raw mut value).cast(), &mut size) };
    found == ERROR_SUCCESS && value != 0
}

/// The touch surfaces this PC has.
pub fn surfaces() -> Vec<&'static str> {
    const EACH: u32 = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut found = vec![];
    unsafe {
        let mut count = 0u32;
        GetRawInputDeviceList(null_mut(), &mut count, EACH);
        let mut list: Vec<RAWINPUTDEVICELIST> = vec![std::mem::zeroed(); count as usize + 8];
        count = list.len() as u32;
        let n = GetRawInputDeviceList(list.as_mut_ptr(), &mut count, EACH) as i32;
        for d in list.iter().take(n.max(0) as usize) {
            let mut info: RID_DEVICE_INFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<RID_DEVICE_INFO>() as u32;
            let mut size = info.cbSize;
            if d.dwType != RIM_TYPEHID || GetRawInputDeviceInfoW(d.hDevice, RIDI_DEVICEINFO, (&raw mut info).cast(), &mut size) as i32 <= 0 {
                continue;
            }
            let hid = info.Anonymous.hid;
            match (hid.usUsagePage, hid.usUsage) {
                (DIGITIZER, TOUCH_PAD) => found.push("touchpad"),
                (DIGITIZER, TOUCH_SCREEN) => found.push("touch screen"),
                _ => {}
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// Listens on a thread of its own, since a touchpad reports over a hundred times a second.
pub fn listen(tx: Sender<Scroll>, screen_size: fn() -> V) {
    std::thread::spawn(move || unsafe {
        let ear = CreateWindowExW(0, w!("STATIC"), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), null_mut(), null());
        if ear.is_null() {
            return;
        }
        let wanted = [TOUCH_PAD, TOUCH_SCREEN].map(|usage| RAWINPUTDEVICE { usUsagePage: DIGITIZER, usUsage: usage, dwFlags: RIDEV_INPUTSINK, hwndTarget: ear });
        if RegisterRawInputDevices(wanted.as_ptr(), wanted.len() as u32, std::mem::size_of::<RAWINPUTDEVICE>() as u32) == 0 {
            return;
        }
        let mut known: Vec<Surface> = vec![];
        let mut packet: Vec<u64> = vec![];
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_INPUT {
                for scroll in hear(msg.lParam as HRAWINPUT, &mut packet, &mut known, screen_size()) {
                    if tx.send(scroll).is_err() {
                        return;
                    }
                }
            }
            DispatchMessageW(&msg);
        }
    });
}

unsafe fn hear(input: HRAWINPUT, packet: &mut Vec<u64>, known: &mut Vec<Surface>, screen_size: V) -> Vec<Scroll> {
    const HEADER: usize = std::mem::size_of::<RAWINPUTHEADER>();
    let mut size = 0u32;
    GetRawInputData(input, RID_INPUT, null_mut(), &mut size, HEADER as u32);
    if (size as usize) < HEADER + 8 || size > 1 << 20 {
        return vec![];
    }
    packet.clear();
    packet.resize(size as usize / 8 + 1, 0);
    if GetRawInputData(input, RID_INPUT, packet.as_mut_ptr().cast(), &mut size, HEADER as u32) as i32 <= 0 {
        return vec![];
    }
    let header = &*(packet.as_ptr() as *const RAWINPUTHEADER);
    if header.dwType != RIM_TYPEHID {
        return vec![];
    }
    let device = header.hDevice;
    let bytes = std::slice::from_raw_parts_mut(packet.as_mut_ptr() as *mut u8, size as usize);
    let number = |at: usize| u32::from_ne_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize;
    let (each, count) = (number(HEADER), number(HEADER + 4));
    if each == 0 {
        return vec![];
    }
    if !known.iter().any(|s| s.device == device) {
        let Some(surface) = Surface::open(device) else { return vec![] };
        known.push(surface);
    }
    let Some(surface) = known.iter_mut().find(|s| s.device == device) else { return vec![] };
    bytes[HEADER + 8..].chunks_exact_mut(each).take(count).filter_map(|report| surface.read(report, screen_size)).collect()
}
