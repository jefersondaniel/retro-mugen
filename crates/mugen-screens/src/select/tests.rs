//! The select screen, driven tick by tick with made-up data.

use mugen_animations::AnimationFile;
use mugen_backgrounds::BackgroundDefinition;
use mugen_geometry::{Size, Vec2};
use mugen_input::{ButtonSet, FrameInput, PlayerButton, PlayerInput, TickInput};
use mugen_random::Random;
use mugen_sounds::SoundId;
use mugen_sprites::SpriteId;
use mugen_text::{SourceLocation, TextFile};

use crate::*;

const SELECT_INFO: &str = "\
[Select Info]
fadein.time = 2
fadeout.time = 2
rows = 2
columns = 3
pos = 10,20
cell.size = 30,30
cell.spacing = 5
moveoveremptyboxes = 0
cell.random.switchtime = 4
p1.cursor.startcell = 0,0
p2.cursor.startcell = 0,1
p1.cursor.move.snd = 100,0
p1.cursor.done.snd = 100,1
stage.move.snd = 100,2
stage.done.snd = 100,3
p1.name.offset = 10,200
p2.name.offset = 300,200
p2.name.spacing = -5,20
teammenu.move.wrapping = 1
p1.teammenu.move.snd = 101,0
p1.teammenu.value.snd = 101,1
p1.teammenu.done.snd = 101,2
";

const SELECT_DEF: &str = "\
[Characters]
kfm, stages/a.def
broken, stages/b.def, unknown = 1,
randomselect
other/custom.def, stages/d.def, includestage=0, order=2, music = sound/boss.mp3
[Options]
arcade.maxmatches = 3, 1, 0
team.maxmatches = 1, 1
[ExtraStages]
stages/c.def
";

/// How the computer plays in these tests.
const COMPUTER: ComputerSettings = ComputerSettings {
    level: 4,
    team_level: 4,
    random_palette: false,
    arcade_match: None,
};

fn character(path: &str, name: &str) -> SelectCharacter {
    let text = format!("[Info]\nname = {name}\n[Files]\nsprite = a.sff\npal1 = a.act\npal2 = b.act\n");
    SelectCharacter::from_text(path, &TextFile::parse(&text), mugen_text::NO_LANGUAGE).unwrap()
}

fn stage(path: &str) -> SelectStage {
    SelectStage::from_text(
        path,
        &TextFile::parse(&format!("[Info]\nname = {path}\n")),
        mugen_text::NO_LANGUAGE,
    )
}

struct Screen {
    definition: SelectScreenDefinition,
    background: BackgroundDefinition,
    animations: AnimationFile,
    data: SelectData,
    state: SelectScreenState,
    input: TickInput,
    random: Random,
}

impl Screen {
    fn new() -> Self {
        Self::in_mode(SelectMode::Versus)
    }

    fn in_mode(mode: SelectMode) -> Self {
        Self::with_computer(mode, COMPUTER)
    }

    fn with_computer(mode: SelectMode, computer: ComputerSettings) -> Self {
        let definition = SelectScreenDefinition::from_text(&TextFile::parse(SELECT_INFO), "en");
        let file = SelectFile::from_text(&TextFile::parse(SELECT_DEF), mugen_text::NO_LANGUAGE);
        let characters = vec![
            Some(character("chars/kfm/kfm.def", "Kung Fu Man")),
            None,
            None,
            Some(character("chars/other/custom.def", "Other")),
        ];
        let stages = file.stage_paths().iter().map(|path| stage(path)).collect();
        let arcade_only = file.arcade_only_stage_paths().iter().map(|path| stage(path)).collect();
        let data = SelectData::new(2, 3, &file, characters, stages, arcade_only, stage("stages/start.def"));
        let background = BackgroundDefinition::from_text(&TextFile::parse(""), "SelectBG", "en", Size::new(320, 240));
        let state = SelectScreenState::new(&definition, &background, SelectMemory::default(), mode, computer);
        Self {
            definition,
            background,
            animations: AnimationFile::default(),
            data,
            state,
            input: TickInput::default(),
            random: Random::new(1),
        }
    }

    fn tick(&mut self, held: [&[PlayerButton]; 2], exit: bool) -> Vec<SelectScreenEvent> {
        let set = |buttons: &[PlayerButton]| buttons.iter().fold(ButtonSet::EMPTY, |set, &button| set.with(button));
        self.input = self.input.next([set(held[0]), set(held[1])], exit);
        self.state.tick(
            &self.definition,
            &self.background,
            &self.animations,
            &self.data,
            &self.input,
            &self.input,
            &mut self.random,
        )
    }

    /// Presses and releases buttons.
    fn press(&mut self, player: usize, buttons: &[PlayerButton]) -> Vec<SelectScreenEvent> {
        let mut held: [&[PlayerButton]; 2] = [&[], &[]];
        held[player] = buttons;
        let events = self.tick(held, false);
        self.tick([&[], &[]], false);
        events
    }

    /// Presses and releases East on `player`'s own pad, or, without one, on a pad no player
    /// holds: it holds none of anyone's buttons, as menus and picks read it.
    fn press_pad_east(&mut self, player: Option<usize>) {
        let mut pad_back_held = [false; 2];
        if let Some(player) = player {
            pad_back_held[player] = true;
        }
        let east = FrameInput {
            menu_back_held: true,
            pad_back_held,
            ..FrameInput::NONE
        };
        for frame in [east, FrameInput::NONE] {
            self.input = self.input.next_frame(frame);
            self.state.tick(
                &self.definition,
                &self.background,
                &self.animations,
                &self.data,
                &self.input,
                &self.input,
                &mut self.random,
            );
        }
    }

    fn cell(&self, player: usize) -> CellPosition {
        self.state.players[player].cursor.current_cell
    }
}

fn run_to_end(screen: &mut Screen) -> SelectScreenEvent {
    for _ in 0..100 {
        for event in screen.tick([&[], &[]], false) {
            if !matches!(
                event,
                SelectScreenEvent::PlaySound(_) | SelectScreenEvent::RestartSound(_)
            ) {
                return event;
            }
        }
    }
    panic!("the screen never ended");
}

/// What a character's line says, in the order of [`CharacterLine`]'s fields.
fn read_line(line: &CharacterLine) -> (&str, Option<&str>, bool, i32, Option<&str>) {
    (
        line.definition_path.as_str(),
        line.stage.as_deref(),
        line.includes_stage,
        line.order,
        line.music.as_deref(),
    )
}

#[test]
fn select_def_lines_are_read_leniently() {
    let file = SelectFile::from_text(&TextFile::parse(SELECT_DEF), mugen_text::NO_LANGUAGE);
    assert_eq!(file.entries.len(), 4);
    assert_eq!(file.entries[2], SelectFileEntry::RandomSelect);
    assert_eq!(
        file.character_lines().map(read_line).collect::<Vec<_>>(),
        [
            ("chars/kfm/kfm.def", Some("stages/a.def"), true, DEFAULT_ORDER, None),
            (
                "chars/broken/broken.def",
                Some("stages/b.def"),
                true,
                DEFAULT_ORDER,
                None
            ),
            (
                "chars/other/custom.def",
                Some("stages/d.def"),
                false,
                2,
                Some("sound/boss.mp3")
            ),
        ],
        "an unknown parameter and an empty item are left alone"
    );
    assert_eq!(
        file.stage_paths(),
        ["stages/c.def", "stages/a.def", "stages/b.def"],
        "[ExtraStages] first, then those the lines offer"
    );
    assert_eq!(file.arcade_only_stage_paths(), ["stages/d.def"]);
    assert_eq!(file.arcade_max_matches, [3, 1, 0]);
    assert_eq!(file.team_max_matches, [1, 1]);

    let lenient = SelectFile::from_text(
        &TextFile::parse(
            "[Characters]\nRANDOMSELECT\na, random, ORDER = 31\n\
             b, stages/e.DEF, IncludeStage = 2, ordersurvival = 3, order = abc\n\
             c, music =, stages/f.def, stages/g.def\n",
        ),
        mugen_text::NO_LANGUAGE,
    );
    assert_eq!(lenient.entries[0], SelectFileEntry::RandomSelect, "whatever its case");
    assert_eq!(
        lenient.character_lines().map(read_line).collect::<Vec<_>>(),
        [
            ("chars/a/a.def", None, true, 31, None),
            ("chars/b/b.def", Some("stages/e.DEF"), false, 0, None),
            ("chars/c/c.def", Some("stages/f.def"), true, DEFAULT_ORDER, None),
        ],
        "`random` names no stage; an order past the last is kept and one with no number is 0; \
         an includestage other than 1 offers nothing; a parameter with no value is left alone; \
         the first stage counts"
    );
    assert_eq!(lenient.stage_paths(), ["stages/f.def"]);
    let without_options = [6, 1, 1, 0, 0, 0, 0, 0, 0, 0];
    assert_eq!(lenient.arcade_max_matches, without_options);
    assert_eq!(lenient.team_max_matches[..3], [4, 1, 1]);
}

#[test]
fn a_stage_written_as_a_folder_is_left_out_with_its_line() {
    let file = SelectFile::from_text(
        &TextFile::parse(
            "[Characters]\none, stages\\\ntwo, stages/b.def\n[ExtraStages]\nstages/\nstages/c\nstages\\\\\nstages/b.def\n",
        ),
        mugen_text::NO_LANGUAGE,
    );
    let line = |section, line| SelectFileLine {
        section,
        location: SourceLocation { line },
    };
    let folder = |path: &str, at| StageLine {
        path: path.to_string(),
        line: at,
    };
    // Either separator ends a folder, on a character's line or in [ExtraStages]; a path
    // without `.def` is still a file, and the order of the others is kept.
    assert_eq!(
        file.folder_stages,
        [
            folder("stages\\", line(SelectFileSection::Characters, 2)),
            folder("stages/", line(SelectFileSection::ExtraStages, 5)),
            folder("stages\\\\", line(SelectFileSection::ExtraStages, 7)),
        ]
    );
    assert_eq!(file.stage_paths(), ["stages/c", "stages/b.def"]);
    let SelectFileEntry::Character(first) = &file.entries[0] else {
        panic!("{:?}", file.entries[0]);
    };
    assert_eq!(first.stage, None, "the character's line names no stage");
    assert_eq!(
        file.lines_naming_stage("stages/b.def").collect::<Vec<_>>(),
        [
            line(SelectFileSection::Characters, 3),
            line(SelectFileSection::ExtraStages, 8)
        ]
    );
    assert_eq!(
        line(SelectFileSection::ExtraStages, 5).to_string(),
        "[ExtraStages] line 5"
    );
    // Limited to a grid's room, `[Characters]` loses the lines past it and the folder stages
    // written on them, and `[ExtraStages]` is kept whole.
    let mut first_only = file.clone();
    first_only.keep_first_entries(1);
    assert_eq!(first_only.entries, file.entries[..1]);
    assert_eq!(
        first_only.folder_stages, file.folder_stages,
        "the kept line's folder stays"
    );
    assert_eq!(
        first_only.stage_paths(),
        ["stages/c", "stages/b.def"],
        "[ExtraStages] still names b"
    );
    assert_eq!(
        first_only.lines_naming_stage("stages/b.def").collect::<Vec<_>>(),
        [line(SelectFileSection::ExtraStages, 8)]
    );
    let mut no_lines = file.clone();
    no_lines.keep_first_entries(0);
    assert!(no_lines.entries.is_empty());
    assert_eq!(
        no_lines.folder_stages,
        [
            folder("stages/", line(SelectFileSection::ExtraStages, 5)),
            folder("stages\\\\", line(SelectFileSection::ExtraStages, 7)),
        ]
    );
    let mut roomy = file.clone();
    roomy.keep_first_entries(file.entries.len() + 1);
    assert_eq!(roomy, file, "a grid with room for every line keeps them all");
}

