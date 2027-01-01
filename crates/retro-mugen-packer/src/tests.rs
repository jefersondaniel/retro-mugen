//! The import on small games built in memory: the case repair's rules, names refused in
//! archives, and an import of its own output changing nothing.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{self, Cursor, Write};
use std::rc::Rc;
use std::sync::Arc;

use mugen_config::DEFAULT_LANGUAGE;
use mugen_geometry::{IVec2, Size};
use mugen_screens::{SelectCache, SelectFile, SelectFileHash, LARGE_PORTRAIT, SELECT_CACHE_VERSION, SMALL_PORTRAIT};
use mugen_sprites::{Palette, Sprite, SpriteFileWriter, SpriteId, SpritePixels};
use mugen_text::{TextFile, NO_LANGUAGE};

use crate::archive_limits::ArchiveLimits;
use crate::case_repair::{Conflict, Outcome};
use crate::entry_name::RefusedName;
use crate::file_policy::{CopyDecision, SkipCause};
use crate::game_source::{
    FileDestination, GameSource, ListedKind, SkipReason, SourceError, SourceFileId, SourceListing,
};
use crate::import_plan::{ImportPlan, Refusal};
use crate::output_writer::{write_output, ContentOutput};
use crate::rar_source::RarSource;
use crate::select_cache_step::plan_select_cache;
use crate::seven_zip_source::SevenZipSource;
use crate::zip_source::ZipSource;

/// A game held in memory: each file's name and bytes.
struct MemorySource {
    files: Vec<Vec<u8>>,
    listing: SourceListing,
    /// How many times its files were sent: a pass over an archive each.
    passes: usize,
}

impl MemorySource {
    fn new(files: &[(&str, &[u8])]) -> Self {
        let mut listing = SourceListing::default();
        for (index, (name, bytes)) in files.iter().enumerate() {
            listing.add(
                SourceFileId(index),
                name,
                ListedKind::File {
                    size: bytes.len() as u64,
                },
            );
        }
        Self {
            files: files.iter().map(|(_, bytes)| bytes.to_vec()).collect(),
            listing,
            passes: 0,
        }
    }
}

impl GameSource for MemorySource {
    fn listing(&self) -> &SourceListing {
        &self.listing
    }

    fn send_files(&mut self, destination: &mut dyn FileDestination) -> Result<(), SourceError> {
        self.passes += 1;
        for (index, bytes) in self.files.iter().enumerate() {
            if destination.wants(SourceFileId(index)) {
                let mut writer = destination.open(SourceFileId(index))?;
                writer.write_all(bytes)?;
                writer.flush()?;
            }
        }
        Ok(())
    }
}

/// An output folder in memory.
#[derive(Default)]
struct MemoryOutput {
    files: Rc<RefCell<BTreeMap<String, Vec<u8>>>>,
}

struct MemoryFile {
    path: String,
    files: Rc<RefCell<BTreeMap<String, Vec<u8>>>>,
}

impl Write for MemoryFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.files
            .borrow_mut()
            .entry(self.path.clone())
            .or_default()
            .extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl ContentOutput for MemoryOutput {
    fn create(&mut self, path: &str) -> io::Result<Box<dyn Write>> {
        if self.files.borrow_mut().insert(path.to_string(), Vec::new()).is_some() {
            return Err(io::Error::other(format!("{path} written twice")));
        }
        Ok(Box::new(MemoryFile {
            path: path.to_string(),
            files: Rc::clone(&self.files),
        }))
    }
}

/// A game made on Windows: written `Hero/Hero.def` where it is stored `Chars/hero/HERO.DEF`, one
/// file spelled two ways in one `.def`, two files whose names differ only in case, and a folder
/// that one reference spells in lowercase while another goes through it as stored.
const GAME: &[(&str, &[u8])] = &[
    ("Game/data/mugen.cfg", b"[Options]\r\nmotif = data/system.def\r\n"),
    (
        "Game/data/system.def",
        b"[Files]\r\nselect = select.def ; the roster\r\n",
    ),
    (
        "Game/data/select.def",
        b"[Characters]\r\nHero/Hero.def, stages/city.def\r\n[ExtraStages]\r\nStages/Park.def\r\n",
    ),
    (
        "Game/Chars/hero/HERO.DEF",
        b"[Files]\r\nsprite = A.SFF\r\nanim = a.sff\r\ncns = Hero.cns\r\nst = hero.cns\r\n",
    ),
    ("Game/Chars/hero/HERO.CNS", b"[Data]\r\n"),
    ("Game/Chars/hero/A.sff", b"first"),
    ("Game/Chars/hero/a.sff", b"second"),
    ("Game/Stages/city.def", b"[Info]\r\n"),
    ("Game/Stages/Park.def", b"[Info]\r\n"),
    ("Game/mugen.exe", b"MZ"),
];

fn plan(source: &mut dyn GameSource) -> ImportPlan {
    ImportPlan::make(source, None, &ArchiveLimits::default()).unwrap_or_else(|refusal| panic!("{refusal:?}"))
}

fn written(plan: &ImportPlan, written: &str) -> Outcome {
    let index = plan
        .inventory
        .references
        .iter()
        .position(|reference| reference.written == written)
        .unwrap_or_else(|| panic!("no reference writes {written}"));
    plan.repair.outcomes[index].clone()
}

#[test]
fn what_differs_is_renamed_to_lowercase_and_references_follow_the_final_names() {
    let plan = plan(&mut MemorySource::new(GAME));
    assert_eq!(plan.root, "Game");
    let renames: Vec<(&str, &str)> = plan
        .repair
        .renames
        .iter()
        .map(|rename| (rename.before.as_str(), rename.after.as_str()))
        .collect();
    assert_eq!(
        renames,
        [
            ("Chars", "chars"),
            ("Chars/hero/HERO.CNS", "chars/hero/hero.cns"),
            ("Chars/hero/HERO.DEF", "chars/hero/hero.def"),
            ("Stages", "stages"),
        ]
    );
    let rewrites: Vec<(&str, &str)> = plan
        .repair
        .rewrites
        .iter()
        .map(|rewrite| (rewrite.before.as_str(), rewrite.after.as_str()))
        .collect();
    assert_eq!(
        rewrites,
        [
            ("Hero/Hero.def", "hero/hero.def"),
            ("Stages/Park.def", "stages/Park.def"),
            ("Hero.cns", "hero.cns")
        ]
    );
    // Two spellings of one file: the stored one is renamed, the other spelling rewritten.
    assert_eq!(
        written(&plan, "hero.cns"),
        Outcome::Repaired {
            renamed: true,
            rewritten: false
        }
    );
    // Two files whose names differ only in case: a reference spelling neither isn't guessed.
    assert!(matches!(
        written(&plan, "A.SFF"),
        Outcome::Conflict(Conflict::NamesDifferOnlyInCase { .. })
    ));
    assert_eq!(
        written(&plan, "a.sff"),
        Outcome::Repaired {
            renamed: true,
            rewritten: false
        }
    );
}

