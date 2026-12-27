//! Puts the icon, and the name and version its properties show, into the Windows program, and
//! gives it the stack it needs.

/// The main thread's stack in the Windows program: 8 MiB, what Linux and macOS give. Windows
/// takes the size from the program itself, 1 MiB unless told otherwise, so a depth of calls that
/// is fine elsewhere would end the game there. It costs address space, not memory, until used.
const WINDOWS_STACK_BYTES: u32 = 8 * 1024 * 1024;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=icons/retro-mugen.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    let option = match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
        Ok("msvc") => "/STACK:",
        _ => "-Wl,--stack,",
    };
    println!("cargo:rustc-link-arg-bins={option}{WINDOWS_STACK_BYTES}");
    winresource::WindowsResource::new()
        .set_icon("icons/retro-mugen.ico")
        .set("ProductName", "retro-mugen")
        .set("FileDescription", "retro-mugen")
        .compile()
        .expect("the Windows program needs its icon");
}
