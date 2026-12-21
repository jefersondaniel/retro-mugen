//! The survival results screen, once the run is over: the people's team poses on the stage under
//! the motif's text, which says how many rounds it won.
//!
//! - [`SurvivalResultsDefinition`]: the motif's `[Survival Results Screen]`.
//! - [`SurvivalResultsState`]: its time and fades.

use mugen_elements::{ElementDefinition, ElementType, FormatValue, TextFormat};
use mugen_input::TickInput;
use mugen_text::{TextFile, ValueSource};

use crate::pose_screen::{read_pose_deadline, PoseScreenState};
use crate::ScreenFade;

/// `roundstowin` when the motif doesn't say: every stock motif's.
const DEFAULT_ROUNDS_TO_WIN: i32 = 5;

/// `enabled` when the motif doesn't write it: the screen shows. Follows Ikemen-GO's default, the
/// stock motif's value.
const DEFAULT_ENABLED: i32 = 1;
/// `fadein.time` and `fadeout.time` when the motif doesn't write them. Follows Ikemen-GO's
/// defaults, the stock motif's values.
const DEFAULT_FADE_IN_TIME: u32 = 32;
const DEFAULT_FADE_OUT_TIME: u32 = 64;

/// `[Survival Results Screen]`. Its text is placed in the motif's coordinates and drawn with the
/// motif's fonts.
#[derive(Clone, PartialEq, Debug)]
pub struct SurvivalResultsDefinition {
    pub enabled: bool,
    /// `winstext`, whose text has the rounds won written in, as the stock motif says: "Use %i for
    /// win counter".
    pub text: ElementDefinition,
    pub fade_in_time: u32,
    /// The tick the fade-out starts after. `None`, for a negative one, waits for a button.
    pub show_time: Option<u32>,
    pub fade_out_time: u32,
    /// `roundstowin`: how many rounds won make the team pose as winners rather than losers.
    pub rounds_to_win: i32,
}

impl SurvivalResultsDefinition {
    pub fn from_text(text: &TextFile, language: &str) -> Self {
        let section = text.localized_section_or_empty("Survival Results Screen", language);
        Self {
            enabled: section.get_or("enabled", DEFAULT_ENABLED) != 0,
            // Read whole, as Ikemen-GO reads it.
            text: ElementDefinition::from_section(section, "winstext"),
            fade_in_time: section.get_or("fadein.time", DEFAULT_FADE_IN_TIME),
            show_time: read_pose_deadline(section, "show.time"),
            fade_out_time: section.get_or("fadeout.time", DEFAULT_FADE_OUT_TIME),
            rounds_to_win: section.get_or("roundstowin", DEFAULT_ROUNDS_TO_WIN),
        }
    }

    /// Whether a run of `rounds_won` poses as winners: once it has won `roundstowin`. Callers
    /// count every round the people's team didn't lose, a drawn round included, as only a round
    /// lost ends the run.
    pub fn survived(&self, rounds_won: i32) -> bool {
        rounds_won >= self.rounds_to_win
    }

    /// `winstext` as it shows after `rounds_won`: its conversions, `%i` as the stock motifs
    /// write it, take the rounds won, as `printf` writes them. The text is written whole, as
    /// Ikemen-GO writes it.
    pub fn text_after(&self, rounds_won: i32) -> ElementDefinition {
        let mut element = self.text.clone();
        if let ElementType::Text { text, .. } = &mut element.element_type {
            *text = TextFormat::parse(text).written(&[FormatValue::Integer(rounds_won)]);
        }
        element
    }
}

/// How far the results screen has come.
#[derive(Clone, PartialEq, Debug)]
pub struct SurvivalResultsState(PoseScreenState);

impl SurvivalResultsState {
    pub fn new(definition: &SurvivalResultsDefinition) -> Self {
        Self(PoseScreenState::new(definition.fade_in_time))
    }

    /// Runs one tick through [`PoseScreenState::tick`], which the win screen shares. True once
    /// it has faded out. Follows Ikemen-GO for who ends the screen early: Esc, or a choosing
    /// button (A, B, C, X, Y, Z or Start) of either player.
    pub fn tick(&mut self, definition: &SurvivalResultsDefinition, input: &TickInput) -> bool {
        self.0.tick(definition.show_time, definition.fade_out_time, input)
    }

    pub fn fade(&self) -> ScreenFade {
        self.0.fade()
    }
}

#[cfg(test)]
mod tests {
    use mugen_input::{ButtonSet, PlayerButton};

    use super::*;

    /// The stock `data/kfm/system.def`'s, which writes its text without quotes.
    const KFM: &str = "[Survival Results Screen]\nenabled = 1\nwinstext.text = Rounds survived: %i  ;Use %i for win counter\nwinstext.font = 3,0,0\nwinstext.offset = 159,70\nwinstext.displaytime = -1\nwinstext.layerno = 2\nfadein.time = 32\nshow.time = 300\nfadeout.time = 64\nroundstowin = 5\n";

    fn definition() -> SurvivalResultsDefinition {
        SurvivalResultsDefinition::from_text(&TextFile::parse(KFM), "en")
    }

