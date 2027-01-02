//! Probe hardware only in the normal-user launcher, never on the menu thread.
use std::{ffi::c_void,ptr::{null,null_mut},sync::OnceLock};
use windows_sys::Win32::System::LibraryLoader::{LoadLibraryExW,GetProcAddress,LOAD_LIBRARY_SEARCH_SYSTEM32};

type Handle=*mut c_void;
#[repr(C)]
struct InstanceInfo {
    kind:u32, next:Handle, flags:u32, app:Handle, layers:u32, layer_names:Handle,
    extensions:u32, extension_names:Handle,
}

pub(super) fn version()->u32 {
    static VERSION:OnceLock<u32>=OnceLock::new();
    *VERSION.get_or_init(||probe().unwrap_or(0))
}

fn probe()->Option<u32> {
    // The Vulkan loader and function pointers remain loaded for the helper lifetime.
    unsafe {
        let lib=LoadLibraryExW(winrust_common::wide("vulkan-1.dll").as_ptr(),null_mut(),LOAD_LIBRARY_SEARCH_SYSTEM32);
        if lib.is_null() {return None;}
        let create:unsafe extern "system" fn(*const InstanceInfo,*const c_void,*mut Handle)->i32=
            std::mem::transmute(GetProcAddress(lib,c"vkCreateInstance".as_ptr().cast())?);
        let destroy:unsafe extern "system" fn(Handle,*const c_void)=
            std::mem::transmute(GetProcAddress(lib,c"vkDestroyInstance".as_ptr().cast())?);
        let enumerate:unsafe extern "system" fn(Handle,*mut u32,*mut Handle)->i32=
            std::mem::transmute(GetProcAddress(lib,c"vkEnumeratePhysicalDevices".as_ptr().cast())?);
        let properties:unsafe extern "system" fn(Handle,*mut c_void)=
            std::mem::transmute(GetProcAddress(lib,c"vkGetPhysicalDeviceProperties".as_ptr().cast())?);
        let info=InstanceInfo{kind:1,..std::mem::zeroed()};
        let mut instance=null_mut();
        if create(&info,null(),&mut instance)!=0 {return None;}
        let mut devices=[null_mut();32];
        let mut count=devices.len() as u32;
        let mut best=0;
        if enumerate(instance,&mut count,devices.as_mut_ptr())>=0 {
            for dev in devices.into_iter().take(count as usize) {
                // VkPhysicalDeviceProperties is a fixed ABI structure. Reserve
                // aligned storage for the whole struct and read its leading u32.
                let mut data=[0u64;512];
                properties(dev,data.as_mut_ptr().cast());
                best=best.max(data[0] as u32);
            }
        }
        destroy(instance,null());
        Some(best)
    }
}
