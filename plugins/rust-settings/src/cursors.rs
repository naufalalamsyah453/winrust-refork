//! The Windows pointer schemes (`HKCU\Control Panel\Cursors`) and the bundled Bibata Modern Ice cursors from the
//! supplied Windows release package (Regular, Large and Extra Large). The live side of the Keyboard & mouse page's pointer
//! rows; nothing here runs under `--render`, `--bench`, `--selftest` or the tests (the demo answers those, see demo.rs).
use std::{
    path::PathBuf,
    ptr::{null, null_mut},
};

use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    System::Registry::*,
    UI::WindowsAndMessaging::{SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SystemParametersInfoW},
};

use crate::sys::{self, wide};

const CURSORS: &str = r"Control Panel\Cursors";
const BUILTIN_SCHEMES: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Control Panel\Cursors\Schemes";
const SPI_SETCURSORS: u32 = 0x0057;
/// The live resize call Windows' own Settings makes (undocumented; `pvParam` is the pixel size, not the slider step).
const SPI_SETCURSORSIZE: u32 = 0x2029;

/// The seventeen cursor slots of a `Schemes` string, in Windows' order.
const VALUE_NAMES: [&str; 17] = [
    "Arrow", "Help", "AppStarting", "Wait", "Crosshair", "IBeam", "NWPen", "No", "SizeNS", "SizeWE", "SizeNWSE",
    "SizeNESW", "SizeAll", "UpArrow", "Hand", "Pin", "Person",
];

/// Cursor values newer schemes (and the Bibata `install.inf`) write beyond the seventeen slots of a `Schemes` string.
const EXTRA_VALUES: [&str; 6] = ["precisionhair", "Grab", "Pan", "Grabbing", "Zoom-in", "Zoom-out"];

/// Windows' own default (Aero) scheme; the same slots the registry's `Windows Aero` entry carries.
const DEFAULT_SCHEME: &str = r"%SystemRoot%\cursors\aero_arrow.cur,%SystemRoot%\cursors\aero_helpsel.cur,%SystemRoot%\cursors\aero_working.ani,%SystemRoot%\cursors\aero_busy.ani,,,%SystemRoot%\cursors\aero_pen.cur,%SystemRoot%\cursors\aero_unavail.cur,%SystemRoot%\cursors\aero_ns.cur,%SystemRoot%\cursors\aero_ew.cur,%SystemRoot%\cursors\aero_nwse.cur,%SystemRoot%\cursors\aero_nesw.cur,%SystemRoot%\cursors\aero_move.cur,%SystemRoot%\cursors\aero_up.cur,%SystemRoot%\cursors\aero_link.cur,%SystemRoot%\cursors\aero_pin.cur,%SystemRoot%\cursors\aero_person.cur";

/// One bundled Bibata package: its display name, asset folder and every cursor registry value with its file bytes.
pub struct Pack {
    pub name: &'static str,
    pub folder: &'static str,
    /// `(registry value name, cursor file name, embedded file)`.
    pub files: &'static [(&'static str, &'static str, &'static [u8])],
}

macro_rules! pack {
    ($name:expr, $folder:literal, $($value:literal => $file:literal),+ $(,)?) => {
        Pack {
            name: $name,
            folder: $folder,
            files: &[
                $(
                    (
                        $value,
                        $file,
                        include_bytes!(concat!(
                            env!("CARGO_MANIFEST_DIR"),
                            "/assets/Bibata-Modern-Ice/",
                            $folder,
                            "/",
                            $file
                        )),
                    ),
                )+
            ],
        }
    };
}

macro_rules! bibata_files {
    ($folder:literal) => {
        pack!(
            $folder,
            $folder,
            "Arrow" => "Pointer.cur",
            "Help" => "Help.cur",
            "AppStarting" => "Work.ani",
            "Wait" => "Busy.ani",
            "Crosshair" => "Cross.cur",
            "precisionhair" => "Cross.cur",
            "IBeam" => "Text.cur",
            "NWPen" => "Handwriting.cur",
            "No" => "Unavailable.cur",
            "SizeNS" => "Vert.cur",
            "SizeWE" => "Horz.cur",
            "SizeNWSE" => "Dgn1.cur",
            "SizeNESW" => "Dgn2.cur",
            "Grab" => "Move.cur",
            "SizeAll" => "Move.cur",
            "UpArrow" => "Alternate.cur",
            "Hand" => "Link.cur",
            "Pin" => "Pin.cur",
            "Person" => "Person.cur",
            "Pan" => "Pan.cur",
            "Grabbing" => "Grabbing.cur",
            "Zoom-in" => "Zoom-in.cur",
            "Zoom-out" => "Zoom-out.cur",
        )
    };
}

