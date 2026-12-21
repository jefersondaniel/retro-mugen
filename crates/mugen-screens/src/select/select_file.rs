//! [`SelectFile`]: `select.def`, the characters and stages a game offers.

use std::fmt;

use mugen_file_system::{join, normalize};
use mugen_text::{SourceLocation, TextFile, ValueList, ValueSource};

/// The folder characters are in.
const CHARACTERS_FOLDER: &str = "chars";
/// What ends the name of a character's definition file.
const DEFINITION_EXTENSION: &str = ".def";
/// What ends a path written as a folder, such as `stages/`: either separator.
const FOLDER_SEPARATORS: [char; 2] = ['/', '\\'];
/// The word for a cell that picks a character at random.
const RANDOM_SELECT: &str = "randomselect";
/// What parts a parameter's name from its value: `order = 3`.
const PARAMETER_SEPARATOR: char = '=';
/// `order` when a line doesn't give one: the first group of arcade opponents.
pub const DEFAULT_ORDER: i32 = 1;
/// The last group of arcade opponents: `select.def` documents `order` from 1 to 30. An `order`
/// past it is kept as written, as Ikemen-GO keeps it, and is never fought.
pub const LAST_ORDER: i32 = 30;
/// `order` written with no number in it: a group no character is fought in, as Ikemen-GO puts
/// such a character in none.
const UNREADABLE_ORDER: i32 = 0;
/// The `includestage` that offers a line's stage: any other number, or a value with none in it,
/// leaves it out, as in Ikemen-GO.
const STAGE_INCLUDED: i32 = 1;
/// How many matches an entry of `*.maxmatches` with no number in it allows. Our own rule:
/// Ikemen-GO stops on such an entry.
const UNREADABLE_MAX_MATCHES: i32 = 0;
/// `arcade.maxmatches` when `select.def` doesn't give it: Ikemen-GO's, the stock file's.
const DEFAULT_ARCADE_MAX_MATCHES: [i32; 10] = [6, 1, 1, 0, 0, 0, 0, 0, 0, 0];
/// `team.maxmatches` when `select.def` doesn't give it: Ikemen-GO's, the stock file's.
const DEFAULT_TEAM_MAX_MATCHES: [i32; 10] = [4, 1, 1, 0, 0, 0, 0, 0, 0, 0];

/// One character's line of `[Characters]`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CharacterLine {
    /// The character's `.def` file, from the content folder. For a character written as a
    /// folder, the name as written.
    pub definition_path: String,
    /// Whether the character is written as a folder, ending with a separator (`kfm/`): it names
    /// no `.def` file, so it isn't asked for and its cell is left empty, as is the cell of a
    /// character that can't be read.
    pub written_as_folder: bool,
    /// The stage named on its line, where arcade mode fights the character: the first of its
    /// items after the name that ends in `.def`, as written. `None` when the line names none,
    /// such as with `random`.
    pub stage: Option<String>,
    /// `includestage`: whether the stage is offered by the stage cursor and drawn at random.
    /// Arcade mode still fights the character on it.
    pub includes_stage: bool,
    /// `music`: what plays in place of the stage's music when arcade mode fights the
    /// character.
    pub music: Option<String>,
    /// `order`: the group the character is fought in, from 1 to [`LAST_ORDER`], as written. 0 or
    /// less, or past [`LAST_ORDER`], never fights in arcade mode.
    pub order: i32,
    /// Where the line is in `[Characters]`.
    pub location: SourceLocation,
}

impl CharacterLine {
    /// Where the line is in `select.def`.
    pub fn line(&self) -> SelectFileLine {
        SelectFileLine {
            section: SelectFileSection::Characters,
            location: self.location,
        }
    }
}

/// The sections of `select.def` that name files.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SelectFileSection {
    Characters,
    ExtraStages,
}

impl fmt::Display for SelectFileSection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Characters => "[Characters]",
            Self::ExtraStages => "[ExtraStages]",
        })
    }
}

/// Where a line of `select.def` is, for messages: `[ExtraStages] line 12`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SelectFileLine {
    pub section: SelectFileSection,
    pub location: SourceLocation,
}

impl fmt::Display for SelectFileLine {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} line {}", self.section, self.location.line)
    }
}

/// A stage a line of `select.def` names: a character's, or one of `[ExtraStages]`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StageLine {
    /// The stage's `.def` file as written.
    pub path: String,
    pub line: SelectFileLine,
}

/// One line of `[Characters]`, in grid order.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SelectFileEntry {
    Character(CharacterLine),
    RandomSelect,
}

/// `select.def`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct SelectFile {
    pub entries: Vec<SelectFileEntry>,
    /// `[ExtraStages]`, as written, without those written as a folder.
    pub extra_stages: Vec<StageLine>,
    /// The stages written as a folder, such as `stages/`, on a character's line or in
    /// `[ExtraStages]`. A folder is no stage's `.def`, so they are left out without being read:
    /// a stage that can't be read is left out.
    pub folder_stages: Vec<StageLine>,
    /// `[Options] arcade.maxmatches`: how many opponents of each `order` arcade mode fights,
    /// from order 1. An order past the list fights none. Without the key, `6, 1, 1` and zeros.
    pub arcade_max_matches: Vec<i32>,
    /// `[Options] team.maxmatches`: how many teams of each `order` team arcade and team co-op
    /// fight when the computer's team is two or more, from order 1. Without the key, `4, 1, 1`
    /// and zeros.
    pub team_max_matches: Vec<i32>,
}

