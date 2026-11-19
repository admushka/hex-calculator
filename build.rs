fn main() {
    println!("cargo:rerun-if-changed=assets\\hex-calculator.ico");
    winresource::WindowsResource::new()
        .set_icon("assets\\hex-calculator.ico")
        .set("ProductName", "Hex Calculator")
        .set("FileDescription", "Hex Calculator")
        .compile()
        .expect("Cannot embed the application icon");
}
