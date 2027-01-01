//! retro-mugen for the PlayStation Vita, on the engine's experimental host for it.
//!
//! The game's files are read from the memory card, from the folder [`CONTENT_FOLDER`], which must
//! hold `data/`; saved settings go to the memory card too. There is no online play: none of the
//! features that carry it is turned on.

/// Where players put their game.
#[cfg(target_os = "vita")]
const CONTENT_FOLDER: &str = "ux0:data/retro-mugen";

#[cfg(target_os = "vita")]
fn main() -> anyhow::Result<()> {
    engine_vita::run_from::<retro_mugen::RetroMugen>(CONTENT_FOLDER)
}

#[cfg(not(target_os = "vita"))]
fn main() {
    eprintln!("retro-mugen-vita runs only on a PlayStation Vita");
    std::process::exit(1);
}