const fn named_pack(name: &'static str, folder: &'static str, mut p: Pack) -> Pack {
    p.name = name;
    p.folder = folder;
    p
}

/// The three Bibata Modern Ice packages from `Bibata-Modern-Ice-Windows.zip` (v2.0.6), in the order the list shows them.
pub const PACKS: [Pack; 3] = [
    named_pack("Bibata Modern Ice", "regular", bibata_files!("regular")),
    named_pack("Bibata Modern Ice (Large)", "large", bibata_files!("large")),
    named_pack("Bibata Modern Ice (Extra Large)", "extra-large", bibata_files!("extra-large")),
];

// ---------------------------------------------------------------------------------------------------------------------
// size

/// The pixel size of slider position `v` (0..=1) on Windows 11's fifteen pointer steps: 32, 48, ... 256 px.
#[must_use]
pub fn size_px(v: f32) -> u32 {
    32 + (v.clamp(0.0, 1.0) * 14.0).round() as u32 * 16
}

/// The slider position of a `CursorBaseSize` in pixels (32..=256), snapped to the nearest step.
#[must_use]
pub fn px_vol(px: u32) -> f32 {
    let step = ((px.clamp(32, 256) - 32) as f32 / 16.0).round().min(14.0) as u32;
    step as f32 / 14.0
}

/// `CursorBaseSize` as a 0..=1 gauge value; missing reads as Windows' 32 px.
pub fn size_vol() -> Option<f32> {
    Some(px_vol(sys::dword(HKEY_CURRENT_USER, CURSORS, "CursorBaseSize").unwrap_or(32)))
}

/// Writes `CursorBaseSize` and makes Windows apply it at once.
pub fn set_size(v: f32) {
    let px = size_px(v);
    if !sys::set_hkcu_dword(CURSORS, "CursorBaseSize", px) {
        return;
    }
    // SAFETY: the documented cursor reload plus the size call Windows' own Settings uses; no pointers are dereferenced.
    unsafe {
        SystemParametersInfoW(SPI_SETCURSORSIZE, 0, px as usize as *mut _, SPIF_UPDATEINIFILE);
        SystemParametersInfoW(SPI_SETCURSORS, 0, null_mut(), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE);
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// scheme strings

/// The first seventeen comma-separated cursor paths of a `Schemes` value (the tokens after them are the `.cpl` resource).
fn scheme_slots(value: &str) -> Vec<String> {
    let mut v: Vec<String> = value.split(',').take(VALUE_NAMES.len()).map(|s| s.trim().to_string()).collect();
    v.resize(VALUE_NAMES.len(), String::new());
    v
}

fn scheme_key(value: &str) -> String {
    scheme_slots(value).iter().map(|s| s.to_ascii_lowercase()).collect::<Vec<_>>().join(",")
}

/// Adds a scheme unless its name is already listed. Two names may share the same cursor files (Windows' registry has
/// `Windows Aero` with the same paths as the synthesized `Windows Default`), and both stay selectable.
fn add_scheme(schemes: &mut Vec<(String, String)>, name: &str, value: &str) {
    let name = name.trim();
    if name.is_empty() || schemes.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)) {
        return;
    }
    let slots = scheme_slots(value);
    if slots.iter().all(String::is_empty) {
        return;
    }
    schemes.push((name.to_string(), slots.join(",")));
}

// ---------------------------------------------------------------------------------------------------------------------
// registry

fn read_current_name() -> Option<String> {
    let key = wide(CURSORS);
    let mut buf = [0u16; 256];
    let mut n = (buf.len() * 2) as u32;
    // SAFETY: a null value name asks for the key's default value; the data goes into a local buffer.
    let rc = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), null(), RRF_RT_REG_SZ, null_mut(), buf.as_mut_ptr().cast(), &mut n) };
    if rc != ERROR_SUCCESS || n < 2 {
        return None;
    }
    let len = (n as usize / 2).saturating_sub(1).min(buf.len());
    let name = String::from_utf16_lossy(&buf[..len]);
    (!name.is_empty()).then_some(name)
}

/// The string values (REG_SZ and REG_EXPAND_SZ) of a registry key.
fn read_values(root: HKEY, key: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    // SAFETY: a key handle opened and closed here; each value is copied into local buffers.
    unsafe {
        let mut h: HKEY = null_mut();
        if RegOpenKeyExW(root, wide(key).as_ptr(), 0, KEY_READ, &mut h) != ERROR_SUCCESS {
            return out;
        }
        for i in 0.. {
            let (mut name, mut data) = ([0u16; 256], [0u16; 2048]);
            let (mut nn, mut nd, mut ty) = (name.len() as u32, (data.len() * 2) as u32, 0u32);
            if RegEnumValueW(h, i, name.as_mut_ptr(), &mut nn, null_mut(), &mut ty, data.as_mut_ptr().cast(), &mut nd) != ERROR_SUCCESS {
                break;
            }
            if ty == REG_SZ || ty == REG_EXPAND_SZ {
                let n = String::from_utf16_lossy(&name[..nn as usize]);
                let d = String::from_utf16_lossy(&data[..(nd as usize / 2).saturating_sub(1).min(data.len())]);
                out.push((n, d));
            }
        }
        RegCloseKey(h);
    }
    out
}

