//! Finds things on the screen by name, when asked to. Windows does the comparing: it is told the name
//! and gives back kinds and places, so what things are called never gets here.
use crate::scout::{Com, Eyes, Variant, NOTHING, VT_BSTR, VT_I4, VT_BOOL};
use spider_core::finding::{in_order, Found};
use spider_core::mind::Rect;
use spider_core::vec2::v;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Accessibility::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// For all windows together, and for any single one.
const LIMIT: Duration = Duration::from_millis(3000);
const ANSWER_LIMIT_MS: u32 = 1500;
/// Browsers and what is built on them only begin to tell what is on a page once somebody asks.
const ONCE_MORE_AFTER: Duration = Duration::from_millis(900);
const MOST: i32 = 300;

/// Looks through these windows, front to back.
pub fn seek(name: String, windows: Vec<isize>) -> Receiver<Found> {
    let (tx, answer) = channel();
    std::thread::spawn(move || unsafe {
        CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32);
        let found = Seeker::new(&name).map_or(Found::default(), |s| {
            let began = Instant::now();
            let first = s.look_through(&windows, began);
            if !first.spots.is_empty() || first.hidden || first.late {
                return first;
            }
            std::thread::sleep(ONCE_MORE_AFTER);
            s.look_through(&windows, began)
        });
        let _ = tx.send(found);
        CoUninitialize();
    });
    answer
}

