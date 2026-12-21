//! The `react` tactic's answers to its own rise (`on=rise`).
//!
//! Its trigger is its own player's first free tick after getting up from a knockdown: the first
//! tick it is seen with control, standing, after the getting-up state. It sees itself as it is
//! (no lateness); the other side it sees late, as the template does. From the knockdown on it
//! holds nothing while it is down, or, with `mash=1`, presses a button on every other tick
//! while it falls and lies (each new press shortens its lying time, as the fight counts it), and
//! lets go while it gets up. On the first free tick its answer begins: the first action held for
//! the setting's hold (guard, walk back, jump back, stay), and, when asked, one attack of its
//! catalog pressed `at` ticks after the first free tick through the template's held entry: its
//! quickest standing strike (`second=standing`), its low role's move (`second=low`: its heaviest
//! trip, else its heaviest crouching strike), its quickest standing throw (`second=throw`), or the
//! move of a state the setting names
//! (`second=reversal,reversal=<state>`, which may cost power; with `power=full` the harness fills
//! its power while it is down). Then the base tactic plays on.
//!
//! It counts, from the fight as it is (nothing here steers), what came of each rise: whether the
//! computer was within the reach of its answer's move as it rose, whether its answer came out,
//! and what came of it: its attack hit or was guarded, it guarded the computer, the computer hit
//! it, or none of those. For a reversal: whether it went through an attack of the computer's
//! (the computer's attack boxes touched its body while it was in the reversal's state and the
//! fight let nothing hit it). For a mash: how much sooner than its lying time by the rule
//! (its `liedown.time` halved for each further fall) it got up.

use mugen_characters::MoveCatalog;

/// The common states of lying on the floor and of getting up, as the stock common states
/// number them.
pub const LYING_STATE: i32 = 5110;
pub const GETTING_UP_STATE: i32 = 5120;
use mugen_expressions::{MoveType, StateType};
use mugen_fight::{is_common_guard_state, Player};
use mugen_input::{ButtonSet, PlayerButton};

use super::{
    FirstAction, HeldEntry, HeldHistory, PickedMove, ReactSetting, Role, SeenBody, GUARD_SHAKEN, MOVED_ENOUGH,
};

/// For how many ticks after the first free tick what comes of the answer is followed.
const OUTCOME_TICKS: u32 = 40;
/// An answer's attack counts as come out when its state is entered within this many ticks of
/// the first free tick.
const CAME_OUT_WITHIN: u32 = 12;

/// What came of a match's rises.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct WakeTally {
    /// First free ticks after a getting-up, in a fought round.
    pub rises: u32,
    /// Of them, with the computer within the reach of its answer's move (its quickest standing
    /// strike when the answer has none).
    pub near: u32,
    pub attempted: u32,
    /// The answer's move was there to press (a named state not in the catalog, or not affordable,
    /// isn't).
    pub unavailable: u32,
    pub came_out: u32,
    /// Ticks from the first free tick to its attack's state, summed over those that came out.
    pub came_out_ticks: u32,
    pub hit: u32,
    pub guarded_by_them: u32,
    pub guarded_theirs: u32,
    pub beaten: u32,
    /// None of the four, and of those the computer near or not.
    pub nothing: u32,
    pub nothing_near: u32,
    /// The computer began an attack within the window.
    pub they_attacked: u32,
    /// Rises whose reversal went through an attack of the computer's, and the ticks it did.
    pub through: u32,
    pub through_ticks: u32,
    /// Rises after a lying spell seen whole, and how many ticks sooner than the fight's own count of its lying time as
    /// it began to lie they rose (what presses while lying saved), summed; and how much shorter that count was than
    /// its file's (`liedown.time` halved for each further fall), summed (what presses while falling saved, and what the
    /// fight's halving does that the file's rule doesn't say).
    pub lying_seen: u32,
    pub sooner_ticks: i32,
    pub sooner_rises: u32,
    pub count_short_ticks: i32,
    pub count_short_rises: u32,
}

