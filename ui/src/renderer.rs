//! Renderer choices run in a short-lived, normal-user copy of the shell client.
//! The desktop, bar and Explorer processes never change their DLL search paths.
mod detect;
mod gpu;
use detect::*;
use std::{path::{Path,PathBuf}, fs, process::Command, os::windows::process::CommandExt};
use winrust_common::{wide,wide_os,from_wide,proc};
use crate::{core::App, frame::{Button, Cx, Frame, Id, Mods}, gfx::{Align,Canvas,Rect},
    widgets::{button::{button,choice,Kind,Selection},look,tool},window::{Options,run}};

pub const RUNTIME:&str=r"WinRust\Graphics\dxvk-3.2.1-vkd3d-3.2";
pub const TITLE:&str="Run with renderer";
pub const ICON:&str="M3 4h18v13H3zM12 17v4M7 21h10M7 8l5 6 5-6";
const HELPER:&str="--winrust-renderer";
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Mode { Default, D9, D10, D11, D12, Vulkan, Dxvk, Proton, Auto, Reset }
use Mode::*;
impl Mode {
    pub fn label(self)->&'static str {
        match self {
            Default=>"Default",D9=>"DirectX 9",D10=>"DirectX 10",D11=>"DirectX 11",D12=>"DirectX 12",
            Vulkan=>"Vulkan (Native)",Dxvk=>"Vulkan (DXVK)",Proton=>"Vulkan (VKD3D-Proton)",
            Auto=>"Vulkan (Auto)",Reset=>"Reset renderer"
        }
    }
    fn translated(self)->bool { matches!(self,Dxvk|Proton|Auto) }
}

#[derive(Clone)]
struct Target { exe:PathBuf, args:String, cwd:PathBuf }
fn local(path:&Path)->bool {
    path.is_absolute() && path.to_str().is_some_and(|s|s.as_bytes().get(1)==Some(&b':'))
}
fn resolve(input:&str)->Option<Target> {
    let p=Path::new(input);
    if !local(p) {return None;}
    let mut target=Target{exe:p.into(), args:String::new(), cwd:PathBuf::new()};
    if p.extension()?.eq_ignore_ascii_case("lnk") {
        use windows::{core::{Interface,PCWSTR},Win32::{System::Com::{CoCreateInstance,IPersistFile,STGM,CLSCTX_INPROC_SERVER},UI::Shell::{IShellLinkW,ShellLink}}};
        // IShellLink reads metadata only. Do not run Resolve or follow a shell namespace target.
        unsafe {
            let link:IShellLinkW=CoCreateInstance(&ShellLink,None,CLSCTX_INPROC_SERVER).ok()?;
            link.cast::<IPersistFile>().ok()?.Load(PCWSTR(wide(input).as_ptr()),STGM(0)).ok()?;
            let mut buf=vec![0u16;32768];
            link.GetPath(&mut buf,std::ptr::null_mut(),0).ok()?;
            target.exe=PathBuf::from(from_wide(&buf));
            buf.fill(0);
            link.GetArguments(&mut buf).ok()?;
            target.args=from_wide(&buf);
            buf.fill(0);
            if link.GetWorkingDirectory(&mut buf).is_ok() {target.cwd=PathBuf::from(from_wide(&buf));}
        }
    }
    if !local(&target.exe) || !target.exe.extension()?.eq_ignore_ascii_case("exe") || !target.exe.is_file() {return None;}
    if !local(&target.cwd) || !target.cwd.is_dir() {target.cwd=target.exe.parent()?.to_owned();}
    Some(target)
}

fn modes(i:Info)->Vec<Mode> {
    if i.api==VK {return vec![];}
    let mut rows=vec![Default];
    let engine=i.unity||i.unreal;
    let unknown=i.api==0;
    for (flag,m) in [(DX9,D9),(DX10,D10),(DX11,D11),(DX12,D12),(VK,Vulkan)] {
        // A single imported API can run natively without a launch switch.
        // Only known engines have explicit multi-API switches.
        if i.api==flag || (engine && flag>=DX11 && (unknown || i.api&flag!=0)) { rows.push(m); }
    }
    let dx=unknown || i.api&(DX9|DX10|DX11)!=0;
    let vk=unknown || i.api&DX12!=0;
    if dx && vk {rows.push(Auto);}
    if dx {rows.push(Dxvk);}
    if vk {rows.push(Proton);}
    rows.push(Reset);
    rows
}

