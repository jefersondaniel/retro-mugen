//! The game content a test plays: the folder `RETRO_MUGEN_CONTENT` names. A test that needs it
//! is skipped without it, unless `RETRO_MUGEN_REQUIRE_CONTENT` is set: then it fails, so that a run
//! meant to play the content can't pass by skipping it.

use std::path::PathBuf;

/// The folder `RETRO_MUGEN_CONTENT` names, or `None` for a test to skip. Panics when the content is
/// required and not given.
pub fn given() -> Option<PathBuf> {
    let content = std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from);
    if content.is_none() && std::env::var_os("RETRO_MUGEN_REQUIRE_CONTENT").is_some() {
        panic!("RETRO_MUGEN_REQUIRE_CONTENT is set and RETRO_MUGEN_CONTENT is not: this test needs the content");
    }
    content
}
