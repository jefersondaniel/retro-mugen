//! [`wrap_text_into`]: breaking a text into lines that fit a room.

use crate::layout::drawn_character_width;
use crate::FontFile;

/// What breaks a text into lines, whether wrapped or not.
pub(crate) const LINE_BREAK: char = '\n';

/// How a text is broken into lines that fit a room.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TextWrap {
    /// Lines break only where the text does.
    #[default]
    None,
    /// At any character. Follows Ikemen-GO, which wraps as [`TextWrap::Words`] does with every
    /// character but a space or a tab a word of its own: a line breaks before any of them, a run of
    /// spaces and tabs is never split, and the spaces at a break are left out. Every line keeps a
    /// character.
    Characters,
    /// Between words. Follows Ikemen-GO: a word goes to the next line when the line so far, the
    /// spaces after it and the word are wider than the room, and the spaces at a break are left
    /// out. A word is never split, so one wider than the room takes a line of its own, and every
    /// line keeps a word.
    Words,
}

/// How the lines being wrapped are measured: a bitmap font's a letter at a time, a TrueType font's
/// a whole line at a time. Follows Ikemen-GO in breaking every kind of font's lines alike.
pub trait LineMeasure {
    /// Starts measuring a new line.
    fn start_line(&mut self);
    /// The width of `line`, the line so far, whose last letter is `letter`. It is asked about
    /// each letter of a line in turn, from its first.
    fn width_with(&mut self, line: &str, letter: char) -> f32;
}

/// A bitmap font's lines written in a colour bank, measured as
/// [`measure_line`](crate::measure_line) measures them but with the glyphs that bank draws
/// ([`drawn_character_width`](crate::drawn_character_width)): a sprite-bank font's bank its own
/// group's, whose letters can be wider or narrower than group 0's. Follows Ikemen-GO, which
/// measures a line it wraps in the text's bank.
pub struct BitmapLineMeasure<'a> {
    font: &'a FontFile,
    /// The colour bank the lines are written in.
    bank: i32,
    /// The letters measured so far that take room, each with the spacing after it.
    width_before: f32,
    /// The width of the line so far.
    width: f32,
}

impl<'a> BitmapLineMeasure<'a> {
    /// Measures `font`'s lines written in colour bank `bank`.
    pub fn new(font: &'a FontFile, bank: i32) -> Self {
        Self {
            font,
            bank,
            width_before: 0.0,
            width: 0.0,
        }
    }
}

impl LineMeasure for BitmapLineMeasure<'_> {
    fn start_line(&mut self) {
        self.width_before = 0.0;
        self.width = 0.0;
    }

    /// A letter adds its width as [`measure_line`](crate::measure_line) counts it, a carriage
    /// return too, with the glyph its bank draws it with.
    fn width_with(&mut self, _line: &str, letter: char) -> f32 {
        let spacing = self.font.spacing.x as f32;
        let letter_width = drawn_character_width(self.font, self.bank, letter);
        if letter_width + spacing > 0.0 {
            self.width = self.width_before + letter_width;
            self.width_before += letter_width + spacing;
        } else {
            self.width = self.width_before;
        }
        self.width
    }
}

/// A font whose lines are measured whole, as a TrueType font's are.
pub struct PrefixLineMeasure<F> {
    measure: F,
}

impl<F: FnMut(&str) -> f32> PrefixLineMeasure<F> {
    pub fn new(measure: F) -> Self {
        Self { measure }
    }
}

impl<F: FnMut(&str) -> f32> LineMeasure for PrefixLineMeasure<F> {
    fn start_line(&mut self) {}

    fn width_with(&mut self, line: &str, _letter: char) -> f32 {
        (self.measure)(line)
    }
}

