use mugen_animations::AnimationFile;
use mugen_backgrounds::BackgroundDefinition;
use mugen_config::GameSettings;
use mugen_input::{ButtonSet, FrameInput, FunctionKey, FunctionKeySet, PlayerButton, TickInput};
use mugen_sounds::SoundId;
use mugen_sprites::Color;
use mugen_text::TextFile;

use super::*;
use crate::options::settings::{reset_team_page, StepDirection, NO_TIME_LIMIT};
use crate::options::state::MESSAGE_TICKS;
use crate::UNFADED_LEVEL;

pub(super) const MOVE: SoundId = SoundId::new(100, 0);
pub(super) const DONE: SoundId = SoundId::new(100, 1);
pub(super) const CANCEL: SoundId = SoundId::new(100, 2);

const SOURCE: &str = "\
[Option Info]
fadein.time = 2
fadeout.time = 3
cursor.move.snd = 100,0
cursor.done.snd = 100,1
cancel.snd = 100,2
";

/// The rows of the main page, by name, as indexes.
const DIFFICULTY: usize = 0;
const LIFE: usize = 1;
const TIME_LIMIT: usize = 2;
const MASTER_VOLUME: usize = 4;
pub(super) const INPUT_CONFIG: usize = 7;
const TEAM_CONFIG: usize = 8;
const ADVANCED: usize = 9;
const LOAD_OR_SAVE: usize = 10;
const MAIN_DEFAULTS: usize = 11;
const RETURN_TO_TITLE: usize = 12;
/// The rows of the team page, by name, as indexes.
const SINGLE_AGAINST_SIMUL_LIFE: usize = 0;
const KNOCKED_OUT_PLAYER: usize = 1;
const TEAM_DEFAULTS: usize = 2;

pub(super) struct Screen {
    definition: OptionScreenDefinition,
    background: BackgroundDefinition,
    animations: AnimationFile,
    pub(super) settings: GameSettings,
    pub(super) state: OptionsScreenState,
    input: TickInput,
}

impl Screen {
    pub(super) fn new() -> Self {
        Self::with_settings(GameSettings::default())
    }

    pub(super) fn with_settings(settings: GameSettings) -> Self {
        Self::on_host(settings, false)
    }

    /// The screen on a host that remaps controls itself, or one that doesn't.
    pub(super) fn on_host(settings: GameSettings, host_remaps_controls: bool) -> Self {
        let text = TextFile::parse(SOURCE);
        let definition = OptionScreenDefinition::from_text(&text, "en");
        let background = BackgroundDefinition::default();
        let state = OptionsScreenState::new(&definition, &background, host_remaps_controls);
        let mut screen = Self {
            definition,
            background,
            animations: AnimationFile::default(),
            settings,
            state,
            input: TickInput::default(),
        };
        screen.wait_for_the_fade_in();
        screen
    }

    /// Runs until the screen takes input.
    fn wait_for_the_fade_in(&mut self) {
        while self.state.fade.is_fading() {
            self.idle();
        }
    }

    pub(super) fn frame(&mut self, frame: FrameInput) -> Vec<OptionsScreenEvent> {
        self.input = self.input.next_frame(frame);
        self.state.tick(
            &self.definition,
            &self.background,
            &self.animations,
            &self.input,
            &mut self.settings,
        )
    }

    pub(super) fn idle(&mut self) -> Vec<OptionsScreenEvent> {
        self.frame(FrameInput::NONE)
    }

    /// Presses and lets go, and gives what the press did.
    pub(super) fn tap(&mut self, frame: FrameInput) -> Vec<OptionsScreenEvent> {
        let events = self.frame(frame);
        self.idle();
        events
    }

    pub(super) fn press(&mut self, button: PlayerButton) -> Vec<OptionsScreenEvent> {
        self.tap(held(button))
    }

    pub(super) fn escape(&mut self) -> Vec<OptionsScreenEvent> {
        self.tap(FrameInput {
            exit_held: true,
            ..FrameInput::NONE
        })
    }

    pub(super) fn function_key(&mut self, key: FunctionKey) -> Vec<OptionsScreenEvent> {
        self.tap(FrameInput {
            function_keys_held: FunctionKeySet::EMPTY.with(key),
            ..FrameInput::NONE
        })
    }

    /// Moves the main page's cursor down to `row`.
    pub(super) fn go_to(&mut self, row: usize) {
        while self.state.cursor(0) != row {
            self.press(PlayerButton::Down);
        }
    }

