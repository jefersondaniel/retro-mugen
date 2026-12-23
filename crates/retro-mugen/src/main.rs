#[cfg(not(target_os = "macos"))]
engine::run!(retro_mugen::RetroMugen);

#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    macos_app::play_the_game_beside_the_app()?;
    program::start()
}

/// The engine's own `main`, for the one above to call.
#[cfg(target_os = "macos")]
mod program {
    engine::run!(retro_mugen::RetroMugen);

    pub fn start() -> anyhow::Result<()> {
        main()
    }
}

#[cfg(any(target_os = "macos", test))]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod macos_app;