/// What an import writes, in memory: the copied files, then the select cache and the motif
/// naming it.
fn import(files: &[(&str, &[u8])]) -> (ImportPlan, BTreeMap<String, Vec<u8>>) {
    let mut source = MemorySource::new(files);
    let plan = plan(&mut source);
    let mut output = MemoryOutput::default();
    write_output(&plan, &mut source, &mut output, &ArchiveLimits::default()).unwrap();
    let mut written = output.files.borrow().clone();
    if let Ok(cache) = plan_select_cache(&mut |path| written.get(path).cloned()) {
        written.insert(cache.cache_path, cache.cache_bytes);
        if let Some((motif_path, motif_bytes)) = cache.motif {
            written.insert(motif_path, motif_bytes);
        }
    }
    (plan, written)
}

fn borrowed(files: &BTreeMap<String, Vec<u8>>) -> Vec<(&str, &[u8])> {
    files
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect()
}

#[test]
fn importing_the_output_again_changes_nothing() {
    let (first, files) = import(GAME);
    assert!(!files.contains_key("mugen.exe"), "a program is never copied");
    assert_eq!(
        files["data/select.def"],
        b"[Characters]\r\nhero/hero.def, stages/city.def\r\n[ExtraStages]\r\nstages/Park.def\r\n",
        "only the paths change, line endings kept"
    );
    let (again, files_again) = import(&borrowed(&files));
    assert!(again.repair.renames.is_empty());
    assert!(again.repair.rewrites.is_empty());
    assert_eq!(again.repair.outcomes.len(), first.repair.outcomes.len());
    // The select cache isn't copied, as no file M.U.G.E.N reads, and is made again the same.
    assert_eq!(files_again, files);
}

#[test]
fn only_what_the_game_names_is_copied_and_the_files_of_a_conflict_stay() {
    let mut game = GAME.to_vec();
    game.push(("Game/readme.txt", b"notes"));
    game.push(("Game/Chars/unused/unused.def", b"[Files]\r\n"));
    game.push(("Game/data/other/system.def", b"[Files]\r\n"));
    let (plan, files) = import(&game);
    let left_out = |name: &str| {
        let copy = plan
            .copies
            .iter()
            .find(|copy| copy.destination.ends_with(name))
            .unwrap_or_else(|| panic!("{name} isn't in the game"));
        assert!(!files.contains_key(&copy.destination), "{name} is written");
        copy.decision
    };
    for name in ["readme.txt", "unused.def", "other/system.def"] {
        assert_eq!(left_out(name), CopyDecision::Skip(SkipCause::NotNamed), "{name}");
    }
    assert_eq!(left_out("mugen.exe"), CopyDecision::Skip(SkipCause::Denied));
    // `sprite = A.SFF` spells neither `A.sff` nor `a.sff`: both stay for a person to choose.
    for kept in ["A.sff", "a.sff", "data/system.def", "city.def"] {
        assert!(files.keys().any(|path| path.ends_with(kept)), "{kept}");
    }
}

#[test]
fn a_select_row_that_names_no_character_is_an_empty_cell_and_no_missing_file() {
    let game: &[(&str, &[u8])] = &[
        ("data/mugen.cfg", b"[Options]\nmotif = data/system.def\n"),
        ("data/system.def", b"[Files]\nselect = select.def\n"),
        ("data/select.def", b"[Characters]\nAce\nempty\nBolt\nGone/Gone.def\n"),
        ("Chars/Ace/Ace.def", b"[Files]\n"),
        ("Chars/extras/Bolt/Bolt.def", b"[Files]\n"),
    ];
    let plan = plan(&mut MemorySource::new(game));
    assert_eq!(written(&plan, "empty"), Outcome::Placeholder);
    // Its character is in the game, in another folder: a file to move, not an empty cell.
    assert!(matches!(written(&plan, "Bolt"), Outcome::Missing { .. }));
    // A path names a file.
    assert!(matches!(written(&plan, "Gone/Gone.def"), Outcome::Missing { .. }));
}

#[test]
fn a_stage_sprite_file_written_from_the_root_is_found_there_and_copied() {
    // Nothing is beside the stage by the written name, so the second candidate, from the content
    // root, is the file.
    let game: &[(&str, &[u8])] = &[
        ("data/mugen.cfg", b"[Options]\nmotif = data/system.def\n"),
        ("data/system.def", b"[Files]\nselect = select.def\n"),
        ("data/select.def", b"[Characters]\n[ExtraStages]\nstages/city.def\n"),
        ("stages/city.def", b"[BGdef]\nspr = stages/city.sff\n"),
        ("stages/city.sff", b"sprites"),
    ];
    let (plan, files) = import(game);
    assert_eq!(written(&plan, "stages/city.sff"), Outcome::Exact);
    assert_eq!(files.get("stages/city.sff").map(Vec::as_slice), Some(&b"sprites"[..]));
}

/// A character's sprite file holding its small portrait.
fn sprite_file() -> Vec<u8> {
    let portrait = Sprite {
        size: Size::new(2, 1),
        axis: IVec2::new(0, 0),
        pixels: SpritePixels::Indexed {
            indices: vec![0, 1],
            palette: Arc::new(Palette::grayscale()),
            largest_index: None,
        },
    };
    let mut writer = SpriteFileWriter::new();
    writer.add(SMALL_PORTRAIT, &portrait).unwrap();
    writer.into_bytes().unwrap()
}