#[test]
fn a_character_is_found_by_its_name_and_one_written_as_a_folder_is_no_def_file() {
    let file = SelectFile::from_text(
        &TextFile::parse("[Characters]\nkfm\nkfm/kfm\nkfm/other.DEF\nkfm/\nkfm\\\n"),
        mugen_text::NO_LANGUAGE,
    );
    let read: Vec<_> = file
        .entries
        .iter()
        .map(|entry| match entry {
            SelectFileEntry::Character(line) => (line.definition_path.as_str(), line.written_as_folder),
            SelectFileEntry::RandomSelect => panic!("no randomselect was written"),
        })
        .collect();
    assert_eq!(
        read,
        [
            ("chars/kfm/kfm.def", false),
            ("chars/kfm/kfm.def", false),
            ("chars/kfm/other.DEF", false),
            ("kfm/", true),
            ("kfm\\", true),
        ]
    );
}

#[test]
fn an_extra_stage_line_names_its_first_item() {
    let file = SelectFile::from_text(
        &TextFile::parse("[ExtraStages]\nstages/a.def\n  stages/b.def , order = 2\n, stages/c.def\n"),
        mugen_text::NO_LANGUAGE,
    );
    let paths: Vec<&str> = file.extra_stages.iter().map(|stage| stage.path.as_str()).collect();
    assert_eq!(
        paths,
        ["stages/a.def", "stages/b.def"],
        "what follows a comma is ignored, and a line with nothing before its comma names none"
    );
}

#[test]
fn language_sections_replace_the_sections_of_select_def() {
    let text = TextFile::parse(&format!(
        "{SELECT_DEF}[ja.Characters]\nkfm\n[ja.ExtraStages]\nstages/ja.def\n"
    ));
    let japanese = SelectFile::from_text(&text, "ja");
    assert_eq!(japanese.entries.len(), 1);
    let SelectFileEntry::Character(only) = &japanese.entries[0] else {
        panic!("{:?}", japanese.entries[0]);
    };
    assert_eq!(only.stage, None, "[ja.Characters]'s line names no stage");
    assert_eq!(japanese.stage_paths(), ["stages/ja.def"]);
    assert_eq!(japanese.arcade_max_matches, [3, 1, 0], "the file has no [ja.Options]");
    assert_eq!(SelectFile::from_text(&text, "en").entries.len(), 4);
}

#[test]
fn names_and_files_are_read_from_the_languages_sections_and_quotes_are_taken_off() {
    let text = TextFile::parse(
        "[Info]\nname = \"Kung\\nFu\"\n[Files]\nsprite = a.sff\n\
         [ja.Info]\nname = A\ndisplayname =\n[ja.Files]\nsprite = ja.sff\n",
    );
    let english = SelectCharacter::from_text("chars/a/a.def", &text, mugen_text::NO_LANGUAGE).unwrap();
    assert_eq!(
        english.name, "Kung\\nFu",
        "the quotes go, and what is between them is kept as written"
    );
    assert_eq!(english.sprite_file, "a.sff");
    let japanese = SelectCharacter::from_text("chars/a/a.def", &text, "ja").unwrap();
    assert_eq!(japanese.name, "", "a blank displayname is shown, blank");
    assert_eq!(japanese.sprite_file, "ja.sff");
    let long_name = "n".repeat(200);
    let long = TextFile::parse(&format!("[Info]\nname = {long_name}\n[Files]\nsprite = a.sff\n"));
    let long = SelectCharacter::from_text("chars/a/a.def", &long, mugen_text::NO_LANGUAGE).unwrap();
    assert_eq!(long.name, long_name, "a long name is kept whole");
    let long = TextFile::parse(&format!("[Info]\nname = {long_name}\n"));
    let long = SelectStage::from_text("stages/t.def", &long, mugen_text::NO_LANGUAGE);
    assert_eq!(long.name, long_name, "a stage's too");

    let stage = TextFile::parse("[Info]\nname = \"Temple\"\n[ja.Info]\ndisplayname = Shrine\n");
    assert_eq!(
        SelectStage::from_text("stages/t.def", &stage, mugen_text::NO_LANGUAGE).name,
        "Temple"
    );
    assert_eq!(SelectStage::from_text("stages/t.def", &stage, "ja").name, "Shrine");
    assert_eq!(
        SelectStage::from_text("stages/t.def", &TextFile::parse(""), mugen_text::NO_LANGUAGE).name,
        "stages/t.def",
        "a stage without a name shows its path"
    );
}

#[test]
fn a_character_without_a_sprite_file_is_left_out() {
    let text = TextFile::parse("[Info]\nname = A\n[Files]\ncmd = a.cmd\n");
    assert!(SelectCharacter::from_text("chars/a/a.def", &text, mugen_text::NO_LANGUAGE).is_none());
}

#[test]
fn display_name_and_palette_keymap_are_read() {
    let text = TextFile::parse(
        "[Info]\nname = A\ndisplayname = Shown\nlocalcoord = 1280,720\n[Files]\nsprite = a.sff\n[Palette Keymap]\nx = 1\ny = 2\nz = 13\n",
    );
    let character = SelectCharacter::from_text("chars/a/a.def", &text, mugen_text::NO_LANGUAGE).unwrap();
    assert_eq!(character.name, "Shown");
    assert_eq!(character.local_width, 1280);
    assert_eq!(character.palette_keymap[3], 0, "x chooses the first palette");
    assert_eq!(character.palette_keymap[4], 1, "y chooses the second");
    assert_eq!(
        character.palette_keymap[5], 0,
        "a palette past the twelve gives the first"
    );
    assert_eq!(
        [0, 1, 2, 6, 11].map(|button| character.palette_keymap[button]),
        [0, 1, 2, 6, 11],
        "a key the keymap doesn't list chooses its own button's palette"
    );
    assert_eq!(character.sprite_candidates()[0], "chars/a/a.sff");
}

#[test]
fn empty_cells_are_skipped_and_the_grid_ends_at_its_edges() {
    let mut screen = Screen::new();
    // Row 0 is kfm, an empty cell, then random: the cursor jumps the empty one.
    screen.press(0, &[PlayerButton::Right]);
    assert_eq!(screen.cell(0), CellPosition { row: 0, column: 2 });
    screen.press(0, &[PlayerButton::Right]);
    assert_eq!(screen.cell(0), CellPosition { row: 0, column: 2 }, "no wrapping");
    screen.press(0, &[PlayerButton::Left]);
    assert_eq!(screen.cell(0), CellPosition { row: 0, column: 0 });
}

#[test]
fn with_wrapping_the_cursor_goes_round_and_with_moveoveremptyboxes_it_stops_on_empty_cells() {
    // Row 0 is kfm, an empty cell, then random; row 1 is the other character, then two empty
    // cells.
    let mut screen = Screen::new();
    screen.definition.wrapping = true;
    screen.press(0, &[PlayerButton::Left]);
    assert_eq!(
        screen.cell(0),
        CellPosition { row: 0, column: 2 },
        "round to the row's other end"
    );
    screen.press(0, &[PlayerButton::Right]);
    assert_eq!(screen.cell(0), CellPosition { row: 0, column: 0 });
    screen.press(0, &[PlayerButton::Up]);
    assert_eq!(screen.cell(0), CellPosition { row: 1, column: 0 }, "round the column");
    screen.press(0, &[PlayerButton::Right]);
    assert_eq!(
        screen.cell(0),
        CellPosition { row: 1, column: 0 },
        "the row's other cells are empty"
    );

    let mut screen = Screen::new();
    screen.definition.move_over_empty_boxes = true;
    screen.press(0, &[PlayerButton::Right]);
    assert_eq!(
        screen.cell(0),
        CellPosition { row: 0, column: 1 },
        "onto the empty cell"
    );
    screen.press(0, &[PlayerButton::Down]);
    assert_eq!(screen.cell(0), CellPosition { row: 1, column: 1 });
    screen.press(0, &[PlayerButton::Down]);
    assert_eq!(screen.cell(0), CellPosition { row: 1, column: 1 }, "no wrapping");
}

#[test]
fn the_move_sound_plays_only_when_the_cursor_changes_cell() {
    let mut screen = Screen::new();
    let move_sound = SelectScreenEvent::PlaySound(SoundId::new(100, 0));
    let presses = [
        (PlayerButton::Right, true),
        (PlayerButton::Right, false),
        (PlayerButton::Up, false),
        (PlayerButton::Down, false),
        (PlayerButton::Left, true),
        (PlayerButton::Down, true),
    ];
    for (direction, moves) in presses {
        let before = screen.cell(0);
        let events = screen.press(0, &[direction]);
        assert_eq!(screen.cell(0) != before, moves, "{direction:?} from {before:?}");
        assert_eq!(events.contains(&move_sound), moves, "{direction:?} from {before:?}");
    }
}

#[test]
fn a_cursor_says_it_moved_only_when_its_cell_changed() {
    let screen = Screen::new();
    let directions = [
        PlayerButton::Up,
        PlayerButton::Down,
        PlayerButton::Left,
        PlayerButton::Right,
    ];
    let mut outcomes = std::collections::HashSet::new();
    for wrapping in [false, true] {
        for move_over_empty in [false, true] {
            for (start, _) in screen.data.cells() {
                for direction in directions {
                    let mut cursor = CharacterCursor::new(start);
                    let input = PlayerInput::default().next(ButtonSet::EMPTY.with(direction));
                    let moved = cursor.follow_input(&input, &screen.data, wrapping, move_over_empty);
                    assert_eq!(moved, cursor.current_cell != start, "{direction:?} from {start:?}");
                    outcomes.insert(moved);
                }
            }
            let mut still = CharacterCursor::new(CellPosition::default());
            assert!(!still.follow_input(&PlayerInput::default(), &screen.data, wrapping, move_over_empty));
        }
    }
    assert_eq!(outcomes.len(), 2, "presses that move and presses that stay");
}

#[test]
fn both_people_pick_at_once_and_the_stage_waits_for_both() {
    let mut screen = Screen::new();
    // The second player starts on the empty cell.
    screen.press(1, &[PlayerButton::Left]);
    screen.tick([&[PlayerButton::A], &[PlayerButton::A]], false);
    screen.tick([&[], &[]], false);
    let picks = [0, 1].map(|side| screen.state.players[side].last_pick().map(|pick| pick.character));
    assert_eq!(
        picks.map(|pick| pick.map(|character| (character.reference, character.palette))),
        [Some((CharacterReference(0), 0)), Some((CharacterReference(0), 1))],
        "one character, picked by both on one tick, in two palettes"
    );
    assert_eq!(
        screen.state.stage_look().map(|look| (look.choice, look.font)),
        Some((StageChoice::Random, StageFont::Active))
    );
    screen.press(1, &[PlayerButton::A]);
    assert!(screen.state.stage.done, "either chooses it");

    let mut screen = Screen::new();
    screen.press(0, &[PlayerButton::A]);
    assert!(screen.state.stage_look().is_none(), "not while the other side picks");
    screen.press(0, &[PlayerButton::A]);
    screen.press(0, &[PlayerButton::Right]);
    assert!(!screen.state.stage.done, "nor can it be chosen");
    assert_eq!(screen.state.stage.choice, StageChoice::Random, "nor moved");
    screen.press(1, &[PlayerButton::Left]);
    screen.press(1, &[PlayerButton::A]);
    assert!(screen.state.stage_look().is_some(), "once both are done");
    screen.press(0, &[PlayerButton::A]);
    assert!(screen.state.stage.done);
}

/// Select data offering `count` stages, made up, with no character.
fn offering_stages(count: usize) -> SelectData {
    let stage = |index: usize| SelectStage {
        definition_path: format!("stages/{index}.def"),
        name: format!("Stage {index}"),
    };
    SelectData::new(
        1,
        1,
        &SelectFile::default(),
        Vec::new(),
        (0..count).map(stage).collect(),
        Vec::new(),
        stage(count),
    )
}

