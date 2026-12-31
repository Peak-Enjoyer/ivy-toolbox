fn main() {
    std::fs::create_dir_all("assets").unwrap();
    std::fs::write("assets/icon.ico", ivy::icon::ico()).unwrap();
}