#[test]
fn the_import_writes_a_select_cache_and_names_it_in_the_motif_once() {
    let sprites = sprite_file();
    let game: &[(&str, &[u8])] = &[
        ("data/mugen.cfg", b"[Options]\nmotif = data/system.def\n"),
        ("data/system.def", b"[Files]\nselect = select.def\n"),
        ("data/select.def", b"[Characters]\nAce\nblank\n"),
        ("Chars/Ace/Ace.def", b"[Files]\nsprite = Ace.sff\n"),
        ("Chars/Ace/Ace.sff", &sprites),
    ];
    let (plan, files) = import(game);
    assert_eq!(
        written(&plan, "blank"),
        Outcome::Placeholder,
        "a placeholder is no missing file"
    );
    assert_eq!(
        files["data/system.def"],
        b"[Files]\nselect.cache = select.cache\nselect = select.def\n"
    );
    let cache = SelectCache::from_bytes(files["data/select.cache"].clone().into()).unwrap();
    assert_eq!(
        cache.check(
            SelectFileHash::of(&files["data/select.def"]),
            DEFAULT_LANGUAGE,
            &[SMALL_PORTRAIT, LARGE_PORTRAIT]
        ),
        Ok(())
    );
    let characters: Vec<&str> = cache
        .characters()
        .iter()
        .map(|cached| cached.character.definition_path.as_str())
        .collect();
    assert_eq!(characters, ["chars/Ace/Ace.def"]);
    assert!(cache.characters()[0].has(SMALL_PORTRAIT));
    let (_, again) = import(&borrowed(&files));
    assert_eq!(
        again["data/system.def"], files["data/system.def"],
        "the key is added once"
    );
}

/// A cache of an earlier build is made again in its place, for the sprites the motif names now.
#[test]
fn a_select_cache_of_another_version_is_replaced() {
    let sprites = sprite_file();
    let game: &[(&str, &[u8])] = &[
        ("data/mugen.cfg", b"[Options]\nmotif = data/system.def\n"),
        (
            "data/system.def",
            b"[Files]\nselect = select.def\n[Select Info]\np2.face.spr = 9000,2\n",
        ),
        ("data/select.def", b"[Characters]\nAce\n"),
        ("Chars/Ace/Ace.def", b"[Files]\nsprite = Ace.sff\n"),
        ("Chars/Ace/Ace.sff", &sprites),
    ];
    let (_, mut files) = import(game);
    let made = files["data/select.cache"].clone();
    let cache = SelectCache::from_bytes(made.clone().into()).unwrap();
    assert_eq!(
        cache.portraits,
        [SMALL_PORTRAIT, LARGE_PORTRAIT, SpriteId::new(9000, 2)],
        "every sprite a portrait names"
    );
    let end_of_text = made.iter().position(|&byte| byte == 0).unwrap();
    let text = String::from_utf8(made[..end_of_text].to_vec()).unwrap();
    let mut earlier = text
        .replacen(
            &format!("version = {SELECT_CACHE_VERSION}"),
            &format!("version = {}", SELECT_CACHE_VERSION - 1),
            1,
        )
        .into_bytes();
    earlier.extend_from_slice(&made[end_of_text..]);
    assert_ne!(earlier, made);
    files.insert("data/select.cache".to_string(), earlier);
    let remade = plan_select_cache(&mut |path| files.get(path).cloned()).unwrap();
    assert_eq!(remade.cache_path, "data/select.cache");
    assert_eq!(remade.cache_bytes, made);
}

#[test]
fn archive_names_that_leave_the_output_are_refused() {
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for name in [
        "../escape.def",
        "/top.def",
        "C:\\game\\drive.def",
        // Inside, a drive letter pushed onto a Windows path would replace it.
        "game/C:/drive.txt",
        "game\\data\\mugen.cfg",
    ] {
        archive.start_file(name, options).unwrap();
        archive.write_all(b"[Options]\n").unwrap();
    }
    archive.add_symlink("game/link.def", "/etc/passwd", options).unwrap();
    let bytes = archive.finish().unwrap().into_inner();
    let packed = bytes.len() as u64;
    let source = ZipSource::new(Cursor::new(bytes), packed, &ArchiveLimits::default()).unwrap();
    let skipped: Vec<SkipReason> = source.listing().skipped.iter().map(|entry| entry.reason).collect();
    assert_eq!(
        skipped,
        [
            SkipReason::RefusedName(RefusedName::ParentFolder),
            SkipReason::RefusedName(RefusedName::Absolute),
            SkipReason::RefusedName(RefusedName::DriveLetter),
            SkipReason::RefusedName(RefusedName::DriveLetter),
            SkipReason::Link,
        ]
    );
    let listed: Vec<String> = source
        .listing()
        .entries
        .iter()
        .map(|entry| entry.name.to_string())
        .collect();
    assert_eq!(listed, ["game/data/mugen.cfg"], "both separators split a name");
}

#[test]
fn a_rar_archive_is_read_by_the_place_of_each_member() {
    // Solid, so a member can't be passed over, and holding one name twice: the second is left
    // out, and never read in the place of the first.
    let mut builder = rars::Builder::new(rars::ArchiveVersion::Rar50)
        .solid(true)
        .allow_duplicate_names(true);
    let members: [(&[u8], &[u8]); 3] = [
        (b"game/data/mugen.cfg", b"[Options]\n"),
        (b"game/data/fight.sff", b"not read to plan"),
        (b"game/data/mugen.cfg", b"[Options]\nmotif = the second\n"),
    ];
    for (name, bytes) in members {
        builder.add_bytes(name.to_vec(), bytes.to_vec(), None, None).unwrap();
    }
    let bytes = builder.to_bytes().unwrap();
    let packed = bytes.len() as u64;
    let mut source = RarSource::new(Cursor::new(bytes), packed, &ArchiveLimits::default()).unwrap();
    let skipped: Vec<SkipReason> = source.listing().skipped.iter().map(|entry| entry.reason).collect();
    assert_eq!(skipped, [SkipReason::SameNameTwice]);
    let plan = plan(&mut source);
    assert_eq!(plan.root, "game");
    let texts: Vec<&[u8]> = plan.texts.values().map(|text| text.bytes.as_slice()).collect();
    assert_eq!(texts, [b"[Options]\n".as_slice()], "the first data/mugen.cfg was read");
}

