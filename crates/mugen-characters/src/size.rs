//! [`CharacterSize`]: the `[Size]` section of a character's constants.

use mugen_geometry::Vec2;
use mugen_text::{TextFile, ValueSource};

/// What `[Size]` says about how a character is drawn.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CharacterSize {
    /// `xscale` and `yscale`.
    pub scale: Vec2,
    /// `draw.offset`, in the character's coordinates.
    pub draw_offset: Vec2,
    /// `shadowoffset`, in the character's coordinates.
    pub shadow_offset: f32,
}

impl Default for CharacterSize {
    fn default() -> Self {
        Self {
            scale: Vec2::ONE,
            draw_offset: Vec2::ZERO,
            shadow_offset: 0.0,
        }
    }
}

/// `draw.offset` as `[Size]` writes it, with its fractions, and 0 for a part it doesn't write or
/// that holds no number. Follows Ikemen-GO, which reads both parts as decimal numbers, as
/// `Const(size.draw.offset.x)` and `Const(size.draw.offset.y)` read them here.
fn draw_offset_of(section: &mugen_text::TextSection) -> Vec2 {
    let written = section.list("draw.offset");
    let part = |index: usize| written.and_then(|list| list.float(index)).unwrap_or(0.0);
    Vec2::new(part(0), part(1))
}

impl CharacterSize {
    /// Reads it from a character's constants, `[<language>.Size]` in place of `[Size]` where the
    /// file has it. What is missing keeps its default.
    pub fn from_text(text: &TextFile, language: &str) -> Self {
        let section = text.localized_section_or_empty("Size", language);
        Self {
            scale: Vec2::new(section.get_or("xscale", 1.0), section.get_or("yscale", 1.0)),
            draw_offset: draw_offset_of(section),
            shadow_offset: section.get_or("shadowoffset", 0.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_what_changes_how_a_character_is_drawn() {
        let size = CharacterSize::from_text(
            &TextFile::parse(
                "[Size]\nxscale = .5\nyscale = 2\ndraw.offset = 3,-4\nshadowoffset = 6\n[State 0]\nxscale = 9\n",
            ),
            mugen_text::NO_LANGUAGE,
        );
        assert_eq!(size.scale, Vec2::new(0.5, 2.0));
        assert_eq!(size.draw_offset, Vec2::new(3.0, -4.0));
        assert_eq!(size.shadow_offset, 6.0);
    }

    #[test]
    fn a_draw_offset_keeps_its_fractions_and_a_missing_part_is_0() {
        let read = |text: &str| CharacterSize::from_text(&TextFile::parse(text), mugen_text::NO_LANGUAGE).draw_offset;
        assert_eq!(read("[Size]\ndraw.offset = 2.5, -1.25\n"), Vec2::new(2.5, -1.25));
        assert_eq!(read("[Size]\ndraw.offset = 3\n"), Vec2::new(3.0, 0.0));
        assert_eq!(read("[Size]\ndraw.offset = , 4\n"), Vec2::new(0.0, 4.0));
        assert_eq!(read("[Size]\n"), Vec2::ZERO);
    }

    #[test]
    fn a_language_section_replaces_the_whole_section() {
        let text = TextFile::parse("[Size]\nxscale = .5\nyscale = 2\n[ja.Size]\nxscale = .25\n");
        let size = CharacterSize::from_text(&text, "ja");
        assert_eq!(size.scale, Vec2::new(0.25, 1.0), "yscale is [ja.Size]'s default");
        assert_eq!(CharacterSize::from_text(&text, "en").scale, Vec2::new(0.5, 2.0));
    }

    #[test]
    fn nothing_written_changes_nothing() {
        assert_eq!(
            CharacterSize::from_text(&TextFile::parse(""), mugen_text::NO_LANGUAGE),
            CharacterSize::default()
        );
    }
}
