//! Reviewed edits for the selected Windows loader. No shell and no free-form BCD commands.
use super::*;
use std::collections::BTreeMap;

#[derive(Clone,Debug,PartialEq,Eq)]
pub(super) struct Loader {
    pub id:String,
    pub title:String,
    pub fields:BTreeMap<String,String>,
}

fn loaders(bytes:&[u8])->Result<Vec<Loader>,String>{
    if bytes.len()>1024*1024 { return Err("Boot catalog exceeds the review limit.".into()) }
    let mut entries=Vec::new();
    let mut fields:BTreeMap<String,String>=BTreeMap::new();
    let text=String::from_utf8_lossy(bytes);
    for line in text.lines().chain(std::iter::once("")) {
        if line.trim().is_empty(){
            if let Some(id)=fields.get("identifier").cloned(){
                let id:String=id;
                if !guid_text(&id) || entries.iter().any(|e:&Loader|e.id.eq_ignore_ascii_case(&id)){
                    return Err("Invalid or duplicate boot loader identity.".into())
                }
                let title=fields.get("description").cloned().unwrap_or_else(||id.clone());
                entries.push(Loader{id,title,fields:std::mem::take(&mut fields)});
            }
            fields.clear();
        }else if !line.starts_with(char::is_whitespace) && let Some((key,value))=line.split_once(char::is_whitespace){
            let key=key.to_ascii_lowercase();
            if fields.insert(key,value.trim().to_owned()).is_some(){return Err("Ambiguous loader property.".into())}
        }
    }
    if entries.is_empty(){return Err("No recognizable Windows boot loader. No changes made.".into())}
    Ok(entries)
}

#[derive(Clone)]
pub(super) struct Catalog {pub menu:BootMenu,pub list:Vec<Loader>,pub current:String}
pub(super) fn catalog()->Result<Catalog,String>{
    let menu=query_boot_menu()?;
    let list=loaders(&bcdedit(&["/enum","osloader","/v"])?)?;
    let current=loaders(&bcdedit(&["/enum","{current}","/v"])?)?.remove(0).id;
    let list:Vec<_>=list.into_iter().filter(|l|l.id.eq_ignore_ascii_case(&current) ||
        menu.other_lines.iter().any(|s|(s.starts_with("displayorder")||s.starts_with('{'))&&s.split_whitespace().last().is_some_and(|v|v.eq_ignore_ascii_case(&l.id)))).collect();
    Ok(Catalog{menu,list,current})
}

pub(super) const SWITCHES:[(&str,&str);5]=[
    ("bootlog","Boot log"),("basevideo","Base video"),("sos","OS boot information"),
    ("bootuxdisabled","No GUI boot"),("safebootalternateshell","Alternate shell"),
];

#[derive(Clone,Debug)]
pub(super) enum Change {
    Default, Timeout(u32), Option(&'static str,Option<String>),
}
fn allowed(key:&str,value:Option<&str>)->bool{
    match key{
        "safeboot"=>matches!(value,None|Some("Minimal"|"Network"|"DsRepair")),
        "numproc"=>value.is_none_or(|s|s.parse::<u32>().is_ok_and(|v|v>0&&v<=256)),
        "truncatememory"=>value.is_none_or(|s|s.parse::<u64>().is_ok_and(|v|((4096u64<<20)..=(1u64<<50)).contains(&v))),
        _=>SWITCHES.iter().any(|(k,_)|*k==key)&&matches!(value,None|Some("Yes"|"No")),
    }
}
pub(super) fn number(s:&str)->Option<u64>{
    if let Some(hex)=s.strip_prefix("0x"){u64::from_str_radix(hex,16).ok()}else{s.parse().ok()}
}
fn same(key:&str,a:Option<&str>,b:Option<&str>)->bool{
    match (a,b){
        (Some(a),Some(b)) if matches!(key,"numproc"|"truncatememory")=>number(a).is_some()&&number(a)==number(b),
        (Some(a),Some(b))=>a.eq_ignore_ascii_case(b),
        _=>a==b,
    }
}
fn write(id:&str,key:&str,value:Option<&str>)->Result<(),String>{
    if !guid_text(id)||!allowed(key,value){return Err("Unsupported loader setting.".into())}
    match value{
        Some(v)=>bcdedit(&["/set",id,key,v])?,
        None=>bcdedit(&["/deletevalue",id,key])?,
    };
    Ok(())
}
pub(super) fn apply_loader(before:&Catalog,index:usize,change:&Change)->Result<String,String>{
    let entry=before.list.get(index).ok_or("Select a Windows loader.")?;
    let fresh=catalog()?;
    if fresh.menu!=before.menu||fresh.list!=before.list||fresh.current!=before.current{
        return Err("Boot settings changed since review. Refresh before applying.".into())
    }
    let id=&entry.id;
    match change{
        Change::Timeout(target)=>{apply_boot_menu(&before.menu,*target)?;}
        Change::Default=>{
            if !before.menu.other_lines.iter().any(|s|s.split_whitespace().last().is_some_and(|v|v.eq_ignore_ascii_case(id)) && (s.starts_with("displayorder")||s.starts_with('{'))){
                return Err("Only entries already on the boot menu can be set as default.".into())
            }
            bcdedit(&["/default",id])?;
            if !query_boot_menu()?.default_id.eq_ignore_ascii_case(id){return Err("Default loader could not be verified. Refresh before restarting.".into())}
        }
        Change::Option(key,value)=>{
            let old=entry.fields.get(*key).map(String::as_str);
            if same(key,old,value.as_deref()){return Err("The option already has this value.".into())}
            if *key=="safebootalternateshell" && value.is_some() && !entry.fields.get("safeboot").is_some_and(|v|v.eq_ignore_ascii_case("minimal")){
                return Err("Set Minimal Safe Boot before enabling the alternate shell.".into())
            }
            if *key=="safeboot" && entry.fields.contains_key("safebootalternateshell"){
                return Err("Clear Alternate shell before changing Safe Boot.".into())
            }
            write(id,key,value.as_deref())?;
            let result=catalog().map_err(|_|"Write completed but readback failed. Check the loader before restarting.")?;
            let actual=result.list.iter().find(|e|e.id==*id).ok_or("Loader disappeared. Verify before restarting.")?;
            if !same(key,actual.fields.get(*key).map(String::as_str),value.as_deref()){
                return Err("Loader verification failed. Refresh before restarting.".into())
            }
        }
    }
    Ok("Verified. Restart when ready to use the new setting.".into())
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn only_windows_loaders_with_unique_guids(){
        let data="Windows Boot Loader\r\n-------------------\r\nidentifier {12345678-1234-1234-1234-123456789abc}\r\ndescription Windows 11\r\nsafeboot Minimal\r\n\r\n";
        let rows=loaders(data.as_bytes()).unwrap();
        assert_eq!(rows[0].title,"Windows 11");
        assert_eq!(rows[0].fields["safeboot"],"Minimal");
        assert!(loaders(data.repeat(2).as_bytes()).is_err());
        assert!(loaders(b"identifier {current}\n").is_err());
    }
    #[test] fn option_scope_and_readback(){
        assert!(allowed("safeboot",Some("Network")));
        assert!(!allowed("safeboot",Some("other")));
        assert!(!allowed("numproc",Some("0")));
        assert!(!allowed("truncatememory",Some("512")));
        assert!(!allowed("unknown",None));
        assert!(same("truncatememory",Some("0x100000000"),Some("4294967296")));
        assert!(!same("bootlog",None,Some("Yes")));
    }
}
