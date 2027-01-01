use super::*;
use winrust_ui::widgets::button as controls;
use advanced::{Catalog,Change};
use profiles::Choice;

pub(super) const PROFILES:Id=301;
pub(super) const LOADERS:Id=302;
pub(super) const TOOLS:Id=303;
const BACK:Id=304;
const FIRST:Id=320;
const APPLY:Id=340;
const WIDTH:usize=10;
const TIMEOUT_REVIEW:Id=360;
const PRESET:Id=380;
const TOOLS_LIST:[(&str,&str,&[&str]);18]=[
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
    ("Firewall rules","",&["--administration","5"]),
    ("Credential manager","",&["--administration","6"]),
    ("System protection","",&["--system-properties","protection"]),
    ("Environment variables","",&["--system-properties","environment"]),
    ("Defender exclusions","",&["--security","10"]),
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
enum Command { Select(usize,usize,Change), Loader(Change), Move(usize), Tool(usize), Service(usize) }
fn boot_rows(c:&Catalog,index:usize,choices:[usize;3])->Vec<Row>{
    let mut rows=Vec::new();
    let Some(entry)=c.list.get(index)else{return rows};
    let mut add=|label:String,change:Change|rows.push(Row{label,command:Command::Loader(change)});
    let fields=&entry.fields;
    if !entry.id.eq_ignore_ascii_case(&c.menu.default_id){
        add("Set as default system".into(),Change::Default);
    }
    let safe=fields.get("safeboot").map_or("Off",String::as_str);
    for (key,title) in advanced::SWITCHES{
        let on=fields.get(key).is_some_and(|v|v.eq_ignore_ascii_case("yes")||v.eq_ignore_ascii_case("on"));
        if key=="safebootalternateshell"&&!fields.contains_key(key)&&!safe.eq_ignore_ascii_case("minimal"){continue}
        let next=if on||key=="safebootalternateshell"&&fields.contains_key(key){None}else{Some("Yes".to_string())};
        add(format!("{title}   ·   {}",if next.is_none(){"Reset to default"}else{"Turn on"}),Change::Option(key,next));
    }
    // One selector per setting regardless of processor count. The arrows only
    // change the candidate. Review and Apply are still separate actions.
    let cpus=std::thread::available_parallelism().map_or(1,usize::from).min(256);
    let memory=physical_memory();
    let mut sets:[Vec<(String,Option<String>)>;3]=[
        vec![("Off".into(),None)],vec![("All".into(),None)],vec![("All".into(),None)]
    ];
    for mode in ["Minimal","Network","DsRepair"]{sets[0].push((mode.into(),Some(mode.into())));}
    for n in 1..cpus{sets[1].push((n.to_string(),Some(n.to_string())));}
    for gb in 4u64..=256{
        let bytes=gb<<30;
        if bytes>=memory{break}
        sets[2].push((format!("{gb} GiB"),Some(bytes.to_string())));
    }
    for gb in [320u64,384,448,512,640,768,896,1024]{
        let bytes=gb<<30;
        if bytes<memory{sets[2].push((format!("{gb} GiB"),Some(bytes.to_string())));}
    }
    for (slot,(key,title)) in [("safeboot","Safe Boot"),("numproc","Processors"),("truncatememory","Memory limit")].into_iter().enumerate(){
        let old=fields.get(key).map(|v|if slot==2{
            advanced::number(v).map_or_else(||v.clone(),|n|format!("{} MiB",n>>20))
        }else{v.clone()}).unwrap_or_else(||sets[slot][0].0.clone());
        let options=&mut sets[slot];
        options.retain(|(_,value)|match (fields.get(key),value){
            (None,None)=>false,
            (Some(a),Some(b)) if slot==2=>advanced::number(a)!=advanced::number(b),
            (Some(a),Some(b))=>!a.eq_ignore_ascii_case(b),
            _=>true,
        });
        if options.is_empty(){continue}
        let (next,value)=&options[choices[slot]%options.len()];
        rows.insert(slot.min(rows.len()),Row{
            label:format!("{title}   ·   {old}  →  {next}"),
            command:Command::Select(slot,options.len(),Change::Option(key,value.clone())),
        });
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
    choices:[usize;3], pub tab:Id, timeout:Option<u32>, writing:bool,
    view:Option<View>,pending:Option<Receiver<Result<View,String>>>,
    page:usize,review:Option<(String,Option<Change>)>,notice:String,
}
impl Pages{
    pub fn reviewing(&self)->bool{self.review.is_some()}
    pub fn active(&self)->bool{self.pending.is_some()||self.view.is_some()}
    pub fn busy(&self)->bool{self.pending.is_some()}
    pub fn writing(&self)->bool{self.writing}
    fn work(&mut self,cx:&mut Cx,job:impl FnOnce()->Result<View,String>+Send+'static){
        let (tx,rx)=mpsc::channel();
        self.notice.clear();
        self.review=None;
        self.page=0;
        match std::thread::Builder::new().name("winrust-config".into()).spawn(move||{let _=tx.send(job());}){
            Ok(_)=>{self.pending=Some(rx);cx.wake_in(60);}
            Err(e)=>{self.writing=false;self.view=Some(View::Done(e.to_string()));},
        }
    }
    pub fn open(&mut self,id:Id,cx:&mut Cx){
        *self=Self{tab:id,..Self::default()};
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
            self.pending=None;
            if self.writing {
                self.writing=false;
                if let View::Done(message)=reply{
                    let tab=self.tab;
                    self.open(tab,cx);
                    cx.toast(message.clone(),None);
                    self.notice=message;
                    return;
                }
            }
            self.view=Some(reply);cx.focus(self.tab);cx.invalidate();
        }
    }
    fn rows(&self)->Vec<Row>{
        match &self.view{
            Some(View::Tools)=>TOOLS_LIST.iter().enumerate().map(|(i,t)|Row{label:t.0.into(),command:Command::Tool(i)}).collect(),
            Some(View::Profiles(items))=>items.iter().enumerate().filter(|(_,v)|self.review.is_none()||v.selected).map(|(i,v)|Row{
                label:format!("{}   ·   {}",if v.restoring(){"Restore"}else{"Disable"},v.label()),
                command:Command::Service(i)
            }).collect(),
            Some(View::Loaders(c,i)) if self.review.is_none()=>boot_rows(c,*i,self.choices),
            _=>vec![],
        }
    }
    pub fn draw(&self,c:&mut Canvas<'_>,f:&mut Frame<'_>,w:f32,h:f32){
        if self.busy(){c.text_fit("Working…",Rect::new(24.,75.,w-48.,40.),look::BODY,look::T1,Align::Start);return}
        let Some(view)=&self.view else{return};
        let hint=match view{
            View::Tools=>"Open a WinRust utility".to_string(),
            View::Done(msg)=>msg.clone(),
            View::Profiles(_) if self.tab==STARTUP=>"Startup applications for this account and all users.".to_string(),
            View::Profiles(_)=>"Normal restores saved changes. Diagnostic selects eligible apps and third-party services.".to_string(),
            View::Loaders(cat,i)=>{
                let l=&cat.list[*i];
                format!("{} {} {}  {}",l.title,if l.id.eq_ignore_ascii_case(&cat.current){"(current)"}else{""},if l.id.eq_ignore_ascii_case(&cat.menu.default_id){"(default)"}else{""},l.id)
            }
        };
        let help=Rect::new(20.,82.,w-40.,24.);
        f.item(369,help);f.tip(hint.clone());
        c.text_fit(&hint,help,look::BODY,look::T2,Align::Start);
        if matches!(view,View::Tools){
            let col=(w-40.)/2.;
            for (i,(title,_,_)) in TOOLS_LIST.iter().enumerate(){
                let r=Rect::new(20.+(i%2)as f32*col,116.+(i/2)as f32*38.,col-8.,34.);
                let hot=f.focusable(FIRST+i as Id,r);f.hand();
                tool_ui::row(c,r,hot.focus,hot.hover);
                c.text_fit(title,Rect::new(r.x+10.,r.y,r.w-28.,r.h),look::BODY,look::T1,Align::Start);
                c.icon(controls::NEXT_ICON,(r.x+r.w-15.,r.cy()),15.,1.9,look::T2,0.);
                tool_ui::divider(c,r.x,r.y+r.h,r.w);
            }
            button(c,f,BACK,Rect::new(20.,h-44.,78.,28.),"Close",Kind::Quiet);
            return;
        }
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
            let labels=if self.tab==STARTUP{["Restore saved","Disable eligible","Clear selection"]}else{["Normal","Diagnostic","Selective"]};
            for (i,t) in labels.iter().enumerate(){
                button(c,f,350+i as Id,Rect::new(20.+i as f32*134.,112.,128.,28.),t,Kind::Quiet);
            }
            if self.tab==STARTUP {button(c,f,259,Rect::new(w-166.,112.,146.,28.),"Task Manager",Kind::Quiet);}
            if rows.is_empty(){c.text_fit("No eligible startup items found.",Rect::new(24.,190.,w-48.,30.),look::BODY,look::T2,Align::Start);}
            if let View::Profiles(items)=view && items.iter().any(|v|v.selected){
                button(c,f,353,Rect::new(w-160.,h-44.,140.,28.),"Review selection",Kind::Accent);
            }
        }else if let View::Loaders(cat,_)=view{
            let t=self.timeout.unwrap_or(cat.menu.timeout);
            c.text_fit(&format!("Timeout  {t} s"),Rect::new(20.,111.,116.,28.),look::BODY,look::T1,Align::Start);
            for (id,x,icon,tip) in [(BOOT_MINUS,138.,controls::MINUS_ICON,"Decrease timeout"),(BOOT_PLUS,172.,controls::PLUS_ICON,"Increase timeout")] {
                controls::icon_button(c,f,id,Rect::new(x,111.,30.,28.),icon,tip,false);
            }
            for (i,v) in BOOT_CHOICES.iter().enumerate(){
                button(c,f,PRESET+i as Id,Rect::new(216.+i as f32*54.,111.,50.,28.),&format!("{v} s"),if *v==t{Kind::Accent}else{Kind::Quiet});
            }
            if t!=cat.menu.timeout{button(c,f,TIMEOUT_REVIEW,Rect::new(w-166.,111.,146.,28.),"Review timeout",Kind::Accent);}
        }
        if !rows.is_empty(){tool_ui::card(c,Rect::new(16.,150.,w-32.,306.),8.);}
        for (i,row) in rows.iter().skip(self.page*WIDTH).take(WIDTH).enumerate(){
            let mut r=Rect::new(20.,153.+i as f32*30.,w-40.,29.);
            if let Command::Select(slot,n,_)=&row.command{
                r.w-=210.;
                if *n>1{
                    let id=400+*slot as Id*2;
                    controls::icon_button(c,f,id,Rect::new(w-223.,r.y,30.,27.),controls::PREVIOUS_ICON,"Previous",false);
                    c.text_fit(&format!("{} / {}",self.choices[*slot]%*n+1,n),Rect::new(w-191.,r.y,66.,27.),look::BODY,look::T2,Align::Center);
                    controls::icon_button(c,f,id+1,Rect::new(w-123.,r.y,30.,27.),controls::NEXT_ICON,"Next",false);
                }
                button(c,f,FIRST+i as Id,Rect::new(w-89.,r.y,68.,27.),"Review",Kind::Quiet);
                f.tip(row.label.clone());
                c.text_fit(&row.label,Rect::new(r.x+10.,r.y,r.w-16.,r.h),look::BODY,look::T1,Align::Start);
                continue;
            }
            let profile=match (view,&row.command){
                (View::Profiles(items),Command::Service(index))=>items.get(*index),
                _=>None,
            };
            if self.review.is_some(){f.item(370+i as Id,r);}
            else{
                let hot=f.focusable(FIRST+i as Id,r);f.hand();
                tool_ui::row(c,r,hot.focus||profile.is_some_and(|entry|entry.selected),hot.hover);
            }
            let left=if let Some(entry)=profile{
                controls::selection_mark(c,r.x+9.,r.cy(),controls::Selection::Check(entry.selected));
                32.
            }else{10.};
            c.text_fit(&row.label,Rect::new(r.x+left,r.y,r.w-left-10.,r.h),look::BODY,look::T1,Align::Start);
            if i>0{tool_ui::divider(c,r.x+8.,r.y-1.,r.w-16.);}
            f.tip(row.label.clone());
        }
        if rows.len()>WIDTH{
            if self.page>0{button(c,f,PREV,Rect::new(24.,466.,98.,32.),"Previous",Kind::Quiet);}
            c.text_fit(&format!("{} / {}",self.page+1,rows.len().div_ceil(WIDTH)),Rect::new(128.,466.,86.,32.),look::BODY,look::T2,Align::Center);
            if (self.page+1)*WIDTH<rows.len(){button(c,f,NEXT,Rect::new(220.,466.,88.,32.),"Next",Kind::Quiet);}
        }
        f.item(389,Rect::new(318.,466.,w-342.,32.));f.tip(self.notice.clone());
        c.text_fit(&self.notice,Rect::new(318.,466.,w-342.,32.),look::BODY,look::T2,Align::Start);
        button(c,f,BACK,Rect::new(20.,h-44.,78.,28.),if self.review.is_some(){"Cancel"}else{"Close"},Kind::Quiet);
        if !self.reviewing(){button(c,f,REFRESH,Rect::new(106.,h-44.,82.,28.),"Refresh",Kind::Quiet);}
    }
    pub fn back(&mut self,cx:&mut Cx){
        if self.busy(){return}
        if self.review.take().is_none(){cx.close_window();}
        self.page=0;cx.invalidate();
    }
    pub fn click(&mut self,id:Id,cx:&mut Cx){
        if self.busy(){return}
        if id==BACK{self.back(cx);return}
        if !self.reviewing(){
            if id==REFRESH{self.open(self.tab,cx);return}
            if id==259&&self.tab==STARTUP{
                if !start_startup(){cx.toast("Could not start WinRust Task Manager.",None);}
                return
            }
            if let Some(View::Loaders(cat,_))=&self.view{
                let t=self.timeout.unwrap_or(cat.menu.timeout);
                match id{
                    BOOT_MINUS=>self.timeout=Some(t.saturating_sub(1).clamp(3,999)),
                    BOOT_PLUS=>self.timeout=Some(t.saturating_add(1).clamp(3,999)),
                    TIMEOUT_REVIEW if t!=cat.menu.timeout=>{
                        self.review=Some((format!("Boot timeout   {} s  →  {t} s",cat.menu.timeout),Some(Change::Timeout(t))));
                        cx.focus(BACK);
                    }
                    id if (PRESET..PRESET+BOOT_CHOICES.len() as Id).contains(&id)=>self.timeout=Some(BOOT_CHOICES[(id-PRESET) as usize]),
                    _=>{}
                }
            }
        }
        let rows=self.rows();
        if (400..406).contains(&id) && !self.reviewing(){
            let index=((id-400)/2) as usize;
            for row in &rows{
                if let Command::Select(slot,n,_)=&row.command && *slot==index{
                    let delta=if id%2==0{*n-1}else{1};
                    self.choices[index]=(self.choices[index]+delta)%*n;
                    cx.invalidate();return;
                }
            }
        }
        if id==PREV{self.page=self.page.saturating_sub(1);}
        if id==NEXT&&(self.page+1)*WIDTH<rows.len(){self.page+=1;}
        if self.review.is_some(){
            if id==APPLY{
                self.writing=true;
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
        }else if (FIRST..FIRST+TOOLS_LIST.len() as Id).contains(&id){
            if let Some(row)=rows.into_iter().nth(self.page*WIDTH+(id-FIRST)as usize){
                match row.command{
                    Command::Tool(i)=>if !launch(i){cx.toast("Tool is missing or could not start.",None);},
                    Command::Select(_,_,change)|Command::Loader(change)=>{self.review=Some((row.label,Some(change)));cx.focus(BACK);self.page=0;}
                    Command::Move(i)=>if let Some(View::Loaders(_,index))=&mut self.view{*index=i;self.choices=[0;3];self.page=0;},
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
    #[test]fn all_tools_are_reachable_without_a_second_page(){
        assert!(FIRST+TOOLS_LIST.len() as Id<=APPLY);
        let mut p=Pages::default();
        p.open(TOOLS,&mut Cx::default());
        assert_eq!(p.tab,TOOLS);
        assert_eq!(p.rows().len(),TOOLS_LIST.len());
        assert!(116+(TOOLS_LIST.len().div_ceil(2))*38<500);
    }
    #[test]
    fn boot_options_share_one_list_and_timeout_requires_review(){
        let id="{12345678-1234-1234-1234-123456789abc}".to_string();
        let cat=Catalog{
            current:id.clone(),
            menu:BootMenu{timeout:30,default_id:id.clone(),other_lines:vec![]},
            list:vec![advanced::Loader{id,title:"Windows".into(),fields:Default::default()}],
        };
        let mut p=Pages{view:Some(View::Loaders(cat,0)),tab:LOADERS,..Default::default()};
        let mut cx=Cx::default();
        assert!(p.rows().len()<=WIDTH);
        p.click(BOOT_PLUS,&mut cx);
        assert_eq!(p.timeout,Some(31));
        assert!(!p.reviewing()&&!p.busy());
        p.click(TIMEOUT_REVIEW,&mut cx);
        assert!(p.reviewing()&&!p.writing());
        p.back(&mut cx);
        assert!(!p.reviewing()&&!p.busy()&&p.tab==LOADERS);
    }
    #[test]fn no_apply_without_selection(){
        let mut p=Pages{view:Some(View::Profiles(vec![])),..Default::default()};
        let mut cx=Cx::default();
        p.click(353,&mut cx);
        assert!(p.review.is_none()&&!p.busy());
    }
}