struct Seeker {
    /// Called just that, or with that in its name.
    exactly: Com,
    partly: Option<Com>,
    wanted: Com,
    eyes: Eyes,
}
impl Seeker {
    unsafe fn new(name: &str) -> Option<Seeker> {
        let eyes = Eyes::open(ANSWER_LIMIT_MS)?;
        let wanted = eyes.request(&[UIA_ControlTypePropertyId, UIA_BoundingRectanglePropertyId, UIA_IsOffscreenPropertyId])?;
        let letters: Vec<u16> = name.encode_utf16().collect();
        let called = |how: i32| {
            let text = SysAllocStringLen(letters.as_ptr(), letters.len() as u32);
            let value = Variant { kind: VT_BSTR, value: [text as u64, 0], ..NOTHING };
            let mut p = null_mut();
            let result = eyes.uia.method::<unsafe extern "system" fn(*mut c_void, i32, Variant, i32, *mut *mut c_void) -> i32>(24)(eyes.uia.raw(), UIA_NamePropertyId, value, how, &mut p);
            SysFreeString(text);
            Com::owned(result, p)
        };
        let exactly = called(PropertyConditionFlags_IgnoreCase)?;
        // A letter or two are part of nearly everything.
        let partly = if letters.len() > 2 { called(PropertyConditionFlags_IgnoreCase | PropertyConditionFlags_MatchSubstring) } else { None };
        Some(Seeker { exactly, partly, wanted, eyes })
    }
    /// The best there are, from the frontmost window that has them.
    unsafe fn look_through(&self, windows: &[isize], began: Instant) -> Found {
        let mut found = Found::default();
        let mut best = u8::MAX;
        for &window in windows {
            let window = window as HWND;
            for (which, exact) in [(Some(&self.exactly), true), (self.partly.as_ref(), false)] {
                let Some(which) = which else { continue };
                if best <= if exact { 0 } else { 2 } {
                    continue;
                }
                if began.elapsed() > LIMIT {
                    found.late = true;
                    break;
                }
                let mut seen: Vec<(u8, Rect)> = vec![];
                for (rank, frame, away) in self.all(window, which, exact) {
                    if away || !in_view(window, &frame) {
                        // Some text that happens to have that in it is not what they mean.
                        found.hidden |= rank < 3;
                    } else {
                        seen.push((rank, frame));
                    }
                }
                if let Some(rank) = seen.iter().map(|s| s.0).min().filter(|r| *r < best) {
                    best = rank;
                    found.spots = seen.into_iter().filter(|s| s.0 == rank).map(|s| s.1).collect();
                }
            }
            if best == 0 {
                break;
            }
        }
        found.spots = in_order(found.spots);
        found
    }
    /// How good each one is, 0 being best, where, and whether it is scrolled out of sight.
    unsafe fn all(&self, window: HWND, which: &Com, exact: bool) -> Vec<(u8, Rect, bool)> {
        let mut p = null_mut();
        let result = self.eyes.uia.method::<unsafe extern "system" fn(*mut c_void, HWND, *mut *mut c_void) -> i32>(6)(self.eyes.uia.raw(), window, &mut p);
        let Some(root) = Com::owned(result, p) else { return vec![] };
        let mut p = null_mut();
        let result = root.method::<unsafe extern "system" fn(*mut c_void, i32, *mut c_void, *mut c_void, *mut *mut c_void) -> i32>(8)(root.raw(), TreeScope_Descendants, which.raw(), self.wanted.raw(), &mut p);
        let Some(list) = Com::owned(result, p) else { return vec![] };
        let mut n = 0;
        list.method::<unsafe extern "system" fn(*mut c_void, *mut i32) -> i32>(3)(list.raw(), &mut n);
        let one = |i: i32| {
            let mut p = null_mut();
            let result = list.method::<unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> i32>(4)(list.raw(), i, &mut p);
            let it = Com::owned(result, p)?;
            let property = |id: i32| {
                let mut value = NOTHING;
                it.method::<unsafe extern "system" fn(*mut c_void, i32, *mut Variant) -> i32>(12)(it.raw(), id, &mut value);
                value
            };
            let kind = property(UIA_ControlTypePropertyId);
            let rank = rank(if kind.kind == VT_I4 { kind.value[0] as i32 } else { 0 }, exact)?;
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            it.method::<unsafe extern "system" fn(*mut c_void, *mut RECT) -> i32>(75)(it.raw(), &mut r);
            let away = property(UIA_IsOffscreenPropertyId);
            let nowhere = r.right - r.left < 3 || r.bottom - r.top < 3;
            Some((rank, Rect { min: v(r.left as f32, r.top as f32), max: v(r.right as f32, r.bottom as f32) }, nowhere || away.kind == VT_BOOL && away.value[0] as u16 != 0))
        };
        (0..n.min(MOST)).filter_map(one).collect()
    }
}
/// Things to click come first, and what is called just that comes before what only has it in its name.
#[allow(non_upper_case_globals)]
fn rank(control: i32, exact: bool) -> Option<u8> {
    match control {
        UIA_ButtonControlTypeId | UIA_CheckBoxControlTypeId | UIA_ComboBoxControlTypeId | UIA_EditControlTypeId | UIA_HyperlinkControlTypeId | UIA_RadioButtonControlTypeId | UIA_MenuItemControlTypeId
        | UIA_SplitButtonControlTypeId | UIA_SliderControlTypeId | UIA_SpinnerControlTypeId | UIA_TabItemControlTypeId | UIA_ListItemControlTypeId | UIA_TreeItemControlTypeId | UIA_DataItemControlTypeId
        | UIA_HeaderItemControlTypeId => Some(if exact { 0 } else { 2 }),
        UIA_TextControlTypeId | UIA_ImageControlTypeId => Some(if exact { 1 } else { 3 }),
        // Called after the page or file in them.
        UIA_WindowControlTypeId | UIA_TitleBarControlTypeId | UIA_DocumentControlTypeId | UIA_PaneControlTypeId => None,
        _ => exact.then_some(1),
    }
}
/// Some of it is not behind another window. A spider in front does not count.
unsafe fn in_view(window: HWND, r: &Rect) -> bool {
    [0.5, 0.15, 0.85].iter().any(|t| {
        let at = POINT { x: (r.min.x + (r.max.x - r.min.x) * t) as i32, y: ((r.min.y + r.max.y) * 0.5) as i32 };
        let top = GetAncestor(WindowFromPoint(at), GA_ROOT);
        let mut owner = 0;
        GetWindowThreadProcessId(top, &mut owner);
        !top.is_null() && (top == window || owner == GetCurrentProcessId())
    })
}
