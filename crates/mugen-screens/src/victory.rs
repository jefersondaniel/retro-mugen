//! The victory screen: the winner of a match, and what it says.
//!
//! - [`VictoryScreenDefinition`]: the motif's `[Victory Screen]`.
//! - [`VictoryScreenState`]: the running screen. It ends once its time has passed or a
//!   button skips it.

use mugen_animations::AnimationFile;
use mugen_backgrounds::{BackgroundDefinition, BackgroundState};
use mugen_elements::{ElementDefinition, ElementType};
use mugen_fonts::FontSelection;
use mugen_geometry::Vec2;
use mugen_input::TickInput;
use mugen_sounds::MusicDefinition;
use mugen_sprites::{Color, SpriteId};
use mugen_text::{TextFile, TextSection, ValueSource};

use crate::choose_buttons::choosing_player;
use crate::{CharacterReference, Fade, ScreenFade};

/// How many ticks the screen shows when `time` is missing. Follows Ikemen-GO's default, the stock
/// motif's value.
const DEFAULT_TIME: u32 = 300;
/// `fadeout.time` when missing. Follows Ikemen-GO's default, the stock motif's value.
const DEFAULT_FADE_OUT_TIME: u32 = 15;

/// The portrait shown when the winner lacks the one `p1.spr` names.
pub const FALLBACK_VICTORY_PORTRAIT: SpriteId = SpriteId { group: 9000, image: 1 };
/// The portrait `p1.spr` names when the motif names none: the character's victory portrait.
/// Follows Ikemen-GO's default, which the documentation names for this screen.
pub(crate) const DEFAULT_VICTORY_PORTRAIT: SpriteId = SpriteId { group: 9000, image: 2 };

/// `[Victory Screen]`. Only the winner shows, with `p1.*`.
#[derive(Clone, PartialEq, Debug)]
pub struct VictoryScreenDefinition {
    /// Whether the screen shows at all.
    pub enabled: bool,
    /// How many ticks before the screen fades out on its own.
    pub time: u32,
    pub fade_in_time: u32,
    pub fade_out_time: u32,
    /// The winner's portrait, with its placement: `p1.spr`, [`DEFAULT_VICTORY_PORTRAIT`] when the
    /// motif names nothing, or `p1.anim`. `None` for a `p1.spr` of a negative group, which names
    /// no sprite. Follows Ikemen-GO.
    pub portrait: Option<ElementDefinition>,
    pub name_offset: Vec2,
    /// Without it, no name shows.
    pub name_font: Option<FontSelection>,
    /// `winquote`: the quote, in place of `winquote.text` when the winner has one, broken into
    /// lines as its `textwrap` says.
    pub quote: ElementDefinition,
    /// `[Music] victory.bgm`.
    pub music: Option<MusicDefinition>,
}

impl VictoryScreenDefinition {
    /// Reads `[Victory Screen]`, or `[<language>.Victory Screen]` when it exists, and the
    /// motif's `[Music]`.
    pub fn from_text(text: &TextFile, language: &str) -> Self {
        let section = text.localized_section_or_empty("Victory Screen", language);
        let music = text.localized_section_or_empty("Music", language);
        Self {
            enabled: section.get_or("enabled", 0) != 0,
            time: section.get_or("time", DEFAULT_TIME),
            fade_in_time: section.get_or_default("fadein.time"),
            fade_out_time: section.get_or("fadeout.time", DEFAULT_FADE_OUT_TIME),
            portrait: read_portrait(section),
            name_offset: section.get_or("p1.name.offset", Vec2::ZERO),
            name_font: section.get("p1.name.font"),
            quote: ElementDefinition::from_section(section, "winquote"),
            music: MusicDefinition::from_section(music, "victory.bgm", ""),
        }
    }

