//! [`Execution`]: a plan carried out with buttons, a tick at a time.
//!
//! A move is entered the way a person enters it: get into the stance it is made from, let go
//! for as long as what was held before asks, press its buttons frame by frame, and then look
//! whether the character went into the move's state. Nothing here sets a state or a command;
//! when the buttons don't lead anywhere, that is found out and reported, and the computer
//! learns the move doesn't come out from there.
//!
//! A move that others follow by plan is followed on schedule ([`FollowUps`](crate::FollowUps)):
//! while it runs, the buttons of the next begin on the tick the plan set, counted from when
//! its state began, whatever the move has done by then. Nothing here asks whether it touched.
//! When the buttons lead to the next move's state, that one runs and is followed in its turn;
//! when they don't, the move under way goes on and the rest of the string is dropped. So it is
//! when the next is made in the air and its player has landed by then, or will have before its
//! buttons are all in: they would make what they make on the ground. And a move made in the
//! air whose player lands while its buttons go in is given up before its next button.
//!
//! In a mode that held directions steer its player in, getting near is holding them: toward
//! the opponent, and up or down to the height a move is made from. A move made from a mode is
//! over when its player rests in the mode again, which may give no control.
//!
//! A move its contact cut short may be over to the fight before its player could know it
//! touched: its player then outlasts it ([`Execution::outlast`]), and goes on as it would in
//! the move, pressing the rest of its string on schedule and nothing else, until whoever
//! carries the plan out says it is over.
//!
//! Hands that get a motion wrong ([`Execution::start_fumbling`]) lose its directions. When
//! what they do is taken for a move, the ticks of its frames before the last pass with
//! nothing held but the stance it is made in, or down where its last frame holds down from
//! the ground, which crouches its player on the way, and its last frame's buttons go in
//! alone, on the tick the whole motion would have ended, or once its player crouches; a player
//! not crouched by the time crouching was measured to take never has them pressed. They are
//! led in to as that press asks, so that it reads as it does after nothing held. Otherwise no
//! button of it goes in: its last frame's directions are held through the whole motion, as
//! the plain action they are, and for as long as a plain action is held, if that is longer.
//!
//! A pause that freezes the fight holds its player's body, and what is pressed then goes
//! nowhere. While its player is seen held, nothing here is stepped: no motion is begun, and
//! what was held stays held. Once the freeze is seen over, what was still to come out is given
//! up ([`Execution::give_up_what_is_pending`]): the directions of a motion may have expired
//! meanwhile, and what comes next is decided again. And buttons of a motion that went in on a
//! tick a freeze held its player are marked ([`Execution::pressed_into_a_freeze`]): whatever
//! they led to says nothing of whether they lead to the move.

use mugen_characters::{MoveCatalog, MoveProfile, MoveWay, Stance};
use mugen_commands::HeldBefore;
use mugen_expressions::{MoveType, StateType};
use mugen_input::{ButtonSet, PlayerButton};

use crate::action::STEER_CLEARANCE;
use crate::planner::CROUCH_TICKS;
use crate::situation::fall_of;
use crate::{Action, OwnSight, Plan, Preparation, SeenJump, Situation, WayVerdicts};

/// What the hands go by of a tick: its own player as it sees it, the mode it takes it to be in,
/// and where the enemy is taken to be, as its [`Situation`] has them. A tick that decides
/// nothing has them without the rest of a situation.
#[derive(Clone, Copy)]
pub(crate) struct Footing<'a> {
    pub me: &'a OwnSight,
    /// The mode its player is in ([`OwnSight::mode`]), or none for a player that goes by none.
    pub mode: Option<u8>,
    pub facing_opponent: bool,
    pub gap: i32,
    pub their_bottom_up: i32,
}

impl<'a> Footing<'a> {
    /// The footing `situation` has.
    pub(crate) fn of(situation: &'a Situation) -> Self {
        Self {
            me: &situation.me,
            mode: situation.me.mode,
            facing_opponent: situation.facing_opponent,
            gap: situation.gap,
            their_bottom_up: situation.their_bottom_up,
        }
    }
}

#[cfg(test)]
mod entered_tests;
#[cfg(test)]
mod landing_tests;
#[cfg(test)]
mod stance_tests;
#[cfg(test)]
mod verdict_tests;

/// How many ticks after its buttons a move's state is looked for, when it is made from standing
/// free, and when it follows a move that touched, whose pause holds the change back.
const LOOK_FOR_STATE_TICKS: u8 = 4;
const LOOK_FOR_CANCEL_TICKS: u8 = 20;
/// How many ticks a preparation can take before the move is given up.
pub(crate) const MOST_PREPARING_TICKS: u8 = 60;
/// How long a move is waited on to give control back.
const MOST_RUNNING_TICKS: u8 = 180;
/// How many ticks up is held to leave the ground.
pub(crate) const JUMP_HOLD_TICKS: u8 = 6;
/// Steering to a height, this many game units above or below it is there: nearer than a
/// tick of flying takes most players.
const STEER_TOLERANCE: i32 = 6;

/// What [`Execution::fumbled`] holds while no motion is being got wrong.
const NOTHING_FUMBLED: u16 = 0;

