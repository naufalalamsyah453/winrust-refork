use super::*;
use advanced::{Catalog,Change};
use profiles::Choice;

pub(super) const PROFILES:Id=301;
pub(super) const LOADERS:Id=302;
pub(super) const TOOLS:Id=303;
const BACK:Id=304;
const FIRST:Id=320;
const APPLY:Id=340;
const WIDTH:usize=7;
const TOOLS_LIST:[(&str,&str,&[&str]);13]=[
    ("System properties","",&["--system-properties"]),
    ("DirectX diagnostics","",&["--directx-diagnostics"]),
    ("Windows security","",&["--security"]),
    ("Registry editor",r"rs-regedit\rs-regedit.exe",&[]),
    ("Event viewer",r"rs-events\rs-events.exe",&[]),
    ("Device manager",r"rs-devices\rs-devices.exe",&[]),
    ("Disk management",r"rs-diskmgmt\rs-diskmgmt.exe",&[]),
    ("Task manager",r"rtaskmgr\rtaskmgr-win32.exe",&[]),
    ("Services","",&["--administration","0"]),
    ("Task scheduler","",&["--administration","1"]),
    ("Resource monitor","",&["--administration","2"]),
    ("Performance monitor","",&["--administration","3"]),
    ("Computer management","",&["--administration","4"]),
];

fn launch(index:usize)->bool{
    let Some(&(_,path,args))=TOOLS_LIST.get(index) else{return false};
    let Some(exe)=(if path.is_empty(){std::env::current_exe().ok()}else{winrust_common::installed(path)})else{return false};
    winrust_common::proc::spawn_as_user(&exe,&args.iter().map(|s|s.to_string()).collect::<Vec<_>>()).is_ok()
}

enum View {
    Tools, Profiles(Vec<Choice>), Loaders(Catalog,usize), Done(String)
}
struct Row {label:String,command:Command}
enum Command { Loader(Change), Move(usize), Tool(usize), Service(usize) }
fn boot_rows(c:&Catalog,index:usize)->Vec<Row>{
    let mut rows=Vec::new();
    let Some(entry)=c.list.get(index)else{return rows};
    let mut add=|label:String,change:Change|rows.push(Row{label,command:Command::Loader(change)});
    let fields=&entry.fields;
    if !entry.id.eq_ignore_ascii_case(&c.menu.default_id){
        add("Set as default system".into(),Change::Default);
    }
    let safe=fields.get("safeboot").map_or("Off",String::as_str);
    for mode in ["Off","Minimal","Network","DsRepair"]{
        if !mode.eq_ignore_ascii_case(safe){
            add(format!("Safe Boot   ·   {safe}  →  {mode}"),Change::Option("safeboot",(mode!="Off").then(||mode.into())));
        }
    }
    for (key,title) in advanced::SWITCHES{
        let on=fields.get(key).is_some_and(|v|v.eq_ignore_ascii_case("yes")||v.eq_ignore_ascii_case("on"));
        if key=="safebootalternateshell"&&!fields.contains_key(key)&&!safe.eq_ignore_ascii_case("minimal"){continue}
        let next=if on||key=="safebootalternateshell"&&fields.contains_key(key){None}else{Some("Yes".to_string())};
        add(format!("{title}   ·   {}",if next.is_none(){"Reset to default"}else{"Turn on"}),Change::Option(key,next));
    }
    let cpus=std::thread::available_parallelism().map_or(1,usize::from).min(256);
    let old=fields.get("numproc").map_or("All",String::as_str);
    if fields.contains_key("numproc"){add(format!("Processors   ·   {old}  →  All"),Change::Option("numproc",None));}
    for count in 1..cpus{
        if old!=count.to_string(){add(format!("Processors   ·   {old}  →  {count}"),Change::Option("numproc",Some(count.to_string())));}
    }
    let old=fields.get("truncatememory").and_then(|s|advanced::number(s)).map_or("All".to_owned(),|v|format!("{} MiB",v>>20));
    if fields.contains_key("truncatememory"){add(format!("Memory   ·   {old}  →  All"),Change::Option("truncatememory",None));}
    let memory=physical_memory();
    for gb in [4u64,8,12,16,24,32,48,64]{
        let bytes=gb<<30;
        if bytes<memory{add(format!("Memory limit   ·   {old}  →  {gb} GiB"),Change::Option("truncatememory",Some(bytes.to_string())));}
    }
    for (i,l) in c.list.iter().enumerate(){
        if i!=index{rows.insert(0,Row{label:format!("Inspect   ·   {}   {}",l.title,l.id),command:Command::Move(i)});}
    }
    rows
}

fn physical_memory()->u64{
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx,MEMORYSTATUSEX};
    let mut m:MEMORYSTATUSEX=unsafe{std::mem::zeroed()};
    m.dwLength=std::mem::size_of_val(&m) as u32;
    if unsafe{GlobalMemoryStatusEx(&mut m)}!=0 {m.ullTotalPhys}else{0}
}

