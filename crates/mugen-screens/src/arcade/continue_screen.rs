//! The continue screen, after a lost arcade match: Yes goes back to select for the same
//! opponent, No ends the run.
//!
//! - [`ContinueScreenDefinition`]: the motif's `[Continue Screen]`.
//! - [`ContinueScreenState`]: the choice, and the fades around it.

use mugen_animations::{Animation, ElementDuration};
use mugen_elements::ElementDefinition;
use mugen_geometry::Vec2;
use mugen_input::{PlayerButton, TickInput};
use mugen_sounds::SoundId;
use mugen_sprites::Color;
use mugen_text::{TextFile, ValueSource};

use crate::choose_buttons::is_choosing;
use crate::{Fade, ScreenFade};

/// Where the question and answers are placed from when the motif writes no `pos`, in motif
/// coordinates. Follows Ikemen-GO.
const DEFAULT_POSITION: Vec2 = Vec2::new(160.0, 40.0);
/// `enabled` when the motif doesn't write it: the screen shows. Follows Ikemen-GO's default, the
/// stock motif's value.
const DEFAULT_ENABLED: i32 = 1;
/// `fadein.time` and `fadeout.time` when the motif doesn't write them. Follows Ikemen-GO.
const DEFAULT_FADE_IN_TIME: u32 = 8;
const DEFAULT_FADE_OUT_TIME: u32 = 120;
/// The longest the screen waits after the answer for the fighters' actions, in ticks, before it
/// fades out. Follows Ikemen-GO.
const LONGEST_ANSWER_WAIT: u32 = 120;
/// How long an element shown for ever counts for in [`ContinueScreenState::answer_wait`], in
/// ticks. Follows Ikemen-GO.
const FOREVER_ELEMENT_WAIT: u32 = 1;

/// The directions that move between Yes and No. Follows Ikemen-GO: each switches to the other
/// answer.
const SWITCHING_DIRECTIONS: [PlayerButton; 4] = [
    PlayerButton::Up,
    PlayerButton::Down,
    PlayerButton::Left,
    PlayerButton::Right,
];

/// The motif's sounds of a move between the answers and of an answer. Follows Ikemen-GO's defaults
/// for its own `move.snd` and `done.snd`, which a motif for M.U.G.E.N doesn't have.
const MOVE_SOUND: SoundId = SoundId::new(100, 0);
const DONE_SOUND: SoundId = SoundId::new(100, 1);

/// What the screen writes itself for a motif without `continue`, centred on `pos`. Follows
/// Ikemen-GO, whose default `continue.offset` is 0,0.
pub const BUILT_IN_QUESTION: &str = "Continue?";
/// What the screen writes itself for a motif without its own answers.
pub const BUILT_IN_YES: &str = "Yes";
pub const BUILT_IN_NO: &str = "No";

/// `[Continue Screen]`. Its elements are placed from `pos`, and drawn with the fight screen's
/// fonts and sprites.
#[derive(Clone, PartialEq, Debug)]
pub struct ContinueScreenDefinition {
    pub enabled: bool,
    pub position: Vec2,
    /// `fadein.time` and `fadeout.time`, in ticks: the fade-in as the screen opens, and the
    /// fade-out after the answer.
    pub fade_in_time: u32,
    pub fade_out_time: u32,
    /// `continue`: the question. Without it, the screen may write its own.
    pub question: ElementDefinition,
    /// `yes` and `no`, not chosen, then chosen. Without them, the screen may write its own.
    pub yes: ElementDefinition,
    pub yes_active: ElementDefinition,
    pub no: ElementDefinition,
    pub no_active: ElementDefinition,
}

impl ContinueScreenDefinition {
    pub fn from_text(text: &TextFile, language: &str) -> Self {
        let section = text.localized_section_or_empty("Continue Screen", language);
        let element = |prefix: &str| ElementDefinition::from_section(section, prefix);
        Self {
            enabled: section.get_or("enabled", DEFAULT_ENABLED) != 0,
            position: section.get_or("pos", DEFAULT_POSITION),
            fade_in_time: section.get_or("fadein.time", DEFAULT_FADE_IN_TIME),
            fade_out_time: section.get_or("fadeout.time", DEFAULT_FADE_OUT_TIME),
            question: element("continue"),
            yes: element("yes"),
            yes_active: element("yes.active"),
            no: element("no"),
            no_active: element("no.active"),
        }
    }