/// Writes `text` into `wrapped` with line breaks put in so each line fits `room`, as `measure`
/// measures it and as `wrap` says. The text's own line breaks stay, but those at the end of a
/// wrapped text, which are left out, so it has no empty line after its last. A text that isn't
/// wrapped keeps all its lines. Follows Ikemen-GO, which trims the line breaks at the end of a text
/// it wraps. `wrapped` is cleared first and keeps its room.
pub fn wrap_text_into(text: &str, room: f32, wrap: TextWrap, measure: &mut impl LineMeasure, wrapped: &mut String) {
    wrapped.clear();
    for (index, paragraph) in text.split(LINE_BREAK).enumerate() {
        if index > 0 {
            wrapped.push(LINE_BREAK);
        }
        measure.start_line();
        match wrap {
            TextWrap::None => wrapped.push_str(paragraph),
            TextWrap::Characters => wrap_words(paragraph, room, WordEnd::AfterEveryCharacter, measure, wrapped),
            TextWrap::Words => wrap_words(paragraph, room, WordEnd::AtSpaces, measure, wrapped),
        }
    }
    if wrap != TextWrap::None {
        let kept = wrapped.trim_end_matches(LINE_BREAK).len();
        wrapped.truncate(kept);
    }
}

/// Where a word ends, for [`wrap_words`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum WordEnd {
    /// At the spaces after it, as [`TextWrap::Words`] wraps.
    AtSpaces,
    /// After each of its characters too, so each is a word, as [`TextWrap::Characters`] wraps.
    AfterEveryCharacter,
}

/// Writes `paragraph`, a text without line breaks, broken between words so each line fits
/// `room`, as [`TextWrap::Words`] says, a word ending where `word_end` says.
fn wrap_words(paragraph: &str, room: f32, word_end: WordEnd, measure: &mut impl LineMeasure, wrapped: &mut String) {
    let mut line_start = 0;
    // Where the line's last word ends, `None` while it has none.
    let mut line_end: Option<usize> = None;
    let mut word_start = None;
    for (index, letter) in paragraph.char_indices().chain([(paragraph.len(), ' ')]) {
        let space = is_space(letter);
        let ends_word = space || word_end == WordEnd::AfterEveryCharacter;
        if let Some(start) = word_start.filter(|_| ends_word) {
            word_start = None;
            // The line so far, the spaces after it and the word, measured a letter at a time.
            let mut width = 0.0;
            let measured_from = line_end.unwrap_or(line_start);
            for (offset, measured) in paragraph[measured_from..index].char_indices() {
                let end = measured_from + offset + measured.len_utf8();
                width = measure.width_with(&paragraph[line_start..end], measured);
            }
            if let Some(end) = line_end.filter(|_| width > room) {
                wrapped.push_str(&paragraph[line_start..end]);
                wrapped.push(LINE_BREAK);
                line_start = start;
                measure.start_line();
                for (offset, measured) in paragraph[start..index].char_indices() {
                    let end = start + offset + measured.len_utf8();
                    measure.width_with(&paragraph[line_start..end], measured);
                }
            }
            line_end = Some(index);
        }
        if !space && word_start.is_none() {
            word_start = Some(index);
        }
    }
    // What is left: the last word, and the spaces after it, which stay.
    wrapped.push_str(&paragraph[line_start..]);
}

/// Whether `letter` is a space between words: a space or a tab. Follows Ikemen-GO, which breaks
/// lines only at those, so a hyphen is part of its word.
pub(crate) fn is_space(letter: char) -> bool {
    matches!(letter, ' ' | '\t')
}

#[cfg(test)]
mod tests {
    use mugen_geometry::{IVec2, Size};

    use super::*;
    use crate::test_font::{font_of_widths, with_sprite_bank};

    /// The bank a text is written in unless it chooses another.
    const FIRST_BANK: i32 = 0;

    #[test]
    fn a_sprite_bank_fonts_line_is_measured_with_the_glyphs_of_its_bank() {
        // "A" 5 wide in group 0 and 7 in group 2, a space 2, spacing 1: "A A" is 5 + 1 + 2 + 1 + 5
        // = 14 in bank 0, and 7 + 1 + 2 + 1 + 7 = 18 in bank 2.
        let group_zero = || font_of_widths(Size::new(2, 1), IVec2::new(1, 0), IVec2::ZERO, &[('A', 5)]);
        let font = with_sprite_bank(group_zero(), 2, &[('A', 7)]);
        let mut wrapped = String::new();
        let mut wrap = |font: &FontFile, bank: i32, room: f32| {
            let mut measure = BitmapLineMeasure::new(font, bank);
            wrap_text_into("A A", room, TextWrap::Words, &mut measure, &mut wrapped);
            wrapped.clone()
        };
        assert_eq!(wrap(&font, FIRST_BANK, 14.0), "A A");
        assert_eq!(wrap(&font, 2, 14.0), "A\nA", "its bank's letters are wider");
        assert_eq!(wrap(&font, 2, 18.0), "A A");
        // A bank without a group draws a cell for each letter: 2 + 1 + 2 + 1 + 2 = 8.
        assert_eq!(wrap(&font, 3, 8.0), "A A");
        assert_eq!(wrap(&font, 3, 7.0), "A\nA");
        // A palette-bank font's banks change only its colours.
        assert_eq!(wrap(&group_zero(), 2, 14.0), "A A");
    }

