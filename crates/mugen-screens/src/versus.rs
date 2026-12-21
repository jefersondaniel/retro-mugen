//! The versus screen: who fights whom, while the match loads.
//!
//! - [`VersusScreenDefinition`]: the motif's `[VS Screen]`.
//! - [`VersusScreenState`]: the running screen. It ends once its time has passed
//!   or a button skips it, and the match has loaded.

use mugen_animations::{AnimationFile, AnimationFrame};
use mugen_backgrounds::{BackgroundDefinition, BackgroundState};
use mugen_elements::{ElementDefinition, ElementState, WIDEST_FIELD};
use mugen_fonts::FontSelection;
use mugen_geometry::Vec2;
use mugen_input::TickInput;
use mugen_sprites::Color;
use mugen_text::{TextFile, TextSection, ValueSource};

use crate::choose_buttons::is_choosing;
use crate::select::{read_portrait, LARGE_PORTRAIT};
use crate::{Fade, GameParameters, PadsGoingBack, PlayedBy, ScreenFade};

/// `time` when it isn't given. Follows Ikemen-GO's default.
const DEFAULT_TIME: u32 = 150;
/// `pX.name.spacing` when it isn't given: each name below the one before. Follows Ikemen-GO.
const DEFAULT_NAME_SPACING: Vec2 = Vec2::new(0.0, 14.0);
/// `fadein.time` and `fadeout.time` when the motif doesn't write them. Follows Ikemen-GO's
/// default, the stock motif's value.
const DEFAULT_FADE_TIME: u32 = 15;
/// What starts a conversion in `match.text`, and, written twice, a percent sign.
const CONVERSION_MARK: char = '%';

/// One player's part of `[VS Screen]`.
#[derive(Clone, PartialEq, Debug)]
pub struct PlayerVersusDefinition {
    /// The large portrait. Its sprite, [`LARGE_PORTRAIT`] unless it names one, is the character's:
    /// see [`crate::PortraitSprites`].
    pub portrait: ElementDefinition,
    /// Shown in place of the large portrait until it arrives.
    pub portrait_loading: ElementDefinition,
    pub name_offset: Vec2,
    pub name_font: FontSelection,
    /// From a Simul leader's name to its partner's.
    pub name_spacing: Vec2,
}

impl PlayerVersusDefinition {
    /// Where the name of the side's character at `index` of those the screen names goes.
    pub fn name_position(&self, index: usize) -> Vec2 {
        self.name_offset + self.name_spacing * index as f32
    }
}

/// `[VS Screen]`.
#[derive(Clone, PartialEq, Debug)]
pub struct VersusScreenDefinition {
    /// How many ticks before the screen fades out on its own.
    pub time: u32,
    pub fade_in_time: u32,
    pub fade_out_time: u32,
    pub players: [PlayerVersusDefinition; 2],
    /// `match`: arcade mode's match number, `match.text` written with it. A text only: an
    /// `anim` or `spr` given for it is left out. Follows Ikemen-GO.
    pub match_number: ElementDefinition,
}

impl VersusScreenDefinition {
    /// Reads `[VS Screen]`, or `[<language>.VS Screen]` when it exists.
    pub fn from_text(text: &TextFile, language: &str) -> Self {
        let section = text.localized_section_or_empty("VS Screen", language);
        Self {
            time: section.get_or("time", DEFAULT_TIME),
            fade_in_time: section.get_or("fadein.time", DEFAULT_FADE_TIME),
            fade_out_time: section.get_or("fadeout.time", DEFAULT_FADE_TIME),
            players: [read_player(section, "p1", false), read_player(section, "p2", true)],
            // The match text is read whole, as long as it is written. Follows Ikemen-GO.
            match_number: ElementDefinition::text_from_section(section, "match"),
        }
    }

    /// The fonts the screen draws with.
    pub fn fonts(&self) -> impl Iterator<Item = FontSelection> + '_ {
        self.players
            .iter()
            .flat_map(|player| {
                [Some(player.name_font), player.portrait_loading.font()]
                    .into_iter()
                    .flatten()
            })
            .chain(self.match_number.font())
    }
}