impl WakeTally {
    pub fn text(&self) -> String {
        format!(
            "w_rises {} w_near {} w_attempted {} w_unavailable {} w_came_out {} w_came_out_ticks {} w_hit {} w_guarded_by_them {} w_guarded_theirs {} w_beaten {} w_nothing {} w_nothing_near {} w_they_attacked {} w_through {} w_through_ticks {} w_lying_seen {} w_sooner_ticks {} w_sooner_rises {} w_count_short_ticks {} w_count_short_rises {}",
            self.rises, self.near, self.attempted, self.unavailable, self.came_out, self.came_out_ticks, self.hit,
            self.guarded_by_them, self.guarded_theirs, self.beaten, self.nothing, self.nothing_near, self.they_attacked,
            self.through, self.through_ticks, self.lying_seen, self.sooner_ticks, self.sooner_rises,
            self.count_short_ticks, self.count_short_rises
        )
    }
}

/// One answer to a rise, under way.
#[derive(Clone, Copy, Default)]
struct WakeAnswer {
    ticks: u32,
    from_x: f64,
    toward_right: bool,
    picked: Option<PickedMove>,
    state: Option<i32>,
    entering: bool,
    came_out: bool,
    near: bool,
    /// What came of it: 0 nothing yet, 1 hit, 2 guarded by them, 3 guarded theirs, 4 beaten.
    outcome: u8,
    they_attacked: bool,
    through_ticks: u32,
    first_done: bool,
    counted: bool,
}

/// What the rising answers keep.
#[derive(Clone, Copy, Default)]
pub struct WakePlay {
    /// Its player is in a knockdown: fell, lies or gets up.
    down: bool,
    last_state: i32,
    ticks: u32,
    /// The tick it began to lie, and its lying time by the rule then.
    lying_from: Option<u32>,
    lying_rule: Option<i32>,
    lying_count: Option<i32>,
    lying_ticks: Option<i32>,
    answer: Option<WakeAnswer>,
    entry: HeldEntry,
    /// Whether the computer's attack boxes touched its body on the last check, as the harness
    /// tells it.
    touched: bool,
    pub tally: WakeTally,
}

impl WakePlay {
    /// What the harness saw of the last hit check: the computer's attack boxes touching its body.
    pub fn note_touch(&mut self, touched: bool) {
        self.touched = touched;
    }

    /// Whether its player is down, for the harness to fill its power when the setting asks.
    pub fn is_down(&self) -> bool {
        self.down
    }