    /// `text` wrapped in `room`, each letter 1 wide.
    fn wrapped(text: &str, room: f32, wrap: TextWrap) -> String {
        let mut measure = PrefixLineMeasure::new(|line: &str| line.chars().count() as f32);
        let mut wrapped = String::from("left over");
        wrap_text_into(text, room, wrap, &mut measure, &mut wrapped);
        wrapped
    }

    /// A bitmap font whose letters are 1 wide and its space 1, with no spacing: as [`wrapped`]
    /// measures.
    fn one_wide_font() -> FontFile {
        let letters: Vec<(char, u32)> = ('!'..='~').map(|letter| (letter, 1)).collect();
        font_of_widths(Size::new(1, 1), IVec2::ZERO, IVec2::ZERO, &letters)
    }

    #[test]
    fn words_wrap_between_spaces_but_not_at_hyphens() {
        assert_eq!(wrapped("one two three", 7.0, TextWrap::Words), "one two\nthree");
        assert_eq!(wrapped("one two three", 13.0, TextWrap::Words), "one two three");
        assert_eq!(
            wrapped("well-known names", 12.0, TextWrap::Words),
            "well-known\nnames",
            "a hyphen is part of its word"
        );
        assert_eq!(
            wrapped("one\ttwo", 5.0, TextWrap::Words),
            "one\ntwo",
            "a tab is a space"
        );
        assert_eq!(
            wrapped("one two\nthree four", 9.0, TextWrap::Words),
            "one two\nthree\nfour",
            "the text's own line breaks stay"
        );
    }

    #[test]
    fn the_spaces_at_a_break_go_and_the_others_stay() {
        assert_eq!(wrapped("one   two", 5.0, TextWrap::Words), "one\ntwo");
        assert_eq!(
            wrapped("  one two  ", 6.0, TextWrap::Words),
            "  one\ntwo  ",
            "leading and trailing spaces stay"
        );
        assert_eq!(wrapped("one  \ntwo", 3.0, TextWrap::Words), "one  \ntwo");
    }

    #[test]
    fn a_word_wider_than_the_room_stays_whole() {
        assert_eq!(wrapped("a wonderful day", 4.0, TextWrap::Words), "a\nwonderful\nday");
        assert_eq!(wrapped("wonderful", 4.0, TextWrap::Words), "wonderful");
    }

    #[test]
    fn a_bitmap_font_and_a_truetype_font_break_alike() {
        let font = one_wide_font();
        for text in [
            "one two three",
            "a wonderful day",
            "one-two three-four",
            "  a  b  ",
            "one   two  three",
        ] {
            for room in [0.0, 3.0, 5.0, 8.0] {
                for wrap in [TextWrap::Words, TextWrap::Characters] {
                    let mut bitmap = String::new();
                    wrap_text_into(
                        text,
                        room,
                        wrap,
                        &mut BitmapLineMeasure::new(&font, FIRST_BANK),
                        &mut bitmap,
                    );
                    assert_eq!(bitmap, wrapped(text, room, wrap), "{text:?} in {room} by {wrap:?}");
                }
            }
        }
    }

    #[test]
    fn a_bitmap_line_is_measured_with_the_fonts_spacing() {
        // "A" 3 wide, a space 2, spacing 1: "A A" is 3 + 1 + 2 + 1 + 3 = 10.
        let font = font_of_widths(Size::new(2, 1), IVec2::new(1, 0), IVec2::ZERO, &[('A', 3)]);
        let mut wrapped = String::new();
        let mut wrap = |room: f32| {
            wrap_text_into(
                "A A",
                room,
                TextWrap::Words,
                &mut BitmapLineMeasure::new(&font, FIRST_BANK),
                &mut wrapped,
            );
            wrapped.clone()
        };
        assert_eq!(wrap(10.0), "A A");
        assert_eq!(wrap(9.0), "A\nA");
    }