fn read_player(section: &TextSection, player: &str, is_second: bool) -> PlayerVersusDefinition {
    let key = |suffix: &str| format!("{player}.{suffix}");
    let mut portrait = read_portrait(section, player, LARGE_PORTRAIT, is_second);
    // The older `pX.pos` and `name.pos` are bases the offsets are added to, so either alone
    // places it. Follows Ikemen-GO.
    portrait.offset += section.get_or(&key("pos"), Vec2::ZERO);
    let name_offset = section.get_or(&key("name.pos"), Vec2::ZERO) + section.get_or(&key("name.offset"), Vec2::ZERO);
    PlayerVersusDefinition {
        portrait,
        portrait_loading: ElementDefinition::from_section(section, &key("loading")),
        name_offset,
        name_font: section.get_or_default(&key("name.font")),
        name_spacing: section.get_or(&key("name.spacing"), DEFAULT_NAME_SPACING),
    }
}

/// `match.text` with the match number in it, written as C's `printf` writes a number: `%i` or
/// `%d`, with any flags, width and precision (`%02d`), and the other forms C has for a number;
/// `%%` is a percent sign. The text is written whole. Follows Ikemen-GO, which formats it with
/// the match number. Our own rule where its formatting would fail: only the first conversion
/// takes the number, and any after it, or one this doesn't know, is written as it stands.
pub fn match_text(template: &str, number: i32) -> String {
    let mut written = String::with_capacity(template.len());
    let mut number_used = false;
    let mut rest = template;
    while let Some(mark) = rest.find(CONVERSION_MARK) {
        written.push_str(&rest[..mark]);
        let after_mark = &rest[mark + CONVERSION_MARK.len_utf8()..];
        if let Some(after) = after_mark.strip_prefix(CONVERSION_MARK) {
            written.push(CONVERSION_MARK);
            rest = after;
            continue;
        }
        match Conversion::read(after_mark) {
            Some((conversion, length)) if !number_used => {
                conversion.write(number, &mut written);
                number_used = true;
                rest = &after_mark[length..];
            }
            _ => {
                written.push(CONVERSION_MARK);
                rest = after_mark;
            }
        }
    }
    written.push_str(rest);
    written
}

/// One `printf` conversion of a number: what follows its `%`.
#[derive(Clone, Copy, Default)]
struct Conversion {
    left_aligned: bool,
    zero_padded: bool,
    plus_sign: bool,
    space_sign: bool,
    alternate: bool,
    width: usize,
    precision: Option<usize>,
    form: NumberForm,
}

/// How a conversion writes the number.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum NumberForm {
    #[default]
    Decimal,
    Unsigned,
    Octal,
    LowerHex,
    UpperHex,
    Fixed,
    Text,
}

/// Decimals `%f` writes without a precision, as C does.
const DEFAULT_FIXED_DECIMALS: usize = 6;

impl Conversion {
    /// The conversion `text` starts with, and how many bytes it takes; `None` when it isn't one.
    fn read(text: &str) -> Option<(Self, usize)> {
        let bytes = text.as_bytes();
        let mut conversion = Self::default();
        let mut at = 0;
        while let Some(&flag) = bytes.get(at) {
            match flag {
                b'-' => conversion.left_aligned = true,
                b'0' => conversion.zero_padded = true,
                b'+' => conversion.plus_sign = true,
                b' ' => conversion.space_sign = true,
                b'#' => conversion.alternate = true,
                _ => break,
            }
            at += 1;
        }
        // A width or precision stops at the widest field, as `TextFormat`'s do: a larger one
        // would only fill memory.
        let digits = |at: &mut usize| {
            let mut value = 0usize;
            while let Some(digit) = bytes.get(*at).filter(|byte| byte.is_ascii_digit()) {
                value = value.saturating_mul(10).saturating_add(usize::from(digit - b'0'));
                *at += 1;
            }
            value.min(WIDEST_FIELD)
        };
        conversion.width = digits(&mut at);
        if bytes.get(at) == Some(&b'.') {
            at += 1;
            conversion.precision = Some(digits(&mut at));
        }
        conversion.form = match bytes.get(at)? {
            b'd' | b'i' => NumberForm::Decimal,
            b'u' => NumberForm::Unsigned,
            b'o' => NumberForm::Octal,
            b'x' => NumberForm::LowerHex,
            b'X' => NumberForm::UpperHex,
            b'f' | b'F' => NumberForm::Fixed,
            b's' => NumberForm::Text,
            _ => return None,
        };
        Some((conversion, at + 1))
    }

