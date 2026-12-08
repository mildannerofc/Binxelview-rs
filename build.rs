// Embeds the application icon and version information into the Windows executable.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    {
        if std::env::var("CARGO_CFG_TARGET_OS")
            .map(|t| t == "windows")
            .unwrap_or(false)
        {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            res.set("ProductName", "Binxelview");
            res.set("FileDescription", "Binxelview binary image explorer");
            res.set(
                "LegalCopyright",
                "Brad Smith et al.; Rust rewrite contributors (CC BY 4.0)",
            );
            if let Err(e) = res.compile() {
                // not fatal: the program works without an embedded icon
                println!("cargo:warning=could not embed Windows resources: {e}");
            }
        }
    }
}
