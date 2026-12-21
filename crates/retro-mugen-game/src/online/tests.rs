//! The manifest of a small game held in memory.

use std::collections::HashMap;

use mugen_config::Config;
use mugen_file_system::{FileAnswer, FileCache};
use mugen_screens::MotifFile;
use mugen_text::TextFile;

use super::*;
use crate::loading::{LoadError, LoadStep, Progress};

/// Polls before a step is taken to be stuck.
const MOST_POLLS: usize = 1000;

/// A game of two characters and two stages, whose motif is `data/system.def`.
fn small_game() -> HashMap<String, Vec<u8>> {
    let mut files = HashMap::new();
    let mut add = |path: &str, text: &str| files.insert(path.to_string(), text.as_bytes().to_vec());
    add("data/mugen.cfg", "[Options]\nmotif = data/system.def\nTime = 60\n");
    add(
        "data/system.def",
        "[Info]\nlocalcoord = 320,240\n[Files]\nselect = select.def\nfight = fight.def\n[Select Info]\nrows = 2\ncolumns = 5\n",
    );
    add(
        "data/select.def",
        "[Characters]\none, stages/one.def\ntwo\n[ExtraStages]\nstages/two.def\n",
    );
    add(
        "data/fight.def",
        "[Files]\nsff = fight.sff\nfightfx.air = fightfx.air\n",
    );
    add("data/fightfx.air", "[Begin Action 0]\n0,0, 0,0, 3\n");
    add("data/fight.sff", "not read");
    add("data/common1.cns", "[Statedef 0]\n");
    add("stages/one.def", "[Info]\nname = One\n");
    add("stages/two.def", "[Info]\nname = Two\n");
    for character in ["one", "two"] {
        add(
            &format!("chars/{character}/{character}.def"),
            &format!(
                "[Files]\ncmd = {character}.cmd\ncns = {character}.cns\nst = {character}.cns\nst0 = extra.st\n\
                 stcommon = common1.cns\nsprite = {character}.sff\nanim = {character}.air\nsound = {character}.snd\n\
                 pal1 = {character}.act\n"
            ),
        );
        add(
            &format!("chars/{character}/{character}.cmd"),
            "[Command]\nname = \"x\"\ncommand = x\n",
        );
        add(&format!("chars/{character}/{character}.cns"), "[Data]\nlife = 1000\n");
        add(&format!("chars/{character}/extra.st"), "[Statedef 200]\n");
        add(
            &format!("chars/{character}/{character}.air"),
            "[Begin Action 0]\n0,0, 0,0, 5\n",
        );
        add(&format!("chars/{character}/{character}.sff"), "sprites");
        add(&format!("chars/{character}/{character}.snd"), "sounds");
        add(&format!("chars/{character}/{character}.act"), "palette");
    }
    files
}

/// Polls `step` to its end, the host answering from `files`, with `failing` failing to fetch.
fn drive_failing<S: LoadStep>(
    step: &mut S,
    files: &HashMap<String, Vec<u8>>,
    failing: Option<&str>,
) -> Result<S::Output, LoadError> {
    let mut cache = FileCache::new();
    for _ in 0..MOST_POLLS {
        if let Progress::Done(output) = step.poll(&mut cache)? {
            return Ok(output);
        }
        for request in cache.take_requests() {
            let answer = match files.get(&request.path) {
                _ if Some(request.path.as_str()) == failing => FileAnswer::Failed("a broken disk".to_string()),
                Some(bytes) => FileAnswer::Found(bytes.as_slice().into()),
                None => FileAnswer::NotFound,
            };
            cache.complete(request, answer);
        }
    }
    panic!("the step never ended")
}

fn drive<S: LoadStep>(step: &mut S, files: &HashMap<String, Vec<u8>>) -> S::Output {
    drive_failing(step, files, None).expect("nothing fails")
}

fn manifest_of(files: &HashMap<String, Vec<u8>>) -> GameManifest {
    drive(&mut GameManifestLoader::new(), files)
}