    /// Writes `number` as the conversion says.
    fn write(&self, number: i32, written: &mut String) {
        let negative = number < 0 && matches!(self.form, NumberForm::Decimal | NumberForm::Fixed);
        let magnitude = number.unsigned_abs();
        let unsigned = number as u32;
        let mut digits = match self.form {
            NumberForm::Decimal => magnitude.to_string(),
            NumberForm::Unsigned => unsigned.to_string(),
            NumberForm::Octal => format!("{unsigned:o}"),
            NumberForm::LowerHex => format!("{unsigned:x}"),
            NumberForm::UpperHex => format!("{unsigned:X}"),
            NumberForm::Fixed => {
                let decimals = self.precision.unwrap_or(DEFAULT_FIXED_DECIMALS);
                format!("{:.*}", decimals, f64::from(magnitude))
            }
            NumberForm::Text => number.to_string(),
        };
        let whole = !matches!(self.form, NumberForm::Fixed | NumberForm::Text);
        if let (true, Some(precision)) = (whole, self.precision) {
            if precision == 0 && number == 0 {
                digits.clear();
            }
            let leading_zeros = precision.saturating_sub(digits.len());
            if leading_zeros > 0 {
                let mut padded = String::with_capacity(precision);
                padded.extend(core::iter::repeat_n('0', leading_zeros));
                padded.push_str(&digits);
                digits = padded;
            }
        }
        let sign = if negative {
            "-"
        } else if self.form == NumberForm::Decimal || self.form == NumberForm::Fixed {
            if self.plus_sign {
                "+"
            } else if self.space_sign {
                " "
            } else {
                ""
            }
        } else {
            ""
        };
        let prefix = match self.form {
            NumberForm::Octal if self.alternate && !digits.starts_with('0') => "0",
            NumberForm::LowerHex if self.alternate && number != 0 => "0x",
            NumberForm::UpperHex if self.alternate && number != 0 => "0X",
            _ => "",
        };
        let length = sign.len() + prefix.len() + digits.len();
        let padding = self.width.saturating_sub(length);
        let zeros = self.zero_padded && !self.left_aligned && !(whole && self.precision.is_some());
        if !self.left_aligned && !zeros {
            written.extend(core::iter::repeat_n(' ', padding));
        }
        written.push_str(sign);
        written.push_str(prefix);
        if zeros {
            written.extend(core::iter::repeat_n('0', padding));
        }
        written.push_str(&digits);
        if self.left_aligned {
            written.extend(core::iter::repeat_n(' ', padding));
        }
    }
}

/// Something the versus screen asks the host to do.
// The teams it finishes with are a plain copy, made once a visit: a box would only allocate.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VersusScreenEvent {
    /// The screen has ended: the match can start.
    Finished(GameParameters),
    /// Esc's fade-out has ended: back to the select screen.
    Cancelled,
}

/// Everything about the versus screen that changes over time.
#[derive(Clone, PartialEq, Debug)]
pub struct VersusScreenState {
    pub parameters: GameParameters,
    pub tick: u32,
    pub fade: Fade,
    shown_fade: Fade,
    pub background: BackgroundState,
    /// What shows in place of each large portrait until it arrives.
    portrait_loading: [ElementState; 2],
    cancelling: bool,
    /// Faded out and waiting for the match: the screen is black while a match loads after this
    /// screen.
    waiting_for_match: bool,
    /// Whether a button ends the screen early ([`VersusScreenState::forbid_skipping`]).
    skippable: bool,
}

impl VersusScreenState {
    pub fn new(
        definition: &VersusScreenDefinition,
        background: &BackgroundDefinition,
        parameters: GameParameters,
    ) -> Self {
        Self {
            parameters,
            tick: 0,
            fade: Fade::fade_in(definition.fade_in_time),
            shown_fade: Fade::fade_in(definition.fade_in_time),
            background: BackgroundState::new(background),
            portrait_loading: [ElementState::new(), ElementState::new()],
            cancelling: false,
            waiting_for_match: false,
            skippable: true,
        }
    }

    /// From now on no button ends the screen early: what ends it is its time, or
    /// [`VersusScreenState::end_now`]. Esc still goes back.
    pub fn forbid_skipping(&mut self) {
        self.skippable = false;
    }