    /// One tick before the fight's: what to hold, `None` to let the base tactic play, and whether
    /// an answer began. `seen` is the other side as the template sees it, late.
    #[allow(clippy::too_many_arguments)]
    pub fn respond(
        &mut self,
        setting: &ReactSetting,
        me: &Player,
        other: &Player,
        mine: &MoveCatalog,
        held: &HeldHistory,
        seen: Option<SeenBody>,
        standing: Option<PickedMove>,
        low: Option<PickedMove>,
        throw: Option<PickedMove>,
        their_front: f64,
        unit: f64,
        fought: bool,
    ) -> (Option<ButtonSet>, bool) {
        self.ticks += 1;
        let state = me.state_number();
        let own_down =
            (me.move_type() == MoveType::BeingHit && me.get_hit.fall) || me.state_type() == StateType::LyingDown;
        let mut began = false;
        if own_down {
            if !self.down {
                self.lying_from = None;
                self.lying_rule = None;
                self.lying_count = None;
                self.lying_ticks = None;
                // A knockdown ends whatever answer was under way.
                self.answer = None;
                self.entry = HeldEntry::default();
            }
            self.down = true;
            if state == LYING_STATE && self.last_state != LYING_STATE {
                // The move catalog gives no lying rule: unknown, so the counts against it stay 0.
                self.lying_from = Some(self.ticks);
                self.lying_rule = None;
                self.lying_count = Some(me.get_hit.recover_time);
            }
            if state == GETTING_UP_STATE && self.last_state == LYING_STATE {
                self.lying_ticks = self.lying_from.map(|from| (self.ticks - from) as i32);
            }
            self.last_state = state;
            // While it gets up, nothing: the first free tick's press is a new one.
            let presses = setting.mash && state != GETTING_UP_STATE && self.ticks.is_multiple_of(2);
            let held = if presses {
                ButtonSet::EMPTY.with(PlayerButton::A)
            } else {
                ButtonSet::EMPTY
            };
            return (Some(held), false);
        }
        let rose = self.down && self.last_state == GETTING_UP_STATE && me.has_control();
        if self.down && (me.has_control() || me.move_type() == MoveType::BeingHit) {
            self.down = false;
        }
        self.last_state = state;
        if rose {
            began = true;
            let toward_right = other.position.x >= me.position.x;
            let picked = setting.second.and_then(|second| match second.role {
                Role::Reversal => setting.reversal.and_then(|wanted| {
                    let index = mine.moves().iter().position(|profile| profile.state == wanted)?;
                    let profile = &mine.moves()[index];
                    (profile.power_cost <= me.power()).then(|| PickedMove {
                        index: index as u16,
                        reach: mine.attack_of(profile).map_or(0, |attack| attack.reach.front),
                        power_cost: profile.power_cost,
                    })
                }),
                Role::Standing => standing,
                Role::Low => low,
                Role::Throw => throw,
                _ => None,
            });
            let reach_of = picked.or(standing).map_or(0.0, |picked| picked.reach as f64);
            let gap = (other.position.x - me.position.x).abs() - their_front;
            let near = gap <= reach_of;
            if fought {
                self.tally.rises += 1;
                self.tally.near += near as u32;
                self.tally.attempted += 1;
                self.tally.unavailable += (setting.second.is_some() && picked.is_none()) as u32;
                if let (Some(rule), Some(count), Some(lay)) = (self.lying_rule, self.lying_count, self.lying_ticks) {
                    self.tally.lying_seen += 1;
                    self.tally.sooner_ticks += count - lay;
                    self.tally.sooner_rises += (lay < count) as u32;
                    self.tally.count_short_ticks += rule - count;
                    self.tally.count_short_rises += (count < rule) as u32;
                }
            }
            self.answer = Some(WakeAnswer {
                from_x: me.position.x,
                toward_right,
                picked,
                state: picked
                    .and_then(|picked| mine.moves().get(picked.index as usize))
                    .map(|profile| profile.state),
                near,
                counted: !fought,
                ..WakeAnswer::default()
            });
        }
        let Some(mut answer) = self.answer else {
            return (None, false);
        };
        let held = self.answer_tick(&mut answer, setting, me, other, mine, held, seen, unit);
        answer.ticks += 1;
        let entering = answer.entering;
        if answer.ticks >= OUTCOME_TICKS.max(setting.hold as u32) && !entering {
            self.close(&answer);
            self.answer = None;
        } else {
            self.answer = Some(answer);
        }
        (held, began)
    }

