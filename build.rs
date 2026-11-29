fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "NXT Vault");
        res.set("FileDescription", "NXT Vault password manager");
        res.set("LegalCopyright", "Jakobe");
        if std::env::var("HOST").map(|h| !h.contains("windows")).unwrap_or(false) {
            res.set_toolkit_path("/usr/bin");
            res.set_windres_path("x86_64-w64-mingw32-windres");
            res.set_ar_path("x86_64-w64-mingw32-ar");
        }
        res.compile().expect("windows resources");
    }
}
