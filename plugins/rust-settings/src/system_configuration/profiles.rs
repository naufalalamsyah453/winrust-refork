//! A clean-boot profile is scoped to eligible third-party services.
//! Persist only changes owned by this UI. Never enable a pre-disabled service.
use super::*;
const JOURNAL:&str=r"HKLM\SOFTWARE\WinRust\SystemConfiguration\Services";

#[derive(Clone)]
pub(super) struct Choice { item:Item, pub selected:bool }
#[derive(Clone)]
enum Item { App(startup::AppItem), Service(ServiceChoice) }
#[derive(Clone)]
struct ServiceChoice {
    pub detail:ServiceDetail,
    pub company:String,
    pub original:u32,

}

fn company(path:&Path)->Option<String>{
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW,GetFileVersionInfoW,VerQueryValueW};
    let path=winrust_common::wide_os(path);
    unsafe{
        let n=GetFileVersionInfoSizeW(path.as_ptr(),std::ptr::null_mut());
        if n==0||n>4*1024*1024{return None}
        let mut data=vec![0u32;(n as usize).div_ceil(4)];
        if GetFileVersionInfoW(path.as_ptr(),0,n,data.as_mut_ptr().cast())==0{return None}
        let mut ptr=std::ptr::null_mut();
        let mut len=0;
        if VerQueryValueW(data.as_ptr().cast(),wide(r"\VarFileInfo\Translation").as_ptr(),&mut ptr,&mut len)==0||ptr.is_null()||len<4{return None}
        let lang=std::ptr::read_unaligned(ptr.cast::<u16>());
        let page=std::ptr::read_unaligned(ptr.cast::<u16>().add(1));
        let key=wide(&format!(r"\StringFileInfo\{lang:04x}{page:04x}\CompanyName"));
        if VerQueryValueW(data.as_ptr().cast(),key.as_ptr(),&mut ptr,&mut len)==0||ptr.is_null()||len==0||len>512{return None}
        let name=String::from_utf16(std::slice::from_raw_parts(ptr.cast(),len as usize)).ok()?;
        let name=name.trim_end_matches('\0').trim();
        (!name.is_empty()&&!name.to_lowercase().contains("microsoft")).then(||name.to_owned())
    }
}

fn original(d:&ServiceDetail)->Option<u32>{
    let s=&d.stamp;
    if s.start!=SERVICE_DISABLED{return Some(s.start)}
    let saved=reg::get_text(JOURNAL,&s.name)?;
    let (mode,path)=saved.split_once('|')?;
    if path!=s.binary{return None}
    mode.parse().ok().filter(|v|matches!(*v,SERVICE_AUTO_START|SERVICE_DEMAND_START))
}
pub(super) fn candidates()->Result<Vec<Choice>,String>{
    let snapshot=scan_services()?;
    if snapshot.limited{return Err("Incomplete service list. Refresh to retry.".into())}
    let mut items=apps();
    for row in snapshot.rows {
        if crate::admin_ops::critical(&row.name){continue}
        let Ok(detail)=query_selected(&row) else{continue};
        let Ok(edit)=build_edit(&detail) else{continue};
        let Some(original)=original(&detail) else{continue};
        let Some(company)=company(&edit.exe) else{continue};
        items.push(Choice{item:Item::Service(ServiceChoice{detail,original,company}),selected:false});
    }
    Ok(items)
}
pub(super) fn apps()->Vec<Choice>{
    startup::list().into_iter().map(|app|Choice{item:Item::App(app),selected:false}).collect()
}
impl Choice {
    pub fn restoring(&self)->bool{match &self.item{Item::App(a)=>a.restoring(),Item::Service(s)=>s.restoring()}}
    pub fn label(&self)->String{match &self.item{Item::App(a)=>format!("App · {} · {}",a.name,a.scope),Item::Service(s)=>format!("Service · {}",s.label())}}
    fn check(&self)->Result<(),String>{match &self.item{Item::App(a)=>a.check(),Item::Service(s)=>s.check().map(drop)}}
    fn commit(&self)->Result<(),String>{match &self.item{Item::App(a)=>a.commit(),Item::Service(s)=>s.commit()}}
}
impl ServiceChoice {
    pub fn restoring(&self)->bool{self.detail.stamp.start==SERVICE_DISABLED}
    pub fn label(&self)->String{
        format!("{}  ·  {}",self.detail.stamp.display,self.company)
    }
    fn check(&self)->Result<Handle,String>{
        let s=&self.detail.stamp;
        let (_scm,h)=open_service(&s.name,SERVICE_QUERY_CONFIG|SERVICE_QUERY_STATUS|SERVICE_CHANGE_CONFIG)?;
        let d=read_detail(&h,&s.name)?;
        if d!=self.detail||original(&d)!=Some(self.original)||company(&build_edit(&d)?.exe).as_ref()!=Some(&self.company){
            return Err(format!("{} changed. Refresh before editing.",s.name))
        }
        Ok(h)
    }
    fn commit(&self)->Result<(),String>{
        let h=self.check()?;
        let s=&self.detail.stamp;
        let target=if self.restoring(){self.original}else{SERVICE_DISABLED};
        if !self.restoring() {
            let value=format!("{}|{}",s.start,s.binary);
            if !reg::set_text(JOURNAL,&s.name,&value)||reg::get_text(JOURNAL,&s.name)!=Some(value){
                return Err(format!("Could not save the original startup type of {}.",s.name))
            }
        }
        let ok=unsafe{ChangeServiceConfigW(h.0,SERVICE_NO_CHANGE,target,SERVICE_NO_CHANGE,
            null(),null(),std::ptr::null_mut(),null(),null(),null(),null())};
        if ok==0{
            let err=last_scm_error("Service change refused");
            if !self.restoring(){reg::delete_value(JOURNAL,&s.name);}
            return Err(err)
        }
        if read_detail(&h,&s.name)?.stamp!=changed_stamp(s,target){
            return Err(format!("{} failed verification. Refresh before restarting.",s.name))
        }
        if self.restoring(){reg::delete_value(JOURNAL,&s.name);}
        Ok(())
    }
}
pub(super) fn apply(items:&[Choice])->Result<String,String>{
    if !winrust_common::proc::elevated()||items.is_empty(){return Err("Select services as administrator.".into())}
    for item in items { item.check()?; }
    for (i,item) in items.iter().enumerate(){
        if let Err(reason)=item.commit(){
            return Err(format!("{i} verified. {reason} Review saved changes in Normal startup."))
        }
    }
    Ok(format!("Verified {} startup changes. Running processes were left alone.",items.len()))
}
