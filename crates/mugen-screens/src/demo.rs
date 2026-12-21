//! Demo mode: the computer fights itself while the title waits.
//!
//! - [`DemoModeDefinition`]: the motif's `[Demo Mode]`.
//! - [`anyone_pressed`]: what ends a demo.
//! - [`demo_parameters`]: who fights whom, where.

use mugen_input::{PlayerButton, TickInput};
use mugen_random::Random;
use mugen_text::{TextFile, ValueSource};

use crate::choose_buttons::CHOOSE_BUTTONS;
use crate::select::random_palette;
use crate::{
    CharacterReference, GameParameters, PlayedBy, SelectData, SelectedCharacter, SelectedMember, SelectedTeam,
    StageBag, TitleScreenDefinition,
};

/// How long a demo fight's fade-out lasts, in ticks. It starts as the fight reaches
/// `fight.endtime`, and the demo is over when it ends. Follows Ikemen-GO, whose `[Demo Mode]`
/// fades out over its `fadeout.time`, 50 ticks by default, a key 1.1 doesn't have.
pub const DEMO_FADE_TIME: u32 = 50;

/// `title.waittime` when it is missing: ten seconds. Follows Ikemen-GO's default, the stock
/// motif's value.
const DEFAULT_TITLE_WAIT_TIME: i32 = 600;

/// `enabled` when `[Demo Mode]` doesn't write it, or the motif has no such section: on. Follows
/// Ikemen-GO's default, the stock motif's value.
const DEFAULT_ENABLED: i32 = 1;

/// `intro.waitcycles` when it is missing: one demo plays before the next brings the
/// intro. Follows Ikemen-GO's default, the stock motif's value.
const DEFAULT_INTRO_WAIT_CYCLES: i32 = 1;

/// `fight.endtime` when it is missing: 25 seconds of fighting. Follows Ikemen-GO's default, the
/// stock motif's value.
const DEFAULT_FIGHT_END_TIME: u32 = 1500;

/// The directions a person moves through the title menu with: any of them pressed is a touch.
const DIRECTIONS: [PlayerButton; 4] = [
    PlayerButton::Up,
    PlayerButton::Down,
    PlayerButton::Left,
    PlayerButton::Right,
];

/// `[Demo Mode]`. A motif without the section has a demo with the default values, as in
/// Ikemen-GO.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct DemoModeDefinition {
    pub enabled: bool,
    /// `select.enabled`: whether the select screen shows first, its cursors picking the match
    /// drawn ([`SelectScreenState::showing_demo`](crate::SelectScreenState::showing_demo)).
    pub shows_select: bool,
    /// `vsscreen.enabled`: whether the versus screen shows before the fight.
    pub shows_versus: bool,
    /// `title.waittime`: how many ticks the title waits for a touch before its demo (see
    /// [`DemoModeDefinition::starts_from_title`]). No value turns the demo off: a negative one
    /// starts it at once, as in Ikemen-GO.
    pub title_wait_time: i32,
    /// `fight.endtime`: how many ticks of fighting a demo lasts. A negative one is never reached,
    /// so only a touch ends that demo ([`u32::MAX`] ticks).
    pub fight_end_time: u32,
    /// `fight.playbgm`: whether the stage's music plays.
    pub plays_music: bool,
    /// `fight.stopbgm`: whether the title's music stops when the stage's doesn't play.
    pub stops_title_music: bool,
    /// `fight.bars.display`: whether the bars and the rest of the fight screen show.
    pub shows_bars: bool,
    /// `intro.waitcycles`: how many demos, cut short or not, come before one that brings the
    /// intro.
    pub intro_wait_cycles: u32,
}

impl DemoModeDefinition {
    pub fn from_text(text: &TextFile, language: &str) -> Self {
        let section = text.localized_section_or_empty("Demo Mode", language);
        Self {
            enabled: section.get_or("enabled", DEFAULT_ENABLED) != 0,
            shows_select: section.get_or("select.enabled", 0) != 0,
            shows_versus: section.get_or("vsscreen.enabled", 0) != 0,
            title_wait_time: section.integer("title.waittime").unwrap_or(DEFAULT_TITLE_WAIT_TIME),
            fight_end_time: read_fight_end_time(section.integer("fight.endtime")),
            plays_music: section.get_or("fight.playbgm", 0) != 0,
            stops_title_music: section.get_or("fight.stopbgm", 0) != 0,
            shows_bars: section.get_or("fight.bars.display", 0) != 0,
            intro_wait_cycles: section.get_or("intro.waitcycles", DEFAULT_INTRO_WAIT_CYCLES).max(0) as u32,
        }
    }

