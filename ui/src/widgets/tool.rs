//! Regedit's hierarchy for REfork utility windows. All dimensions are DIPs.
use super::{caption, look};
use crate::frame::{Frame, Id};
use crate::gfx::{Align, Canvas, Font, Rect, Rgba};

const WINDOW: Rgba = Rgba::pair(0x1b1c22, 0xfbfbfc);
const BAR: Rgba = Rgba::pair(0x141519, 0xeef0f3);
const WELL: Rgba = Rgba::pair(0x16171c, 0xf1f2f5);
const HAIR: Rgba = Rgba::white(0.07);

pub enum Tool { Security, Diagnostics, Configuration, Properties, Administration, Fonts, Folder, Open }

impl Tool {
    fn icon(self) -> (u32, &'static str) {
        match self {
            Self::Security => (0x16886f, "M12 2L3 6v6q0 6 9 10 9-4 9-10V6zM8 12l3 3 5-6"),
            Self::Diagnostics => (0x4778d8, "M3 4h18v13H3zM8 21h8M12 17v4M5 11h4l2-4 3 7 2-3h3"),
            Self::Configuration => (0x8b60ce, "M3 7h5m4 0h9M3 17h10m4 0h4M8 4h4v6H8zM13 14h4v6h-4z"),
            Self::Properties => (0x3979c4, "M3 4h18v13H3zM7 21h10M12 17v4M12 7v1m0 2v4"),
            Self::Administration => (0xb77627, "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z"),
            Self::Fonts => (0xb65083, "M3 20L10 4l7 16M6 14h8M16 9h5m-2.5 0v11"),
            Self::Folder => (0xc4892b, "M2 5h8l2 3h10v12H2zM2 10h20"),
            Self::Open => (0x437dbb, "M10 5H4v15h15v-6M12 12l9-9M13 3h8v8"),
        }
    }
}

pub fn window(c: &mut Canvas<'_>, f: &mut Frame<'_>, tool: Tool, title: &str, height: f32, controls: bool) {
    let (w, h) = f.size;
    let bar = Rect::new(0.0, 0.0, w, height);
    c.fill(Rect::new(0.0, 0.0, w, h), 0.0, WINDOW);
    c.fill(bar, 0.0, BAR);
    c.fill(Rect::new(0.0, height, w, 1.0), 0.0, HAIR);
    let end = if controls { caption::window_buttons(c, f, bar) } else { w };
    let (color, glyph) = tool.icon();
    let base = Rgba::hex(color);
    let tile = Rect::new(12.0, bar.cy()-11.0, 22.0, 22.0);
    c.gradient_diagonal(tile, 6.0, base.mix(Rgba::pure_white(1.0), 0.21), base);
    c.icon(glyph, (tile.cx(), tile.cy()), 15.0, 1.9, Rgba::pure_white(1.0), 0.0);
    c.text_fit(title, Rect::new(44.0, 0.0, (end-54.0).max(0.0), height), Font::new(13.0,600), look::T1, Align::Start);
}

/// A compact review popup uses its own heading and action controls.
pub fn popup(c: &mut Canvas<'_>, w: f32, h: f32) {
    c.fill(Rect::new(0.0, 0.0, w, h), 0.0, WINDOW);
    c.fill(Rect::new(0.0, 0.0, w, 48.0), 0.0, BAR);
    c.fill(Rect::new(0.0, 48.0, w, 1.0), 0.0, HAIR);
}

pub fn sidebar(c: &mut Canvas<'_>, r: Rect) {
    c.fill(r, 0.0, WELL);
    c.fill(Rect::new(r.x + r.w - 1.0, r.y, 1.0, r.h), 0.0, HAIR);
}

pub fn card(c: &mut Canvas<'_>, r: Rect, radius: f32) {
    c.fill(Rect::new(r.x, r.y+1.5, r.w, r.h), radius, Rgba::css(0,0,0,0.09));
    c.fill(r, radius, look::CARD);
    c.ring(r.inset(0.5), radius-0.5, 1.0, HAIR);
}

pub fn row(c: &mut Canvas<'_>, r: Rect, selected: bool, hover: f32) {
    if selected {
        c.fill(r, 6.0, look::accent().alpha(0.2));
        c.fill(Rect::new(r.x, r.y+6.0, 3.0, r.h-12.0), 1.5, look::accent());
    }
    if hover > 0.0 { c.fill(r, 6.0, Rgba::white(0.055*hover)); }
}

pub fn tab(c: &mut Canvas<'_>, f: &mut Frame<'_>, id: Id, r: Rect, label: &str, active: bool) {
    let hot = f.focusable(id, r);
    f.hand();
    c.fill(r, 7.0, WELL);
    c.fill(r, 7.0, if active { look::accent().alpha(0.18) } else { Rgba::white(0.035) });
    c.fill(r, 7.0, Rgba::white(0.06*hot.hover + 0.04*hot.press));
    if active { c.fill(Rect::new(r.cx()-12.0, r.y+r.h-3.0, 24.0, 3.0), 1.5, look::accent()); }
    if hot.focus { c.ring(r, 7.0, 1.5, look::focus_ring()); }
    c.text_fit(label, r.inset(3.0), Font::new(13.0, if active {600} else {500}), look::T1, Align::Center);
}

pub fn nav(c: &mut Canvas<'_>, f: &mut Frame<'_>, id: Id, r: Rect, glyph: &'static str, label: &str, active: bool) {
    let hot = f.focusable(id, r);
    f.hand();
    row(c, r, active, hot.hover + hot.press);
    if hot.focus { c.ring(r, 6.0, 1.5, look::focus_ring()); }
    let ink = if active { look::accent().accent_text() } else { look::T2 };
    c.icon(glyph, (r.x+20.0, r.cy()), 16.0, 1.8, ink, 0.0);
    c.text_fit(label, Rect::new(r.x+36.0,r.y,r.w-42.0,r.h), Font::new(13.0,500), look::T1, Align::Start);
    f.tip(label.to_owned());
}

pub fn divider(c: &mut Canvas<'_>, x: f32, y: f32, width: f32) {
    c.fill(Rect::new(x, y, width, 1.0), 0.0, HAIR);
}
