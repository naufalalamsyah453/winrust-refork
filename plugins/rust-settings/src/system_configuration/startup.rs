//! Mirror the Run, Run32 and StartupFolder switches used by rs-shell.
//! Never execute a registration or modify the launch command.
use super::*;
#[derive(Clone,PartialEq,Eq)]
pub(super) struct AppItem{
    pub name:String,
    pub scope:&'static str,
    approved:String,
    journal:String,
    identity:String,
    before:Option<Vec<u8>>,
    saved:Option<Vec<u8>>,
}
fn enabled(data:&[u8])->bool{
    data.len()==12&&matches!(data[0],2|6)
}
fn valid(data:&[u8])->bool{
    data.len()==12&&matches!(data[0],2|3|6|7)
}
fn add(items:&mut Vec<AppItem>,root:&str,kind:&str,name:String,identity:String){
    if name.is_empty()||identity.is_empty()||name.eq_ignore_ascii_case("SecurityHealth")||
        name.eq_ignore_ascii_case("topbar")||name.eq_ignore_ascii_case("desktop.ini"){return}
    let approved=format!(r"{root}\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\{kind}");
    let journal=format!(r"{root}\Software\WinRust\SystemConfiguration\Startup\{kind}");
    let before=reg::fixed_binary(&approved,&name,12);
    if before.is_none()&&reg::exists(&approved,Some(&name))||before.as_ref().is_some_and(|b|!valid(b)){return}
    let saved=reg::fixed_binary(&journal,&name,24);
    if let Some(bytes)=before.as_deref()&& !enabled(bytes){
        if !saved.as_ref().is_some_and(|v|enabled(&v[..12])&&&v[12..]==bytes) {return}
        if reg::get_text(&format!(r"{journal}\Identity"),&name).as_deref()!=Some(identity.as_str()){return}
    }
    items.push(AppItem{name,scope:if root=="HKLM"{"All users"}else{"Current account"},approved,journal,identity,before,saved});
}
pub(super) fn list()->Vec<AppItem>{
    let mut items=Vec::new();
    for (root,kind,sub) in [("HKCU","Run",""),("HKLM","Run",""),("HKLM","Run32",r"WOW6432Node\")]{
        let path=format!(r"{root}\Software\{sub}Microsoft\Windows\CurrentVersion\Run");
        for (name,ty,data) in reg::values(&path){
            if let Some(command)=reg::text(ty,&data){add(&mut items,root,kind,name,command);}
        }
    }
    for (root,key) in [("HKCU","APPDATA"),("HKLM","ProgramData")]{
        let Some(base)=std::env::var_os(key)else{continue};
        let path=PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs\Startup");
        for entry in std::fs::read_dir(path).into_iter().flatten().flatten(){
            if !entry.file_type().is_ok_and(|t|t.is_file()){continue}
            let Some(name)=entry.file_name().to_str().map(String::from)else{continue};
            let Ok(meta)=entry.metadata()else{continue};
            let Ok(time)=meta.modified()else{continue};
            add(&mut items,root,"StartupFolder",name,format!("{time:?}-{}",meta.len()));
        }
    }
    items
}
impl AppItem{
    pub fn restoring(&self)->bool{self.before.as_deref().is_some_and(|b|!enabled(b))}
    pub fn check(&self)->Result<(),String>{
        if list().contains(self){Ok(())}else{Err(format!("{} changed. Refresh before applying.",self.name))}
    }
    pub fn commit(&self)->Result<(),String>{
        self.check()?;
        let mut value=vec![0u8;12];
        let identity=format!(r"{}\Identity",self.journal);
        if self.restoring(){
            let old=self.saved.as_ref().ok_or("Original state unavailable.")?;
            value.copy_from_slice(&old[..12]);
        }else{
            let mut old=self.before.clone().unwrap_or_else(||{let mut v=vec![0;12];v[0]=2;v});
            value[0]=old[0]+1;
            let ticks=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()/100+116444736000000000;
            value[4..].copy_from_slice(&(ticks as u64).to_le_bytes());
            old.extend_from_slice(&value);
            if !reg::set_text(&identity,&self.name,&self.identity)||!reg::set_binary(&self.journal,&self.name,&old)
                || reg::fixed_binary(&self.journal,&self.name,24)!=Some(old){return Err("Cannot save startup item state.".into())}
        }
        if !reg::set_binary(&self.approved,&self.name,&value)||reg::fixed_binary(&self.approved,&self.name,12)!=Some(value){
            return Err(format!("Could not verify {}.",self.name))
        }
        if self.restoring(){reg::delete_value(&self.journal,&self.name);reg::delete_value(&identity,&self.name);}
        Ok(())
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn startup_approved_variants(){
        for code in 0..=9{
            let mut v=[0;12];v[0]=code;
            assert_eq!(valid(&v),matches!(code,2|3|6|7));
            assert_eq!(enabled(&v),matches!(code,2|6));
        }
        assert!(!valid(&[2]));
    }
}
