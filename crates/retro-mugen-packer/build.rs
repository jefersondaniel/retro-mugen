//! Puts the game's icon, and the name and version its properties show, into the Windows program.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../retro-mugen/icons/retro-mugen.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    winresource::WindowsResource::new()
        .set_icon("../retro-mugen/icons/retro-mugen.ico")
        .set("ProductName", "retro-mugen")
        .set("FileDescription", "retro-mugen packer")
        .compile()
        .expect("the Windows program needs its icon");
}
