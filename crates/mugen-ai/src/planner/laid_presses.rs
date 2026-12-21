//! What a candidate's buttons are, tick by tick, as its player's hands would hold them from the
//! tick of the decision on, and whether they would finish the commands of a move whose attack
//! rests after what the hands held lately ([`Rested::finished_by`]).
//!
//! The ticks laid are the soonest the hands could hold them: letting go of what they hold first
//! where a press has to be a press, as long as what was held before asks, then the move's
//! frames, then letting go once its last is in. A preparation that takes its player off the
//! ground or steers it there is laid as its first tick only: what is pressed after it goes in
//! no sooner than laid, and a command read over the ticks before a press reads fewer of them
//! the later the press. A string's follow-up is laid where its plan puts it, after the move
//! before.
//!
//! [`Rested::finished_by`]: crate::Rested::finished_by

use mugen_characters::{MoveProfile, Stance};
use mugen_commands::HeldBefore;
use mugen_expressions::StateType;
use mugen_input::{ButtonSet, PlayerButton};

use super::press_markers::Course;
use super::Planner;
use crate::execution::MOST_PREPARING_TICKS;
use crate::recent_starts::{Finished, LaidButtons};
use crate::{Execution, Preparation};

const DIRECTIONS: [PlayerButton; 4] = [
    PlayerButton::Up,
    PlayerButton::Down,
    PlayerButton::Left,
    PlayerButton::Right,
];

/// The soonest tick of a move's state after its last press that the next move of a string
/// begins on, counted from that press: its state is seen entered on the tick after, and what
/// follows is due from the tick after that.
const SOONEST_FOLLOW_UP: u16 = 2;