#[test]
fn the_stage_cursor_goes_round_through_random_and_its_pages_go_round_too() {
    // Random and twelve stages: thirteen places.
    let data = offering_stages(12);
    let press = |stage: &mut StageSelectState, buttons: &[PlayerButton]| {
        let held = buttons.iter().fold(ButtonSet::EMPTY, |set, &button| set.with(button));
        stage.follow_input(&mugen_input::PlayerInput::default().next(held), &data)
    };
    let on = |index| StageChoice::Stage(StageReference(index));
    let mut stage = StageSelectState::default();
    assert_eq!(stage.choice, StageChoice::Random, "it starts on Random");
    let mut steps = Vec::new();
    for button in [
        PlayerButton::Right,
        PlayerButton::Left,
        PlayerButton::Left,
        PlayerButton::Right,
        PlayerButton::Down,
        PlayerButton::Down,
        PlayerButton::Up,
        PlayerButton::Up,
        PlayerButton::Up,
    ] {
        assert!(press(&mut stage, &[button]), "{button:?} counts");
        steps.push(stage.choice);
    }
    assert_eq!(
        steps,
        [
            on(0),
            StageChoice::Random,
            on(11),
            StageChoice::Random,
            on(9),
            on(6),
            on(9),
            StageChoice::Random,
            on(2),
        ],
        "a step past either end goes round through Random, a page of ten too"
    );
    assert!(!press(&mut stage, &[]), "nothing pressed");
    assert!(
        press(&mut stage, &[PlayerButton::Right, PlayerButton::Left]),
        "one direction a tick"
    );
    assert_eq!(stage.choice, on(1), "left first");

    // Random and nine stages: a page of ten comes back where it was, and still counts.
    let data = offering_stages(9);
    let mut stage = StageSelectState::default();
    let held = ButtonSet::EMPTY.with(PlayerButton::Down);
    assert!(stage.follow_input(&mugen_input::PlayerInput::default().next(held), &data));
    assert_eq!(stage.choice, StageChoice::Random);

    let none = offering_stages(0);
    let held = ButtonSet::EMPTY.with(PlayerButton::Right);
    assert!(
        !stage.follow_input(&mugen_input::PlayerInput::default().next(held), &none),
        "no stage offered: nothing moves"
    );
}

#[test]
fn a_random_cell_picks_every_character_before_repeating_and_takes_the_one_shown() {
    let mut screen = Screen::new();
    screen.press(0, &[PlayerButton::Right]);
    assert_eq!(screen.data.cell(screen.cell(0)), SelectCell::RandomSelect);
    assert!(screen.state.shown_character(0, &screen.data).is_some());
    assert_eq!(screen.state.shown_name(0, 0, &screen.data), Some("Random"));

    let mut seen = Vec::new();
    for _ in 0..8 {
        let shown = screen.state.shown_character(0, &screen.data);
        if seen.last() != Some(&shown) {
            seen.push(shown);
        }
        screen.tick([&[], &[]], false);
    }
    assert!(seen.len() >= 2, "the pick changes: {seen:?}");
    for pair in seen.windows(2) {
        assert_ne!(pair[0], pair[1]);
    }

    // The cell came on the first tick and changes every `cell.random.switchtime` ticks and one
    // more: ten ticks on, this press comes on a tick it changes.
    let shown = screen.state.shown_character(0, &screen.data).unwrap();
    screen.tick([&[PlayerButton::A], &[]], false);
    let chosen = screen.state.players[0].last_pick().unwrap().character.reference;
    assert_ne!(
        chosen, shown,
        "on a tick the character changes, the pick takes the new one"
    );
    assert_eq!(
        screen.state.shown_name(0, 0, &screen.data),
        Some(screen.data.characters[chosen.0].name.as_str()),
        "the name under the pick is the character's, no longer Random"
    );
    assert_eq!(screen.cell(0), CellPosition { row: 0, column: 2 }, "the cursor stays");
}

/// A versus screen whose `[Select Info]` has `extra` keys too.
fn screen_with(extra: &str) -> Screen {
    let mut screen = Screen::new();
    screen.definition = SelectScreenDefinition::from_text(&TextFile::parse(&format!("{SELECT_INFO}{extra}")), "en");
    screen
}

#[test]
fn each_sides_random_move_sound_plays_as_its_random_cell_draws() {
    const SAME_SOUND: &str = "p1.random.move.snd = 102,0\np2.random.move.snd = 102,0\n";
    let random_sound = SelectScreenEvent::PlaySound(SoundId::new(102, 0));
    let mut screen = screen_with(SAME_SOUND);
    let events = screen.tick([&[PlayerButton::Right], &[]], false);
    assert!(events.contains(&random_sound), "a draw as the cursor comes: {events:?}");
    let mut sounded = Vec::new();
    for tick in 1..=15 {
        if screen.tick([&[], &[]], false).contains(&random_sound) {
            sounded.push(tick);
        }
    }
    assert_eq!(
        sounded,
        [5, 10, 15],
        "then every `cell.random.switchtime` ticks and one more"
    );

    // With random.move.snd.cancel, a sound starts again, whichever side plays it.
    let restarted = |number| SelectScreenEvent::RestartSound(SoundId::new(102, number));
    let mut screen = screen_with(&format!("{SAME_SOUND}random.move.snd.cancel = 1\n"));
    let events = screen.tick([&[PlayerButton::Right], &[PlayerButton::Right]], false);
    assert_eq!(
        events.iter().filter(|&event| *event == restarted(0)).count(),
        2,
        "each side's draw: {events:?}"
    );
    assert!(!events.contains(&random_sound));
    let mut screen =
        screen_with("p1.random.move.snd = 102,0\np2.random.move.snd = 102,1\nrandom.move.snd.cancel = 1\n");
    let events = screen.tick([&[PlayerButton::Right], &[PlayerButton::Right]], false);
    assert!(
        events.contains(&restarted(0)) && events.contains(&restarted(1)),
        "each side's own sound: {events:?}"
    );
}

#[test]
fn esc_cancels_even_during_the_fade_out() {
    let mut screen = Screen::new();
    screen.tick([&[], &[]], true);
    assert_eq!(run_to_end(&mut screen), SelectScreenEvent::Cancelled);

    let mut screen = Screen::new();
    screen.press(0, &[PlayerButton::A]);
    screen.press(1, &[PlayerButton::Left]);
    screen.press(1, &[PlayerButton::A]);
    screen.press(0, &[PlayerButton::A]);
    assert!(screen.state.fade.is_fading_out(), "the normal fade-out has started");
    screen.tick([&[], &[]], true);
    assert_eq!(run_to_end(&mut screen), SelectScreenEvent::Cancelled);
}

/// Presses Esc, then runs the screen to its end: how many ticks that took, the Esc tick
/// included, the sounds played on the way, and how it ended.
fn ticks_to_end_after_esc(screen: &mut Screen) -> (usize, Vec<SelectScreenEvent>, SelectScreenEvent) {
    let mut sounds = Vec::new();
    let mut exit = true;
    for ticks in 1..100 {
        for event in screen.tick([&[], &[]], exit) {
            match event {
                SelectScreenEvent::PlaySound(_) | SelectScreenEvent::RestartSound(_) => sounds.push(event),
                end => return (ticks, sounds, end),
            }
        }
        exit = false;
    }
    panic!("the screen never ended");
}

#[test]
fn esc_during_the_fade_out_to_the_fight_fades_out_again_from_the_start() {
    const CANCEL_SOUND: SoundId = SoundId::new(100, 9);
    let with_cancel = |screen: &mut Screen| {
        screen.definition.cancel_sound = Some(CANCEL_SOUND);
    };
    let mut fresh = Screen::new();
    with_cancel(&mut fresh);
    let (fresh_ticks, _, _) = ticks_to_end_after_esc(&mut fresh);

    let mut screen = Screen::new();
    with_cancel(&mut screen);
    screen.press(0, &[PlayerButton::A]);
    screen.press(1, &[PlayerButton::Left]);
    screen.press(1, &[PlayerButton::A]);
    screen.press(0, &[PlayerButton::A]);
    while !screen.state.fade.is_fading_out() {
        screen.tick([&[], &[]], false);
    }
    // A tick into the fade-out to the fight.
    screen.tick([&[], &[]], false);
    let (ticks, sounds, end) = ticks_to_end_after_esc(&mut screen);
    assert_eq!(end, SelectScreenEvent::Cancelled);
    assert_eq!(ticks, fresh_ticks, "a whole fade-out again");
    assert_eq!(sounds, [SelectScreenEvent::PlaySound(CANCEL_SOUND)]);
}

#[test]
fn a_cursor_starts_on_the_remembered_cell() {
    let screen = Screen::new();
    let remembered = CellPosition { row: 1, column: 0 };
    let mut memory = SelectMemory::default();
    memory.cells[0][0] = Some(remembered);
    let state = SelectScreenState::new(
        &screen.definition,
        &screen.background,
        memory,
        SelectMode::Versus,
        COMPUTER,
    );
    assert_eq!(state.players[0].cursor.current_cell, remembered);
    assert_eq!(state.players[1].cursor.current_cell, CellPosition { row: 0, column: 1 });
}

#[test]
fn a_start_cell_past_the_grid_starts_on_its_first_row_or_column() {
    let mut screen = Screen::new();
    let start = |screen: &Screen, memory: SelectMemory| {
        SelectScreenState::new(
            &screen.definition,
            &screen.background,
            memory,
            SelectMode::Versus,
            COMPUTER,
        )
        .players
        .map(|player| player.cursor.current_cell)
    };
    // The grid has 2 rows and 3 columns.
    screen.definition.players[0].start_cell = CellPosition { row: 2, column: 1 };
    screen.definition.players[1].start_cell = CellPosition { row: 1, column: 7 };
    assert_eq!(
        start(&screen, SelectMemory::default()),
        [CellPosition { row: 0, column: 1 }, CellPosition { row: 1, column: 0 }],
        "each part on its own"
    );
    let mut memory = SelectMemory::default();
    memory.cells[0][0] = Some(CellPosition { row: 5, column: 5 });
    memory.cells[1][0] = Some(CellPosition { row: 1, column: 2 });
    assert_eq!(
        start(&screen, memory),
        [CellPosition { row: 0, column: 0 }, CellPosition { row: 1, column: 2 }],
        "a remembered cell too, and one inside is kept"
    );
}

#[test]
fn the_stage_cursor_starts_where_the_last_visit_chose_and_on_random_after_random() {
    let mut screen = Screen::new();
    assert_eq!(screen.state.stage.choice, StageChoice::Random, "a fresh session");
    screen.press(0, &[PlayerButton::A]);
    screen.press(1, &[PlayerButton::Left]);
    screen.press(1, &[PlayerButton::A]);
    screen.press(0, &[PlayerButton::Right]);
    let chosen = screen.state.stage.choice;
    assert!(matches!(chosen, StageChoice::Stage(_)), "{chosen:?}");
    screen.press(0, &[PlayerButton::A]);
    assert!(screen.state.stage.done);
    let memory = screen.state.memory();
    let next = SelectScreenState::new(
        &screen.definition,
        &screen.background,
        memory.clone(),
        SelectMode::Versus,
        COMPUTER,
    );
    assert_eq!(
        next.stage,
        StageSelectState {
            choice: chosen,
            done: false
        }
    );

    // Random chosen on that visit: the next starts on Random again.
    screen.state = next;
    screen.press(0, &[PlayerButton::A]);
    screen.press(1, &[PlayerButton::A]);
    screen.press(0, &[PlayerButton::Left]);
    assert_eq!(screen.state.stage.choice, StageChoice::Random);
    screen.press(0, &[PlayerButton::A]);
    assert!(screen.state.stage.done);
    let after_random = SelectScreenState::new(
        &screen.definition,
        &screen.background,
        screen.state.memory(),
        SelectMode::Versus,
        COMPUTER,
    );
    assert_eq!(after_random.stage.choice, StageChoice::Random);
}