const FORWARD: PlayerButton = PlayerButton::Right;
const BACK: PlayerButton = PlayerButton::Left;
const DIRECTIONS: [PlayerButton; 4] = [
    PlayerButton::Up,
    PlayerButton::Down,
    PlayerButton::Left,
    PlayerButton::Right,
];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Phase {
    /// Nothing is being done.
    #[default]
    Idle,
    /// A plain action's buttons are held.
    Holding { ticks_left: u8 },
    /// Getting where and how the move is made from.
    Preparing { ticks_left: u8, left_the_ground: bool },
    /// No button held, until the move's buttons can follow what was held before.
    LettingGo,
    /// Holding the move's buttons, frame by frame.
    Entering { frame: u8, ticks_left: u8 },
    /// Looking whether the move's state was entered, for `ticks` so far.
    LookingForState { ticks: u8, ticks_left: u8 },
    /// The move runs.
    Running { ticks_left: u8 },
    /// The move is over, sooner than it would have been had it touched nothing, and its
    /// player goes on as if it still ran: the rest of its string begins on schedule, and
    /// nothing else is pressed.
    Outlasting,
}

/// What a tick of carrying a plan out came to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Progress {
    /// Still at it.
    Busy,
    /// A plain action was held for as long as it was meant to, or a move gave control back.
    Done,
    /// The move's state was entered on this tick.
    Entered,
    /// The move's buttons were pressed and its state wasn't entered, or its player was hit
    /// through the buttons before its last, which then made it by no way and stayed out.
    NotEntered,
    /// The buttons of the next move of its string began on this tick, as planned.
    Following,
    /// The buttons of a move of its string were pressed and its state wasn't entered, and
    /// the move before it goes on: the rest of the string is dropped.
    NotFollowed,
    /// The move was given up before its buttons were pressed.
    GivenUp,
}

/// What the verdicts of the tick a move's buttons go in on say of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AtTheButton {
    /// A way of the move may be pressed: they go in.
    Pressed,
    /// No way of it can be made from where its player is, whatever its conditions say.
    NoWayFromHere,
    /// A way of it can be made from there, and its conditions let none be pressed.
    Withheld,
}

/// A plan being carried out.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Execution {
    plan: Plan,
    phase: Phase,
    /// What was held on the last tick.
    held_last: ButtonSet,
    /// The directions last held, and for how many ticks none has been held since.
    directions_before: ButtonSet,
    quiet_ticks: u8,
    /// How many moves of the plan's string have had their buttons begun.
    followed: u8,
    /// For how many ticks the state of the move that runs has lasted, counted from what its
    /// state said when it was seen entered, the ticks a hit holds it for among them: what a
    /// string's next buttons are timed by.
    move_ticks: u8,
    /// The move whose motion the hands are getting wrong, by one more than its place in the
    /// catalog, so that 0 is none: its frames are what is pressed, as hands that slip press
    /// them, and the plan is what its last frame's buttons are taken for. Two bytes, where a
    /// whole option would take four of what every computer player keeps.
    fumbled: u16,
    /// For how many more ticks the directions of a fumbled motion that presses no button are
    /// held, at the least: a plain action is held as long, and the slip is taken for one.
    hold_left: u8,
    /// Buttons of the motion under way went in on a tick a freeze held its player.
    pressed_while_held: bool,
    /// What its player's state did since the last buttons of the move under way went in.
    since_the_press: SinceThePress,
    /// The press clock of a jump-in being prepared: 1 on the first tick its player
    /// is seen in the air, one more each tick after.
    air_ticks: u8,
}

/// What its player's state did since the last buttons of a move went in: a state it is still in
/// was entered before them, and it came there from wherever it was then, so neither is what
/// those buttons led to.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum SinceThePress {
    /// It is in the state it was seen in as they went in.
    #[default]
    Stayed,
    /// It has been seen in a new state since.
    Changed,
    /// It was in the move's own state as they went in: what it is seen to leave is the move
    /// before.
    PressedInTheMovesState,
}

impl Execution {
    /// Starts on `plan`. A plain action is held for `hold_ticks`.
    pub fn start(&mut self, plan: Plan, hold_ticks: u8) {
        self.plan = plan;
        self.air_ticks = 0;
        self.followed = 0;
        self.move_ticks = 0;
        self.fumbled = NOTHING_FUMBLED;
        self.hold_left = 0;
        self.pressed_while_held = false;
        self.phase = match (plan.action, plan.preparation) {
            (Action::Move(_), Preparation::Cancel) => Phase::Entering {
                frame: 0,
                ticks_left: 0,
            },
            (Action::Move(_), _) => Phase::Preparing {
                ticks_left: MOST_PREPARING_TICKS,
                left_the_ground: false,
            },
            (Action::JumpForward | Action::JumpBack | Action::JumpUp, _) => Phase::Holding {
                ticks_left: JUMP_HOLD_TICKS,
            },
            _ => Phase::Holding {
                ticks_left: hold_ticks.max(1),
            },
        };
    }

    /// Starts on the motion of the move at `meant`, prepared as `preparation` says, with hands
    /// that get it wrong, and `taken_as` for what that comes to. Taken for a move, the ticks
    /// of the motion's frames before the last pass with nothing held but the stance it is
    /// made in, the last frame goes in whole on the tick the motion would have ended, and the
    /// move's state is then looked for as any move's is. Set about free, a last frame that
    /// holds down from the ground has down held all through the motion, the stance it leads
    /// to, and goes in once its player crouches with control, waiting no longer than its
    /// character was measured to take to crouch: not crouched by then, its button is left out
    /// as below, and what is under way is waiting. Taken for a plain action, or for
    /// nothing, no button of it goes in: the last frame's directions are held, with the
    /// stance, for the whole motion's ticks, or for `hold_ticks` from now if that is longer,
    /// as a plain action is held, and it is over with them.
    pub fn start_fumbling(&mut self, meant: u16, preparation: Preparation, taken_as: Plan, hold_ticks: u8) {
        self.plan = Plan {
            preparation,
            ..taken_as
        };
        self.air_ticks = 0;
        self.followed = 0;
        self.move_ticks = 0;
        self.fumbled = meant + 1;
        self.hold_left = hold_ticks;
        self.pressed_while_held = false;
        self.phase = match preparation {
            Preparation::Cancel => Phase::Entering {
                frame: 0,
                ticks_left: 0,
            },
            _ => Phase::Preparing {
                ticks_left: MOST_PREPARING_TICKS,
                left_the_ground: false,
            },
        };
    }

