fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("icon.ico")
            .set("ProductName", "Top Island")
            .set("FileDescription", "Top Island")
            .compile()
            .expect("compile resources");
    }
}
