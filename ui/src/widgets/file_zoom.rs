//! View-local file size control shared by Explorer and WinRust Dialog.
use crate::{frame::{Frame, Id}, gfx::{Canvas, Rect}, widgets::look};

#[derive(Default)]
pub struct FileZoom {
    step: i32,
    track: Option<Rect>,
}

impl FileZoom {
    pub fn scale(&self) -> f32 { 1.0 + self.step as f32 * 0.125 }

    pub fn key(&mut self, vk: u32) -> bool {
        let delta = match vk {
            0xbb | 0x6b => 1,
            0xbd | 0x6d => -1,
            0x30 | 0x60 => -self.step,
            _ => return false,
        };
        self.step = (self.step + delta).clamp(-2, 8);
        true
    }

    pub fn wheel(&mut self, dy: f32) {
        if dy != 0.0 { self.step = (self.step + dy.signum() as i32).clamp(-2, 8); }
    }

    pub fn drag(&mut self, x: f32) {
        if let Some(r) = self.track {
            self.step = (((x - r.x) / r.w).clamp(0.0, 1.0) * 10.0).round() as i32 - 2;
        }
    }

    pub fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, id: Id, r: Rect) {
        f.item(id, r);
        f.hand();
        f.tip(format!("File size {:.0}% · Ctrl + scroll / + / − · Ctrl+0", self.scale()*100.0));
        let track = Rect::new(r.x+8.0, r.cy()-1.5, r.w-16.0, 3.0);
        self.track = Some(track);
        let w = track.w * (self.step+2) as f32 / 10.0;
        c.fill(track, 1.5, look::T1.alpha(0.22));
        c.fill(Rect::new(track.x,track.y,w,3.0), 1.5, look::accent());
        c.fill(Rect::new(track.x+w-6.0,r.cy()-6.0,12.0,12.0), 6.0, look::accent());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_inputs_share_limits_and_reset() {
        let mut z = FileZoom { track: Some(Rect::new(10.,0.,100.,3.)), ..Default::default() };
        z.drag(-1.);
        z.wheel(-1.);
        assert_eq!(z.scale(), 0.75);
        for key in [0xbb,0x6b] { assert!(z.key(key)); }
        assert_eq!(z.scale(),1.);
        z.drag(200.);
        z.wheel(1.);
        assert_eq!(z.scale(),2.);
        for key in [0xbd,0x6d] { assert!(z.key(key)); }
        assert_eq!(z.scale(),1.75);
        assert!(z.key(0x30));
        assert_eq!(z.scale(),1.);
        assert!(!z.key(0x41));
    }
}