    #[allow(clippy::too_many_arguments)]
    fn answer_tick(
        &mut self,
        answer: &mut WakeAnswer,
        setting: &ReactSetting,
        me: &Player,
        other: &Player,
        mine: &MoveCatalog,
        held: &HeldHistory,
        seen: Option<SeenBody>,
        unit: f64,
    ) -> Option<ButtonSet> {
        let (toward, away) = if answer.toward_right {
            (PlayerButton::Right, PlayerButton::Left)
        } else {
            (PlayerButton::Left, PlayerButton::Right)
        };
        // What came of it, from the fight as it is.
        let by_me = other.get_hit.attacker_id == me.cells[mugen_expressions::cell::ID];
        let they_are_hit = other.move_type() == MoveType::BeingHit && by_me;
        let i_am_hit = me.move_type() == MoveType::BeingHit;
        answer.they_attacked |= other.move_type() == MoveType::Attack;
        if answer.outcome == 0 {
            answer.outcome = if they_are_hit && GUARD_SHAKEN.contains(&other.state_number()) {
                2
            } else if they_are_hit {
                1
            } else if i_am_hit && GUARD_SHAKEN.contains(&me.state_number()) {
                3
            } else if i_am_hit {
                4
            } else {
                0
            };
        }
        if let Some(state) = answer.state {
            if me.state_number() == state && !answer.came_out && answer.ticks <= CAME_OUT_WITHIN {
                answer.came_out = true;
                if !answer.counted {
                    self.tally.came_out += 1;
                    self.tally.came_out_ticks += answer.ticks;
                }
            }
            // Went through: the computer's attack boxes on its body while in the reversal's state, nothing hit.
            if me.state_number() == state && self.touched && !i_am_hit {
                answer.through_ticks += 1;
            }
        }
        let moved = (me.position.x - answer.from_x) * if answer.toward_right { 1.0 } else { -1.0 };
        let in_hold = answer.ticks < setting.hold as u32;
        if setting.second.is_none() && !answer.first_done {
            let done = match setting.first {
                FirstAction::Retreat => -moved >= MOVED_ENOUGH * unit,
                FirstAction::JumpBack | FirstAction::JumpToward | FirstAction::JumpUp => {
                    me.state_type() == StateType::Air
                }
                FirstAction::GuardStanding | FirstAction::GuardCrouching | FirstAction::Guard => {
                    is_common_guard_state(me.state_number())
                }
                _ => true,
            };
            if done && in_hold {
                answer.first_done = true;
                if !answer.counted {
                    self.tally.came_out += 1;
                }
            }
        }
        // The attack goes in `at` ticks after the first free tick.
        if let (Some(second), Some(picked)) = (setting.second, answer.picked) {
            if !answer.entering && !answer.came_out && answer.ticks == second.at.max(0) as u32 {
                self.entry.start(picked.index);
                answer.entering = true;
            }
        }
        if answer.entering {
            match self.entry.step(me, mine, held) {
                Some(buttons) => return Some(buttons),
                None => answer.entering = false,
            }
        }
        if !in_hold {
            return None;
        }
        let down = PlayerButton::Down;
        let attacking = seen.is_some_and(|seen| seen.attack);
        Some(match setting.first {
            FirstAction::Remain => ButtonSet::EMPTY,
            FirstAction::Advance => ButtonSet::EMPTY.with(toward),
            FirstAction::Retreat => ButtonSet::EMPTY.with(away),
            FirstAction::GuardStanding if attacking => ButtonSet::EMPTY.with(away),
            FirstAction::GuardStanding => ButtonSet::EMPTY,
            FirstAction::Guard if seen.is_some_and(|seen| seen.crouch) => ButtonSet::EMPTY.with(down).with(away),
            FirstAction::Guard => ButtonSet::EMPTY.with(away),
            FirstAction::GuardCrouching => ButtonSet::EMPTY.with(down).with(away),
            FirstAction::Crouch => ButtonSet::EMPTY.with(down),
            FirstAction::JumpBack if me.state_type() != StateType::Air => {
                ButtonSet::EMPTY.with(PlayerButton::Up).with(away)
            }
            FirstAction::JumpToward if me.state_type() != StateType::Air => {
                ButtonSet::EMPTY.with(PlayerButton::Up).with(toward)
            }
            FirstAction::JumpUp if me.state_type() != StateType::Air => ButtonSet::EMPTY.with(PlayerButton::Up),
            _ => ButtonSet::EMPTY,
        })
    }

    fn close(&mut self, answer: &WakeAnswer) {
        if answer.counted {
            return;
        }
        let tally = &mut self.tally;
        match answer.outcome {
            1 => tally.hit += 1,
            2 => tally.guarded_by_them += 1,
            3 => tally.guarded_theirs += 1,
            4 => tally.beaten += 1,
            _ => {
                tally.nothing += 1;
                tally.nothing_near += answer.near as u32;
            }
        }
        tally.they_attacked += answer.they_attacked as u32;
        tally.through += (answer.through_ticks > 0) as u32;
        tally.through_ticks += answer.through_ticks;
    }

    /// Between rounds: an answer under way is counted as it is, and the rest starts again.
    pub fn between_rounds(&mut self) {
        if let Some(answer) = self.answer {
            self.close(&answer);
        }
        *self = Self {
            tally: self.tally,
            ..Self::default()
        };
    }
}