    #[test]
    fn a_carriage_return_takes_a_spaces_room_and_is_no_space() {
        // "A" 3 wide, a space and a carriage return without a glyph 2, spacing 1.
        let font = font_of_widths(Size::new(2, 1), IVec2::new(1, 0), IVec2::ZERO, &[('A', 3)]);
        let mut wrapped = String::new();
        let mut wrap = |text: &str, room: f32, wrap: TextWrap| {
            wrap_text_into(
                text,
                room,
                wrap,
                &mut BitmapLineMeasure::new(&font, FIRST_BANK),
                &mut wrapped,
            );
            wrapped.clone()
        };
        // "A\r A" is 3 + 1 + 2 + 1 + 2 + 1 + 3 = 13: the return counts, and doesn't part words.
        assert_eq!(wrap("A\r A", 13.0, TextWrap::Words), "A\r A");
        assert_eq!(wrap("A\r A", 12.0, TextWrap::Words), "A\r\nA");
        assert_eq!(wrap("A\rA", 8.0, TextWrap::Words), "A\rA", "one word, never split");
        assert_eq!(
            wrap("A\rA", 6.0, TextWrap::Characters),
            "A\r\nA",
            "a character of its own: 3 + 1 + 2 fits in 6"
        );
        assert_eq!(wrap("A\rA", 5.0, TextWrap::Characters), "A\n\r\nA");
        assert_eq!(
            wrap("A \rA", 5.0, TextWrap::Characters),
            "A\n\r\nA",
            "the space at a break goes, the return stays"
        );
    }

    #[test]
    fn characters_wrap_anywhere_but_in_spaces_and_none_never() {
        assert_eq!(wrapped("one two", 3.0, TextWrap::Characters), "one\ntwo");
        assert_eq!(
            wrapped("hello world", 8.0, TextWrap::Characters),
            "hello wo\nrld",
            "a word is split"
        );
        assert_eq!(
            wrapped("one   two", 4.0, TextWrap::Characters),
            "one\ntwo",
            "the spaces at a break go together"
        );
        assert_eq!(
            wrapped("one two", 4.0, TextWrap::Characters),
            "one\ntwo",
            "a line never ends in the spaces at a break"
        );
        assert_eq!(
            wrapped("  one two  ", 6.0, TextWrap::Characters),
            "  one\ntwo  ",
            "leading and trailing spaces stay"
        );
        assert_eq!(wrapped("abcdef\nab", 4.0, TextWrap::Characters), "abcd\nef\nab");
        assert_eq!(wrapped("one two\nthree", 1.0, TextWrap::None), "one two\nthree");
    }

    #[test]
    fn every_line_takes_a_character_however_little_room() {
        assert_eq!(
            wrapped("ab c", 0.0, TextWrap::Characters),
            "a\nb\nc",
            "a space makes no line"
        );
        assert_eq!(wrapped("ab c", 0.0, TextWrap::Words), "ab\nc", "a word each");
        assert_eq!(wrapped("", 0.0, TextWrap::Words), "");
        assert_eq!(
            wrapped("\n", 0.0, TextWrap::Characters),
            "",
            "a line break alone ends the text"
        );
    }

    #[test]
    fn a_wrapped_text_loses_the_line_breaks_at_its_end() {
        assert_eq!(
            wrapped("AB CD\n", 2.0, TextWrap::Words),
            "AB\nCD",
            "two lines, not three"
        );
        assert_eq!(wrapped("AB CD\n", 2.0, TextWrap::Characters), "AB\nCD");
        assert_eq!(wrapped("AB\n\n", 9.0, TextWrap::Words), "AB", "every one of them");
        assert_eq!(
            wrapped("AB\n\nCD\n", 9.0, TextWrap::Words),
            "AB\n\nCD",
            "those before its end stay"
        );
        assert_eq!(
            wrapped("AB CD\n", 2.0, TextWrap::None),
            "AB CD\n",
            "a text that isn't wrapped keeps its lines"
        );
    }
}