    /// The sprite `p1.spr` names for the portrait. A portrait drawn by `p1.anim` shows
    /// [`FALLBACK_VICTORY_PORTRAIT`]: the character's actions aren't read for this screen, and
    /// Ikemen-GO shows that sprite for an action the character lacks. Our own rule.
    pub fn portrait_sprite(&self) -> Option<SpriteId> {
        match self.portrait.as_ref()?.element_type {
            ElementType::Static(sprite) => Some(sprite),
            ElementType::Animation(_) => Some(FALLBACK_VICTORY_PORTRAIT),
            ElementType::None | ElementType::Text { .. } => None,
        }
    }

    /// The fonts the screen draws with.
    pub fn fonts(&self) -> impl Iterator<Item = FontSelection> + '_ {
        [self.name_font, self.quote.font()].into_iter().flatten()
    }
}

/// `p1`: the portrait element, drawing [`DEFAULT_VICTORY_PORTRAIT`] when nothing says what it
/// draws, and none for a `p1.spr` of a negative group.
fn read_portrait(section: &TextSection) -> Option<ElementDefinition> {
    if section.get::<SpriteId>("p1.spr").is_some_and(|sprite| sprite.group < 0) {
        return None;
    }
    let mut element = ElementDefinition::from_section(section, "p1");
    if !matches!(element.element_type, ElementType::Static(_) | ElementType::Animation(_)) {
        element.element_type = ElementType::Static(DEFAULT_VICTORY_PORTRAIT);
    }
    Some(element)
}

/// Who won, and what they say.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct VictoryWinner {
    pub character: CharacterReference,
    /// The quote chosen for the winner, when it has quotes. Without one, `winquote.text`
    /// shows.
    pub quote: Option<String>,
}

/// Something the victory screen asks the host to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VictoryScreenEvent {
    /// The screen has ended: on to what follows.
    Finished,
}

/// Everything about the victory screen that changes over time.
#[derive(Clone, PartialEq, Debug)]
pub struct VictoryScreenState {
    /// `None` after a match nobody won: the screen then ends on its first tick, so it shows
    /// nothing. Follows Ikemen-GO, which shows no victory screen without a winner.
    pub winner: Option<VictoryWinner>,
    pub tick: u32,
    pub fade: Fade,
    shown_fade: Fade,
    pub background: BackgroundState,
}

impl VictoryScreenState {
    pub fn new(
        definition: &VictoryScreenDefinition,
        background: &BackgroundDefinition,
        winner: Option<VictoryWinner>,
    ) -> Self {
        Self {
            winner,
            tick: 0,
            fade: Fade::fade_in(definition.fade_in_time),
            shown_fade: Fade::fade_in(definition.fade_in_time),
            background: BackgroundState::new(background),
        }
    }

    /// Runs one tick.
    ///
    /// Follows Ikemen-GO: a choose button or Start of either player, Esc, or the screen's `time`
    /// passing starts the motif's fade-out, from this tick's frame, and the screen ends once it has
    /// shown; nothing cuts the fade-out short. A screen without a winner ends at once. The quote
    /// shows whole from the start, where Ikemen-GO writes it letter by letter at the pace of a key
    /// of its own, which the documentation doesn't have.
    pub fn tick(
        &mut self,
        definition: &VictoryScreenDefinition,
        background: &BackgroundDefinition,
        animations: &AnimationFile,
        input: &TickInput,
    ) -> Option<VictoryScreenEvent> {
        if self.winner.is_none() || self.fade.is_finished() {
            return Some(VictoryScreenEvent::Finished);
        }
        if !self.fade.is_fading_out() {
            let skipped = input.exit.pressed || choosing_player(input).is_some();
            if skipped || self.tick >= definition.time {
                self.fade = self.fade.fade_out_continuing(definition.fade_out_time);
            }
        }
        self.background.step(background, animations);
        self.shown_fade = self.fade;
        self.fade.step();
        self.tick = self.tick.saturating_add(1);
        None
    }