    /// The value text of the row under the cursor.
    fn shown(&self) -> String {
        let value = self.state.value(&self.settings, 0, self.state.row(0));
        value.expect("a row with a value").to_string()
    }
}

/// The rows of `page` in a game that offers every one of them.
pub(super) fn every_row(page: OptionsPage) -> Vec<OptionRow> {
    page.rows(OfferedRows::EVERY).iter().collect()
}

pub(super) fn held(button: PlayerButton) -> FrameInput {
    FrameInput {
        held: [ButtonSet::EMPTY.with(button), ButtonSet::EMPTY],
        ..FrameInput::NONE
    }
}

#[test]
fn the_pages_have_their_rows_and_blank_rows() {
    let main = OptionsPage::Main.rows(OfferedRows::EVERY);
    let labels: Vec<_> = main.iter().map(|row| row.label()).collect();
    assert_eq!(
        labels,
        [
            "Difficulty Level",
            "Life",
            "Time Limit",
            "Game Speed",
            "Master Volume",
            "SFX Volume",
            "BGM Volume",
            "Input Config",
            "Team Config",
            "Advanced",
            "Options File",
            "Default Values",
            "Return",
        ]
    );
    assert_eq!(main.row(INPUT_CONFIG), OptionRow::InputConfig);
    assert_eq!(main.row(TEAM_CONFIG), OptionRow::TeamConfig);
    assert_eq!(main.row(ADVANCED), OptionRow::Advanced);
    assert_eq!(main.row(LOAD_OR_SAVE), OptionRow::OptionsFile);
    assert_eq!(main.row(MAIN_DEFAULTS), OptionRow::MainDefaults);
    assert_eq!(main.row(RETURN_TO_TITLE), OptionRow::ReturnToTitle);
    // Two slots a row, and one between groups: before the volumes, the pages, and the file with
    // the reset and the way back.
    let slots: Vec<_> = (0..main.count()).map(|index| main.row_slot(index)).collect();
    assert_eq!(slots, [0, 2, 4, 6, 9, 11, 13, 16, 18, 20, 23, 25, 27]);
    assert_eq!(main.row_slots(), 29);
    assert_eq!(OptionsPage::Main.title(), "OPTIONS");
    assert_eq!(OptionsPage::Main.columns(), 1);

    let team = OptionsPage::Team.rows(OfferedRows::EVERY);
    assert_eq!(
        every_row(OptionsPage::Team),
        [
            OptionRow::Setting(OptionSetting::SingleAgainstSimulLife),
            OptionRow::Setting(OptionSetting::KnockedOutPlayer),
            OptionRow::TeamDefaults,
            OptionRow::ReturnToMain,
        ]
    );
    assert_eq!((team.row_slot(TEAM_DEFAULTS), team.row_slots()), (5, 9));
    assert_eq!(OptionsPage::Team.title(), "TEAM CONFIG");

    let input = OptionsPage::Input.rows(OfferedRows::EVERY);
    assert_eq!(OptionsPage::Input.columns(), 2);
    assert_eq!(OptionsPage::Input.title(), "INPUT CONFIG");
    // The players' names take the first row.
    let slots: Vec<_> = (0..input.count()).map(|index| input.row_slot(index)).collect();
    assert_eq!(slots, [2, 5, 7, 10, 12]);
}

#[test]
fn the_rows_a_key_leads_to_show_it_as_ikemen_writes_it() {
    assert_eq!(OptionRow::InputConfig.hint(), Some("(F1)"));
    assert_eq!(OptionRow::TeamConfig.hint(), None, "reached by its row alone");
    assert_eq!(OptionRow::KeyConfig.hint(), Some("(F1)"));
    assert_eq!(OptionRow::JoystickConfig.hint(), Some("(F2)"));
    assert_eq!(OptionRow::ReturnToTitle.hint(), Some("(Esc)"));
    assert_eq!(OptionRow::ReturnToMain.hint(), Some("(Esc)"));
    let life = OptionRow::Setting(OptionSetting::Life);
    assert_eq!(life.hint(), None);
    assert!(life.has_value() && !OptionRow::InputConfig.has_value());
}

#[test]
fn the_stock_settings_show_their_values() {
    let screen = Screen::with_settings(GameSettings::UNWRITTEN);
    let shown = |page: OptionsPage| -> Vec<String> {
        let rows = page.rows(OfferedRows::EVERY).iter();
        rows.filter_map(|row| screen.state.value(&screen.settings, 0, row))
            .map(|value| value.to_string())
            .collect()
    };
    assert_eq!(
        shown(OptionsPage::Main),
        ["4", "100%", "99", "Normal", "100%", "80%", "75%", "Load"]
    );
    assert_eq!(shown(OptionsPage::Team), ["150%", "Yes"]);
}