impl SelectFile {
    /// Reads `select.def` in `language`: `[<language>.Characters]` and the like replace the
    /// whole section where the file has them. Anything it doesn't understand
    /// on a line is ignored.
    pub fn from_text(text: &TextFile, language: &str) -> Self {
        let section = |name: &str| text.localized_section_or_empty(name, language);
        let mut folder_stages = Vec::new();
        let entries = section("Characters")
            .lines()
            .iter()
            .map(|line| read_entry(&line.text, line.location, &mut folder_stages))
            .collect();
        let mut extra_stages = Vec::new();
        for line in section("ExtraStages").lines() {
            let path = extra_stage_path(&line.text);
            if path.is_empty() {
                continue;
            }
            let stage = StageLine {
                path: path.to_string(),
                line: SelectFileLine {
                    section: SelectFileSection::ExtraStages,
                    location: line.location,
                },
            };
            if is_written_as_folder(path) {
                folder_stages.push(stage);
            } else {
                extra_stages.push(stage);
            }
        }
        let options = section("Options");
        let max_matches = |key: &str, missing: &[i32]| -> Vec<i32> {
            match options.text(key).map(ValueList::new) {
                Some(list) => (0..list.len())
                    .map(|index| list.integer(index).unwrap_or(UNREADABLE_MAX_MATCHES))
                    .collect(),
                None => missing.to_vec(),
            }
        };
        Self {
            entries,
            extra_stages,
            folder_stages,
            arcade_max_matches: max_matches("arcade.maxmatches", &DEFAULT_ARCADE_MAX_MATCHES),
            team_max_matches: max_matches("team.maxmatches", &DEFAULT_TEAM_MAX_MATCHES),
        }
    }

    /// Limits `[Characters]` to the first `count` lines: the lines past them go, with the stages
    /// written as a folder on them; `[ExtraStages]` is kept whole.
    ///
    /// Reading a file keeps every line, those past the grid's room too, as Ikemen-GO does: they
    /// have no cell, but arcade mode and random picks still choose them, and their stages are
    /// still named. This is for a caller that wants the lines a grid shows and no more.
    pub fn keep_first_entries(&mut self, count: usize) {
        let dropped = self.entries.split_off(count.min(self.entries.len()));
        let dropped_lines: Vec<SourceLocation> = dropped
            .iter()
            .filter_map(|entry| match entry {
                SelectFileEntry::Character(line) => Some(line.location),
                SelectFileEntry::RandomSelect => None,
            })
            .collect();
        self.folder_stages.retain(|stage| {
            stage.line.section != SelectFileSection::Characters || !dropped_lines.contains(&stage.line.location)
        });
    }

    /// The character lines, in grid order.
    pub fn character_lines(&self) -> impl Iterator<Item = &CharacterLine> {
        self.entries.iter().filter_map(|entry| match entry {
            SelectFileEntry::Character(line) => Some(line),
            SelectFileEntry::RandomSelect => None,
        })
    }

    /// The stages versus mode offers, normalized, without repeats: those of `[ExtraStages]`, then
    /// those of characters' lines with `includestage`, in file order. See
    /// [`Self::named_stages`] for which line decides.
    pub fn stage_paths(&self) -> Vec<String> {
        self.named_stages()
            .into_iter()
            .filter(|stage| stage.offered)
            .map(|stage| stage.path)
            .collect()
    }

    /// Every line naming the stage at `path`, normalized as [`Self::stage_paths`] gives it:
    /// characters' lines, then `[ExtraStages]`, in file order.
    pub fn lines_naming_stage<'a>(&'a self, path: &'a str) -> impl Iterator<Item = SelectFileLine> + 'a {
        let names_it = move |written: &str| normalize(written) == path;
        let from_characters = self
            .character_lines()
            .filter(move |line| line.stage.as_deref().is_some_and(names_it))
            .map(CharacterLine::line);
        let extra = self
            .extra_stages
            .iter()
            .filter(move |stage| names_it(&stage.path))
            .map(|stage| stage.line);
        from_characters.chain(extra)
    }

    /// The stages only arcade mode fights on, normalized, without repeats: those characters'
    /// lines name without offering them, in file order.
    pub fn arcade_only_stage_paths(&self) -> Vec<String> {
        self.named_stages()
            .into_iter()
            .filter(|stage| !stage.offered)
            .map(|stage| stage.path)
            .collect()
    }

