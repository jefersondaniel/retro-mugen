//! Which files of a game are copied: those a reference reaches, and nothing else. A game folder
//! also holds what only M.U.G.E.N's own program needs and what nothing uses, its libraries'
//! notes, a motif the game doesn't pick, a character its select list doesn't name; none of it is
//! needed to play, so none of it is copied. Never a program, a script or a web page, which a
//! deny list keeps out whatever reaches them. Nothing shipped with a game is ever run.

use std::fmt;

/// The extensions of a game's files, which tell a file of the game nothing names
/// from one that was never the game's: definitions and settings (`def`, `cfg`),
/// states, commands and animations (`cns`, `st`, `cmd`, `air`), sprites, sounds and palettes
/// (`sff`, `snd`, `act`, `pcx`, `png`), fonts (`fnt`, `ttf`, `ttc`), music (`mp3`, `ogg`,
/// `wav`) and the `txt` files characters name as state files. A `cmd` file is a command file,
/// not a Windows script.
const DATA_EXTENSIONS: [&str; 18] = [
    "def", "cfg", "cns", "st", "cmd", "air", "sff", "snd", "act", "fnt", "ttf", "ttc", "mp3", "ogg", "wav", "txt",
    "pcx", "png",
];

/// What is never copied, even when a reference reaches it: programs, libraries, scripts,
/// installers, shortcuts and web pages, which Windows would run or open.
const DENIED_EXTENSIONS: [&str; 24] = [
    "exe", "dll", "bat", "com", "scr", "ps1", "psm1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "msi", "lnk", "hta",
    "html", "htm", "jar", "sh", "reg", "pif", "cpl", "url",
];

/// Whether a file is copied.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CopyDecision {
    Copy,
    Skip(SkipCause),
}

/// Why a file of the game folder isn't copied.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum SkipCause {
    /// A program, a script or a web page.
    Denied,
    /// A file M.U.G.E.N reads that nothing the game names reaches.
    NotNamed,
    /// No file M.U.G.E.N reads, and nothing names it.
    NotData,
    /// The import writes it itself: its report, or `data/online.manifest`.
    WrittenByTheImport,
}

impl fmt::Display for SkipCause {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Denied => "a program, a script or a web page: never copied",
            Self::NotNamed => "nothing the game names reaches it: not needed to play",
            Self::NotData => "not a file M.U.G.E.N reads, and nothing names it",
            Self::WrittenByTheImport => "written again by the import",
        })
    }
}

/// Whether the file whose name is `file_name` is copied; `referenced` when a reference reaches it.
pub fn copy_decision(file_name: &str, referenced: bool) -> CopyDecision {
    let extension = file_name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    if DENIED_EXTENSIONS.contains(&extension.as_str()) {
        CopyDecision::Skip(SkipCause::Denied)
    } else if referenced {
        CopyDecision::Copy
    } else if DATA_EXTENSIONS.contains(&extension.as_str()) {
        CopyDecision::Skip(SkipCause::NotNamed)
    } else {
        CopyDecision::Skip(SkipCause::NotData)
    }
}