/// Each value `setting` goes through as it is stepped `times` times in `direction`, from what
/// `start` writes into the settings.
fn stepped(
    setting: OptionSetting,
    start: impl FnOnce(&mut GameSettings),
    direction: StepDirection,
    times: usize,
) -> Vec<String> {
    let mut settings = GameSettings::UNWRITTEN;
    start(&mut settings);
    (0..times)
        .map(|_| {
            let before = setting.value(&settings, 0);
            let changed = setting.step(&mut settings, 0, direction);
            let value = setting.value(&settings, 0);
            assert_eq!(changed, value != before, "it says whether it changed");
            value.to_string()
        })
        .collect()
}

#[test]
fn difficulty_steps_from_1_to_8() {
    let from = |difficulty| move |settings: &mut GameSettings| settings.difficulty = difficulty;
    let difficulty = OptionSetting::Difficulty;
    assert_eq!(stepped(difficulty, from(2), StepDirection::Down, 2), ["1", "1"]);
    assert_eq!(stepped(difficulty, from(7), StepDirection::Up, 2), ["8", "8"]);
}

/// Writes `percent` as the life.
fn life_of(percent: i32) -> impl FnOnce(&mut GameSettings) {
    move |settings| settings.life_percent = percent
}

#[test]
fn life_steps_by_tens_from_10_to_300_percent() {
    let life = OptionSetting::Life;
    assert_eq!(
        stepped(life, life_of(30), StepDirection::Down, 3),
        ["20%", "10%", "10%"]
    );
    assert_eq!(stepped(life, life_of(290), StepDirection::Up, 2), ["300%", "300%"]);
    let lone = OptionSetting::SingleAgainstSimulLife;
    assert_eq!(stepped(lone, |_| {}, StepDirection::Up, 1), ["160%"]);
}

#[test]
fn values_a_file_writes_out_of_range_step_back_toward_it_and_keep_their_offset() {
    let life = OptionSetting::Life;
    assert_eq!(stepped(life, life_of(305), StepDirection::Up, 1), ["305%"]);
    assert_eq!(stepped(life, life_of(305), StepDirection::Down, 2), ["295%", "285%"]);
    assert_eq!(stepped(life, life_of(5), StepDirection::Down, 1), ["5%"]);
    assert_eq!(stepped(life, life_of(5), StepDirection::Up, 1), ["15%"]);
}

#[test]
fn time_limit_steps_one_count_at_a_time_and_below_0_has_none() {
    let from = |counts| move |settings: &mut GameSettings| settings.round_time = counts;
    let limit = OptionSetting::TimeLimit;
    assert_eq!(stepped(limit, from(99), StepDirection::Up, 2), ["100", "101"]);
    assert_eq!(stepped(limit, from(1), StepDirection::Down, 3), ["0", "None", "None"]);
    assert_eq!(stepped(limit, from(NO_TIME_LIMIT), StepDirection::Up, 1), ["0"]);
    assert_eq!(stepped(limit, from(999), StepDirection::Up, 2), ["1000", "1000"]);
}

#[test]
fn game_speed_goes_from_slow_9_to_fast_9() {
    let from = |steps| move |settings: &mut GameSettings| settings.game_speed = steps;
    let speed = OptionSetting::GameSpeed;
    assert_eq!(
        stepped(speed, from(1), StepDirection::Down, 3),
        ["Normal", "Slow 1", "Slow 2"]
    );
    assert_eq!(stepped(speed, from(8), StepDirection::Up, 2), ["Fast 9", "Fast 9"]);
    assert_eq!(stepped(speed, from(-8), StepDirection::Down, 2), ["Slow 9", "Slow 9"]);
}

#[test]
fn volumes_go_from_0_to_100_percent() {
    let quiet = |settings: &mut GameSettings| settings.volumes.master = 1;
    let loud = |settings: &mut GameSettings| settings.volumes.music = 99;
    assert_eq!(
        stepped(OptionSetting::MasterVolume, quiet, StepDirection::Down, 2),
        ["0%", "0%"]
    );
    assert_eq!(
        stepped(OptionSetting::MusicVolume, loud, StepDirection::Up, 2),
        ["100%", "100%"]
    );
}