#[test]
fn a_menus_turns_count_is_kept_whichever_item_was_confirmed_and_a_new_session_starts_from_the_fewest() {
    let mut screen = Screen::in_mode(SelectMode::TeamVersus);
    assert_eq!(screen.state.players[0].team_menu.turns_members, FEWEST_TURNS_MEMBERS);
    // To Turns, one member more, back up to Single, and confirmed.
    screen.press(0, &[PlayerButton::Down]);
    screen.press(0, &[PlayerButton::Down]);
    screen.press(0, &[PlayerButton::Right]);
    let changed = FEWEST_TURNS_MEMBERS + 1;
    assert_eq!(screen.state.players[0].team_menu.turns_members, changed);
    screen.press(0, &[PlayerButton::Up]);
    screen.press(0, &[PlayerButton::Up]);
    screen.press(0, &[PlayerButton::A]);
    assert_eq!(screen.state.players[0].team, Some(TeamChoice::SINGLE));
    let next = SelectScreenState::new(
        &screen.definition,
        &screen.background,
        screen.state.memory(),
        SelectMode::TeamVersus,
        COMPUTER,
    );
    assert_eq!(next.players[0].team_menu.mode, TeamMode::Single);
    assert_eq!(next.players[0].team_menu.turns_members, changed);
    assert_eq!(
        next.players[1].team_menu.turns_members, FEWEST_TURNS_MEMBERS,
        "the side that confirmed nothing"
    );
}

#[test]
fn the_computers_random_characters_come_from_a_bag_kept_over_the_session() {
    // Versus against the computer: the second side's character drawn on each visit.
    let mut screen = Screen::in_mode(SelectMode::Arcade { side: 0 });
    let characters = screen.data.characters.len();
    assert!(characters > 1, "{characters}");
    let mut drawn = Vec::new();
    for _ in 0..2 * characters {
        screen.press(0, &[PlayerButton::A]);
        let SelectScreenEvent::Finished(parameters) = run_to_end(&mut screen) else {
            panic!("on to the fight");
        };
        drawn.push(parameters.teams[1].members()[0].character.reference);
        screen.state = SelectScreenState::new(
            &screen.definition,
            &screen.background,
            screen.state.memory(),
            SelectMode::Arcade { side: 0 },
            COMPUTER,
        );
    }
    for bag in drawn.chunks(characters) {
        let mut sorted = bag.to_vec();
        sorted.sort_by_key(|character| character.0);
        sorted.dedup();
        assert_eq!(sorted.len(), characters, "each once before any again: {drawn:?}");
    }
    assert!(
        drawn.windows(2).all(|pair| pair[0] != pair[1]),
        "a refilled bag doesn't start with the last one drawn: {drawn:?}"
    );
}

#[test]
fn the_screen_starts_leaving_on_the_tick_everything_is_chosen() {
    let mut screen = Screen::in_mode(SelectMode::Arcade { side: 0 });
    screen.press(0, &[PlayerButton::Right]);
    assert!(!screen.state.fade.is_fading_out(), "the person hasn't picked");
    screen.tick([&[PlayerButton::A], &[]], false);
    assert!(
        screen.state.players[1].is_done() && screen.state.stage.done,
        "everything is chosen on that tick"
    );
    assert!(screen.state.fade.is_fading_out());
}

#[test]
fn a_cloned_state_replays_to_the_same_result() {
    let mut screen = Screen::new();
    screen.press(0, &[PlayerButton::Right]);
    let saved = screen.state.clone();
    let saved_random = screen.random;
    let saved_input = screen.input;
    let script: [[&[PlayerButton]; 2]; 6] = [
        [&[PlayerButton::Left], &[]],
        [&[], &[PlayerButton::Down]],
        [&[PlayerButton::A], &[]],
        [&[], &[]],
        [&[PlayerButton::Right], &[PlayerButton::C]],
        [&[], &[]],
    ];
    for held in script {
        screen.tick(held, false);
    }
    let finished = screen.state.clone();
    screen.state = saved;
    screen.random = saved_random;
    screen.input = saved_input;
    for held in script {
        screen.tick(held, false);
    }
    assert_eq!(screen.state, finished);
}

#[test]
fn in_watch_mode_one_player_chooses_both_teams_then_the_stage() {
    // Chosen with the second player's keys, which then choose everything: the first side's team
    // and characters, then the second side's, then the stage.
    const CHOOSER: usize = 1;
    const OTHER_PERSON: usize = 0;
    let mut screen = Screen::in_mode(SelectMode::Watch { side: CHOOSER });
    let menu = screen
        .state
        .team_menu_look(0, &screen.definition, &screen.animations)
        .expect("the first side's team menu");
    assert_eq!(menu.menu.mode, TeamMode::Single, "from Single");
    assert_eq!(
        menu.title,
        TeamMenuTitle::OwnTeam,
        "the first side's title is its own, whoever chose the mode, as in Ikemen-GO"
    );
    assert_eq!(team_menu_title(&screen, 1), None, "not before the first side's picks");
    assert!(!screen.state.shows_cursor(0), "no cursor before the team");
    screen.press(OTHER_PERSON, &[PlayerButton::A]);
    assert_eq!(screen.state.players[0].team, None, "the other person's keys do nothing");
    screen.press(CHOOSER, &[PlayerButton::A]);
    assert_eq!(screen.state.players[0].team, Some(TeamChoice::SINGLE));
    assert!(screen.state.shows_cursor(0));
    assert!(!screen.state.shows_cursor(1), "the other side's cursor waits");
    assert_eq!(
        screen.cell(0),
        CellPosition { row: 0, column: 0 },
        "the first side's cursor starts on its own start cell"
    );
    screen.press(OTHER_PERSON, &[PlayerButton::A]);
    assert_eq!(
        screen.state.players[0].pick_count(),
        0,
        "the other person's keys do nothing"
    );
    screen.press(CHOOSER, &[PlayerButton::A]);
    assert!(screen.state.players[0].is_done());
    assert_eq!(
        screen.state.players[0].last_pick().unwrap().character.reference,
        CharacterReference(0)
    );
    assert_eq!(screen.state.players[1].pick_count(), 0, "one press chooses one side");
    assert!(!screen.state.shows_cursor(1), "the other side's team comes first");
    assert_eq!(
        team_menu_title(&screen, 1),
        Some(TeamMenuTitle::EnemyTeam),
        "the second side's title is the enemy's, as in Ikemen-GO"
    );
    assert!(
        screen.state.stage_look().is_none(),
        "the stage shows once both sides are chosen"
    );

    // Simul for the second side: both its characters are the computer's too.
    screen.press(OTHER_PERSON, &[PlayerButton::A]);
    assert_eq!(screen.state.players[1].team, None, "the other person's keys do nothing");
    screen.press(CHOOSER, &[PlayerButton::Down]);
    screen.press(CHOOSER, &[PlayerButton::A]);
    assert_eq!(
        screen.state.players[1].team.map(|team| team.mode),
        Some(TeamMode::Simul)
    );
    assert!(screen.state.shows_cursor(1));
    assert_eq!(
        screen.cell(1),
        CellPosition { row: 0, column: 1 },
        "its cursor starts on its own start cell"
    );
    // The second side's start cell is empty: its first character is the first cell's, in the
    // palette of B, its second the one below, in the palette of A.
    screen.press(CHOOSER, &[PlayerButton::Left]);
    screen.press(CHOOSER, &[PlayerButton::B]);
    screen.press(CHOOSER, &[PlayerButton::Down]);
    screen.press(CHOOSER, &[PlayerButton::A]);
    assert!(screen.state.players[1].is_done());

    assert!(screen.state.stage_look().is_some(), "the stage comes last");
    assert!(!screen.state.stage.done);
    screen.press(OTHER_PERSON, &[PlayerButton::A]);
    assert!(!screen.state.stage.done, "the other person's keys do nothing");
    screen.press(CHOOSER, &[PlayerButton::A]);
    assert!(screen.state.stage.done);
    let SelectScreenEvent::Finished(parameters) = run_to_end(&mut screen) else {
        panic!("the screen should finish");
    };
    let picks = |side: usize| -> Vec<(usize, u8, PlayedBy)> {
        parameters.teams[side]
            .members()
            .iter()
            .map(|member| (member.character.reference.0, member.character.palette, member.played_by))
            .collect()
    };
    let computer = PlayedBy::Computer { level: 4 };
    assert_eq!(parameters.teams[0].mode, TeamMode::Single);
    assert_eq!(picks(0), [(0, 0, computer)], "the computer plays the first side");
    assert_eq!(parameters.teams[1].mode, TeamMode::Simul);
    assert_eq!(
        picks(1),
        [(0, 1, computer), (1, 0, computer)],
        "and both of the second side's characters"
    );
    assert_eq!(parameters.home_side, 0);
}

#[test]
fn in_training_the_chooser_picks_their_character_then_the_dummys_then_the_stage() {
    let mut screen = Screen::in_mode(SelectMode::Training { side: 0 });
    assert!(screen
        .state
        .team_menu_look(0, &screen.definition, &screen.animations)
        .is_none());
    assert!(screen.state.shows_cursor(0));
    assert!(!screen.state.shows_cursor(1), "the dummy's cursor waits");
    screen.press(0, &[PlayerButton::A]);
    assert!(screen.state.players[0].is_done());
    assert!(screen.state.shows_cursor(1), "the dummy's, with the chooser's keys");
    // The second person's keys do nothing.
    screen.press(1, &[PlayerButton::A]);
    assert_eq!(screen.state.players[1].pick_count(), 0);
    // The dummy's start cell is empty.
    screen.press(0, &[PlayerButton::Left]);
    screen.press(0, &[PlayerButton::A]);
    assert!(screen.state.players[1].is_done());
    assert!(!screen.state.stage.done);
    screen.press(0, &[PlayerButton::A]);
    assert!(screen.state.stage.done);
    let SelectScreenEvent::Finished(parameters) = run_to_end(&mut screen) else {
        panic!("the screen should finish");
    };
    assert!(parameters.teams.iter().all(|team| team.mode == TeamMode::Single));
    assert_eq!(
        parameters.teams.map(|team| team.members()[0].played_by),
        [PlayedBy::Person { input: 0 }, PlayedBy::Person { input: 1 }]
    );
    assert_eq!((parameters.home_side, parameters.match_number), (0, None));
}

#[test]
fn every_box_shows_its_own_sides_cursor_but_a_coop_partners_shows_its_pickers() {
    for mode in [
        SelectMode::Versus,
        SelectMode::TeamVersus,
        SelectMode::Training { side: 0 },
        SelectMode::Training { side: 1 },
        SelectMode::Watch { side: 0 },
        SelectMode::Watch { side: 1 },
        SelectMode::Arcade { side: 1 },
        SelectMode::Survival { side: 0 },
    ] {
        let screen = Screen::in_mode(mode);
        for side in [0, 1] {
            for index in 0..MOST_TEAM_MEMBERS {
                assert_eq!(
                    screen.state.box_layout_side(side, index),
                    side,
                    "{mode:?}: whoever picks for it"
                );
            }
        }
    }
    for chooser in [0, 1] {
        let screen = Screen::with_computer(SelectMode::TeamCoop { side: chooser }, RAMPED);
        assert_eq!(
            [0, 1].map(|index| screen.state.box_layout_side(chooser, index)),
            [chooser, 1 - chooser],
            "the partner's box shows the cursor of the other person, who picks it"
        );
        assert_eq!(screen.state.box_layout_side(1 - chooser, 0), 1 - chooser);
    }

    // In training the chooser picks the dummy with the dummy's side's cursor.
    let mut screen = Screen::in_mode(SelectMode::Training { side: 0 });
    screen.press(0, &[PlayerButton::A]);
    let look = screen.state.cursor_look(1, &screen.definition, &screen.animations);
    assert_eq!((look.visible, look.layout_side), (true, 1));
}

