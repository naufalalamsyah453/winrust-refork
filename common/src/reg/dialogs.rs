//! Per-user WinRust Dialog opt-in. Never replace a pre-existing foreign server.
use super::{split, user_path, w};
use std::{path::Path, ptr::{null, null_mut}};
use windows_sys::Win32::{Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND}, System::Registry::*};

const IDS: [&str; 2] = ["{DC1C5A9C-E88A-4dde-A5A1-60F82A20AEF7}", "{C0B4E2F3-BA21-4773-8DBA-335EC946EB8B}"];
struct Entry {
    key: String,
    view: u32,
    server: String,
    dll: bool,
}

struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) { unsafe { RegCloseKey(self.0); } }
}

fn open(path: &str, view: u32, access: u32) -> Result<Option<Key>, ()> {
    let (root, sub) = split(path).ok_or(())?;
    let mut k = null_mut();
    match unsafe { RegOpenKeyExW(root, sub.as_ptr(), 0, access | view, &mut k) } {
        0 => Ok(Some(Key(k))),
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(None),
        _ => Err(()),
    }
}

impl Key {
    fn matches(&self, name: &str, expected: &str) -> bool {
        let mut buf = vec![0u16; expected.encode_utf16().count()+1];
        let mut len = (2 * buf.len()) as u32;
        let mut ty = 0;
        let rc = unsafe { RegQueryValueExW(self.0, w(name).as_ptr(), null(), &mut ty, buf.as_mut_ptr().cast(), &mut len) };
        rc == 0 && ty == REG_SZ && crate::from_wide(&buf).eq_ignore_ascii_case(expected)
    }

    fn write(&self, name: &str, value: &str) -> bool {
        let data = w(value);
        unsafe { RegSetValueExW(self.0, w(name).as_ptr(), 0, REG_SZ, data.as_ptr().cast(), (data.len()*2) as u32) == 0 }
    }
}

fn tidy(path: &str, view: u32) -> bool {
    let Ok(Some(k)) = open(path,view,KEY_READ) else { return true };
    let (mut children, mut values) = (0,0);
    let rc = unsafe { RegQueryInfoKeyW(k.0,null_mut(),null_mut(),null(),&mut children,null_mut(),null_mut(),
        &mut values,null_mut(),null_mut(),null_mut(),null_mut()) };
    if rc != 0 { return false; }
    if children != 0 || values != 0 { return true; }
    drop(k);
    let Some((root, sub)) = split(path) else { return false };
    unsafe { RegDeleteKeyExW(root,sub.as_ptr(),view,0) == 0 }
}

impl Entry {
    fn present(&self) -> Result<bool, ()> {
        let Some(k) = open(&self.key,self.view,KEY_READ)? else { return Ok(false) };
        if !k.matches("",&self.server) || (self.dll && !k.matches("ThreadingModel","Both")) { return Err(()); }
        Ok(true)
    }

    fn create(&self) -> bool {
        let Some((root, sub)) = split(&self.key) else { return false };
        let mut raw = null_mut();
        let mut disposition = 0;
        let rc = unsafe { RegCreateKeyExW(root,sub.as_ptr(),0,null(),0,KEY_SET_VALUE | self.view,null(),&mut raw,&mut disposition) };
        if rc != 0 { return false; }
        let k = Key(raw);
        if disposition != REG_CREATED_NEW_KEY { return false; }
        if k.write("",&self.server) && (!self.dll || k.write("ThreadingModel","Both")) { return true; }
        drop(k);
        let _ = self.remove();
        let _ = tidy(&self.key,self.view);
        false
    }

    fn remove(&self) -> bool {
        let k = match open(&self.key,self.view,KEY_READ) {
            Ok(Some(k)) => k,
            Ok(None) => return true,
            Err(()) => return false,
        };
        if !k.matches("",&self.server) { return true; }
        let Ok(Some(k)) = open(&self.key,self.view,KEY_READ | KEY_SET_VALUE) else { return false };
        if !k.matches("",&self.server) { return true; }
        if unsafe { RegDeleteValueW(k.0,w("").as_ptr()) } != 0 { return false; }
        if self.dll && k.matches("ThreadingModel","Both") && unsafe { RegDeleteValueW(k.0,w("ThreadingModel").as_ptr()) } != 0 { return false; }
        drop(k);
        tidy(&self.key,self.view) && tidy(self.key.rsplit_once('\\').unwrap().0,self.view)
    }
}

fn entries(bar: &Path, on: bool) -> Vec<Entry> {
    let mut result = vec![];
    for (view, file) in [(KEY_WOW64_64KEY,"winrust_dialog_shim.dll"),(KEY_WOW64_32KEY,"winrust_dialog_shim_x86.dll")] {
        let dll = bar.with_file_name(file);
        let available = dll.is_file();
        if on && !available && view == KEY_WOW64_32KEY { continue; }
        for id in IDS {
            let base = user_path(&format!(r"HKCU\Software\Classes\CLSID\{id}"));
            result.push(Entry { key: format!(r"{base}\LocalServer32"), view,
                server: format!("\"{}\" --file-dialog-server",bar.display()), dll: false });
            if !on || available {
                result.push(Entry { key: format!(r"{base}\InprocServer32"), view,
                    server: dll.to_string_lossy().into_owned(), dll: true });
            }
        }
    }
    result
}

pub fn configure(bar: &Path, on: bool) -> bool {
    let entries = entries(bar,on);
    if !on { return entries.iter().fold(true, |ok,e| e.remove() && ok); }
    if !bar.is_file() || entries.iter().any(|e| e.present().is_err()) { return false; }
    let mut added: Vec<&Entry> = vec![];
    for entry in &entries {
        match entry.present() {
            Ok(true) => continue,
            Ok(false) if entry.create() => added.push(entry),
            _ => {
                for e in added.into_iter().rev() { e.remove(); }
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registration_views_use_distinct_libraries() {
        let all = entries(Path::new(r"C:\Program Files\topbar\topbar.exe"),false);
        assert_eq!(all.len(),8);
        for e in all.iter().filter(|e|e.dll) {
            assert_eq!(e.view == KEY_WOW64_32KEY,e.server.ends_with("_x86.dll"));
        }
    }
    #[test]
    fn cleanup_keeps_unrelated_values() {
        let base = format!(r"HKCU\Software\WinRust\Tests\Dialogs-{}",std::process::id());
        let entry = Entry { key: format!(r"{base}\Test"),view: KEY_WOW64_64KEY,server:"test.dll".into(),dll:true };
        assert!(entry.create());
        assert_eq!(entry.present(),Ok(true));
        assert!(crate::reg::set_text(&entry.key,"Other","keep"));
        assert!(entry.remove());
        assert_eq!(crate::reg::get_text(&entry.key,"Other").as_deref(),Some("keep"));
        assert!(crate::reg::set_text(&entry.key,"","foreign"));
        assert!(!entry.create());
        assert!(entry.remove());
        assert_eq!(crate::reg::get_text(&entry.key,"").as_deref(),Some("foreign"));
        crate::reg::delete_key(&base);
    }
}
