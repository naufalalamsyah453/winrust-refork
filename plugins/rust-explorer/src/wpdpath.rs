//! Where a phone's folders are in the file manager: `\\?\WPD\<device>\<storage>\<folders>`. It is a verbatim path, so it is absolute,
//! `parent()` and `join()` work on it, and Windows answers "not found" at once to anything that asks the disk about it (a `\\server\share`
//! path would send it looking for a network host). The folders themselves come from `portable_devices`; nothing here is on a disk.
use std::path::{Component, Path, PathBuf, Prefix};

const ROOT: &str = "WPD";

/// The path of the device, storage or folder `parts` name (empty: the list of devices).
#[must_use]
pub fn path(parts: &[String]) -> PathBuf {
    let mut p = PathBuf::from(format!(r"\\?\{ROOT}\"));
    for part in parts {
        p.push(part);
    }
    p
}

/// The names under `\\?\WPD\` that `p` has, `None` when `p` is not such a path.
#[must_use]
pub fn split(p: &Path) -> Option<Vec<String>> {
    let mut it = p.components();
    match it.next()? {
        Component::Prefix(x) if matches!(x.kind(), Prefix::Verbatim(n) if n.eq_ignore_ascii_case(ROOT)) => {}
        _ => return None,
    }
    Some(it.filter_map(|c| if let Component::Normal(n) = c { Some(n.to_string_lossy().into_owned()) } else { None }).collect())
}

#[must_use]
pub fn is_wpd(p: &Path) -> bool {
    split(p).is_some()
}

/// The folder above `p`; the device's own folder (and the list of devices) has This PC above it, which is `None` here.
#[must_use]
pub fn up(p: &Path) -> Option<PathBuf> {
    let mut v = split(p)?;
    if v.len() <= 1 {
        return None;
    }
    v.pop();
    Some(path(&v))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_string()).collect()
    }

    #[test]
    fn a_path_reads_back_into_its_names() {
        let p = path(&s(&["Pixel 8", "Internal shared storage", "DCIM", "Camera"]));
        assert_eq!(split(&p), Some(s(&["Pixel 8", "Internal shared storage", "DCIM", "Camera"])));
        assert_eq!(split(&path(&[])), Some(vec![]));
        assert!(p.is_absolute());
    }

    #[test]
    fn other_paths_are_not_devices() {
        assert_eq!(split(Path::new(r"C:\Users")), None);
        assert_eq!(split(Path::new(r"\\server\share\x")), None);
        assert_eq!(split(Path::new(r"\\?\C:\x")), None);
        assert!(!is_wpd(Path::new(r"D:\WPD")));
        assert!(is_wpd(Path::new(r"\\?\wpd\Phone")), "the prefix is not case sensitive");
    }

    #[test]
    fn up_stops_at_the_device() {
        let p = path(&s(&["Phone", "Card", "Music"]));
        assert_eq!(up(&p), Some(path(&s(&["Phone", "Card"]))));
        assert_eq!(up(&path(&s(&["Phone", "Card"]))), Some(path(&s(&["Phone"]))));
        assert_eq!(up(&path(&s(&["Phone"]))), None, "above a device is This PC");
        assert_eq!(up(Path::new(r"C:\x")), None);
    }

    #[test]
    fn a_name_with_spaces_and_dots_survives() {
        let n = s(&["Galaxy S21 Ultra", "Card", "a.b c", "x.jpg"]);
        assert_eq!(split(&path(&n)), Some(n));
    }
}