    /// The move whose motion the hands are getting wrong, when they are.
    fn fumbled(&self) -> Option<u16> {
        self.fumbled.checked_sub(1)
    }

    /// Stops whatever is being done.
    pub fn stop(&mut self) {
        self.plan = Plan::default();
        self.air_ticks = 0;
        self.phase = Phase::Idle;
        self.followed = 0;
        self.move_ticks = 0;
        self.fumbled = NOTHING_FUMBLED;
        self.hold_left = 0;
        self.pressed_while_held = false;
    }

    /// A freeze held its player on the last tick, as the fight had it: when buttons of the
    /// motion under way went in then, its frames or what is held as its state is looked for,
    /// that is marked. Nothing else changes.
    pub fn held_by_a_freeze(&mut self) {
        if matches!(self.phase, Phase::Entering { .. } | Phase::LookingForState { .. }) {
            self.pressed_while_held = true;
        }
    }

    /// Its player is seen in a new state: one that the last buttons of the move under way may
    /// have led to, when they are in and the move's state is looked for.
    pub fn seen_in_a_new_state(&mut self) {
        if matches!(self.phase, Phase::LookingForState { .. }) && self.since_the_press == SinceThePress::Stayed {
            self.since_the_press = SinceThePress::Changed;
        }
    }

    /// Whether buttons of the motion under way, or of the last one carried out, went in on a
    /// tick a freeze held its player: whatever they led to, or didn't, says nothing of whether
    /// they lead to the move. It is so until another motion begins.
    pub fn pressed_into_a_freeze(&self) -> bool {
        self.pressed_while_held
    }

    /// A freeze that held its player is seen over: what was still to come out is given up, and
    /// said. Its buttons may have gone nowhere, the directions of its motion may have expired
    /// meanwhile, and what was seen when it was chosen is older by the freeze: what comes next
    /// is decided again, from the start of a motion, and nothing is pressed again by itself. A
    /// move whose state was entered goes on, as the fight carries it: a move of its string
    /// whose buttons were going in is dropped, with the rest of the string, and the move
    /// before it goes on. A plain action held, or a move being prepared, is given up whole.
    pub fn give_up_what_is_pending(&mut self) -> bool {
        match self.phase {
            Phase::Idle | Phase::Running { .. } | Phase::Outlasting => false,
            _ if self.follows_its_string() => {
                self.plan.string.cut_to(self.followed as usize);
                self.phase = Phase::Running {
                    ticks_left: MOST_RUNNING_TICKS,
                };
                true
            }
            _ => {
                let marked = self.pressed_while_held;
                self.stop();
                // What was pressed into the freeze stays marked until something else begins.
                self.pressed_while_held = marked;
                true
            }
        }
    }

    /// What was held on the last tick, which a freeze that holds its player leaves held.
    pub fn held_last(&self) -> ButtonSet {
        self.held_last
    }

    /// Whether the move it is at is one of its plan's string, after the first.
    pub fn follows_its_string(&self) -> bool {
        self.followed > 0
    }

    /// Takes in what the player holds on this tick, once everything had its say: what a
    /// move's buttons will have to follow.
    pub fn held(&mut self, held: ButtonSet) {
        let directions = held.only(&DIRECTIONS);
        if directions.is_empty() {
            self.quiet_ticks = self.quiet_ticks.saturating_add(1);
        } else {
            self.directions_before = directions;
            self.quiet_ticks = 0;
        }
        self.held_last = held;
    }

    /// Whether `profile`'s buttons can start on this tick, after what was held before: a press
    /// has to be a press, and a direction held a moment ago can't be let read as part of
    /// something else, as forward twice reads as a run. Hands that get the motion of the move at
    /// `index` wrong and press its last frame by itself (`alone`) lead in to that press, which
    /// is what is to read as it does after nothing held.
    fn can_start(&self, index: u16, profile: &MoveProfile, crouches: bool, alone: bool, mine: &MoveCatalog) -> bool {
        let buttons_are_up = self.held_last.only(&DIRECTIONS) == self.held_last;
        if !buttons_are_up {
            return false;
        }
        // Down stays held into a crouching move, which is how it is made.
        if crouches || self.directions_before.is_empty() {
            return true;
        }
        let held = HeldBefore::of(self.directions_before);
        let lead_in = alone
            .then(|| mine.last_press_alone_lead_in(index, held))
            .flatten()
            .unwrap_or_else(|| match held {
                Some(held) => profile.lead_in_after(held),
                None => profile.most_careful_lead_in(),
            });
        if self.quiet_ticks == 0 {
            lead_in.straight_on
        } else {
            self.quiet_ticks >= lead_in.quiet_ticks
        }
    }

    /// Whether `profile`, a move made standing, has to wait for its player, crouching, to stand
    /// up: none of its ways can be made from where the player is (its state type, its state
    /// and its control).
    fn waits_to_stand(profile: &MoveProfile, situation: &Footing, mine: &MoveCatalog) -> bool {
        let me = situation.me;
        let body = &me.body;
        let made_from_here = |way: &MoveWay| {
            way.state_types.contains(body.state_type)
                && mine.way_allows_state(way, body.state)
                && way.control.is_none_or(|control| control == me.control)
        };
        profile.stance == Stance::Standing
            && body.state_type == StateType::Crouching
            && !mine.ways_of(profile).iter().any(made_from_here)
    }

