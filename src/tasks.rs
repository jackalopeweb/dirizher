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
    for (_, _, path) in crate::lesson::visible() {
        if let Some(name) = include(&path, &windows)
            && (crate::rules::app(&name) || crate::rules::browser(&name))
            && !path.starts_with(&windows)
        {
            names.insert(name);
        }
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
