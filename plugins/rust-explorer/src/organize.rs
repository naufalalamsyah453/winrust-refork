//! Explorer selection tools. Keep the reviewed destinations frozen until Apply.
use std::{collections::HashSet, path::{Path, PathBuf}};
use winrust_common::wide_os;
use winrust_ui::{
    anim::now_ms, core::App, frame::{Button, Cx, Frame, Id, Mods},
    gfx::{Align, Canvas, Rect, Rgba},
    widgets::{button::{button, Kind}, explorer as ex, field, field_model::TextField, look, tool},
    window::{Options, post, run},
};

struct Change {
    target: PathBuf,
    error: Option<String>,
}

fn valid(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let device = base.strip_prefix("COM").or_else(|| base.strip_prefix("LPT"));
    crate::properties::valid_name(name) && name.encode_utf16().count() <= 255
        && !matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        && !matches!(device, Some("1"|"2"|"3"|"4"|"5"|"6"|"7"|"8"|"9"|"¹"|"²"|"³"))
}

fn candidate(src: &Path, dir: bool, pattern: &str, find: &str, replace: &str, n: usize) -> Result<PathBuf, &'static str> {
    let stem = if dir { src.file_name() } else { src.file_stem() };
    let stem = stem.and_then(|s| s.to_str()).ok_or("Unsupported name")?;
    let name = if find.is_empty() { stem.to_owned() } else { stem.replace(find, replace) };
    let mut new = pattern.replace("{n}", &format!("{n:03}")).replace("{name}", &name);
    if new.is_empty() { return Err("Empty name"); }
    if !dir && let Some(ext) = src.extension() {
        new.push('.');
        new.push_str(ext.to_str().ok_or("Unsupported extension")?);
    }
    if !valid(&new) { return Err("Invalid or reserved name"); }
    Ok(src.with_file_name(new))
}

fn preview(paths: &[PathBuf], pattern: &str, find: &str, replace: &str) -> Vec<Change> {
    let mut seen = HashSet::new();
    paths.iter().enumerate().map(|(i, src)| {
        let result = std::fs::symlink_metadata(src).map_err(|_| "Source unavailable")
            .and_then(|m| candidate(src, m.is_dir(), pattern, find, replace, i+1))
            .and_then(|dst| {
                if !seen.insert(dst.to_string_lossy().to_uppercase()) { return Err("Duplicate destination"); }
                if dst != *src && dst.try_exists().unwrap_or(true) { return Err("Name already in use"); }
                Ok(dst)
            });
        match result {
            Ok(target) => Change { target, error: None },
            Err(e) => Change { target: src.clone(), error: Some(e.into()) },
        }
    }).collect()
}

fn apply(paths: &[PathBuf], plan: &mut [Change]) {
    if paths.len() != plan.len() || plan.iter().any(|r| r.error.is_some()) { return; }
    for (src, row) in paths.iter().zip(plan) {
        if src == &row.target { continue; }
        // Unlike std::fs::rename, MoveFileW also refuses collisions after preview.
        let (from, to) = (wide_os(src), wide_os(&row.target));
        if unsafe { windows_sys::Win32::Storage::FileSystem::MoveFileW(from.as_ptr(), to.as_ptr()) } == 0 {
            row.error = Some(std::io::Error::last_os_error().to_string());
        } else {
            let index = ex::folder_color(src);
            if index != 0 && ex::set_folder_color(&row.target, index) { ex::set_folder_color(src, 0); }
        }
    }
}

const PAGE: usize = 9;
struct Dialog {
    paths: Vec<PathBuf>,
    fields: [TextField; 3],
    plan: Vec<Change>,
    page: usize,
    done: bool,
    failed: bool,
}

