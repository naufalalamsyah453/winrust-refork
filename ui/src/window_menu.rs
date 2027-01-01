//! Caption commands belong to the host, including capture affinity (owner process only).
use crate::{frame::Cx, widgets::overlay::MenuItem};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

pub(crate) const TAG: u32 = 0x57434150;
// These messages also serve the global hook. Only keys delivered to the
// focused window can take this path. The hook normally consumes the chord.
pub const START_KEY: u32 = WM_APP + 10;
pub const SNIP_KEY: u32 = WM_APP + 13;
pub const SWITCH_END: u32 = WM_APP + 12;
pub const SWITCH_KEY: u32 = WM_APP + 11;
pub const RUN_KEY: u32 = WM_APP + 129;

#[derive(Default)]
pub(crate) struct ShellKeys {
    lone: Option<u32>,
}

impl ShellKeys {
    pub(crate) fn key(&mut self, vk:u32, down:bool, repeat:bool, win:bool, shift:bool, other:bool) -> Option<(u32,usize)> {
        if matches!(vk,0x5b|0x5c) {
            if !down {
                return (self.lone.take()==Some(vk)).then_some((START_KEY,1));
            }
            if !repeat {self.lone=(!shift && !other && self.lone.is_none()).then_some(vk);}
            return None;
        }
        // Print Screen is often delivered as a release only. The bar decides
        // whether Explorer already owns it.
        if !down && vk==0x2c && !other && !win && !shift {return Some((SNIP_KEY,5))}
        if !down {return None}
        self.lone=None;
        if repeat || other {return None}
        match (win,shift,vk) {
            (true,true,0x53)=>Some((SNIP_KEY,0)),
            (true,true,0x52)=>Some((SNIP_KEY,3)),
            (true,false,0x52)=>Some((RUN_KEY,0)),
            _=>None,
        }
    }
}

#[test]
fn shortcut_release_never_opens_start_after_a_chord() {
    let mut keys=ShellKeys::default();
    for win in [0x5b,0x5c] {
        assert_eq!(keys.key(win,true,false,true,false,false),None);
        assert_eq!(keys.key(win,false,false,false,false,false),Some((START_KEY,1)));
        keys.key(win,true,false,true,false,false);
        assert_eq!(keys.key(0x53,true,false,true,true,false),Some((SNIP_KEY,0)));
        assert_eq!(keys.key(0x53,true,true,true,true,false),None);
        assert_eq!(keys.key(win,false,false,false,false,false),None);
        assert_eq!(keys.key(0x52,true,false,true,true,false),Some((SNIP_KEY,3)));
        assert_eq!(keys.key(0x52,true,false,true,false,false),Some((RUN_KEY,0)));
        assert_eq!(keys.key(0x53,true,false,false,true,false),None);
        assert_eq!(keys.key(0x2c,false,false,false,false,false),Some((SNIP_KEY,5)));
    }
}

pub const OWNER_SHOT: u32 = WM_APP + 130;
pub const REQUEST: u32 = WM_APP + 126;
pub const RECORD: usize = 1;
pub const SHOT: usize = 2;
pub const PRIVACY: usize = 3;
const HIDDEN: windows_sys::core::PCWSTR = windows::core::w!("WinRust.CaptureExcluded").0;
pub const FRAME_TAG: usize = 0x57525346;
pub const FRAME_LIMIT: usize = 4096 * 4096;
pub(crate) const REQUESTED: windows_sys::core::PCWSTR = windows::core::w!("WinRust.CaptureRequest").0;

pub fn excluded(window: isize) -> bool {
    // SAFETY: both queries only inspect the supplied window.
    unsafe {
        let mut affinity = 0;
        !GetPropW(window as HWND, HIDDEN).is_null()
            || (GetWindowDisplayAffinity(window as HWND, &mut affinity) != 0 && affinity != WDA_NONE)
    }
}

pub(crate) fn clear(window: isize) {
    // SAFETY: the owner calls this before its window is destroyed.
    unsafe {
        RemovePropW(window as HWND,HIDDEN);
        RemovePropW(window as HWND,REQUESTED);
    }
}

pub const PIN: usize = 4;
pub(crate) const PIN_ID: i32 = -5;
pub const PIN_ICON: &str = "M7 3h10M9 3v7l-4 5h14l-4-5V3M12 15v6";

