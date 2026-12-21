//! Which bundled face draws a TrueType font the content doesn't have, chosen by the name of
//! the file it asks for.
//!
//! The documentation says a font that isn't there is looked for in the Windows font folder
//! (`fonts.html`), so content names the fonts every Windows has. Each of those this program knows
//! has a free face of the same purpose; any other name gets Liberation Sans, a sans face like most
//! game text. The table lists only names found in content.

/// A TrueType face this program ships (`fonts/README.md`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BundledFace {
    /// Liberation Sans: Latin, Greek and Cyrillic letters as wide as Arial's.
    LiberationSans,
    /// BIZ UDGothic: Japanese kana and kanji, and Latin letters, as MS Gothic has.
    BizUdGothic,
}

impl BundledFace {
    /// Its name, for messages.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::LiberationSans => "Liberation Sans",
            Self::BizUdGothic => "BIZ UDGothic",
        }
    }
}

/// A Windows font content names, and the face that stands in for it.
struct Substitute {
    /// The font's file name in the Windows font folder, in lower case.
    file_name: &'static str,
    face: BundledFace,
}

/// The Windows fonts content asks for: stock 1.1 names `arial.ttf` and `msgothic.ttc`, and no
/// other name was found in the content tested.
const SUBSTITUTES: &[Substitute] = &[
    Substitute {
        file_name: "arial.ttf",
        face: BundledFace::LiberationSans,
    },
    Substitute {
        file_name: "msgothic.ttc",
        face: BundledFace::BizUdGothic,
    },
];

/// The face that draws a font whose file, `path` as the content names it, the content doesn't
/// have: the one standing in for its file name, else Liberation Sans. Windows ignores case in
/// file names, so the name is matched ignoring ASCII case; this only picks a substitute, and
/// never changes how content files are looked for.
pub(crate) fn substitute_for(path: &str) -> BundledFace {
    let file_name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    SUBSTITUTES
        .iter()
        .find(|substitute| substitute.file_name.eq_ignore_ascii_case(file_name))
        .map_or(BundledFace::LiberationSans, |substitute| substitute.face)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_windows_fonts_get_their_own_substitutes() {
        assert_eq!(substitute_for("font/arial.ttf"), BundledFace::LiberationSans);
        assert_eq!(substitute_for("font/msgothic.ttc"), BundledFace::BizUdGothic);
    }

    #[test]
    fn names_are_matched_by_file_name_whatever_their_case_or_folder() {
        assert_eq!(substitute_for("data/MSGothic.TTC"), BundledFace::BizUdGothic);
        assert_eq!(substitute_for("msgothic.ttc"), BundledFace::BizUdGothic);
        assert_eq!(substitute_for("font\\Arial.ttf"), BundledFace::LiberationSans);
    }

    #[test]
    fn unknown_names_get_the_sans_face() {
        assert_eq!(substitute_for("font/verdana.ttf"), BundledFace::LiberationSans);
        assert_eq!(substitute_for("font/msgothic.ttf.bak"), BundledFace::LiberationSans);
        assert_eq!(substitute_for(""), BundledFace::LiberationSans);
    }
}
