//! [`FinishingEpisode`]: what became of a finishing window the player saw its opponent in,
//! counted for whoever checks that finishers are performed. Nothing it decides reads it.

use crate::{Action, Plan, PlayerCounters, SeenWindow};

/// A window seen, from when it is seen until it isn't, and the finisher set about in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FinishingEpisode {
    /// The state of the window seen now, as the player saw it on its last tick.
    seen: Option<i32>,
    /// A finisher's state was entered while it was seen.
    entered: bool,
    /// The move set about as its finisher, until its buttons lead to its state or don't.
    awaited: Option<u16>,
}

impl FinishingEpisode {
    /// Takes in the window `window` the player sees now, or none. One it stops seeing ran out
    /// when no finisher's state was entered in it and none is awaited: a finisher entered
    /// takes the opponent out of it, and is seen to do so as late as the level sees.
    pub fn watch(&mut self, window: Option<SeenWindow>, counters: &mut PlayerCounters) {
        let now = window.map(|window| window.state);
        if now == self.seen {
            return;
        }
        if self.seen.is_some() && !self.entered && self.awaited.is_none() {
            counters.windows_ran_out += 1;
        }
        if now.is_some() {
            counters.windows_seen += 1;
        }
        *self = Self {
            seen: now,
            entered: false,
            awaited: self.awaited,
        };
    }

    /// Takes in that `meant` was decided on, and `set_about` set about: a finisher when the
    /// planner priced it as one, whose hands slipped to something else when `set_about` isn't
    /// it. A move measured to change how a window ends that the planner priced as an ordinary
    /// move is no finisher here: what it comes to is learned as anything is.
    pub fn decided(&mut self, meant: Plan, set_about: Action, counters: &mut PlayerCounters) {
        // A decision set about takes the place of the finisher awaited: its buttons never led
        // to its state.
        if self.awaited.take().is_some() {
            counters.finishers_fumbled += 1;
        }
        let Action::Move(index) = meant.action else {
            return;
        };
        if !meant.finishing {
            return;
        }
        counters.finishers_attempted += 1;
        if set_about == meant.action {
            self.awaited = Some(index);
        } else {
            counters.finishers_fumbled += 1;
        }
    }

    /// Takes in that the buttons of the move at `index` led to its state, or didn't.
    pub fn came_to(&mut self, index: u16, entered: bool, counters: &mut PlayerCounters) {
        if self.awaited != Some(index) {
            return;
        }
        self.awaited = None;
        if entered {
            counters.finishers_entered += 1;
            self.entered = true;
        } else {
            counters.finishers_fumbled += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOVE: u16 = 4;

    fn plan_of(finishing: bool) -> Plan {
        Plan {
            action: Action::Move(MOVE),
            finishing,
            ..Plan::default()
        }
    }

    #[test]
    fn a_move_priced_as_an_ordinary_one_is_no_finisher_though_it_was_measured_in_the_window() {
        let mut episode = FinishingEpisode::default();
        let mut counters = PlayerCounters::default();
        let ordinary = plan_of(false);
        episode.decided(ordinary, ordinary.action, &mut counters);
        assert_eq!(counters.finishers_attempted, 0);
        assert_eq!(episode.awaited, None);
    }

    #[test]
    fn a_move_priced_as_a_finisher_is_one_and_awaited_until_its_state_is_entered() {
        let mut episode = FinishingEpisode::default();
        let mut counters = PlayerCounters::default();
        let finisher = plan_of(true);
        episode.decided(finisher, finisher.action, &mut counters);
        assert_eq!(counters.finishers_attempted, 1);
        assert_eq!(episode.awaited, Some(MOVE));
        episode.decided(finisher, Action::default(), &mut counters);
        assert_eq!(counters.finishers_attempted, 2);
        assert_eq!(
            counters.finishers_fumbled, 2,
            "the one awaited, and the one whose hands slipped"
        );
    }
}