    /// Whether the screen has shown all it shows, by its time or a button, and now only waits
    /// for the match, black. Not when Esc is taking it back.
    pub fn has_ended(&self) -> bool {
        self.fade.is_finished() && !self.cancelling
    }

    /// Ends the screen at once, as if its fade-out had run: its next tick finishes it, once the
    /// match can start.
    pub fn end_now(&mut self) {
        if !self.fade.is_finished() {
            self.fade = Fade::fade_out(0);
        }
    }

    /// Runs one tick. `match_loaded` says whether the match can start: the screen
    /// stays, black, until it can. Loading speed can delay the match, but it doesn't
    /// change what happens in it.
    ///
    /// `input` is the menus' input with the host's back button alone in its `exit`: a pad's
    /// East is Esc here when it is one of `pads_going_back`, and nothing otherwise, as it
    /// holds no button in menus. Before the fights of a run two people play together, the
    /// East of the one who didn't choose the mode mustn't drop the run.
    ///
    /// Follows Ikemen-GO's order: the screen's time counts from the end of its fade-in, and once
    /// it has passed, or a person's choosing button skips it, the motif's fade-out starts, its
    /// first frame shown on that tick. Only the controls a person plays with skip, not those of
    /// a side the computer plays. Esc, at any time, takes the motif's fade-out from its start and
    /// goes back, a fade-out under way included. The tick after the fade-out's last frame shows
    /// nothing: the screen finishes, or stays black until the match has loaded.
    pub fn tick(
        &mut self,
        definition: &VersusScreenDefinition,
        background: &BackgroundDefinition,
        animations: &AnimationFile,
        input: &TickInput,
        pads_going_back: PadsGoingBack,
        match_loaded: bool,
    ) -> Vec<VersusScreenEvent> {
        let mut events = Vec::new();
        let goes_back = pads_going_back.goes_back(input);
        if self.fade.is_finished() {
            if self.cancelling || goes_back {
                self.cancelling = true;
                events.push(VersusScreenEvent::Cancelled);
            } else if match_loaded {
                events.push(VersusScreenEvent::Finished(self.parameters));
            } else {
                self.waiting_for_match = true;
            }
            return events;
        }
        self.tick = self.tick.saturating_add(1);
        if !self.fade.is_fading_out() {
            let time_has_passed = self.tick >= definition.fade_in_time.saturating_add(definition.time);
            if time_has_passed || (self.skippable && self.a_person_skips(input)) {
                self.fade = Fade::fade_out(definition.fade_out_time);
            }
        }
        if goes_back && !self.cancelling {
            self.fade = Fade::fade_out(definition.fade_out_time);
            self.cancelling = true;
        }
        self.background.step(background, animations);
        for (player, state) in definition.players.iter().zip(&mut self.portrait_loading) {
            player.portrait_loading.step_animation(animations, state);
        }
        self.shown_fade = self.fade;
        self.fade.step();
        events
    }

    /// Whether a choosing button skips the screen on this tick: one pressed on the controls a
    /// person of either team plays with. Follows Ikemen-GO, which reads the skip keys of the
    /// sides the computer doesn't play.
    fn a_person_skips(&self, input: &TickInput) -> bool {
        self.parameters
            .teams
            .iter()
            .flat_map(|team| team.members())
            .any(|member| match member.played_by {
                PlayedBy::Person { input: player } => input.players.get(player).is_some_and(is_choosing),
                PlayedBy::Computer { .. } => false,
            })
    }

    /// The frame shown in place of a player's large portrait until it arrives.
    pub fn portrait_loading_frame(
        &self,
        player: usize,
        definition: &VersusScreenDefinition,
        animations: &AnimationFile,
    ) -> Option<AnimationFrame> {
        definition.players[player]
            .portrait_loading
            .animation_frame(animations, &self.portrait_loading[player])
    }

    pub fn fade(&self) -> ScreenFade {
        let level = if self.waiting_for_match {
            0
        } else {
            self.shown_fade.level()
        };
        ScreenFade {
            level,
            color: Color::BLACK,
        }
    }
}

#[cfg(test)]
mod tests {
    use mugen_elements::ElementType;
    use mugen_geometry::Size;
    use mugen_input::{ButtonSet, FrameInput, PlayerButton};