#[test]
fn player_koed_lose_says_yes_or_no() {
    let fights_on = |fights_on| move |settings: &mut GameSettings| settings.ai_partner_keeps_fighting = fights_on;
    let lose = OptionSetting::KnockedOutPlayer;
    assert_eq!(stepped(lose, fights_on(false), StepDirection::Up, 2), ["No", "No"]);
    assert_eq!(stepped(lose, fights_on(true), StepDirection::Down, 1), ["Yes"]);
}

/// The layout makes room for every value a row may show: each one left and right reach, the ends
/// included, and both of what Options File does.
#[test]
fn every_value_a_row_reaches_is_listed_once_from_the_lowest() {
    let texts = |row: OptionRow| -> Vec<String> { row.every_value().iter().map(ToString::to_string).collect() };
    assert_eq!(
        texts(OptionRow::Setting(OptionSetting::Difficulty)),
        ["1", "2", "3", "4", "5", "6", "7", "8"]
    );
    assert_eq!(
        texts(OptionRow::Setting(OptionSetting::KnockedOutPlayer)),
        ["Yes", "No"]
    );
    assert_eq!(
        texts(OptionRow::Setting(OptionSetting::Joystick)),
        ["Disabled", "Enabled"]
    );
    assert_eq!(texts(OptionRow::OptionsFile), ["Load", "Save"]);
    let limits = texts(OptionRow::Setting(OptionSetting::TimeLimit));
    assert_eq!(
        (limits.len(), limits[0].as_str(), limits[1].as_str()),
        (1002, "None", "0")
    );
    assert_eq!(texts(OptionRow::KeyConfig), Vec::<String>::new());
}

#[test]
fn the_team_defaults_are_the_stock_files_150_percent_and_losing_on_a_knock_out() {
    let mut settings = GameSettings::UNWRITTEN;
    settings.single_against_simul_life = 250;
    settings.ai_partner_keeps_fighting = true;
    settings.difficulty = 8;
    reset_team_page(&mut settings);
    assert_eq!(settings.single_against_simul_life, 150);
    assert!(!settings.ai_partner_keeps_fighting);
    assert_eq!(settings.difficulty, 8, "the main page's stay");
}

#[test]
fn the_cursor_wraps_with_the_move_sound() {
    let mut screen = Screen::new();
    assert_eq!(screen.press(PlayerButton::Up), [OptionsScreenEvent::PlaySound(MOVE)]);
    assert_eq!(screen.state.cursor(0), RETURN_TO_TITLE);
    assert_eq!(screen.press(PlayerButton::Down), [OptionsScreenEvent::PlaySound(MOVE)]);
    assert_eq!(screen.state.cursor(0), DIFFICULTY);
}

#[test]
fn a_changed_value_plays_the_move_sound_and_goes_into_the_settings() {
    let mut screen = Screen::new();
    screen.go_to(LIFE);
    assert_eq!(screen.press(PlayerButton::Right), [OptionsScreenEvent::PlaySound(MOVE)]);
    assert_eq!(screen.settings.life_percent, 110);
    screen.go_to(MASTER_VOLUME);
    assert_eq!(
        screen.press(PlayerButton::Left),
        [OptionsScreenEvent::PlaySound(MOVE), OptionsScreenEvent::VolumesChanged]
    );
    assert_eq!(screen.settings.volumes.master, 99);
    assert_eq!(
        screen.press(PlayerButton::Right),
        [OptionsScreenEvent::PlaySound(MOVE), OptionsScreenEvent::VolumesChanged]
    );
    assert_eq!(
        screen.press(PlayerButton::Right),
        [],
        "a value at its end stays, silently"
    );
}

#[test]
fn choosing_a_row_with_a_value_does_nothing() {
    let mut screen = Screen::new();
    for row in [DIFFICULTY, TIME_LIMIT, MASTER_VOLUME] {
        screen.go_to(row);
        assert_eq!(screen.press(PlayerButton::A), []);
        assert_eq!(screen.state.page(), OptionsPage::Main);
    }
}

