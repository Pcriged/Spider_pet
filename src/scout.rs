//! Looks at the screen for the spider: what sort of thing is at a spot, and where typing goes.
//! It asks the same interface that screen readers use, and only for kinds, places and which one
//! has the keyboard. Names and contents of things are never asked for, with one exception: which app
//! a notification pop-up comes from, which is written apart from what it says.
//!
//! Every answer comes from the program being looked at, so this happens on a thread of its own,
//! seldom, and with a limit on how long it may take. A browser that has been asked once keeps the
//! answers ready from then on, which costs it a little; `look` in spider.json turns all of it off.
use crate::windows_app::program_of;
use spider_core::mind::Rect;
use spider_core::vec2::{v, V};
use spider_core::wits::{Kind, Sight};
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows_sys::core::{BSTR, GUID};
use windows_sys::w;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
use windows_sys::Win32::UI::Accessibility::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub enum Ask {
    /// What is at these spots? The first is under a spider of this radius.
    Look { ticket: u32, spots: Vec<V>, radius: f32 },
    /// Where does typing go? The box is only looked up again when asked to, and without `closely`
    /// no other program is bothered with the question.
    Focus { box_too: bool, closely: bool },
    /// Whose notification is in this pop-up window?
    PopUp(isize),
}
pub enum Answer {
    Sights { ticket: u32, sights: Vec<Sight>, millis: f32 },
    Focus { caret: Option<V>, field: Option<Option<Rect>> },
    Devices { microphone: bool, camera: bool },
    /// Nothing is `shown` in between two of them.
    PopUp { shown: bool, from: Option<String>, close: Option<Rect> },
}

const LOOK_LIMIT: Duration = Duration::from_millis(200);
/// Longest any single program may take to answer.
const ANSWER_LIMIT_MS: u32 = 150;
const DEVICES_EVERY: Duration = Duration::from_secs(10);

pub fn start() -> (Sender<Ask>, Receiver<Answer>) {
    let (ask_tx, asks) = channel();
    let (tx, answers) = channel();
    std::thread::spawn(move || unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32);
        let eyes = Eyes::open();
        let mut checked: Option<Instant> = None;
        loop {
            let ask = match asks.recv_timeout(DEVICES_EVERY) {
                Ok(ask) => Some(ask),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            let answer = match ask {
                Some(Ask::Look { ticket, spots, radius }) => {
                    let began = Instant::now();
                    let look = |(i, p): (usize, &V)| match &eyes {
                        Some(e) if began.elapsed() < LOOK_LIMIT => e.look(*p, if i == 0 { radius } else { 0.0 }),
                        _ => Sight::default(),
                    };
                    let sights = spots.iter().enumerate().map(look).collect();
                    Some(Answer::Sights { ticket, sights, millis: began.elapsed().as_secs_f32() * 1000.0 })
                }
                Some(Ask::Focus { box_too, closely }) => Some(Answer::Focus { caret: caret(closely), field: box_too.then(|| eyes.as_ref().and_then(|e| e.focused_field())) }),
                Some(Ask::PopUp(window)) => eyes.as_ref().and_then(|e| e.pop_up(window as HWND)),
                None => None,
            };
            if answer.is_some_and(|a| tx.send(a).is_err()) {
                return;
            }
            if checked.is_none_or(|t| t.elapsed() > DEVICES_EVERY) {
                checked = Some(Instant::now());
                let _ = tx.send(Answer::Devices { microphone: in_use(w!("microphone")), camera: in_use(w!("webcam")) });
            }
        }
    });
    (ask_tx, answers)
}