    /// Whether the title, whose cursor hasn't moved for `idle_ticks`, leaves for its demo now.
    ///
    /// Follows Ikemen-GO: the title counts one tick for each of its ticks it waits for anyone
    /// ([`TitleScreenState::is_waiting`](crate::TitleScreenState::is_waiting)), from 0 again when
    /// the cursor moves and whenever it isn't waiting, and its demo starts once the count reaches
    /// `title.waittime`, at once for a negative one. A title whose items are all hidden goes
    /// straight to its demo, as the documentation says.
    pub fn starts_from_title(&self, title: &TitleScreenDefinition, idle_ticks: u32) -> bool {
        self.enabled && (title.menu.items.is_empty() || i64::from(idle_ticks) >= i64::from(self.title_wait_time))
    }
}

/// `fight.endtime` as written, `None` when missing: the ticks a demo fights.
///
/// Follows Ikemen-GO, whose demo ends when its count of ticks equals `fight.endtime`: a negative
/// value is never reached, so the demo fights until someone touches a button; it is kept as the
/// longest time a count can hold. Zero ends the demo on its first tick.
fn read_fight_end_time(written: Option<i32>) -> u32 {
    match written {
        None => DEFAULT_FIGHT_END_TIME,
        Some(ticks) => u32::try_from(ticks).unwrap_or(u32::MAX),
    }
}

/// Whether anyone touches anything on this tick, which ends a demo: a choose button or Start of
/// either player, a direction of either player, Esc or the host's pause key.
///
/// Follows Ikemen-GO, whose demos end on a, b, c, x, y, z and Start of any player, or its menu
/// button, which the host's pause key stands in for. That a direction ends one too is our own
/// rule.
pub fn anyone_pressed(input: &TickInput) -> bool {
    CHOOSE_BUTTONS
        .iter()
        .chain(&DIRECTIONS)
        .any(|&button| input.any_pressed(button))
        || input.exit.pressed
        || input.pause.pressed
}

/// A demo's fight, both sides played by the computer at `level`. `None` without characters.
///
/// Follows Ikemen-GO: each side draws its character from every character of the grid alike, the
/// same one possibly twice, and a palette among the character's palettes alike, among those this
/// demo hasn't given it yet while some are left. The stage is drawn among the offered ones alike
/// ([`SelectData::random_stage`]), from a bag of its own: a demo draws one stage. The first side
/// is the home team, as in versus mode.
pub fn demo_parameters(data: &SelectData, level: i32, random: &mut Random) -> Option<GameParameters> {
    let last_character = i32::try_from(data.characters.len().checked_sub(1)?).ok()?;
    let mut drawn: [Option<SelectedCharacter>; 2] = [None; 2];
    for side in 0..drawn.len() {
        let reference = CharacterReference(random.new_int(0, last_character) as usize);
        let palettes = data.characters[reference.0].palettes;
        let given = drawn
            .iter()
            .flatten()
            .filter(|earlier| earlier.reference == reference)
            .fold(0, |given, earlier| given | 1 << earlier.palette);
        let left = palettes & !given;
        let palette = random_palette(if left == 0 { palettes } else { left }, random);
        drawn[side] = Some(SelectedCharacter { reference, palette });
    }
    let team = |side: usize| {
        SelectedTeam::single(SelectedMember {
            character: drawn[side].expect("each side drew a character"),
            played_by: PlayedBy::Computer { level },
        })
    };
    Some(GameParameters {
        teams: [team(0), team(1)],
        selected_stage: data.random_stage(&mut StageBag::default(), random),
        home_side: 0,
        match_number: None,
        music_from: None,
    })
}