#[test]
fn an_earlier_candidate_in_another_case_beats_a_later_one_spelled_exactly() {
    let game: &[(&str, &[u8])] = &[
        ("data/mugen.cfg", b"[Options]\nmotif = data/MyGame/system.def\n"),
        // The stock motif and roster, which the game's own shadow on Windows.
        ("data/system.def", b"[Files]\nselect = select.def\n"),
        ("data/select.def", b"[Characters]\n"),
        ("data/mygame/system.def", b"[Files]\nselect = select.def\n"),
        ("data/mygame/Select.def", b"[Characters]\n"),
    ];
    let plan = plan(&mut MemorySource::new(game));
    let rewrites: Vec<(&str, &str)> = plan
        .repair
        .rewrites
        .iter()
        .map(|rewrite| (rewrite.before.as_str(), rewrite.after.as_str()))
        .collect();
    assert_eq!(rewrites, [("data/MyGame/system.def", "data/mygame/system.def")]);
    let renames: Vec<&str> = plan.repair.renames.iter().map(|rename| rename.after.as_str()).collect();
    assert_eq!(
        renames,
        ["data/mygame/select.def"],
        "the game's own roster, not the stock one"
    );
}

#[test]
fn a_select_cache_key_naming_a_game_file_leaves_it_alone() {
    // Spelled as the roster, or in another case, which is the roster where case doesn't matter.
    for key in ["select.def", "SELECT.DEF"] {
        let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        files.insert(
            "data/mugen.cfg".into(),
            b"[Options]\nmotif = data/system.def\n".to_vec(),
        );
        files.insert(
            "data/system.def".into(),
            format!("[Files]\nselect = select.def\nselect.cache = {key}\n").into_bytes(),
        );
        files.insert("data/select.def".into(), b"[Characters]\n".to_vec());
        let refused = plan_select_cache(&mut |path| files.get(path).cloned());
        assert!(
            refused.is_err(),
            "{key}: the roster isn't overwritten: {:?}",
            refused.map(|files| files.cache_path)
        );
    }
}

#[test]
fn entries_are_counted_as_stored_before_any_is_left_out() {
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    // Refused or found twice, each is still an entry the archive makes the reader hold.
    for name in ["../a.def", "../b.def", "data/mugen.cfg"] {
        archive.start_file(name, options).unwrap();
    }
    let bytes = archive.finish().unwrap().into_inner();
    let packed = bytes.len() as u64;
    let limits = ArchiveLimits {
        most_entries: 2,
        ..ArchiveLimits::default()
    };
    assert!(ZipSource::new(Cursor::new(bytes), packed, &limits).is_err());
}

#[test]
fn a_file_is_read_in_each_role_and_a_font_by_its_contents() {
    let game: &[(&str, &[u8])] = &[
        ("data/mugen.cfg", b"[Options]\nmotif = data/system.def\n"),
        // The motif holds its own select list, and names a bitmap font not named `.def`.
        (
            "data/system.def",
            b"[Files]\nselect = system.def\nfont1 = mine.fnt\n[Characters]\nhero\n",
        ),
        ("data/mine.fnt", b"[FNT v2]\n[Def]\nfile = Glyphs.sff\n"),
        ("data/glyphs.sff", b"sprites"),
        ("chars/Hero/hero.def", b"[Files]\n"),
    ];
    let plan = plan(&mut MemorySource::new(game));
    let renames: Vec<&str> = plan.repair.renames.iter().map(|rename| rename.after.as_str()).collect();
    assert_eq!(renames, ["chars/hero"], "the motif's character rows were read");
    let rewrites: Vec<(&str, &str)> = plan
        .repair
        .rewrites
        .iter()
        .map(|rewrite| (rewrite.before.as_str(), rewrite.after.as_str()))
        .collect();
    assert_eq!(
        rewrites,
        [("Glyphs.sff", "glyphs.sff")],
        "the font's glyphs were followed"
    );
    // The cache holds the hash of the roster as written, the key added to it.
    let (_, files) = import(game);
    let cache = SelectCache::from_bytes(files["data/select.cache"].clone().into()).unwrap();
    assert_eq!(
        cache.check(
            SelectFileHash::of(&files["data/system.def"]),
            DEFAULT_LANGUAGE,
            &[SMALL_PORTRAIT, LARGE_PORTRAIT]
        ),
        Ok(())
    );
    let (_, again) = import(&borrowed(&files));
    assert_eq!(again, files, "a second import changes nothing");
    // In a prepared folder, the cache is made again in its place.
    let remade = plan_select_cache(&mut |path| files.get(path).cloned()).unwrap();
    assert_eq!(remade.cache_bytes, files["data/select.cache"]);
    assert_eq!(remade.motif, None, "the key is there already");
}

/// A roster whose row names its music twice, in another case than it is stored, and again in a
/// comment.
const SELECT_WITH_MUSIC: &[u8] = b"[Characters]\r\n\
ace, stages/city.def, music = Sound/Old.MP3, order = 2, Music = Sound/Song.MP3 ; music = Sound/Song.MP3\r\n";

#[test]
fn the_music_the_select_list_reader_takes_is_spelled_again_in_place() {
    let game: &[(&str, &[u8])] = &[
        ("data/mugen.cfg", b"[Options]\nmotif = data/system.def\n"),
        ("data/system.def", b"[Files]\nselect = select.def\n"),
        ("data/select.def", SELECT_WITH_MUSIC),
        ("chars/ace/ace.def", b"[Files]\n"),
        ("stages/city.def", b"[Info]\n"),
        ("sound/old.mp3", b"never played"),
        ("sound/song.mp3", b"played"),
    ];
    let list = SelectFile::from_text(&TextFile::from_bytes(SELECT_WITH_MUSIC), NO_LANGUAGE);
    let music = list
        .character_lines()
        .next()
        .and_then(|line| line.music.clone())
        .unwrap();
    let (plan, files) = import(game);
    let rewrites: Vec<(&str, &str)> = plan
        .repair
        .rewrites
        .iter()
        .map(|rewrite| (rewrite.before.as_str(), rewrite.after.as_str()))
        .collect();
    let lowercase = music.to_lowercase();
    assert_eq!(rewrites, [(music.as_str(), lowercase.as_str())]);
    // Only the value of the parameter the reader takes changes: not the one before it, nor the
    // comment, nor the line ending.
    let row = String::from_utf8_lossy(SELECT_WITH_MUSIC);
    let place = row.find(&format!("= {music} ;")).unwrap() + "= ".len();
    let mut expected = SELECT_WITH_MUSIC.to_vec();
    expected.splice(place..place + music.len(), lowercase.bytes());
    assert_eq!(files["data/select.def"], expected);
    assert_eq!(files.get("sound/song.mp3").map(Vec::as_slice), Some(&b"played"[..]));
    assert!(
        !files.contains_key("sound/old.mp3"),
        "music the reader passes over isn't copied"
    );
    let (again, files_again) = import(&borrowed(&files));
    assert!(again.repair.rewrites.is_empty() && again.repair.renames.is_empty());
    assert_eq!(files_again, files);
}

