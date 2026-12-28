//! Frame actions for apps outside winrust-ui and for taskbar window groups.
use super::*;
use ui::{menu::{Item,MenuPanel},panel};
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

thread_local! { static DOWN: Cell<Option<(HWND,u32)>> = const { Cell::new(None) }; }

unsafe extern "system" fn mouse(code:i32,wp:WPARAM,lp:LPARAM)->LRESULT {
    if code>=0 && matches!(wp as u32, WM_RBUTTONDOWN|WM_RBUTTONUP) {
        let pt = (*(lp as *const MSLLHOOKSTRUCT)).pt;
        let coords = (pt.x as u16 as u32 | ((pt.y as u16 as u32)<<16)) as isize;
        if wp as u32 == WM_RBUTTONUP {
            if let Some((w,tid)) = DOWN.take() {
                if identity(w).0==tid && GetAncestor(WindowFromPoint(pt),GA_ROOT)==w {
                    PostMessageW(BAR.load(Relaxed) as HWND,OPEN_FRAME,w as usize,coords);
                }
                return 1;
            }
        } else {
            DOWN.set(None);
            let w = GetAncestor(WindowFromPoint(pt),GA_ROOT);
            if !w.is_null() && !own_frame(w) && GetWindowLongW(w,GWL_STYLE) as u32 & WS_SYSMENU != 0
                && GetWindowLongW(w,GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0 {
                let mut hit = 0;
                if SendMessageTimeoutW(w,WM_NCHITTEST,0,coords,SMTO_ABORTIFHUNG|SMTO_BLOCK,24,&mut hit)!=0
                    && frame_hit(hit as u32) {
                    DOWN.set(Some((w,identity(w).0)));
                    return 1;
                }
            }
        }
    }
    CallNextHookEx(null_mut(),code,wp,lp)
}

pub fn start() {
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
    let zoomed=IsZoomed(w)!=0;
    let style=GetWindowLongW(w,GWL_STYLE) as u32;
    let mut commands=Vec::new();
    let mut items=Vec::new();
    for (action,icon,label) in actions(&[w]) {
        items.push(Item::new(icon,label));
        commands.push(Ok(action));
    }
    for (cmd,label,available) in [
        (SC_RESTORE,"Restore",zoomed),
        (SC_MOVE,"Move",!zoomed),
        (SC_SIZE,"Size",!zoomed && style & WS_THICKFRAME!=0),
        (SC_MINIMIZE,"Minimize",style & WS_MINIMIZEBOX!=0),
        (SC_MAXIMIZE,"Maximize",!zoomed && style & WS_MAXIMIZEBOX!=0),
        (SC_CLOSE,"Close",true),
    ] {
        if !available {continue;}
        let mut item=Item::new(BOX_ICON,label);
        if commands.last().is_some_and(Result::is_ok) {item=item.rule();}
        if cmd==SC_CLOSE {item=item.rule().danger().keys(&["Alt","F4"]);}
        items.push(item);
        commands.push(Err(cmd));
    }
    let scale=SCALE.get().max(0.5);
    let mut menu=MenuPanel::new(items,288.0,(work.bottom-work.top) as f32/scale,a.side,move |i| {
        if identity(w)!=id {return;}
        match commands.get(i) {
            Some(Ok(action))=>run(w,*action),
            Some(Err(cmd))=>{
                if matches!(*cmd,SC_MOVE|SC_SIZE) {bring(w);}
                PostMessageW(w,WM_SYSCOMMAND,*cmd as usize,0);
            }
            None=>{}
        }
    });
    menu.at_pointer(pt,work,scale);
    panel::open(Box::new(menu),a);
}

#[test]
fn only_window_chrome_uses_the_frame_menu() {
    for h in [HTCAPTION,HTTOPLEFT,HTBOTTOMRIGHT,HTBORDER] {assert!(frame_hit(h));}
    for h in [HTCLIENT,HTCLOSE,HTMAXBUTTON,HTMENU,HTSYSMENU] {assert!(!frame_hit(h));}
}