    /// Whether the last frame of `frames`, the buttons of `profile`, holds down from the ground,
    /// where `profile` isn't made crouching: pressed by itself, it crouches its player first,
    /// and makes what its buttons make crouching. Up held with it starts a jump instead.
    pub(crate) fn last_frame_crouches(profile: &MoveProfile, frames: &[mugen_commands::RecipeFrame]) -> bool {
        let last = frames.last().map_or(ButtonSet::EMPTY, |frame| frame.held);
        let on_the_ground = !matches!(profile.stance, Stance::Air | Stance::Crouching);
        on_the_ground && last.contains(PlayerButton::Down) && !last.contains(PlayerButton::Up)
    }

    /// For how many ticks at most the last frame of a motion fumbled on the way to a crouch
    /// waits for its player to crouch: as many as its character was measured to take from
    /// standing to crouching with control, or what a decision takes them to be where nothing
    /// measured it.
    pub(crate) fn crouch_patience(mine: &MoveCatalog) -> u8 {
        let ticks = mine.mobility().crouch_ticks.unwrap_or(CROUCH_TICKS);
        ticks.clamp(1, u8::MAX as i32) as u8
    }

    /// Whether `profile`, a move made in the air, can't come out before its player, in the air
    /// as `situation` shows it, is on the floor: falling from where it is as its character's
    /// jumps were measured to fall, it lands before its buttons' frames are all in, and they
    /// would make what they make on the ground. Not in a mode, which may hold its player up.
    fn lands_before_its_buttons(profile: &MoveProfile, situation: &Footing, mine: &MoveCatalog) -> bool {
        let body = &situation.me.body;
        if profile.stance != Stance::Air || body.state_type != StateType::Air || situation.mode.is_some() {
            return false;
        }
        SeenJump::seen(-body.spot.y, -(body.motion.y as i32), fall_of(mine), 0, 0)
            .is_some_and(|fall| fall.lands_in() <= profile.ticks_to_enter as i32)
    }

    /// Whether `profile`, a move made in the air, can no longer come out because its player,
    /// out of a mode, is back on the ground, in a state none of its ways is made from: its
    /// buttons would make what they make there, the plain attack of the ground on them.
    fn landed_before_its_buttons(profile: &MoveProfile, situation: &Footing, mine: &MoveCatalog) -> bool {
        let body = &situation.me.body;
        let made_there = |way: &MoveWay| way.state_types.contains(body.state_type);
        profile.stance == Stance::Air
            && body.state_type != StateType::Air
            && situation.mode.is_none()
            && !mine.ways_of(profile).iter().any(made_there)
    }

    pub fn plan(&self) -> Plan {
        self.plan
    }

    pub fn is_idle(&self) -> bool {
        self.phase == Phase::Idle
    }

    /// Whether the buttons of the move under way have begun to go in: what the
    /// jump-in rehearsal reads its press tick from.
    pub fn is_pressing(&self) -> bool {
        matches!(
            self.phase,
            Phase::Entering { .. } | Phase::LookingForState { .. } | Phase::Running { .. }
        )
    }

    /// Whether a plain action's buttons are being held: as a plain action is, or as the
    /// directions of a fumbled motion are, which is what that motion is taken for.
    pub fn is_holding(&self) -> bool {
        let holding_directions =
            self.fumbled().is_some() && !self.plan.action.is_move() && matches!(self.phase, Phase::Entering { .. });
        matches!(self.phase, Phase::Holding { .. }) || holding_directions
    }

    /// Whether a move was entered and runs.
    pub fn is_running(&self) -> bool {
        matches!(self.phase, Phase::Running { .. })
    }

    /// Whether a move that is over is being outlasted.
    pub fn is_outlasting(&self) -> bool {
        self.phase == Phase::Outlasting
    }

    /// Goes on with the move that was under way as if it still ran, although it is over:
    /// its string, as far as it still stands, begins on schedule. Only a move can be
    /// outlasted; anything else is left as it is.
    pub fn outlast(&mut self) {
        if matches!(self.plan.action, Action::Move(_)) {
            self.phase = Phase::Outlasting;
        }
    }

    /// The move outlasted is over at last: nothing is being done.
    pub fn stop_outlasting(&mut self) {
        if self.is_outlasting() {
            self.phase = Phase::Idle;
        }
    }

    /// Whether buttons of a motion are being pressed, which nothing should cut short.
    pub fn is_entering(&self) -> bool {
        matches!(self.phase, Phase::LettingGo | Phase::Entering { .. })
    }

