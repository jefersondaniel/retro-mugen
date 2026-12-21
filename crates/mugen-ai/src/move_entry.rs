//! [`MoveEntry`]: a move of a character's catalog entered with a person's buttons, a tick at a
//! time, for whoever tries a character's moves without a computer player: a rehearsal, and the
//! scripted opponents a computer player is measured against.
//!
//! It feeds the catalog's own recipe: get into the stance the move is made from, let go for as
//! long as the recipe asks after other buttons, hold each of its frames for its ticks, keep the
//! last one held a moment, and wait for control to come back. It shares nothing with how a
//! computer player carries a move out, so that neither inherits what the computer gets wrong.
//! It never sets a state: when the buttons lead nowhere, nothing happens.
//!
//! A move made from a mode ([`MoveEntry::start_in_mode`]) is pressed from where its player
//! is: there is no stance to get into, and it is over when its player is back in the mode,
//! which may give no control at all.

use mugen_characters::{ModeSign, MoveCatalog, Stance};
use mugen_expressions::{MoveType, StateType};
use mugen_input::{ButtonSet, PlayerButton};

use mugen_fight::Player;

/// Nothing is held for at least this many ticks before a recipe, so that its first press is a
/// press.
const LEAST_QUIET_TICKS: u8 = 2;
/// How long getting into a move's stance is waited on before its buttons are pressed anyway.
const MOST_STANCE_TICKS: u8 = 30;
/// How long a recipe's last buttons stay held, as a thumb stays on them.
const HOLD_LAST_TICKS: u8 = 4;
/// How long a move is waited on to give control back.
const MOST_RUNNING_TICKS: u16 = 180;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Step {
    #[default]
    Idle,
    /// Getting into the stance the move is made from.
    Stance { ticks_left: u8 },
    /// Nothing held but what keeps the stance.
    LettingGo { ticks_left: u8 },
    /// Holding the recipe's frame at `frame`.
    Pressing { frame: u16, ticks_left: u16 },
    /// The last frame's buttons stay held until the move's state is seen.
    Holding { ticks_left: u8 },
    /// Waiting for control to come back.
    Running { ticks_left: u16 },
}

/// How entering a move ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EnteredMove {
    /// The move's place in the catalog.
    pub index: u16,
    /// Whether the player was seen in the move's state after its buttons.
    pub came_out: bool,
}

/// A catalog move being entered.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MoveEntry {
    index: u16,
    step: Step,
    came_out: bool,
    finished: Option<EnteredMove>,
    /// The mode it is made from, when it is made from one.
    mode: Option<ModeSign>,
}

impl MoveEntry {
    /// Starts on the move at `index` of the catalog.
    pub fn start(&mut self, index: u16) {
        self.index = index;
        self.came_out = false;
        self.finished = None;
        self.mode = None;
        self.step = Step::Stance {
            ticks_left: MOST_STANCE_TICKS,
        };
    }

    /// Starts on the move at `index` of the catalog from the mode `sign` tells, which its
    /// player is in: its buttons go in from where the player is.
    pub fn start_in_mode(&mut self, index: u16, sign: ModeSign) {
        self.start(index);
        self.mode = Some(sign);
        self.step = Step::LettingGo {
            ticks_left: LEAST_QUIET_TICKS,
        };
    }

    /// Whether the move's buttons have all gone in, so that its state can have been entered by
    /// them.
    pub fn has_pressed(&self) -> bool {
        matches!(self.step, Step::Holding { .. } | Step::Running { .. }) || self.finished.is_some()
    }

    /// How the last move entered ended, said once. Nothing for one the player was hit out of,
    /// which says nothing of the move.
    pub fn take_finished(&mut self) -> Option<EnteredMove> {
        self.finished.take()
    }