#[derive(Default)]
pub(super) struct Pages{
    view:Option<View>,pending:Option<Receiver<Result<View,String>>>,
    page:usize,review:Option<(String,Option<Change>)>,notice:String,
}
impl Pages{
    pub fn active(&self)->bool{self.pending.is_some()||self.view.is_some()}
    pub fn busy(&self)->bool{self.pending.is_some()}
    fn work(&mut self,cx:&mut Cx,job:impl FnOnce()->Result<View,String>+Send+'static){
        let (tx,rx)=mpsc::channel();
        self.notice.clear();
        self.review=None;
        self.page=0;
        match std::thread::Builder::new().name("winrust-config".into()).spawn(move||{let _=tx.send(job());}){
            Ok(_)=>{self.pending=Some(rx);cx.wake_in(60);}
            Err(e)=>self.view=Some(View::Done(e.to_string())),
        }
    }
    pub fn open(&mut self,id:Id,cx:&mut Cx){
        *self=Self::default();
        match id{
            TOOLS=>self.view=Some(View::Tools),
            STARTUP=>self.work(cx,||Ok(View::Profiles(profiles::apps()))),
            PROFILES=>self.work(cx,||profiles::candidates().map(View::Profiles)),
            LOADERS=>self.work(cx,||{
                let c=advanced::catalog()?;
                let index=c.list.iter().position(|l|l.id.eq_ignore_ascii_case(&c.current)).ok_or("Current Windows loader not found.")?;
                Ok(View::Loaders(c,index))
            }),
            _=>{}
        }
        cx.focus(BACK);cx.invalidate();
    }
    pub fn wake(&mut self,cx:&mut Cx){
        if let Some(rx)=&self.pending{
            let reply=match rx.try_recv(){
                Ok(r)=>r.unwrap_or_else(View::Done),
                Err(TryRecvError::Empty)=>{cx.wake_in(60);return}
                Err(_)=>View::Done("Worker stopped. Refresh and check the configuration.".into()),
            };
            self.pending=None;self.view=Some(reply);cx.focus(BACK);cx.invalidate();
        }
    }
    fn rows(&self)->Vec<Row>{
        match &self.view{
            Some(View::Tools)=>TOOLS_LIST.iter().enumerate().map(|(i,t)|Row{label:t.0.into(),command:Command::Tool(i)}).collect(),
            Some(View::Profiles(items))=>items.iter().enumerate().filter(|(_,v)|self.review.is_none()||v.selected).map(|(i,v)|Row{
                label:format!("{}  {}   ·   {}",if v.selected{"[x]"}else{"[ ]"},if v.restoring(){"Restore"}else{"Disable"},v.label()),
                command:Command::Service(i)
            }).collect(),
            Some(View::Loaders(c,i)) if self.review.is_none()=>boot_rows(c,*i),
            _=>vec![],
        }
    }
    pub fn draw(&self,c:&mut Canvas<'_>,f:&mut Frame<'_>,w:f32,h:f32){
        if self.busy(){c.text_fit("Working…",Rect::new(24.,75.,w-48.,40.),look::BODY,look::T1,Align::Start);return}
        let Some(view)=&self.view else{return};
        let (title,hint)=match view{
            View::Tools=>("Tools","Open an installed WinRust utility.".into()),
            View::Done(msg)=>("System configuration",msg.clone()),
            View::Profiles(_)=>("Startup profiles","Startup apps and eligible services only. Normal restores changes saved here.".into()),
            View::Loaders(cat,i)=>{
                let l=&cat.list[*i];
                ("Boot options",format!("{} {} {}  {}",l.title,if l.id.eq_ignore_ascii_case(&cat.current){"(current)"}else{""},if l.id.eq_ignore_ascii_case(&cat.menu.default_id){"(default)"}else{""},l.id))
            }
        };
        c.text_fit(title,Rect::new(24.,50.,w-48.,32.),Font::new(21.,600),look::T1,Align::Start);
        f.item(369,Rect::new(24.,85.,w-48.,32.));f.tip(hint.clone());
        c.text_fit(&hint,Rect::new(24.,85.,w-48.,32.),look::BODY,look::T2,Align::Start);
        let rows=self.rows();
        if let Some((summary,change))=&self.review{
            c.text_fit(summary,Rect::new(24.,120.,w-48.,32.),Font::new(16.,600),look::T1,Align::Start);
            if change.is_some(){
                for (i,line) in ["This setting persists after restart. An incorrect option can prevent startup.",
                    "Have your recovery key and account password available before continuing.",
                    "For Safe Boot, sign in with a password. Return here and select Off to undo.",
                    "No restart will be performed automatically."].iter().enumerate(){
                    c.text_fit(line,Rect::new(24.,175.+i as f32*38.,w-48.,34.),look::BODY,look::T2,Align::Start);
                }
            }
            button(c,f,APPLY,Rect::new(w-194.,h-48.,170.,32.),"Apply changes",Kind::Accent);
        }else if matches!(view,View::Profiles(_)){
            for (i,t) in ["Normal · restore","Diagnostic · eligible","Selective · clear"].iter().enumerate(){
                button(c,f,350+i as Id,Rect::new(24.+i as f32*(w-48.)/3.,120.,(w-60.)/3.,32.),t,Kind::Quiet);
            }
            if rows.is_empty(){c.text_fit("No eligible startup items found.",Rect::new(24.,190.,w-48.,30.),look::BODY,look::T2,Align::Start);}
            button(c,f,353,Rect::new(w-192.,h-48.,168.,32.),"Review selection",Kind::Accent);
        }
        for (i,row) in rows.iter().skip(self.page*WIDTH).take(WIDTH).enumerate(){
            let r=Rect::new(24.,162.+i as f32*40.,w-48.,36.);
            if self.review.is_some(){c.text_fit(&row.label,r,look::BODY,look::T1,Align::Start);f.item(370+i as Id,r);}
            else{button(c,f,FIRST+i as Id,r,&row.label,Kind::Quiet);}
            f.tip(row.label.clone());
        }
        if rows.len()>WIDTH{
            if self.page>0{button(c,f,PREV,Rect::new(24.,454.,98.,32.),"Previous",Kind::Quiet);}
            c.text_fit(&format!("{} / {}",self.page+1,rows.len().div_ceil(WIDTH)),Rect::new(128.,454.,86.,32.),look::BODY,look::T2,Align::Center);
            if (self.page+1)*WIDTH<rows.len(){button(c,f,NEXT,Rect::new(220.,454.,88.,32.),"Next",Kind::Quiet);}
        }
        c.text_fit(&self.notice,Rect::new(318.,454.,w-342.,32.),look::BODY,look::T2,Align::Start);
        button(c,f,BACK,Rect::new(24.,h-48.,106.,32.),if self.review.is_some(){"Cancel"}else{"Back"},Kind::Quiet);
    }
    pub fn back(&mut self,cx:&mut Cx){
        if self.busy(){return}
        if self.review.take().is_none(){*self=Self::default();cx.focus(OVERVIEW);}
        self.page=0;cx.invalidate();
    }
    pub fn click(&mut self,id:Id,cx:&mut Cx){
        if self.busy(){return}
        if id==BACK{self.back(cx);return}
        let rows=self.rows();
        if id==PREV{self.page=self.page.saturating_sub(1);}
        if id==NEXT&&(self.page+1)*WIDTH<rows.len(){self.page+=1;}
        if self.review.is_some(){
            if id==APPLY{
                match (&self.view,self.review.take()){
                    (Some(View::Loaders(c,i)),Some((_,Some(change))))=>{
                        let (c,i)=(c.clone(),*i);
                        self.work(cx,move||advanced::apply_loader(&c,i,&change).map(View::Done));
                    }
                    (Some(View::Profiles(items)),Some((_,None)))=>{
                        let chosen:Vec<_>=items.iter().filter(|v|v.selected).cloned().collect();
                        self.work(cx,move||profiles::apply(&chosen).map(View::Done));
                    }
                    _=>{}
                }
            }
        }else if (FIRST..FIRST+WIDTH as Id).contains(&id){
            if let Some(row)=rows.into_iter().nth(self.page*WIDTH+(id-FIRST)as usize){
                match row.command{
                    Command::Tool(i)=>if !launch(i){cx.toast("Tool is missing or could not start.",None);},
                    Command::Loader(change)=>{self.review=Some((row.label,Some(change)));cx.focus(BACK);self.page=0;}
                    Command::Move(i)=>if let Some(View::Loaders(_,index))=&mut self.view{*index=i;self.page=0;},
                    Command::Service(i)=>if let Some(View::Profiles(items))=&mut self.view{items[i].selected=!items[i].selected;},
                }
            }
        }else if let Some(View::Profiles(items))=&mut self.view{
            if (350..=352).contains(&id){
                for v in items.iter_mut(){v.selected=match id{350=>v.restoring(),351=>!v.restoring(),_=>false};}
                self.page=0;
            }
            let count=items.iter().filter(|v|v.selected).count();
            self.notice=format!("{count} selected");
            if id==353&&count>0{
                self.review=Some((format!("Review {count} startup changes. Services are not stopped immediately."),None));
                self.page=0;cx.focus(BACK);
            }
        }
        cx.invalidate();
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn tools_are_installed_executables_or_settings_modes(){
        for (_,path,args) in TOOLS_LIST{
            assert!(if path.is_empty(){args.first().is_some_and(|s|s.starts_with("--"))}
                else{path.ends_with(".exe")&&!path.contains("..")&&!Path::new(path).is_absolute()});
        }
    }
    #[test]fn no_apply_without_selection(){
        let mut p=Pages{view:Some(View::Profiles(vec![])),..Default::default()};
        let mut cx=Cx::default();
        p.click(353,&mut cx);
        assert!(p.review.is_none()&&!p.busy());
    }
}