impl Planner<'_> {
    /// What the hands hold while getting ready for `profile` prepared as `preparation`, and
    /// what they hold in its stance until its buttons can begin: laid in `laid`. The buttons
    /// of a slip of the motion at `slip_of` are led in to as its last press by itself asks.
    fn lay_preparation(
        &self,
        laid: &mut LaidButtons,
        profile: &MoveProfile,
        preparation: Preparation,
        slip_of: Option<u16>,
    ) {
        let toward = if self.situation.facing_opponent {
            PlayerButton::Right
        } else {
            PlayerButton::Left
        };
        let up = ButtonSet::EMPTY.with(PlayerButton::Up);
        match preparation {
            Preparation::Cancel | Preparation::FromMode => {}
            Preparation::JumpIn => laid.hold(up.with(toward), 1),
            Preparation::TakeOff => laid.hold(up, 1),
            Preparation::SteerTo { .. } => laid.hold(ButtonSet::EMPTY.with(toward), 1),
            Preparation::None | Preparation::Crouch => {
                let crouches = profile.stance == Stance::Crouching;
                let stance = if crouches {
                    ButtonSet::EMPTY.with(PlayerButton::Down)
                } else {
                    ButtonSet::EMPTY
                };
                let held = self.rested.held_now();
                let directions = held.only(&DIRECTIONS);
                let ticks = if held == stance {
                    0
                } else if directions != held {
                    // A press has to be a press: buttons held are let go of first.
                    1
                } else if crouches {
                    0
                } else {
                    let held_before = HeldBefore::of(directions);
                    let lead_in = slip_of
                        .and_then(|index| self.mine.last_press_alone_lead_in(index, held_before))
                        .unwrap_or_else(|| {
                            held_before.map_or_else(
                                || profile.most_careful_lead_in(),
                                |before| profile.lead_in_after(before),
                            )
                        });
                    if lead_in.straight_on {
                        0
                    } else {
                        lead_in.quiet_ticks as u16
                    }
                };
                laid.hold(stance, ticks);
            }
        }
    }

    /// The buttons of `profile` set about now as `preparation`, laid tick by tick: what the
    /// preparation holds, its frames, and nothing held once they are in.
    pub(crate) fn laid_for(&self, profile: &MoveProfile, preparation: Preparation) -> LaidButtons {
        let mut laid = LaidButtons::NONE;
        self.lay_preparation(&mut laid, profile, preparation, None);
        laid.press(self.mine.frames_of(profile));
        laid.hold(ButtonSet::EMPTY, 1);
        laid
    }

    /// Whether the move at `index`, `profile`, set about now as `preparation`, is left out for
    /// what rests: its buttons would make the commands of a move whose attack rests true after
    /// what its hands held lately, or it can't be told; or a press of it leaves a marker of its
    /// own that a resting move's entry reads at a tick that entry can pass
    /// ([`press_marker_refuses`](Self::press_marker_refuses)). Its buttons and where they go in
    /// are laid once for both.
    pub(crate) fn rest_refuses(&self, index: u16, profile: &MoveProfile, preparation: Preparation) -> bool {
        if !self.rested.note().is_anything() {
            return false;
        }
        let laid = self.laid_for(profile, preparation);
        let course = self.course_now(profile, preparation, &laid);
        self.laid_finishes_a_resting_command(index, profile, &laid, &course)
            || self.markers_refuse(index, &course, &laid)
    }

    /// Whether `laid`, the buttons of the move at `index`, `profile`, going through `course`,
    /// would make the commands of a move whose attack rests true after what its hands held
    /// lately, or it can't be told.
    fn laid_finishes_a_resting_command(
        &self,
        index: u16,
        profile: &MoveProfile,
        laid: &LaidButtons,
        course: &Course,
    ) -> bool {
        let in_the_air = profile.stance == Stance::Air;
        // What its buttons make by themselves is asked of the double motion's tail as well.
        let tail = |other: u16, first: u32, last: u32| self.tail_refuses(other, course, first, last);
        self.rested
            .finished_by_with_tail(self.mine, index, in_the_air, laid, 0, Some(&tail))
            != Finished::Nothing
    }

    /// The same for the buttons a slip of the motion of `profile`, the move at `index`, presses
    /// for `taken`, the move it is taken for, as the hands lay them
    /// ([`Execution::start_fumbling`]): led in to as its last press by itself asks, the stance
    /// it is made in through its frames before the last, or down where that frame holds down
    /// from the ground, then the last, and letting go. Crouching on the way, the last frame
    /// waits for the crouch, down held, for as many ticks as that may take: every wait is read.
    /// What those buttons make by themselves after the press, as letting go of down held long
    /// does, is judged on every tick it is true, the move taken for under way
    /// ([`slip_tail_refuses`](Self::slip_tail_refuses)).
    ///
    /// [`Execution::start_fumbling`]: crate::Execution::start_fumbling
    pub(crate) fn slip_finishes_a_resting_command(
        &self,
        index: u16,
        profile: &MoveProfile,
        taken: &MoveProfile,
        preparation: Preparation,
    ) -> bool {
        if !self.rested.note().is_anything() {
            return false;
        }
        let frames = self.mine.frames_of(profile);
        let Some((last, before)) = frames.split_last() else {
            return false;
        };
        let crouching_on_the_way = preparation == Preparation::None && Execution::last_frame_crouches(profile, frames);
        let crouches = (profile.stance == Stance::Crouching || crouching_on_the_way) && !preparation.is_from_a_mode();
        let stance = if crouches {
            ButtonSet::EMPTY.with(PlayerButton::Down)
        } else {
            ButtonSet::EMPTY
        };
        let mut laid = LaidButtons::NONE;
        self.lay_preparation(&mut laid, profile, preparation, Some(index));
        let before_ticks: u16 = before.iter().map(|frame| frame.ticks.max(1)).sum();
        laid.hold(stance, before_ticks);
        // The ticks the last frame may wait for the crouch, each a laying of its own.
        let longest_wait = if crouching_on_the_way {
            Execution::crouch_patience(self.mine) as u16 - 1
        } else {
            0
        };
        let last_ticks = last.ticks.max(1);
        let in_the_air = profile.stance == Stance::Air;
        (0..=longest_wait).any(|wait| {
            let mut waited = laid;
            waited.hold(stance, wait);
            let last_press = waited.ticks();
            waited.hold(last.held, last_ticks);
            waited.hold(ButtonSet::EMPTY, 1);
            let course = self.course_pressed_on(taken, preparation, last_press);
            let tail = |other: u16, first: u32, last: u32| self.slip_tail_refuses(other, &course, first, last);
            self.rested
                .finished_by_with_tail(self.mine, index, in_the_air, &waited, 0, Some(&tail))
                != Finished::Nothing
        })
    }

    /// Whether down held from the ground through the motion of `profile`, the move at `index`,
    /// as hands that slip on it set about free hold it where its last frame holds down
    /// ([`Execution::start_fumbling`]), and through every tick its last frame may wait for the
    /// crouch, would make the commands of a move whose attack rests true after what its hands
    /// held lately, where the hold may keep or put its player in a state that move can be
    /// entered from (`hold_refuses`): by an entry on down held alone, say, which nothing
    /// pressed is needed for. The
    /// ticks of the press are left to the checks of the press; every tick of the hold before it
    /// is read here, the hold laid on to the end of the longest wait.
    ///
    /// [`Execution::start_fumbling`]: crate::Execution::start_fumbling
    pub(crate) fn slip_hold_finishes_a_resting_command(
        &self,
        index: u16,
        profile: &MoveProfile,
        preparation: Preparation,
    ) -> bool {
        if !self.rested.note().is_anything() {
            return false;
        }
        let frames = self.mine.frames_of(profile);
        let Some((_, before)) = frames.split_last() else {
            return false;
        };
        if preparation != Preparation::None || !Execution::last_frame_crouches(profile, frames) {
            return false;
        }
        let mut laid = LaidButtons::NONE;
        self.lay_preparation(&mut laid, profile, preparation, Some(index));
        let before_ticks: u16 = before.iter().map(|frame| frame.ticks.max(1)).sum();
        let longest_wait = Execution::crouch_patience(self.mine) as u16 - 1;
        laid.hold(ButtonSet::EMPTY.with(PlayerButton::Down), before_ticks + longest_wait);
        // Down is held while the hands wait for control as well, for as long as they wait.
        let waits_for_control = if self.situation.me.control {
            0
        } else {
            MOST_PREPARING_TICKS as u32
        };
        let held_for = laid.ticks() + waits_for_control;
        let tail = |other: u16, _first: u32, _last: u32| self.hold_refuses(other, held_for);
        // Held from the air, it is held there until its player lands, and on the ground after.
        let from_the_air = self.situation.me.body.state_type == StateType::Air;
        [false, true]
            .into_iter()
            .filter(|in_the_air| !in_the_air || from_the_air)
            .any(|in_the_air| {
                self.rested
                    .finished_by_with_tail(self.mine, index, in_the_air, &laid, 0, Some(&tail))
                    != Finished::Nothing
            })
    }

    /// Whether the move at `index`, `next`, following as a string what `laid` holds up to the
    /// last press of the move before, its buttons beginning on the tick `begins_at` of that
    /// move's state, would make the commands of a move whose attack rests true after what its
    /// hands held lately and the string before it, or it can't be told. `laid` is then that
    /// string with this move's buttons too, for whatever follows it.
    pub(crate) fn follow_up_finishes_a_resting_command(
        &self,
        laid: &mut LaidButtons,
        index: u16,
        next: &MoveProfile,
        begins_at: u8,
    ) -> bool {
        let gap = (begins_at as u16).max(SOONEST_FOLLOW_UP) - 1;
        laid.hold(ButtonSet::EMPTY, gap);
        let from = laid.ticks();
        laid.press(self.mine.frames_of(next));
        if !self.rested.note().is_anything() {
            return false;
        }
        let mut with_release = *laid;
        with_release.hold(ButtonSet::EMPTY, 1);
        let in_the_air = next.stance == Stance::Air;
        self.rested
            .finished_by(self.mine, index, in_the_air, &with_release, from)
            != Finished::Nothing
    }

    /// What `profile` set about now as `preparation` holds up to its last press: what a string
    /// beginning with it lays its follow-ups after.
    pub(crate) fn laid_to_the_press(&self, profile: &MoveProfile, preparation: Preparation) -> LaidButtons {
        let mut laid = LaidButtons::NONE;
        self.lay_preparation(&mut laid, profile, preparation, None);
        laid.press(self.mine.frames_of(profile));
        laid
    }
}