    use super::*;
    use crate::{
        CharacterReference, PlayedBy, SelectedCharacter, SelectedMember, SelectedTeam, StageReference, UNFADED_LEVEL,
    };

    /// More ticks than any fade-out of Esc's lasts in these tests.
    const ESC_FADE_TICKS_AT_MOST: u32 = 1000;

    const VS: &str = "[VS Screen]\ntime = 5\nfadein.time = 1\nfadeout.time = 2\np1.pos = 3,4\np1.name.offset = 1,1\np1.name.pos = 2,2\np2.spr = 9000,1\n";

    fn member(character: usize) -> SelectedMember {
        SelectedMember {
            character: SelectedCharacter {
                reference: CharacterReference(character),
                palette: 0,
            },
            played_by: PlayedBy::Person { input: 0 },
        }
    }

    fn parameters() -> GameParameters {
        GameParameters {
            teams: [SelectedTeam::single(member(0)), SelectedTeam::single(member(0))],
            selected_stage: StageReference(0),
            home_side: 0,
            match_number: None,
            music_from: None,
        }
    }

    #[test]
    fn the_match_number_goes_where_the_text_says() {
        assert_eq!(match_text("Match %i", 3), "Match 3");
        assert_eq!(match_text("%d%% done", 50), "50% done");
        assert_eq!(match_text("No number", 2), "No number");
        assert_eq!(match_text("Round %02d", 7), "Round 07");
        assert_eq!(
            match_text("Match %%i", 7),
            "Match %i",
            "an escaped percent takes no number"
        );
        let text =
            TextFile::parse("[VS Screen]\nmatch.text = \"Match %i\"\nmatch.font = 3,0,0\nmatch.offset = 159,12\n");
        let definition = VersusScreenDefinition::from_text(&text, "en");
        assert!(definition.match_number.draws_something());
        assert_eq!(definition.match_number.offset, Vec2::new(159.0, 12.0));
    }

    #[test]
    fn the_match_text_is_written_whole_with_every_form_of_a_number() {
        let long = format!("Match %i {}", "x".repeat(300));
        assert_eq!(
            match_text(&long, 4),
            format!("Match 4 {}", "x".repeat(300)),
            "never cut"
        );
        assert_eq!(match_text("[%5d]", 42), "[   42]");
        assert_eq!(match_text("[%-5d]", 42), "[42   ]");
        assert_eq!(match_text("[%+d]", 42), "[+42]");
        assert_eq!(match_text("[% d]", 42), "[ 42]");
        assert_eq!(match_text("[%.3d]", 7), "[007]");
        assert_eq!(match_text("[%05d]", -7), "[-0007]");
        assert_eq!(
            match_text("%x %X %#x %o %#o", 255),
            "ff %X %#x %o %#o",
            "the number goes to the first only"
        );
        assert_eq!(match_text("%#X", 255), "0XFF");
        assert_eq!(match_text("%#o", 8), "010");
        assert_eq!(match_text("%u", 3), "3");
        assert_eq!(match_text("%.2f", 3), "3.00");
        assert_eq!(match_text("%s!", 3), "3!");
        assert_eq!(match_text("%i and %i", 3), "3 and %i");
        assert_eq!(match_text("50%! %i", 3), "50%! 3", "a mark that starts no conversion");
        assert_eq!(match_text("ends with %", 3), "ends with %");
    }

    #[test]
    fn a_huge_width_or_precision_stops_at_the_widest_field() {
        let written = match_text("[%999999999999d]", 7);
        assert_eq!(written.len(), WIDEST_FIELD + 2, "the width capped");
        assert!(written.ends_with("7]"));
        let written = match_text("%.4000000000d", 7);
        assert_eq!(
            written,
            format!("{}7", "0".repeat(WIDEST_FIELD - 1)),
            "the precision capped"
        );
        let written = match_text("%.99999999f", 7);
        assert_eq!(written.len(), "7.".len() + WIDEST_FIELD, "decimals capped too");
    }

    #[test]
    fn a_match_element_is_a_text_only() {
        let read =
            |keys: &str| VersusScreenDefinition::from_text(&TextFile::parse(&format!("[VS Screen]\n{keys}")), "en");
        for keys in ["match.anim = 900\n", "match.spr = 1,0\n"] {
            assert!(!read(keys).match_number.draws_something(), "{keys:?}: a picture alone");
        }
        let written = read("match.spr = 1,0\nmatch.font = 2,0,0\nmatch.text = \"Match %i\"\n").match_number;
        let ElementType::Text { font, text } = written.element_type else {
            panic!("a text beside a sprite is written")
        };
        assert_eq!((font.font, text.as_str()), (2, "Match %i"));
    }

