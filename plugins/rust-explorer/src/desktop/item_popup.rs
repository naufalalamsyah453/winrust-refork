//! Local file menu when the bar cannot host the full shell menu.
use super::window::{MENU_OPEN, MENU_RUNAS, MENU_COPY_PATH, MENU_ZIP, MENU_EXTRACT,
    MENU_RENAME, MENU_PIN, MENU_DELETE, MENU_PROPS};
use crate::fm::ops::ic;
use std::{cell::Cell, rc::Rc, os::windows::io::AsRawHandle};
use winrust_ui::{
    core::App,
    frame::{Button, Cx, Frame, Id, Mods},
    gfx::{Canvas, Rect},
    widgets::{look, overlay::{self, MenuItem, PAD, ROW, SEP}},
    window::{self, Options},
};

fn rows(commands: &[(u32, &str)]) -> Vec<MenuItem> {
    let mut items = Vec::new();
    for &(id, text) in commands {
        if !items.is_empty() && matches!(id, MENU_DELETE | MENU_PROPS) {
            items.push(MenuItem::sep());
        }
        let icon = match id {
            MENU_OPEN => ic::OPEN,
            MENU_RUNAS => "M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z",
            MENU_COPY_PATH => ic::COPY_PATH,
            MENU_ZIP => ic::ZIP,
            MENU_EXTRACT => ic::UNZIP,
            MENU_RENAME => ic::REN,
            MENU_PIN => ic::PIN,
            MENU_PROPS => ic::PROPS,
            _ => ic::DEL,
        };
        let item = MenuItem::new(text).icon(icon).value(id as usize).disabled(id == 0);
        items.push(if id == MENU_DELETE { item.danger() } else { item });
    }
    items
}

struct Popup {
    at: (i32, i32),
    items: Vec<MenuItem>,
    choice: Rc<Cell<Option<u32>>>,
}

fn enabled(item: &MenuItem) -> bool {
    !item.disabled && !item.sep
}

impl App for Popup {
    fn title(&self) -> String { "WinRust Desktop".into() }
    fn popup(&self) -> bool { true }
    fn popup_topmost(&self) -> bool { true }
    fn popup_anchor(&self) -> Option<(i32, i32)> { Some(self.at) }
    fn caption_height(&self) -> f32 { 0.0 }
    fn min_size(&self) -> (f32, f32) { (304.0, overlay::level_height(&self.items)) }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let (w, h) = f.size;
        c.fill(Rect::new(0.0, 0.0, w, h), 12.0, look::MENU_SOLID);
        let mut y = PAD;
        for (i, item) in self.items.iter().enumerate() {
            let height = if item.sep { SEP } else { ROW };
            let row = Rect::new(PAD, y, w - 2.0 * PAD, height);
            let lit = if enabled(item) {
                let hot = f.focusable(i as Id, row);
                f.hand();
                if hot.focus { 1.0 } else { hot.hover }
            } else { 0.0 };
            overlay::paint_menu_row(c, row, item, true, lit);
            y += height;
        }
    }

    fn click(&mut self, id: Id, b: Button, _: f32, _: f32, cx: &mut Cx) {
        if b == Button::Middle { return; }
        if let Some(value) = self.items.get(id as usize).filter(|i| enabled(i)).and_then(|i| i.value) {
            self.choice.set(Some(value as u32));
            cx.close_window();
        }
    }

    fn key(&mut self, vk: u32, _: Mods, cx: &mut Cx) -> bool {
        let ids: Vec<_> = self.items.iter().enumerate().filter(|(_, i)| enabled(i)).map(|(i, _)| i as Id).collect();
        let n = ids.len();
        if vk == 0x1b { cx.close_window(); return true; }
        if n == 0 { return false; }
        let pos = ids.iter().position(|&i| Some(i) == cx.focus);
        let next = match vk {
            0x24 => 0,
            0x23 => n - 1,
            0x26 => (pos.unwrap_or(0) + n - 1) % n,
            0x28 => pos.map_or(0, |i| (i + 1) % n),
            _ => return false,
        };
        cx.focus(ids[next]);
        true
    }
}

pub(super) fn pick(at: (i32, i32), commands: &[(u32, &str)]) -> Option<u32> {
    let items = rows(commands);
    if items.is_empty() { return None; }
    // The popup host posts WM_QUIT on close. Keep its queue separate from the
    // desktop and run the selected command only on the desktop's own thread.
    let worker = std::thread::Builder::new().name("desktop-menu".into()).spawn(move || {
        let choice = Rc::new(Cell::new(None));
        let popup = Popup { at, items, choice: choice.clone() };
        let opts = Options { class: "WinRustDesktopItemMenu", size: popup.min_size(), ..Default::default() };
        window::run(Box::new(popup), opts);
        choice.get()
    }).ok()?;
    use windows_sys::Win32::{Foundation::WAIT_OBJECT_0,
        UI::WindowsAndMessaging::{MsgWaitForMultipleObjects, QS_ALLINPUT}};
    let thread = worker.as_raw_handle();
    loop {
        // SAFETY: worker owns the live thread handle until join. Wake on either
        // its exit or queued desktop input, without polling while idle.
        let result = unsafe { MsgWaitForMultipleObjects(1, &thread, 0, u32::MAX, QS_ALLINPUT) };
        if result == WAIT_OBJECT_0 { break; }
        if result != WAIT_OBJECT_0 + 1 || crate::shellmenu::pump() { return None; }
    }
    worker.join().ok().flatten()
}

#[test]
fn disabled_bin_status_and_separators_are_not_commands() {
    let items = rows(&[(1, "Open"), (0, "Empty"), (MENU_DELETE, "Delete"), (MENU_PROPS, "Properties")]);
    assert!(items[1].disabled);
    assert!(items.iter().any(|i| i.danger));
    let ids: Vec<_> = items.iter().filter(|i| enabled(i)).map(|i| i.value.unwrap() as u32).collect();
    assert_eq!(ids, [1, MENU_DELETE, MENU_PROPS]);
}
