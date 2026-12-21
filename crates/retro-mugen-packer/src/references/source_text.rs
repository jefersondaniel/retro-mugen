//! [`SourceText`]: a game file read for its references, its bytes kept as they are so a path can
//! be rewritten in place, and the helpers readers find sections and entries with.

use mugen_text::{TextFile, TextLine, TextSection};

use crate::content_tree::NodeId;
use crate::references::ByteSpan;

/// What comes between a language and a section's name: `[ja.Files]`.
const LANGUAGE_SEPARATOR: char = '.';

/// A file of the game, as read.
pub struct SourceText {
    pub node: NodeId,
    pub bytes: Vec<u8>,
    pub text: TextFile,
    /// Where each line starts in `bytes`.
    line_starts: Vec<usize>,
}

/// Where on a line the written path is looked for, so a value that also appears in a key or an
/// earlier field isn't taken for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SpanAnchor {
    LineStart,
    /// After the line's first `=`: the value of a `key = value` entry.
    AfterEquals,
    /// After the line's first `,`: a select list line's stage.
    AfterComma,
    /// The value of the select list row's parameter the engine's reader takes for
    /// `<parameter>`, such as its `music`: the last one written with a value.
    LastParameter(&'static str),
}

impl SourceText {
    pub fn new(node: NodeId, bytes: Vec<u8>) -> Self {
        let text = TextFile::from_bytes(&bytes);
        let line_starts = std::iter::once(0)
            .chain(
                bytes
                    .iter()
                    .enumerate()
                    .filter(|(_, &byte)| byte == b'\n')
                    .map(|(index, _)| index + 1),
            )
            .collect();
        Self {
            node,
            bytes,
            text,
            line_starts,
        }
    }

    /// The bytes of line `line` (from 1), without its line break.
    pub fn line_bytes(&self, line: u32) -> Option<&[u8]> {
        let index = usize::try_from(line).ok()?.checked_sub(1)?;
        let start = *self.line_starts.get(index)?;
        let end = self
            .line_starts
            .get(index + 1)
            .map_or(self.bytes.len(), |next| next - 1);
        Some(&self.bytes[start..end])
    }

    /// Where `line` starts in the file's bytes.
    pub fn line_start(&self, line: u32) -> Option<usize> {
        let index = usize::try_from(line).ok()?.checked_sub(1)?;
        self.line_starts.get(index).copied()
    }

    /// Where `written` is on `line`, looked for from `anchor`. `None` when the line's bytes don't
    /// hold it, as when the text isn't UTF-8.
    pub fn span_of(&self, line: u32, anchor: SpanAnchor, written: &str) -> Option<ByteSpan> {
        let bytes = self.line_bytes(line)?;
        let from = match anchor {
            SpanAnchor::LineStart => 0,
            SpanAnchor::AfterEquals => position(bytes, b"=", 0)? + 1,
            SpanAnchor::AfterComma => position(bytes, b",", 0)? + 1,
            SpanAnchor::LastParameter(parameter) => last_parameter_value(bytes, parameter)?,
        };
        let start = position(bytes, written.as_bytes(), from)?;
        Some(ByteSpan {
            start,
            end: start + written.len(),
        })
    }
}

/// The fields of a select list row that are never parameters: the character's name. The field
/// the stage is usually written in is no exception: holding `=`, it is a parameter.
const FIELDS_BEFORE_PARAMETERS: usize = 1;
/// What starts a comment, which ends a row's fields.
const COMMENT_START: u8 = b';';
/// What parts a row's fields: `kfm, stages/mybg.def, music = sound/song.mp3`.
const FIELD_SEPARATOR: u8 = b',';
/// What parts a parameter's name from its value, at its first one: `music = sound/song.mp3`.
const PARAMETER_SEPARATOR: u8 = b'=';

/// Where the value of the parameter of `row` that the engine's select list reader
/// ([`mugen_screens::SelectFile`]) takes for `parameter` begins, so the path written there can be
/// spelled again in place. As the reader reads a row: the fields before its comment, split at
/// each `,`; each field after the character's name holding `=` is a parameter, its name the
/// trimmed text before the first `=`, matched whole whatever its case; one whose value is blank
/// is passed over; and each one read replaces the one before it, so the last counts. `None`
/// when the row has no such parameter.
fn last_parameter_value(row: &[u8], parameter: &str) -> Option<usize> {
    let fields_end = position(row, &[COMMENT_START], 0).unwrap_or(row.len());
    let mut field_start = 0;
    let mut taken = None;
    for (index, field) in row[..fields_end].split(|&byte| byte == FIELD_SEPARATOR).enumerate() {
        let start = field_start;
        field_start += field.len() + 1;
        if index < FIELDS_BEFORE_PARAMETERS {
            continue;
        }
        let Some(separator) = position(field, &[PARAMETER_SEPARATOR], 0) else {
            continue;
        };
        // Read as the engine reads the file's text: bytes that aren't UTF-8 become replacement
        // characters, which are never blank.
        let name = String::from_utf8_lossy(&field[..separator]);
        let value = String::from_utf8_lossy(&field[separator + 1..]);
        if name.trim().eq_ignore_ascii_case(parameter) && !value.trim().is_empty() {
            taken = Some(start + separator + 1);
        }
    }
    taken
}

/// Where `needle` first is in `bytes` at or after `from`.
fn position(bytes: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || from > bytes.len() {
        return None;
    }
    bytes[from..]
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|index| index + from)
}

/// A section's name without its language: `Files` for `[ja.Files]`. A name whose part before the
/// first `.` holds a space has no language: `[BG Mt.Fuji]`.
pub fn name_without_language(name: &str) -> &str {
    match name.split_once(LANGUAGE_SEPARATOR) {
        Some((language, rest)) if !language.is_empty() && !language.contains(char::is_whitespace) => rest.trim(),
        _ => name,
    }
}