    fn screen() -> (VersusScreenDefinition, BackgroundDefinition, VersusScreenState) {
        let definition = VersusScreenDefinition::from_text(&TextFile::parse(VS), "en");
        let background = BackgroundDefinition::from_text(&TextFile::parse(""), "VersusBG", "en", Size::new(320, 240));
        let state = VersusScreenState::new(&definition, &background, parameters());
        (definition, background, state)
    }

    fn run(
        definition: &VersusScreenDefinition,
        background: &BackgroundDefinition,
        state: &mut VersusScreenState,
        input: TickInput,
        loaded: bool,
    ) -> Vec<VersusScreenEvent> {
        run_with(definition, background, state, input, PadsGoingBack::Any, loaded)
    }

    fn run_with(
        definition: &VersusScreenDefinition,
        background: &BackgroundDefinition,
        state: &mut VersusScreenState,
        input: TickInput,
        pads_going_back: PadsGoingBack,
        loaded: bool,
    ) -> Vec<VersusScreenEvent> {
        state.tick(
            definition,
            background,
            &AnimationFile::default(),
            &input,
            pads_going_back,
            loaded,
        )
    }

    /// East pressed on `player`'s own pad, or, without one, on a pad no player holds: it holds
    /// none of anyone's buttons, as menus read it.
    fn pad_east(player: Option<usize>) -> TickInput {
        let mut pad_back_held = [false; 2];
        if let Some(player) = player {
            pad_back_held[player] = true;
        }
        TickInput::default().next_frame(FrameInput {
            menu_back_held: true,
            pad_back_held,
            ..FrameInput::NONE
        })
    }

    fn exit() -> TickInput {
        TickInput::default().next([ButtonSet::EMPTY; 2], true)
    }

    /// `button` pressed on `player`'s controls.
    fn pressed(player: usize, button: PlayerButton) -> TickInput {
        let mut held = [ButtonSet::EMPTY; 2];
        held[player] = ButtonSet::EMPTY.with(button);
        TickInput::default().next(held, false)
    }

    /// Ticks with nothing pressed until Esc's fade-out ends, and says whether it went back.
    fn goes_back_after_its_fade(
        definition: &VersusScreenDefinition,
        background: &BackgroundDefinition,
        state: &mut VersusScreenState,
        pads_going_back: PadsGoingBack,
    ) -> bool {
        for _ in 0..ESC_FADE_TICKS_AT_MOST {
            let events = run_with(
                definition,
                background,
                state,
                TickInput::default(),
                pads_going_back,
                true,
            );
            match events.as_slice() {
                [] => {}
                [VersusScreenEvent::Cancelled] => return true,
                _ => return false,
            }
        }
        false
    }

    #[test]
    fn only_the_choosers_pad_goes_back_where_two_play_one_side_and_any_pads_east_elsewhere() {
        let (definition, background, _) = screen();
        let fresh = || VersusScreenState::new(&definition, &background, parameters());
        let chooser = PadsGoingBack::OnlyOf { player: 0 };

        let mut state = fresh();
        run_with(&definition, &background, &mut state, pad_east(Some(1)), chooser, false);
        assert!(
            !state.cancelling && !state.fade.is_fading_out(),
            "the partner's East does nothing"
        );
        run_with(&definition, &background, &mut state, pad_east(Some(0)), chooser, false);
        assert!(state.cancelling);
        assert!(goes_back_after_its_fade(&definition, &background, &mut state, chooser));

        let mut state = fresh();
        run_with(
            &definition,
            &background,
            &mut state,
            exit(),
            PadsGoingBack::OnlyOf { player: 1 },
            false,
        );
        assert!(state.cancelling, "Esc goes back whoever chose");

        let mut state = fresh();
        run_with(
            &definition,
            &background,
            &mut state,
            pad_east(None),
            PadsGoingBack::Any,
            false,
        );
        assert!(state.cancelling, "elsewhere any pad's East goes back");

        // While the match loads after the screen has faded out.
        let mut state = fresh();
        for _ in 0..20 {
            run_with(
                &definition,
                &background,
                &mut state,
                TickInput::default(),
                chooser,
                false,
            );
        }
        assert_eq!(
            run_with(&definition, &background, &mut state, pad_east(Some(1)), chooser, false),
            []
        );
        assert_eq!(
            run_with(&definition, &background, &mut state, pad_east(Some(0)), chooser, false),
            [VersusScreenEvent::Cancelled]
        );
    }

