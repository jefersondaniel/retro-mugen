//! Reading a whole text file into its sections.

use crate::text_section::EMPTY_SECTION;

/// The language that reads only plain sections, for files whose readers take no language yet:
/// `[<name>]`, never `[<language>.<name>]`.
pub const NO_LANGUAGE: &str = "";
use crate::{FromValue, SourceLocation, TextLine, TextSection};

/// A parsed text file: its sections in file order. Lines before the first
/// section are ignored, and so are lines after a line that starts with `[` but is no header,
/// such as `[Info] extra` or `[Info`, up to the next header.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct TextFile {
    sections: Vec<TextSection>,
}

impl TextFile {
    /// Reads a file's bytes. Text that is not UTF-8 (older files are often
    /// Latin-1 or Shift-JIS) is read with replacement characters.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self::parse(&String::from_utf8_lossy(bytes))
    }

    pub fn parse(source: &str) -> Self {
        let source = source.strip_prefix('\u{feff}').unwrap_or(source);
        let mut sections: Vec<TextSection> = Vec::new();
        // Whether lines go to the last section: not before the first header, nor after a line
        // that only looks like one.
        let mut in_section = false;
        for (index, raw_line) in source.lines().enumerate() {
            let location = SourceLocation { line: index as u32 + 1 };
            // Spaces before a header's `[` are trimmed with the rest.
            let text = strip_comment(raw_line).trim();
            if text.is_empty() {
                continue;
            }
            if text.starts_with(HEADER_START) {
                in_section = match section_name(text) {
                    Some(name) => {
                        sections.push(TextSection {
                            name: name.to_string(),
                            location,
                            lines: Vec::new(),
                        });
                        true
                    }
                    None => false,
                };
                continue;
            }
            if let Some(section) = sections.last_mut().filter(|_| in_section) {
                section.lines.push(TextLine {
                    text: text.to_string(),
                    location,
                });
            }
        }
        Self { sections }
    }

    pub fn sections(&self) -> &[TextSection] {
        &self.sections
    }

    /// The first section named `name`, ignoring case.
    pub fn section(&self, name: &str) -> Option<&TextSection> {
        self.sections.iter().find(|section| section.is_named(name))
    }

    /// The section `[<language>.<name>]` when it exists, else `[<name>]`.
    /// The language section replaces the whole section: missing keys are
    /// not looked up in `[<name>]`. With [`NO_LANGUAGE`], only `[<name>]`.
    pub fn localized_section(&self, name: &str, language: &str) -> Option<&TextSection> {
        if language == NO_LANGUAGE {
            return self.section(name);
        }
        self.section(&format!("{language}.{name}"))
            .or_else(|| self.section(name))
    }

    /// The first section named `name`, or an empty section when there is
    /// none, so optional sections read like present ones: every key gives
    /// its default.
    pub fn section_or_empty(&self, name: &str) -> &TextSection {
        self.section(name).unwrap_or(&EMPTY_SECTION)
    }

    pub fn localized_section_or_empty(&self, name: &str, language: &str) -> &TextSection {
        self.localized_section(name, language).unwrap_or(&EMPTY_SECTION)
    }

    /// The sections `[<base>]` and `[<base> <anything>]`, in file order:
    /// `[TitleBG]`, `[TitleBG Logo]`, but not `[TitleBGdef]`.
    pub fn sections_named<'a>(&'a self, base: &'a str) -> impl Iterator<Item = &'a TextSection> {
        self.sections
            .iter()
            .filter(move |section| section.name_after(base).is_some())
    }

    /// The sections `[<base> <number>]`, in file order, such as
    /// `[Begin Action 200]`. The number is read leniently, as values are.
    pub fn numbered_sections<'a>(&'a self, base: &'a str) -> impl Iterator<Item = NumberedSection<'a>> {
        self.sections.iter().filter_map(move |section| {
            let rest = section.name_after(base).filter(|rest| !rest.is_empty())?;
            let number = i32::from_value(rest)?;
            Some(NumberedSection { number, section })
        })
    }
}

/// A section such as `[Begin Action 200]` with its number.
#[derive(Clone, Copy, Debug)]
pub struct NumberedSection<'a> {
    pub number: i32,
    pub section: &'a TextSection,
}

fn strip_comment(line: &str) -> &str {
    match line.find(';') {
        Some(index) => &line[..index],
        None => line,
    }
}

const HEADER_START: char = '[';
const HEADER_END: char = ']';