    /// What to hold to get to `height` above the floor, in a mode that directions steer the
    /// player in: up or down, or neither once it is there.
    fn toward_height(situation: &Footing, height: i32) -> ButtonSet {
        let mine = -situation.me.body.spot.y;
        if mine < height - STEER_TOLERANCE {
            ButtonSet::EMPTY.with(PlayerButton::Up)
        } else if mine > height + STEER_TOLERANCE {
            ButtonSet::EMPTY.with(PlayerButton::Down)
        } else {
            ButtonSet::EMPTY
        }
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.plan.action.order());
        self.plan.preparation.fold(&mut fold);
        fold(match self.phase {
            Phase::Idle => 0,
            Phase::Holding { ticks_left } => 1 << 8 | ticks_left as u32,
            Phase::Preparing {
                ticks_left,
                left_the_ground,
            } => 2 << 16 | (left_the_ground as u32) << 8 | ticks_left as u32,
            Phase::LettingGo => 3 << 8,
            Phase::Entering { frame, ticks_left } => 4 << 16 | (frame as u32) << 8 | ticks_left as u32,
            Phase::LookingForState { ticks, ticks_left } => 5 << 16 | (ticks as u32) << 8 | ticks_left as u32,
            Phase::Running { ticks_left } => 6 << 8 | ticks_left as u32,
            Phase::Outlasting => 7 << 8,
        });
        fold((self.held_last.bits() as u32) << 16 | self.directions_before.bits() as u32);
        fold((self.followed as u32) << 16 | (self.move_ticks as u32) << 8 | self.quiet_ticks as u32);
        fold(self.fumbled as u32 | (self.hold_left as u32) << 16 | (self.pressed_while_held as u32) << 24);
        fold(self.since_the_press as u32);
        self.plan.string.fold(&mut fold);
        // Folded only for a timed press, which only the jump-in rehearsal asks
        // for, so that nothing changes without one.
        if self.plan.press_at > 0 {
            fold(self.plan.press_at as u32 | (self.air_ticks as u32) << 8);
        }
    }

    /// One tick on: what to hold, with forward and back as the player faces, and how far the
    /// plan got. A move's first buttons, set about now or after a preparation, and a string's
    /// next move, go in only while `verdicts`, those of this tick, still let one of its ways be
    /// pressed: a press is judged when it is made, not only when it was planned. Hands that
    /// press for a rehearsal, where people play, have none to ask.
    pub fn step(
        &mut self,
        situation: &Situation,
        mine: &MoveCatalog,
        verdicts: Option<&WayVerdicts>,
    ) -> (ButtonSet, Progress) {
        self.step_on(&Footing::of(situation), mine, verdicts)
    }

    /// The same as [`step`](Self::step) on what a tick shows of the footing alone.
    pub(crate) fn step_on(
        &mut self,
        situation: &Footing,
        mine: &MoveCatalog,
        verdicts: Option<&WayVerdicts>,
    ) -> (ButtonSet, Progress) {
        let toward = if situation.facing_opponent { FORWARD } else { BACK };
        if let Some(meant) = self.fumbled() {
            self.hold_left = self.hold_left.saturating_sub(1);
            return self.step_move(meant, situation, mine, verdicts, toward);
        }
        match self.plan.action {
            Action::Move(index) => self.step_move(index, situation, mine, verdicts, toward),
            action => {
                let Phase::Holding { ticks_left } = self.phase else {
                    return (ButtonSet::EMPTY, Progress::Done);
                };
                let in_the_air = situation.me.body.state_type == StateType::Air;
                let jumping = matches!(action, Action::JumpForward | Action::JumpBack | Action::JumpUp);
                if ticks_left == 0 || (jumping && in_the_air) {
                    self.phase = Phase::Idle;
                    return (ButtonSet::EMPTY, Progress::Done);
                }
                self.phase = Phase::Holding {
                    ticks_left: ticks_left - 1,
                };
                (Self::held_for_on(action, situation, mine), Progress::Busy)
            }
        }
    }

    /// What holding the plain `action` is on this tick, with forward and back as the player
    /// faces. Nothing, for a move: its buttons are pressed frame by frame.
    pub fn held_for(action: Action, situation: &Situation, mine: &MoveCatalog) -> ButtonSet {
        Self::held_for_on(action, &Footing::of(situation), mine)
    }

    /// The same as [`held_for`](Self::held_for) on what a tick shows of the footing alone.
    pub(crate) fn held_for_on(action: Action, situation: &Footing, mine: &MoveCatalog) -> ButtonSet {
        let (toward, away) = if situation.facing_opponent {
            (FORWARD, BACK)
        } else {
            (BACK, FORWARD)
        };
        // In a mode told by its states that directions steer, going at the opponent is
        // flying at it: toward it, and to the height its feet are at.
        let steers = situation.mode.and_then(|place| mine.modes().get(place as usize));
        let steers = steers.filter(|mode| mode.sign.replaces_moves() && mode.steering.moves());
        match action {
            Action::GuardBack => ButtonSet::EMPTY.with(away),
            Action::GuardLow => ButtonSet::EMPTY.with(away).with(PlayerButton::Down),
            Action::WalkForward if steers.is_some_and(|mode| mode.airborne) => {
                let level = situation.their_bottom_up.max(STEER_CLEARANCE);
                Self::toward_height(situation, level).with(toward)
            }
            Action::WalkForward => ButtonSet::EMPTY.with(toward),
            Action::JumpForward => ButtonSet::EMPTY.with(PlayerButton::Up).with(toward),
            Action::JumpBack => ButtonSet::EMPTY.with(PlayerButton::Up).with(away),
            Action::JumpUp => ButtonSet::EMPTY.with(PlayerButton::Up),
            Action::Wait | Action::Move(_) => ButtonSet::EMPTY,
        }
    }

    /// One tick of pressing the buttons of the move at `index`, and of the move the plan is
    /// about once they are in: the same move, unless the hands are getting its motion wrong.
    fn step_move(
        &mut self,
        index: u16,
        situation: &Footing,
        mine: &MoveCatalog,
        verdicts: Option<&WayVerdicts>,
        toward: PlayerButton,
    ) -> (ButtonSet, Progress) {
        let Some(profile) = mine.moves().get(index as usize) else {
            self.phase = Phase::Idle;
            return (ButtonSet::EMPTY, Progress::GivenUp);
        };
        // The move whose state is looked for once the buttons are in: none, for buttons that
        // were fumbled into making no move.
        let looked_for_at = match self.plan.action {
            Action::Move(looked_for) => mine
                .moves()
                .get(looked_for as usize)
                .map(|profile| (looked_for, profile)),
            _ => None,
        };
        let looked_for = looked_for_at.map(|(_, profile)| profile);
        // The move its buttons are pressed for, as its ways are asked when they go in: the one
        // looked for, which is what hands that slip press theirs for, and none where they press
        // no button.
        let pressed_for = if self.fumbled().is_some() {
            looked_for_at
        } else {
            Some((index, profile))
        };
        let me = situation.me;
        let body = &me.body;
        let frames = mine.frames_of(profile);
        let from_a_mode = self.plan.preparation.is_from_a_mode();
        // Hands that get a motion wrong and press its last frame for a move hold the stance
        // that frame leads to all through it: one set about free that holds down from the
        // ground crouches its player on the way, and its buttons wait for the crouch.
        let crouching_on_the_way = self.fumbled().is_some()
            && looked_for.is_some()
            && self.plan.preparation == Preparation::None
            && Self::last_frame_crouches(profile, frames);
        // Down is held to crouch, and in a mode it would steer.
        let crouches = (profile.stance == Stance::Crouching || crouching_on_the_way) && !from_a_mode;
        // A move made from a mode told by its states is over when its player rests in the
        // mode again, and so is the move that enters one.
        let rests_in_a_mode = situation
            .mode
            .and_then(|place| mine.modes().get(place as usize))
            .is_some_and(|mode| mode.sign.replaces_moves());
        let stance_held = if crouches {
            ButtonSet::EMPTY.with(PlayerButton::Down)
        } else {
            ButtonSet::EMPTY
        };
        let give_up = |phase: &mut Phase| {
            *phase = Phase::Idle;
            (ButtonSet::EMPTY, Progress::GivenUp)
        };
        match self.phase {
            Phase::Idle | Phase::Holding { .. } => (ButtonSet::EMPTY, Progress::Done),
            Phase::Preparing {
                ticks_left,
                left_the_ground,
            } => {
                if body.move_type == MoveType::BeingHit || ticks_left == 0 {
                    return give_up(&mut self.phase);
                }
                if Self::lands_before_its_buttons(profile, situation, mine) {
                    return give_up(&mut self.phase);
                }
                let in_the_air = body.state_type == StateType::Air;
                let next = Phase::Preparing {
                    ticks_left: ticks_left - 1,
                    left_the_ground: left_the_ground || in_the_air,
                };
                // The press clock, and a timed press waits for its tick.
                if in_the_air && self.plan.preparation == Preparation::JumpIn {
                    self.air_ticks = if left_the_ground {
                        self.air_ticks.saturating_add(1)
                    } else {
                        1
                    };
                }
                let timed = self.plan.press_at > 0;
                let waits = self.air_ticks < self.plan.press_at || !me.control;
                let held = match self.plan.preparation {
                    Preparation::JumpIn if timed && in_the_air && waits => Some(ButtonSet::EMPTY),
                    Preparation::JumpIn if timed && in_the_air => None,
                    Preparation::JumpIn if !in_the_air && left_the_ground => return give_up(&mut self.phase),
                    Preparation::JumpIn if !in_the_air => Some(ButtonSet::EMPTY.with(PlayerButton::Up).with(toward)),
                    // Up there, wait for the way down.
                    Preparation::JumpIn if body.motion.y < 0 => Some(ButtonSet::EMPTY),
                    Preparation::TakeOff if !in_the_air && left_the_ground => return give_up(&mut self.phase),
                    Preparation::TakeOff if !in_the_air => Some(ButtonSet::EMPTY.with(PlayerButton::Up)),
                    Preparation::SteerTo { within, height } => {
                        let mut held = Self::toward_height(situation, height);
                        if situation.gap > within {
                            held.insert(toward);
                        }
                        (!held.is_empty()).then_some(held)
                    }
                    Preparation::FromMode => None,
                    // Crouching on the way, the hands begin at once, holding down.
                    _ if crouching_on_the_way && me.control => None,
                    _ if crouches && !(body.state_type == StateType::Crouching && me.control) => Some(stance_held),
                    _ if !me.control => Some(stance_held),
                    // Down let go of stands the player up only after its commands were read on
                    // that tick: a move made standing waits, nothing held, until it stands.
                    _ if Self::waits_to_stand(profile, situation, mine) => Some(ButtonSet::EMPTY),
                    _ => None,
                };
                let Some(held) = held else {
                    self.phase = Phase::LettingGo;
                    return self.step_move(index, situation, mine, verdicts, toward);
                };
                self.phase = next;
                (held, Progress::Busy)
            }
            Phase::LettingGo => {
                let landing = Self::lands_before_its_buttons(profile, situation, mine)
                    || Self::landed_before_its_buttons(profile, situation, mine);
                let refused = pressed_for.is_some_and(|(_, profile)| {
                    Self::at_the_button(profile, mine, verdicts, situation.me) != AtTheButton::Pressed
                });
                if body.move_type == MoveType::BeingHit || landing || refused {
                    return give_up(&mut self.phase);
                }
                // Crouching on the way, down is held once the motion's ticks begin, not before:
                // the press is led in to as one that follows nothing.
                let pressed_alone = self.fumbled().is_some() && looked_for.is_some();
                let crouching_move = crouches && !crouching_on_the_way;
                if !self.can_start(index, profile, crouching_move, pressed_alone, mine) {
                    let waiting = if crouching_on_the_way {
                        ButtonSet::EMPTY
                    } else {
                        stance_held
                    };
                    return (waiting, Progress::Busy);
                }
                self.phase = Phase::Entering {
                    frame: 0,
                    ticks_left: 0,
                };
                self.step_move(index, situation, mine, verdicts, toward)
            }
            Phase::Entering { frame, ticks_left } => {
                let Some(now) = frames.get(frame as usize) else {
                    return give_up(&mut self.phase);
                };
                // A button of a move made in the air goes in no more once its player has
                // landed on the way to it: it would make what it makes on the ground.
                let presses = now.held != now.held.only(&DIRECTIONS);
                if presses && Self::landed_before_its_buttons(profile, situation, mine) {
                    return give_up(&mut self.phase);
                }
                let arriving = ticks_left == 0;
                let last = frame as usize + 1 == frames.len();
                let ticks_left = if arriving { now.ticks.max(1) as u8 } else { ticks_left };
                // Crouching on the way, the last frame's buttons wait until its player crouches
                // with control, as down held for them makes it, but no longer than crouching
                // was measured to take. Not crouched by then, they never go in: the slip was
                // weighed as a press made crouching, and what they would make where the player
                // is now nobody weighed. The button is left out and the directions held, as for
                // any slip whose press makes nothing weighed, and nothing is looked for.
                let crouched = body.state_type == StateType::Crouching && me.control;
                if last && crouching_on_the_way && !crouched {
                    let patience = if arriving {
                        Self::crouch_patience(mine)
                    } else {
                        ticks_left
                    };
                    if patience > 1 {
                        self.phase = Phase::Entering {
                            frame,
                            ticks_left: patience - 1,
                        };
                        return (stance_held, Progress::Busy);
                    }
                    self.plan.action = Action::Wait;
                    self.phase = Phase::Entering { frame, ticks_left: 0 };
                    return self.step_move(index, situation, mine, verdicts, toward);
                }
                // Hands that slip hold nothing of a motion's frames but its stance until its
                // last; buttons that make no move are held for their frame's ticks, and that
                // is all there is to them.
                let fumbling = self.fumbled().is_some();
                let last_frame = frames.last().map_or(ButtonSet::EMPTY, |frame| frame.held);
                let directions_of_last = last_frame.only(&DIRECTIONS);
                // No button of a fumbled motion goes in unless it is taken for the move they
                // make: its directions are held all through it.
                let no_button = looked_for.is_none() || directions_of_last == last_frame;
                // Nor do the last buttons, which make its command, once the move they are
                // pressed for has no way that may be pressed then: what the move before did, or
                // the ticks its directions took, may have changed what it asks, a flag cleared,
                // a shot sent out, control given back. They are asked on the tick they go in, as
                // the motion ends or once its player has crouched for them. A press decided on
                // this tick was asked as it was, and buttons that make no move ask nothing.
                let deferred = frame > 0 || self.followed > 0;
                let goes_in = last && (arriving || crouching_on_the_way) && presses && !(fumbling && no_button);
                if let Some((_, profile)) = pressed_for.filter(|_| goes_in && deferred) {
                    match Self::at_the_button(profile, mine, verdicts, me) {
                        AtTheButton::Pressed => {}
                        // Hit through the buttons before them, the move was tried and didn't
                        // come out, and is told so, as it was when they went in under the hit:
                        // what is learnt of the move counts the try. Not where the hit left a
                        // way of it that its own conditions shut: that isn't the hit's doing.
                        AtTheButton::NoWayFromHere if body.move_type == MoveType::BeingHit => {
                            return self.not_entered();
                        }
                        AtTheButton::NoWayFromHere | AtTheButton::Withheld => return give_up(&mut self.phase),
                    }
                }
                let held = match (fumbling, no_button) {
                    (true, true) => stance_held.union(directions_of_last),
                    (true, false) if !last => stance_held,
                    _ => now.held,
                };
                let looks_for_a_state = looked_for.is_some();
                self.phase = if last && looks_for_a_state {
                    let in_its_state = looked_for.is_some_and(|looked_for| looked_for.state == body.state);
                    self.since_the_press = if in_its_state {
                        SinceThePress::PressedInTheMovesState
                    } else {
                        SinceThePress::Stayed
                    };
                    let as_a_cancel = self.plan.preparation == Preparation::Cancel;
                    Phase::LookingForState {
                        ticks: 0,
                        ticks_left: if as_a_cancel {
                            LOOK_FOR_CANCEL_TICKS
                        } else {
                            LOOK_FOR_STATE_TICKS
                        },
                    }
                } else if ticks_left > 1 {
                    Phase::Entering {
                        frame,
                        ticks_left: ticks_left - 1,
                    }
                } else if last && fumbling && no_button && self.hold_left > 0 {
                    // Directions held for a plain action are held as long as one is.
                    Phase::Entering { frame, ticks_left: 1 }
                } else if last {
                    // Over, as a plain action held for its ticks is: still holding on this
                    // tick, and done on the next.
                    Phase::Holding { ticks_left: 0 }
                } else {
                    Phase::Entering {
                        frame: frame + 1,
                        ticks_left: 0,
                    }
                };
                (held, Progress::Busy)
            }
            Phase::LookingForState { ticks, ticks_left } => {
                let Some(looked_for) = looked_for else {
                    return give_up(&mut self.phase);
                };
                // A move that touches at once, as a throw does, is already in the state that
                // follows: one it came to from the move's since the buttons went in. Not when its
                // player was in the move's state as they went in, nor while it is still in the
                // state it was in then: what it left was the move before, and a hit's pause stops
                // the time of the state it is in, which then looks just entered.
                let came_since = self.since_the_press == SinceThePress::Changed;
                let through_it = came_since && me.previous_state == looked_for.state && body.state_time <= ticks as u16;
                if (body.state == looked_for.state || through_it) && body.in_own_states {
                    self.phase = Phase::Running {
                        ticks_left: MOST_RUNNING_TICKS,
                    };
                    self.move_ticks = body.state_time.min(u8::MAX as u16) as u8;
                    return (ButtonSet::EMPTY, Progress::Entered);
                }
                // What follows a move can't come out once its player is free again: the
                // move it was to follow is over.
                let as_a_cancel = self.plan.preparation == Preparation::Cancel;
                let being_hit = body.move_type == MoveType::BeingHit;
                if ticks_left == 0 || being_hit || (as_a_cancel && me.control) {
                    // A move of a string that didn't come out leaves the move before it
                    // running, when it still is.
                    let goes_on = self.follows_its_string() && body.move_type == MoveType::Attack && !me.control;
                    if goes_on {
                        self.plan.string.cut_to(self.followed as usize);
                        self.phase = Phase::Running {
                            ticks_left: MOST_RUNNING_TICKS,
                        };
                        return (ButtonSet::EMPTY, Progress::NotFollowed);
                    }
                    return self.not_entered();
                }
                self.phase = Phase::LookingForState {
                    ticks: ticks + 1,
                    ticks_left: ticks_left - 1,
                };
                // What was held as the commands came true stays held: a person's thumb is
                // still on it.
                (
                    frames.last().map_or(ButtonSet::EMPTY, |frame| frame.held),
                    Progress::Busy,
                )
            }
            Phase::Running { ticks_left } => {
                let back_in_the_mode = rests_in_a_mode && body.move_type != MoveType::Attack;
                let over = me.control || back_in_the_mode || body.move_type == MoveType::BeingHit || ticks_left == 0;
                if over {
                    self.phase = Phase::Idle;
                    return (ButtonSet::EMPTY, Progress::Done);
                }
                if let Some(following) = self.follow_when_due(situation, mine, verdicts, toward) {
                    return following;
                }
                self.phase = Phase::Running {
                    ticks_left: ticks_left - 1,
                };
                (ButtonSet::EMPTY, Progress::Busy)
            }
            Phase::Outlasting => {
                if body.move_type == MoveType::BeingHit {
                    self.phase = Phase::Idle;
                    return (ButtonSet::EMPTY, Progress::Done);
                }
                self.follow_when_due(situation, mine, verdicts, toward)
                    .unwrap_or((ButtonSet::EMPTY, Progress::Busy))
            }
        }
    }

    /// The move's buttons led to nothing: nothing follows a move of a string that didn't come
    /// out, and the hands are free.
    fn not_entered(&mut self) -> (ButtonSet, Progress) {
        self.plan.string.cut_to(self.followed as usize);
        self.phase = Phase::Idle;
        (ButtonSet::EMPTY, Progress::NotEntered)
    }

    /// What `verdicts`, those of the tick its buttons go in on, say of a press for `profile`:
    /// whether one of its ways that can be made from where `me` is may be pressed. A way that
    /// asks for another state, or for control its player hasn't, isn't the one these buttons
    /// are for, whatever it would let be pressed. A move with no ways is pressed as planned, and
    /// so is any with no verdicts to ask.
    fn at_the_button(
        profile: &MoveProfile,
        mine: &MoveCatalog,
        verdicts: Option<&WayVerdicts>,
        me: &OwnSight,
    ) -> AtTheButton {
        let Some(verdicts) = verdicts else {
            return AtTheButton::Pressed;
        };
        let ways = mine.ways_of(profile);
        if ways.is_empty() {
            return AtTheButton::Pressed;
        }
        let made_from_here =
            |way: &MoveWay| mine.way_allows_state(way, me.body.state) && (way.control != Some(true) || me.control);
        let mut any_from_here = false;
        for way in ways.iter().filter(|way| made_from_here(way)) {
            if verdicts.may_press(mine, way) {
                return AtTheButton::Pressed;
            }
            any_from_here = true;
        }
        if any_from_here {
            AtTheButton::Withheld
        } else {
            AtTheButton::NoWayFromHere
        }
    }

    /// One more tick of the move that runs, or that is outlasted: when the next move of its
    /// string is due, its buttons begin, whatever the move has done, and what they are is
    /// said with [`Progress::Following`]. But not a move made in the air once its player has
    /// landed out of the move before, or will have before its buttons are all in: it can't
    /// come out there, and its buttons would make what they make on the ground. The rest of the
    /// string is dropped, and the move under way goes on. What `verdicts` let be pressed is
    /// asked on the tick its last buttons go in, by [`Phase::Entering`].
    fn follow_when_due(
        &mut self,
        situation: &Footing,
        mine: &MoveCatalog,
        verdicts: Option<&WayVerdicts>,
        toward: PlayerButton,
    ) -> Option<(ButtonSet, Progress)> {
        self.move_ticks = self.move_ticks.saturating_add(1);
        let next = self.plan.string.get(self.followed as usize)?;
        if self.move_ticks < next.begins_at {
            return None;
        }
        // What the verdict lets be pressed is asked on the tick of its last buttons, which make
        // its command: its directions lead in to them whatever it says.
        let landed = mine.moves().get(next.index as usize).is_some_and(|profile| {
            Self::landed_before_its_buttons(profile, situation, mine)
                || Self::lands_before_its_buttons(profile, situation, mine)
        });
        if landed {
            self.plan.string.cut_to(self.followed as usize);
            return None;
        }
        self.followed += 1;
        self.plan.action = Action::Move(next.index);
        self.plan.preparation = Preparation::Cancel;
        self.fumbled = NOTHING_FUMBLED;
        self.hold_left = 0;
        self.pressed_while_held = false;
        self.phase = Phase::Entering {
            frame: 0,
            ticks_left: 0,
        };
        let (held, _) = self.step_move(next.index, situation, mine, verdicts, toward);
        Some((held, Progress::Following))
    }
}
