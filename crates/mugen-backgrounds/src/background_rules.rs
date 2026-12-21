//! [`StageVersion`]: the release a stage says it is for, and [`BackgroundRules`]: which rules its
//! background follows.

use mugen_text::{TextSection, ValueSource};

/// The `mugenversion`s whose stages follow today's rules. Follows Ikemen-GO.
const CURRENT_VERSIONS: [StageVersion; 2] = [StageVersion { major: 1, minor: 0 }, StageVersion::V1_1];
/// What separates the parts of a written `mugenversion`.
const VERSION_SEPARATOR: char = '.';

/// Which rules a stage's background follows: WinMUGEN's for a stage older than 1.0, which is one
/// whose `[Info] mugenversion` isn't 1.0 or 1.1 ([`BackgroundRules::of_info`]), today's
/// otherwise. They differ only in how the camera scrolls the background; its elements are read
/// alike by both, `trans = none` included ([`Transparency`](crate::Transparency)).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum BackgroundRules {
    /// The camera scrolls the background by where it is exactly.
    #[default]
    Current,
    /// The camera scrolls the background only by whole units of the background's coordinates.
    Older,
}

impl BackgroundRules {
    /// The rules of the stage whose `[Info]` is `info`, from its `mugenversion`: today's for 1.0
    /// and 1.1, an older stage's for anything else, a version not written included. Follows
    /// Ikemen-GO.
    pub fn of_info(info: &TextSection) -> Self {
        match StageVersion::of_info(info) {
            Some(version) if CURRENT_VERSIONS.contains(&version) => Self::Current,
            _ => Self::Older,
        }
    }
}

/// A `mugenversion` read as a version: `1.1` is 1 and 1.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StageVersion {
    major: u16,
    minor: u16,
}

impl StageVersion {
    pub const V1_1: Self = Self { major: 1, minor: 1 };

    /// The version an `[Info] mugenversion` says, read as its first two parts split at dots, each
    /// a whole number: `1.1` is 1 and 1, and `1` alone is 1 and 0. Parts after the second are left
    /// unread. `None` when it isn't written, or a part read isn't a whole number, as in
    /// `2002,02,14`. Follows Ikemen-GO.
    pub fn of_info(info: &TextSection) -> Option<Self> {
        let mut parts = info.raw("mugenversion")?.split(VERSION_SEPARATOR).map(str::trim);
        let major = whole_number(parts.next()?)?;
        let minor = parts.next().map_or(Some(0), whole_number)?;
        Some(Self { major, minor })
    }
}

/// A part of a written version: digits alone, no sign.
fn whole_number(part: &str) -> Option<u16> {
    part.bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| part.parse().ok())
        .flatten()
}
