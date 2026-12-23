//! The command line: `import <game> <output>` and `check <game>`.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

use crate::archive_limits::{
    ArchiveLimits, BYTES_PER_MEGABYTE, DEFAULT_ENTRY_LIMIT, DEFAULT_RATIO_LIMIT, DEFAULT_SIZE_LIMIT_MEGABYTES,
};

/// Turns a M.U.G.E.N game, a folder or a .zip, .7z or .rar archive, into a new folder
/// retro-mugen can play: `retro-mugen-packer import <game> <output>` does it all.
///
/// retro-mugen reads paths with their case exact, as Linux, Android and web servers do, while
/// games made on Windows often spell a file `Hero.def` where it is stored as `HERO.DEF`. The
/// import copies the game's data files into a new folder and makes every file reference name
/// its file exactly: what differs is renamed to lowercase, and references are written again to
/// the final names. It then writes the select cache, which loads the select and versus screens
/// faster, and names it in the motif. The input is never changed, and nothing shipped with a
/// game is run.
#[derive(Parser, Debug)]
#[command(name = "retro-mugen-packer", version)]
pub struct CommandLine {
    #[command(subcommand)]
    pub command: PackerCommand,
}

#[derive(Subcommand, Debug)]
pub enum PackerCommand {
    /// Writes a new folder, ready for retro-mugen, from a game folder or archive, with its select
    /// cache.
    ///
    /// The output folder must not exist yet, or be empty. A summary is printed, and the full
    /// report is written to the output as retro-mugen-packer-report.txt. Exit status: 0 when the
    /// game is ready, 1 when problems remain (see the report), 2 when the input can't be used.
    Import {
        /// The game: a folder, or a .zip, .7z or .rar archive.
        game: PathBuf,
        /// The new folder to write.
        output: PathBuf,
        #[command(flatten)]
        options: GameOptions,
    },
    /// Plans the import without writing anything, and prints the full report.
    ///
    /// It doesn't try the select cache or data/online.manifest, which import works out from the
    /// folder it writes. Exit status as for import.
    Check {
        /// The game: a folder, or a .zip, .7z or .rar archive.
        game: PathBuf,
        #[command(flatten)]
        options: GameOptions,
    },
    /// Writes the select cache of a folder already prepared again, after its select.def was
    /// edited or characters were added by hand.
    ///
    /// The one command that writes into an existing folder: the cache, the select.cache key in
    /// the motif's [Files] when it lacks it, and data/online.manifest, worked out again.
    /// Exit status: 0 both written, 1 one not written (the message says why), 2 not a folder.
    SelectCache {
        /// The prepared game folder: the one holding data/mugen.cfg.
        folder: PathBuf,
    },
}

#[derive(Args, Debug)]
pub struct GameOptions {
    /// The game folder to use when the input holds several: its path in the input, as the
    /// message listing them writes it.
    #[arg(long, value_name = "PATH")]
    pub root: Option<String>,
    /// The most an archive may unpack to, in megabytes.
    #[arg(long, value_name = "MEGABYTES", default_value_t = DEFAULT_SIZE_LIMIT_MEGABYTES)]
    pub size_limit: u64,
    /// The most entries the input may hold.
    #[arg(long, value_name = "COUNT", default_value_t = DEFAULT_ENTRY_LIMIT)]
    pub entry_limit: u64,
    /// The most an archive may unpack to for each of its own bytes.
    #[arg(long, value_name = "RATIO", default_value_t = DEFAULT_RATIO_LIMIT)]
    pub ratio_limit: u64,
}

impl GameOptions {
    pub fn limits(&self) -> ArchiveLimits {
        ArchiveLimits {
            most_bytes: self.size_limit.saturating_mul(BYTES_PER_MEGABYTE),
            most_entries: self.entry_limit,
            most_ratio: self.ratio_limit,
        }
    }
}
