//! Makes a select cache for a M.U.G.E.N content folder: a faster way to load the select and
//! versus screens, which the game works the same without.
//!
//! ```text
//! cargo run -p mugen-screens --example write_select_cache -- <content folder> <select cache>
//! ```
//!
//! It reads `data/mugen.cfg` for the motif and the language, the motif's `select.def`, every
//! character's `.def`, and the portraits of each one's sprite file, as the game finds them, and
//! writes the cache to `<select cache>`. Nothing in the content folder is changed. To use it,
//! put it beside the motif and add `select.cache = select.cache` to the motif's `[Files]`.
//!
//! [`select_cache_from_folder`] is [`make_game_select_cache`] on a folder. The project's tool for
//! this is `retro-mugen-packer`, whose `import` writes the cache and names it in the motif; this
//! example is the smallest way to make one, and the tests make theirs with it.

use std::path::{Path, PathBuf};

use mugen_screens::{make_game_select_cache, GameSelectCache};

/// Makes the select cache of the game in `content`, as its `mugen.cfg` sets it up.
pub fn select_cache_from_folder(content: &Path) -> Result<GameSelectCache, String> {
    make_game_select_cache(&mut |path| std::fs::read(content.join(path)).ok())
}

fn main() {
    let mut arguments = std::env::args_os().skip(1).map(PathBuf::from);
    let (Some(content), Some(output)) = (arguments.next(), arguments.next()) else {
        eprintln!("usage: write_select_cache <content folder> <select cache>");
        std::process::exit(2);
    };
    match select_cache_from_folder(&content) {
        Ok(cache) => {
            for reason in &cache.left_out {
                eprintln!("left out: {reason}");
            }
            if let Err(error) = std::fs::write(&output, &cache.bytes) {
                eprintln!("{}: {error}", output.display());
                std::process::exit(1);
            }
            println!(
                "{}: {} characters, {} bytes",
                output.display(),
                cache.characters,
                cache.bytes.len()
            );
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
