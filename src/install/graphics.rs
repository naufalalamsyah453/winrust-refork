//! Optional, versioned graphics runtimes. Extract only verified upstream archives
//! in a private staging directory, then publish the complete set in one rename.
use crate::{install::{out, program_files}, *};
use sha2::{Digest,Sha256};
use std::io::{self, Read};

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
    if format!("{:x}",Sha256::digest(&bytes)) != hash { return Err(format!("Checksum mismatch for {name}")); }
    let dest = stage.join(name.split(".tar.").next().unwrap());
    fs::create_dir(&dest).map_err(|e|e.to_string())?;
    extract(&dest, name, &bytes).map_err(|e|format!("Could not extract {name}: {e}"))?;
    Ok(dest)
}

// Keep only regular DLLs used by WinRust. Never materialize links, archive
// permissions or untrusted directory names in the elevated installer's staging area.
fn extract(dest: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let (root, format) = name.split_once(".tar.").ok_or_else(||io::Error::other("Expected tar archive"))?;
    let reader: Box<dyn Read + '_> = match format {
        "gz" => Box::new(flate2::read::GzDecoder::new(bytes)),
        "zst" => Box::new(ruzstd::decoding::StreamingDecoder::new_with_max_window_size(bytes, 128 * 1024 * 1024)
            .map_err(|e|io::Error::other(format!("Zstandard header: {e:?}")))?),
        _ => return Err(io::Error::other("Unknown compression")),
    };
    let mut archive = tar::Archive::new(reader);
    let mut count = 0;
    for item in archive.entries()? {
        let mut item = item?;
        if !item.header().entry_type().is_file() { continue; }
        let path = item.path()?;
        let relative = path.strip_prefix(root).unwrap_or(&path);
        let mut parts = relative.iter();
        let (Some(arch), Some(file), None) = (parts.next(), parts.next(), parts.next()) else { continue };
        if !matches!(arch.to_str(), Some("x64" | "x32" | "x86")) { continue; }
        if !matches!(file.to_str(), Some("d3d9.dll" | "d3d10core.dll" | "d3d11.dll" | "dxgi.dll" | "d3d12.dll" | "d3d12core.dll")) { continue; }
        let folder = dest.join(arch);
        fs::create_dir_all(&folder)?;
        let mut output = fs::File::create_new(folder.join(file))?;
        if io::copy(&mut item, &mut output)? != item.size() {
            return Err(io::Error::other("Truncated DLL"));
        }
        count += 1;
    }
    if count == 0 { return Err(io::Error::other("No supported graphics libraries found")); }
    // Consume the trailer as well so the decoder reports truncated streams.
    io::copy(&mut archive.into_inner(), &mut io::sink())?;
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(paths: &[&str]) -> Vec<u8> {
        let mut archive = tar::Builder::new(Vec::new());
        for path in paths {
            let mut header = tar::Header::new_gnu();
            header.set_mode(0o644);
            header.set_size(2);
            header.set_cksum();
            archive.append_data(&mut header, *path, &b"MZ"[..]).unwrap();
        }
        archive.into_inner().unwrap()
    }

    #[test]
    fn graphics_archives_without_external_programs() {
        let dir = std::env::temp_dir().join(format!("winrust-graphics-{}",std::process::id()));
        fs::create_dir(&dir).unwrap();
        let dx = fixture(&["dxvk-3.2.1/x64/d3d11.dll", "dxvk-3.2.1/x32/dxgi.dll", "x64/unrelated.exe"]);
        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut gzip, &dx).unwrap();
        let gz = gzip.finish().unwrap();
        extract(&dir, DX.0.rsplit('/').next().unwrap(), &gz).unwrap();
        assert_eq!(fs::read(dir.join("x64/d3d11.dll")).unwrap(),b"MZ");
        assert!(dir.join("x32/dxgi.dll").is_file());
        assert!(!dir.join("x64/unrelated.exe").exists());

        let vk = fixture(&["vkd3d-proton-3.2/x64/d3d12.dll", "vkd3d-proton-3.2/x86/d3d12core.dll"]);
        // Single-segment Zstandard frame, four-byte size, one final raw block.
        let mut zst = vec![0x28,0xb5,0x2f,0xfd,0xa0];
        let size = vk.len() as u32;
        zst.extend(size.to_le_bytes());
        zst.extend_from_slice(&((size << 3) | 1).to_le_bytes()[..3]);
        zst.extend(vk);
        extract(&dir, VK.0.rsplit('/').next().unwrap(), &zst).unwrap();
        assert_eq!(fs::read(dir.join("x64/d3d12.dll")).unwrap(),b"MZ");
        assert!(dir.join("x86/d3d12core.dll").is_file());
        assert!(extract(&dir,"bad.tar.zst",b"not zstd").is_err());
        assert!(extract(&dir,"bad.tar.gz",b"not gzip").is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
