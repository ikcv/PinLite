fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/PinLite.ico");
        winresource::WindowsResource::new()
            .set_icon("assets/PinLite.ico")
            .set("FileDescription", "PinLite")
            .set("ProductName", "PinLite")
            .compile()
            .expect("embed PinLite icon");
    }
}
