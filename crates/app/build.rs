//! Windows: embed the app icon and version info into freyr.exe. GPUI loads icon
//! resource #1 for the window and taskbar, and Explorer shows it for the file.

fn main() {
    println!("cargo:rerun-if-changed=assets/freyr.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon_with_id("assets/freyr.ico", "1")
            .set("ProductName", "Freyr")
            .set("FileDescription", "Freyr")
            .set("CompanyName", "Freyr")
            .set("LegalCopyright", "Apache-2.0");
        if let Err(e) = res.compile() {
            // A missing resource compiler only costs the icon, not the build.
            println!("cargo:warning=app icon not embedded: {e}");
        }
    }
}