/// A team versus screen whose first side has picked Turns of `members` through its team menu,
/// which starts on Single.
fn team_versus_with_turns(members: usize) -> Screen {
    let mut screen = Screen::in_mode(SelectMode::TeamVersus);
    screen.press(0, &[PlayerButton::Down]);
    screen.press(0, &[PlayerButton::Down]);
    for _ in 2..members {
        screen.press(0, &[PlayerButton::Right]);
    }
    screen.press(0, &[PlayerButton::A]);
    screen
}

#[test]
fn each_team_versus_side_chooses_its_team_then_that_many_characters_then_the_stage() {
    let mut screen = Screen::in_mode(SelectMode::TeamVersus);
    let menu = |screen: &Screen, side: usize| {
        screen
            .state
            .team_menu_look(side, &screen.definition, &screen.animations)
            .map(|look| look.menu)
    };
    assert_eq!(
        [0, 1].map(|side| menu(&screen, side).map(|menu| menu.mode)),
        [Some(TeamMode::Single); 2],
        "both menus show at once, on their first item"
    );
    assert!(!screen.state.shows_cursor(0));
    assert_eq!(screen.state.shown_character(0, &screen.data), None);
    assert_eq!(screen.state.shown_name(0, 0, &screen.data), None);
    let sound = |group, number| SelectScreenEvent::PlaySound(mugen_sounds::SoundId::new(group, number));
    assert_eq!(screen.press(0, &[PlayerButton::Down]), [sound(101, 0)]);
    assert_eq!(screen.press(0, &[PlayerButton::Down]), [sound(101, 0)]);
    assert_eq!(menu(&screen, 0).unwrap().mode, TeamMode::Turns);
    assert_eq!(screen.press(0, &[PlayerButton::Right]), [sound(101, 1)]);
    assert_eq!(menu(&screen, 0).unwrap().choice().character_count, 3);
    assert_eq!(screen.press(0, &[PlayerButton::A]), [sound(101, 2)]);
    assert_eq!(
        screen.state.players[0].team,
        Some(TeamChoice {
            mode: TeamMode::Turns,
            character_count: 3
        })
    );
    assert!(menu(&screen, 0).is_none(), "the menu goes once confirmed");
    assert!(screen.state.shows_cursor(0));

    // Three picks with one cursor: the same character twice takes two palettes.
    screen.press(0, &[PlayerButton::A]);
    assert!(screen.state.shows_cursor(0), "the cursor goes on to the next member");
    assert_eq!(
        screen.cell(0),
        CellPosition { row: 0, column: 0 },
        "from where the last was"
    );
    assert!(screen.state.stage_look().is_none());
    screen.press(0, &[PlayerButton::A]);
    screen.press(0, &[PlayerButton::Down]);
    screen.press(0, &[PlayerButton::B]);
    assert!(screen.state.players[0].is_done());
    assert!(!screen.state.shows_cursor(0));
    assert!(
        screen.state.stage_look().is_none(),
        "the stage waits for the other side"
    );
    let done_boxes: Vec<_> = (0..MOST_TEAM_MEMBERS)
        .filter_map(|index| {
            screen
                .state
                .done_box_look(0, index, &screen.definition, &screen.animations)
        })
        .map(|look| look.position)
        .collect();
    let at = |row, column| screen.definition.cell_position(CellPosition { row, column });
    assert_eq!(
        done_boxes,
        [at(0, 0), at(0, 0), at(1, 0)],
        "a done box on each pick's cell"
    );

    // The second side: Simul, both on characters the first side has, then the stage.
    screen.press(1, &[PlayerButton::Down]);
    screen.press(1, &[PlayerButton::A]);
    screen.press(1, &[PlayerButton::Left]);
    screen.press(1, &[PlayerButton::A]);
    screen.press(1, &[PlayerButton::Down]);
    screen.press(1, &[PlayerButton::A]);
    assert!(screen.state.players[1].is_done());
    screen.press(1, &[PlayerButton::A]);
    assert!(screen.state.stage.done, "either side chooses the stage");
    let memory = screen.state.memory();
    let SelectScreenEvent::Finished(parameters) = run_to_end(&mut screen) else {
        panic!("the screen proceeds")
    };
    let picks = |side: usize| -> Vec<(usize, u8, PlayedBy)> {
        parameters.teams[side]
            .members()
            .iter()
            .map(|member| (member.character.reference.0, member.character.palette, member.played_by))
            .collect()
    };
    let person = |input| PlayedBy::Person { input };
    assert_eq!(parameters.teams[0].mode, TeamMode::Turns);
    assert_eq!(
        picks(0),
        [(0, 0, person(0)), (0, 1, person(0)), (1, 1, person(0))],
        "every member is the person's, each palette reserved"
    );
    assert_eq!(parameters.teams[1].mode, TeamMode::Simul);
    assert_eq!(
        picks(1),
        [(0, 0, person(1)), (1, 0, PlayedBy::Computer { level: 4 })],
        "no palette of the first is left, so the first; the partner is the computer's"
    );

    // What the next visit starts from.
    assert_eq!(
        memory.cells[0],
        [
            Some(CellPosition { row: 0, column: 0 }),
            Some(CellPosition { row: 0, column: 0 }),
            Some(CellPosition { row: 1, column: 0 }),
            None
        ]
    );
    assert_eq!(
        memory.team_menus[0],
        Some(TeamChoice {
            mode: TeamMode::Turns,
            character_count: 3
        })
    );
    assert_eq!(
        memory.team_menus[1],
        Some(TeamChoice {
            mode: TeamMode::Simul,
            character_count: 2
        })
    );
}

#[test]
fn a_later_visit_starts_each_menu_and_member_where_it_was_confirmed_last() {
    let screen = Screen::in_mode(SelectMode::TeamVersus);
    let mut memory = SelectMemory::default();
    memory.cells[0] = [
        Some(CellPosition { row: 1, column: 0 }),
        None,
        Some(CellPosition { row: 0, column: 2 }),
        None,
    ];
    memory.team_menus[0] = Some(TeamChoice {
        mode: TeamMode::Turns,
        character_count: 3,
    });
    let state = SelectScreenState::new(
        &screen.definition,
        &screen.background,
        memory.clone(),
        SelectMode::TeamVersus,
        COMPUTER,
    );
    let mut screen = Screen { state, ..screen };
    assert_eq!(
        screen.state.players[0].team_menu.choice(),
        memory.team_menus[0].unwrap()
    );
    assert_eq!(
        screen.state.players[1].team_menu.mode,
        TeamMode::Single,
        "the other layout side remembers nothing: its first item"
    );
    screen.press(0, &[PlayerButton::A]);
    assert_eq!(
        screen.cell(0),
        CellPosition { row: 1, column: 0 },
        "the first member's cell"
    );
    screen.press(0, &[PlayerButton::A]);
    assert_eq!(
        screen.cell(0),
        CellPosition { row: 1, column: 0 },
        "none remembered: where the last was"
    );
    screen.press(0, &[PlayerButton::A]);
    assert_eq!(
        screen.cell(0),
        CellPosition { row: 0, column: 2 },
        "the third member's cell"
    );
}

#[test]
fn names_go_one_under_another_for_each_pick_and_the_cursor() {
    let mut screen = team_versus_with_turns(3);
    let first = &screen.definition.players[0];
    assert_eq!(
        first.name_position(2),
        Vec2::new(10.0, 228.0),
        "0,14 apart without spacing"
    );
    assert_eq!(screen.definition.players[1].name_position(1), Vec2::new(295.0, 220.0));
    fn names(screen: &Screen) -> Vec<Option<&str>> {
        (0..MOST_TEAM_MEMBERS)
            .map(|index| screen.state.shown_name(0, index, &screen.data))
            .collect()
    }
    assert_eq!(names(&screen), [Some("Kung Fu Man"), None, None, None]);
    screen.press(0, &[PlayerButton::A]);
    screen.press(0, &[PlayerButton::Down]);
    assert_eq!(names(&screen), [Some("Kung Fu Man"), Some("Other"), None, None]);
    assert_eq!(
        screen.state.shown_character(0, &screen.data),
        Some(CharacterReference(1)),
        "the large portrait is the member being picked"
    );
    screen.press(0, &[PlayerButton::A]);
    screen.press(0, &[PlayerButton::Up]);
    screen.press(0, &[PlayerButton::Right]);
    screen.press(0, &[PlayerButton::A]);
    let last = screen.state.players[0].last_pick().unwrap().character.reference;
    assert_eq!(
        screen.state.shown_name(0, 2, &screen.data),
        Some(screen.data.characters[last.0].name.as_str()),
        "a pick from a random cell shows the name of the character it gave"
    );
    assert_eq!(
        screen.state.shown_character(0, &screen.data),
        Some(last),
        "then the last picked"
    );
}

#[test]
fn a_cloned_team_screen_replays_to_the_same_result() {
    let mut screen = team_versus_with_turns(4);
    let saved = (screen.state.clone(), screen.random, screen.input);
    let script: [[&[PlayerButton]; 2]; 8] = [
        [&[PlayerButton::A], &[PlayerButton::Down]],
        [&[], &[]],
        [&[PlayerButton::Right], &[PlayerButton::A]],
        [&[], &[]],
        [&[PlayerButton::A], &[PlayerButton::A]],
        [&[], &[]],
        [&[PlayerButton::Down], &[PlayerButton::C]],
        [&[], &[]],
    ];
    for held in script {
        screen.tick(held, false);
    }
    let finished = screen.state.clone();
    (screen.state, screen.random, screen.input) = saved;
    for held in script {
        screen.tick(held, false);
    }
    assert_eq!(screen.state, finished);
}

/// The large portraits that may still change on `screen`.
fn open_portraits(screen: &Screen) -> Vec<LargePortraitPlace> {
    screen.state.portraits_that_may_change().iter().collect()
}

#[test]
fn a_face_may_change_until_its_side_is_done_and_a_versus_portrait_until_its_first_pick() {
    use LargePortraitPlace::{Face, Versus};
    let mut screen = Screen::new();
    assert_eq!(open_portraits(&screen), LargePortraitPlace::ALL);
    screen.press(0, &[PlayerButton::A]);
    assert_eq!(open_portraits(&screen), [Face(1), Versus(1)]);
    screen.press(1, &[PlayerButton::Left]);
    screen.press(1, &[PlayerButton::A]);
    assert!(screen.state.stage_look().is_some());
    assert_eq!(open_portraits(&screen), [], "while the stage is chosen");

    let mut screen = team_versus_with_turns(2);
    assert_eq!(
        open_portraits(&screen),
        LargePortraitPlace::ALL,
        "with the other's team menu still shown"
    );
    screen.press(0, &[PlayerButton::A]);
    assert_eq!(open_portraits(&screen), [Face(0), Face(1), Versus(1)]);
    screen.press(0, &[PlayerButton::A]);
    assert_eq!(open_portraits(&screen), [Face(1), Versus(1)]);
}

#[test]
fn the_computers_face_never_changes_and_a_coop_sides_does_until_the_partner_is_picked() {
    use LargePortraitPlace::{Face, Versus};
    let mut screen = Screen::in_mode(SelectMode::Arcade { side: 0 });
    assert_eq!(open_portraits(&screen), [Face(0), Versus(0), Versus(1)]);
    screen.press(0, &[PlayerButton::A]);
    assert!(screen.state.players[1].is_done());
    assert_eq!(open_portraits(&screen), []);

    let mut screen = Screen::with_computer(SelectMode::TeamCoop { side: 0 }, RAMPED);
    screen.press(0, &[PlayerButton::A]);
    assert_eq!(screen.state.players[0].pick_count(), 1);
    assert_eq!(open_portraits(&screen), [Face(0), Versus(1)]);
    screen.press(1, &[PlayerButton::A]);
    assert!(screen.state.players[0].is_done());
    assert!(!open_portraits(&screen).contains(&Face(0)));
}

