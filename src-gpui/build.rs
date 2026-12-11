//! Windows resources for `maxtokens.exe`: the application icon and version
//! metadata.
//!
//! `gpui-pre` already embeds its own `RT_MANIFEST` (PerMonitorV2 DPI awareness,
//! SegmentHeap, and Common-Controls v6), so this script intentionally does NOT
//! call `set_manifest` (which would cause `CVT1100: duplicate resource` on MSVC).
//!
//! Resources are embedded for every Windows target. On a Windows host this
//! uses MSVC `rc.exe`/`link.exe`; a Linux cross-build uses mingw's windres when
//! it can find it. The dev box only runs `cargo check` for windows-gnu, and a
//! missing resource compiler must not break that check: compile failures are
//! reported as `cargo:warning` and the check continues. release.yml builds on
//! windows-latest, so the shipped exe always carries the icon and metadata.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../assets/icon.ico");
    println!("cargo:rerun-if-changed=../assets/tray.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        // ID 1 is the application icon shown in Explorer / Start menu.
        // ID 2 is the unboxed tray silhouette loaded by LoadImageW(..., LR_SHARED).
        res.set_icon_with_id("../assets/icon.ico", "1");
        res.set_icon_with_id("../assets/tray.ico", "2");
        res.set("FileDescription", "MaxTokens");
        res.set("ProductName", "MaxTokens");
        res.set("LegalCopyright", "MIT");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed the Windows icon/metadata: {e}");
        }
    }
}