fn contents(manifest: &GameManifest, kind: EntryKind, name: &str) -> EntryContents {
    manifest.entry(kind, name).expect("the game has it").contents
}

const ONE: &str = "chars/one/one.def";
const TWO: &str = "chars/two/two.def";

#[test]
fn the_digest_is_stable_and_has_an_entry_for_each_part() {
    let files = small_game();
    let manifest = manifest_of(&files);
    assert_eq!(manifest.digest(), manifest_of(&files).digest());
    let names: Vec<(EntryKind, &str)> = manifest
        .entries()
        .iter()
        .map(|entry| (entry.kind, entry.name.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            (EntryKind::Roster, ROSTER_ENTRY_NAME),
            (EntryKind::Character, ONE),
            (EntryKind::Character, TWO),
            (EntryKind::Stage, "stages/one.def"),
            // The start stage mugen.cfg doesn't name: the stock file's and Ikemen-GO's default.
            (EntryKind::Stage, Config::DEFAULT_START_STAGE),
            (EntryKind::Stage, "stages/two.def"),
            (EntryKind::FightScreen, FIGHT_SCREEN_ENTRY_NAME),
            (EntryKind::Rules, RULES_ENTRY_NAME),
        ]
    );
    // The two characters' files differ only in their names.
    assert_ne!(contents(&manifest, EntryKind::Character, ONE), EntryContents::Missing);
    assert_ne!(
        contents(&manifest, EntryKind::Character, ONE),
        contents(&manifest, EntryKind::Character, TWO)
    );
}

#[test]
fn a_byte_of_a_command_file_changes_its_character_and_the_game() {
    let files = small_game();
    let before = manifest_of(&files);
    let mut changed = files.clone();
    changed.get_mut("chars/one/one.cmd").unwrap()[0] = b';';
    let after = manifest_of(&changed);
    assert_ne!(before.digest(), after.digest());
    let different: Vec<&str> = before
        .entries()
        .iter()
        .zip(after.entries())
        .filter(|(first, second)| first != second)
        .map(|(first, _)| first.name.as_str())
        .collect();
    assert_eq!(different, [ONE]);
}

#[test]
fn the_files_a_fight_computes_with_are_each_in_their_character() {
    let files = small_game();
    let before = manifest_of(&files);
    for path in [
        "chars/one/one.def",
        "chars/one/one.cns",
        "chars/one/extra.st",
        "chars/one/one.air",
        "data/common1.cns",
    ] {
        let mut changed = files.clone();
        changed.get_mut(path).unwrap().push(b'\n');
        let after = manifest_of(&changed);
        assert_ne!(
            contents(&before, EntryKind::Character, ONE),
            contents(&after, EntryKind::Character, ONE),
            "{path}"
        );
    }
}

#[test]
fn sprites_sounds_and_palettes_change_nothing() {
    let files = small_game();
    let before = manifest_of(&files).digest();
    for path in [
        "chars/one/one.sff",
        "chars/one/one.snd",
        "chars/one/one.act",
        "data/fight.sff",
    ] {
        let mut changed = files.clone();
        changed.get_mut(path).unwrap()[0] ^= 1;
        assert_eq!(manifest_of(&changed).digest(), before, "{path} changed");
        changed.remove(path);
        assert_eq!(manifest_of(&changed).digest(), before, "{path} removed");
    }
}

#[test]
fn reordering_select_def_changes_the_digest() {
    let files = small_game();
    let mut reordered = files.clone();
    reordered.insert(
        "data/select.def".to_string(),
        b"[Characters]\ntwo\none, stages/one.def\n[ExtraStages]\nstages/two.def\n".to_vec(),
    );
    let before = manifest_of(&files);
    let after = manifest_of(&reordered);
    assert_ne!(before.digest(), after.digest());
    assert_ne!(
        contents(&before, EntryKind::Roster, ROSTER_ENTRY_NAME),
        contents(&after, EntryKind::Roster, ROSTER_ENTRY_NAME)
    );
    assert_eq!(
        contents(&before, EntryKind::Character, ONE),
        contents(&after, EntryKind::Character, ONE)
    );
}

