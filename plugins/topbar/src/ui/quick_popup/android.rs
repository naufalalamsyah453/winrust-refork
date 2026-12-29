//! Android-style quick controls. Stored order and actions are shared with the WinRust layout.
use super::*;

pub(super) const FIRST_SLIDER: f32 = PAD + 44.0;
pub(super) const ROW: f32 = 32.0 + GAP;

pub(super) fn top(bright: bool) -> f32 {
    FIRST_SLIDER + if bright { 2.0 * ROW } else { ROW }
}

pub(super) fn power(g: &Geo) -> Rect {
    Rect::new(g.gear.x - 48.0, g.gear.y, 40.0, 40.0)
}

pub(super) fn more(r: Rect) -> Rect {
    let width = if r.w > 110.0 { 32.0 } else { 21.0 };
    Rect::new(r.x + r.w - width, r.y, width, r.h)
}

impl QuickPanel {
    pub(super) fn slot_rect(&self, slot: usize) -> Rect {
        if !self.android { return grid_rect(cell(slot)); }
        let y = top(self.bright);
        if slot < 4 {
            let w = (INNER - GAP) / 2.0;
            Rect::new(PAD + (slot % 2) as f32 * (w + GAP), y + (slot / 2) as f32 * 72.0, w, 64.0)
        } else {
            let n = self.count().saturating_sub(4).clamp(1, 5);
            let w = (INNER + GAP) / n as f32 - GAP;
            Rect::new(PAD + (slot - 4).min(n - 1) as f32 * (w + GAP), y + 144.0, w, 52.0)
        }
    }

    pub(super) fn nearest_slot(&self, x: f32, y: f32) -> usize {
        let row = if y < top(self.bright) + 68.0 { 0 } else if y < top(self.bright) + 140.0 { 2 } else { 4 };
        (row..self.count().min(if row == 4 { 9 } else { row + 2 }))
            .min_by(|&a, &b| (self.slot_rect(a).cx() - x).abs().total_cmp(&(self.slot_rect(b).cx() - x).abs()))
            .unwrap_or_else(|| self.count().saturating_sub(1))
    }

    pub(super) fn vertical_slot(&self, slot: usize, dir: Dir) -> Option<usize> {
        let r = self.slot_rect(slot);
        let y = r.cy() + if dir == Dir::Up { -72.0 } else { 72.0 };
        let next = self.nearest_slot(r.cx(), y);
        (self.slot_rect(next).cy() != r.cy()).then_some(next)
    }

    pub(super) fn android_geo(&self, sh: Sheet) -> Geo {
        let mut g = layout_geo(sh, self.bright, self.device_w, self.lines().shown(), true);
        for i in 0..9 {
            let (x, y) = sh.at[i];
            let small = ((y - self.slot_rect(2).cy()) / 66.0).clamp(0.0, 1.0);
            let t = sh.tiles[i].clamp(0.0, 1.0);
            let w = anim::lerp(anim::lerp(self.slot_rect(0).w, self.slot_rect(4).w, small), 36.0, t);
            let h = anim::lerp(anim::lerp(64.0, 52.0, small), 36.0, t);
            let cx = anim::lerp(x, PAD + 18.0 + self.slide.rank[i] as f32 * 40.0, t);
            let cy = anim::lerp(y, top(self.bright) + 18.0, t);
            g.tiles[i] = Rect::new(cx - w / 2.0, cy - h / 2.0, w, h);
            g.radius[i] = h * 0.47;
        }
        g
    }

    pub(super) fn header(&self, c: &mut Canvas<'_>, f: &mut Frame<'_>, g: &Geo, accent: Rgba) {
        let now = super::super::cal_popup::system_now();
        let (y, m, d) = now.date;
        let date = super::super::cal_popup::month_day((y.into(), m.into(), d.into()));
        c.text_fit(&now.time, Rect::new(PAD + 6.0, PAD, 156.0, 36.0), Font::new(24.0, 600), INK, Align::Start);
        c.text_fit(&date, Rect::new(PAD + 166.0, PAD, INNER - 172.0, 36.0), Font::new(14.0, 500), DIM, Align::End);
        let r = power(g);
        c.circle(r.cx(), r.cy(), 20.0, accent.accent_fill().fade(0.82 + 0.18 * f.hover(POWER_OPTIONS, 150, EASE)));
        c.icon("M12 2v10M6 5a9 9 0 1 0 12 0", (r.cx(), r.cy()), 18.0, 2.0, ON_ACCENT, 0.0);
    }
}

pub(super) fn edit(g: &Geo) -> Rect {
    Rect::new(g.gear.x - 96.0, g.gear.y, 40.0, 40.0)
}

pub(super) fn actions(g: &Geo) -> [(i32, Rect, &'static str); 2] {
    [(REBOOT, Rect::new(PAD, g.foot.y, 116.0, 40.0), "Restart"),
     (SHUT_DOWN, Rect::new(PAD + 124.0, g.foot.y, 132.0, 40.0), "Shut down")]
}