    #[test]
    fn reads_fallbacks_and_old_key_names() {
        let (definition, ..) = screen();
        assert_eq!(
            definition.players[0].portrait.offset,
            Vec2::new(3.0, 4.0),
            "pos alone places it"
        );
        let both = TextFile::parse("[VS Screen]\np1.pos = 3,4\np1.offset = 10,10\n");
        let both = VersusScreenDefinition::from_text(&both, "en");
        assert_eq!(
            both.players[0].portrait.offset,
            Vec2::new(13.0, 14.0),
            "pos is a base the offset adds to"
        );
        assert!(
            definition.players[1].portrait.flip.horizontal,
            "the second player's portrait faces the other way, as Ikemen-GO's p2.facing does"
        );
        assert_eq!(
            definition.players[0].name_offset,
            Vec2::new(3.0, 3.0),
            "name.pos is a base name.offset adds to"
        );
    }

    #[test]
    fn missing_fade_times_fade_for_a_quarter_second_and_written_ones_are_used() {
        let bare = VersusScreenDefinition::from_text(&TextFile::parse("[VS Screen]\n"), "en");
        assert_eq!((bare.fade_in_time, bare.fade_out_time), (15, 15));
        let written = VersusScreenDefinition::from_text(
            &TextFile::parse("[VS Screen]\nfadein.time = 0\nfadeout.time = 40\n"),
            "en",
        );
        assert_eq!((written.fade_in_time, written.fade_out_time), (0, 40));
    }

    #[test]
    fn names_go_one_below_the_other_unless_the_motif_spaces_them() {
        let (definition, ..) = screen();
        let first = &definition.players[0];
        assert_eq!(first.name_spacing, Vec2::new(0.0, 14.0));
        assert_eq!(first.name_position(1), first.name_offset + Vec2::new(0.0, 14.0));
        let spaced = TextFile::parse("[VS Screen]\np2.name.offset = 10,20\np2.name.spacing = -15,25\n");
        let spaced = VersusScreenDefinition::from_text(&spaced, "en");
        assert_eq!(spaced.players[1].name_position(2), Vec2::new(-20.0, 70.0));
    }

    #[test]
    fn ends_after_its_time_once_the_match_has_loaded() {
        let (definition, background, mut state) = screen();
        let mut finished = None;
        for tick in 1..=30 {
            let events = run(&definition, &background, &mut state, TickInput::default(), tick >= 16);
            if let [VersusScreenEvent::Finished(parameters)] = events.as_slice() {
                assert_eq!(*parameters, state.parameters);
                finished = Some(tick);
                break;
            }
            assert_eq!(events, []);
        }
        assert_eq!(finished, Some(16), "black, it waits for the match");
        assert!(state.has_ended());
    }

    /// The tick, from 1, on which the screen starts fading out, given each tick's input.
    fn fade_out_start(parameters: GameParameters, input: impl Fn(u32) -> TickInput) -> Option<u32> {
        let (definition, background, _) = screen();
        let mut state = VersusScreenState::new(&definition, &background, parameters);
        (1..=20).find(|&tick| {
            run(&definition, &background, &mut state, input(tick), false);
            state.fade.is_fading_out()
        })
    }

    #[test]
    fn its_time_counts_from_the_end_of_the_fade_in() {
        // A time of 5 after a fade-in of 1: the sixth tick.
        assert_eq!(fade_out_start(parameters(), |_| TickInput::default()), Some(6));
    }

