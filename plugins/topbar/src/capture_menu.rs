//! Frame actions for apps outside winrust-ui and for taskbar window groups.
use super::*;
use ui::{menu::Item,panel};
use winrust_ui::window_menu::{excluded,EYE,SET_PRIVACY};

pub const OPEN_FRAME: u32 = WM_APP + 128;
const CAMERA: &str = "M3 7h4l2-3h6l2 3h4v13H3zM16 13a4 4 0 1 1-8 0a4 4 0 1 1 8 0";
const VIDEO: &str = "M3 6h12v12H3zM15 10l6-3v10l-6-3";
const BOX_ICON: &str = "M4 5h16v14H4z";
#[derive(Clone,Copy)]
pub enum Action { Record, Shot, Privacy(bool) }

unsafe fn own_frame(w: HWND) -> bool {
    !GetPropW(w,wide("WinRust.ClientFrame").as_ptr()).is_null()
}

pub unsafe fn actions(wins: &[HWND]) -> Vec<(Action,&'static str,&'static str)> {
    let mut rows = Vec::new();
    let group = wins.len()>1;
    if wins.iter().any(|&w| !excluded(w as isize)) {
        rows.push((Action::Record,VIDEO,if group {"Record a window…"} else {"Record this window"}));
        rows.push((Action::Shot,CAMERA,if group {"Screenshot a window…"} else {"Screenshot this window"}));
    }
    for hide in [true,false] {
        if wins.iter().any(|&w| own_frame(w) && excluded(w as isize) != hide) {
            rows.push((Action::Privacy(hide),EYE,if hide {"Hide from capture and sharing"} else {"Allow capture and sharing"}));
        }
    }
    rows
}

unsafe fn identity(w: HWND) -> (u32,u32) {
    let mut pid = 0;
    (GetWindowThreadProcessId(w,&mut pid),pid)
}

unsafe fn run(w: HWND, action: Action) {
    if IsWindow(w)==0 { return; }
    match action {
        Action::Privacy(hide) if own_frame(w) && excluded(w as isize) != hide => {
            let bar = BAR.load(Relaxed) as HWND;
            let key = wide(if hide {"WinRust.HideTarget"} else {"WinRust.AllowTarget"});
            if SetPropW(bar,key.as_ptr(),w)!=0 {
                SendMessageTimeoutW(w,SET_PRIVACY,hide as usize,bar as isize,SMTO_ABORTIFHUNG|SMTO_BLOCK,500,null_mut());
                RemovePropW(bar,key.as_ptr());
            }
        }
        Action::Record | Action::Shot if !excluded(w as isize) => {
            if IsIconic(w)!=0 { bring(w); }
            snip::capture_window(w as isize,matches!(action,Action::Record));
        }
        _ => {}
    }
}

pub unsafe fn choose(wins: &[HWND], action: Action, anchor: panel::Anchor) {
    let targets: Vec<_> = wins.iter().copied().filter(|&w| IsWindow(w)!=0 && match action {
        Action::Privacy(hide) => own_frame(w) && excluded(w as isize)!=hide,
        _ => !excluded(w as isize),
    }).map(|w| (w,identity(w))).collect();
    if targets.is_empty() { return; }
    if wins.len()==1 { return run(targets[0].0,action); }
    let items = targets.iter().enumerate().map(|(i,&(w,_))|
        Item::new(BOX_ICON,format!("{}. {}",i+1,window_title(w)))).collect();
    menus::menu_at(items,330.0,anchor,move |i| {
        if let Some(&(w,id)) = targets.get(i) && identity(w)==id { run(w,action); }
    });
}

fn frame_hit(hit:u32) -> bool {
    matches!(hit,HTCAPTION | HTBORDER | HTLEFT..=HTBOTTOMRIGHT)
}

thread_local! { static DOWN: Cell<Option<(HWND,u32,isize)>> = const { Cell::new(None) }; }