pub fn batch(owner: isize, paths: Vec<PathBuf>) {
    if paths.len() >= 2 { open(owner, paths); }
}
pub fn color(owner: isize, path: PathBuf) {
    open(owner, vec![path]);
}
fn open(owner: isize, paths: Vec<PathBuf>) {
    if owner == 0 { return; }
    std::thread::spawn(move || {
        let mut fields = std::array::from_fn(|_| TextField::default());
        fields[0].set_text("{name}");
        let size = if paths.len() == 1 { (360., 400.) } else { (600., 430.) };
        let dialog = Dialog { paths, fields, plan: vec![], page: 0, done: false, failed: false };
        run(Box::new(dialog), Options { class: "WinRustOrganize", size, icon: 0, place_file: None });
        post(owner, crate::fm::live::MSG_RELOAD, 0, 0);
    });
}

fn label(c: &mut Canvas<'_>, text: &str, x: f32, y: f32, w: f32) {
    c.text_fit(text, Rect::new(x,y,w,28.), look::BODY, look::T1, Align::Start);
}
fn filename(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

impl App for Dialog {
    fn title(&self) -> String {
        if self.paths.len() == 1 { "Folder color".into() } else { format!("Batch rename · {} items", self.paths.len()) }
    }
    fn popup(&self) -> bool { true }
    fn caption_height(&self) -> f32 { 0. }
    fn min_size(&self) -> (f32, f32) {
        if self.paths.len() == 1 { (360.,400.) } else { (600.,430.) }
    }
    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let (w,h) = f.size;
        tool::popup(c,w,h);
        label(c,&self.title(),20.,12.,w-40.);
        button(c,f,10,Rect::new(20.,h-48.,90.,32.),if self.done {"Close"} else {"Cancel"},Kind::Quiet);
        if self.paths.len() == 1 {
            let path = &self.paths[0];
            label(c,if self.failed {"Could not save color"} else {path.to_str().unwrap_or("")},20.,42.,w-40.);
            let chosen = ex::folder_color(path);
            for (i,&(name,rgb)) in ex::FOLDER_COLORS.iter().enumerate() {
                let y = 76. + 38.*i as f32;
                c.fill(Rect::new(24.,y+6.,20.,20.),10.,Rgba::pair(rgb,rgb));
                button(c,f,20+i as Id,Rect::new(58.,y,w-78.,32.),name,if i==chosen {Kind::Accent} else {Kind::Quiet});
            }
        } else if self.plan.is_empty() {
            label(c,"Use {name} for the original name and {n} for 001, 002, …",20.,50.,w-40.);
            label(c,"File extensions stay unchanged. Find and replace is case-sensitive.",20.,78.,w-40.);
            for (i,name) in ["Name pattern","Find (optional)","Replace with"].iter().enumerate() {
                let y = 125. + i as f32 * 70.;
                label(c,name,20.,y,w-40.);
                field::field(c,f,i as Id+1,Rect::new(20.,y+29.,w-40.,34.),&mut self.fields[i],"");
            }
            button(c,f,11,Rect::new(w-135.,h-48.,115.,32.),"Preview",Kind::Accent);
        } else {
            let errors = self.plan.iter().filter(|r| r.error.is_some()).count();
            let changes = self.paths.iter().zip(&self.plan).filter(|(p,r)| **p != r.target && r.error.is_none()).count();
            let status = if self.done {"renamed"} else {"to rename"};
            label(c,&format!("{changes} {status}   ·   {errors} errors   ·   Page {} / {}",self.page+1,self.plan.len().div_ceil(PAGE)),20.,42.,w-40.);
            for (i,row) in self.plan.iter().enumerate().skip(self.page*PAGE).take(PAGE) {
                let y = 76. + (i%PAGE) as f32*29.;
                label(c,&filename(&self.paths[i]),20.,y,w/2.-40.);
                label(c,"→",w/2.-18.,y,24.);
                let target = filename(&row.target);
                label(c,row.error.as_deref().unwrap_or(&target),w/2.+10.,y,w/2.-30.);
            }
            if self.page > 0 { button(c,f,13,Rect::new(120.,h-48.,80.,32.),"Previous",Kind::Quiet); }
            if (self.page+1)*PAGE < self.plan.len() { button(c,f,14,Rect::new(208.,h-48.,70.,32.),"Next",Kind::Quiet); }
            if !self.done {
                button(c,f,12,Rect::new(w-220.,h-48.,75.,32.),"Edit",Kind::Quiet);
                if errors == 0 && changes > 0 { button(c,f,15,Rect::new(w-135.,h-48.,115.,32.),"Rename",Kind::Accent); }
            }
        }
    }
    fn click(&mut self,id:Id,b:Button,_:f32,_:f32,cx:&mut Cx) {
        if b != Button::Left { return; }
        match id {
            10 => cx.close_window(),
            11 => {
                let [pattern,find,replace] = &self.fields;
                self.plan = preview(&self.paths,&pattern.text,&find.text,&replace.text);
            }
            12 => { self.plan.clear(); self.page=0; }
            13 => self.page=self.page.saturating_sub(1),
            14 => self.page+=1,
            15 if !self.done => { apply(&self.paths,&mut self.plan); self.done=true; self.page=0; }
            20..=26 if self.paths.len()==1 => {
                self.failed = !self.paths[0].is_dir() || !ex::set_folder_color(&self.paths[0],(id-20) as usize);
                if !self.failed { cx.close_window(); }
            }
            _ => {}
        }
        cx.invalidate();
    }
    fn down(&mut self,id:Id,b:Button,x:f32,_:f32,cx:&mut Cx) {
        if b==Button::Left && (1..=3).contains(&id) {
            cx.focus(id);
            self.fields[(id-1) as usize].mouse_down(x,cx.mods.shift,now_ms());
        }
    }
    fn key(&mut self,vk:u32,mods:Mods,cx:&mut Cx)->bool {
        if vk==0x1b { cx.close_window(); return true; }
        if self.plan.is_empty() && let Some(id @ 1..=3)=cx.focus {
            let ev=field::key(&mut self.fields[(id-1) as usize],cx,vk,mods,now_ms());
            cx.invalidate();
            return ev.used();
        }
        false
    }
    fn text(&mut self,s:&str,cx:&mut Cx) {
        if self.plan.is_empty() && let Some(id @ 1..=3)=cx.focus {
            field::text(&mut self.fields[(id-1) as usize],s,now_ms());
            cx.invalidate();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn patterns_and_names() {
        let p = Path::new("cat.tar.gz");
        assert_eq!(candidate(p,false,"{n}-{name}","cat","猫",3).unwrap(),Path::new("003-猫.tar.gz"));
        assert_eq!(candidate(p,true,"{name}-{n}","","",2).unwrap(),Path::new("cat.tar.gz-002"));
        for name in ["..","NUL.txt","com1","LPT²","x/y","x.","x ","a:b"] { assert!(!valid(name)); }
    }
    #[test]
    fn collisions_before_and_after_preview() {
        use std::fs;
        let dir=std::env::temp_dir().join(format!("wr-batch-{}-{:?}",std::process::id(),now_ms()));
        fs::create_dir(&dir).unwrap();
        let paths=[dir.join("one.txt"),dir.join("two.txt")];
        for p in &paths { fs::write(p,b"source").unwrap(); }
        let mut duplicate=preview(&paths,"same","","");
        assert!(duplicate[1].error.is_some());
        apply(&paths,&mut duplicate);
        assert!(paths[0].exists());
        let mut plan=preview(&paths,"{n}","","");
        fs::write(dir.join("001.txt"),b"existing").unwrap();
        apply(&paths,&mut plan);
        assert!(plan[0].error.is_some() && paths[0].exists());
        assert_eq!(fs::read(dir.join("001.txt")).unwrap(),b"existing");
        assert!(dir.join("002.txt").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