#[test]
fn no_large_portrait_changes_once_the_screen_is_leaving() {
    let mut screen = Screen::new();
    screen.tick([&[], &[]], true);
    assert_eq!(open_portraits(&screen), []);
}

#[test]
fn in_arcade_mode_the_computer_chooses_its_side_and_the_stage() {
    let mut screen = Screen::in_mode(SelectMode::Arcade { side: 0 });
    assert!(!screen.state.shows_cursor(1));
    assert_eq!(screen.state.shown_character(1, &screen.data), None);
    assert_eq!(screen.state.shown_name(1, 0, &screen.data), None);
    // The other player's input doesn't choose for the computer.
    screen.press(1, &[PlayerButton::A]);
    assert_eq!(screen.state.players[1].pick_count(), 0);
    screen.press(0, &[PlayerButton::A]);
    assert!(
        screen.state.players[1].is_done(),
        "the computer has drawn its character"
    );
    assert!(screen.state.stage.done, "and leaves the stage to chance");
    assert!(screen.state.stage_look().is_none(), "which doesn't show");
    let SelectScreenEvent::Finished(parameters) = run_to_end(&mut screen) else {
        panic!("the screen should finish");
    };
    assert_eq!(parameters.leader(0).played_by, PlayedBy::Person { input: 0 });
    assert_eq!(parameters.leader(1).played_by, PlayedBy::Computer { level: 4 });
    assert_eq!(parameters.home_side, 1, "the computer is the home team");
}

#[test]
fn the_computer_takes_a_free_palette() {
    let mut screen = Screen::in_mode(SelectMode::Arcade { side: 1 });
    screen.press(1, &[PlayerButton::Left]);
    screen.press(1, &[PlayerButton::A]);
    let person = screen.state.players[1].last_pick().unwrap().character;
    let computer = screen.state.players[0].last_pick().unwrap().character;
    if computer.reference == person.reference {
        assert_ne!(
            computer.palette, person.palette,
            "one character can't wear one palette twice"
        );
    } else {
        assert_eq!(computer.palette, 0, "the first palette without AI.RandomColor");
    }
}

#[test]
fn a_random_palette_is_one_the_character_has() {
    let mut random = Random::new(3);
    for _ in 0..100 {
        let palette = super::state::random_palette(0b1010_0100, &mut random);
        assert!([2, 5, 7].contains(&palette), "{palette}");
    }
    assert_eq!(super::state::random_palette(0, &mut random), 0);
}

/// The computer at 4 alone and at 6 in teams, as `arcade.AIramp` and `team.AIramp` could put it.
const RAMPED: ComputerSettings = ComputerSettings {
    level: 4,
    team_level: 6,
    ..COMPUTER
};

fn team_menu_title(screen: &Screen, side: usize) -> Option<TeamMenuTitle> {
    screen
        .state
        .team_menu_look(side, &screen.definition, &screen.animations)
        .map(|look| look.title)
}

#[test]
fn team_arcade_chooses_its_own_team_then_the_computers_on_the_other_layout() {
    let mut screen = Screen::with_computer(SelectMode::TeamArcade { side: 0 }, RAMPED);
    assert_eq!(team_menu_title(&screen, 0), Some(TeamMenuTitle::OwnTeam));
    assert_eq!(team_menu_title(&screen, 1), None, "not before the player's own picks");
    screen.press(1, &[PlayerButton::A]);
    assert_eq!(
        screen.state.players[0].team, None,
        "only the player who chose the mode chooses"
    );
    assert_eq!(screen.state.players[0].team_menu.mode, TeamMode::Single);
    screen.press(0, &[PlayerButton::Down]);
    screen.press(0, &[PlayerButton::A]);
    screen.press(0, &[PlayerButton::A]);
    screen.press(0, &[PlayerButton::A]);
    assert!(screen.state.players[0].is_done());
    assert!(!screen.state.shows_cursor(0));

    // The computer's menu, on the second side's layout, starts on Single and says it is the enemy's.
    assert_eq!(team_menu_title(&screen, 1), Some(TeamMenuTitle::EnemyTeam));
    assert_eq!(screen.state.players[1].team_menu.mode, TeamMode::Single);
    screen.press(1, &[PlayerButton::Down]);
    assert_eq!(
        screen.state.players[1].team_menu.mode,
        TeamMode::Single,
        "not the other's to move"
    );
    screen.press(0, &[PlayerButton::Down]);
    screen.press(0, &[PlayerButton::Down]);
    screen.press(0, &[PlayerButton::Left]);
    assert_eq!(
        screen.state.players[1].team_menu.choice(),
        TeamChoice {
            mode: TeamMode::Turns,
            character_count: 3
        },
        "left adds a member on the second side's layout"
    );
    assert!(screen.state.drawn_run().is_none());
    screen.press(0, &[PlayerButton::A]);
    let run = screen
        .state
        .drawn_run()
        .cloned()
        .expect("drawn once the computer's team is chosen");
    assert_eq!(run.side, 0);
    assert_eq!(run.computer_team.character_count, 3);
    assert!(screen.state.players[1].is_done(), "and filled from it");
    assert!(screen.state.stage_look().is_none(), "no stage to choose");
    let memory = screen.state.memory();
    let SelectScreenEvent::Finished(parameters) = run_to_end(&mut screen) else {
        panic!("the screen proceeds")
    };
    let computer = parameters.teams[1];
    assert_eq!(computer.mode, TeamMode::Turns);
    assert_eq!(
        computer
            .members()
            .iter()
            .map(|member| member.character.reference)
            .collect::<Vec<_>>(),
        run.current.opponents()
    );
    let level = PlayedBy::Computer { level: 6 };
    assert!(
        computer.members().iter().all(|member| member.played_by == level),
        "team.AIramp's level"
    );
    assert_eq!(
        parameters.teams[0]
            .members()
            .iter()
            .map(|member| member.played_by)
            .collect::<Vec<_>>(),
        [PlayedBy::Person { input: 0 }, level],
        "the person's Simul partner at the computer team's level"
    );
    assert_eq!(parameters.selected_stage, run.current.stage);
    assert_eq!(parameters.music_from, Some(run.current.opponent));
    assert_eq!(parameters.match_number, Some(1));
    assert_eq!(parameters.home_side, 1);
    assert_eq!(memory.team_menus[1].map(|choice| choice.character_count), Some(3));
    assert_eq!(memory.team_menus[0].map(|choice| choice.mode), Some(TeamMode::Simul));
    assert_eq!(
        memory.cells[1], [None; MOST_TEAM_MEMBERS],
        "the computer's picks aren't remembered"
    );

    // After a continue, both menus confirm themselves, silently, and the same team is met.
    let computer_settings = ComputerSettings {
        arcade_match: Some(run.current),
        ..RAMPED
    };
    let mut again = Screen::with_computer(SelectMode::TeamArcade { side: 0 }, computer_settings);
    again.state = SelectScreenState::new(
        &again.definition,
        &again.background,
        memory.clone(),
        SelectMode::TeamArcade { side: 0 },
        computer_settings,
    );
    again.state.continue_run();
    let events = again.tick([&[], &[]], false);
    assert!(events.is_empty(), "no done sound: {events:?}");
    assert_eq!(
        again.state.players[0].team.map(|choice| choice.mode),
        Some(TeamMode::Simul)
    );
    again.press(0, &[PlayerButton::Down]);
    again.press(0, &[PlayerButton::A]);
    again.press(0, &[PlayerButton::A]);
    again.tick([&[], &[]], false);
    assert_eq!(again.state.players[1].team, memory.team_menus[1], "confirmed by itself");
    assert!(again.state.drawn_run().is_none(), "the run goes on");
    let SelectScreenEvent::Finished(continued) = run_to_end(&mut again) else {
        panic!("the screen proceeds")
    };
    let characters = |team: SelectedTeam| -> Vec<CharacterReference> {
        team.members().iter().map(|member| member.character.reference).collect()
    };
    assert_eq!(continued.teams[1].mode, TeamMode::Turns);
    assert_eq!(
        characters(continued.teams[1]),
        characters(parameters.teams[1]),
        "the same opponents"
    );
    assert_eq!(
        continued.teams[0].leader().character.reference,
        CharacterReference(1),
        "characters picked again"
    );
}

/// Two people pick on one side in the co-op modes, each with a pad: only East on the pad of
/// the one who leads the mode, on its side, goes back to the title, whoever's turn it is to pick.
#[test]
fn in_the_coop_modes_only_the_choosers_pad_goes_back_with_east() {
    for (mode, chooser) in [
        (SelectMode::TeamCoop { side: 0 }, 0),
        (SelectMode::TeamCoop { side: 1 }, 1),
        (SelectMode::SurvivalCoop { side: 0 }, 0),
        (SelectMode::SurvivalCoop { side: 1 }, 1),
    ] {
        let partner = 1 - chooser;
        let mut screen = Screen::with_computer(mode, RAMPED);
        screen.press_pad_east(Some(partner));
        screen.press_pad_east(None);
        assert!(!screen.state.fade.is_fading_out(), "{mode:?}: before anyone picked");
        // The chooser has picked, and the partner is picking. The second side's cursor
        // starts on a cell whose character can't be picked.
        if chooser == 1 {
            screen.press(chooser, &[PlayerButton::Left]);
        }
        screen.press(chooser, &[PlayerButton::A]);
        assert_eq!(screen.state.players[chooser].pick_count(), 1, "{mode:?}");
        screen.press_pad_east(Some(partner));
        screen.press_pad_east(None);
        assert!(!screen.state.fade.is_fading_out(), "{mode:?}: while the partner picks");
        assert_eq!(screen.state.players[chooser].pick_count(), 1, "and it picks nothing");
        screen.press_pad_east(Some(chooser));
        assert!(screen.state.fade.is_fading_out(), "{mode:?}: the chooser goes back");
        assert_eq!(run_to_end(&mut screen), SelectScreenEvent::Cancelled);

        // Esc goes back whoever picks.
        let mut screen = Screen::with_computer(mode, RAMPED);
        screen.tick([&[], &[]], true);
        assert_eq!(run_to_end(&mut screen), SelectScreenEvent::Cancelled, "{mode:?}");
    }
}

/// Elsewhere any pad's East goes back, as before: either person's, or a pad no player holds.
#[test]
fn outside_the_coop_modes_any_pads_east_goes_back() {
    for mode in [
        SelectMode::Versus,
        SelectMode::TeamVersus,
        SelectMode::Arcade { side: 0 },
        SelectMode::TeamArcade { side: 0 },
        SelectMode::Survival { side: 0 },
        SelectMode::Watch { side: 0 },
        SelectMode::Training { side: 0 },
    ] {
        for pad in [Some(0), Some(1), None] {
            let mut screen = Screen::with_computer(mode, RAMPED);
            screen.press_pad_east(pad);
            assert_eq!(
                run_to_end(&mut screen),
                SelectScreenEvent::Cancelled,
                "{mode:?}, {pad:?}"
            );
        }
    }
}

