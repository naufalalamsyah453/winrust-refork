//! Only the file-system part of Explorer's commands belongs to the file manager that replaces it (after upstream #380).
use std::path::Path;

/// What an Explorer command line asks for, as far as a file manager can do it.
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    Default,
    Directory(String),
    Select(String),
}

impl Target {
    /// An existing folder (the path may be quoted or relative).
    #[must_use]
    pub fn directory(path: &str) -> Option<Self> {
        let path = path.trim().trim_matches('"');
        let path = std::path::absolute(path).ok()?;
        path.is_dir().then(|| Self::Directory(path.to_string_lossy().into_owned()))
    }

    /// The arguments of an `explorer.exe` command line: nothing, a folder, `/e,folder`, `/n,folder` or `/select,file`. A shell address
    /// (`shell:...`, `::{GUID}`, `ms-settings:`) or a folder that is not there is not a file manager's: None.
    #[must_use]
    pub fn explorer_args(args: &str) -> Option<Self> {
        let args = args.trim();
        if args.is_empty() {
            return Some(Self::Default);
        }
        // Consume only leading switches. Commas inside a file name belong to the path.
        let mut rest = args;
        while let Some((verb, tail)) = rest.split_once([',', ' ', '\t']) {
            if !["/n", "/e", "/separate", "/reuse"].iter().any(|v| verb.eq_ignore_ascii_case(v)) {
                break;
            }
            rest = tail.trim_start();
        }
        if let Some((verb, target)) = rest.split_once([',', ' ', '\t', '='])
            && (verb.eq_ignore_ascii_case("/select") || verb.eq_ignore_ascii_case("--select"))
        {
            let target = target.trim().trim_matches('"');
            if target.is_empty() || target.contains('"') { return None; }
            let path = std::path::absolute(target).ok()?;
            return (path.exists() && path.file_name().is_some()).then(|| Self::Select(path.to_string_lossy().into_owned()));
        }
        if rest.is_empty() { return None; }
        Self::directory(rest)
    }

    /// The command line of the file manager for it.
    #[must_use]
    pub fn args(&self) -> Vec<String> {
        match self {
            Self::Default => Vec::new(),
            Self::Directory(path) => vec![path.clone()],
            Self::Select(path) => vec!["--select".into(), path.clone()],
        }
    }

    /// Starts `exe` for it with the desktop user's normal token (as [`crate::reveal`] does); false when nothing was started.
    pub fn launch(&self, exe: &Path) -> bool {
        let args = self.args();
        if crate::proc::spawn_as_user(exe, &args).is_ok() {
            return true;
        }
        let quoted: String = args.iter().map(|a| format!(" \"{a}\"")).collect();
        !args.iter().any(|a| a.contains('"')) && crate::launch::start_as_session_user(&format!("\"{}\"{quoted}", exe.display()))
    }
}

/// Non-elevated Run commands only. Preserve native shell addresses and unrecognized switches.
pub fn route_explorer(exe: &str, args: &str) -> bool {
    if !windows_explorer(exe){return false}
    let Some(fm)=crate::replacement_file_manager() else{return false};
    if let Some(target)=Target::explorer_args(args) {
        // Once recognized, a failed launch must not retry with explorer.exe.
        let _=target.launch(&fm);
        return true;
    }
    if let Some(address)=namespace(args) {
        let _=crate::proc::spawn_as_user(&fm,&[address.to_string()]);
        return true;
    }
    false
}

pub fn namespace(args:&str)->Option<&str>{
    let s=args.trim().trim_matches('"');
    let lower=s.to_ascii_lowercase();
    let direct=lower.strip_prefix("/e,").unwrap_or(&lower);
    if (direct.starts_with("shell:") || direct.starts_with("::{")) && !direct.starts_with("shell:appsfolder") && !direct.contains('"') {
        return Some(&s[s.len()-direct.len()..]);
    }
    None
}

/// `exe` names Windows' own Explorer: the bare name, or `explorer.exe` in the Windows folder.
#[must_use]
pub fn windows_explorer(exe: &str) -> bool {
    exe.eq_ignore_ascii_case("explorer")
        || exe.eq_ignore_ascii_case("explorer.exe")
        || std::env::var("windir").is_ok_and(|dir| exe.eq_ignore_ascii_case(&format!(r"{dir}\explorer.exe")))
}

#[cfg(test)]
mod tests {
    use super::Target;

    #[test]
    fn known_locations_can_be_forwarded_without_capturing_store_apps() {
        assert_eq!(super::namespace("/e,shell:Downloads"),Some("shell:Downloads"));
        assert_eq!(super::namespace("shell:AppsFolder\\Example"),None);
        assert_eq!(super::namespace("https://example.com"),None);
    }
    #[test]
    fn a_real_file_and_folder_are_the_file_managers_but_shell_addresses_stay_in_windows() {
        let dir = std::env::current_dir().unwrap();
        let file = dir.join("Cargo.toml");
        assert_eq!(Target::explorer_args(&format!("/select,\"{}\"", file.display())), Some(Target::Select(file.to_string_lossy().into())));
        assert_eq!(Target::explorer_args(&format!("/e,\"{}\"", dir.display())), Some(Target::Directory(dir.to_string_lossy().into())));
        for prefix in ["/separate,/e,/SELECT,", "/n /select ", "/reuse, --select="] {
            assert_eq!(Target::explorer_args(&format!("{prefix}\"{}\"", file.display())), Some(Target::Select(file.to_string_lossy().into())));
        }
        assert_eq!(Target::explorer_args(&format!("/select,{}", dir.display())), Some(Target::Select(dir.to_string_lossy().into())));
        for bad in ["/select,", "/select,\"\"", "/separate,/select,", "/e,"] {
            assert_eq!(Target::explorer_args(bad), None);
        }
        assert_eq!(Target::explorer_args(""), Some(Target::Default));
        for address in ["shell:MyComputerFolder", "shell:ControlPanelFolder", "ms-settings:", "/factory,{1234} -Embedding", r"C:\no\such\folder"] {
            assert_eq!(Target::explorer_args(address), None, "{address}");
        }
        assert_eq!(Target::Select("C:\\a b\\c.txt".into()).args(), ["--select", "C:\\a b\\c.txt"]);
    }
}
