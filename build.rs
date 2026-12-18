use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=ui/dirizher.ico");
    println!("cargo:rerun-if-env-changed=DIRIZHER_LLVM");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    if env::var("CARGO_CFG_TARGET_ENV").unwrap() == "gnu" {
        let home = PathBuf::from(env::var_os("CARGO_HOME").unwrap());
        let file = fs::read_dir(home.join("registry/src"))
            .unwrap()
            .flatten()
            .map(|d| {
                d.path()
                    .join("webview2-com-sys-0.39.1/x64/WebView2Loader.dll")
            })
            .find(|p| p.exists())
            .unwrap();
        fs::copy(file, out.join("WebView2Loader.dll")).unwrap();
    }
    let llvm = env::var_os("DIRIZHER_LLVM").map(PathBuf::from);
    let version = env!("CARGO_PKG_VERSION");
    let numbers = format!(
        "{},{},{},0",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH")
    );
    fs::copy("ui/dirizher.ico", out.join("dirizher.ico")).unwrap();
    for bin in ["student", "teacher"] {
        let rc = format!(
            r#"1 ICON "dirizher.ico"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "ProductName", "Dirizher\0"
   VALUE "FileDescription", "Dirizher - {bin}\0"
   VALUE "FileVersion", "{version}\0"
   VALUE "ProductVersion", "{version}\0"
   VALUE "OriginalFilename", "{bin}.exe\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0409, 1200
 END
END
"#
        );
        fs::write(out.join("app.rc"), rc).unwrap();
        let file = format!("{bin}.res");
        let mut compiler = if let Some(root) = &llvm {
            let mut cmd = Command::new(root.join("llvm-rc.exe"));
            cmd.arg("/no-preprocess");
            cmd
        } else {
            Command::new("rc.exe")
        };
        let result = compiler
            .current_dir(&out)
            .args(["/fo", &file, "app.rc"])
            .status();
        if result.is_err() && llvm.is_none() {
            println!("cargo:warning=rc.exe not found. Use Developer PowerShell for Windows icons.");
            return;
        }
        assert!(result.unwrap().success());
        let resource = if let Some(root) = &llvm {
            let obj = format!("{bin}.obj");
            assert!(
                Command::new(root.join("llvm-cvtres.exe"))
                    .current_dir(&out)
                    .args(["/machine:x64", &format!("/out:{obj}"), &file])
                    .status()
                    .unwrap()
                    .success()
            );
            obj
        } else {
            file
        };
        println!(
            "cargo:rustc-link-arg-bin={bin}={}",
            out.join(resource).display()
        );
    }
}