#[test]
fn every_state_file_a_character_names_is_copied_and_spelled_again() {
    let game: &[(&str, &[u8])] = &[
        ("data/mugen.cfg", b"[Options]\nmotif = data/system.def\n"),
        ("data/system.def", b"[Files]\nselect = select.def\n"),
        ("data/select.def", b"[Characters]\nace\n"),
        (
            "chars/ace/ace.def",
            b"[Files]\nst = Ace.cns\nst1 = Moves.CNS\nST2 = Air.cns\nst10 = Ten.TXT\nst1a = Look.cns\n",
        ),
        ("chars/ace/ace.cns", b"[Statedef 0]\n"),
        ("chars/ace/moves.cns", b"[Statedef 200]\n"),
        ("chars/ace/air.cns", b"[Statedef 600]\n"),
        ("chars/ace/ten.txt", b"[Statedef 1000]\n"),
        ("chars/ace/look.cns", b"[Statedef 2000]\n"),
    ];
    let (plan, files) = import(game);
    assert_eq!(
        files["chars/ace/ace.def"],
        b"[Files]\nst = ace.cns\nst1 = moves.cns\nST2 = air.cns\nst10 = ten.txt\nst1a = Look.cns\n"
    );
    for state_file in ["ace.cns", "moves.cns", "air.cns", "ten.txt"] {
        assert!(files.contains_key(&format!("chars/ace/{state_file}")), "{state_file}");
    }
    let look = plan
        .copies
        .iter()
        .find(|copy| copy.destination.ends_with("look.cns"))
        .unwrap();
    assert_eq!(
        look.decision,
        CopyDecision::Skip(SkipCause::NotNamed),
        "a key with letters after its digits names no state file"
    );
    let (again, files_again) = import(&borrowed(&files));
    assert!(again.repair.rewrites.is_empty() && again.repair.renames.is_empty());
    assert_eq!(files_again, files);
}

#[test]
fn a_character_whose_portrait_doesnt_decode_is_left_out_of_the_cache() {
    let mut sprites = sprite_file();
    // A byte of the portrait's compressed pixels, past its chunk's name, changed.
    let pixels = sprites.windows(4).position(|window| window == b"IDAT").unwrap() + 4;
    sprites[pixels] ^= 0xFF;
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for (path, bytes) in [
        ("data/mugen.cfg", b"[Options]\nmotif = data/system.def\n".as_slice()),
        ("data/system.def", b"[Files]\nselect = select.def\n"),
        ("data/select.def", b"[Characters]\nace\n"),
        ("chars/ace/ace.def", b"[Files]\nsprite = ace.sff\n"),
        ("chars/ace/ace.sff", &sprites),
    ] {
        files.insert(path.to_string(), bytes.to_vec());
    }
    let cache = plan_select_cache(&mut |path| files.get(path).cloned()).unwrap();
    assert_eq!((cache.characters, cache.left_out.len()), (0, 1), "{:?}", cache.left_out);
}

#[test]
fn a_7z_block_with_a_folder_between_its_files_is_read_by_place() {
    use sevenz_rust2::{ArchiveEntry, ArchiveWriter, EncoderMethod, SourceReader};
    let mut writer = ArchiveWriter::new(Cursor::new(Vec::new())).unwrap();
    writer.set_content_methods(vec![EncoderMethod::COPY.into()]);
    // One solid block: a file, a folder, which holds no bytes, then another file.
    let members: [(ArchiveEntry, &[u8]); 3] = [
        (
            ArchiveEntry::new_file("data/mugen.cfg"),
            b"[Options]\nmotif = data/system.def\n",
        ),
        (ArchiveEntry::new_directory("data/empty"), b""),
        (ArchiveEntry::new_file("data/system.def"), b"[Files]\n"),
    ];
    let (entries, readers): (Vec<_>, Vec<_>) = members
        .into_iter()
        .map(|(entry, bytes)| (entry, SourceReader::new(bytes)))
        .unzip();
    writer.push_archive_entries(entries, readers).unwrap();
    let bytes = writer.finish().unwrap().into_inner();
    let packed = bytes.len() as u64;
    let mut source = SevenZipSource::new(Cursor::new(bytes), packed, &ArchiveLimits::default()).unwrap();
    let plan = plan(&mut source);
    let mut texts: Vec<&[u8]> = plan.texts.values().map(|text| text.bytes.as_slice()).collect();
    texts.sort();
    assert_eq!(
        texts,
        [b"[Files]\n".as_slice(), b"[Options]\nmotif = data/system.def\n"],
        "each file has its own bytes"
    );
}

#[test]
fn a_zip_holding_one_name_twice_is_refused() {
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, bytes) in [("data/one.def", b"first"), ("data/two.def", b"other")] {
        archive.start_file(name, options).unwrap();
        archive.write_all(bytes).unwrap();
    }
    let mut bytes = archive.finish().unwrap().into_inner();
    // The writer refuses a name twice: the second is renamed in its headers.
    let (second, first) = (b"data/two.def", b"data/one.def");
    while let Some(place) = bytes.windows(second.len()).position(|window| window == second) {
        bytes[place..place + first.len()].copy_from_slice(first);
    }
    let packed = bytes.len() as u64;
    assert!(ZipSource::new(Cursor::new(bytes), packed, &ArchiveLimits::default()).is_err());
}