#[test]
fn a_missing_optional_file_is_hashed_as_absent() {
    let files = small_game();
    let before = manifest_of(&files);
    let mut without = files.clone();
    without.remove("data/fightfx.air");
    let mut empty = files.clone();
    empty.insert("data/fightfx.air".to_string(), Vec::new());
    let absent = manifest_of(&without);
    let present_but_empty = manifest_of(&empty);
    let fight_screen = |manifest: &GameManifest| contents(manifest, EntryKind::FightScreen, FIGHT_SCREEN_ENTRY_NAME);
    assert!(matches!(fight_screen(&absent), EntryContents::Present(_)));
    assert_ne!(fight_screen(&absent), fight_screen(&before));
    assert_ne!(fight_screen(&absent), fight_screen(&present_but_empty));
    assert_eq!(absent, manifest_of(&without), "the same hole, the same manifest");
}

#[test]
fn a_missing_character_is_an_entry_marked_missing() {
    let mut files = small_game();
    files.insert(
        "data/select.def".to_string(),
        b"[Characters]\none, stages/one.def\ntwo\nthree\n[ExtraStages]\nstages/two.def\n".to_vec(),
    );
    let manifest = manifest_of(&files);
    assert_eq!(
        contents(&manifest, EntryKind::Character, "chars/three/three.def"),
        EntryContents::Missing
    );
    assert!(matches!(
        contents(&manifest, EntryKind::Character, ONE),
        EntryContents::Present(_)
    ));
    assert_eq!(manifest.digest(), manifest_of(&files).digest());
    // The stock start stage isn't in this game either.
    assert_eq!(
        contents(&manifest, EntryKind::Stage, Config::DEFAULT_START_STAGE),
        EntryContents::Missing
    );
}

#[test]
fn characters_and_stages_past_the_grid_are_hashed_too() {
    let mut files = small_game();
    let motif = String::from_utf8(files["data/system.def"].clone()).unwrap();
    files.insert(
        "data/system.def".to_string(),
        motif
            .replace("rows = 2\ncolumns = 5\n", "rows = 1\ncolumns = 1\n")
            .into_bytes(),
    );
    files.insert(
        "data/select.def".to_string(),
        b"[Characters]\none\ntwo, stages/two.def, includestage = 1\n".to_vec(),
    );
    let manifest = manifest_of(&files);
    assert!(matches!(
        contents(&manifest, EntryKind::Character, TWO),
        EntryContents::Present(_)
    ));
    assert!(matches!(
        contents(&manifest, EntryKind::Stage, "stages/two.def"),
        EntryContents::Present(_)
    ));
}

#[test]
fn a_fetch_that_failed_stops_it() {
    let files = small_game();
    let failed = drive_failing(&mut GameManifestLoader::new(), &files, Some("chars/one/one.cmd"));
    assert!(matches!(failed, Err(LoadError::FetchFailed { path, .. }) if path == "chars/one/one.cmd"));
}

#[test]
fn the_shipped_file_round_trips_and_is_used() {
    let files = small_game();
    let manifest = manifest_of(&files);
    let text = manifest.to_text();
    assert!(text.starts_with("retro-mugen online manifest 1\ndigest "), "{text}");
    assert_eq!(GameManifest::from_text(text.as_bytes()), Some(manifest.clone()));
    assert_eq!(
        GameManifest::from_text(text.replace('\n', "\r\n").as_bytes()),
        Some(manifest.clone())
    );
    // A shipped manifest is taken as it is, even of another game.
    let other = GameManifest::new(vec![ManifestEntry::new(
        EntryKind::Stage,
        "stages/with spaces.def",
        EntryContents::Missing,
    )]);
    let mut shipped = files.clone();
    shipped.insert(SHIPPED_MANIFEST_PATH.to_string(), other.to_text().into_bytes());
    assert_eq!(manifest_of(&shipped), other);
    assert_eq!(drive(&mut GameManifestLoader::working_out(), &shipped), manifest);
}

