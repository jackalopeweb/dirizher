use anyhow::{Result, ensure};
use std::{ffi::c_void, sync::OnceLock};
use windows::{
    Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
        LoadLibraryExW,
    },
    core::{HSTRING, s},
};
type Create = unsafe extern "system" fn(*const u16, *const u16, *mut c_void, *mut c_void) -> i32;
static CREATE: OnceLock<Create> = OnceLock::new();
pub fn prepare(dir: &std::path::Path) -> Result<()> {
    let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/WebView2Loader.dll"));
    let file = dir.join("WebView2Loader-0.39.1.dll");
    if std::fs::read(&file).ok().as_deref() != Some(bytes.as_slice()) {
        std::fs::write(&file, bytes)?;
    }
    ensure!(
        std::fs::read(&file)? == bytes.as_slice(),
        "Ошибка проверки WebView2"
    );
    unsafe {
        let handle = LoadLibraryExW(
            &HSTRING::from(file.as_os_str()),
            None,
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
        )?;
        let ptr = GetProcAddress(handle, s!("CreateCoreWebView2EnvironmentWithOptions"))
            .ok_or_else(|| anyhow::anyhow!("WebView2 loader"))?;
        let _ = CREATE.set(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            Create,
        >(ptr));
    }
    Ok(())
}
unsafe extern "system" fn create(
    a: *const u16,
    b: *const u16,
    c: *mut c_void,
    d: *mut c_void,
) -> i32 {
    unsafe { CREATE.get().unwrap()(a, b, c, d) }
}
#[unsafe(export_name = "__imp_CreateCoreWebView2EnvironmentWithOptions")]
pub static ENTRY: Create = create;
#[unsafe(no_mangle)]
pub unsafe extern "system" fn CreateCoreWebView2EnvironmentWithOptions(
    a: *const u16,
    b: *const u16,
    c: *mut c_void,
    d: *mut c_void,
) -> i32 {
    unsafe { create(a, b, c, d) }
}
