# WinRust REfork app coverage

Source review for v0.8.92. The table covers all 21 plugin directories and the separate utilities in Settings. The last column identifies limits or concrete test targets. A test target does not imply that a feature is missing. Windows CI does not exercise real boot changes, UAC consent, hardware or visual transitions.

| Component and source | Implemented paths | Limit or next verification |
|---|---|---|
| [System Configuration](../plugins/rust-settings/src/system_configuration.rs) | Current boot mode, service search and startup edits, reviewed BCD changes, startup profiles, Task Manager startup and 18 Tools shortcuts | See scope below. Test on disposable multi-boot and localized Windows images. |
| [System Properties](../plugins/rust-settings/src/system_properties.rs) | Computer identity, membership, environment variables, restore point creation and three recent restore points | Can disable RDP or require NLA. No remote enable or firewall changes. Verify user vs machine changes when UAC uses another account. |
| [DirectX Diagnostics](../plugins/rust-settings/src/directx_diagnostics.rs) | Provider queries, readable labels and report export | Some providers return incomplete reports. Check multiple GPUs and sound endpoints. |
| [Security](../plugins/rust-settings/src/security.rs) | Provider status, scans, history, firewall, health and administrator review/removal of Defender exclusions | Hello setup opens Windows sign-in options. Adding exclusions, quarantine restore and complete enterprise controls are unavailable. |
| [Administration](../plugins/rust-settings/src/administration.rs) | Service dependencies and exit codes, task timing and missed runs, resources, performance, computer, firewall and credentials | Advanced console operations can still use Windows. |
| [Font Viewer](../plugins/rust-settings/src/fonts.rs) | Installed font search, size and bold previews | Verify font families, variable axes and missing glyphs. |
| [Settings](../plugins/rust-settings/src) | Display, audio, networking, Bluetooth, apps, updates and personalization | Account management is partial. Check policy-controlled settings and unavailable devices. |
| [Task Manager](../plugins/rtaskmgr-win32/src) | Process control, CPU, GPU, networking, services, startup, tray and run dialog | Verify Ctrl+Shift+Esc, UAC cancellation, disabled startup entries and per-user startup under alternate credentials. |
| [Registry Editor](../plugins/rs-regedit/src) | Key/value operations, backups, search and registry file import/export | Protected keys have extra restrictions. Check ACLs and both registry views. |
| [Device Manager](../plugins/rs-devices/src/guard.rs) | Enable, disable, update, rollback, uninstall and rescan | Protected device classes and system-drive devices reject destructive actions. |
| [Disk Management](../plugins/rs-diskmgmt/src/ops.rs) | Resize, create, delete, format, labels and drive letters | Quick and full formats check the typed letter and volume GUID in WinRust. Verify dynamic, removable and recovery partitions. |
| [Event Viewer](../plugins/rs-events/src) | Local channels, EVTX, XPath, details, export and publisher metadata | Check remote logs, subscriptions and custom views. |
| [MMC router](../plugins/rs-mmc/src/main.rs) | Routes recognized consoles to installed WinRust tools | Unrecognized consoles still use MMC. |
| [Explorer](../plugins/rust-explorer/src) | Search, transfers, properties, recycle, device browsing, shares and desktop | Direct explorer.exe launches can bypass associations. Verify partial transfers and File History reconstruction. |
| [Dialog and shim](../plugins/dialog-shim/src/lib.rs) | Standard dialog integration with [Topbar server](../plugins/topbar/src/file_dialog_server.rs) and [Explorer picker](../plugins/rust-explorer/src/filedialogs.rs) | Custom pickers, application-specific events and mixed bitness require compatibility testing. |
| [Shell](../plugins/rs-shell/src/main.rs) | Replacement and overlay sessions, desktop shortcuts and recovery | Explorer remains the recovery shell. Check Win+D across monitors. |
| [Topbar](../plugins/topbar/src) | Start, quick settings, virtual desktops, capture, taskbar and motion | Third-party notification ingestion deferred. Verify elevated windows, transparent restore and protected capture. |
| [Search](../plugins/rust-search/src) | NTFS MFT, USN updates, launcher and resident index | Verify non-NTFS volumes, disconnected drives and journal rollover. |
| [Terminal](../plugins/rust-term/src) | PTY, VT parser and keyboard handling | Exercise long-running console apps, IME and resize. |
| [Notepad](../plugins/rs-notepad/src) | Drafts, encoding, find, undo, print and save | Verify mixed line endings, recovery and read-only files. |
| [Calculator](../plugins/rs-calc/src) | Expressions, functions, history, programmer mode and units | Check high precision, locale-specific input and converter coverage. |
| [PhotoView](../plugins/photoview/src) | Folder navigation, image decoding, rotation and metadata | Verify unsupported codecs, EXIF rotation and large images. |
| [VideoView](../plugins/videoview/src) | Playback, chapters, queue, subtitles, seeking and media controls | Verify codec availability, multi-track media and external subtitles. |
| [WinRust Disk](../plugins/winrust-disk/src) | NTFS scan, folder walk, usage view and deletion | Verify inaccessible folders and junction accounting. |
| [Disk cleaner](../plugins/rs-du/src) | Usage reports, cleanup, quarantine and restore | Check locked files and restore collisions. |
| [Debloat](../plugins/debloat/src/main.rs) | Preview, status, apply and undo | Confirm undo after partial failure. |
| [Purge](../plugins/purge/src/main.rs) | Preview, confirmation and app removal | Removal is irreversible. Keep destructive operations out of smoke tests. |

## System Configuration scope

- Boot supports timeout, loader selection, default entry, Safe Boot variants, alternate shell, boot log, base video, OS boot information, GUI suppression, CPU and memory limits. Each reviewed change persists until changed again. No automatic restart.
- Profiles operate on the eligible service and startup app list. Normal restores saved startup types, Diagnostic selects eligible third-party services and startup items, and Selective lets the user choose. This clean-boot subset does not reproduce every Windows Diagnostic Startup setting. Protected services, drivers, unknown publishers and services with dependencies or triggers stay outside the bulk editor. Run, Run32 and StartupFolder items are managed within WinRust. Task Manager is also accessible. The account shown is the account running the elevated process.
- A partial service operation reports the verified count. Reopen Profiles to inspect the saved changes. The batch is not atomic.
- No native msconfig.exe fallback. Unknown BCD output is rejected. Loader deletion, advanced debug transports, system-wide diagnostic policies and arbitrary memory values are not implemented.