fn profile(exe:&Path)->(PathBuf,String) {
    let key=exe.to_string_lossy().to_lowercase();
    let id=key.bytes().fold(0xcbf29ce484222325u64,|n,b|(n^b as u64).wrapping_mul(0x100000001b3));
    (winrust_common::local_file(&format!(r"Renderers\{id:016x}.txt")),key)
}
fn saved(exe:&Path)->Option<Mode> {
    let (path,key)=profile(exe);
    let data=fs::read_to_string(path).ok()?;
    let (target,label)=data.split_once('\n')?;
    if key!=target {return None;}
    [D9,D10,D11,D12,Vulkan,Auto,Dxvk,Proton].into_iter().find(|m|m.label()==label)
}
fn save(exe:&Path,m:Mode)->std::io::Result<()> {
    let (path,key)=profile(exe);
    if matches!(m,Default|Reset) {
        return match fs::remove_file(path) {
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(()), r=>r
        };
    }
    fs::create_dir_all(path.parent().unwrap())?;
    let tmp=path.with_extension(format!("{}.tmp",std::process::id()));
    fs::write(&tmp,format!("{key}\n{}",m.label()))?;
    fs::rename(tmp,path)
}
pub fn choices(input:&str)->Vec<Mode> {
    let Some(t)=resolve(input) else{return vec![]};
    let Some(info)=inspect(&t.exe) else{return vec![]};
    let mut list=modes(info);
    if saved(&t.exe).is_none() {list.retain(|m|*m!=Reset);}
    list
}
fn helper(input:&str,action:&str)->bool {
    let Ok(me)=std::env::current_exe() else {return false};
    proc::spawn_as_user(&me,&[HELPER.into(),action.into(),input.into()]).is_ok()
}
pub fn show(input:&str,selected:Option<Mode>) {
    if !helper(input,selected.map_or("choose",Mode::label)) {warn("Could not start the renderer as the signed-in user.");}
}
pub fn launch_saved(input:&str)->bool {
    if !matches!(Path::new(input).extension().and_then(|e|e.to_str()), Some(e) if e.eq_ignore_ascii_case("exe")||e.eq_ignore_ascii_case("lnk")) || !winrust_common::local_file("Renderers").is_dir() {return false;}
    resolve(input).and_then(|t|saved(&t.exe)).is_some() && helper(input,"saved")
}
fn warn(msg:&str) {
    unsafe {windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(std::ptr::null_mut(),wide(msg).as_ptr(),wide(TITLE).as_ptr(),0x30);}
}