unsafe extern "system" fn mouse(code:i32,wp:WPARAM,lp:LPARAM)->LRESULT {
    if code>=0 && matches!(wp as u32, WM_RBUTTONDOWN|WM_RBUTTONUP) {
        let pt = (*(lp as *const MSLLHOOKSTRUCT)).pt;
        let coords = (pt.x as u16 as u32 | ((pt.y as u16 as u32)<<16)) as isize;
        if wp as u32 == WM_RBUTTONUP {
            if let Some((w,tid,down)) = DOWN.take() {
                if identity(w).0==tid && GetAncestor(WindowFromPoint(pt),GA_ROOT)==w {
                    PostMessageW(BAR.load(Relaxed) as HWND,OPEN_FRAME,w as usize,down);
                }
                return 1;
            }
        } else {
            DOWN.set(None);
            let w = GetAncestor(WindowFromPoint(pt),GA_ROOT);
            if !w.is_null() && GetAsyncKeyState(VK_SHIFT as i32)>=0 && !own_frame(w) && GetWindowLongW(w,GWL_STYLE) as u32 & WS_SYSMENU != 0
                && GetWindowLongW(w,GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0 {
                let mut hit = 0;
                if SendMessageTimeoutW(w,WM_NCHITTEST,0,coords,SMTO_ABORTIFHUNG|SMTO_BLOCK,24,&mut hit)!=0
                    && (frame_hit(hit as u32) || (hit as u32==HTCLIENT && firefox_toolbar(w,pt))) {
                    DOWN.set(Some((w,identity(w).0,coords)));
                    return 1;
                }
            }
        }
    }
    CallNextHookEx(null_mut(),code,wp,lp)
}

// UI Automation can block in a browser provider. Keep the COM object on one
// worker and leave the click to Firefox on timeout or an ambiguous result.
type Probe = (i32,i32,u32,std::sync::mpsc::SyncSender<bool>);
static PROBE: std::sync::OnceLock<std::sync::mpsc::SyncSender<Probe>> = std::sync::OnceLock::new();

unsafe fn firefox_toolbar(w: HWND, pt: POINT) -> bool {
    let mut class = [0u16;64];
    let n = GetClassNameW(w,class.as_mut_ptr(),64) as usize;
    if !class[..n].iter().copied().eq("MozillaWindowClass".encode_utf16()) {return false;}
    let Some(probe)=PROBE.get() else {return false;};
    let (tx,rx)=std::sync::mpsc::sync_channel(1);
    if probe.try_send((pt.x,pt.y,identity(w).1,tx)).is_err() {return false;}
    rx.recv_timeout(std::time::Duration::from_millis(42)).unwrap_or(false)
}

fn browser_probe(rx:std::sync::mpsc::Receiver<Probe>) {
    use windows::Win32::{System::Com::{CoInitializeEx,CoUninitialize,COINIT_MULTITHREADED,CoCreateInstance,CLSCTX_INPROC_SERVER},
        UI::Accessibility::{CUIAutomation,IUIAutomation}};
    unsafe {
        if CoInitializeEx(None,COINIT_MULTITHREADED).is_err() {return;}
        if let Ok(automation) = CoCreateInstance::<_,IUIAutomation>(&CUIAutomation,None,CLSCTX_INPROC_SERVER) {
            for (x,y,pid,reply) in rx {
                let answer = (|| -> Option<bool> {
                    let mut el=automation.ElementFromPoint(windows::Win32::Foundation::POINT{x,y}).ok()?;
                    let walker=automation.ControlViewWalker().ok()?;
                    for _ in 0..5 {
                        if el.CurrentProcessId().ok()? as u32 != pid {return Some(false);}
                        let kind=el.CurrentControlType().ok()?.0;
                        let id=el.CurrentAutomationId().ok()?.to_string();
                        if let Some(decision)=toolbar_role(kind,&id) {return Some(decision);}
                        el=walker.GetParentElement(&el).ok()?;
                    }
                    None
                })();
                let _=reply.send(answer.unwrap_or(false));
            }
        }
        CoUninitialize();
    }
}

// Only walk through neutral layout containers. Never cross a text field,
// document, tab, link, bookmark, button or other actionable descendant.
fn toolbar_role(kind:i32, id:&str)->Option<bool> {
    const TOOLBAR:i32=50021;
    if matches!(kind,50025|50026|50033|TOOLBAR) {
        if matches!(id,"nav-bar"|"nav-bar-customization-target") {return Some(true);}
        if id.starts_with("urlbar") || id.starts_with("searchbar") {return Some(false);}
        if kind==TOOLBAR {return Some(id.is_empty());}
        return None;
    }
    Some(false)
}

#[test]
fn firefox_only_claims_toolbar_space() {
    assert_eq!(toolbar_role(50021,"nav-bar"),Some(true));
    assert_eq!(toolbar_role(50026,""),None);
    for role in [50000,50003,50004,50005,50019,50020,50030] {
        assert_eq!(toolbar_role(role,""),Some(false));
    }
    assert_eq!(toolbar_role(50033,"urlbar"),Some(false));
    assert_eq!(toolbar_role(50021,"PersonalToolbar"),Some(false));
}

pub fn start() {
    let (tx,rx)=std::sync::mpsc::sync_channel(1);
    if PROBE.set(tx).is_ok() {
        let _=thread::Builder::new().name("firefox-toolbar".into()).spawn(move ||browser_probe(rx));
    }
    // A dedicated message loop keeps the bounded hit test off the keyboard and taskbar threads.
    let _ = thread::Builder::new().name("frame-menu".into()).spawn(|| unsafe {
        let hook = SetWindowsHookExW(WH_MOUSE_LL,Some(mouse),GetModuleHandleW(null()),0);
        if hook.is_null() { return; }
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg,null_mut(),0,0)>0 { DispatchMessageW(&msg); }
        UnhookWindowsHookEx(hook);
    });
}