#[test]
fn team_coops_partner_is_picked_with_the_other_persons_keys_and_shown_with_their_cursor() {
    let mut screen = Screen::with_computer(SelectMode::TeamCoop { side: 0 }, RAMPED);
    let partner_done = SelectScreenEvent::PlaySound(SoundId::new(100, 4));
    screen.definition.players[1].cursor_done_sound = Some(SoundId::new(100, 4));
    assert_eq!(team_menu_title(&screen, 0), None, "always Simul");
    assert!(screen.state.shows_cursor(0));
    let layout = |screen: &Screen| {
        screen
            .state
            .cursor_look(0, &screen.definition, &screen.animations)
            .layout_side
    };
    assert_eq!(layout(&screen), 0);
    screen.press(1, &[PlayerButton::A]);
    assert_eq!(
        screen.state.players[0].pick_count(),
        0,
        "the first pick is the first person's"
    );
    assert!(
        screen
            .press(0, &[PlayerButton::A])
            .contains(&SelectScreenEvent::PlaySound(SoundId::new(100, 1))),
        "the first pick plays the first layout's"
    );
    assert_eq!(layout(&screen), 1, "the partner's cursor has the other side's sprites");
    screen.press(0, &[PlayerButton::Down]);
    screen.press(0, &[PlayerButton::A]);
    assert_eq!(screen.state.players[0].pick_count(), 1, "the first person waits");
    assert_eq!(
        screen.cell(0),
        CellPosition { row: 0, column: 0 },
        "and doesn't move the cursor"
    );
    assert_eq!(team_menu_title(&screen, 1), None);
    screen.press(1, &[PlayerButton::Down]);
    assert!(
        screen.press(1, &[PlayerButton::A]).contains(&partner_done),
        "the partner's pick plays the done sound of the cursor it shows"
    );
    let done = |index| {
        screen
            .state
            .done_box_look(0, index, &screen.definition, &screen.animations)
            .map(|look| look.layout_side)
    };
    assert_eq!([done(0), done(1)], [Some(0), Some(1)]);

    // The first person chooses the computer's team: Single, against which the computer plays at
    // arcade.AIramp's level.
    assert_eq!(team_menu_title(&screen, 1), Some(TeamMenuTitle::EnemyTeam));
    screen.press(1, &[PlayerButton::A]);
    assert_eq!(screen.state.players[1].team, None);
    assert_eq!(screen.state.players[1].team_menu.mode, TeamMode::Single);
    screen.press(0, &[PlayerButton::A]);
    let SelectScreenEvent::Finished(parameters) = run_to_end(&mut screen) else {
        panic!("the screen proceeds")
    };
    let people = parameters.teams[0];
    assert_eq!(people.mode, TeamMode::Simul);
    assert_eq!(
        people
            .members()
            .iter()
            .map(|member| (member.character.reference.0, member.played_by))
            .collect::<Vec<_>>(),
        [(0, PlayedBy::Person { input: 0 }), (1, PlayedBy::Person { input: 1 })]
    );
    assert_eq!(parameters.teams[1].mode, TeamMode::Single);
    assert_eq!(parameters.leader(1).played_by, PlayedBy::Computer { level: 4 });
    assert_eq!(parameters.home_side, 1);
}

#[test]
fn survival_chooses_its_team_then_how_the_computers_fights_then_the_stage() {
    let mut screen = Screen::with_computer(SelectMode::Survival { side: 0 }, RAMPED);
    let menu = |screen: &Screen, side: usize| screen.state.players[side].team_menu;
    assert_eq!(team_menu_title(&screen, 0), Some(TeamMenuTitle::OwnTeam));
    assert_eq!(menu(&screen, 0).mode, TeamMode::Single);
    assert_eq!(team_menu_title(&screen, 1), None, "the computer's comes after");
    screen.press(0, &[PlayerButton::A]);
    screen.press(0, &[PlayerButton::A]);
    assert!(screen.state.players[0].is_done());
    assert!(screen.state.stage_look().is_none(), "not before the computer's team");

    // The computer's menu has every item, Turns included.
    assert_eq!(team_menu_title(&screen, 1), Some(TeamMenuTitle::EnemyTeam));
    assert_eq!(menu(&screen, 1).mode, TeamMode::Single);
    screen.press(0, &[PlayerButton::Down]);
    screen.press(0, &[PlayerButton::Down]);
    screen.press(0, &[PlayerButton::A]);
    assert_eq!(
        screen.state.players[1].team,
        Some(TeamChoice {
            mode: TeamMode::Turns,
            character_count: FEWEST_TURNS_MEMBERS
        })
    );
    assert!(screen.state.players[1].is_done(), "the computer draws its team");
    assert!(screen.state.stage_look().is_some(), "then the stage shows");
    screen.press(0, &[PlayerButton::A]);
    assert!(screen.state.stage.done);
    let SelectScreenEvent::Finished(parameters) = run_to_end(&mut screen) else {
        panic!("the screen proceeds")
    };
    assert_eq!(parameters.leader(0).played_by, PlayedBy::Person { input: 0 });
    assert_eq!(parameters.teams[1].mode, TeamMode::Turns);
    assert!(
        parameters.teams[1]
            .members()
            .iter()
            .all(|member| matches!(member.played_by, PlayedBy::Computer { .. })),
        "the computer plays its team"
    );
    assert_eq!(parameters.home_side, 1, "the computer's side is the home team");
    assert_eq!(parameters.match_number, None);
}

/// Three characters of order 1 and one of order 2, each with two palettes.
fn three_of_order_one() -> SelectData {
    let file = SelectFile::from_text(
        &TextFile::parse("[Characters]\na\nb\nc\nboss, order = 2\n"),
        mugen_text::NO_LANGUAGE,
    );
    let characters = file
        .character_lines()
        .map(|line| Some(character(&line.definition_path, &line.definition_path)))
        .collect();
    SelectData::new(
        2,
        3,
        &file,
        characters,
        Vec::new(),
        Vec::new(),
        stage("stages/start.def"),
    )
}

#[test]
fn survivals_computer_takes_each_of_order_1_once_before_any_again_in_palettes_not_on_screen() {
    let data = three_of_order_one();
    let mut roster = SurvivalRoster::new(&data);
    let mut random = Random::new(3);
    let person = crate::SelectedCharacter {
        reference: CharacterReference(0),
        palette: 0,
    };
    let alone = TeamChoice::SINGLE;
    let drawn: Vec<crate::SurvivalMember> = (0..12)
        .map(|_| crate::draw_survival_member(&data, &mut roster, alone, false, &[person], &mut random))
        .collect();
    let references: Vec<usize> = drawn.iter().map(|member| member.characters()[0].reference.0).collect();
    for turn in references.chunks(3) {
        let mut turn = turn.to_vec();
        turn.sort_unstable();
        assert_eq!(
            turn,
            [0, 1, 2],
            "each of order 1 once, none again before: {references:?}"
        );
    }
    for member in &drawn {
        let character = member.characters()[0];
        if character.reference == person.reference {
            assert_ne!(character.palette, person.palette, "not the person's palette");
        }
    }
    let pair = TeamChoice {
        mode: TeamMode::Simul,
        character_count: 2,
    };
    let member = crate::draw_survival_member(&data, &mut roster, pair, true, &[], &mut random);
    let [first, second] = member.characters() else {
        panic!("a pair: {member:?}")
    };
    assert_ne!(first.reference, second.reference, "two of the roster");
    for character in member.characters() {
        let palettes = data.characters[character.reference.0].palettes;
        assert!(palettes & (1 << character.palette) != 0, "a palette the character has");
    }
}

#[test]
fn survivals_first_member_is_the_first_its_roster_gives() {
    let mut screen = Screen::with_computer(SelectMode::Survival { side: 0 }, COMPUTER);
    screen.data = three_of_order_one();
    // The people's team, the pick, then the computer's team, which draws its member.
    for _ in 0..3 {
        screen.press(0, &[PlayerButton::A]);
    }
    let first = screen.state.players[1]
        .last_pick()
        .expect("the computer's member")
        .character;
    let roster = screen.state.survival_roster().expect("made as it was drawn").clone();
    // The run goes on with the rest of order 1 before the first comes again.
    let mut rest = roster;
    let mut random = Random::new(8);
    let mut next: Vec<usize> = (0..2)
        .map(|_| rest.draw(&screen.data, &[], &mut random).unwrap().0)
        .collect();
    next.push(first.reference.0);
    next.sort_unstable();
    assert_eq!(next, [0, 1, 2]);
}

#[test]
fn a_team_menu_shown_later_starts_its_elements_then_and_never_those_it_hides() {
    let elements = "p2.teammenu.bg.anim = 900\np2.teammenu.selftitle.anim = 900\n\
                    p2.teammenu.enemytitle.anim = 900\n";
    let actions = "[Begin Action 900]\n1,0, 0,0, 2\n1,1, 0,0, 2\n";
    let mut screen = Screen::in_mode(SelectMode::TeamArcade { side: 0 });
    screen.definition = SelectScreenDefinition::from_text(&TextFile::parse(&format!("{SELECT_INFO}{elements}")), "en");
    screen.animations = AnimationFile::from_text(&TextFile::parse(actions));
    // The player's own team, then a tick on the grid, then the pick: the computer's menu shows
    // from the pick's tick.
    screen.press(0, &[PlayerButton::A]);
    screen.tick([&[], &[]], false);
    assert_eq!(team_menu_title(&screen, 1), None);
    screen.tick([&[PlayerButton::A], &[]], false);
    let sprite = |frame: Option<mugen_animations::AnimationFrame>| frame.map(|frame| frame.sprite);
    let (first, second) = (Some(SpriteId::new(1, 0)), Some(SpriteId::new(1, 1)));
    let mut seen = Vec::new();
    for _ in 0..4 {
        let look = screen
            .state
            .team_menu_look(1, &screen.definition, &screen.animations)
            .expect("the computer's menu");
        seen.push((
            [
                sprite(look.frames.background),
                sprite(look.frames.enemy_title),
                sprite(look.frames.self_title),
            ],
            look.font,
        ));
        screen.tick([&[], &[]], false);
    }
    assert_eq!(
        seen,
        [
            ([first, first, first], TeamItemFont::Active),
            ([first, first, first], TeamItemFont::Active),
            ([second, second, first], TeamItemFont::Active),
            ([second, second, first], TeamItemFont::ActiveSecond),
        ],
        "from their first tick shown, as if the screen had just started; the title it hides stays \
         on its first frame"
    );
}

#[test]
fn in_watch_mode_chosen_by_the_second_player_the_drawn_titles_play_their_animations() {
    let elements = "p1.teammenu.selftitle.anim = 900\np1.teammenu.enemytitle.anim = 900\n\
                    p2.teammenu.selftitle.anim = 900\np2.teammenu.enemytitle.anim = 900\n";
    let actions = "[Begin Action 900]\n1,0, 0,0, 1\n1,1, 0,0, 100\n";
    const CHOOSER: usize = 1;
    let mut screen = Screen::in_mode(SelectMode::Watch { side: CHOOSER });
    screen.definition = SelectScreenDefinition::from_text(&TextFile::parse(&format!("{SELECT_INFO}{elements}")), "en");
    screen.animations = AnimationFile::from_text(&TextFile::parse(actions));
    let sprite = |frame: Option<mugen_animations::AnimationFrame>| frame.map(|frame| frame.sprite);
    let (first, second) = (Some(SpriteId::new(1, 0)), Some(SpriteId::new(1, 1)));
    // Past the actions' first frame: the drawn title, then the hidden one, on `side`'s menu.
    let titles = |screen: &mut Screen, side: usize| {
        screen.tick([&[], &[]], false);
        screen.tick([&[], &[]], false);
        let look = screen
            .state
            .team_menu_look(side, &screen.definition, &screen.animations)
            .expect("the side's team menu");
        match look.title {
            TeamMenuTitle::OwnTeam => [sprite(look.frames.self_title), sprite(look.frames.enemy_title)],
            TeamMenuTitle::EnemyTeam => [sprite(look.frames.enemy_title), sprite(look.frames.self_title)],
        }
    };
    assert_eq!(
        titles(&mut screen, 0),
        [second, first],
        "the first side's own title, which it draws, plays; the enemy's stays on its first frame"
    );
    // The first side's team and character, then the second side's menu.
    screen.press(CHOOSER, &[PlayerButton::A]);
    screen.press(CHOOSER, &[PlayerButton::A]);
    assert_eq!(team_menu_title(&screen, 1), Some(TeamMenuTitle::EnemyTeam));
    assert_eq!(
        titles(&mut screen, 1),
        [second, first],
        "the second side's enemy title, which it draws, plays; its own stays on its first frame"
    );
}