fn switch(info:Info,mode:Mode)->Option<&'static str> {
    match (info.unity,info.unreal,mode) {
        (true,_,D11|Dxvk)=>Some("-force-d3d11"), (true,_,D12|Proton)=>Some("-force-d3d12"),
        (true,_,Vulkan)=>Some("-force-vulkan"),
        (_,true,D11|Dxvk)=>Some("-dx11"), (_,true,D12|Proton)=>Some("-dx12"),
        (_,true,Vulkan)=>Some("-vulkan"), _=>None
    }
}
fn runtime(arch:&str,mode:Mode)->Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("ProgramFiles")?).join(RUNTIME).join(arch).join(match mode {Dxvk=>"dxvk",Proton=>"proton",_=>"auto"}))
}
fn unavailable(t:&Target,i:Info,m:Mode)->Option<&'static str> {
    if !m.translated() && m!=Vulkan {return None;}
    let sys=if i.arch=="x32" {"SysWOW64"} else {"System32"};
    if !PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join(sys).join("vulkan-1.dll").is_file() {
        return Some("Vulkan loader unavailable. Check your graphics driver.");
    }
    if gpu::version()==0 {return Some("No Vulkan device detected. Check your graphics driver.");}
    if m==Vulkan {return None;}
    if gpu::version() < ((1<<22)|(3<<12)) {return Some("Vulkan 1.3 or newer is required for translation.");}
    let dir=t.exe.parent()?;
    if ["EasyAntiCheat","BattlEye","EasyAntiCheat_EOS","start_protected_game.exe","BEClient_x64.dll"].iter().any(|n|dir.join(n).exists()) {
        return Some("Translation disabled for a protected game.");
    }
    let Some(base)=runtime(i.arch,m) else {return Some("Program Files unavailable.")};
    let mut need=vec!["dxgi.dll"];
    if m!=Proton {need.extend(["d3d9.dll","d3d10core.dll","d3d11.dll"]);}
    if m!=Dxvk {need.extend(["d3d12.dll","d3d12core.dll"]);}
    if need.iter().any(|n|!base.join(n).is_file()) {return Some("Install Graphics Compatibility for this architecture.");}
    if need.iter().any(|n|dir.join(n).exists()) {return Some("An existing local graphics library takes priority.");}
    None
}
fn start(input:&str,t:&Target,i:Info,m:Mode)->Result<(),String> {
    if m==Default {return winrust_common::launch::open_associated(input).then_some(()).ok_or("Could not open application.".into());}
    if let Some(reason)=unavailable(t,i,m) {return Err(reason.into());}
    if !m.translated() && switch(i,m).is_none() {
        return winrust_common::launch::open_associated(input).then_some(()).ok_or("Could not open application.".into());
    }
    let mut cmd=Command::new(&t.exe);
    cmd.current_dir(&t.cwd);
    if !t.args.is_empty() {cmd.raw_arg(&t.args);}
    if let Some(flag)=switch(i,m) {
        if t.args.split_whitespace().any(|s|matches!(s.trim_matches('"').to_ascii_lowercase().as_str(),"-force-d3d11"|"-force-d3d12"|"-force-vulkan"|"-dx11"|"-dx12"|"-d3d11"|"-d3d12"|"-vulkan")) {
            return Err("Shortcut already specifies a renderer. Select the EXE instead.".into());
        }
        cmd.arg(flag);
    }
    // Only this disposable, non-elevated process sets a search directory.
    // Restore the standard search order before any subsequent UI work.
    use windows_sys::Win32::System::LibraryLoader::SetDllDirectoryW;
    if m.translated() {
        let dir=runtime(i.arch,m).ok_or("Runtime missing")?;
        if unsafe {SetDllDirectoryW(wide_os(dir).as_ptr())}==0 {return Err("Could not select runtime.".into());}
    }
    let result=cmd.spawn();
    if m.translated() {unsafe {SetDllDirectoryW(std::ptr::null());}}
    result.map(|_|()).map_err(|e|e.to_string())
}

pub fn handle_args()->bool {
    let mut args=std::env::args().skip(1);
    if args.next().as_deref()!=Some(HELPER) {return false;}
    if proc::elevated() {warn("Renderer launches require a normal user session.");return true;}
    let (Some(action),Some(input))=(args.next(),args.next()) else{return true};
    let init=unsafe {windows_sys::Win32::System::Com::CoInitializeEx(std::ptr::null(),2)};
    let result=dispatch(input,&action);
    if let Err(e)=result {warn(&e);}
    if init>=0 {unsafe{windows_sys::Win32::System::Com::CoUninitialize();}}
    true
}
fn dispatch(input:String,action:&str)->Result<(),String> {
    let target=resolve(&input).ok_or("Application unavailable.")?;
    let info=inspect(&target.exe).ok_or("Unsupported executable.")?;
    let mut rows=modes(info);
    let pref=saved(&target.exe);
    if action==Reset.label() {return save(&target.exe,Reset).map_err(|e|e.to_string());}
    if action=="saved" && let Some(mode)=pref && rows.contains(&mode) {
        return start(&input,&target,info,mode);
    }
    rows.retain(|m|*m!=Reset || pref.is_some());
    if rows.is_empty() {return start(&input,&target,info,Default);}
    let selected=rows.iter().copied().find(|m|m.label()==action).or(pref.filter(|m|rows.contains(m))).unwrap_or(Default);
    let disabled=rows.iter().map(|&m|unavailable(&target,info,m)).collect();
    let size=(438.,226.+rows.len() as f32*34.);
    let dialog=Picker{input,target,info,rows,disabled,selected,always:pref==Some(selected),error:String::new()};
    run(Box::new(dialog),Options{class:"WinRustRenderer",size,icon:0,place_file:None});
    Ok(())
}