#[test]
fn a_corrupt_shipped_file_is_ignored() {
    let files = small_game();
    let manifest = manifest_of(&files);
    let text = manifest.to_text();
    let first_entry = text.lines().nth(2).unwrap().to_string();
    let corrupt = [
        Vec::new(),
        vec![0xff, 0xfe, 0x00],
        b"retro-mugen online manifest 2\n".to_vec(),
        text.replace("digest ", "digest 0").into_bytes(),
        text.replace(" chars/one/one.def", " chars/one/other.def").into_bytes(),
        format!("{text}{first_entry}\n").into_bytes(),
        format!("{text}character nonsense chars/x.def\n").into_bytes(),
        text.as_bytes()[..text.len() / 2].to_vec(),
    ];
    for bytes in corrupt {
        assert_eq!(
            GameManifest::from_text(&bytes),
            None,
            "{}",
            String::from_utf8_lossy(&bytes)
        );
        let mut shipped = files.clone();
        shipped.insert(SHIPPED_MANIFEST_PATH.to_string(), bytes);
        assert_eq!(manifest_of(&shipped), manifest);
    }
}

#[test]
fn seat_ordered_entries_follow_the_seats_not_the_set() {
    let files = small_game();
    let manifest = manifest_of(&files);
    let layout = small_layout(&files);
    let match_entries = drive(
        &mut MatchEntriesLoader::new(&layout, &[TWO, ONE], "stages/one.def"),
        &files,
    );
    let ordered = |characters: [&str; 2]| match_entries.seat_ordered(characters, "stages/one.def").unwrap();
    let expected = |kind: EntryKind, name: &str| contents(&manifest, kind, name);
    assert_eq!(
        ordered([TWO, ONE]),
        [
            expected(EntryKind::Character, TWO),
            expected(EntryKind::Character, ONE),
            expected(EntryKind::Stage, "stages/one.def"),
            expected(EntryKind::FightScreen, FIGHT_SCREEN_ENTRY_NAME),
            expected(EntryKind::Rules, RULES_ENTRY_NAME),
        ]
    );
    let swapped = ordered([ONE, TWO]);
    assert_ne!(swapped, ordered([TWO, ONE]), "which seat plays which tells them apart");
    assert_eq!(
        match_entries.seat_ordered([ONE, ONE], "stages/two.def"),
        None,
        "not this match's stage"
    );
}

/// The layout the small game's `mugen.cfg` and motif give.
fn small_layout(files: &HashMap<String, Vec<u8>>) -> GameLayout {
    let config = Config::from_text(&TextFile::from_bytes(&files["data/mugen.cfg"]));
    let motif = MotifFile::from_text(
        "data/system.def",
        &TextFile::from_bytes(&files["data/system.def"]),
        "en",
    );
    GameLayout::new(&config, &motif)
}

#[test]
fn a_match_entries_are_those_of_the_manifest() {
    let files = small_game();
    let manifest = manifest_of(&files);
    let layout = small_layout(&files);
    let match_entries = drive(
        &mut MatchEntriesLoader::new(&layout, &[ONE, ONE], "stages/two.def"),
        &files,
    );
    let kinds: Vec<EntryKind> = match_entries.entries().iter().map(|entry| entry.kind).collect();
    assert_eq!(
        kinds,
        [
            EntryKind::Character,
            EntryKind::Stage,
            EntryKind::FightScreen,
            EntryKind::Rules
        ]
    );
    for entry in match_entries.entries() {
        assert_eq!(manifest.entry(entry.kind, &entry.name), Some(entry));
    }
    let mut changed = files.clone();
    changed.get_mut("data/fightfx.air").unwrap().push(b'\n');
    let theirs = drive(
        &mut MatchEntriesLoader::new(&layout, &[ONE], "stages/two.def"),
        &changed,
    );
    let different: Vec<EntryKind> = match_entries.differences(&theirs).map(|entry| entry.kind).collect();
    assert_eq!(different, [EntryKind::FightScreen]);
}

