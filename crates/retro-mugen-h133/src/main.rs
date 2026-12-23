//! retro-mugen for devices with an Allwinner H133, such as HDMI game sticks. They have no graphics
//! processor and no window system, so the program runs on the engine's host for them: the
//! processor draws the game and the device's display engine shows it.
//!
//! Usage: `retro-mugen-h133 <game folder>`, the folder that holds `data/`; without it, the folder
//! the program is started from. Holding Select and Start for a second quits.
//!
//! The devices' own C library is too old to link with, so the program is built with none needed:
//! the `h133` job of `.github/workflows/compile-programs.yml` has the build.

#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    engine_sunxi::run::<retro_mugen::RetroMugen>()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("retro-mugen-h133 runs only on Linux, on a device with an Allwinner H133");
    std::process::exit(1);
}