fn write_string(key: &str, name: &str, value: &str, ty: u32) -> bool {
    let (k, n, v) = (wide(key), wide(name), wide(value));
    // SAFETY: the strings are NUL-terminated and live through the call.
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), ty, v.as_ptr().cast(), (v.len() * 2) as u32) == ERROR_SUCCESS }
}

fn delete_value(key: &str, name: &str) -> bool {
    // SAFETY: plain key/value names.
    let rc = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr()) };
    rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND
}

fn builtin_schemes() -> Vec<(String, String)> {
    let mut schemes = Vec::new();
    add_scheme(&mut schemes, "Windows Default", DEFAULT_SCHEME);
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for (name, value) in read_values(root, BUILTIN_SCHEMES) {
            add_scheme(&mut schemes, &name, &value);
        }
    }
    let mut rest = schemes.split_off(1);
    rest.sort_by_key(|(n, _)| n.to_lowercase());
    schemes.append(&mut rest);
    schemes
}

// ---------------------------------------------------------------------------------------------------------------------
// choosing

#[derive(Clone, Debug)]
enum Source {
    Pack(usize),
    Builtin(String),
    Custom(String),
}

#[derive(Clone, Debug)]
struct Scheme {
    name: String,
    source: Source,
}

fn pack_from_text(text: &str) -> Option<usize> {
    let t = text.to_ascii_lowercase();
    if !t.contains("bibata-modern-ice") && !t.contains("bibata modern ice") {
        return None;
    }
    if t.contains("extra-large") || t.contains("extra large") {
        Some(2)
    } else if t.contains("large") {
        Some(1)
    } else {
        Some(0)
    }
}

fn current_pack() -> Option<usize> {
    if let Some(i) = sys::string(HKEY_CURRENT_USER, CURSORS, "Arrow").and_then(|p| pack_from_text(&p)) {
        return Some(i);
    }
    read_current_name().and_then(|n| pack_from_text(&n))
}

fn all_schemes() -> (Vec<Scheme>, Option<usize>) {
    let mut schemes: Vec<Scheme> = PACKS
        .iter()
        .enumerate()
        .map(|(i, p)| Scheme { name: p.name.to_string(), source: Source::Pack(i) })
        .collect();
    for (name, value) in builtin_schemes() {
        schemes.push(Scheme { name, source: Source::Builtin(value) });
    }
    let mut current = current_pack();
    if current.is_none() {
        if let Some(def) = read_current_name() {
            current = schemes.iter().position(|s| s.name.eq_ignore_ascii_case(&def));
            if current.is_none() {
                let slots: Vec<String> = VALUE_NAMES
                    .iter()
                    .map(|n| sys::string(HKEY_CURRENT_USER, CURSORS, n).unwrap_or_default())
                    .collect();
                if slots.iter().any(|s| !s.trim().is_empty()) {
                    let joined = slots.join(",");
                    let key = scheme_key(&joined);
                    current = schemes.iter().position(|s| match &s.source {
                        Source::Builtin(v) | Source::Custom(v) => scheme_key(v) == key,
                        Source::Pack(_) => false,
                    });
                    if current.is_none() {
                        let idx = schemes.len();
                        schemes.push(Scheme { name: def, source: Source::Custom(joined) });
                        current = Some(idx);
                    }
                }
            }
        }
        if current.is_none() {
            current = schemes.iter().position(|s| s.name == "Windows Default");
        }
    }
    (schemes, current)
}

/// The schemes on offer and the current one: bundled Bibata packages, `Windows Default`, the built-in registry schemes,
/// and the user's own scheme when it is neither.
pub fn list() -> (Vec<String>, Option<usize>) {
    let (schemes, current) = all_schemes();
    (schemes.into_iter().map(|s| s.name).collect(), current)
}

fn asset_root() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("APPDATA"))?;
    Some(PathBuf::from(base).join("WinRust").join("Cursors").join("Bibata-Modern-Ice").join("v2.0.6"))
}

fn extract(pack: &Pack) -> Option<PathBuf> {
    let dir = asset_root()?.join(pack.folder);
    std::fs::create_dir_all(&dir).ok()?;
    for &(_, file, bytes) in pack.files {
        let path = dir.join(file);
        if std::fs::metadata(&path).is_ok_and(|m| m.len() == bytes.len() as u64) {
            continue;
        }
        std::fs::write(&path, bytes).ok()?;
    }
    Some(dir)
}