#[test]
fn the_team_page_opens_from_its_row_and_esc_and_return_come_back() {
    let mut screen = Screen::new();
    screen.go_to(TEAM_CONFIG);
    assert_eq!(screen.press(PlayerButton::A), [OptionsScreenEvent::PlaySound(DONE)]);
    assert_eq!(
        (screen.state.page(), screen.state.cursor(0)),
        (OptionsPage::Team, SINGLE_AGAINST_SIMUL_LIFE)
    );
    screen.go_to(KNOCKED_OUT_PLAYER);
    screen.press(PlayerButton::Right);
    assert!(screen.settings.ai_partner_keeps_fighting);
    assert_eq!(screen.escape(), [OptionsScreenEvent::PlaySound(CANCEL)]);
    assert_eq!(
        (screen.state.page(), screen.state.cursor(0)),
        (OptionsPage::Main, TEAM_CONFIG)
    );
    screen.press(PlayerButton::A);
    screen.go_to(TEAM_DEFAULTS);
    assert_eq!(screen.press(PlayerButton::A), [OptionsScreenEvent::PlaySound(DONE)]);
    assert!(!screen.settings.ai_partner_keeps_fighting);
    assert_eq!(screen.settings.single_against_simul_life, 150);
    screen.press(PlayerButton::Down);
    assert_eq!(screen.press(PlayerButton::A), [OptionsScreenEvent::PlaySound(CANCEL)]);
    assert_eq!(screen.state.page(), OptionsPage::Main);
}

#[test]
fn f1_leads_from_the_main_page_to_the_input_page() {
    let mut screen = Screen::new();
    assert_eq!(
        screen.function_key(FunctionKey::F1),
        [OptionsScreenEvent::PlaySound(DONE)]
    );
    assert_eq!(screen.state.page(), OptionsPage::Input);
    screen.escape();
    assert_eq!(screen.state.page(), OptionsPage::Main);
    for key in [FunctionKey::F2, FunctionKey::F3, FunctionKey::F4] {
        assert_eq!(screen.function_key(key), [], "{key:?} leads nowhere");
        assert_eq!(screen.state.page(), OptionsPage::Main, "the team page has no key");
    }
}

/// Follows Ikemen-GO: Default Values resets the main page's values at once, without asking,
/// with `cursor.done.snd`, and puts them into the settings.
#[test]
fn the_main_pages_default_values_reset_at_once() {
    let mut screen = Screen::new();
    for row in [DIFFICULTY, LIFE, TIME_LIMIT] {
        screen.go_to(row);
        screen.press(PlayerButton::Right);
    }
    screen.go_to(MASTER_VOLUME);
    screen.press(PlayerButton::Left);
    let unwritten = GameSettings::UNWRITTEN;
    assert_ne!(screen.settings.difficulty, unwritten.difficulty);
    let volumes = screen.settings.volumes;
    screen.go_to(MAIN_DEFAULTS);
    assert_eq!(screen.press(PlayerButton::A), [OptionsScreenEvent::PlaySound(DONE)]);
    assert_eq!(screen.state.message(), None, "nothing asks");
    assert_eq!(screen.state.page(), OptionsPage::Main);
    assert_eq!(
        (
            screen.settings.difficulty,
            screen.settings.life_percent,
            screen.settings.round_time,
            screen.settings.game_speed
        ),
        (
            unwritten.difficulty,
            unwritten.life_percent,
            unwritten.round_time,
            unwritten.game_speed
        ),
        "into the settings at once"
    );
    assert_eq!(screen.settings.volumes, volumes, "the volumes stay");
    assert_eq!(screen.state.cursor(0), MAIN_DEFAULTS);
}

#[test]
fn load_and_save_ask_the_host_and_say_how_it_went() {
    let mut screen = Screen::new();
    screen.go_to(LOAD_OR_SAVE);
    assert_eq!(
        screen.press(PlayerButton::A),
        [OptionsScreenEvent::Load, OptionsScreenEvent::PlaySound(DONE)]
    );
    assert_eq!(screen.state.message(), Some(OptionsMessage::Loaded));
    // Two ticks so far, the one it opened on included; it shows for 120.
    let cursor = screen.state.cursor(0);
    for _ in 2..MESSAGE_TICKS {
        screen.idle();
    }
    assert_eq!(
        screen.state.message(),
        Some(OptionsMessage::Loaded),
        "not before its time"
    );
    screen.idle();
    assert_eq!(screen.state.message(), None, "gone on its own");
    screen.press(PlayerButton::Down);
    assert_eq!(screen.state.cursor(0), cursor + 1, "and the page takes the input again");

    let mut screen = Screen::new();
    screen.go_to(LOAD_OR_SAVE);
    assert_eq!(screen.press(PlayerButton::Right), [OptionsScreenEvent::PlaySound(MOVE)]);
    assert_eq!(screen.shown(), "Save");
    assert_eq!(
        screen.press(PlayerButton::A),
        [OptionsScreenEvent::Save, OptionsScreenEvent::PlaySound(DONE)]
    );
    assert_eq!(screen.state.message(), Some(OptionsMessage::Save(SaveStatus::Saving)));
    screen.state.save_status(SaveStatus::NotSaved);
    assert_eq!(screen.state.message(), Some(OptionsMessage::Save(SaveStatus::NotSaved)));
    screen.state.save_status(SaveStatus::Saved);
    assert_eq!(screen.state.message(), Some(OptionsMessage::Save(SaveStatus::Saved)));
    for _ in 0..MESSAGE_TICKS {
        screen.idle();
    }
    assert_eq!(screen.state.message(), None, "gone after its time");
    screen.state.save_status(SaveStatus::NotSaved);
    assert_eq!(screen.state.message(), None, "a status after it closed is left alone");
}

