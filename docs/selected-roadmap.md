# WinRust REfork selected roadmap

Baseline [v0.8.96 source](https://github.com/naufalalamsyah453/winrust-refork/commit/5a502254ce800618ebcf6226e2b28c0195f6519e). The order below is proposed. Only the Properties fix is in this patch. No release dates or version numbers are assigned.

## Current fix

**Properties** keeps a 452 × 432 DIP window during progressive counting, subject to the monitor work area. The count, logical size and size on disk update in place. Check a large folder during counting, stop, recalculate and completion on General and Details. Compare window bounds before and after at the same DPI. On a smaller monitor, check that controls remain reachable. Windows CI covers the sizing calculations. Desktop verification is pending.

## 1. Explorer and WinRust Dialog

| Feature | First usable result | Acceptance check |
| --- | --- | --- |
| Batch Rename | Preview a prefix, suffix, replacement or numbered sequence on selected files. Preserve extensions by default. | Detect existing targets, duplicate names and invalid names before applying. Report partial failures per file. |
| Folder Color | Choose or reset a folder color from its context menu. Store the preference per user. | Explorer and Dialog agree in list and grid views after restart. Preserve custom icons. |
| 32-bit Dialog support | Package the x86 dialog component alongside x64 on 64-bit Windows. | Test Open, Save As, folder selection, filters, cancellation and focus return from both architectures. Verify uninstall restores prior registrations. |

## 2. Desktop, audio and capture

| Feature | First usable result | Acceptance check |
| --- | --- | --- |
| Caps Lock indicator | A compact indicator in the right taskbar area while Caps Lock is active. | Reflect the initial state and keyboard changes without shifting the clock. |
| Volume Mixer | Expand Sound in Control Center for per-app volume and mute. Keep the master slider and output selector. | Two apps play independently. Sessions appear and disappear as apps start and stop. |
| Window Rules | Match an executable and remember its monitor, position, size and always-on-top preference. | Preview, disable and delete rules. Recover off-screen windows when a monitor disconnects. |
| Scrolling screenshot | Select a scrollable region, stitch overlapping frames and preview before saving. | Stop on repeated content, cancellation or a size limit. Avoid duplicate fixed headers and respect capture restrictions. |
| Notification Center | Extend the existing panel to group and dismiss third-party notifications by app. | First validate package identity, consent and installer compatibility. Keep WinRust notifications available if access is denied. |

## 3. Replacement apps

| Feature | First usable result | Acceptance check |
| --- | --- | --- |
| WinRust Security | Extend the existing status, scan, history and exclusion screens with quarantine review and supported restore actions. | Show item, original path and consequences before confirmation. Preserve UAC, policy restrictions and clear errors. |
| Settings | Complete local account management, including account type and group membership. | Review changes, preserve the last administrator and handle canceled elevation without changes. |
| Administration | Extend Services and Task Scheduler in place. Add weekly and sign-in triggers alongside the existing daily task editor. Share local user management with Settings. | Preview affected services and dependencies before restart. Show the next task run and last result. Keep privileged changes behind UAC. |

**Example workflow.** If a print job is stuck, open Administration → Services → Print Spooler, inspect dependencies and request a restart. To start a backup app every Friday, choose Task Scheduler, select the app, set Friday and the time, then check the next scheduled run. Today some advanced actions still open Windows consoles. The goal is to complete these workflows inside WinRust.

## 4. Personalization

| Feature | First usable result | Acceptance check |
| --- | --- | --- |
| Global corner radius | One setting for WinRust windows, menus and panels with preview and reset. | Keep maximized windows square and align clipping, borders and hit areas across DPI levels. |
| System icon themes | Apply a shared icon pack across WinRust shell surfaces, Explorer and Dialog. | Fall back to built-in icons for missing entries. Preserve custom shortcut icons. No Windows resource patching. |
| Animation speed by component | Separate speeds for Start, taskbar popups, window transitions, menus and Alt+Tab. | Preview and reset each setting independently. Respect disabled animations. |