    /// Its elements, in the order a screen's [`mugen_elements::ElementAnimations`] keeps them:
    /// the question, Yes, Yes chosen, No and No chosen.
    pub fn elements(&self) -> [&ElementDefinition; 5] {
        [&self.question, &self.yes, &self.yes_active, &self.no, &self.no_active]
    }

    /// Whether the screen writes with the fight screen's font `number`, so a fight needs it
    /// loaded: whether it is enabled and one of the motif's elements writes with it. A disabled
    /// screen draws nothing, and the screen's own texts are written with a font of the host's.
    pub fn uses_font(&self, number: usize) -> bool {
        self.enabled
            && self.elements().iter().any(|element| {
                element
                    .font()
                    .is_some_and(|font| usize::try_from(font.font).is_ok_and(|font| font == number))
            })
    }

    /// Which of [`Self::elements`] the screen writes itself: each the motif doesn't draw, as
    /// Ikemen-GO fills each element of the motif from its own defaults, one by one. A motif that
    /// writes `yes` and `no` but neither `yes.active` nor `no.active` keeps its own Yes and No
    /// for the answer not chosen, and the screen writes only the chosen one's.
    pub fn writes_its_own(&self) -> [bool; 5] {
        self.elements().map(|element| !element.draws_something())
    }

    /// Whether the screen writes its own question, for a motif that has none.
    pub fn writes_its_own_question(&self) -> bool {
        let [question, ..] = self.writes_its_own();
        question
    }
}

/// What the player answers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ContinueChoice {
    Yes,
    No,
}

impl ContinueChoice {
    /// Which of [`ContinueScreenDefinition::elements`] show while this is the choice: the
    /// question always, the chosen answer's active element and the other's plain one.
    pub fn shown_elements(self) -> [bool; 5] {
        let yes = self == Self::Yes;
        [true, !yes, yes, yes, !yes]
    }
}

/// What a tick of the screen asks for, one thing at most: an answer comes ticks after its sound.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ContinueScreenEvent {
    /// Play this sound of the motif's.
    PlaySound(SoundId),
    /// The fade-out after the answer has ended.
    Answered(ContinueChoice),
}

/// How far the screen has gone after its answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AfterAnswer {
    /// Given on this tick: how long to wait is measured on the next.
    Given,
    /// Waiting `ticks_left` more ticks for the fighters' actions, then fading out.
    Waiting { ticks_left: u32 },
    /// Fading out: the screen ends once `ticks_left` is 0.
    FadingOut { ticks_left: u32 },
}

/// The player's answer, and how far the screen has gone after it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Answer {
    choice: ContinueChoice,
    after: AfterAnswer,
}

/// The choice and its fades. It waits for the player, however long they take.
#[derive(Clone, PartialEq, Debug)]
pub struct ContinueScreenState {
    pub choice: ContinueChoice,
    pub fade: Fade,
    shown_fade: Fade,
    answer: Option<Answer>,
    /// How long the fade-out after the answer lasts, in ticks.
    fade_out_time: u32,
}

impl Default for ContinueScreenState {
    /// The screen as it opens with the default fades, Yes chosen.
    fn default() -> Self {
        Self::with_fades(DEFAULT_FADE_IN_TIME, DEFAULT_FADE_OUT_TIME)
    }
}

impl ContinueScreenState {
    /// The screen as it opens with `definition`'s fades, Yes chosen.
    pub fn new(definition: &ContinueScreenDefinition) -> Self {
        Self::with_fades(definition.fade_in_time, definition.fade_out_time)
    }

    fn with_fades(fade_in_time: u32, fade_out_time: u32) -> Self {
        Self {
            choice: ContinueChoice::Yes,
            fade: Fade::fade_in(fade_in_time),
            shown_fade: Fade::fade_in(fade_in_time),
            answer: None,
            fade_out_time,
        }
    }