// The bindings used here have no COM interfaces, so these are the few methods needed, by their
// place in the tables of UIAutomationClient.h and oleacc.h.
type Table = *const *const c_void;
struct Com(*mut Table);
impl Com {
    unsafe fn method<F: Copy>(&self, place: usize) -> F {
        debug_assert_eq!(std::mem::size_of::<F>(), std::mem::size_of::<*const c_void>());
        std::mem::transmute_copy(&*(*self.0).add(place))
    }
    fn raw(&self) -> *mut c_void {
        self.0.cast()
    }
    /// What a call handed over, which is nothing when a program does not answer in time.
    fn owned(result: i32, p: *mut c_void) -> Option<Com> {
        // Not `then_some`: that would make one of nothing first, and then let go of it.
        (result >= 0 && !p.is_null()).then(|| Com(p.cast()))
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { self.method::<unsafe extern "system" fn(*mut c_void) -> u32>(2)(self.raw()) };
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Variant {
    kind: u16,
    pad: [u16; 3],
    value: [u64; 2],
}
const VT_I4: u16 = 3;
const VT_BSTR: u16 = 8;
const VT_BOOL: u16 = 11;

const UIA: GUID = GUID::from_u128(0xff48dba4_60ef_4201_aa87_54103eef594e);
const UIA8: GUID = GUID::from_u128(0xe22ad333_b25f_460c_83d0_0581107395c9);
const IID_UIA: GUID = GUID::from_u128(0x30cbe57d_d9d0_452a_ab13_7ac5ac4825ee);
const IID_UIA2: GUID = GUID::from_u128(0x34723aff_0c9d_49d0_9896_7ab52df8cd8a);
const IID_ACCESSIBLE: GUID = GUID::from_u128(0x618736e0_3c3d_11cf_810c_00aa00389b71);

struct Eyes {
    uia: Com,
    wanted: Com,
    /// What finds the sender of a pop-up, and its close button.
    sender: Option<Com>,
    close: Option<Com>,
}
struct Thing {
    kind: Kind,
    focused: bool,
    frame: Rect,
    ours: bool,
}

impl Eyes {
    unsafe fn open() -> Option<Eyes> {
        let make = |class: &GUID, face: &GUID| {
            let mut p = null_mut();
            let result = CoCreateInstance(class, null_mut(), CLSCTX_INPROC_SERVER, face, &mut p);
            Com::owned(result, p)
        };
        let uia = match make(&UIA8, &IID_UIA2) {
            Some(uia) => {
                // The default is to wait for a stuck program for many seconds.
                type Put = unsafe extern "system" fn(*mut c_void, u32) -> i32;
                uia.method::<Put>(61)(uia.raw(), ANSWER_LIMIT_MS);
                uia.method::<Put>(63)(uia.raw(), ANSWER_LIMIT_MS);
                uia
            }
            None => make(&UIA, &IID_UIA)?,
        };
        let mut p = null_mut();
        let result = uia.method::<unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32>(20)(uia.raw(), &mut p);
        let wanted = Com::owned(result, p)?;
        for property in [UIA_ControlTypePropertyId, UIA_BoundingRectanglePropertyId, UIA_HasKeyboardFocusPropertyId, UIA_ProcessIdPropertyId, UIA_IsValuePatternAvailablePropertyId, UIA_ValueIsReadOnlyPropertyId] {
            wanted.method::<unsafe extern "system" fn(*mut c_void, i32) -> i32>(3)(wanted.raw(), property);
        }
        let part_called = |id: *const u16| {
            let id = SysAllocString(id);
            let called = Variant { kind: VT_BSTR, pad: [0; 3], value: [id as u64, 0] };
            let mut p = null_mut();
            let result = uia.method::<unsafe extern "system" fn(*mut c_void, i32, Variant, *mut *mut c_void) -> i32>(23)(uia.raw(), UIA_AutomationIdPropertyId, called, &mut p);
            SysFreeString(id);
            Com::owned(result, p)
        };
        let (sender, close) = (part_called(w!("SenderName")), part_called(w!("DismissButton")));
        Some(Eyes { uia, wanted, sender, close })
    }

    /// None if it could not be told.
    unsafe fn pop_up(&self, window: HWND) -> Option<Answer> {
        let mut found = null_mut();
        let result = self.uia.method::<unsafe extern "system" fn(*mut c_void, HWND, *mut *mut c_void) -> i32>(6)(self.uia.raw(), window, &mut found);
        let window = Com::owned(result, found)?;
        // Not being there is an answer, and not the same as failing to look.
        let part = |which: &Com| {
            let mut found = null_mut();
            let result = window.method::<unsafe extern "system" fn(*mut c_void, i32, *mut c_void, *mut c_void, *mut *mut c_void) -> i32>(7)(window.raw(), TreeScope_Descendants, which.raw(), self.wanted.raw(), &mut found);
            (result >= 0).then(|| Com::owned(result, found))
        };
        let (sender, close) = (part(self.sender.as_ref()?)?, part(self.close.as_ref()?)?);
        let from = sender.as_ref().and_then(|s| {
            let mut name: BSTR = std::ptr::null();
            let result = s.method::<unsafe extern "system" fn(*mut c_void, *mut BSTR) -> i32>(23)(s.raw(), &mut name);
            if result < 0 || name.is_null() {
                return None;
            }
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(name, SysStringLen(name) as usize));
            SysFreeString(name);
            Some(text.trim().chars().take(80).collect::<String>()).filter(|t| !t.is_empty())
        });
        Some(Answer::PopUp { shown: sender.is_some() || close.is_some(), from, close: close.map(|c| describe(&c).frame) })
    }

    unsafe fn at(&self, p: V) -> Option<Thing> {
        let mut found = null_mut();
        let spot = POINT { x: p.x as i32, y: p.y as i32 };
        let result = self.uia.method::<unsafe extern "system" fn(*mut c_void, POINT, *mut c_void, *mut *mut c_void) -> i32>(11)(self.uia.raw(), spot, self.wanted.raw(), &mut found);
        Com::owned(result, found).map(|t| describe(&t))
    }
    unsafe fn look(&self, p: V, radius: f32) -> Sight {
        // Where it stands, the patch that catches the mouse is in the way, so look past it.
        let beside = [0.0, radius + 4.0, -radius - 4.0];
        let thing = beside.iter().take(if radius > 0.0 { 3 } else { 1 }).find_map(|dx| self.at(p + v(*dx, 0.0)).filter(|t| !t.ours));
        thing.map_or(Sight::default(), |t| Sight { kind: t.kind, focused: t.focused })
    }
    unsafe fn focused_field(&self) -> Option<Rect> {
        let mut found = null_mut();
        let result = self.uia.method::<unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> i32>(12)(self.uia.raw(), self.wanted.raw(), &mut found);
        let thing = Com::owned(result, found).map(|t| describe(&t))?;
        (thing.kind == Kind::Field && thing.frame.max.x > thing.frame.min.x && thing.frame.max.y > thing.frame.min.y).then_some(thing.frame)
    }
}

unsafe fn describe(t: &Com) -> Thing {
    let property = |id: i32| {
        let mut value = Variant { kind: 0, pad: [0; 3], value: [0; 2] };
        t.method::<unsafe extern "system" fn(*mut c_void, i32, *mut Variant) -> i32>(12)(t.raw(), id, &mut value);
        value
    };
    let yes = |id: i32| {
        let value = property(id);
        value.kind == VT_BOOL && value.value[0] as u16 != 0
    };
    let number = |id: i32| Some(property(id)).filter(|n| n.kind == VT_I4).map_or(0, |n| n.value[0] as i32);
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    t.method::<unsafe extern "system" fn(*mut c_void, *mut RECT) -> i32>(75)(t.raw(), &mut r);
    let writable = yes(UIA_IsValuePatternAvailablePropertyId) && !yes(UIA_ValueIsReadOnlyPropertyId);
    #[allow(non_upper_case_globals)]
    let kind = match number(UIA_ControlTypePropertyId) {
        UIA_EditControlTypeId if yes(UIA_ValueIsReadOnlyPropertyId) => Kind::Text,
        UIA_EditControlTypeId => Kind::Field,
        UIA_DocumentControlTypeId if writable => Kind::Field,
        UIA_DocumentControlTypeId | UIA_TextControlTypeId => Kind::Text,
        UIA_ButtonControlTypeId | UIA_CheckBoxControlTypeId | UIA_ComboBoxControlTypeId | UIA_HyperlinkControlTypeId | UIA_RadioButtonControlTypeId | UIA_MenuItemControlTypeId | UIA_SplitButtonControlTypeId
        | UIA_SliderControlTypeId | UIA_SpinnerControlTypeId | UIA_ScrollBarControlTypeId | UIA_ThumbControlTypeId => Kind::Button,
        UIA_ListControlTypeId | UIA_ListItemControlTypeId | UIA_TreeControlTypeId | UIA_TreeItemControlTypeId | UIA_DataGridControlTypeId | UIA_DataItemControlTypeId | UIA_TableControlTypeId | UIA_MenuControlTypeId => Kind::List,
        UIA_ImageControlTypeId => Kind::Picture,
        UIA_TitleBarControlTypeId | UIA_TabControlTypeId | UIA_TabItemControlTypeId | UIA_ToolBarControlTypeId | UIA_MenuBarControlTypeId | UIA_StatusBarControlTypeId | UIA_HeaderControlTypeId | UIA_HeaderItemControlTypeId => Kind::Frame,
        0 => Kind::Unknown,
        _ => Kind::Blank,
    };
    Thing {
        kind,
        focused: yes(UIA_HasKeyboardFocusPropertyId),
        frame: Rect { min: v(r.left as f32, r.top as f32), max: v(r.right as f32, r.bottom as f32) },
        ours: number(UIA_ProcessIdPropertyId) == GetCurrentProcessId() as i32,
    }
}

/// Where the text cursor is, as told to magnifiers and the like.
unsafe fn caret(closely: bool) -> Option<V> {
    let front = GetForegroundWindow();
    let mut info: GUITHREADINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
    if front.is_null() || GetGUIThreadInfo(GetWindowThreadProcessId(front, null_mut()), &mut info) == 0 {
        return None;
    }
    let middle = |r: RECT| v((r.left + r.right) as f32, (r.top + r.bottom) as f32) * 0.5;
    if !info.hwndCaret.is_null() && info.rcCaret.bottom > info.rcCaret.top {
        let at = middle(info.rcCaret);
        let mut p = POINT { x: at.x as i32, y: at.y as i32 };
        ClientToScreen(info.hwndCaret, &mut p);
        return Some(v(p.x as f32, p.y as f32));
    }
    if !closely {
        return None;
    }
    let focus = if info.hwndFocus.is_null() { front } else { info.hwndFocus };
    let mut found = null_mut();
    let result = AccessibleObjectFromWindow(focus, OBJID_CARET as u32, &IID_ACCESSIBLE, &mut found);
    let caret = Com::owned(result, found)?;
    let (mut x, mut y, mut w, mut h) = (0i32, 0i32, 0i32, 0i32);
    let itself = Variant { kind: VT_I4, pad: [0; 3], value: [0; 2] };
    let ok = caret.method::<unsafe extern "system" fn(*mut c_void, *mut i32, *mut i32, *mut i32, *mut i32, Variant) -> i32>(22)(caret.raw(), &mut x, &mut y, &mut w, &mut h, itself);
    (ok == 0 && h > 0).then(|| v(x as f32 + w as f32 * 0.5, y as f32 + h as f32 * 0.5))
}

/// Whether any program is using the microphone or camera, from where Windows keeps its own
/// "in use" sign: a start time without a stop time.
unsafe fn in_use(device: *const u16) -> bool {
    let text = |p: *const u16| std::slice::from_raw_parts(p, (0..).take_while(|i| *p.add(*i) != 0).count()).to_vec();
    let path = [text(w!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\")), text(device)].concat();
    let busy_under = |path: &[u16]| {
        let mut key = null_mut();
        let ended: Vec<u16> = path.iter().copied().chain([0]).collect();
        if RegOpenKeyExW(HKEY_CURRENT_USER, ended.as_ptr(), 0, KEY_READ, &mut key) != ERROR_SUCCESS {
            return false;
        }
        let mut busy = false;
        for i in 0.. {
            let (mut name, mut len) = ([0u16; 256], 256u32);
            if RegEnumKeyExW(key, i, name.as_mut_ptr(), &mut len, null_mut(), null_mut(), null_mut(), null_mut()) != ERROR_SUCCESS {
                break;
            }
            let time = |which: *const u16| {
                let (mut t, mut size) = (0u64, 8u32);
                (RegGetValueW(key, name.as_ptr(), which, RRF_RT_REG_QWORD, null_mut(), (&raw mut t).cast(), &mut size) == ERROR_SUCCESS).then_some(t)
            };
            busy |= time(w!("LastUsedTimeStart")).is_some_and(|t| t > 0) && time(w!("LastUsedTimeStop")) == Some(0);
        }
        RegCloseKey(key);
        busy
    };
    busy_under(&path) || busy_under(&[path.clone(), text(w!("\\NonPackaged"))].concat())
}

/// A number that stands for the program in front, and whether it is this one.
pub fn front_program() -> Option<(HWND, u32)> {
    let front = unsafe { GetForegroundWindow() };
    if front.is_null() {
        return None;
    }
    let name = program_of(front)?;
    // The same name always gives the same number; the number does not give the name.
    Some((front, name.to_lowercase().bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))))
}