pub unsafe fn open(w: HWND, coords:isize) {
    if IsWindow(w)==0 || own_frame(w) { return; }
    let id = identity(w);
    let pt = POINT{x:coords as i16 as i32,y:(coords>>16) as i16 as i32};
    let mut info: MONITORINFO = zeroed();
    info.cbSize=size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(MonitorFromPoint(pt,MONITOR_DEFAULTTONEAREST),&mut info)==0 { return; }
    let (m,work)=(info.rcMonitor,info.rcWork);
    let a=panel::Anchor{side:i18n::style::side(),button:(pt.x,pt.y,pt.x+1,pt.y+1),bar:(work.left,work.bottom,work.right,m.bottom),screen:(m.right-m.left,m.bottom-m.top),origin:(m.left,m.top)};
    let mut items = winrust_ui::window_menu::items(excluded(w as isize),IsZoomed(w)!=0);
    let style = GetWindowLongW(w,GWL_STYLE) as u32;
    for item in &mut items {
        if let Some(value) = item.value {
            item.disabled |= match value as u32 {
                SC_MINIMIZE => style & WS_MINIMIZEBOX == 0,
                SC_MAXIMIZE => style & WS_MAXIMIZEBOX == 0,
                _ => value == winrust_ui::window_menu::PRIVACY,
            };
        }
    }
    let menu = FrameMenu { items, pt, work, rows: Vec::new(), at: (pt.x,pt.y), origin: (0.0,0.0),
        pick: std::rc::Rc::new(move |value| {
            if identity(w)!=id {return;}
            match value {
                winrust_ui::window_menu::RECORD => run(w,Action::Record),
                winrust_ui::window_menu::SHOT => run(w,Action::Shot),
                cmd if [SC_MINIMIZE,SC_MAXIMIZE,SC_RESTORE,SC_CLOSE].contains(&(cmd as u32)) => {
                    PostMessageW(w,WM_SYSCOMMAND,cmd,0);
                }
                _ => {}
            }
        }),
    };
    panel::open(Box::new(menu),a);
}

#[test]
fn only_window_chrome_uses_the_frame_menu() {
    for h in [HTCAPTION,HTTOPLEFT,HTBOTTOMRIGHT,HTBORDER] {assert!(frame_hit(h));}
    for h in [HTCLIENT,HTCLOSE,HTMAXBUTTON,HTMENU,HTSYSMENU] {assert!(!frame_hit(h));}
}

use ui::gfx::{Canvas,Gfx,Rect,Rgba};
use winrust_ui::widgets::{look,overlay::{self,MenuItem,PAD,ROW,SEP}};

struct FrameMenu {
    items: Vec<MenuItem>,
    rows: Vec<Rect>,
    pt: POINT,
    work: RECT,
    at: (i32,i32),
    origin: (f32,f32),
    pick: std::rc::Rc<dyn Fn(usize)>,
}