    /// One tick on: what `me` holds, as the screen has left and right. `None` when nothing is
    /// being entered, or it is over: when control is back, or `me` was hit out of it.
    pub fn step(&mut self, me: &Player, catalog: &MoveCatalog) -> Option<ButtonSet> {
        let profile = catalog.moves().get(self.index as usize)?;
        let frames = catalog.frames_of(profile);
        if self.step == Step::Idle || me.move_type() == MoveType::BeingHit {
            self.step = Step::Idle;
            return None;
        }
        if frames.is_empty() {
            return self.finish();
        }
        let pressed = matches!(self.step, Step::Holding { .. } | Step::Running { .. });
        self.came_out |= pressed && me.state_number() == profile.state;
        let state_type = me.state_type();
        let in_the_air = state_type == StateType::Air;
        let stance_held = match profile.stance {
            Stance::Crouching if self.mode.is_none() => ButtonSet::EMPTY.with(PlayerButton::Down),
            Stance::Crouching | Stance::Standing | Stance::Air => ButtonSet::EMPTY,
        };
        let faced = |held: ButtonSet| held.relative_to_facing(me.facing.is_left());
        if let Step::Stance { ticks_left } = self.step {
            let (ready, held) = match profile.stance {
                Stance::Standing => (!in_the_air, ButtonSet::EMPTY),
                Stance::Crouching => (state_type == StateType::Crouching, stance_held),
                Stance::Air if in_the_air => (true, ButtonSet::EMPTY),
                Stance::Air => (false, ButtonSet::EMPTY.with(PlayerButton::Up)),
            };
            if !ready && ticks_left > 0 {
                self.step = Step::Stance {
                    ticks_left: ticks_left - 1,
                };
                return Some(held);
            }
            let quiet = profile.most_careful_lead_in().quiet_ticks.max(LEAST_QUIET_TICKS);
            self.step = Step::LettingGo { ticks_left: quiet };
        }
        if let Step::LettingGo { ticks_left } = self.step {
            if ticks_left > 0 {
                self.step = Step::LettingGo {
                    ticks_left: ticks_left - 1,
                };
                return Some(stance_held);
            }
            self.step = Step::Pressing {
                frame: 0,
                ticks_left: frames[0].ticks.max(1),
            };
        }
        match self.step {
            Step::Pressing { frame, ticks_left } => {
                let now = frames[frame as usize];
                let last = frame as usize + 1 == frames.len();
                self.step = if last {
                    Step::Holding {
                        ticks_left: HOLD_LAST_TICKS,
                    }
                } else if ticks_left > 1 {
                    Step::Pressing {
                        frame,
                        ticks_left: ticks_left - 1,
                    }
                } else {
                    Step::Pressing {
                        frame: frame + 1,
                        ticks_left: frames[frame as usize + 1].ticks.max(1),
                    }
                };
                Some(faced(now.held))
            }
            Step::Holding { ticks_left } => {
                if ticks_left == 0 || me.state_number() == profile.state {
                    self.step = Step::Running {
                        ticks_left: MOST_RUNNING_TICKS,
                    };
                    return Some(ButtonSet::EMPTY);
                }
                self.step = Step::Holding {
                    ticks_left: ticks_left - 1,
                };
                Some(faced(frames[frames.len() - 1].held))
            }
            Step::Running { ticks_left } => {
                // Back in the mode it was made from, it is over, with or without control.
                let state = me.state_number();
                let back_in_the_mode = self
                    .mode
                    .is_some_and(|sign| state != profile.state && sign.shows_in_state(state));
                if me.has_control() || back_in_the_mode || ticks_left == 0 {
                    return self.finish();
                }
                self.step = Step::Running {
                    ticks_left: ticks_left - 1,
                };
                Some(ButtonSet::EMPTY)
            }
            Step::Idle | Step::Stance { .. } | Step::LettingGo { .. } => None,
        }
    }

    /// Ends the entry, keeping how it went.
    fn finish(&mut self) -> Option<ButtonSet> {
        self.step = Step::Idle;
        self.finished = Some(EnteredMove {
            index: self.index,
            came_out: self.came_out,
        });
        None
    }
}