    /// What the quote says: the winner's, else `winquote.text`. Nothing without a winner.
    pub fn quote_text<'a>(&'a self, definition: &'a VictoryScreenDefinition) -> Option<&'a str> {
        let winner = self.winner.as_ref()?;
        winner.quote.as_deref().or(match &definition.quote.element_type {
            ElementType::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
    }

    pub fn fade(&self) -> ScreenFade {
        ScreenFade {
            level: self.shown_fade.level(),
            color: Color::BLACK,
        }
    }
}

#[cfg(test)]
mod tests {
    use mugen_fonts::TextWrap;
    use mugen_geometry::Size;
    use mugen_input::{ButtonSet, PlayerButton};

    use super::*;
    use crate::UNFADED_LEVEL;

    const MOTIF: &str = "\
[Victory Screen]
enabled = 1
time = 30
fadein.time = 2
fadeout.time = 3
p1.spr = 9000, 2
p1.offset = 100, 20
p1.name.font = 3, 0, 1
winquote.text = \"Winner!\"
winquote.font = 2, 0, 1
winquote.textwrap = w
[Music]
victory.bgm = sound/win.ogg
";

    fn screen(winner: Option<VictoryWinner>) -> (VictoryScreenDefinition, BackgroundDefinition, VictoryScreenState) {
        let definition = VictoryScreenDefinition::from_text(&TextFile::parse(MOTIF), "en");
        let background = BackgroundDefinition::from_text(&TextFile::parse(""), "VictoryBG", "en", Size::new(320, 240));
        let state = VictoryScreenState::new(&definition, &background, winner);
        (definition, background, state)
    }

    #[test]
    fn reads_the_motif() {
        let (definition, ..) = screen(None);
        assert!(definition.enabled);
        assert_eq!(definition.portrait_sprite(), Some(SpriteId { group: 9000, image: 2 }));
        assert_eq!(definition.portrait.as_ref().unwrap().offset, Vec2::new(100.0, 20.0));
        assert_eq!(definition.quote.text_wrap, TextWrap::Words);
        assert_eq!(definition.music.as_ref().unwrap().path, "sound/win.ogg");
        assert_eq!(definition.fonts().count(), 2);
        let off = VictoryScreenDefinition::from_text(&TextFile::parse(""), "en");
        assert!(!off.enabled, "a motif without the section shows none");
        assert_eq!((off.time, off.fade_out_time), (DEFAULT_TIME, DEFAULT_FADE_OUT_TIME));
        assert_eq!(
            off.portrait_sprite(),
            Some(DEFAULT_VICTORY_PORTRAIT),
            "9000,2 by default"
        );
        assert!(off.name_font.is_none());
    }

    #[test]
    fn a_portrait_of_a_negative_group_is_none_and_an_action_shows_the_large_portrait() {
        let read = |keys: &str| {
            VictoryScreenDefinition::from_text(&TextFile::parse(&format!("[Victory Screen]\n{keys}\n")), "en")
        };
        let none = read("p1.spr = -1, 0");
        assert!(none.portrait.is_none());
        assert_eq!(none.portrait_sprite(), None);
        assert_eq!(read("p1.anim = 20").portrait_sprite(), Some(FALLBACK_VICTORY_PORTRAIT));
        assert_eq!(
            read("p1.spr = 9000, 5").portrait_sprite(),
            Some(SpriteId { group: 9000, image: 5 })
        );
    }

    #[test]
    fn the_winners_quote_replaces_the_motifs() {
        let winner = |quote: Option<&str>| VictoryWinner {
            character: CharacterReference(0),
            quote: quote.map(str::to_string),
        };
        let (definition, _, state) = screen(Some(winner(Some("Ha!"))));
        assert_eq!(state.quote_text(&definition), Some("Ha!"));
        let (definition, _, state) = screen(Some(winner(None)));
        assert_eq!(
            state.quote_text(&definition),
            Some("Winner!"),
            "a winner without a quote"
        );
    }

    #[test]
    fn a_match_nobody_won_has_no_quote_and_no_screen() {
        let (definition, background, mut state) = screen(None);
        assert_eq!(state.quote_text(&definition), None);
        assert_eq!(
            state.tick(
                &definition,
                &background,
                &AnimationFile::default(),
                &TickInput::default()
            ),
            Some(VictoryScreenEvent::Finished),
            "it ends on its first tick"
        );
    }

    fn winner() -> Option<VictoryWinner> {
        Some(VictoryWinner {
            character: CharacterReference(0),
            quote: None,
        })
    }

    /// The fade level of each frame until the screen ends, and the tick it ends on, for the
    /// motif's screen, or `definition` when given.
    fn trace(definition: Option<VictoryScreenDefinition>, input: impl Fn(u32) -> TickInput) -> (Vec<u16>, u32) {
        let (motif, background, _) = screen(winner());
        let definition = definition.unwrap_or(motif);
        let mut state = VictoryScreenState::new(&definition, &background, winner());
        let animations = AnimationFile::default();
        let mut levels = Vec::new();
        for tick in 0..1000 {
            if state
                .tick(&definition, &background, &animations, &input(tick))
                .is_some()
            {
                return (levels, tick);
            }
            levels.push(state.fade().level);
        }
        (levels, u32::MAX)
    }

    /// `held` pressed on tick `at`, and nothing held on any other.
    fn pressed_at(at: u32, held: [ButtonSet; 2], exit: bool) -> impl Fn(u32) -> TickInput {
        move |tick| {
            if tick == at {
                TickInput::default().next(held, exit)
            } else {
                TickInput::default()
            }
        }
    }

    const NOTHING: [ButtonSet; 2] = [ButtonSet::EMPTY; 2];

    #[test]
    fn its_time_starts_the_fade_out_from_that_ticks_frame() {
        let (levels, end) = trace(None, |_| TickInput::default());
        assert_eq!(end, 33, "30 ticks, then the 3 frames of the fade-out");
        assert_eq!(levels[..3], [0, 128, UNFADED_LEVEL], "the fade-in");
        assert!(levels[2..=30].iter().all(|&level| level == UNFADED_LEVEL));
        assert_eq!(levels[30..], [UNFADED_LEVEL, 171, 86]);
    }

    #[test]
    fn a_fade_in_of_no_ticks_starts_unfaded() {
        let (mut definition, ..) = screen(winner());
        definition.fade_in_time = 0;
        let (levels, _) = trace(Some(definition), |_| TickInput::default());
        assert_eq!(levels[0], UNFADED_LEVEL);
    }

    #[test]
    fn a_button_of_either_player_fades_out_from_its_own_frame() {
        for player in 0..2 {
            let mut held = NOTHING;
            held[player] = ButtonSet::EMPTY.with(PlayerButton::Start);
            let (levels, end) = trace(None, pressed_at(10, held, false));
            assert_eq!(end, 13, "player {player}");
            assert_eq!(levels[10..], [UNFADED_LEVEL, 171, 86]);
        }
        let direction = [ButtonSet::EMPTY.with(PlayerButton::Down), ButtonSet::EMPTY];
        assert_eq!(
            trace(None, pressed_at(10, direction, false)).1,
            33,
            "a direction skips nothing"
        );
    }

    #[test]
    fn esc_takes_the_motifs_fade_out_and_nothing_cuts_it_short() {
        let (levels, end) = trace(None, pressed_at(10, NOTHING, true));
        assert_eq!((levels[10..].to_vec(), end), (vec![UNFADED_LEVEL, 171, 86], 13));
        let again = |tick: u32| TickInput::default().next(NOTHING, tick == 10 || tick == 11);
        assert_eq!(trace(None, again).1, 13, "Esc during the fade-out");
        let both = [ButtonSet::EMPTY.with(PlayerButton::A), ButtonSet::EMPTY];
        assert_eq!(trace(None, pressed_at(10, both, true)).1, 13, "Esc with a button");
    }
}
