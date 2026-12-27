//! Focus handoff for stand-alone pickers. Keep a separate target per request,
//! never a process-wide "last active" window (one browser can own many windows).
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReturnFocus {
    hwnd: isize,
    pid: u32,
    tid: u32,
}

fn identify(hwnd: HWND) -> Option<ReturnFocus> {
    if hwnd.is_null() { return None }
    let mut pid = 0;
    let tid = unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    (tid != 0 && pid != 0).then_some(ReturnFocus { hwnd: hwnd as isize, pid, tid })
}

fn usable(w: HWND) -> bool {
    unsafe {
        !w.is_null() && w != GetDesktopWindow() && w != GetShellWindow()
            && IsWindowVisible(w) != 0 && IsIconic(w) == 0
            && GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE == 0
    }
}

fn enabled(w: HWND) -> bool {
    unsafe { GetWindowLongW(w, GWL_STYLE) as u32 & WS_DISABLED == 0 }
}

fn eligible(saved: ReturnFocus, live: Option<ReturnFocus>, picker: isize, foreground: isize) -> bool {
    picker != 0 && picker == foreground && picker != saved.hwnd && live == Some(saved)
}

fn last_input() -> Option<u32> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    (unsafe { GetLastInputInfo(&mut info) } != 0).then_some(info.dwTime)
}

impl ReturnFocus {
    /// Called before starting the worker. A child control belongs to its root
    /// window, but an owned top-level dialog is itself the correct destination.
    pub fn capture(owner: isize) -> Option<Self> {
        Self::exact(owner).or_else(|| Self::exact(unsafe { GetForegroundWindow() } as isize))
    }

    /// A hidden native dialog has its own owner. Never substitute whatever
    /// happens to be in front when its helper starts.
    pub fn exact(owner: isize) -> Option<Self> {
        if owner == 0 { return None }
        let w = unsafe { GetAncestor(owner as HWND, GA_ROOT) };
        if !usable(w) { return None }
        identify(w)
    }

    pub fn live(self) -> Option<isize> {
        let w = self.hwnd as HWND;
        (usable(w) && identify(w) == Some(self)).then_some(self.hwnd)
    }

    pub fn enabled_owner(self) -> Option<isize> {
        self.live().filter(|&w| enabled(w as HWND))
    }

    /// Request activation while the picker still has foreground rights, before
    /// DestroyWindow lets Windows activate an unrelated window in the Z order.
    pub(crate) fn before_destroy(self, picker: isize) {
        let w = self.hwnd as HWND;
        let foreground = unsafe { GetForegroundWindow() } as isize;
        if !eligible(self, identify(w), picker, foreground) || !usable(w) { return }
        if enabled(w) {
            unsafe { SetForegroundWindow(w); }
            return
        }
        // Some modal clients only enable their own window after Show returns.
        // Don't block Show, enable a foreign HWND, or override a later user click.
        let Some(stamp) = last_input() else { return };
        let _ = std::thread::Builder::new().name("picker-focus".into()).spawn(move || {
            for _ in 0..40 {
                std::thread::sleep(std::time::Duration::from_millis(25));
                if last_input() != Some(stamp) || self.live().is_none() { break }
                let active = unsafe { GetForegroundWindow() };
                if active as isize == self.hwnd || (!active.is_null()
                    && unsafe { GetWindow(active, GW_OWNER) } as isize == self.hwnd) { break }
                if let Some(target) = self.enabled_owner() {
                    unsafe { SetForegroundWindow(target as HWND); }
                    break
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_original_window_gets_the_handoff() {
        let owner = ReturnFocus { hwnd: 101, pid: 15, tid: 3 };
        assert!(eligible(owner, Some(owner), 201, 201));
        for changed in [None, Some(ReturnFocus { hwnd: 102, ..owner }),
            Some(ReturnFocus { pid: 16, ..owner }), Some(ReturnFocus { tid: 4, ..owner })] {
            assert!(!eligible(owner, changed, 201, 201));
        }
        assert!(!eligible(owner, Some(owner), 201, 300)); // Alt+Tab
        assert!(!eligible(owner, Some(owner), 101, 101));
    }

    #[test]
    fn child_control_returns_to_its_own_root_and_destroy_invalidates_it() {
        use std::ptr::{null, null_mut};
        use winrust_common::wide;
        unsafe {
            let class = wide("STATIC");
            let parent = CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), null(), WS_POPUP,
                -32000, -32000, 32, 32, null_mut(), null_mut(), null_mut(), null());
            assert!(!parent.is_null());
            ShowWindow(parent, SW_SHOWNOACTIVATE);
            let child = CreateWindowExW(0, class.as_ptr(), null(), WS_CHILD | WS_VISIBLE,
                0, 0, 8, 8, parent, null_mut(), null_mut(), null());
            assert!(!child.is_null());
            let target = ReturnFocus::exact(child as isize).expect("visible parent");
            assert_eq!(target.enabled_owner(), Some(parent as isize));
            ShowWindow(parent, SW_HIDE);
            assert_eq!(target.live(), None);
            DestroyWindow(parent);
            assert_eq!(target.live(), None);
        }
    }

    #[test]
    fn closed_window_is_never_replaced_by_current_foreground() {
        let invalid = ReturnFocus { hwnd: 0, pid: 1, tid: 2 };
        assert_eq!(invalid.live(), None);
        assert_eq!(invalid.enabled_owner(), None);
    }
}