fn apply_pack(pack: &Pack) -> bool {
    let Some(dir) = extract(pack) else { return false };
    let mut ok = true;
    for &(value, file, _) in pack.files {
        let path = dir.join(file);
        let Some(text) = path.to_str() else { return false };
        ok &= write_string(CURSORS, value, text, REG_EXPAND_SZ);
    }
    ok & write_string(CURSORS, "", pack.name, REG_SZ)
}

fn apply_builtin(name: &str, scheme: &str) -> bool {
    let slots = scheme_slots(scheme);
    let mut ok = true;
    for (i, value) in VALUE_NAMES.iter().enumerate() {
        let slot = slots[i].as_str();
        ok &= if slot.is_empty() {
            delete_value(CURSORS, value)
        } else {
            write_string(CURSORS, value, slot, REG_EXPAND_SZ)
        };
    }
    for value in EXTRA_VALUES {
        delete_value(CURSORS, value);
    }
    ok & write_string(CURSORS, "", name, REG_SZ)
}

/// Applies entry `i` of [`list`]: extracts a bundled package when needed, writes the cursor values and reloads the
/// system cursors. False when Windows would not take it.
pub fn set(i: usize) -> bool {
    let (schemes, _) = all_schemes();
    let Some(scheme) = schemes.get(i) else { return false };
    let ok = match &scheme.source {
        Source::Pack(k) => apply_pack(&PACKS[*k]),
        Source::Builtin(value) | Source::Custom(value) => apply_builtin(&scheme.name, value),
    };
    if ok {
        // SAFETY: reloads the cursors from the values just written; no pointers are dereferenced.
        unsafe {
            SystemParametersInfoW(SPI_SETCURSORS, 0, null_mut(), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE);
        }
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_package_has_all_cursor_values_and_valid_files() {
        assert_eq!(PACKS.len(), 3);
        for p in &PACKS {
            for value in VALUE_NAMES.iter().chain(EXTRA_VALUES.iter()) {
                assert!(p.files.iter().any(|f| f.0 == *value), "{} misses {value}", p.name);
            }
            for &(_, file, bytes) in p.files {
                assert!(bytes.len() > 100, "{file} is empty");
                if file.ends_with(".cur") {
                    assert_eq!(&bytes[..4], &[0, 0, 2, 0], "{file} is not a cursor");
                } else {
                    assert_eq!(&bytes[..4], b"RIFF", "{file} is not an animated cursor");
                }
            }
        }
    }

    #[test]
    fn scheme_strings_keep_seventeen_slots_and_drop_duplicate_names() {
        // seventeen cursor slots, then the `.cpl` resource Windows keeps after them (as in the real Schemes values)
        let slots = scheme_slots(concat!(
            r"%SystemRoot%\cursors\aero_busy.ani",
            ",,,,,,,,,,,,,,,,",
            ",@main.cpl,-1020"
        ));
        assert_eq!(slots.len(), 17);
        assert_eq!(slots[0], r"%SystemRoot%\cursors\aero_busy.ani");
        assert!(slots[4..].iter().all(String::is_empty));

        let mut schemes = vec![("Windows Default".to_string(), DEFAULT_SCHEME.to_string())];
        add_scheme(&mut schemes, "windows default", "%SystemRoot%\\cursors\\aero_working.ani,,,@main.cpl,-1020");
        add_scheme(&mut schemes, "Windows Aero", DEFAULT_SCHEME);
        add_scheme(
            &mut schemes,
            "Windows Black",
            concat!(r"%SystemRoot%\cursors\arrow_r.cur", ",,,,,,,,,,,,,,,,", ",@main.cpl,-1011"),
        );
        assert_eq!(schemes.len(), 3);
        assert_eq!(schemes[1].0, "Windows Aero");
        assert_eq!(schemes[2].0, "Windows Black");
        assert_eq!(scheme_slots(&schemes[2].1)[0], r"%SystemRoot%\cursors\arrow_r.cur");
    }

    #[test]
    fn pointer_sizes_snap_to_the_fifteen_windows_steps() {
        assert_eq!(size_px(0.0), 32);
        assert_eq!(size_px(0.5), 144);
        assert_eq!(size_px(1.0), 256);
        assert_eq!(px_vol(32), 0.0);
        assert_eq!(px_vol(144), 0.5);
        assert_eq!(px_vol(256), 1.0);
        for step in 0..=14u32 {
            let px = 32 + step * 16;
            let v = px_vol(px);
            assert_eq!(size_px(v), px);
        }
    }
}
