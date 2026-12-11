//! Windows resources for `maxtokens.exe`: the application icon and a
//! PerMonitorV2 DPI-awareness manifest.
//!
//! Resources are embedded for every Windows target. On a Windows host this
//! uses MSVC `rc.exe`/`link.exe`; a Linux cross-build uses mingw's windres when
//! it can find it. The dev box only runs `cargo check` for windows-gnu, and a
//! missing resource compiler must not break that check: compile failures are
//! reported as `cargo:warning` and the check continues. release.yml builds on
//! windows-latest, so the shipped exe always carries both.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../assets/icon.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../assets/icon.ico");
        res.set("FileDescription", "MaxTokens");
        res.set("ProductName", "MaxTokens");
        res.set("LegalCopyright", "MIT");
        res.set_manifest(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="1.0.0.0" processorArchitecture="*" name="MaxTokens" type="win32"/>
  <description>MaxTokens</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
</assembly>
"#,
        );
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed the Windows icon/manifest: {e}");
        }
    }
}