/// Every section of `text` that is `[<name>]` in some language: `[Files]`, `[ja.Files]`. A
/// player may choose any language, so the references of each are the game's.
pub fn sections_in_every_language<'a>(text: &'a TextFile, name: &'a str) -> impl Iterator<Item = &'a TextSection> {
    text.sections()
        .iter()
        .filter(move |section| name_without_language(section.name()).eq_ignore_ascii_case(name))
}

/// The languages `text` has sections in, the plain sections first as [`mugen_text::NO_LANGUAGE`].
pub fn languages(text: &TextFile) -> Vec<String> {
    let mut languages = vec![mugen_text::NO_LANGUAGE.to_string()];
    for section in text.sections() {
        let name = section.name();
        let without = name_without_language(name);
        if without.len() != name.len() {
            let language = &name[..name.find(LANGUAGE_SEPARATOR).unwrap_or_default()];
            if !languages.iter().any(|known| known.eq_ignore_ascii_case(language)) {
                languages.push(language.to_string());
            }
        }
    }
    languages
}

/// The first line of `section` whose key is `key`, ignoring case, and its value when it isn't
/// blank: the entry [`mugen_text::ValueSource::text`] reads.
pub fn entry_line<'a>(section: &'a TextSection, key: &str) -> Option<(&'a TextLine, &'a str)> {
    let line = section
        .lines()
        .iter()
        .find(|line| line.entry().is_some_and(|entry| entry.key.eq_ignore_ascii_case(key)))?;
    let value = line.entry()?.value.trim();
    (!value.is_empty()).then_some((line, value))
}

#[cfg(test)]
mod tests {
    use mugen_screens::SelectFile;

    use super::*;
    use crate::content_tree::ContentTree;

    /// Where the value of `row`'s `music` begins, as text from there.
    fn music_from(row: &str) -> Option<&str> {
        last_parameter_value(row.as_bytes(), "music").map(|start| &row[start..])
    }

    #[test]
    fn the_value_of_the_music_parameter_is_found() {
        assert_eq!(
            music_from("kfm, stages/mybg.def, music=sound/song.mp3, includestage=0"),
            Some("sound/song.mp3, includestage=0")
        );
        assert_eq!(music_from("kfm, stages/mybg.def, includestage=0"), None);
        assert_eq!(music_from("kfm"), None);
    }

    #[test]
    fn the_last_music_with_a_value_counts() {
        let row = "kfm, x.def, music = a.mp3, music = b.mp3, music = , order = 2";
        assert_eq!(music_from(row), Some(" b.mp3, music = , order = 2"));
    }

    #[test]
    fn the_name_is_matched_whole_trimmed_and_whatever_its_case() {
        assert_eq!(music_from("kfm, x.def,  MUSIC\t= a.mp3"), Some(" a.mp3"));
        assert_eq!(music_from("kfm, x.def, musicvolume = 20"), None);
        assert_eq!(music_from("kfm, x.def, bgmusic = a.mp3"), None);
        assert_eq!(music_from("kfm, x.def, mu sic = a.mp3"), None);
    }

    #[test]
    fn a_comment_ends_the_row_and_the_name_is_no_parameter() {
        assert_eq!(music_from("kfm, x.def ; music = a.mp3"), None);
        assert_eq!(
            music_from("kfm, x.def, music = a.mp3 ; music = b.mp3"),
            Some(" a.mp3 ; music = b.mp3")
        );
        assert_eq!(
            music_from("music = a.mp3, x.def"),
            None,
            "the first field is the character"
        );
        assert_eq!(
            music_from("kfm, music = a.mp3"),
            Some(" a.mp3"),
            "where the stage usually is, a parameter still counts"
        );
    }

    #[test]
    fn bytes_that_arent_utf8_keep_their_place() {
        let row = b"\xff\xfe, x.def, music = a.mp3";
        let start = last_parameter_value(row, "music").unwrap();
        assert_eq!(&row[start..], b" a.mp3");
    }

    #[test]
    fn the_span_rewritten_is_the_music_the_select_list_reader_takes() {
        let rows = [
            "kfm, stages/mybg.def, music=sound/song.mp3, includestage=0",
            "kfm, stages/x.def, music = a.mp3, Music = B.mp3 ; music = c.mp3",
            "kfm, music = sound/stage.mp3",
            "kfm, stages/x.def, music = song.mp3, music = , order = 3",
            "kfm, stages/x.def, MUSIC = Same.mp3, music = Same.mp3",
        ];
        let file = format!("[Characters]\n{}\n", rows.join("\n"));
        let source = SourceText::new(ContentTree::TOP, file.into_bytes());
        let list = SelectFile::from_text(&source.text, mugen_text::NO_LANGUAGE);
        let lines: Vec<_> = list.character_lines().collect();
        assert_eq!(lines.len(), rows.len());
        for line in lines {
            let row = line.location.line;
            let music = line.music.as_deref().unwrap_or_else(|| panic!("line {row} has music"));
            let span = source
                .span_of(row, SpanAnchor::LastParameter("music"), music)
                .unwrap_or_else(|| panic!("line {row}: {music} is found"));
            let bytes = source.line_bytes(row).unwrap();
            assert_eq!(&bytes[span.start..span.end], music.as_bytes(), "line {row}");
            let from = last_parameter_value(bytes, "music").unwrap();
            assert!(
                bytes[from..span.start].iter().all(u8::is_ascii_whitespace),
                "line {row}: the value of the parameter the reader takes, not a later one"
            );
        }
    }
}
