fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::path::Path::new("assets/icon.ico").exists() {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/icon.ico").set("ProductName", "IVY Toolbox").set("FileDescription", concat!("IVY Toolbox ", env!("CARGO_PKG_VERSION")));
        r.compile().unwrap();
    }
}
