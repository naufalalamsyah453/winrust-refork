//! Gate live administrative entry points before they create a window or mutate state.
use windows_sys::Win32::{
    Foundation::{CloseHandle, WAIT_OBJECT_0},
    System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
    UI::Shell::{IsUserAnAdmin, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
};

const RETRY: &str = "--winrust-uac-retry";

#[derive(Debug, PartialEq)]
enum Action { Continue, Request, Deny }

fn action(admin: bool, retry: bool) -> Action {
    if admin { Action::Continue } else if retry { Action::Deny } else { Action::Request }
}

// Windows argv quoting, including literal quotes and trailing backslashes.
fn quote(arg: &str) -> String {
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in arg.chars() {
        if c == '\\' {
            slashes += 1;
            continue;
        }
        let count = if c == '"' { slashes * 2 + 1 } else { slashes };
        out.extend(std::iter::repeat_n('\\', count));
        slashes = 0;
        out.push(c);
    }
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out.push('"');
    out
}

/// Only an active admin token can return. Console callers wait for the actual exit code.
pub fn require_admin(args: &mut Vec<String>, wait: bool) {
    let retry = args.last().is_some_and(|arg| arg == RETRY);
    match action(unsafe { IsUserAnAdmin() != 0 }, retry) {
        Action::Continue => {
            if retry { args.pop(); }
            return;
        }
        Action::Deny => std::process::exit(5),
        Action::Request => {}
    }
    let Ok(path) = std::env::current_exe() else { std::process::exit(1) };
    let file = crate::wide_os(path);
    let verb = crate::wide("runas");
    let params = crate::wide(&args.iter().map(|s| quote(s)).chain(std::iter::once(RETRY.to_owned())).collect::<Vec<_>>().join(" "));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: params.as_ptr(),
        nShow: 1,
        ..unsafe { std::mem::zeroed() }
    };
    // All strings outlive the call. Never fall through to the original unelevated UI.
    unsafe {
        if ShellExecuteExW(&mut info) == 0 {
            std::process::exit(std::io::Error::last_os_error().raw_os_error().filter(|e| *e != 0).unwrap_or(1));
        }
        let handle = info.hProcess;
        if handle.is_null() { std::process::exit(1); }
        let mut code = 0;
        if wait && (WaitForSingleObject(handle, INFINITE) != WAIT_OBJECT_0 || GetExitCodeProcess(handle, &mut code) == 0) {
            code = 1;
        }
        CloseHandle(handle);
        std::process::exit(code as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retry_is_never_authority() {
        assert_eq!(action(false, false), Action::Request);
        assert_eq!(action(false, true), Action::Deny);
        assert_eq!(action(true, false), Action::Continue);
        assert_eq!(action(true, true), Action::Continue);
    }
    #[test]
    fn arguments_survive_relaunch() {
        assert_eq!(quote(""), "\"\"");
        assert_eq!(quote("C:\\My Files\\"), "\"C:\\My Files\\\\\"");
        assert_eq!(quote("a\"b"), "\"a\\\"b\"");
    }
}
