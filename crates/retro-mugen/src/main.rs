// A libretro core has no `main` of its own to wrap.
#[cfg(any(not(target_os = "macos"), feature = "libretro"))]
engine::run!(retro_mugen::RetroMugen);

#[cfg(all(target_os = "macos", not(feature = "libretro")))]
fn main() -> anyhow::Result<()> {
    macos_app::play_the_game_beside_the_app()?;
    program::start()
}

/// The engine's own `main`, for the one above to call.
#[cfg(all(target_os = "macos", not(feature = "libretro")))]
mod program {
    engine::run!(retro_mugen::RetroMugen);

    pub fn start() -> anyhow::Result<()> {
        main()
    }
}

#[cfg(any(all(target_os = "macos", not(feature = "libretro")), test))]
#[cfg_attr(any(not(target_os = "macos"), feature = "libretro"), allow(dead_code))]
mod macos_app;
