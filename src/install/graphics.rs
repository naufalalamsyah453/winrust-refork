//! Optional, versioned graphics runtimes. Extract only verified upstream archives
//! in a private staging directory, then publish the complete set in one rename.
use crate::{install::{out, program_files}, *};
use sha2::{Digest,Sha256};

const DX: (&str,&str) = (
    "https://github.com/doitsujin/dxvk/releases/download/v3.2.1/dxvk-3.2.1.tar.gz",
    "18798917339c189a6b310f7f72a52fb85bbffc3b2c947b7934b5d271e522405c",
);
const VK: (&str,&str) = (
    "https://github.com/HansKristian-Work/vkd3d-proton/releases/download/v3.2/vkd3d-proton-3.2.tar.zst",
    "48c7bec7ce0846d045d97998a66a9d1a34bc7643ef6dae75a3cb81e810d08d9b",
);
fn root() -> PathBuf { program_files().join(winrust_ui::renderer::RUNTIME) }
pub(crate) fn installed() -> bool { root().join("complete").is_file() }

fn unpack(stage: &Path, (url,hash): (&str,&str)) -> Result<PathBuf,String> {
    let sys = PathBuf::from(env::var_os("SystemRoot").ok_or("Windows directory unavailable")?).join("System32");
    let name = url.rsplit('/').next().unwrap();
    let archive = stage.join(name);
    let archive = archive.to_str().ok_or("Unsupported path")?;
    out(&sys.join("curl.exe").to_string_lossy(), &["-q","-fsSL","--proto","=https","--proto-redir","=https","--max-time","180","--retry","2","-o",archive,url])?;
    let bytes = fs::read(archive).map_err(|e|e.to_string())?;
    if format!("{:x}",Sha256::digest(bytes)) != hash { return Err(format!("Checksum mismatch for {name}")); }
    let dest = stage.join(name.split(".tar.").next().unwrap());
    fs::create_dir(&dest).map_err(|e|e.to_string())?;
    let folder = dest.to_str().ok_or("Unsupported path")?;
    if out(&sys.join("tar.exe").to_string_lossy(), &["-xf",archive,"-C",folder]).is_err() {
        let seven = program_files().join(r"7-Zip\7z.exe");
        if !seven.is_file() { return Err("Windows tar cannot read this archive. Install 7-Zip with Zstandard support and retry.".into()); }
        let opt = format!("-o{folder}");
        let tar = dest.join(name.rsplit_once('.').unwrap().0);
        for input in [archive,tar.to_str().ok_or("Unsupported path")?] {
            out(&seven.to_string_lossy(),&["x","-y",&opt,input])?;
        }
    }
    let sub = dest.join(name.split(".tar.").next().unwrap());
    Ok(if sub.is_dir() { sub } else { dest })
}

pub(crate) fn install() -> Result<(),String> {
    if installed() { return Ok(()); }
    let target = root();
    let base = target.parent().unwrap();
    fs::create_dir_all(base).map_err(|e| e.to_string())?;
    let stage = base.join(format!("stage-{}",std::process::id()));
    fs::create_dir(&stage).map_err(|e|e.to_string())?;
    let result = (|| -> Result<(),String> {
        let dx = unpack(&stage,DX)?;
        let vk = unpack(&stage,VK)?;
        let ready = stage.join("ready");
        for arch in ["x64","x32"] {
            let src = dx.join(arch);
            if !src.is_dir() && arch=="x32" { continue; }
            let dst = ready.join(arch).join("auto");
            fs::create_dir_all(&dst).map_err(|e|e.to_string())?;
            for file in ["d3d9.dll","d3d10core.dll","d3d11.dll","dxgi.dll"] {
                fs::copy(src.join(file),dst.join(file)).map_err(|e|format!("{arch}/{file} {e}"))?;
            }
            let separate=ready.join(arch).join("dxvk");
            fs::create_dir(&separate).map_err(|e|e.to_string())?;
            for file in ["d3d9.dll","d3d10core.dll","d3d11.dll","dxgi.dll"] {
                fs::hard_link(dst.join(file),separate.join(file)).map_err(|e|e.to_string())?;
            }
            let vkdir = [arch,if arch=="x32" {"x86"} else {"x64"}].map(|a|vk.join(a));
            if let Some(from) = vkdir.iter().find(|p|p.join("d3d12.dll").is_file()) {
                for file in ["d3d12.dll","d3d12core.dll"] {
                    fs::copy(from.join(file),dst.join(file)).map_err(|e|format!("{arch}/{file} {e}"))?;
                }
                let proton=ready.join(arch).join("proton");
                fs::create_dir(&proton).map_err(|e|e.to_string())?;
                for file in ["dxgi.dll","d3d12.dll","d3d12core.dll"] {
                    fs::hard_link(dst.join(file),proton.join(file)).map_err(|e|e.to_string())?;
                }
            } else if arch=="x64" { return Err("Missing x64 VKD3D-Proton".into()); }
        }
        fs::write(ready.join("complete"),format!("{}\n{}\n",DX.0,VK.0)).map_err(|e|e.to_string())?;
        fs::rename(ready,target).map_err(|e|e.to_string())
    })();
    let _ = fs::remove_dir_all(stage);
    result
}

pub(crate) fn uninstall() -> Result<(),String> {
    if root().exists() { fs::remove_dir_all(root()).map_err(|e|e.to_string())?; }
    Ok(())
}
