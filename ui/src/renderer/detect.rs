//! Read PE import metadata without loading or executing the selected image.
use std::{fs::File, io::{Read,Seek,SeekFrom}, path::Path};

#[derive(Clone,Copy,Debug,Default)]
pub(super) struct Info {
    pub arch: &'static str,
    pub api: u8,
    pub unity: bool,
    pub unreal: bool,
}
pub(super) const DX9:u8=1;
pub(super) const DX10:u8=2;
pub(super) const DX11:u8=4;
pub(super) const DX12:u8=8;
pub(super) const VK:u8=16;

fn read<const N:usize>(file:&mut File, offset:u64)->Option<[u8;N]> {
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut buf = [0;N];
    file.read_exact(&mut buf).ok()?;
    Some(buf)
}
fn dword(bytes:&[u8],i:usize)->u32 { u32::from_le_bytes(bytes[i..i+4].try_into().unwrap()) }
fn word(bytes:&[u8],i:usize)->u16 { u16::from_le_bytes([bytes[i],bytes[i+1]]) }

fn imports(file:&mut File)->Option<Info> {
    let dos = read::<64>(file,0)?;
    if &dos[..2]!=b"MZ" {return None;}
    let offset = u64::from(dword(&dos,60));
    let pe = read::<24>(file,offset)?;
    if &pe[..4]!=b"PE\0\0" || word(&pe,22)&0x2000!=0 {return None;}
    let (arch,dir) = match word(&pe,4) {
        0x8664 => ("x64",112), 0x14c => ("x32",96), _=>return None,
    };
    let mut info=Info{arch,..Info::default()};
    let count=word(&pe,6);
    let opt=word(&pe,20) as usize;
    if count>96 || opt<dir+16 {return None;}
    let header=read::<128>(file,offset+24)?;
    let mut sections=Vec::new();
    for i in 0..count {
        sections.push(read::<40>(file,offset+24+opt as u64+40*u64::from(i))?);
    }
    let address=|rva:u32|sections.iter().find_map(|s|{
        let delta=rva.checked_sub(dword(s,12))?;
        (delta<dword(s,16)).then(||u64::from(dword(s,20))+u64::from(delta))
    });
    let rva=dword(&header,dir+8);
    let Some(base)=address(rva) else { return Some(info) };
    for i in 0..(dword(&header,dir+12)/20).min(256) {
        let Some(entry)=read::<20>(file,base+20*u64::from(i)) else {break};
        let Some(name)=address(dword(&entry,12)) else {break};
        let Some(mut dll)=read::<32>(file,name) else {continue};
        dll.make_ascii_lowercase();
        info.api |= match dll.split(|&v|v==0).next()? {
            b"d3d9.dll"=>DX9, b"d3d10.dll"|b"d3d10_1.dll"|b"d3d10core.dll"=>DX10,
            b"d3d11.dll"=>DX11, b"d3d12.dll"|b"d3d12core.dll"=>DX12,
            b"vulkan-1.dll"=>VK, b"unityplayer.dll"=>{info.unity=true;0}, _=>0,
        };
    }
    Some(info)
}

pub(super) fn inspect(path:&Path)->Option<Info> {
    let mut info=imports(&mut File::open(path).ok()?)?;
    let dir=path.parent()?;
    let stem=path.file_stem()?.to_str()?;
    info.unity |= dir.join(format!("{stem}_Data")).is_dir() && dir.join("UnityPlayer.dll").is_file();
    info.unreal=stem.to_ascii_lowercase().ends_with("-win64-shipping") && dir.ends_with(r"Binaries\Win64");
    if info.unity && let Ok(mut f)=File::open(dir.join("UnityPlayer.dll")) && let Some(lib)=imports(&mut f) {
        info.api |= lib.api;
    }
    Some(info)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_are_read_without_executing_the_target() {
        let mut data=[0u8;1024];
        data[..2].copy_from_slice(b"MZ");
        data[60]=64;
        data[64..68].copy_from_slice(b"PE\0\0");
        data[68..70].copy_from_slice(&0x8664u16.to_le_bytes());
        data[70]=1; data[84]=240;
        for (at,n) in [(208,4096u32),(212,60),(340,4096),(344,512),(348,512),(524,4200),(544,4240)] {
            data[at..at+4].copy_from_slice(&n.to_le_bytes());
        }
        data[616..625].copy_from_slice(b"D3D11.DLL");
        data[656..668].copy_from_slice(b"vulkan-1.dll");
        let path=std::env::temp_dir().join(format!("wr-{}-imports.dat",std::process::id()));
        std::fs::write(&path,data).unwrap();
        let info=inspect(&path).unwrap();
        assert_eq!((info.arch,info.api),("x64",DX11|VK));
        std::fs::write(&path,b"MZ").unwrap();
        assert!(inspect(&path).is_none());
        std::fs::remove_file(path).unwrap();
    }
}
