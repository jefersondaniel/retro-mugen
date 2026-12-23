//! [`CharacterDefinition`]: what a character's `.def` file says.

use std::borrow::Cow;

use mugen_file_system::{parent_folder, ContentPath};
use mugen_geometry::{IVec2, Size};
use mugen_text::value::parse_whole_integer;
use mugen_text::{strip_prefix_ignore_case, TextFile, TextSection, ValueSource};

/// How many palettes `[Files]` can name, as `pal1` to `pal12`.
pub const PALETTE_COUNT: usize = 12;

/// What splits a `mugenversion` into its major and minor numbers.
const VERSION_SEPARATOR: char = '.';

/// A release whose rules a character asks for with its `mugenversion`, written `major.minor`.
struct RulesVersion {
    major: u16,
    minor: u16,
    /// What the version reads as.
    number: f32,
}

/// The releases a `mugenversion` can name. Any other version, a date included, plays by
/// WinMUGEN's rules. Follows Ikemen-GO.
const RULES_VERSIONS: [RulesVersion; 2] = [
    RulesVersion {
        major: 1,
        minor: 0,
        number: 1.0,
    },
    RulesVersion {
        major: 1,
        minor: 1,
        number: 1.1,
    },
];

/// What a `mugenversion` that names neither release reads as, missing or unreadable ones
/// included: WinMUGEN's rules, older than both. Follows Ikemen-GO, which counts them as 0.5.
const OLDER_VERSION: f32 = 0.5;

/// `localcoord` when it isn't given.
const DEFAULT_LOCAL_SIZE: IVec2 = IVec2::new(320, 240);

/// The key of a character's first state file, which `st0`, `st1` and so on follow.
const STATE_FILE_KEY: &str = "st";

/// The files a character names in `[Files]`, as written.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CharacterFiles {
    pub sprite: String,
    pub animation: String,
    /// `cns`: its constants.
    pub constants: Option<String>,
    /// `cmd`: its commands, and states of its own.
    pub commands: Option<String>,
    /// The state files it names, in the order they are read.
    pub states: Vec<String>,
    /// `stcommon`: the states it shares with other characters.
    pub common_states: Option<String>,
    /// `sound`: its sounds.
    pub sound: Option<String>,
    /// `pal1` to `pal12`.
    pub palettes: [Option<String>; PALETTE_COUNT],
}

/// A state file `[Files]` names, and where it comes in the order they are read.
struct NamedStateFile<'a> {
    key: &'a str,
    /// `None` for `st`, which comes first, then the number of `st<number>`.
    order: Option<i32>,
    file: &'a str,
}

/// The state files `[Files]` names, in the order they are read: `st`, then every `st<number>`
/// by its number, with no limit on how many. A key written twice counts the first time, and a
/// key with no file names none. Follows Ikemen-GO; files whose numbers are the same, such as
/// `st1` and `st01`, keep the order they are written in.
fn state_files(section: &TextSection) -> Vec<String> {
    let mut named: Vec<NamedStateFile> = Vec::new();
    for entry in section.entries() {
        let Some(order) = state_file_order(entry.key) else {
            continue;
        };
        if named.iter().any(|known| known.key.eq_ignore_ascii_case(entry.key)) {
            continue;
        }
        named.push(NamedStateFile {
            key: entry.key,
            order,
            file: entry.value,
        });
    }
    named.sort_by_key(|named| named.order);
    named
        .iter()
        .filter(|named| !named.file.is_empty())
        .map(|named| named.file.to_string())
        .collect()
}

/// Where a key of `[Files]` comes among the state files, when it names one: `st` or `st`
/// followed by digits only.
fn state_file_order(key: &str) -> Option<Option<i32>> {
    let number = strip_prefix_ignore_case(key, STATE_FILE_KEY)?;
    if number.is_empty() {
        return Some(None);
    }
    if !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(parse_whole_integer(number))
}

impl CharacterFiles {
    /// Reads `[Files]`. `None` without a sprite or animation file, which a character
    /// can't show itself without.
    fn from_section(section: &TextSection) -> Option<Self> {
        Some(Self {
            sprite: section.text("sprite")?.to_string(),
            animation: section.text("anim")?.to_string(),
            constants: section.text("cns").map(str::to_string),
            commands: section.text("cmd").map(str::to_string),
            states: state_files(section),
            common_states: section.text("stcommon").map(str::to_string),
            sound: section.text("sound").map(str::to_string),
            palettes: std::array::from_fn(|index| section.text(&format!("pal{}", index + 1)).map(str::to_string)),
        })
    }
}