#[test]
fn a_press_closes_what_load_and_save_did_and_does_nothing_else() {
    let presses = [
        held(PlayerButton::Down),
        held(PlayerButton::A),
        FrameInput {
            exit_held: true,
            ..FrameInput::NONE
        },
        FrameInput {
            menu_back_held: true,
            ..FrameInput::NONE
        },
        FrameInput {
            function_keys_held: FunctionKeySet::EMPTY.with(FunctionKey::F1),
            ..FrameInput::NONE
        },
    ];
    for press in presses {
        let mut screen = Screen::new();
        screen.go_to(LOAD_OR_SAVE);
        screen.press(PlayerButton::A);
        assert_eq!(screen.tap(press), [], "{press:?}");
        assert_eq!(screen.state.message(), None, "{press:?}");
        assert_eq!(screen.state.page(), OptionsPage::Main, "{press:?}");
        assert!(!screen.state.is_leaving(), "{press:?}");
        assert_eq!(screen.state.cursor(0), LOAD_OR_SAVE, "{press:?}");
    }
}

#[test]
fn no_press_closes_the_box_while_a_save_is_going_on() {
    for status in [SaveStatus::Saved, SaveStatus::NotSaved] {
        let mut screen = Screen::new();
        screen.go_to(LOAD_OR_SAVE);
        screen.press(PlayerButton::Right);
        screen.press(PlayerButton::A);
        assert_eq!(screen.press(PlayerButton::A), []);
        assert_eq!(screen.escape(), []);
        assert_eq!(screen.state.message(), Some(OptionsMessage::Save(SaveStatus::Saving)));
        screen.state.save_status(status);
        screen.press(PlayerButton::A);
        assert_eq!(screen.state.message(), None, "{status:?}");
    }
}

#[test]
fn a_slow_saves_result_shows_for_all_its_ticks() {
    for status in [SaveStatus::Saved, SaveStatus::NotSaved] {
        let mut screen = Screen::new();
        screen.go_to(LOAD_OR_SAVE);
        screen.press(PlayerButton::Right);
        screen.press(PlayerButton::A);
        for _ in 0..2 * MESSAGE_TICKS {
            screen.idle();
        }
        assert_eq!(screen.state.message(), Some(OptionsMessage::Save(SaveStatus::Saving)));
        screen.state.save_status(status);
        for _ in 1..MESSAGE_TICKS {
            screen.idle();
        }
        assert_eq!(screen.state.message(), Some(OptionsMessage::Save(status)));
        screen.idle();
        assert_eq!(screen.state.message(), None, "{status:?}");
    }
}

#[test]
fn every_message_has_its_own_words() {
    let texts: Vec<_> = OptionsMessage::ALL.iter().map(|message| message.text()).collect();
    assert_eq!(
        texts,
        [
            "Options loaded",
            "Saving options...",
            "Options saved",
            "Could not save mugen.cfg"
        ]
    );
}

#[test]
fn esc_and_return_fade_out_to_the_title_and_the_fade_out_ignores_input() {
    for by_return_row in [false, true] {
        let mut screen = Screen::new();
        let events = if by_return_row {
            screen.go_to(RETURN_TO_TITLE);
            screen.press(PlayerButton::A)
        } else {
            screen.escape()
        };
        assert_eq!(events, [OptionsScreenEvent::PlaySound(CANCEL)]);
        assert!(screen.state.is_leaving());
        let cursor = screen.state.cursor(0);
        let mut finished = false;
        for _ in 0..10 {
            let events = screen.press(PlayerButton::Down);
            assert!(!events.contains(&OptionsScreenEvent::PlaySound(MOVE)));
            finished |= events.contains(&OptionsScreenEvent::Finished);
        }
        assert!(finished);
        assert_eq!(screen.state.cursor(0), cursor);
    }
}