    /// Every stage a line names, normalized, once: `[ExtraStages]` first, then characters' lines,
    /// in file order. The first line naming a stage decides whether it is offered, so a stage of
    /// `[ExtraStages]` always is. Follows Ikemen-GO, which adds the extra stages as it reads them
    /// and a character's stage after, keeping one already added.
    fn named_stages(&self) -> Vec<NamedStage> {
        let mut named: Vec<NamedStage> = Vec::new();
        let extra = self.extra_stages.iter().map(|stage| (stage.path.as_str(), true));
        let from_characters = self
            .character_lines()
            .filter_map(|line| line.stage.as_deref().map(|stage| (stage, line.includes_stage)));
        for (written, offered) in extra.chain(from_characters) {
            let path = normalize(written);
            if !named.iter().any(|stage| stage.path == path) {
                named.push(NamedStage { path, offered });
            }
        }
        named
    }
}

/// The stage path a line of `[ExtraStages]` names: its first comma-separated item, trimmed, so
/// anything after a comma is ignored. Follows Ikemen-GO.
fn extra_stage_path(line: &str) -> &str {
    line.split(',').next().unwrap_or_default().trim()
}

/// A stage `select.def` names, and whether it is offered.
struct NamedStage {
    /// Normalized.
    path: String,
    offered: bool,
}

/// Whether a stage or a character is written as a folder, ending with a separator: `stages/` or
/// `stages\`. Normalizing it would drop that separator and leave the folder's path, read as a
/// file.
fn is_written_as_folder(path: &str) -> bool {
    path.trim_end().ends_with(FOLDER_SEPARATORS)
}

/// One line of `[Characters]`: the character's name, then items, each trimmed and kept whole.
/// An item with `=` is a parameter; else the first item ending in `.def` is the line's stage, as
/// in Ikemen-GO, which reads any other item as nothing (`random` included). Our own rule for a
/// stage written as a folder, ending with a separator, which Ikemen-GO reads as nothing too: it
/// goes to `folder_stages`, so it can be reported, and the line names no stage.
fn read_entry(line: &str, location: SourceLocation, folder_stages: &mut Vec<StageLine>) -> SelectFileEntry {
    let mut parts = line.split(',').map(str::trim);
    let name = parts.next().unwrap_or_default();
    if name.eq_ignore_ascii_case(RANDOM_SELECT) {
        return SelectFileEntry::RandomSelect;
    }
    let character_folder = is_written_as_folder(name);
    let mut line = CharacterLine {
        definition_path: if character_folder {
            name.to_string()
        } else {
            character_definition_path(name)
        },
        written_as_folder: character_folder,
        stage: None,
        includes_stage: true,
        music: None,
        order: DEFAULT_ORDER,
        location,
    };
    let mut stage_named = false;
    for item in parts {
        if item.contains(PARAMETER_SEPARATOR) {
            read_parameter(&mut line, item);
        } else if stage_named {
            continue;
        } else if is_written_as_folder(item) {
            stage_named = true;
            folder_stages.push(StageLine {
                path: item.to_string(),
                line: line.line(),
            });
        } else if has_definition_extension(item) {
            stage_named = true;
            line.stage = Some(item.to_string());
        }
    }
    SelectFileEntry::Character(line)
}

/// One `name = value` parameter: `includestage`, `music` or `order`, their names matched whole,
/// whatever their case. Others, and those with an empty name or value, are left alone, as in
/// Ikemen-GO; there a name's case counts too.
fn read_parameter(line: &mut CharacterLine, parameter: &str) {
    let Some((name, value)) = parameter.split_once(PARAMETER_SEPARATOR) else {
        return;
    };
    let (name, value) = (name.trim(), value.trim());
    if name.is_empty() || value.is_empty() {
        return;
    }
    let number = ValueList::new(value).integer(0);
    if name.eq_ignore_ascii_case("includestage") {
        line.includes_stage = number == Some(STAGE_INCLUDED);
    } else if name.eq_ignore_ascii_case("music") {
        line.music = Some(value.to_string());
    } else if name.eq_ignore_ascii_case("order") {
        line.order = number.unwrap_or(UNREADABLE_ORDER);
    }
}

/// Whether `file` is a name ending in [`DEFINITION_EXTENSION`], whatever its case.
fn has_definition_extension(file: &str) -> bool {
    file.len() > DEFINITION_EXTENSION.len()
        && file
            .get(file.len() - DEFINITION_EXTENSION.len()..)
            .is_some_and(|end| end.eq_ignore_ascii_case(DEFINITION_EXTENSION))
}

/// Where a character's `.def` is, from its name as a line writes it: `kfm` is
/// `chars/kfm/kfm.def`, and a name with a folder is that path inside `chars`, with
/// [`DEFINITION_EXTENSION`] added when its file doesn't end with it, so `kfm/kfm` is
/// `chars/kfm/kfm.def` too.
fn character_definition_path(name: &str) -> String {
    let Some(separator) = name.rfind(FOLDER_SEPARATORS) else {
        return join(CHARACTERS_FOLDER, &format!("{name}/{name}{DEFINITION_EXTENSION}"));
    };
    let file = &name[separator + 1..];
    if has_definition_extension(file) {
        join(CHARACTERS_FOLDER, name)
    } else {
        join(CHARACTERS_FOLDER, &format!("{name}{DEFINITION_EXTENSION}"))
    }
}