/// A character's `.def` file.
#[derive(Clone, PartialEq, Debug)]
pub struct CharacterDefinition {
    /// Where the file is, from the content folder.
    pub path: String,
    /// `localcoord`: the coordinates the character was made for.
    pub local_size: Size,
    /// `name`, what `Name = "..."` compares.
    pub name: String,
    /// `displayname`: what the fight screen shows, which is `name` when it doesn't say.
    pub display_name: String,
    pub author: String,
    /// `mugenversion` as a number: 1.0 or 1.1 for the releases it can name, else 0.5, which
    /// plays by WinMUGEN's rules.
    pub version: f32,
    pub files: CharacterFiles,
}

/// `mugenversion` as a number, `written` or not: its major and minor numbers, split at the
/// first point, are whole numbers of digits alone, and only 1.0 and 1.1 are told apart, a
/// missing minor number reading as 0. What follows a second point is not read. Follows
/// Ikemen-GO.
fn read_version(written: Option<&str>) -> f32 {
    let mut parts = written.unwrap_or_default().split(VERSION_SEPARATOR).map(str::trim);
    let major = parts.next().and_then(version_number);
    let minor = match parts.next() {
        Some(minor) => version_number(minor),
        None => Some(0),
    };
    let (Some(major), Some(minor)) = (major, minor) else {
        return OLDER_VERSION;
    };
    RULES_VERSIONS
        .iter()
        .find(|version| version.major == major && version.minor == minor)
        .map_or(OLDER_VERSION, |version| version.number)
}

/// A major or minor number of a `mugenversion`: digits alone, no sign.
fn version_number(part: &str) -> Option<u16> {
    if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    part.parse().ok()
}

/// `name` or `author` from `[Info]`: the value without the double quotes around it, its
/// backslashes kept as written. Follows Ikemen-GO.
fn info_text<'a>(info: &'a TextSection, key: &str) -> Option<Cow<'a, str>> {
    info.raw(key).map(Cow::Borrowed)
}

/// `displayname` from `[Info]`, read as [`info_text`] reads `name`, where `name` was read as
/// `name`. Only a missing key falls back to `name`: one written empty shows nothing. Follows
/// Ikemen-GO.
fn display_name(info: &TextSection, name: &str) -> String {
    info_text(info, "displayname").map_or_else(|| name.to_string(), Cow::into_owned)
}

/// The least a `localcoord` component can be: everything scaled by the character divides by it.
const LEAST_LOCAL_COMPONENT: i32 = 1;

/// The `localcoord` a character is made for, from what `[Info]` writes: each component of zero or
/// less is taken as 1, so the character loads and nothing divides by zero. Our own rule, after
/// Ikemen-GO's note that M.U.G.E.N holds `localcoord` to at least 1; such a character is too
/// small to play, but it is never refused for it.
fn usable_local_size(written: IVec2) -> Size {
    let usable = written.max(IVec2::splat(LEAST_LOCAL_COMPONENT));
    Size::new(usable.x as u32, usable.y as u32)
}

impl CharacterDefinition {
    /// Reads a character in `language`: `[<language>.Info]` and `[<language>.Files]` replace the
    /// whole section where the file has them. `None` when it names too little to show it.
    pub fn from_text(path: &str, text: &TextFile, language: &str) -> Option<Self> {
        let info = text.localized_section_or_empty("Info", language);
        let local_size = info.get_or("localcoord", DEFAULT_LOCAL_SIZE);
        let name = info_text(info, "name").unwrap_or_default().into_owned();
        Some(Self {
            path: path.to_string(),
            local_size: usable_local_size(local_size),
            display_name: display_name(info, &name),
            name,
            author: info_text(info, "author").unwrap_or_default().into_owned(),
            version: read_version(info.text("mugenversion")),
            files: CharacterFiles::from_section(text.localized_section("Files", language)?)?,
        })
    }

