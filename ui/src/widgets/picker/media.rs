//! Keep only the visible page. One worker per active picker, one queued page.
use std::{collections::HashMap, os::windows::ffi::OsStrExt, path::{Path,PathBuf},
    sync::{Arc, atomic::{AtomicUsize,Ordering}, mpsc::{self,Receiver,SyncSender}}};
use crate::{frame::Frame,gfx::{Canvas,Picture,Rect,Sample}};
use windows::{core::PCWSTR, Win32::{Foundation::SIZE,System::Com::{CoInitializeEx,CoUninitialize,COINIT_MULTITHREADED},
    UI::Shell::{IShellItemImageFactory,SHCreateItemFromParsingName,SIIGBF_THUMBNAILONLY}}};
use windows_sys::Win32::Graphics::Gdi::DeleteObject;

type Pixels = (i32,i32,Vec<u32>);
type Batch = (usize,Vec<PathBuf>);
type ResultItem = (usize,PathBuf,Option<Pixels>);

fn supported(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else { return false };
    matches!(ext.to_ascii_lowercase().as_str(),
        "jpg"|"jpeg"|"jpe"|"jfif"|"png"|"gif"|"bmp"|"webp"|"heic"|"heif"|"avif"|"tif"|"tiff"|"ico"|"svg"|"dng"|
        "mp4"|"m4v"|"mkv"|"avi"|"mov"|"webm"|"wmv"|"mpg"|"mpeg"|"m2ts"|"mts"|"ts"|"3gp"|"flv"|"ogv"|"vob")
}

fn extract(path: &Path) -> Option<Pixels> {
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: COM is initialized on this worker. The factory returns an owned bitmap.
    unsafe {
        let factory = SHCreateItemFromParsingName::<_,_,IShellItemImageFactory>(PCWSTR(wide.as_ptr()),None).ok()?;
        let bmp = factory.GetImage(SIZE { cx: 256, cy: 256 }, SIIGBF_THUMBNAILONLY).ok()?;
        let data = super::pixels_of(bmp.0);
        DeleteObject(bmp.0);
        data
    }
}

struct Worker {
    requests: SyncSender<Batch>,
    results: Receiver<ResultItem>,
    generation: Arc<AtomicUsize>,
}

impl Worker {
    fn start() -> Option<Self> {
        let (requests,rx) = mpsc::sync_channel::<Batch>(1);
        let (tx,results) = mpsc::sync_channel(8);
        let generation = Arc::new(AtomicUsize::new(0));
        let current = generation.clone();
        std::thread::Builder::new().name("dialog-media".into()).spawn(move || {
            // SAFETY: balance successful initialization on this same thread.
            if unsafe { CoInitializeEx(None,COINIT_MULTITHREADED) }.is_err() { return; }
            for (id,paths) in rx {
                for path in paths {
                    if current.load(Ordering::Relaxed) != id { break; }
                    let data = extract(&path);
                    if tx.send((id,path,data)).is_err() { break; }
                }
            }
            unsafe { CoUninitialize() };
        }).ok()?;
        Some(Self { requests,results,generation })
    }
}

#[derive(Default)]
pub(super) struct Media {
    worker: Option<Worker>,
    page: Vec<PathBuf>,
    cache: HashMap<PathBuf, (Option<Pixels>,Option<Picture>)>,
    queued: bool,
}

impl Media {
    pub(super) fn update(&mut self, f: &mut Frame<'_>, paths: impl Iterator<Item=PathBuf>) {
        let page: Vec<_> = paths.filter(|p| supported(p)).collect();
        if self.page != page {
            self.cache.retain(|p,_| page.contains(p));
            self.page = page;
            self.queued = false;
            if let Some(w) = &self.worker { w.generation.fetch_add(1,Ordering::Relaxed); }
        }
        if self.worker.is_none() && !self.page.is_empty() { self.worker = Worker::start(); }
        let Some(w) = &self.worker else { return };
        let id = w.generation.load(Ordering::Relaxed);
        loop {
            match w.results.try_recv() {
                Ok((n,path,data)) if n == id => { self.cache.insert(path,(data,None)); }
                Ok(_) => (),
                Err(mpsc::TryRecvError::Disconnected) => return,
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        if self.cache.len() == self.page.len() { return; }
        if !self.queued {
            let missing = self.page.iter().filter(|p| !self.cache.contains_key(*p)).cloned().collect();
            self.queued = w.requests.try_send((id,missing)).is_ok();
        }
        f.due(f.now+50);
    }

    pub(super) fn show(&mut self, c: &mut Canvas<'_>, path: &Path, r: Rect) -> bool {
        let Some((Some((w,h,px)),pic)) = self.cache.get_mut(path) else { return false };
        if pic.as_ref().is_none_or(|p| c.picture_stale(p)) { *pic = c.pixels(px,*w,*h); }
        let Some(p) = pic else { return false };
        let k = (r.w/p.w).min(r.h/p.h);
        let (w,h) = (p.w*k,p.h*k);
        c.picture_in(p,Rect::new(r.cx()-w/2.,r.cy()-h/2.,w,h),0.,1.,Sample::Smooth);
        true
    }
}

#[test]
fn media_extensions_are_case_insensitive() {
    assert!(supported(Path::new("photo.JpG")));
    assert!(supported(Path::new("movie.MP4")));
    assert!(!supported(Path::new("movie.mp4.exe")));
}