#[test]
fn a_solid_7z_is_charged_for_the_entries_it_unpacks_unlisted() {
    use sevenz_rust2::{ArchiveEntry, ArchiveWriter, EncoderMethod, SourceReader};
    const LEFT_OUT_BYTES: usize = 4096;
    let mut writer = ArchiveWriter::new(Cursor::new(Vec::new())).unwrap();
    writer.set_content_methods(vec![EncoderMethod::COPY.into()]);
    let left_out = vec![0; LEFT_OUT_BYTES];
    // Refused for its name, yet unpacked to reach the configuration after it.
    let members: [(ArchiveEntry, &[u8]); 2] = [
        (ArchiveEntry::new_file("../left out.bin"), &left_out),
        (ArchiveEntry::new_file("data/mugen.cfg"), b"[Options]\n"),
    ];
    let (entries, readers): (Vec<_>, Vec<_>) = members
        .into_iter()
        .map(|(entry, bytes)| (entry, SourceReader::new(bytes)))
        .unzip();
    writer.push_archive_entries(entries, readers).unwrap();
    let bytes = writer.finish().unwrap().into_inner();
    let packed = bytes.len() as u64;
    let limits = ArchiveLimits {
        most_bytes: (LEFT_OUT_BYTES / 2) as u64,
        ..ArchiveLimits::default()
    };
    let mut source = SevenZipSource::new(Cursor::new(bytes), packed, &limits).unwrap();
    assert_eq!(source.listing().skipped.len(), 1);
    assert!(matches!(
        ImportPlan::make(&mut source, None, &limits),
        Err(Refusal::OverLimits(_))
    ));
}

#[test]
fn fonts_are_read_in_the_first_pass_and_a_large_bitmap_font_is_passed_over() {
    // An FNT v1 font larger than any definition: its signature, then its glyphs.
    const LARGE_FONT_BYTES: usize = 17 * 1024 * 1024;
    let mut large = b"ElecbyteFnt\0".to_vec();
    large.resize(LARGE_FONT_BYTES, 0);
    let game: &[(&str, &[u8])] = &[
        ("data/mugen.cfg", b"[Options]\nmotif = data/system.def\n"),
        ("data/system.def", b"[Files]\nfont1 = small.fnt\nfont2 = large.fnt\n"),
        ("data/small.fnt", b"[FNT v2]\n[Def]\nfile = Glyphs.sff\n"),
        ("data/glyphs.sff", b"sprites"),
        ("data/large.fnt", &large),
    ];
    let mut source = MemorySource::new(game);
    let plan = plan(&mut source);
    assert_eq!(source.passes, 1, "one pass over the input plans the import");
    assert!(plan.unread.is_empty(), "{:?}", plan.unread);
    assert_eq!(plan.repair.rewrites.len(), 1, "the small font's glyphs were followed");
}

#[test]
fn a_rename_that_would_send_another_reference_elsewhere_is_cancelled() {
    let game: &[(&str, &[u8])] = &[
        ("data/mugen.cfg", b"[Options]\nmotif = data/skin/system.def\n"),
        ("data/skin/system.def", b"[Files]\nspr = Sub/a.sff\nsnd = sub/a.sff\n"),
        // Two folders of the motif's that differ only in case: `spr` misses in the first and
        // reaches data/sub/a.sff, spelled again `sub/a.sff`. `snd` would rename the second's
        // A.SFF, which `sub/a.sff` would then reach first.
        ("data/skin/Sub/other.txt", b"other"),
        ("data/skin/sub/A.SFF", b"the motif's"),
        ("data/sub/a.sff", b"data's"),
    ];
    let plan = plan(&mut MemorySource::new(game));
    assert!(plan.repair.renames.is_empty(), "{:?}", plan.repair.renames);
    let redirecting = |outcome: &Outcome| matches!(outcome, Outcome::Conflict(Conflict::RenameWouldRedirect { .. }));
    assert_eq!(
        plan.repair
            .outcomes
            .iter()
            .filter(|outcome| redirecting(outcome))
            .count(),
        1
    );
    let (_, files) = import(game);
    assert_eq!(
        files["data/skin/system.def"],
        b"[Files]\nspr = sub/a.sff\nsnd = sub/a.sff\n"
    );
    assert!(
        files.contains_key("data/skin/sub/A.SFF"),
        "the motif's file keeps its name"
    );
}

#[test]
fn a_zip_is_refused_by_the_count_its_end_record_gives_before_its_listing_is_read() {
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for name in ["data/mugen.cfg", "data/system.def", "data/select.def"] {
        archive.start_file(name, options).unwrap();
    }
    let mut bytes = archive.finish().unwrap().into_inner();
    assert_eq!(
        crate::zip_end_record::stored_entries(&mut Cursor::new(&bytes)).unwrap(),
        Some(3)
    );
    // The end record's two counts, this disk's and the whole archive's, made to say 50,000.
    const CLAIMED_ENTRIES: u16 = 50_000;
    let end = bytes
        .windows(4)
        .rposition(|window| window == [0x50, 0x4b, 0x05, 0x06])
        .unwrap();
    for count in [end + 8, end + 10] {
        bytes[count..count + 2].copy_from_slice(&CLAIMED_ENTRIES.to_le_bytes());
    }
    let packed = bytes.len() as u64;
    let limits = ArchiveLimits {
        most_entries: 100,
        ..ArchiveLimits::default()
    };
    let Err(refusal) = ZipSource::new(Cursor::new(bytes), packed, &limits) else {
        panic!("refused");
    };
    assert!(refusal.0.contains("--entry-limit"), "{}", refusal.0);
}

/// A zip archive of `files`, stored without compression.
fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, bytes) in files {
        archive.start_file(*name, options).unwrap();
        archive.write_all(bytes).unwrap();
    }
    archive.finish().unwrap().into_inner()
}

/// What an import writes, in memory, its character archives unpacked as the command unpacks them.
fn import_unpacking(files: &[(&str, &[u8])]) -> (ImportPlan, BTreeMap<String, Vec<u8>>) {
    let limits = ArchiveLimits::default();
    let (mut source, plan) = crate::character_archives::plan_import(Box::new(MemorySource::new(files)), None, &limits)
        .unwrap_or_else(|refusal| panic!("{refusal:?}"));
    let mut output = MemoryOutput::default();
    write_output(&plan, &mut *source, &mut output, &limits).unwrap();
    let written = output.files.borrow().clone();
    (plan, written)
}