    /// Where a file it names may be, in the order to try. The game looks for constants and state
    /// files beside the motif too: see [`ContentPath::CommonStates`].
    pub fn candidates(&self, written: &str) -> Vec<String> {
        ContentPath::Motif {
            motif_folder: parent_folder(&self.path),
        }
        .candidates(written)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFINITION: &str = "\
[Info]
localcoord = 1280,720
[Files]
cns = kfm.cns
sprite = kfm.sff
anim = kfm.air
pal2 = Palettes\\kfm2.act
";

    fn read(text: &str) -> Option<CharacterDefinition> {
        CharacterDefinition::from_text("chars/kfm/kfm.def", &TextFile::parse(text), mugen_text::NO_LANGUAGE)
    }

    #[test]
    fn it_says_which_files_a_character_is_made_of() {
        let definition = read(DEFINITION).unwrap();
        assert_eq!(definition.local_size, Size::new(1280, 720));
        assert_eq!(definition.files.animation, "kfm.air");
        assert_eq!(definition.files.constants.as_deref(), Some("kfm.cns"));
        assert_eq!(definition.files.palettes[0], None);
        let written = definition.files.palettes[1].as_deref().unwrap();
        assert_eq!(definition.candidates(written)[0], "chars/kfm/Palettes/kfm2.act");
    }

    #[test]
    fn it_can_do_without_a_localcoord() {
        let definition = read("[Files]\nsprite = a.sff\nanim = a.air\n").unwrap();
        assert_eq!(definition.local_size, Size::new(320, 240));
    }

    #[test]
    fn a_localcoord_component_of_zero_or_less_is_taken_as_1() {
        assert_eq!(usable_local_size(IVec2::new(0, 240)), Size::new(1, 240));
        assert_eq!(usable_local_size(IVec2::new(-5, -5)), Size::new(1, 1));
        assert_eq!(usable_local_size(IVec2::new(1280, 720)), Size::new(1280, 720));
    }

    #[test]
    fn a_language_section_replaces_the_whole_section_it_names() {
        let localized = format!(
            "[Info]\nname = Kung Fu Man\nauthor = Elecbyte\n{}[ja.Info]\nname = \"Kung\\nfu\"\n\
             [ja.Files]\nsprite = ja.sff\nanim = ja.air\n",
            &DEFINITION[DEFINITION.find("[Files]").unwrap()..]
        );
        let text = TextFile::parse(&localized);
        let japanese = CharacterDefinition::from_text("chars/kfm/kfm.def", &text, "ja").unwrap();
        assert_eq!(
            japanese.name, "Kung\\nfu",
            "the quotes go, the backslash stays as written"
        );
        assert_eq!(japanese.display_name, japanese.name, "[ja.Info] has no displayname");
        assert_eq!(japanese.author, "", "[ja.Info] has no author: nothing from [Info]");
        assert_eq!(japanese.local_size, Size::new(320, 240), "nor a localcoord");
        assert_eq!(japanese.files.sprite, "ja.sff");
        assert_eq!(japanese.files.constants, None, "[ja.Files] names no constants");
        let english = CharacterDefinition::from_text("chars/kfm/kfm.def", &text, "en").unwrap();
        assert_eq!(
            (english.name.as_str(), english.author.as_str()),
            ("Kung Fu Man", "Elecbyte")
        );
        assert_eq!(english.files.sprite, "kfm.sff");
    }

    #[test]
    fn a_display_name_falls_back_to_the_name_only_when_it_is_missing() {
        let files = "[Files]\nsprite = a.sff\nanim = a.air\n";
        let missing = read(&format!("[Info]\nname = \"Kung Fu Man\"\n{files}")).unwrap();
        assert_eq!(missing.display_name, "Kung Fu Man");
        let empty = read(&format!("[Info]\nname = Kung Fu Man\ndisplayname =\n{files}")).unwrap();
        assert_eq!(empty.display_name, "", "written empty, it shows nothing");
        let quoted = read(&format!("[Info]\nname = Kung Fu Man\ndisplayname = \" KFM \"\n{files}")).unwrap();
        assert_eq!(quoted.display_name, " KFM ", "what is between the quotes, as written");
        assert_eq!(missing.author, "", "nor an author");
    }

    #[test]
    fn only_1_0_and_1_1_are_told_apart() {
        assert_eq!(read_version(Some("1.0")), 1.0);
        assert_eq!(read_version(Some("1.1")), 1.1);
        assert_eq!(read_version(Some(" 1 . 1 ")), 1.1, "spaces around the numbers");
        assert_eq!(read_version(Some("1")), 1.0, "no minor number is 0");
        assert_eq!(read_version(Some("1.01")), 1.1, "a minor number of 01 is 1");
        assert_eq!(read_version(Some("1.1.5")), 1.1, "past a second point isn't read");
        for older in ["2002.04.14", "04,14,2001", "1.10", "1.1b1", "+1.0", "1.", "", "1.1 1"] {
            assert_eq!(read_version(Some(older)), OLDER_VERSION, "{older}");
        }
        assert_eq!(read_version(None), OLDER_VERSION);
    }

    #[test]
    fn state_files_are_st_then_every_numbered_one_by_its_number() {
        let definition = read(
            "[Files]\nsprite = a.sff\nanim = a.air\nst12 = twelve.cns\nST2 = two.cns\nstcommon = common1.cns\n\
             st = first.cns\nst1a = not.cns\nst2 = again.cns\nst3 =\nst100 = hundred.cns\nst02 = zero-two.cns\n",
        )
        .unwrap();
        assert_eq!(
            definition.files.states,
            ["first.cns", "two.cns", "zero-two.cns", "twelve.cns", "hundred.cns"],
            "a key counts once and an empty one names nothing"
        );
        assert_eq!(definition.files.common_states.as_deref(), Some("common1.cns"));
    }

    #[test]
    fn it_cant_do_without_sprites_or_animations() {
        assert!(read("[Files]\nsprite = a.sff\n").is_none());
        assert!(read("[Files]\nanim = a.air\n").is_none());
    }
}