    /// How long the screen waits after its answer for a fighter playing `animation`, in ticks,
    /// before [`Self::tick`] caps it: the action's length, its elements' times added up, one
    /// shown for ever counting as a tick. Follows Ikemen-GO.
    pub fn answer_wait(animation: &Animation) -> u32 {
        animation
            .elements()
            .iter()
            .map(|element| match element.duration {
                ElementDuration::Ticks(ticks) => ticks,
                ElementDuration::Forever => FOREVER_ELEMENT_WAIT,
            })
            .fold(0, u32::saturating_add)
    }

    /// Runs one tick with the input of the player on `side`, as menus read it but with the
    /// host's back button alone in its `exit`: a direction moves between Yes and No, and a
    /// button or Start confirms. Esc is No, and so is East on that player's own pad once the
    /// screen has faded in. East on any other pad answers nothing, as none of its buttons do,
    /// and nor does one pressed while the screen fades in: East is a fighter's button, which
    /// the other person, or the one asked, may still be pressing as the fight ends, and a
    /// No ends the run for both.
    ///
    /// Any direction switches to the other answer, with a sound, and an answer has its own, as
    /// Ikemen-GO's do. Once answered, the screen
    /// reads no input at all, Esc and East included, and goes on as Ikemen-GO's does. On the next
    /// tick it calls `longest_wait`, once, for the longest [`Self::answer_wait`] of the actions
    /// the fighters on the stage play then, and waits that many ticks, 120 at most. Then it
    /// starts the motif's fade-out, and gives the answer on the tick the fade-out has run its
    /// length.
    pub fn tick(
        &mut self,
        input: &TickInput,
        side: usize,
        longest_wait: impl FnOnce() -> u32,
    ) -> Option<ContinueScreenEvent> {
        let sound = match self.answer {
            None => self.read_answer(input, side),
            Some(answer) => {
                let after = match answer.after {
                    AfterAnswer::Given => self.wait_or_fade_out(longest_wait().min(LONGEST_ANSWER_WAIT)),
                    AfterAnswer::Waiting { ticks_left } => self.wait_or_fade_out(ticks_left),
                    AfterAnswer::FadingOut { ticks_left } => AfterAnswer::FadingOut {
                        ticks_left: ticks_left.saturating_sub(1),
                    },
                };
                if after == (AfterAnswer::FadingOut { ticks_left: 0 }) {
                    return Some(ContinueScreenEvent::Answered(answer.choice));
                }
                self.answer = Some(Answer { after, ..answer });
                None
            }
        };
        self.shown_fade = self.fade;
        self.fade.step();
        sound.map(ContinueScreenEvent::PlaySound)
    }

    /// Reads the asked player's input while no answer is given, and gives the sound of what they
    /// did.
    fn read_answer(&mut self, input: &TickInput, side: usize) -> Option<SoundId> {
        let player = &input.players[side];
        let fading_in = matches!(self.fade, Fade::In { .. });
        if input.exit.pressed || (input.pad_back[side].pressed && !fading_in) {
            self.choose(ContinueChoice::No);
            Some(DONE_SOUND)
        } else if SWITCHING_DIRECTIONS
            .iter()
            .any(|&direction| player.was_pressed(direction))
        {
            self.choice = match self.choice {
                ContinueChoice::Yes => ContinueChoice::No,
                ContinueChoice::No => ContinueChoice::Yes,
            };
            Some(MOVE_SOUND)
        } else if is_choosing(player) {
            self.choose(self.choice);
            Some(DONE_SOUND)
        } else {
            None
        }
    }

    /// Takes `choice` as the answer, and shows it.
    fn choose(&mut self, choice: ContinueChoice) {
        self.choice = choice;
        self.answer = Some(Answer {
            choice,
            after: AfterAnswer::Given,
        });
    }

    /// Waits a tick more with `ticks_left` to wait, or starts the fade-out once there are none.
    fn wait_or_fade_out(&mut self, ticks_left: u32) -> AfterAnswer {
        if let Some(ticks_left) = ticks_left.checked_sub(1) {
            return AfterAnswer::Waiting { ticks_left };
        }
        self.fade = fade_out_from(self.fade, self.fade_out_time);
        let ticks_left = match self.fade {
            Fade::Out { duration, elapsed } => duration.saturating_sub(elapsed),
            Fade::None | Fade::In { .. } => 0,
        };
        AfterAnswer::FadingOut { ticks_left }
    }

