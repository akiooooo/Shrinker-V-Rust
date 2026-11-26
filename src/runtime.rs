use std::{env, ffi::c_void, os::windows::ffi::OsStrExt, ptr};

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
const HOST: Guid = Guid(
    0x90f1a06e,
    0x7712,
    0x4762,
    [0x86, 0xb5, 0x7a, 0x5e, 0xba, 0x6b, 0xdb, 0x02],
);
const INTERFACE: Guid = Guid(
    0x90f1a06c,
    0x7712,
    0x4762,
    [0x86, 0xb5, 0x7a, 0x5e, 0xba, 0x6b, 0xdb, 0x02],
);
type Host = *mut *const Vtable;
#[repr(C)]
struct Vtable {
    query: usize,
    addref: usize,
    release: unsafe extern "system" fn(Host) -> u32,
    start: unsafe extern "system" fn(Host) -> i32,
    // Stop, SetHostControl, GetCLRControl, UnloadAppDomain, ExecuteInAppDomain,
    // GetCurrentAppDomainId, ExecuteApplication (ICLRRuntimeHost order).
    other: [usize; 7],
    execute: unsafe extern "system" fn(
        Host,
        *const u16,
        *const u16,
        *const u16,
        *const u16,
        *mut u32,
    ) -> i32,
}
#[link(name = "mscoree")]
extern "system" {
    fn CorBindToRuntimeEx(
        version: *const u16,
        flavor: *const u16,
        flags: u32,
        cls: *const Guid,
        iid: *const Guid,
        host: *mut *mut c_void,
    ) -> i32;
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn check(hr: i32) -> Result<(), String> {
    if hr < 0 {
        Err(format!("CLR 0x{:08x}", hr as u32))
    } else {
        Ok(())
    }
}
pub fn start() -> Result<i32, String> {
    let folder = env::current_exe().map_err(|e| e.to_string())?;
    let path = folder.with_file_name(if cfg!(feature = "test-host") {
        "ShrinkerV.Tests.dll"
    } else {
        "ShrinkerV.Formats.dll"
    });
    let path: Vec<_> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut object = ptr::null_mut();
    unsafe {
        check(CorBindToRuntimeEx(
            wide("v4.0.30319").as_ptr(),
            ptr::null(),
            0,
            &HOST,
            &INTERFACE,
            &mut object,
        ))?;
        let host = object as Host;
        let v = &**host;
        let mut status = 1;
        let result = check((v.start)(host)).and_then(|_| {
            check((v.execute)(
                host,
                path.as_ptr(),
                wide(if cfg!(feature = "test-host") {
                    "SuiteEntry"
                } else {
                    "ShrinkerV.Studio.Program"
                })
                .as_ptr(),
                wide("Start").as_ptr(),
                wide("").as_ptr(),
                &mut status,
            ))
        });
        (v.release)(host);
        result?;
        Ok(status as i32)
    }
}