/// A character, Hero, whose files a select list row names.
const HERO_DEFINITION: &[u8] = b"[Files]\r\nsprite = hero.sff\r\ncmd = hero.cmd\r\n";

#[test]
fn a_character_zipped_in_chars_is_unpacked_into_the_folder_of_its_own_name() {
    let hero = zip_of(&[
        ("Hero.def", HERO_DEFINITION),
        ("alt.def", b"[Files]\r\nsprite = hero.sff\r\n"),
        ("hero.sff", b"sprites"),
        ("hero.cmd", b"commands"),
        ("readme.txt", b"no file names this"),
    ]);
    let game: &[(&str, &[u8])] = &[
        ("data/mugen.cfg", b"[Options]\r\nmotif = data/system.def\r\n"),
        ("data/system.def", b"[Files]\r\nselect = select.def\r\n"),
        (
            "data/select.def",
            b"[Characters]\r\nHero.zip, stages/city.def\r\nhero.zip : alt.def\r\n",
        ),
        ("chars/Hero.zip", &hero),
        ("stages/city.def", b"[Info]\r\n"),
    ];
    let (plan, files) = import_unpacking(game);
    assert_eq!(
        plan.character_archives
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        ["chars/Hero.zip: 5 files listed"]
    );
    assert_eq!(
        files["data/select.def"], b"[Characters]\r\nhero.zip/Hero.def, stages/city.def\r\nhero.zip/alt.def\r\n",
        "each row names its definition in the folder, written as the select list reads it; the \
         rows spell the folder two ways, so it is renamed to lowercase"
    );
    let unpacked: Vec<&str> = files
        .keys()
        .map(String::as_str)
        .filter(|path| path.starts_with("chars/"))
        .collect();
    assert_eq!(
        unpacked,
        [
            "chars/hero.zip/Hero.def",
            "chars/hero.zip/alt.def",
            "chars/hero.zip/hero.cmd",
            "chars/hero.zip/hero.sff"
        ],
        "only what the game names is copied, and never the archive"
    );
    assert!(plan
        .repair
        .outcomes
        .iter()
        .all(|outcome| !matches!(outcome, Outcome::Missing { .. } | Outcome::Conflict(_))));
    // The output names folders only, so a second import has nothing to unpack or change.
    let (again, files_again) = import_unpacking(&borrowed(&files));
    assert!(again.character_archives.is_empty());
    assert!(again.repair.rewrites.is_empty());
    assert_eq!(files_again, files);
}

#[test]
fn an_archive_of_a_characters_whole_folder_names_the_definition_inside_that_folder() {
    let hero = zip_of(&[
        ("Hero/Hero.def", HERO_DEFINITION),
        ("Hero/hero.sff", b"sprites"),
        ("Hero/hero.cmd", b"commands"),
    ]);
    let game = game_with_character_archive("zip", &hero);
    let game: Vec<(&str, &[u8])> = game
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    let (plan, files) = import_unpacking(&game);
    assert!(plan
        .repair
        .outcomes
        .iter()
        .all(|outcome| !matches!(outcome, Outcome::Missing { .. } | Outcome::Conflict(_))));
    assert_eq!(files["data/select.def"], b"[Characters]\nhero.zip/hero/hero.def\n");
    let unpacked: Vec<&str> = files
        .keys()
        .map(String::as_str)
        .filter(|path| path.starts_with("chars/"))
        .collect();
    assert_eq!(
        unpacked,
        [
            "chars/hero.zip/hero/hero.cmd",
            "chars/hero.zip/hero/hero.def",
            "chars/hero.zip/hero/hero.sff"
        ]
    );
}

#[test]
fn an_archive_that_cant_be_read_stays_packed_and_its_row_is_missing() {
    let game: &[(&str, &[u8])] = &[
        ("data/mugen.cfg", b"[Options]\nmotif = data/system.def\n"),
        ("data/system.def", b"[Files]\nselect = select.def\n"),
        ("data/select.def", b"[Characters]\nhero.zip\n"),
        ("chars/hero.zip", b"not an archive"),
    ];
    let (plan, files) = import_unpacking(game);
    assert!(matches!(
        &plan.character_archives[..],
        [crate::character_archives::ArchiveUnpacking {
            outcome: crate::character_archives::UnpackingOutcome::LeftPacked(_),
            ..
        }]
    ));
    assert!(matches!(written(&plan, "hero.zip"), Outcome::Missing { .. }));
    assert!(!files.contains_key("chars/hero.zip"));
}

/// The game around a character archive at `chars/hero.<extension>`, the select list naming it.
fn game_with_character_archive(extension: &str, archive: &[u8]) -> Vec<(String, Vec<u8>)> {
    vec![
        (
            "data/mugen.cfg".to_string(),
            b"[Options]\nmotif = data/system.def\n".to_vec(),
        ),
        (
            "data/system.def".to_string(),
            b"[Files]\nselect = select.def\n".to_vec(),
        ),
        (
            "data/select.def".to_string(),
            format!("[Characters]\nhero.{extension}\n").into_bytes(),
        ),
        (format!("chars/hero.{extension}"), archive.to_vec()),
    ]
}

#[test]
fn a_rar_or_7z_character_row_is_left_as_written() {
    for extension in ["rar", "7z"] {
        let game = game_with_character_archive(extension, b"packed");
        let game: Vec<(&str, &[u8])> = game
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
            .collect();
        let (plan, files) = import_unpacking(&game);
        assert!(plan.character_archives.is_empty());
        assert_eq!(
            files["data/select.def"],
            format!("[Characters]\nhero.{extension}\n").into_bytes()
        );
    }
}

#[test]
fn a_character_archive_inside_a_packed_game_is_weighed_against_its_own_size() {
    // A character archive stored as it is, inside a game that packs very well: the game alone and
    // the character alone are within the ratio, so the two together must be too.
    let hero = zip_of(&[("hero.def", HERO_DEFINITION), ("hero.sff", &[0; 64 * 1024])]);
    let mut game = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in game_with_character_archive("zip", &hero) {
        game.start_file(name, deflated).unwrap();
        game.write_all(&bytes).unwrap();
    }
    let game = game.finish().unwrap().into_inner();
    let game_packed = game.len() as u64;
    let game_ratio = (hero.len() as u64).div_ceil(game_packed);
    let limits = ArchiveLimits {
        most_ratio: game_ratio + game_ratio / 2,
        ..ArchiveLimits::default()
    };
    let source = ZipSource::new(Cursor::new(game), game_packed, &limits).unwrap();
    let (source, plan) = crate::character_archives::plan_import(Box::new(source), None, &limits)
        .unwrap_or_else(|refusal| panic!("{refusal:?}"));
    assert_eq!(source.listing().packed_bytes, Some(game_packed + hero.len() as u64));
    assert!(matches!(
        &plan.character_archives[..],
        [crate::character_archives::ArchiveUnpacking {
            outcome: crate::character_archives::UnpackingOutcome::Unpacked { files: 2 },
            ..
        }]
    ));
}

