//! Puts the icon and the name into the program file, where Windows looks for them.

fn main() {
    println!("cargo::rerun-if-changed=../../assets/brand/melofy.ico");
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../../assets/brand/melofy.ico");
        resource.set("ProductName", "Melofy");
        resource.set("FileDescription", "Melofy, demonstration");
        resource.compile().expect("windres can write the icon into the program");
    }
}