#[cfg(test)]
mod tests {
    use mugen_input::{ButtonSet, FrameInput};

    use super::*;
    use crate::{SelectCharacter, SelectFile, SelectStage};

    #[test]
    fn reads_the_stock_keys() {
        let text = TextFile::parse(
            "[Demo Mode]\nenabled = 1\nselect.enabled = 0\nvsscreen.enabled = 0\ntitle.waittime = 600\nfight.endtime = 1500\n\
             fight.playbgm = 0\nfight.stopbgm = 1\nfight.bars.display = 0\nintro.waitcycles = 1\n",
        );
        let demo = DemoModeDefinition::from_text(&text, "en");
        assert!(
            demo.enabled && !demo.shows_select && !demo.shows_versus && !demo.plays_music && demo.stops_title_music
        );
        assert_eq!(
            (demo.title_wait_time, demo.fight_end_time, demo.intro_wait_cycles),
            (600, 1500, 1)
        );
        let read =
            |text: &str| DemoModeDefinition::from_text(&TextFile::parse(&format!("[Demo Mode]\n{text}\n")), "en");
        let missing_wait = read("enabled = 1");
        assert!(missing_wait.enabled, "no wait turns the demo off");
        assert_eq!(missing_wait.title_wait_time, DEFAULT_TITLE_WAIT_TIME);
        assert_eq!(
            read("enabled = 1\ntitle.waittime =").title_wait_time,
            DEFAULT_TITLE_WAIT_TIME
        );
        assert!(!read("enabled = 0\ntitle.waittime = 600").enabled);
        assert!(read("enabled = 2\ntitle.waittime = 600").enabled, "any nonzero flag");
        assert!(read("select.enabled = 1").shows_select);
        let negative = read("enabled = 1\ntitle.waittime = -1");
        assert!(negative.enabled);
        assert_eq!(negative.title_wait_time, -1, "kept as written");
        assert!(read("title.waittime = 600").enabled, "a missing flag is on");
    }

    #[test]
    fn missing_keys_and_a_missing_section_read_the_defaults() {
        for source in ["[Demo Mode]\n", "[Title Info]\n"] {
            let demo = DemoModeDefinition::from_text(&TextFile::parse(source), "en");
            assert!(demo.enabled, "{source:?}");
            assert_eq!(
                (demo.title_wait_time, demo.fight_end_time, demo.intro_wait_cycles),
                (600, 1500, 1),
                "{source:?}"
            );
            assert!(!demo.shows_select && !demo.shows_versus && !demo.plays_music && !demo.shows_bars);
        }
    }

    #[test]
    fn a_negative_fight_end_time_is_never_reached() {
        let read = |time: &str| {
            DemoModeDefinition::from_text(
                &TextFile::parse(&format!("[Demo Mode]\nfight.endtime = {time}\n")),
                "en",
            )
            .fight_end_time
        };
        assert_eq!(read("-1"), u32::MAX);
        assert_eq!(read("-1500"), u32::MAX);
        assert_eq!(read("0"), 0);
        assert_eq!(read("300"), 300);
        assert_eq!(read(""), DEFAULT_FIGHT_END_TIME, "blank is missing");
    }

    fn title(items: &str) -> TitleScreenDefinition {
        TitleScreenDefinition::from_text(&TextFile::parse(&format!("[Title Info]\n{items}\n")), "en")
    }

    #[test]
    fn the_title_leaves_for_its_demo_once_it_has_waited() {
        let demo = DemoModeDefinition {
            enabled: true,
            title_wait_time: 30,
            ..DemoModeDefinition::default()
        };
        let menu = title("");
        assert!(!demo.starts_from_title(&menu, 29));
        assert!(demo.starts_from_title(&menu, 30));
        let at_once = DemoModeDefinition {
            title_wait_time: -5,
            ..demo.clone()
        };
        assert!(at_once.starts_from_title(&menu, 0), "a negative wait starts it at once");
        let off = DemoModeDefinition {
            enabled: false,
            ..demo.clone()
        };
        assert!(!off.starts_from_title(&menu, 1000));
    }

