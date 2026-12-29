//! Icon, name and manifest. Without the manifest Windows would guess from the name of the file that
//! it needs an administrator, and would not have the newer dialogs.

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls"
    version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
  </windowsSettings></application>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
    <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
  </application></compatibility>
</assembly>"#;

/// The compiler adds a manifest of its own to every program, and with two of them it is chance which
/// one Windows reads. So ours takes the name and place of that one.
#[cfg(windows)]
fn manifest() {
    let folder = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo names a folder"));
    let lines: Vec<String> =
        MANIFEST.lines().map(|line| format!("\"{} \"", line.trim().replace('"', "\"\""))).collect();
    std::fs::write(folder.join("manifest.rc"), format!("1 24\n{{\n{}\n}}\n", lines.join("\n"))).expect("a file");
    let mut windres = std::process::Command::new("windres");
    windres.current_dir(&folder).args(["manifest.rc", "default-manifest.o"]);
    assert!(windres.status().is_ok_and(|status| status.success()), "windres can write the manifest");
    println!("cargo::rustc-link-arg-bins=-B{}", folder.display());
}

fn main() {
    println!("cargo::rerun-if-changed=../../assets/brand/melofy.ico");
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../../assets/brand/melofy.ico");
        resource.set("ProductName", "Melofy");
        resource.set("FileDescription", "Melofy Setup");
        resource.compile().expect("windres can write the icon into the program");
        manifest();
    }
}
