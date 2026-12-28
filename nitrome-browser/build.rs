fn main() {
    println!("cargo:rerun-if-changed=assets/nitrome.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/nitrome.ico");
        res.set("ProductName", "Nitrome Archive Collection");
        res.set("FileDescription", "Nitrome Archive Collection");
        res.set("OriginalFilename", "Nitrome Archive Collection.exe");
        res.set("InternalName", "Nitrome Archive Collection");
        res.compile()
            .expect("No se pudo compilar el recurso de icono de Windows");
    }
}
