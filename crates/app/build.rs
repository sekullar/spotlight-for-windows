fn main() {
    slint_build::compile("ui/main.slint").unwrap();

    // icon and version information inside the exe
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        let kit = "C:/Program Files (x86)/Windows Kits/10/bin/10.0.26100.0/x64";
        if std::path::Path::new(kit).exists() {
            res.set_toolkit_path(kit);
        }
        res.set_icon("assets/spotlight.ico")
            .set("ProductName", "Spotlight")
            .set("FileDescription", "Spotlight")
            .set("CompanyName", "Seku Software")
            .set("LegalCopyright", "MIT License");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed the icon: {}", e);
        }
    }
}