    #[test]
    fn a_title_with_every_item_hidden_goes_straight_to_its_demo() {
        let every_item_hidden: String = crate::MainMenuOption::ALL
            .iter()
            .map(|item| format!("menu.itemname.{} = \"\"\n", item.key()))
            .collect();
        let demo = DemoModeDefinition {
            enabled: true,
            title_wait_time: 600,
            ..DemoModeDefinition::default()
        };
        assert!(demo.starts_from_title(&title(&every_item_hidden), 0));
        assert!(
            !DemoModeDefinition::default().starts_from_title(&title(&every_item_hidden), 0),
            "unless it is off"
        );
    }

    fn press(buttons: &[PlayerButton], player: usize) -> TickInput {
        let held = buttons.iter().fold(ButtonSet::EMPTY, |set, &button| set.with(button));
        let mut both = [ButtonSet::EMPTY; 2];
        both[player] = held;
        TickInput::default().next(both, false)
    }

    #[test]
    fn a_button_a_direction_esc_or_pause_is_a_touch() {
        assert!(!anyone_pressed(&TickInput::default()));
        for button in PlayerButton::ALL {
            assert!(anyone_pressed(&press(&[button], 1)), "{button:?}");
        }
        assert!(
            anyone_pressed(&TickInput::default().next([ButtonSet::EMPTY; 2], true)),
            "Esc"
        );
        let pause = TickInput::default().next_frame(FrameInput {
            pause_held: true,
            ..FrameInput::NONE
        });
        assert!(anyone_pressed(&pause), "the host's pause key");
        let held_on =
            press(&[PlayerButton::A], 0).next([ButtonSet::EMPTY.with(PlayerButton::A), ButtonSet::EMPTY], false);
        assert!(!anyone_pressed(&held_on), "held on, it isn't pressed again");
    }

    /// A grid of `count` characters, each with the palettes `palettes`, and one stage.
    fn select_data(count: usize, palettes: u32) -> SelectData {
        let lines: String = (0..count).map(|index| format!("chars/{index}/{index}.def\n")).collect();
        let file = SelectFile::from_text(
            &TextFile::parse(&format!("[Characters]\n{lines}")),
            mugen_text::NO_LANGUAGE,
        );
        let characters = (0..count)
            .map(|index| {
                Some(SelectCharacter {
                    definition_path: format!("chars/{index}/{index}.def"),
                    sprite_file: "a.sff".to_string(),
                    name: index.to_string(),
                    local_width: 320,
                    palette_keymap: std::array::from_fn(|button| button as u8),
                    palettes,
                    default_palettes: vec![0],
                    intro_storyboard: None,
                    ending_storyboard: None,
                })
            })
            .collect();
        let stage = |path: &str| SelectStage {
            definition_path: path.to_string(),
            name: path.to_string(),
        };
        SelectData::new(
            1,
            count.max(1),
            &file,
            characters,
            vec![stage("stages/a.def")],
            Vec::new(),
            stage("stages/start.def"),
        )
    }

    #[test]
    fn a_demo_needs_characters() {
        assert_eq!(demo_parameters(&select_data(0, 0b1), 8, &mut Random::new(1)), None);
    }

    #[test]
    fn both_sides_are_the_computer_and_one_character_twice_takes_two_palettes() {
        let data = select_data(1, 0b11);
        for seed in 1..20 {
            let parameters = demo_parameters(&data, 6, &mut Random::new(seed)).expect("a character");
            let leaders = [parameters.leader(0), parameters.leader(1)];
            for leader in leaders {
                assert_eq!(leader.character.reference, CharacterReference(0));
                assert_eq!(leader.played_by, PlayedBy::Computer { level: 6 });
            }
            assert_ne!(
                leaders[0].character.palette, leaders[1].character.palette,
                "the second takes the palette left"
            );
            assert_eq!(parameters.home_side, 0);
            assert_eq!(parameters.match_number, None);
        }
        let one_palette = select_data(1, 0b1);
        let parameters = demo_parameters(&one_palette, 6, &mut Random::new(3)).unwrap();
        assert_eq!(
            [
                parameters.leader(0).character.palette,
                parameters.leader(1).character.palette
            ],
            [0, 0],
            "with none left, its palettes are given again"
        );
    }
}