#[test]
fn esc_and_a_pads_east_end_the_fades_and_the_way_out_stands() {
    let esc = FrameInput {
        exit_held: true,
        ..FrameInput::NONE
    };
    let east = FrameInput {
        menu_back_held: true,
        ..FrameInput::NONE
    };
    for back in [esc, east] {
        let mut screen = Screen::new();
        screen.state = OptionsScreenState::new(&screen.definition, &screen.background, false);
        assert_eq!(screen.frame(back), [], "{back:?}");
        assert_eq!(screen.state.fade().level, UNFADED_LEVEL);
        assert!(!screen.state.is_leaving(), "it only ends the fade-in");
        screen.idle();
        screen.go_to(RETURN_TO_TITLE);
        screen.frame(held(PlayerButton::A));
        assert!(screen.state.is_leaving());
        assert_eq!(screen.frame(back), [OptionsScreenEvent::Finished], "{back:?}");
    }
}

#[test]
fn the_screen_fades_in_and_out_through_black_and_the_fade_in_ignores_input() {
    let mut screen = Screen::new();
    screen.state = OptionsScreenState::new(&screen.definition, &screen.background, false);
    screen.idle();
    let first = screen.state.fade();
    assert_eq!(first.color, Color::BLACK);
    assert!(first.level < UNFADED_LEVEL, "the fade-in's first frame");
    // The second of its two ticks.
    assert_eq!(screen.frame(held(PlayerButton::Down)), []);
    assert_eq!(screen.state.cursor(0), 0);
    screen.idle();
    assert_eq!(screen.state.fade().level, UNFADED_LEVEL);
    screen.press(PlayerButton::Down);
    assert_eq!(screen.state.cursor(0), 1, "the page takes the input again");
    screen.escape();
    let mut levels = Vec::new();
    for _ in 0..4 {
        screen.idle();
        levels.push(screen.state.fade().level);
    }
    assert!(levels.iter().any(|&level| level < UNFADED_LEVEL));
    assert_eq!(screen.state.fade().color, Color::BLACK);
}

#[test]
fn fades_of_no_ticks_show_no_faded_frame() {
    let text = TextFile::parse("[Option Info]\nfadein.time = 0\nfadeout.time = 0\n");
    let definition = OptionScreenDefinition::from_text(&text, "en");
    let mut screen = Screen::new();
    screen.definition = definition;
    screen.state = OptionsScreenState::new(&screen.definition, &screen.background, false);
    screen.idle();
    assert_eq!(screen.state.fade().level, UNFADED_LEVEL);
    screen.escape();
    assert!(screen.idle().contains(&OptionsScreenEvent::Finished));
}

#[test]
fn the_cursor_bar_glows_up_and_down_over_a_second() {
    let mut state = OptionsScreenState::new(
        &OptionScreenDefinition::default(),
        &BackgroundDefinition::default(),
        false,
    );
    let glow = |state: &mut OptionsScreenState, tick: u32| {
        state.tick = tick;
        state.cursor_glow()
    };
    assert_eq!(glow(&mut state, 0), 96);
    assert_eq!(glow(&mut state, 15), 175);
    assert_eq!(glow(&mut state, 30), 255);
    assert_eq!(glow(&mut state, 45), 175);
    assert_eq!(glow(&mut state, 60), 96);
}

#[test]
fn missing_sounds_are_silent() {
    let mut screen = Screen::new();
    screen.definition.cursor_move_sound = None;
    screen.definition.cursor_done_sound = None;
    screen.definition.cancel_sound = None;
    assert_eq!(screen.press(PlayerButton::Down), []);
    screen.go_to(TEAM_CONFIG);
    assert_eq!(screen.press(PlayerButton::A), []);
    assert_eq!(screen.escape(), []);
    assert_eq!(screen.state.page(), OptionsPage::Main);
}