#[test]
fn the_rules_are_the_values_of_the_game_s_own_configuration() {
    let files = small_game();
    let layout = small_layout(&files);
    assert!(layout.rules_text.contains("round time = 60\n"), "{}", layout.rules_text);
    // The game's size: with none written, the default game size on the output the motif's
    // shape gives it; what `[Config]` writes, when it does.
    let unwritten = crate::loading::output_size(&crate::loading::motif_space(
        MotifFile::from_text(
            "data/system.def",
            &TextFile::from_bytes(&files["data/system.def"]),
            "en",
        )
        .local_size,
        mugen_config::DEFAULT_GAME_SIZE,
    ));
    assert_eq!(unwritten.width, mugen_config::DEFAULT_GAME_SIZE.width);
    assert!(
        layout.rules_text.contains(&format!(
            "game width = {}\ngame height = {}\n",
            unwritten.width, unwritten.height
        )),
        "{}",
        layout.rules_text
    );
    let mut sized = files.clone();
    sized
        .get_mut("data/mugen.cfg")
        .unwrap()
        .extend(b"[Config]\nGameWidth = 640\nGameHeight = 480\n");
    let sized_layout = small_layout(&sized);
    assert!(
        sized_layout
            .rules_text
            .contains("game width = 640\ngame height = 480\n"),
        "{}",
        sized_layout.rules_text
    );
    let mut same_values = files.clone();
    same_values.insert(
        "data/mugen.cfg".to_string(),
        b"; written otherwise\n[Options]\nTime   = 60\nmotif = data/system.def\n[Sound]\nWavVolume = 3\n".to_vec(),
    );
    assert_eq!(manifest_of(&same_values).digest(), manifest_of(&files).digest());
    let mut faster = files.clone();
    faster
        .get_mut("data/mugen.cfg")
        .unwrap()
        .extend(b"[Config]\nGameSpeed = 70\n");
    let before = manifest_of(&files);
    let after = manifest_of(&faster);
    assert_ne!(
        contents(&before, EntryKind::Rules, RULES_ENTRY_NAME),
        contents(&after, EntryKind::Rules, RULES_ENTRY_NAME)
    );
}

#[test]
fn a_file_larger_than_a_poll_s_allowance_is_hashed_across_polls() {
    let files = small_game();
    let mut large = files.clone();
    large.insert("chars/one/extra.st".to_string(), vec![b';'; BYTES_HASHED_PER_POLL + 1]);
    large.insert("chars/two/extra.st".to_string(), vec![b';'; BYTES_HASHED_PER_POLL]);
    let before = manifest_of(&files);
    let after = manifest_of(&large);
    for name in [ONE, TWO] {
        assert!(matches!(
            contents(&after, EntryKind::Character, name),
            EntryContents::Present(_)
        ));
        assert_ne!(
            contents(&before, EntryKind::Character, name),
            contents(&after, EntryKind::Character, name)
        );
    }
}

#[test]
fn the_engine_version_is_the_release_and_its_commit() {
    // This test runs from a checkout, which always knows its commit.
    let version = engine_version().expect("a checkout knows its commit");
    let release = env!("CARGO_PKG_VERSION");
    let commit = version
        .strip_prefix(release)
        .and_then(|rest| rest.strip_prefix('+'))
        .unwrap_or_else(|| panic!("{version}"));
    const SHORT_COMMIT_DIGITS: usize = 8;
    assert_eq!(commit.len(), SHORT_COMMIT_DIGITS, "{version}");
    assert!(commit.bytes().all(|byte| byte.is_ascii_hexdigit()), "{version}");
    let key = match_key(3, manifest_of(&small_game()).digest()).expect("the version is known");
    assert_eq!(key.protocol_version, 3);
    assert_eq!(key.engine_version, version);
}
