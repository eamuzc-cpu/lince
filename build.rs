// Incrusta el ícono del lince (recurso «1») en el .exe.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/favicon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut recurso = winresource::WindowsResource::new();
    recurso.set_icon("assets/favicon.ico").set("FileDescription", "Lince").set("ProductName", "Lince");
    if let Err(e) = recurso.compile() {
        panic!("no se pudo incrustar el ícono: {e}");
    }
}
