//! Independent Windows Security client. Uses built-in providers, never SecHealthUI.
use winrust_ui::widgets::tool as tool_ui;
use crate::admin_ops::{self as ops, Entry, Snapshot};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use winrust_ui::{
    core::App,frame::{Button,Cx,Frame,Id,Mods},gfx::{Align,Canvas,Font,Rect},
    widgets::{look,button::{button,Kind},picker::{Picker,Choice,Mode}},
    window::{Options,run as run_window,quit,post},
};
const READY:u32=0x8001;
const PAGE:usize=8;
const EXCLUSIONS:usize=10;
const REMOVE:usize=11;
const TABS:[(&str,&str);11]=[
    ("Overview","Check your antivirus, real-time protection and network firewalls."),
    ("Virus & threat protection","Scan your PC and check when Microsoft Defender last updated."),
    ("Protection history","Review recent detections. A past detection does not mean the threat is still active."),
    ("Account protection","Check your sign-in identity, administrator access and account protections."),
    ("Firewall & network","Check each network profile. Manage individual rules in Firewall settings."),
    ("App & browser control","Review app reputation checks and exploit protection on this PC."),
    ("Device security","Check hardware security, memory isolation and drive encryption."),
    ("Device health","Check storage space, battery and Windows services."),
    ("Family options","Review local accounts. Manage family permissions with your Microsoft account."),
    ("Ransomware protection","Check how Defender protects folders from unauthorized changes."),
    ("Exclusions","Review exclusions reported by Microsoft Defender. Select an entry to restore scanning."),
];
const SOURCES:[&str;11]=[
r#"try {Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntiVirusProduct | ForEach-Object {row 'Antivirus provider' $_.displayName 'Registered with Windows' ''}}catch{row 'Antivirus providers' 'Unavailable' 'Windows Security Center' ''}
try {$d=Get-MpComputerStatus;row 'Microsoft Defender' $d.AMRunningMode 'Antivirus mode' '';flag 'Real-time protection' $d.RealTimeProtectionEnabled;flag 'Definitions out of date' $d.DefenderSignaturesOutOfDate;row 'Active threats' (@(Get-MpThreat | Where-Object IsActive).Count) 'Reported by Defender' ''}catch{row 'Defender status' 'Unavailable' 'Check service or policy' ''}
try {Get-NetFirewallProfile -PolicyStore ActiveStore | ForEach-Object {flag ($_.Name+' firewall') ($_.Enabled -eq 'True')}}catch{row 'Firewall' 'Unavailable' '' ''}"#,
r#"$d=Get-MpComputerStatus;flag 'Antivirus' $d.AntivirusEnabled;flag 'Real-time protection' $d.RealTimeProtectionEnabled;flag 'Tamper protection' $d.IsTamperProtected;row 'Security intelligence' $d.AntivirusSignatureVersion $d.AntivirusSignatureLastUpdated '';row 'Last quick scan' $d.QuickScanEndTime '' '';row 'Last full scan' $d.FullScanEndTime '' '';flag 'Behavior monitoring' $d.BehaviorMonitorEnabled;flag 'Network inspection' $d.NISEnabled;row 'Engine version' $d.AMEngineVersion '' '';row 'Defender platform' $d.AMProductVersion '' '';flag 'Restart needed' $d.RebootRequired"#,
r#"$known=@{};Get-MpThreat | ForEach-Object {$known[[string]$_.ThreatID]=$_.ThreatName;if($_.IsActive){row 'Active threat' $_.ThreatName 'Attention required' ''}};Get-MpThreatDetection | Sort-Object InitialDetectionTime -Descending | Select-Object -First 200 | ForEach-Object {$name=$known[[string]$_.ThreatID];if(!$name){$name='Threat '+$_.ThreatID};$state=if($_.ThreatStatusID -eq 3){'Quarantined'}elseif($_.ThreatStatusID -eq 4){'Removed'}elseif($_.ActionSuccess){'Action succeeded'}else{'Review needed'};row $name $_.InitialDetectionTime $state '';foreach($resource in $_.Resources){row 'Affected item' $resource '' ''}}"#,
r#"$who=[Security.Principal.WindowsIdentity]::GetCurrent();row 'Current session' $who.Name 'Windows account' '';flag 'Elevated access' ([Security.Principal.WindowsPrincipal]::new($who).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator));flag 'User Account Control' ((Get-ItemProperty 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Policies\System').EnableLUA -eq 1);try {Get-LocalUser | Where-Object SID -eq $who.User | ForEach-Object {row 'Account type' $_.PrincipalSource '' '';flag 'Password required' $_.PasswordRequired;row 'Last sign-in' $_.LastLogon '' ''}}catch{row 'Local account details' 'Unavailable' '' ''}"#,
r#"Get-NetFirewallProfile -PolicyStore ActiveStore | ForEach-Object {flag ($_.Name+' firewall') ($_.Enabled -eq 'True');row ($_.Name+' defaults') ('Inbound: '+$_.DefaultInboundAction) ('Outbound: '+$_.DefaultOutboundAction) ''};Get-NetConnectionProfile | ForEach-Object {row 'Connected network' $_.Name $_.NetworkCategory ''}"#,
r#"$s=Get-ItemProperty 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Explorer' -Name SmartScreenEnabled -ErrorAction SilentlyContinue;row 'SmartScreen setting' $s.SmartScreenEnabled 'Local preference' '';try {$p=Get-MpPreference;row 'Unwanted apps' (mode $p.PUAProtection) 'Defender' '';row 'Network protection' (mode $p.EnableNetworkProtection) 'Defender' ''}catch{row 'Defender settings' 'Unavailable' '' ''};try {$m=Get-ProcessMitigation -System;row 'Data execution prevention' $m.DEP.Enable 'System default' '';row 'Control flow guard' $m.CFG.Enable 'System default' ''}catch{row 'Exploit protection' 'Unavailable' '' ''}"#,
r#"try {$t=Get-Tpm;flag 'Security processor present' $t.TpmPresent;flag 'TPM ready' $t.TpmReady}catch{row 'Security processor' 'Unavailable' 'TPM' ''};try {flag 'Secure Boot' (Confirm-SecureBootUEFI)}catch{row 'Secure Boot' 'Unavailable' 'Check permissions or UEFI' ''};try {$g=Get-CimInstance -Namespace root/Microsoft/Windows/DeviceGuard -ClassName Win32_DeviceGuard;flag 'Memory integrity' ($g.SecurityServicesRunning -contains 2);flag 'Virtualization security' ($g.VirtualizationBasedSecurityStatus -eq 2)}catch{row 'Core isolation' 'Unavailable' '' ''};try {Get-BitLockerVolume | ForEach-Object {row ('BitLocker '+$_.MountPoint) $_.ProtectionStatus $_.VolumeStatus ''}}catch{row 'Drive encryption' 'Unavailable' 'May require administrator' ''}"#,
r#"Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3' | ForEach-Object {row $_.DeviceID ('{0:N1} GB free' -f ($_.FreeSpace/1GB)) ('{0:N1} GB total' -f ($_.Size/1GB)) ''};Get-CimInstance Win32_Battery | ForEach-Object {row 'Battery' ($_.EstimatedChargeRemaining.ToString()+'%') $_.Status ''};Get-Service WinDefend,wscsvc,SecurityHealthService,wuauserv,W32Time -ErrorAction SilentlyContinue | ForEach-Object {row $_.DisplayName $_.Status $_.StartType ''};$app=Get-AppxPackage '*SecHealthUI*' -ErrorAction SilentlyContinue;if($app){row 'Windows Security app' $app.Status $app.Version ''}else{row 'Windows Security app' 'Not found for this user' '' ''}"#,
r#"Get-LocalUser | ForEach-Object {$state=if($_.Enabled){'Enabled'}else{'Disabled'};row $_.Name $state $_.PrincipalSource ''}"#,
r#"$p=Get-MpPreference;row 'Controlled folder access' (mode $p.EnableControlledFolderAccess) 'Microsoft Defender' '';foreach($dir in $p.ControlledFolderAccessProtectedFolders){row 'Extra protected folder' $dir '' ''};foreach($app in $p.ControlledFolderAccessAllowedApplications){row 'Allowed app' $app '' ''}"#,
r#"$p=Get-MpPreference;foreach($kind in 'Path','Extension','Process','IpAddress'){
    $field='Exclusion'+$kind
    foreach($value in $p.$field){
        if([string]::IsNullOrWhiteSpace($value)){continue}
        if($value -match '[\x00-\x1f\u202a-\u202e\u2066-\u2069]'){throw 'Invalid exclusion'}
        row $kind $value 'Review' ($kind+'|'+$value)
    }
}"#
];
const PRELUDE:&str=r#"function flag($name,$v){$label=if($null -eq $v){'Unknown'}elseif($v){'Yes'}else{'No'};row $name $label '' ''};function mode($v){if($null -eq $v){return 'Unknown'};switch([int]$v){0{'Off'}1{'On'}2{'Audit only'}default{[string]$v}}};"#;
fn query(tab:usize)->Snapshot{
    if tab==EXCLUSIONS && !winrust_common::proc::elevated(){return Err("Run as administrator to review Defender exclusions.".into())}
    let bytes=ops::powershell(&format!("{PRELUDE}{}",SOURCES[tab]),"")?;
    ops::parse(&bytes)
}
const ACTIONS:[(&str,&str,&str);12]=[
    ("Quick scan","Scan common places where threats hide.","Start-MpScan -ScanType QuickScan"),
    ("Full scan","Scan the entire PC. This may take several hours.","Start-MpScan -ScanType FullScan"),
    ("Scan folder","Review the selected folder before scanning.","Start-MpScan -ScanType CustomScan -ScanPath $env:WR_KEY"),
    ("Update","Download the latest security intelligence.","Update-MpSignature"),
    ("Enable protection","Ask Defender to turn on real-time protection.","Set-MpPreference -DisableRealtimeMonitoring $false; if(!(Get-MpComputerStatus).RealTimeProtectionEnabled){throw 'Not applied'}"),
    ("Enable firewalls","Turn on the Domain, Private and Public firewalls.","Set-NetFirewallProfile -Profile Domain,Private,Public -Enabled True; if(@(Get-NetFirewallProfile -PolicyStore ActiveStore | Where-Object Enabled -ne 'True').Count){throw 'Not applied'}"),
    ("Protect folders","Block untrusted apps from changing protected folders. Some apps may stop saving files.","Set-MpPreference -EnableControlledFolderAccess Enabled; if([int](Get-MpPreference).EnableControlledFolderAccess -ne 1){throw 'Not applied'}"),
    ("Block unwanted apps","Enable blocking of potentially unwanted apps.","Set-MpPreference -PUAProtection Enabled; if([int](Get-MpPreference).PUAProtection -ne 1){throw 'Not applied'}"),
    ("Remove threats","Ask Defender to remove all active threats. This may delete files.","Remove-MpThreat"),
    ("Scan file","Scan this file with Microsoft Defender.","Start-MpScan -ScanType CustomScan -ScanPath $env:WR_KEY"),
    ("Restart & scan","Save your work first. Microsoft Defender Offline will restart this PC.",r#"$b=Get-BitLockerVolume -MountPoint $env:SystemDrive; if(!$b -or [int]$b.ProtectionStatus -ne 0){throw 'Check drive protection'}; $d=Get-MpComputerStatus;if(!$d.AntivirusEnabled -or $d.AMRunningMode -ne 'Normal'){throw 'Defender is not active'};Start-MpWDOScan"#),
    ("Remove exclusion","Restore Defender scanning for the selected entry?",r#"
        $pair=$env:WR_KEY.Split([char]'|',2)
        if($pair.Count -ne 2 -or $pair[0] -notin 'Path','Extension','Process','IpAddress' -or [string]::IsNullOrWhiteSpace($pair[1])){throw 'Invalid selection'}
        $field='Exclusion'+$pair[0]
        $value=$pair[1]
        if(@((Get-MpPreference).$field | Where-Object {$_ -ceq $value}).Count -ne 1){throw 'Selection changed'}
        $params=@{}; $params[$field]=@($value)
        Remove-MpPreference @params -ErrorAction Stop
        if((Get-MpPreference).$field -contains $value){throw 'Policy retained exclusion'}
    "#),
];
fn review_key(row:&Entry)->Option<String>{
    let (kind,value)=row[3].split_once('|')?;
    (matches!(kind,"Path"|"Extension"|"Process"|"IpAddress") && kind==row[0] && value==row[1]
        && !value.trim().is_empty() && !value.chars().any(char::is_control)).then(||row[3].clone())
}
fn actions(tab:usize)->&'static [usize]{match tab{0=>&[0,3,4],1=>&[0,1,9,2,10],2=>&[8],4=>&[5],5=>&[7],9=>&[6],_=>&[]}}
struct Security{
    tab:usize,page:usize,rows:Vec<Entry>,status:String,rx:Option<Receiver<Snapshot>>,
    confirm:Option<usize>,picker:Option<Picker>,folder:String,
}
impl Security{
    fn load(&mut self,action:Option<usize>,cx:&mut Cx){
        if self.rx.is_some(){return}
        let tab=self.tab;
        if action==Some(REMOVE) && (tab!=EXCLUSIONS || !winrust_common::proc::elevated() || !self.rows.iter().any(|r|review_key(r).as_ref()==Some(&self.folder))){return}
        let folder=if matches!(action,Some(2|9|REMOVE)){self.folder.clone()}else{String::new()};
        self.confirm=None;self.rows.clear();self.page=0;
        self.status=action.map_or_else(||"Checking this PC…".into(),|i|format!("{} in progress…",ACTIONS[i].0));
        let (tx,rx)=mpsc::channel();self.rx=Some(rx);
        let hwnd=cx.hwnd();
        std::thread::spawn(move||{
            let result:Snapshot=(||{
                if let Some(i)=action {
                    ops::security_action(ACTIONS[i].2,&folder).map_err(|e| if i==10 {"Offline scan could not start. Check administrator rights, drive encryption, Defender and Windows Recovery.".to_string()}else{e})?;
                }
                query(tab)
            })();
            let _=tx.send(result);post(hwnd,READY,0,0);
        });
        cx.invalidate();
    }
    fn pick(&mut self,choice:Choice,cx:&mut Cx){
        self.picker=None;
        match choice{
            Choice::Folder(path)=>{self.folder=path.to_string_lossy().into_owned();self.confirm=Some(2);}
            Choice::Open(mut paths) if paths.len()==1=>{self.folder=paths.remove(0).to_string_lossy().into_owned();self.confirm=Some(9);}
            _=>{}
        }
        cx.invalidate();
    }
    fn start_tool(&mut self,admin:bool,args:&str){
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let Ok(exe)=std::env::current_exe() else{return};
        let wide=winrust_common::wide;
        let result=unsafe{ShellExecuteW(std::ptr::null_mut(),wide(if admin{"runas"}else{"open"}).as_ptr(),
            winrust_common::wide_os(&exe).as_ptr(),wide(args).as_ptr(),std::ptr::null(),SW_SHOWNORMAL)};
        if result as isize<=32{self.status="Request cancelled or blocked by Windows.".into();}
    }
}
impl App for Security{
    fn title(&self)->String{"WinRust Security".into()}
    fn min_size(&self)->(f32,f32){(950.0,606.0)}
    fn caption_height(&self)->f32{38.0}
    fn start(&mut self,hwnd:isize){post(hwnd,READY+1,0,0);}
    fn draw(&mut self,c:&mut Canvas<'_>,f:&mut Frame<'_>){
        let(w,h)=f.size;
        tool_ui::window(c, f, tool_ui::Tool::Security, &self.title(), 38.0, true);
        let txt=|c:&mut Canvas<'_>,s:&str,x,y,width|c.text_fit(s,Rect::new(x,y,width,32.0),look::BODY,look::T1,Align::Start);

        if let Some(p)=&mut self.picker {p.draw(c,f,Rect::new(16.0,48.0,w-32.0,h-64.0));return}
        let x=248.0;let width=w-x-24.0;
        const ICONS: [&str; 11] = [
            "M3 11l9-8 9 8v10h-6v-7H9v7H3z",
            "M12 2L3 6v6q0 6 9 10 9-4 9-10V6zM8 12l3 3 5-6",
            "M3 12a9 9 0 1 0 2-6M3 3v6h6M12 7v5l4 2",
            "M8 7a4 4 0 1 0 8 0 4 4 0 1 0-8 0M4 21v-2q0-5 8-5t8 5v2",
            "M2 5h20v14H2zM2 10h20M2 15h20M8 5v5m8 0v5m-8 0v4",
            "M3 4h18v16H3zM3 9h18M6 6.5h1",
            "M6 6h12v12H6zM10 10h4v4h-4zM9 3v3m6-3v3M9 18v3m6-3v3M3 9h3m-3 6h3m12-6h3m-3 6h3",
            "M2 12h5l3-8 4 16 3-8h5",
            "M4 8a3 3 0 1 0 6 0 3 3 0 1 0-6 0M1 20q0-6 6-6t6 6M15 5a3 3 0 0 1 0 6M16 14q6 0 6 6",
            "M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0v3M12 14v3",
            "M4 6h16M4 12h10M4 18h9M17 15l5 5M22 15l-5 5",
        ];
        tool_ui::sidebar(c, Rect::new(0.0,39.0,232.0,h-39.0));
        for (i,(name,_)) in TABS.iter().enumerate() {
            tool_ui::nav(c,f,20+i as Id,Rect::new(8.0,52.0+36.0*i as f32,216.0,31.0),ICONS[i],name,i==self.tab);
        }
        c.text_fit(TABS[self.tab].0,Rect::new(x,50.0,width,28.0),Font::new(18.0,600),look::T1,Align::Start);
        c.text_fit(TABS[self.tab].1,Rect::new(x,80.0,width,24.0),look::BODY,look::T2,Align::Start);
        tool_ui::card(c, Rect::new(x,114.0,width,316.0), 12.0);
        if let Some(i)=self.confirm{
            txt(c,ACTIONS[i].1,x+16.0,180.0,width-32.0);
            if i==REMOVE {
                let value=self.folder.replacen('|',"  ·  ",1);
                let r=Rect::new(x+16.,216.,width-32.,68.);
                f.item(119,r);f.tip(value.clone());
                c.text_wrapped(&value,r,look::BODY,look::T1,20.,3);
            }
            if matches!(i,2|9){
                f.item(119,Rect::new(x+16.0,226.0,width-32.0,32.0));f.tip(self.folder.clone());
                txt(c,&self.folder,x+16.0,226.0,width-32.0);
            }
            if i==10{
                txt(c,"Requires an administrator, active Defender and Windows Recovery.",x+16.0,218.0,width-32.0);
                txt(c,"Blocked when BitLocker is active or cannot be checked.",x+16.0,252.0,width-32.0);
            }
            button(c,f,60,Rect::new(x+16.0,292.0,200.0,35.0),ACTIONS[i].0,Kind::Accent);
            button(c,f,61,Rect::new(x+228.0,292.0,110.0,35.0),"Cancel",Kind::Quiet);
        } else {
            if self.rows.is_empty(){txt(c,if self.rx.is_some(){"Reading security information…"}else if self.tab==EXCLUSIONS{"No exclusions visible. Check access and policy below."}else{"No information to display. Check the message below."},x+16.0,185.0,width-32.0);}
            for (j,r) in self.rows.iter().skip(self.page*PAGE).take(PAGE).enumerate(){
                let y=120.0+j as f32*38.0;
                if j > 0 { tool_ui::divider(c,x+14.0,y-1.0,width-28.0); }
                let area=Rect::new(x+4.0,y,width-8.0,36.0);
                if self.tab==EXCLUSIONS{
                    let hot=f.focusable(200+j as Id,area);f.hand();
                    tool_ui::row(c,area,hot.focus,hot.hover);f.tip(r[3].clone());
                    txt(c,&r[0],x+12.,y,88.);
                    txt(c,&r[1],x+106.,y,width-192.);
                    txt(c,"Review",x+width-76.,y,72.);
                    continue
                }
                let hot=f.item(200+j as Id,area);
                tool_ui::row(c,area,false,hot.hover); f.tip(r[..3].join(" · "));
                txt(c,&r[0],x+14.0,y,width*0.37-20.0);
                txt(c,if r[1].is_empty(){"Unknown"}else{&r[1]},x+width*0.37,y,width*0.32-8.0);
                txt(c,&r[2],x+width*0.69,y,width*0.31-12.0);
            }
            if self.rx.is_none(){
                let list=actions(self.tab);let bw=(width/list.len().max(1) as f32).min(174.0);
                for (j,&i) in list.iter().enumerate(){button(c,f,40+i as Id,Rect::new(x+j as f32*bw,444.0,bw-6.0,29.0),ACTIONS[i].0,Kind::Quiet);}
                if self.tab==1{button(c,f,68,Rect::new(14.0,444.0,214.0,29.0),"Update definitions",Kind::Quiet);}
                if self.tab==3{button(c,f,69,Rect::new(x,444.0,214.0,29.0),"Set up Windows Hello…",Kind::Quiet);}
                if self.tab==4{button(c,f,65,Rect::new(x+180.0,444.0,165.0,29.0),"Firewall rules",Kind::Quiet);}
                if self.tab==8{button(c,f,66,Rect::new(x,444.0,210.0,29.0),"Microsoft Family Safety",Kind::Quiet);}
                button(c,f,62,Rect::new(x,h-46.0,84.0,29.0),"Refresh",Kind::Quiet);
                if self.page>0{button(c,f,63,Rect::new(w-228.0,h-46.0,92.0,29.0),"Previous",Kind::Quiet);}
                if (self.page+1)*PAGE<self.rows.len(){button(c,f,64,Rect::new(w-124.0,h-46.0,92.0,29.0),"Next",Kind::Quiet);}
                if !winrust_common::proc::elevated(){button(c,f,67,Rect::new(14.0,h-46.0,214.0,29.0),"Run as administrator",Kind::Quiet);}
            }
        }
        txt(c,&self.status,x, h-87.0,width);
    }
    fn click(&mut self,id:Id,b:Button,_:f32,_:f32,cx:&mut Cx){
        if b!=Button::Left{return}
        if let Some(p)=&mut self.picker{if let Some(choice)=p.click(id,b,cx){self.pick(choice,cx)}return}
        if self.rx.is_some(){return}
        if self.confirm.is_some() && !matches!(id,60|61|20..=30){return}
        match id {
            20..=30=>{self.tab=(id-20) as usize;self.load(None,cx);}
            200..=207 if self.tab==EXCLUSIONS=>{
                if let Some(key)=self.rows.get(self.page*PAGE+(id-200)as usize).and_then(review_key){
                    self.folder=key;self.confirm=Some(REMOVE);cx.focus(61);
                }else{cx.toast("This entry cannot be reviewed safely.",None);}
            }
            42 if self.tab==1=>self.picker=Some(Picker::folder_with_title(None,"Scan a folder",cx).local_only()),
            49 if self.tab==1=>self.picker=Some(Picker::new(Mode::Open,None,None,cx).local_only()),
            50 if self.tab==1 && !winrust_common::proc::elevated()=>self.status="Reopen as administrator to review the offline scan.".into(),
            40..=50 if actions(self.tab).contains(&((id-40) as usize))=>self.confirm=Some((id-40)as usize),
            60=>if self.confirm.is_some(){self.load(self.confirm,cx)},
            61=>self.confirm=None,
            62=>self.load(None,cx),
            63=>self.page=self.page.saturating_sub(1),
            64 if (self.page+1)*PAGE<self.rows.len()=>self.page+=1,
            69 if self.tab==3=>{
                // Enrollment and credential handling belong to the signed-in user's Windows UI.
                let launch=winrust_common::proc::spawn_as_user(&ops::system().join("rundll32.exe"),
                    &["url.dll,FileProtocolHandler".into(),"ms-settings:signinoptions".into()]);
                self.status=if launch.is_ok(){"Requested Windows sign-in options. Choose PIN, face or fingerprint there."}else{"Could not start Windows sign-in options."}.into();
            }
            68 if self.tab==1=>self.confirm=Some(3),
            65=>self.start_tool(false,"--administration 5"),
            66=>{let _=winrust_common::proc::spawn_as_user(&ops::system().join("rundll32.exe"),&["url.dll,FileProtocolHandler".into(),"https://account.microsoft.com/family".into()]);}
            67=>self.start_tool(true,&format!("--security {}",self.tab)),
            _=>{}
        }
        cx.invalidate();
    }
    fn message(&mut self,msg:u32,_:usize,_:isize,cx:&mut Cx){
        if msg==READY+1{self.load(None,cx);return}
        if msg!=READY{return}
        let Some(rx)=self.rx.take() else{return};
        match rx.try_recv(){
            Ok(Ok(rows))=>{self.rows=rows;self.status=if self.tab==EXCLUSIONS{"Only entries visible to this account are shown. Organization policy may hide or lock entries.".into()}else if self.rows.is_empty(){"No records returned by Windows.".into()}else{format!("{} results · Microsoft Windows · F5 to refresh",self.rows.len())};}
            Ok(Err(e))=>self.status=format!("{e} Check administrator access and organization policies."),
            Err(TryRecvError::Empty)=>self.rx=Some(rx),
            Err(_)=>self.status="The security check stopped. Try Refresh.".into(),
        }
        cx.invalidate();
    }
    fn wake(&mut self,cx:&mut Cx){if let Some(p)=&mut self.picker{p.poll(cx);}}
    fn down(&mut self,id:Id,b:Button,x:f32,_:f32,cx:&mut Cx){if b==Button::Left{if let Some(p)=&mut self.picker{p.down(id,x,cx);}}}
    fn drag(&mut self,id:Id,x:f32,_:f32,cx:&mut Cx){if let Some(p)=&mut self.picker{p.drag(id,x,cx);}}
    fn release(&mut self,id:Id,_:&mut Cx){if let Some(p)=&mut self.picker{p.release(id);}}
    fn text(&mut self,v:&str,cx:&mut Cx){if let Some(p)=&mut self.picker{p.text(v,cx);}}
    fn wheel(&mut self,_:Option<Id>,_:f32,dy:f32,_:Mods,cx:&mut Cx){if let Some(p)=&mut self.picker{p.wheel(dy,cx);}else{if dy>0.0{self.page=self.page.saturating_sub(1)}else if (self.page+1)*PAGE<self.rows.len(){self.page+=1}cx.invalidate();}}
    fn key(&mut self,vk:u32,mods:Mods,cx:&mut Cx)->bool{
        if let Some(p)=&mut self.picker{let(used,choice)=p.key(vk,mods,cx);if let Some(ch)=choice{self.pick(ch,cx)}return used}
        if vk==0x74 && self.confirm.is_none(){self.load(None,cx);return true}
        if vk==27 && self.confirm.take().is_some(){cx.invalidate();return true}
        false
    }
}
pub fn run(tab:usize){
    let app=Security{tab:tab.min(TABS.len()-1),page:0,rows:vec![],status:String::new(),rx:None,confirm:None,picker:None,folder:String::new()};
    let code=run_window(Box::new(app),Options{class:"WinRustSecurity",size:(972.0,626.0),icon:1,place_file:None});quit(code as u32)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn provider_scripts_parse_without_executing_security_actions(){
        if std::env::var_os("GITHUB_ACTIONS").is_none(){return}
        let all=SOURCES.iter().map(|s|format!("{PRELUDE}{s}")).chain(ACTIONS.iter().map(|a|a.2.to_owned())).collect::<Vec<_>>().join("\n");
        // The source is input to the parser only. No scan, reboot or configuration change in CI.
        ops::powershell(r#"$tokens=$null;$errors=$null;[void][System.Management.Automation.Language.Parser]::ParseInput($env:WR_KEY,[ref]$tokens,[ref]$errors);if($errors.Count){throw 'syntax'}"#,&all).unwrap();
    }
    #[test] fn removal_requires_the_complete_reviewed_value(){
        let mut row:Entry=["Extension".into(),"example".into(),"Review".into(),"Extension|example".into()];
        assert!(review_key(&row).is_some());
        row[1]="other".into();assert!(review_key(&row).is_none());
        row[3]="Unknown|other".into();assert!(review_key(&row).is_none());
        assert!(ACTIONS[REMOVE].2.contains("Remove-MpPreference"));
    }
    #[test] fn every_security_action_has_a_review_and_a_provider(){
        for tab in 0..TABS.len(){assert!(!SOURCES[tab].is_empty());for &i in actions(tab){assert!(!ACTIONS[i].1.is_empty() && !ACTIONS[i].2.is_empty());}}
        assert!(ACTIONS[2].2.contains("$env:WR_KEY"));
    }
}