    pub fn fade(&self) -> ScreenFade {
        ScreenFade {
            level: self.shown_fade.level(),
            color: Color::BLACK,
        }
    }
}

/// The fade-out of `duration` ticks that starts while the screen shows `fade`. Over a fade-in
/// still under way, it goes on from as dark as the fade-in has left the screen, and so has that
/// much less to run. Follows Ikemen-GO.
fn fade_out_from(fade: Fade, duration: u32) -> Fade {
    let Fade::In {
        duration: fade_in_time,
        elapsed,
    } = fade
    else {
        return Fade::fade_out(duration);
    };
    if fade_in_time == 0 {
        return Fade::fade_out(duration);
    }
    let fade_in_left = u64::from(fade_in_time.saturating_sub(elapsed));
    let covered = u64::from(duration) * fade_in_left / u64::from(fade_in_time);
    Fade::Out {
        duration,
        elapsed: u32::try_from(covered).unwrap_or(duration),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use mugen_input::{ButtonSet, FrameInput};

    use super::*;

    /// No fighter's action to wait for.
    fn no_wait() -> u32 {
        0
    }

    fn press(input: &mut TickInput, side: usize, buttons: &[PlayerButton]) {
        let mut held = [ButtonSet::EMPTY; 2];
        held[side] = buttons.iter().fold(ButtonSet::EMPTY, |set, &button| set.with(button));
        *input = input.next(held, false);
    }

    const MOVED: Option<ContinueScreenEvent> = Some(ContinueScreenEvent::PlaySound(MOVE_SOUND));
    const ANSWERING: Option<ContinueScreenEvent> = Some(ContinueScreenEvent::PlaySound(DONE_SOUND));

    /// Ticks with nothing to wait for until the answer comes, at most the longest wait and the
    /// default fade-out, and gives it with the ticks it took.
    fn answer(state: &mut ContinueScreenState, input: &mut TickInput) -> (ContinueChoice, u32) {
        for ticks in 1..=LONGEST_ANSWER_WAIT + DEFAULT_FADE_OUT_TIME + 2 {
            if let Some(ContinueScreenEvent::Answered(choice)) = state.tick(input, 1, no_wait) {
                return (choice, ticks);
            }
            *input = input.next([ButtonSet::EMPTY; 2], false);
        }
        panic!("no answer");
    }

    #[test]
    fn a_direction_switches_answers_and_only_the_asked_players_buttons_count() {
        let mut input = TickInput::default();
        let mut state = ContinueScreenState::default();
        press(&mut input, 0, &[PlayerButton::Right]);
        state.tick(&input, 1, no_wait);
        press(&mut input, 0, &[PlayerButton::A]);
        state.tick(&input, 1, no_wait);
        assert_eq!(
            (state.choice, state.answer),
            (ContinueChoice::Yes, None),
            "the other player's"
        );
        for (direction, choice) in [
            (PlayerButton::Right, ContinueChoice::No),
            (PlayerButton::Left, ContinueChoice::Yes),
            (PlayerButton::Down, ContinueChoice::No),
            (PlayerButton::Up, ContinueChoice::Yes),
        ] {
            press(&mut input, 1, &[direction]);
            assert_eq!(state.tick(&input, 1, no_wait), MOVED, "with a sound");
            press(&mut input, 1, &[]);
            state.tick(&input, 1, no_wait);
            assert_eq!(state.choice, choice);
        }
    }

    /// The answer is read on the tick of the button, the first. From the next, the wait is
    /// counted down a tick at a time, and the fade-out starts on the first tick with none left:
    /// the second, with no wait. The answer comes once the fade-out has run its length, on the
    /// tick after its last frame.
    #[test]
    fn the_answer_comes_a_tick_after_the_fade_out() {
        for wait in [0, 3] {
            for (moves, expected) in [(0, ContinueChoice::Yes), (1, ContinueChoice::No)] {
                let mut input = TickInput::default();
                let mut state = ContinueScreenState::default();
                fade_in(&mut state, &mut input);
                for _ in 0..moves {
                    press(&mut input, 1, &[PlayerButton::Right]);
                    state.tick(&input, 1, no_wait);
                    press(&mut input, 1, &[]);
                }
                press(&mut input, 1, &[PlayerButton::Start]);
                let fade_out_starts = wait + 2;
                let answer_comes = fade_out_starts + DEFAULT_FADE_OUT_TIME;
                for tick in 1..answer_comes {
                    let sound = if tick == 1 { ANSWERING } else { None };
                    assert_eq!(state.tick(&input, 1, || wait), sound, "tick {tick}");
                    if tick <= fade_out_starts {
                        assert_eq!(state.fade.is_fading_out(), tick == fade_out_starts, "tick {tick}");
                    }
                    input = input.next([ButtonSet::EMPTY; 2], false);
                }
                assert_eq!(
                    state.tick(&input, 1, || wait),
                    Some(ContinueScreenEvent::Answered(expected))
                );
                assert_eq!(state.choice, expected, "the answer shows while the screen fades out");
            }
        }
    }

    #[test]
    fn nothing_is_read_once_answered() {
        let mut input = TickInput::default();
        let mut state = ContinueScreenState::default();
        fade_in(&mut state, &mut input);
        press(&mut input, 1, &[PlayerButton::A]);
        assert_eq!(state.tick(&input, 1, no_wait), ANSWERING);
        let presses = [
            TickInput::default().next([ButtonSet::EMPTY; 2], true),
            TickInput::default().next_frame(FrameInput {
                menu_back_held: true,
                pad_back_held: [true, true],
                ..FrameInput::NONE
            }),
            TickInput::default().next([ButtonSet::EMPTY, ButtonSet::EMPTY.with(PlayerButton::Right)], false),
            TickInput::default().next([ButtonSet::EMPTY, ButtonSet::EMPTY.with(PlayerButton::B)], false),
        ];
        for tick in 2..DEFAULT_FADE_OUT_TIME + 2 {
            let pressed = &presses[tick as usize % presses.len()];
            assert_eq!(state.tick(pressed, 1, no_wait), None, "tick {tick}");
            assert_eq!(state.choice, ContinueChoice::Yes);
        }
        assert_eq!(
            state.tick(&TickInput::default(), 1, no_wait),
            Some(ContinueScreenEvent::Answered(ContinueChoice::Yes))
        );
    }

    #[test]
    fn the_wait_is_measured_once_on_the_tick_after_the_answer_and_capped() {
        let mut input = TickInput::default();
        let mut state = ContinueScreenState::default();
        fade_in(&mut state, &mut input);
        let measured = Cell::new(0);
        let longest_wait = || {
            measured.set(measured.get() + 1);
            LONGEST_ANSWER_WAIT * 4
        };
        press(&mut input, 1, &[PlayerButton::A]);
        assert_eq!(state.tick(&input, 1, longest_wait), ANSWERING);
        assert_eq!(measured.get(), 0, "not on the answer's own tick");
        let mut ticks = 1;
        while state.tick(&TickInput::default(), 1, longest_wait).is_none() {
            ticks += 1;
        }
        assert_eq!(ticks + 1, LONGEST_ANSWER_WAIT + DEFAULT_FADE_OUT_TIME + 2);
        assert_eq!(measured.get(), 1);
    }

    #[test]
    fn a_fade_out_over_a_fade_in_goes_on_from_its_darkness() {
        let fade_in = Fade::In {
            duration: 8,
            elapsed: 2,
        };
        let fade_out = fade_out_from(fade_in, 120);
        assert_eq!(
            fade_out,
            Fade::Out {
                duration: 120,
                elapsed: 90
            },
            "six eighths of the fade-in left: 90 of the fade-out's 120 ticks gone"
        );
        assert_eq!(fade_out.level(), fade_in.level());
        assert_eq!(fade_out_from(Fade::None, 120), Fade::fade_out(120));
        assert_eq!(
            fade_out_from(
                Fade::In {
                    duration: 8,
                    elapsed: 0
                },
                120
            ),
            Fade::Out {
                duration: 120,
                elapsed: 120
            },
            "from fully faded, nothing is left to run"
        );
    }

    #[test]
    fn the_wait_for_an_action_counts_an_element_shown_for_ever_as_a_tick() {
        let still = Animation::single_sprite(mugen_sprites::SpriteId::new(0, 0));
        assert_eq!(ContinueScreenState::answer_wait(&still), FOREVER_ELEMENT_WAIT);
    }

    #[test]
    fn the_wait_for_an_action_adds_its_elements_times() {
        let file = mugen_animations::AnimationFile::from_text(&TextFile::parse(
            "[Begin Action 5300]\n0,0, 0,0, 8\n0,1, 0,0, 0\n0,2, 0,0, 6\n0,3, 0,0, -1\n",
        ));
        let action = file.get(5300).expect("the action");
        assert_eq!(ContinueScreenState::answer_wait(action), 8 + 6 + FOREVER_ELEMENT_WAIT);
    }

    #[test]
    fn esc_is_no() {
        let mut input = TickInput::default().next([ButtonSet::EMPTY; 2], true);
        let mut state = ContinueScreenState::default();
        assert_eq!(state.tick(&input, 0, no_wait), ANSWERING);
        input = input.next([ButtonSet::EMPTY; 2], false);
        assert_eq!(answer(&mut state, &mut input).0, ContinueChoice::No);
    }

    /// The East of `side`'s own pad, as menus read it with the host's back button alone:
    /// it holds none of the player's buttons there.
    fn pad_east(input: &mut TickInput, side: usize, held: bool) {
        let mut pad_back_held = [false; 2];
        pad_back_held[side] = held;
        *input = input.next_frame(FrameInput {
            menu_back_held: held,
            pad_back_held,
            ..FrameInput::NONE
        });
    }

    /// Ticks until the screen has faded in.
    fn fade_in(state: &mut ContinueScreenState, input: &mut TickInput) {
        for _ in 0..DEFAULT_FADE_IN_TIME {
            assert_eq!(state.tick(input, 1, no_wait), None);
            *input = input.next([ButtonSet::EMPTY; 2], false);
        }
        assert!(!state.fade.is_fading());
    }

    #[test]
    fn east_on_the_asked_players_pad_is_no_once_the_screen_has_faded_in() {
        let mut input = TickInput::default();
        let mut state = ContinueScreenState::default();
        fade_in(&mut state, &mut input);
        pad_east(&mut input, 1, true);
        assert_eq!(answer(&mut state, &mut input).0, ContinueChoice::No);
    }

    #[test]
    fn east_on_the_other_persons_pad_answers_nothing() {
        let mut input = TickInput::default();
        let mut state = ContinueScreenState::default();
        fade_in(&mut state, &mut input);
        for _ in 0..3 {
            pad_east(&mut input, 0, true);
            assert_eq!(state.tick(&input, 1, no_wait), None);
            pad_east(&mut input, 0, false);
            assert_eq!(state.tick(&input, 1, no_wait), None);
        }
        assert!(state.answer.is_none() && !state.fade.is_fading());
        // While the other person holds theirs, the one asked still answers with their own.
        pad_east(&mut input, 0, true);
        state.tick(&input, 1, no_wait);
        input = input.next_frame(FrameInput {
            menu_back_held: true,
            pad_back_held: [true, true],
            ..FrameInput::NONE
        });
        assert_eq!(answer(&mut state, &mut input).0, ContinueChoice::No);
    }

    #[test]
    fn east_pressed_while_the_screen_fades_in_answers_nothing_and_esc_still_does() {
        let mut input = TickInput::default();
        let mut state = ContinueScreenState::default();
        // Pressed and let go on every pair of ticks but the fade's last.
        for _ in 0..DEFAULT_FADE_IN_TIME / 2 - 1 {
            pad_east(&mut input, 1, true);
            assert_eq!(state.tick(&input, 1, no_wait), None);
            pad_east(&mut input, 1, false);
            assert_eq!(state.tick(&input, 1, no_wait), None);
        }
        assert!(state.answer.is_none(), "a press left over from the fight");
        assert_eq!(state.choice, ContinueChoice::Yes);
        // Pressed on the fade's last ticks and held through its end, it still isn't a press
        // the screen reads.
        pad_east(&mut input, 1, true);
        assert_eq!(state.tick(&input, 1, no_wait), None);
        pad_east(&mut input, 1, true);
        assert_eq!(state.tick(&input, 1, no_wait), None);
        assert!(state.answer.is_none() && !state.fade.is_fading());
        pad_east(&mut input, 1, false);
        state.tick(&input, 1, no_wait);
        pad_east(&mut input, 1, true);
        assert_eq!(answer(&mut state, &mut input).0, ContinueChoice::No, "pressed again");

        let mut fading_in = ContinueScreenState::default();
        let mut esc = TickInput::default().next([ButtonSet::EMPTY; 2], true);
        fading_in.tick(&esc, 1, no_wait);
        esc = esc.next([ButtonSet::EMPTY; 2], false);
        assert_eq!(answer(&mut fading_in, &mut esc).0, ContinueChoice::No, "Esc as ever");
    }

    #[test]
    fn reads_the_motif_and_knows_when_to_write_its_own() {
        let source = "\
[Continue Screen]
enabled = 1
pos = 640,240
fadein.time = 4
continue.text = \"CONTINUE?\"
continue.font = 1,0,0
yes.text = \"YES\"
yes.font = 2,0,0
";
        let definition = ContinueScreenDefinition::from_text(&TextFile::parse(source), "en");
        assert!(definition.enabled);
        assert_eq!(definition.position, Vec2::new(640.0, 240.0));
        assert_eq!(
            (definition.fade_in_time, definition.fade_out_time),
            (4, DEFAULT_FADE_OUT_TIME)
        );
        assert_eq!(definition.writes_its_own(), [false, false, true, true, true]);
        assert!(!definition.writes_its_own_question());
        assert!(definition.uses_font(1) && definition.uses_font(2) && !definition.uses_font(0));
        let state = ContinueScreenState::new(&definition);
        assert_eq!(state.fade, Fade::fade_in(4));
        let disabled = ContinueScreenDefinition {
            enabled: false,
            ..definition
        };
        assert!(
            (0..mugen_fonts::FONT_COUNT).all(|number| !disabled.uses_font(number)),
            "a disabled screen draws nothing, so needs no font"
        );

        let bare = ContinueScreenDefinition::from_text(&TextFile::parse("[Continue Screen]\n"), "en");
        assert!(bare.enabled, "shown without `enabled`");
        let off = ContinueScreenDefinition::from_text(&TextFile::parse("[Continue Screen]\nenabled = 0\n"), "en");
        assert!(!off.enabled);
        assert!(
            ContinueScreenDefinition::from_text(&TextFile::parse("[Title Info]\n"), "en").enabled,
            "or without the section"
        );
        assert_eq!(bare.position, DEFAULT_POSITION);
        assert_eq!(bare.writes_its_own(), [true; 5]);
        assert!((0..mugen_fonts::FONT_COUNT).all(|number| !bare.uses_font(number)));
    }

    #[test]
    fn the_screen_writes_its_own_for_each_element_the_motif_lacks() {
        let text = |font: i32| ElementDefinition {
            element_type: mugen_elements::ElementType::Text {
                font: mugen_fonts::FontSelection {
                    font,
                    ..Default::default()
                },
                text: String::new(),
            },
            ..ElementDefinition::default()
        };
        let mut definition = ContinueScreenDefinition {
            enabled: true,
            position: DEFAULT_POSITION,
            fade_in_time: DEFAULT_FADE_IN_TIME,
            fade_out_time: DEFAULT_FADE_OUT_TIME,
            question: ElementDefinition::default(),
            yes: text(3),
            yes_active: text(3),
            no: text(-1),
            no_active: text(5),
        };
        assert_eq!(definition.writes_its_own(), [true, false, false, false, false]);
        assert!(definition.writes_its_own_question());
        assert!(definition.uses_font(3) && definition.uses_font(5));
        assert!((0..mugen_fonts::FONT_COUNT).all(|number| number == 3 || number == 5 || !definition.uses_font(number)));
        definition.enabled = false;
        assert!(
            !definition.uses_font(3) && !definition.uses_font(5),
            "disabled, it draws nothing"
        );
        definition.enabled = true;
        definition.question = text(3);
        definition.no = ElementDefinition::default();
        assert_eq!(
            definition.writes_its_own(),
            [false, false, false, true, false],
            "only the No not chosen is the screen's"
        );
        assert!(!definition.writes_its_own_question());
    }
}
