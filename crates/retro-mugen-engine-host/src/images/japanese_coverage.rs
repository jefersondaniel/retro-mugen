//! Which characters the bundled Japanese face may draw, known without the face: the web build
//! fetches the face only for text that needs it, and must decide that before it has it.
//!
//! The table holds every character the face draws, with the gaps of up to
//! [`MERGED_GAP`] characters between them: 335 ranges instead of 5,258, and 25,515 characters
//! instead of 11,741. A character in a gap only fetches the face for nothing, and still draws
//! the missing glyph; no character the face draws is left out. It is made from the face by
//! `the_table_lists_what_the_face_draws`, which checks it on every native test run;
//! `REGENERATE_JAPANESE_COVERAGE=1` rewrites it after a new face.

/// The widest run of characters the face doesn't draw that the table still includes: kanji
/// are scattered through their blocks, and listing each run exactly would take 42 KB of
/// program instead of 3 KB.
#[cfg(any(test, doc))]
const MERGED_GAP: u32 = 32;

/// Characters a face may draw, from `first` to `last`, both included.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct CharacterRange {
    pub(crate) first: u32,
    pub(crate) last: u32,
}

mod table;

use table::JAPANESE_FACE_CHARACTERS;

/// Whether the bundled Japanese face may draw `character`: a binary search of a few hundred
/// ranges, done once for each text, not each frame.
pub(crate) fn japanese_face_may_draw(character: char) -> bool {
    let code = u32::from(character);
    let after = JAPANESE_FACE_CHARACTERS.partition_point(|range| range.first <= code);
    after > 0 && code <= JAPANESE_FACE_CHARACTERS[after - 1].last
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::fmt::Write;

    use super::*;
    use crate::images::bundled_faces::japanese_face;

    /// The ranges of characters `draws` says yes to, in order, with gaps of up to
    /// [`MERGED_GAP`] between them filled.
    fn ranges(draws: impl Fn(char) -> bool) -> Vec<CharacterRange> {
        let mut ranges: Vec<CharacterRange> = Vec::new();
        for character in (0..=u32::from(char::MAX)).filter_map(char::from_u32) {
            if !draws(character) {
                continue;
            }
            let code = u32::from(character);
            match ranges.last_mut() {
                Some(range) if code - range.last <= MERGED_GAP + 1 => range.last = code,
                _ => ranges.push(CharacterRange {
                    first: code,
                    last: code,
                }),
            }
        }
        ranges
    }

    fn table_source(ranges: &[CharacterRange]) -> String {
        let mut source = String::from(
            "//! Generated from the bundled Japanese face by `japanese_coverage.rs`; don't edit.\n\n\
             use super::CharacterRange;\n\n\
             /// The characters the face draws, in order.\n\
             #[rustfmt::skip]\n\
             pub(super) const JAPANESE_FACE_CHARACTERS: &[CharacterRange] = &[\n",
        );
        for range in ranges {
            writeln!(
                source,
                "    CharacterRange {{ first: 0x{:X}, last: 0x{:X} }},",
                range.first, range.last
            )
            .unwrap();
        }
        source.push_str("];\n");
        source
    }

    #[test]
    fn the_table_lists_what_the_face_draws() {
        let face = japanese_face();
        let expected = ranges(|character| face.has_glyph(character));
        if std::env::var_os("REGENERATE_JAPANESE_COVERAGE").is_some() {
            let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/images/japanese_coverage/table.rs");
            std::fs::write(path, table_source(&expected)).unwrap();
            return;
        }
        assert_eq!(
            JAPANESE_FACE_CHARACTERS, expected,
            "run with REGENERATE_JAPANESE_COVERAGE=1 to rewrite the table"
        );
    }

    #[test]
    fn kana_and_kanji_are_drawn_and_emoji_are_not() {
        for character in ['あ', 'ア', '漢', '字', 'ー', '。', 'Ａ'] {
            assert!(japanese_face_may_draw(character), "{character:?}");
        }
        for character in ['😀', '\u{E000}', '\u{10FFFF}'] {
            assert!(!japanese_face_may_draw(character), "{character:?}");
        }
    }
}