struct Picker {
    input:String, target:Target, info:Info, rows:Vec<Mode>, disabled:Vec<Option<&'static str>>, selected:Mode, always:bool, error:String,
}
impl App for Picker {
    fn title(&self)->String {TITLE.into()}
    fn popup(&self)->bool {true}
    fn caption_height(&self)->f32 {0.}
    fn min_size(&self)->(f32,f32) {(438.,226.+self.rows.len() as f32*34.)}
    fn draw(&mut self,c:&mut Canvas<'_>,f:&mut Frame<'_>) {
        let (w,h)=f.size;
        tool::popup(c,w,h);
        let name=self.target.exe.file_name().unwrap_or_default().to_string_lossy();
        c.text_fit(TITLE,Rect::new(20.,10.,w-40.,28.),look::BODY,look::T1,Align::Start);
        let hint=if self.info.api==0 {"Manual selection"} else {"Detected imports"};
        c.text_fit(&format!("{name} · {} · {hint}",self.info.arch),Rect::new(20.,38.,w-40.,25.),look::BODY,look::T2,Align::Start);
        let blocked=self.rows.iter().position(|m|*m==self.selected).and_then(|n|self.disabled[n]);
        let mut note=if self.info.api==0 {"Unknown API. Auto lets the app pick its DirectX version."}
            else {"Native options follow application support."};
        for (j,&m) in self.rows.iter().enumerate() {
            let r=Rect::new(20.,68.+j as f32*34.,w-40.,32.);
            if let Some(reason)=self.disabled[j] {
                if m==self.selected || !self.selected.translated() {note=reason;}
                c.text_fit(m.label(),r,look::BODY,look::T3,Align::Start);
                f.item(200+j as Id,r);
                f.tip(reason.to_string());
            } else {choice(c,f,Some(20+j as Id),r,m.label(),Selection::Radio(m==self.selected));}
        }
        if self.selected!=Reset {
            choice(c,f,Some(1),Rect::new(20.,h-150.,w-40.,32.),"Always use this renderer",Selection::Check(self.always));
        }
        if self.selected.translated() && blocked.is_none() {
            note="Experimental. Avoid games with anti-cheat.";
        }
        c.text_fit(note,Rect::new(20.,h-111.,w-40.,24.),look::BODY,look::T2,Align::Start);
        c.text_fit(&self.error,Rect::new(20.,h-85.,w-40.,26.),look::BODY,look::T1,Align::Start);
        button(c,f,2,Rect::new(20.,h-49.,104.,32.),"Cancel",Kind::Quiet);
        if blocked.is_none() {
            button(c,f,3,Rect::new(w-124.,h-49.,104.,32.),if self.selected==Reset {"Reset"}else{"Run"},Kind::Accent);
        }
    }
    fn click(&mut self,id:Id,b:Button,_:f32,_:f32,cx:&mut Cx) {
        if b!=Button::Left {return;}
        self.error.clear();
        match id {
            1=>self.always=!self.always,
            2=>cx.close_window(),
            3=>{
                if self.selected!=Reset && let Err(e)=start(&self.input,&self.target,self.info,self.selected) {
                    self.error=e;cx.invalidate();return;
                }
                if (self.always||self.selected==Reset) && save(&self.target.exe,self.selected).is_err() {
                    warn("Could not save the renderer preference.");
                }
                cx.close_window();
            }
            _=>if let Some(&m)=self.rows.get(id.wrapping_sub(20) as usize) {self.selected=m;},
        }
        cx.invalidate();
    }
    fn key(&mut self,vk:u32,_:Mods,cx:&mut Cx)->bool {
        if vk==27 {cx.close_window();return true;}
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_relevant_choices() {
        let list=|api|modes(Info{api,..Info::default()});
        assert_eq!(list(DX11),[Default,D11,Dxvk,Reset]);
        assert_eq!(list(DX12),[Default,D12,Proton,Reset]);
        assert!(list(VK).is_empty());
        assert_eq!(list(DX9),[Default,D9,Dxvk,Reset]);
        assert_eq!(list(DX10),[Default,D10,Dxvk,Reset]);
        assert_eq!(list(DX11|DX12),[Default,Auto,Dxvk,Proton,Reset]);
        let both=Info{api:DX11|DX12|VK,unity:true,..Info::default()};
        assert_eq!(modes(both),[Default,D11,D12,Vulkan,Auto,Dxvk,Proton,Reset]);
        assert_eq!(switch(both,Proton),Some("-force-d3d12"));
        assert_eq!(switch(both,Dxvk),Some("-force-d3d11"));
    }
    #[test]
    fn profiles_are_per_executable() {
        let a=Path::new(r"C:\test\game.exe");
        assert_eq!(profile(a),profile(Path::new(r"c:\TEST\Game.exe")));
        assert_ne!(profile(a),profile(Path::new(r"D:\test\game.exe")));
    }
}