fn axis(click:i32, lo:i32, hi:i32, length:i32) -> i32 {
    let start = if click+length<=hi {click} else {click-length};
    start.min(hi-length).max(lo)
}

impl panel::Content for FrameMenu {
    fn id(&self)->panel::Id {panel::Id::Menu}
    fn look(&self)->panel::Look {
        let mut menu = panel::Look::dense(12.0,panel::Shadow {dy:18.0,blur:48.0,color:Rgba::css(0,0,0,0.55)});
        menu.tint = look::MENU_SOLID;
        menu.blur = 0.0;
        menu
    }
    fn entry(&self)->panel::Entry {
        panel::Entry {
            from:panel::Pose {opacity:0.0,dx:0.0,dy:0.0,k:0.97,clip:None},
            dur:overlay::MENU_MS,ease:ui::anim::SPRING,
            origin:panel::Origin::Px(self.origin.0,self.origin.1),
        }
    }
    fn place(&self)->panel::Place {
        panel::Place {along:panel::Along::Abs(self.at.0,self.at.1),gap:0.0}
    }
    fn size(&mut self,g:&mut Gfx)->(f32,f32) {
        let scale = g.scale();
        let width = self.items.iter().filter(|i|!i.sep)
            .map(|i| g.measure(&i.text,look::BODY)+2.0*(PAD+10.0))
            .fold(232.0,f32::max).ceil();
        let height = overlay::level_height(&self.items);
        let mut y = PAD;
        self.rows = self.items.iter().map(|i|{
            let h = if i.sep {SEP} else {ROW};
            let row = Rect::new(PAD,y,width-2.0*PAD,h);
            y+=h;
            row
        }).collect();
        let x = axis(self.pt.x,self.work.left,self.work.right,(width*scale).round() as i32);
        let y = axis(self.pt.y,self.work.top,self.work.bottom,(height*scale).round() as i32);
        self.at=(x,y);
        self.origin=((self.pt.x-x) as f32/scale,(self.pt.y-y) as f32/scale);
        (width,height)
    }
    fn draw(&mut self,c:&mut Canvas<'_>,f:&mut panel::Frame<'_>) {
        for (i,(item,&row)) in self.items.iter().zip(&self.rows).enumerate() {
            let hot = if item.sep || item.disabled {0.0} else {f.hover(i as i32,140,ui::anim::SPRING)};
            overlay::paint_menu_row(c,row,item,false,hot);
        }
    }
    fn hit(&self,x:f32,y:f32)->Option<i32> {
        self.rows.iter().enumerate().find(|(i,r)| !self.items[*i].sep && r.contains(x,y)).map(|(i,_)|i as i32)
    }
    fn tip(&self,id:i32)->Option<(String,Rect)> {
        let i=id as usize;
        (self.items.get(i)?.value==Some(winrust_ui::window_menu::PRIVACY))
            .then(||("Only the app that owns this window can hide it from capture.".into(),self.rows[i]))
    }
    fn click(&mut self,id:i32,b:panel::Button,cx:&mut panel::Cx) {
        if b==panel::Button::Middle {return;}
        let Some(value)=self.items.get(id as usize).filter(|i|!i.disabled).and_then(|i|i.value) else {return};
        let pick=self.pick.clone();
        cx.close_then(move || pick(value));
    }
    fn nav(&self,from:Option<i32>,dir:panel::Dir)->Option<i32> {
        use panel::Dir::*;
        let live:Vec<_>=self.items.iter().enumerate().filter(|(_,i)|!i.sep && !i.disabled).map(|(i,_)|i as i32).collect();
        let pos=from.and_then(|id|live.iter().position(|i|*i==id));
        match (dir,pos) {
            (First,_)|(Down|Right,None)=>live.first().copied(),
            (Last,_)|(Up|Left,None)=>live.last().copied(),
            (Up|Left,Some(i))=>live.get(i.saturating_sub(1)).copied(),
            (Down|Right,Some(i))=>live.get(i+1).copied().or(from),
        }
    }
}

#[test]
fn frame_menu_opens_from_click_even_on_a_left_monitor() {
    assert_eq!(axis(28,0,1920,410),28);
    assert_eq!(axis(1900,0,1920,410),1490);
    assert_eq!(axis(-10,-1920,0,410),-420);
    assert_eq!(axis(300,0,500,410),0);
}