/// A game whose music is where the game finds it but retro-mugen doesn't read it: the title's in
/// `data/sound/`, a stage's beside its stage, a storyboard's written from the content folder. And
/// a stage's music already where retro-mugen reads it.
const MUSIC_ELSEWHERE: &[(&str, &[u8])] = &[
    ("data/mugen.cfg", b"[Options]\nmotif = data/system.def\n"),
    (
        "data/system.def",
        b"[Files]\nselect = select.def\nlogo.storyboard = logo/logo.def\n[Music]\ntitle.bgm = title.mp3\n",
    ),
    (
        "data/select.def",
        b"[Characters]\n[ExtraStages]\nstages/bridge/bridge.def\nstages/plain.def\n",
    ),
    ("data/sound/title.mp3", b"title"),
    (
        "data/logo/logo.def",
        b"[SceneDef]\nspr = logo.sff\n[Scene 0]\nbgm = data\\logo\\Logo.mp3\n",
    ),
    ("data/logo/logo.sff", b"sprites"),
    ("data/logo/logo.mp3", b"logo"),
    (
        "stages/bridge/bridge.def",
        b"[BGdef]\nspr = bridge.sff\n[Music]\nbgmusic = bridge.mp3\n",
    ),
    ("stages/bridge/bridge.sff", b"sprites"),
    ("stages/bridge/bridge.mp3", b"bridge"),
    (
        "stages/plain.def",
        b"[BGdef]\nspr = plain.sff\n[Music]\nbgmusic = sound/plain.mp3\n",
    ),
    ("stages/plain.sff", b"sprites"),
    ("sound/plain.mp3", b"plain"),
];

#[test]
fn music_found_where_retro_mugen_doesnt_read_it_is_written_where_it_does() {
    let (plan, files) = import(MUSIC_ELSEWHERE);
    let rewrites: Vec<(&str, &str)> = plan
        .repair
        .rewrites
        .iter()
        .map(|rewrite| (rewrite.before.as_str(), rewrite.after.as_str()))
        .collect();
    assert_eq!(
        rewrites,
        [
            ("title.mp3", "data/sound/title.mp3"),
            ("data\\logo\\Logo.mp3", "logo.mp3"),
            ("bridge.mp3", "stages/bridge/bridge.mp3"),
        ]
    );
    assert!(String::from_utf8_lossy(&files["data/system.def"]).contains("title.bgm = data/sound/title.mp3\n"));
    assert!(String::from_utf8_lossy(&files["data/logo/logo.def"]).contains("bgm = logo.mp3\n"));
    assert!(
        String::from_utf8_lossy(&files["stages/bridge/bridge.def"]).contains("bgmusic = stages/bridge/bridge.mp3\n")
    );
    assert_eq!(files["stages/bridge/bridge.mp3"], b"bridge");
    assert!(matches!(written(&plan, "sound/plain.mp3"), Outcome::Exact));
    // Written again, the music is where retro-mugen reads it: a second import changes nothing.
    let (again, files_again) = import(&borrowed(&files));
    assert!(again.repair.rewrites.is_empty());
    assert_eq!(files_again, files);
}

#[test]
fn a_file_named_only_in_a_language_section_is_reported_apart_when_absent() {
    let game: &[(&str, &[u8])] = &[
        ("data/mugen.cfg", b"[Options]\nmotif = data/system.def\n"),
        (
            "data/system.def",
            b"[Files]\nselect = select.def\n[ja.Files]\nselect = select.def\nfight = ../mugen1/fight.def\n",
        ),
        ("data/select.def", b"[Characters]\n"),
    ];
    let (plan, _) = import(game);
    assert_eq!(written(&plan, "../mugen1/fight.def"), Outcome::AbsentInOneLanguage);
    let report = crate::import_report::ImportReport {
        plan: &plan,
        input: "game".to_string(),
        steps: None,
    };
    assert_eq!(report.counts().missing, 0);
    assert_eq!(report.counts().absent_in_one_language, 1);
}

#[test]
fn a_file_absent_from_the_language_the_game_runs_in_is_missing() {
    let game: &[(&str, &[u8])] = &[
        (
            "data/mugen.cfg",
            b"[Options]\nmotif = data/system.def\n[Config]\nLanguage = \"ja\"\n",
        ),
        (
            "data/system.def",
            b"[Files]\nselect = select.def\n[ja.Files]\nselect = select.def\nfight = fight.def\n",
        ),
        ("data/select.def", b"[Characters]\n"),
    ];
    let (plan, _) = import(game);
    assert!(matches!(written(&plan, "fight.def"), Outcome::Missing { .. }));
}

#[test]
fn a_line_of_a_language_section_read_several_times_is_one_reference() {
    let game: &[(&str, &[u8])] = &[
        ("data/mugen.cfg", b"[Options]\nmotif = data/system.def\n"),
        (
            "data/system.def",
            b"[Files]\nselect = select.def\nlogo.storyboard = logo.def\n",
        ),
        ("data/select.def", b"[Characters]\n"),
        (
            "data/logo.def",
            b"[SceneDef]\nspr = logo.sff\n[Scene 0]\nbg.name = BG1\n[Scene 1]\nbg.name = BG1\n[ja.BG1def]\nspr = Ja.SFF\n",
        ),
        ("data/logo.sff", b"sprites"),
        ("data/ja.sff", b"sprites"),
    ];
    let (plan, _) = import(game);
    let named = plan
        .inventory
        .references
        .iter()
        .filter(|reference| reference.written == "Ja.SFF")
        .count();
    assert_eq!(named, 1);
    assert_eq!(plan.repair.rewrites.len(), 1);
}
