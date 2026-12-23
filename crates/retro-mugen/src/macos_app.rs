//! Opening `retro-mugen.app` from the Finder.
//!
//! Without `--content`, the program plays the game in the folder it was started from. A terminal
//! and Windows' Explorer start it from the player's folder, but the Finder starts every app from
//! `/`. The app then plays the game whose folder it is in, as `retro-mugen.exe` does.

use std::path::{Path, PathBuf};

/// Moves to the folder that holds the app, when the Finder started it.
pub fn play_the_game_beside_the_app() -> anyhow::Result<()> {
    if std::env::current_dir()? != Path::new("/") {
        return Ok(());
    }
    if let Some(folder) = folder_with_the_app(&std::env::current_exe()?) {
        std::env::set_current_dir(folder)?;
    }
    Ok(())
}

/// The folder that holds the app `program` is in: `<folder>/<name>.app/Contents/MacOS/<program>`.
/// `None` for a program outside an app.
fn folder_with_the_app(program: &Path) -> Option<PathBuf> {
    let inside = program.parent()?;
    let app = inside.parent()?.parent()?;
    (inside.ends_with("Contents/MacOS") && app.extension()? == "app")
        .then(|| app.parent().map(Path::to_path_buf))
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_plays_the_game_around_it() {
        let folder = |program: &str| folder_with_the_app(Path::new(program));
        assert_eq!(
            folder("/Games/My Game/retro-mugen.app/Contents/MacOS/retro-mugen"),
            Some("/Games/My Game".into())
        );
        assert_eq!(folder("/Games/My Game/retro-mugen"), None);
        assert_eq!(folder("/Games/build/Contents/MacOS/retro-mugen"), None);
        assert_eq!(folder("/retro-mugen"), None);
    }
}