/// The name of the section a line starts, the line having its comment cut and its spaces
/// trimmed: a header starts with `[` and ends with `]`, and its name is the text up to the
/// first `]`, as written (`[Begin Action 20]` is `Begin Action 20`). A line with text after its
/// closing bracket, such as `[Info] extra`, or with no closing bracket is no header; it still
/// ends the section before it. Follows Ikemen-GO.
fn section_name(text: &str) -> Option<&str> {
    let inside = text.strip_prefix(HEADER_START)?.strip_suffix(HEADER_END)?;
    let name_end = inside.find(HEADER_END).unwrap_or(inside.len());
    Some(&inside[..name_end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ValueSource;
    use mugen_geometry::Vec2;

    const SOURCE: &str = "\
; header comment
[Info]
name = \"Test motif\" ; trailing comment
localcoord = 320, 240

[TitleBG 1]
type  = normal
Start = 10, -5
[titlebg 2]
spriteno = 0,1
[Begin Action 0]
0,0, 0,0, 5
Loopstart
";

    #[test]
    fn reads_sections_and_entries_ignoring_case_and_comments() {
        let file = TextFile::parse(SOURCE);
        let info = file.section("info").unwrap();
        assert_eq!(info.raw("NAME"), Some("Test motif"));
        assert_eq!(info.location().line, 2);
        let background = file.section("TitleBG 1").unwrap();
        assert_eq!(background.get::<Vec2>("start"), Some(Vec2::new(10.0, -5.0)));
        assert_eq!(file.sections_named("TitleBG").count(), 2);
        let numbers: Vec<i32> = file
            .numbered_sections("TitleBG")
            .map(|numbered| numbered.number)
            .collect();
        assert_eq!(numbers, [1, 2]);
    }

    #[test]
    fn keeps_lines_that_are_not_entries() {
        let file = TextFile::parse(SOURCE);
        let action = file.section("Begin Action 0").unwrap();
        let texts: Vec<&str> = action.lines().iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, ["0,0, 0,0, 5", "Loopstart"]);
        assert_eq!(action.entries().count(), 0, "lines without `=` are no entries");
    }

    #[test]
    fn headers_start_with_a_bracket_and_end_with_one() {
        let file = TextFile::parse(
            "[Info] ; comment\na = 1\n  [Files]\nb = 2\n[Begin Action 20]\n[x]y]\n[Info] extra\nc = 3\n",
        );
        let names: Vec<&str> = file.sections().iter().map(TextSection::name).collect();
        assert_eq!(names, ["Info", "Files", "Begin Action 20", "x"]);
        assert_eq!(
            file.section("Files").unwrap().get::<i32>("b"),
            Some(2),
            "spaces before `[` are fine"
        );
        assert!(
            file.section("x").unwrap().lines().is_empty(),
            "a broken header ends the section before it"
        );
        assert_eq!(file.section("Info").unwrap().get::<i32>("c"), None);
    }

    #[test]
    fn a_line_that_starts_like_a_header_ends_its_section() {
        let file = TextFile::parse("[A]\nx = 1\n[B\ny = 2\n[C]\nz = 3\n");
        let names: Vec<&str> = file.sections().iter().map(TextSection::name).collect();
        assert_eq!(names, ["A", "C"], "`[B` is no header");
        let first = file.section("A").unwrap();
        assert_eq!(first.get::<i32>("x"), Some(1));
        assert_eq!(first.get::<i32>("y"), None, "lines after it go to no section");
        assert_eq!(file.section("C").unwrap().get::<i32>("z"), Some(3));
    }

    #[test]
    fn language_sections_replace_the_whole_section() {
        let file = TextFile::parse("\u{feff}[Files]\nfont1 = a\nspr = s\n[ja.Files]\nfont1 = b\n");
        let japanese = file.localized_section("Files", "ja").unwrap();
        assert_eq!(japanese.raw("font1"), Some("b"));
        assert_eq!(japanese.raw("spr"), None);
        assert_eq!(file.localized_section("Files", "en").unwrap().raw("font1"), Some("a"));
    }

    #[test]
    fn first_entry_wins() {
        let file = TextFile::parse("[A]\nx = 1\nx = 2\n");
        assert_eq!(file.section("A").unwrap().get::<i32>("x"), Some(1));
    }

    #[test]
    fn section_names_split_into_a_base_and_the_rest() {
        let file = TextFile::parse("[Scene]\n[Scene 2]\n[SceneDef]\n[Begin Action 20]\n[Begin Action]\n");
        let scenes: Vec<&str> = file.sections_named("Scene").map(TextSection::name).collect();
        assert_eq!(scenes, ["Scene", "Scene 2"]);
        assert_eq!(file.sections()[1].name_after("scene"), Some("2"));
        assert_eq!(file.sections()[2].name_after("Scene"), None);
        let actions: Vec<i32> = file
            .numbered_sections("Begin Action")
            .map(|numbered| numbered.number)
            .collect();
        assert_eq!(actions, [20]);
    }

    #[test]
    fn a_missing_section_reads_as_defaults() {
        let file = TextFile::parse("[A]\nx = 1\n");
        let missing = file.section_or_empty("B");
        assert_eq!(missing.get_or("x", 7), 7);
        assert_eq!(missing.text("spr"), None);
    }

    #[test]
    fn key_groups_read_keys_after_their_prefix() {
        let file = TextFile::parse("[Scene]\nlayer0.anim = 5\nLayer0.Offset = 3\nlayer01.anim = 9\n");
        let scene = file.section("Scene").unwrap();
        let layer = scene.key_group("layer0");
        assert_eq!(layer.get::<i32>("anim"), Some(5));
        assert_eq!(layer.get::<i32>("offset"), Some(3));
        assert_eq!(layer.get::<i32>("starttime"), None);
        assert_eq!(
            layer.get_or_fail::<i32>("endtime").unwrap_err().to_string(),
            "line 1: [Scene] layer0.endtime is missing or invalid"
        );
    }

    #[test]
    fn text_and_integer_treat_blank_values_as_absent() {
        let file = TextFile::parse("[A]\nspr = \" \"\nvolume =\ncount = 4\n");
        let section = file.section("A").unwrap();
        assert_eq!(section.text("spr"), None);
        assert_eq!(section.integer("volume"), None);
        assert_eq!(section.get::<i32>("volume"), None, "an empty number reads as absent");
        assert_eq!(section.get_or("volume", 7), 7, "so the default stays");
        assert_eq!(section.get_or("volume", 0.5), 0.5);
        assert_eq!(section.get_or_default::<u32>("count"), 4);
    }
}