    #[test]
    fn a_persons_choosing_button_skips_and_a_computers_or_a_direction_does_not() {
        let on_third = |player: usize, button: PlayerButton| {
            move |tick: u32| {
                if tick == 3 {
                    pressed(player, button)
                } else {
                    TickInput::default()
                }
            }
        };
        assert_eq!(fade_out_start(parameters(), on_third(0, PlayerButton::A)), Some(3));
        assert_eq!(fade_out_start(parameters(), on_third(0, PlayerButton::Start)), Some(3));
        assert_eq!(
            fade_out_start(parameters(), on_third(1, PlayerButton::A)),
            Some(6),
            "nobody plays with the second player's controls"
        );
        assert_eq!(fade_out_start(parameters(), on_third(0, PlayerButton::Left)), Some(6));

        let mut against_a_person = parameters();
        against_a_person.teams[1] = SelectedTeam::single(SelectedMember {
            played_by: PlayedBy::Person { input: 1 },
            ..member(0)
        });
        assert_eq!(fade_out_start(against_a_person, on_third(1, PlayerButton::A)), Some(3));
        let mut against_the_computer = parameters();
        against_the_computer.teams[1] = SelectedTeam::single(SelectedMember {
            played_by: PlayedBy::Computer { level: 4 },
            ..member(0)
        });
        assert_eq!(
            fade_out_start(against_the_computer, on_third(1, PlayerButton::A)),
            Some(6)
        );

        let (definition, background, mut state) = screen();
        state.forbid_skipping();
        run(&definition, &background, &mut state, pressed(0, PlayerButton::A), false);
        assert!(!state.fade.is_fading_out(), "no skipping once forbidden");
    }

    #[test]
    fn it_stays_black_while_the_match_loads() {
        let (definition, background, mut state) = screen();
        for _ in 0..20 {
            run(&definition, &background, &mut state, TickInput::default(), false);
        }
        assert!(state.fade.is_finished());
        assert_eq!(state.fade().level, 0);
    }

    /// The fade level of each tick's frame, with nothing pressed and the match not loaded.
    fn levels(definition: &VersusScreenDefinition, ticks: usize) -> Vec<u16> {
        let (_, background, _) = screen();
        let mut state = VersusScreenState::new(definition, &background, parameters());
        (0..ticks)
            .map(|_| {
                run(definition, &background, &mut state, TickInput::default(), false);
                state.fade().level
            })
            .collect()
    }

    #[test]
    fn the_fade_in_and_the_screens_frames_before_its_time() {
        let (definition, ..) = screen();
        let shown = levels(&definition, 5);
        assert!(shown[0] < UNFADED_LEVEL, "the fade-in's first frame");
        assert_eq!(shown[1..], [UNFADED_LEVEL; 4]);
    }

    #[test]
    fn esc_takes_the_motifs_fade_out_and_goes_back_with_a_button_too() {
        let exit_with_a_button =
            TickInput::default().next([ButtonSet::EMPTY.with(PlayerButton::A), ButtonSet::EMPTY], true);
        for input in [exit(), exit_with_a_button] {
            let (definition, background, mut state) = screen();
            run(&definition, &background, &mut state, TickInput::default(), true);
            assert_eq!(run(&definition, &background, &mut state, input, true), []);
            assert!(state.fade.is_fading_out() && state.cancelling);
            assert_eq!(state.fade().level, UNFADED_LEVEL, "the fade-out's first frame");
            assert!(goes_back_after_its_fade(
                &definition,
                &background,
                &mut state,
                PadsGoingBack::Any
            ));
            assert!(!state.has_ended(), "it goes back rather than on");
        }
    }

    #[test]
    fn esc_during_a_fade_out_starts_it_again_and_goes_back() {
        let (definition, background, mut state) = screen();
        while !state.fade.is_fading_out() {
            run(&definition, &background, &mut state, TickInput::default(), true);
        }
        assert_eq!(run(&definition, &background, &mut state, exit(), true), []);
        assert!(state.cancelling);
        assert_eq!(state.fade().level, UNFADED_LEVEL, "the motif's fade-out from its start");
        assert!(goes_back_after_its_fade(
            &definition,
            &background,
            &mut state,
            PadsGoingBack::Any
        ));
    }

    #[test]
    fn esc_while_the_match_loads_after_the_fade_goes_back() {
        let (definition, background, mut state) = screen();
        for _ in 0..20 {
            run(&definition, &background, &mut state, TickInput::default(), false);
        }
        assert_eq!(state.fade().level, 0);
        assert_eq!(
            run(&definition, &background, &mut state, exit(), false),
            [VersusScreenEvent::Cancelled]
        );
    }
}