pub fn pinned(window: isize) -> bool {
    // SAFETY: read the current style, including changes made outside WinRust.
    window != 0 && unsafe { GetWindowLongW(window as HWND, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST != 0
}

pub fn set_pinned(window: isize, on: bool) -> bool {
    if window == 0 { return false; }
    if pinned(window) == on { return true; }
    // SAFETY: change only z-order, without activating or recalculating the frame.
    unsafe {
        SetWindowPos(window as HWND, if on { HWND_TOPMOST } else { HWND_NOTOPMOST },
            0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS) != 0
    }
}

pub fn pin_label(on: bool) -> &'static str {
    if on { "Always on top" } else { "Turn off always on top" }
}

pub fn items(hidden: bool, maximized: bool, pinned: bool) -> Vec<MenuItem> {
    vec![
        MenuItem::new("Record this window").value(RECORD).disabled(hidden),
        MenuItem::new("Screenshot this window").value(SHOT).disabled(hidden),
        MenuItem::new(if hidden { "Allow recording and screen sharing" } else { "Hide from recording and screen sharing" }).value(PRIVACY),
        MenuItem::new(pin_label(!pinned)).value(PIN),
        MenuItem::sep(),
        MenuItem::new("Minimize").value(SC_MINIMIZE as usize),
        if maximized { MenuItem::new("Restore").value(SC_RESTORE as usize) }
        else { MenuItem::new("Maximize").value(SC_MAXIMIZE as usize) },
        MenuItem::new("Close").value(SC_CLOSE as usize).danger(),
    ]
}

// Only accept an explicit pending command for the foreground app.
pub fn take_request(window: isize, action: usize) -> bool {
    // SAFETY: the property is a scalar, never a pointer to process memory.
    unsafe {
        matches!(action, RECORD | SHOT) && window != 0 && GetForegroundWindow() == window as HWND
            && !GetPropW(window as HWND, windows::core::w!("WinRust.ClientFrame").0).is_null()
            && GetPropW(window as HWND, REQUESTED) as usize == action && !excluded(window)
    }
}

pub(crate) fn command(window: isize, choice: usize, cx: &mut Cx) {
    let h = window as HWND;
    let hidden = excluded(window);
    // SAFETY: the host dispatches these commands for its own live top-level window.
    unsafe {
        match choice {
            RECORD | SHOT if !hidden => {
                let bar = FindWindowW(windows::core::w!("topbar").0, std::ptr::null());
                // A non-activating caption click may leave the previous app in front.
                if GetForegroundWindow()!=h { SetForegroundWindow(h); }
                let mut accepted = 0;
                if !bar.is_null() && SetPropW(h, REQUESTED, choice as _) != 0 {
                    SendMessageTimeoutW(bar,REQUEST,choice,window,SMTO_ABORTIFHUNG | SMTO_BLOCK,500,&mut accepted);
                    RemovePropW(h, REQUESTED);
                }
                if accepted == 0 {
                    cx.toast("WinRust capture service unavailable", None);
                }
            }
            v if [SC_MINIMIZE, SC_RESTORE, SC_MAXIMIZE, SC_CLOSE].contains(&(v as u32)) => {
                PostMessageW(h, WM_SYSCOMMAND, v, 0);
            }
            _ => {}
        }
    }
}

#[test]
fn protection_disables_both_capture_actions_but_can_be_undone() {
    for hidden in [true,false] {
        let menu = items(hidden,false,false);
        assert_eq!(menu[3].value,Some(PIN));
        assert_eq!(menu[3].text,"Always on top");
        assert_eq!(items(hidden,true,true)[3].text,"Turn off always on top");
        assert_eq!(menu[0].disabled,hidden);
        assert_eq!(menu[1].disabled,hidden);
        assert!(!menu[2].disabled);
    }
}

pub const SET_PRIVACY: u32 = WM_APP + 127;
pub const EYE: &str = "M3 3l18 18M9 5Q16 3 22 12Q21 14 18 16M15 19Q7 21 2 12Q3 9 6 7M10 10a3 3 0 0 0 4 4";
pub(crate) const EYE_ID: i32 = -4;

pub(crate) fn hidden(window: isize) -> bool {
    // SAFETY: a property of the current window, removed at destruction.
    window != 0 && unsafe { !GetPropW(window as HWND,HIDDEN).is_null() }
}

pub(crate) fn apply(window: isize, hide: bool) -> bool {
    let hwnd = window as HWND;
    // SAFETY: called on the owner's UI thread with no outstanding host borrow.
    unsafe {
        if hide && SetPropW(hwnd,HIDDEN,1usize as _) == 0 { return false; }
        let ok = SetWindowDisplayAffinity(hwnd,if hide { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) != 0;
        if hide != ok { RemovePropW(hwnd,HIDDEN); }
        ok
    }
}