    #[test]
    fn reads_every_key_and_writes_the_rounds_won() {
        let definition = definition();
        assert!(definition.enabled);
        assert_eq!(
            (definition.fade_in_time, definition.show_time, definition.fade_out_time),
            (32, Some(300), 64)
        );
        assert_eq!(definition.rounds_to_win, 5);
        assert_eq!(definition.text.layer, 2);
        assert_eq!(definition.text.offset, mugen_geometry::Vec2::new(159.0, 70.0));
        let ElementType::Text { text, font } = definition.text_after(7).element_type else {
            panic!("a text");
        };
        assert_eq!(text, "Rounds survived: 7");
        assert_eq!(font.font, 3);
        let bare = SurvivalResultsDefinition::from_text(&TextFile::parse("[Survival Results Screen]\n"), "en");
        assert!(bare.enabled, "shown without `enabled`");
        assert_eq!((bare.fade_in_time, bare.fade_out_time), (32, 64));
        let off = SurvivalResultsDefinition::from_text(
            &TextFile::parse("[Survival Results Screen]\nenabled = 0\nfadein.time = 3\nfadeout.time = 4\n"),
            "en",
        );
        assert!(!off.enabled);
        assert_eq!((off.fade_in_time, off.fade_out_time), (3, 4), "written values win");
    }

    fn written_after(winstext: &str, rounds_won: i32) -> String {
        let text = format!("[Survival Results Screen]\nwinstext.text = \"{winstext}\"\nwinstext.font = 3,0,0\n");
        let definition = SurvivalResultsDefinition::from_text(&TextFile::parse(&text), "en");
        let ElementType::Text { text, .. } = definition.text_after(rounds_won).element_type else {
            panic!("a text");
        };
        text
    }

    #[test]
    fn the_rounds_won_are_written_into_the_text() {
        assert_eq!(written_after("Won %d", 7), "Won 7");
        assert_eq!(written_after("Won %03i", 7), "Won 007");
        assert_eq!(
            written_after("Won %%i", 7),
            "Won %i",
            "an escaped percent takes no number"
        );
        assert_eq!(written_after("Survived!", 7), "Survived!");
        assert_eq!(
            written_after("[%-4x]", 255),
            "[ff  ]",
            "every form C defines for a number"
        );
    }

    #[test]
    fn a_long_rounds_won_text_is_kept_whole_as_it_is_read_and_written() {
        let long = format!("{} %i", "x".repeat(400));
        assert_eq!(written_after(&long, 12), format!("{} 12", "x".repeat(400)));
    }

    #[test]
    fn poses_as_winners_from_the_rounds_it_asks_for() {
        let definition = definition();
        assert!(!definition.survived(4));
        assert!(definition.survived(5));
        assert!(definition.survived(12));
    }

    /// The tick `definition`'s screen ends on, given each tick's input.
    fn end_tick(definition: &SurvivalResultsDefinition, input: impl Fn(u32) -> TickInput) -> Option<u32> {
        let mut state = SurvivalResultsState::new(definition);
        (0..1000).find(|&tick| state.tick(definition, &input(tick)))
    }

    #[test]
    fn shows_its_time_then_fades_out_or_goes_early_on_a_button() {
        // A fade-in shorter than the show time, so the fade-out starts on a settled screen.
        let definition = SurvivalResultsDefinition {
            fade_in_time: 2,
            show_time: Some(10),
            fade_out_time: 4,
            ..definition()
        };
        // Follows Ikemen-GO: the fade-out starts on the tick the show time is reached, and Esc or
        // a choosing button of either player starts it early. These expectations rest on the
        // shared `PoseScreenState::tick`, which decides both.
        assert_eq!(end_tick(&definition, |_| TickInput::default()), Some(10 + 4));
        // Follows Ikemen-GO's fade that continues another: a fade-out that starts while the
        // fade-in still has 22 of its 32 ticks to go starts as far in as the fade-in had left
        // to clear, 4 x 22 / 32 = 2 ticks, so it ends 2 ticks after the show time.
        let over_a_fade_in = SurvivalResultsDefinition {
            fade_in_time: 32,
            ..definition.clone()
        };
        assert_eq!(end_tick(&over_a_fade_in, |_| TickInput::default()), Some(10 + 2));
        let pressed = |player: usize, button: PlayerButton| {
            let mut held = [ButtonSet::EMPTY; 2];
            held[player] = ButtonSet::EMPTY.with(button);
            TickInput::default().next(held, false)
        };
        for player in [0, 1] {
            let early = end_tick(&definition, |tick| {
                if tick == 2 {
                    pressed(player, PlayerButton::C)
                } else {
                    TickInput::default()
                }
            });
            assert!(early.is_some_and(|end| end < 10), "player {player}'s button: {early:?}");
        }
        let direction = end_tick(&definition, |tick| {
            if tick == 2 {
                pressed(0, PlayerButton::Left)
            } else {
                TickInput::default()
            }
        });
        assert_eq!(direction, Some(10 + 4), "a direction doesn't skip");
    }

    #[test]
    fn a_negative_show_time_waits_for_a_button() {
        let text = KFM.replace("show.time = 300", "show.time = -1");
        let definition = SurvivalResultsDefinition::from_text(&TextFile::parse(&text), "en");
        assert_eq!(definition.show_time, None);
        let mut state = SurvivalResultsState::new(&definition);
        let nothing = TickInput::default();
        for _ in 0..1000 {
            assert!(!state.tick(&definition, &nothing));
        }
        assert!(!state.0.fade.is_fading_out());
        let button = nothing.next([ButtonSet::EMPTY.with(PlayerButton::B), ButtonSet::EMPTY], false);
        state.tick(&definition, &button);
        assert!(state.0.fade.is_fading_out());
    }
}
