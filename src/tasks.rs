use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::ToolHelp::*,
        RemoteDesktop::ProcessIdToSessionId,
        Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
    },
};
pub fn valid(name: &str) -> bool {
    name.len() <= 255
        && name.ends_with(".exe")
        && !name
            .chars()
            .any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
}
fn include(path: &str, windows: &str) -> Option<String> {
    let path = path.to_lowercase();
    let name = path.rsplit('\\').next()?;
    if !valid(name)
        || matches!(
            name,
            "msedgewebview2.exe"
                | "dirizher.exe"
                | "student.exe"
                | "teacher.exe"
                | "applicationframehost.exe"
                | "textinputhost.exe"
                | "searchhost.exe"
        )
    {
        return None;
    }
    if path.starts_with(windows)
        && !matches!(
            name,
            "notepad.exe"
                | "mspaint.exe"
                | "calc.exe"
                | "cmd.exe"
                | "powershell.exe"
                | "taskmgr.exe"
        )
    {
        return None;
    }
    Some(name.into())
}
// A live inventory of executable basenames only, scoped to this desktop session.
pub fn list() -> Vec<String> {
    let mut names = std::collections::BTreeSet::new();
    let windows = std::env::var("WINDIR")
        .unwrap_or_else(|_| r"C:\Windows".into())
        .to_lowercase()
        + "\\";
    unsafe {
        let mut own = 0;
        if ProcessIdToSessionId(std::process::id(), &mut own) == 0 || own == 0 {
            return vec![];
        }
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return vec![];
        }
        let mut item = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snapshot, &mut item);
        while ok != 0 {
            let pid = item.th32ProcessID;
            let mut session = 0;
            if pid != std::process::id()
                && ProcessIdToSessionId(pid, &mut session) != 0
                && session == own
            {
                let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if !process.is_null() {
                    let mut path = [0u16; 2048];
                    let mut length = path.len() as u32;
                    let read =
                        QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length);
                    CloseHandle(process);
                    if read != 0
                        && let Some(name) = include(
                            &String::from_utf16_lossy(&path[..length as usize]),
                            &windows,
                        )
                    {
                        names.insert(name);
                    }
                }
            }
            ok = Process32NextW(snapshot, &mut item);
        }
        CloseHandle(snapshot);
    }
    let mut budget = 31000usize;
    names
        .into_iter()
        .take(512)
        .take_while(|n| {
            budget = budget.saturating_sub(n.len() + 4);
            budget > 0
        })
        .collect()
}
#[test]
fn filters_system_and_paths() {
    assert_eq!(
        include(r"C:\Games\Demo.EXE", "c:\\windows\\"),
        Some("demo.exe".into())
    );
    assert_eq!(
        include(r"C:\Windows\System32\svchost.exe", "c:\\windows\\"),
        None
    );
    assert!(!valid(r"C:\demo.exe"));
}