/// The main page leads to the advanced page in every game; only one that offers online play has
/// Online Statistics there.
#[test]
fn the_advanced_page_has_online_statistics_where_online_play_is_offered() {
    let mut screen = Screen::new();
    screen.go_to(ADVANCED);
    assert_eq!(OptionRow::Advanced.hint(), None, "reached by its row alone");
    assert_eq!(screen.press(PlayerButton::A), [OptionsScreenEvent::PlaySound(DONE)]);
    assert_eq!(
        (screen.state.page(), screen.state.cursor(0)),
        (OptionsPage::Advanced, 0)
    );
    assert_eq!(
        (OptionsPage::Advanced.title(), OptionsPage::Advanced.columns()),
        ("ADVANCED", 1)
    );
    let without: Vec<_> = screen.state.rows().iter().collect();
    let online = OptionRow::Setting(OptionSetting::OnlineStatistics);
    let with = every_row(OptionsPage::Advanced);
    assert_eq!(with[0], online);
    assert_eq!(with[1..], without, "the rest are in every game");

    // The cursor goes round the rows there are, and back up to the last.
    for _ in 0..without.len() {
        screen.press(PlayerButton::Down);
    }
    assert_eq!(screen.state.cursor(0), 0);
    screen.press(PlayerButton::Up);
    assert_eq!(screen.state.row(0), OptionRow::ReturnToMain);

    // Esc comes back to the row it was opened from.
    assert_eq!(screen.escape(), [OptionsScreenEvent::PlaySound(CANCEL)]);
    assert_eq!(
        (screen.state.page(), screen.state.cursor(0)),
        (OptionsPage::Main, ADVANCED)
    );
}
#[test]
fn the_advanced_page_has_its_rows_in_order_and_its_way_back_apart() {
    let labels = |offered: OfferedRows| -> Vec<_> {
        let rows = OptionsPage::Advanced.rows(offered).iter();
        rows.map(|row| row.label()).collect()
    };
    let every = [
        "Online Statistics",
        "Show FPS",
        "Gamepad Vibration",
        "Stereo Sound",
        "Default Values",
        "Return",
    ];
    assert_eq!(labels(OfferedRows::EVERY), every);
    assert_eq!(labels(OfferedRows::default()), every[1..]);
    for (offered, expected) in [
        (OfferedRows::EVERY, vec![0, 2, 4, 6, 9, 11]),
        (OfferedRows::default(), vec![0, 2, 4, 7, 9]),
    ] {
        let rows = OptionsPage::Advanced.rows(offered);
        let slots: Vec<_> = (0..rows.count()).map(|index| rows.row_slot(index)).collect();
        assert_eq!(slots, expected);
    }
}

/// Each row is a switch: left turns it off and right on, with the cursor's sound when it changes,
/// and the host hears of vibration alone. The page's Default Values put back all of them and
/// nothing else, and the main page's none of them.
#[test]
fn the_advanced_rows_are_switches_their_page_resets() {
    let switches = |settings: &GameSettings| {
        [
            settings.online_statistics_shown,
            settings.frame_rate_shown,
            settings.gamepad_vibration,
            settings.stereo_effects,
        ]
    };
    let defaults = [false, false, true, true];
    let mut screen = Screen::new();
    screen.state = screen.state.clone().with_offered_rows(OfferedRows::EVERY);
    assert_eq!(switches(&screen.settings), defaults);
    screen.go_to(ADVANCED);
    screen.press(PlayerButton::A);
    for (row, default) in defaults.into_iter().enumerate() {
        screen.go_to(row);
        assert_eq!(screen.shown(), if default { "On" } else { "Off" });
        let (changing, back) = match default {
            true => (PlayerButton::Left, PlayerButton::Right),
            false => (PlayerButton::Right, PlayerButton::Left),
        };
        assert_eq!(screen.press(back), [], "at its end already");
        let mut changed = vec![OptionsScreenEvent::PlaySound(MOVE)];
        if screen.state.row(0) == OptionRow::Setting(OptionSetting::GamepadVibration) {
            changed.push(OptionsScreenEvent::VibrationChanged);
        }
        assert_eq!(screen.press(changing), changed);
        assert_eq!(switches(&screen.settings)[row], !default, "its own setting");
        assert_eq!(screen.press(PlayerButton::A), [], "choosing a switch does nothing");
    }
    let turned = defaults.map(|default| !default);
    assert_eq!(switches(&screen.settings), turned);

    screen.escape();
    screen.go_to(MAIN_DEFAULTS);
    screen.press(PlayerButton::A);
    assert_eq!(switches(&screen.settings), turned, "the main page's leave them");

    screen.settings.difficulty = 8;
    screen.go_to(ADVANCED);
    screen.press(PlayerButton::A);
    screen.go_to(defaults.len());
    assert_eq!(screen.state.row(0), OptionRow::AdvancedDefaults);
    assert_eq!(screen.press(PlayerButton::A), [OptionsScreenEvent::PlaySound(DONE)]);
    assert_eq!(switches(&screen.settings), defaults);
    assert_eq!(screen.settings.difficulty, 8, "the main page's stays");
}