#[test]
fn a_cursor_sharing_a_cell_blinks_with_p2_cursor_blink_and_shows_again_once_they_part() {
    let mut screen = screen_with("p2.cursor.blink = 1\n");
    // The second player starts on the empty cell, next to the first's.
    screen.press(1, &[PlayerButton::Left]);
    assert_eq!(screen.cell(0), screen.cell(1));
    let mut shown = Vec::new();
    for _ in 0..12 {
        screen.tick([&[], &[]], false);
        assert!(screen.state.cursor_visible(0), "the first side's always shows");
        shown.push(screen.state.cursor_visible(1));
    }
    // Counted from the screen's start, the frames 3 to 14: out from the fourth, in turn every
    // four.
    assert_eq!(
        shown,
        [true, false, false, false, false, true, true, true, true, false, false, false]
    );
    screen.press(1, &[PlayerButton::Right]);
    assert!(screen.state.cursor_visible(1), "apart, it shows");

    let mut screen = screen_with(
        "p2.cursor.blink = 0
",
    );
    screen.press(1, &[PlayerButton::Left]);
    for _ in 0..12 {
        screen.tick([&[], &[]], false);
        assert!(
            screen.state.cursor_visible(1),
            "with p2.cursor.blink = 0 it always shows"
        );
    }
    assert!(
        Screen::new().definition.cursors_blink_when_shared,
        "a motif that doesn't write p2.cursor.blink blinks"
    );
}

#[test]
fn cell_and_team_menu_elements_play_their_animations_from_the_screens_start() {
    let elements = "cell.bg.anim = 900\ncell.random.anim = 901\n\
                    p1.teammenu.bg.anim = 900\np1.teammenu.selftitle.anim = 901\n\
                    p1.teammenu.value.icon.anim = 900\np1.teammenu.value.empty.icon.anim = 901\n";
    let actions = "[Begin Action 900]\n1,0, 0,0, 2\n1,1, 0,0, 2\n[Begin Action 901]\n2,0, 0,0, 1\n2,1, 0,0, 1\n";
    let mut screen = Screen::in_mode(SelectMode::TeamVersus);
    screen.definition = SelectScreenDefinition::from_text(&TextFile::parse(&format!("{SELECT_INFO}{elements}")), "en");
    screen.animations = AnimationFile::from_text(&TextFile::parse(actions));
    let sprite = |frame: Option<mugen_animations::AnimationFrame>| frame.map(|frame| frame.sprite);
    let (first, second) = (Some(SpriteId::new(1, 0)), Some(SpriteId::new(1, 1)));
    let (other_first, other_second) = (Some(SpriteId::new(2, 0)), Some(SpriteId::new(2, 1)));
    let mut ticks = Vec::new();
    for _ in 0..4 {
        screen.tick([&[], &[]], false);
        let cells = screen.state.cell_frames(&screen.definition, &screen.animations);
        let menu = screen
            .state
            .team_menu_look(0, &screen.definition, &screen.animations)
            .expect("side 1 chooses its team")
            .frames;
        ticks.push([
            sprite(cells.background),
            sprite(cells.random),
            sprite(menu.background),
            sprite(menu.self_title),
            sprite(menu.value_icon),
            sprite(menu.value_empty_icon),
            sprite(menu.item_cursor),
        ]);
    }
    assert_eq!(
        ticks,
        [
            [first, other_first, first, other_first, first, other_first, None],
            [first, other_second, first, other_second, first, other_second, None],
            [second, other_first, second, other_first, second, other_first, None],
            [second, other_second, second, other_second, second, other_second, None],
        ],
        "every element its own action; the item cursor has none"
    );
}

/// A select screen showing a demo of its two characters, the first side's the one far from its
/// cursor, and that demo.
fn demo_screen() -> (Screen, GameParameters) {
    let mut screen = Screen::new();
    let far = CharacterReference(1);
    let demo = (0..100)
        .filter_map(|_| demo_parameters(&screen.data, 8, &mut screen.random))
        .find(|demo| demo.leader(0).character.reference == far)
        .expect("a hundred demos have both characters");
    screen.state = screen.state.clone().showing_demo(demo);
    (screen, demo)
}

/// The demo's cursors walk to what was drawn, a cell at a time, and the match goes on as drawn.
#[test]
fn a_demo_select_screen_walks_to_the_match_drawn_and_hands_it_on() {
    let (mut screen, demo) = demo_screen();
    let stage_done = SelectScreenEvent::PlaySound(SoundId::new(100, 3));
    let cursor_move = SelectScreenEvent::PlaySound(SoundId::new(100, 0));
    let cursor_done = SelectScreenEvent::PlaySound(SoundId::new(100, 1));
    let targets = [0, 1].map(|side| screen.data.cell_of(demo.leader(side).character.reference).unwrap());
    assert_ne!(screen.cell(0), targets[0], "a walk to see");
    let mut first_picks = [None; 2];
    let mut finished = None;
    for count in 0..1000 {
        let tick = screen.state.tick;
        let before = screen.cell(0);
        // People's buttons pick nothing: A on every other tick.
        let held: &[PlayerButton] = if count % 2 == 0 { &[PlayerButton::A] } else { &[] };
        let events = screen.tick([held, held], false);
        if screen.cell(0) != before {
            assert!(events.contains(&cursor_move), "a walk sounds as a person's");
            assert!(
                matches!(screen.data.cell(screen.cell(0)), SelectCell::Character(_)),
                "it stops on characters alone"
            );
        }
        for (side, first_pick) in first_picks.iter_mut().enumerate() {
            let picked = screen.state.players[side].last_pick();
            if let (None, Some(pick)) = (*first_pick, picked) {
                *first_pick = Some(tick);
                assert_eq!(pick.character, demo.leader(side).character);
                assert_eq!(pick.cell, targets[side], "picked on its own cell");
                assert_eq!(side == 0, events.contains(&cursor_done), "only the first has a sound");
            }
        }
        assert!(!events.contains(&stage_done), "no stage is chosen in sight");
        assert!(screen.state.stage_look().is_none(), "nor shown");
        finished = events.into_iter().find_map(|event| match event {
            SelectScreenEvent::Finished(parameters) => Some(parameters),
            _ => None,
        });
        if finished.is_some() {
            break;
        }
    }
    assert_eq!(finished, Some(demo));
    let [first, second] = first_picks.map(|tick| tick.expect("each side picks"));
    assert!((120..180).contains(&first), "long enough to see: {first}");
    assert!((180..240).contains(&second), "one after the other: {second}");
}

#[test]
fn a_demo_picks_a_character_past_the_grid_where_its_cursor_is() {
    let (mut screen, demo) = demo_screen();
    let file = SelectFile::from_text(&TextFile::parse(SELECT_DEF), mugen_text::NO_LANGUAGE);
    let characters = vec![
        Some(character("chars/kfm/kfm.def", "Kung Fu Man")),
        None,
        None,
        Some(character("chars/other/custom.def", "Other")),
    ];
    let stages = file.stage_paths().iter().map(|path| stage(path)).collect();
    screen.data = SelectData::new(1, 1, &file, characters, stages, Vec::new(), stage("stages/start.def"));
    let far = demo.leader(0).character;
    assert_eq!(screen.data.cell_of(far.reference), None);
    let start = screen.cell(0);
    while screen.state.players[1].pick_count() == 0 {
        assert!(screen.state.tick < 1000, "each side picks");
        screen.tick([&[], &[]], false);
    }
    assert_eq!(run_to_end(&mut screen), SelectScreenEvent::Finished(demo));
    let pick = screen.state.players[0].last_pick().unwrap();
    assert_eq!((pick.character, pick.cell), (far, start));
}

#[test]
fn a_demo_select_screen_cancelled_while_leaving_goes_back_to_the_title() {
    let (mut screen, _) = demo_screen();
    screen.state.cancel(&screen.definition);
    assert_eq!(run_to_end(&mut screen), SelectScreenEvent::Cancelled);
}

#[test]
fn a_side_chosen_from_outside_follows_no_input_and_takes_what_it_is_set() {
    let mut screen = Screen::new();
    screen.state = screen
        .state
        .clone()
        .with_side_chosen_from_outside(1)
        .with_stage_chooser(StageChooser::Outside);
    // The second player's buttons move nothing.
    screen.press(1, &[PlayerButton::Right]);
    screen.press(1, &[PlayerButton::A]);
    assert_eq!(screen.cell(1), CellPosition { row: 0, column: 1 });
    assert_eq!(screen.state.players[1].pick_count(), 0);

    // The first picks with its own; the stage waits for the outside.
    screen.press(0, &[PlayerButton::A]);
    screen.press(0, &[PlayerButton::Right]);
    screen.press(0, &[PlayerButton::A]);
    assert!(!screen.state.stage.done, "the stage is chosen from outside");

    let moved = screen
        .state
        .move_cursor_from_outside(1, CellPosition { row: 1, column: 0 }, &screen.definition);
    assert!(moved);
    assert_eq!(screen.cell(1), CellPosition { row: 1, column: 0 });
    let kfm = CharacterReference(0);
    screen
        .state
        .pick_from_outside(1, kfm, 0, &screen.definition, &screen.data);
    let first_palette = screen.state.players[0].last_pick().unwrap().character.palette;
    let second = screen.state.players[1].last_pick().unwrap().character;
    assert_eq!(second.reference, kfm);
    assert_ne!(second.palette, first_palette, "a taken palette gives the next free one");
    let stage = StageChoice::Stage(StageReference(1));
    assert_eq!(
        screen.state.choose_stage_from_outside(stage, &screen.definition),
        Some(SoundId::new(100, 3))
    );
    assert!(
        matches!(run_to_end(&mut screen), SelectScreenEvent::Finished(parameters)
        if parameters.selected_stage == StageReference(1) && parameters.leader(1).character == second)
    );
}

#[test]
fn a_stage_nobody_chooses_is_left_to_chance_once_both_are_done() {
    let mut screen = Screen::new();
    screen.state = screen.state.clone().with_stage_chooser(StageChooser::Nobody);
    screen.press(0, &[PlayerButton::A]);
    // The second player starts on the empty cell.
    screen.press(1, &[PlayerButton::Left]);
    screen.press(1, &[PlayerButton::A]);
    assert!(!screen.state.stage_shown, "no stage shows");
    assert!(matches!(run_to_end(&mut screen), SelectScreenEvent::Finished(_)));
}

#[test]
fn a_sessions_random_stages_go_through_every_offered_stage_before_one_comes_again() {
    let mut screen = Screen::new();
    let offered = screen.data.offered_stage_count();
    assert!(offered > 1, "{offered}");
    let mut stage_bag = StageBag::default();
    let mut stages = Vec::new();
    for _ in 0..3 * offered {
        // One visit after another, each leaving the next its bag as the game does.
        let memory = SelectMemory {
            stage_bag,
            ..SelectMemory::default()
        };
        screen.state = SelectScreenState::new(
            &screen.definition,
            &screen.background,
            memory,
            SelectMode::Versus,
            COMPUTER,
        )
        .with_stage_chooser(StageChooser::Nobody);
        screen.press(0, &[PlayerButton::A]);
        screen.press(1, &[PlayerButton::Left]);
        screen.press(1, &[PlayerButton::A]);
        let SelectScreenEvent::Finished(parameters) = run_to_end(&mut screen) else {
            panic!("both picked: on to the fight");
        };
        stages.push(parameters.selected_stage.0);
        stage_bag = screen.state.memory().stage_bag;
    }
    for round in stages.chunks(offered) {
        let mut sorted = round.to_vec();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..offered).collect::<Vec<_>>(), "{stages:?}");
    }
}
