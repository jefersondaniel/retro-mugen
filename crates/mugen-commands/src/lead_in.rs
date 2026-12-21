//! [`LeadIn`]: how a recipe can follow buttons that were held just before it.
//!
//! A recipe is worked out for a player who holds nothing. One who was walking isn't that
//! player: forward, let go, and forward again is a double tap, and a character that runs on one
//! runs instead of doing what the recipe was for. So what was held is played in front of the
//! commands too, and the recipe after it, until the commands read the same as they do for the
//! player who held nothing.

use mugen_input::{ButtonSet, PlayerButton};

use crate::{CommandList, CommandState, InputRecipe};

/// How long the buttons are held before the recipe, in ticks: a tap, which a double tap is
/// counted from, and a long hold, which a charge is counted from.
const HOLDS_BEFORE: [u16; 2] = [2, 64];
/// The most ticks of nothing held that are tried.
const MOST_QUIET_TICKS: u8 = 32;
const DIRECTIONS: ButtonSet = ButtonSet::EMPTY
    .with(PlayerButton::Up)
    .with(PlayerButton::Down)
    .with(PlayerButton::Left)
    .with(PlayerButton::Right);

/// The directions a player is likely to have been holding before a recipe: walking, backing
/// off or guarding, crouching, and guarding low. As everywhere here, `Right` is forward.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum HeldBefore {
    Forward,
    Back,
    Down,
    DownBack,
}

impl HeldBefore {
    pub const ALL: [Self; 4] = [Self::Forward, Self::Back, Self::Down, Self::DownBack];
    pub const COUNT: usize = Self::ALL.len();

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn buttons(self) -> ButtonSet {
        match self {
            Self::Forward => ButtonSet::EMPTY.with(PlayerButton::Right),
            Self::Back => ButtonSet::EMPTY.with(PlayerButton::Left),
            Self::Down => ButtonSet::EMPTY.with(PlayerButton::Down),
            Self::DownBack => ButtonSet::EMPTY.with(PlayerButton::Down).with(PlayerButton::Left),
        }
    }

    /// The one that is exactly `directions` held, when there is one.
    pub fn of(directions: ButtonSet) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.buttons() == directions)
    }
}

/// What a recipe needs after buttons that were held before it, for its commands to come true
/// and no others.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LeadIn {
    /// The recipe can start on the tick after the buttons were held, with nothing let go in
    /// between.
    pub straight_on: bool,
    /// How many ticks nothing has to be held for first, when it doesn't start straight on.
    pub quiet_ticks: u8,
}

impl LeadIn {
    /// For a recipe that follows nothing: one tick of nothing held, so that a press is a press.
    pub const AFTER_NOTHING: Self = Self {
        straight_on: false,
        quiet_ticks: 1,
    };

    /// The one that asks for as much as either.
    pub fn or(self, other: Self) -> Self {
        Self {
            straight_on: self.straight_on && other.straight_on,
            quiet_ticks: self.quiet_ticks.max(other.quiet_ticks),
        }
    }
}

/// A player's commands part of the way through some buttons.
struct Played<'a> {
    list: &'a CommandList,
    state: CommandState,
    active: Vec<i32>,
    tick: u32,
}

impl<'a> Played<'a> {
    /// A player who was holding nothing, as one who stands still.
    fn from_nothing(list: &'a CommandList) -> Self {
        let mut played = Self {
            list,
            state: CommandState::new(list),
            active: vec![0; list.names().len()],
            tick: 0,
        };
        played.hold(ButtonSet::EMPTY, 1);
        played
    }

    fn hold(&mut self, held: ButtonSet, ticks: u16) {
        for _ in 0..ticks {
            self.tick += 1;
            self.state.update(self.list, held, self.tick, Some(0), &mut self.active);
        }
    }

    /// Whether going through `recipe` from here leaves every name as true as `wanted` has it,
    /// on the first tick of the recipe's last frame.
    fn then_reads(&self, recipe: &InputRecipe, wanted: &[bool]) -> bool {
        let mut played = Self {
            list: self.list,
            state: self.state.clone(),
            active: self.active.clone(),
            tick: self.tick,
        };
        played.go_through(recipe);
        played.names_true().eq(wanted.iter().copied())
    }

    /// Holds `recipe` up to the first tick of its last frame.
    fn go_through(&mut self, recipe: &InputRecipe) {
        let Some((last, before)) = recipe.frames.split_last() else {
            return;
        };
        for frame in before {
            self.hold(frame.held, frame.ticks);
        }
        self.hold(last.held, 1);
    }

    /// The same player, to go on from here apart.
    fn copied(&self) -> Self {
        Self {
            list: self.list,
            state: self.state.clone(),
            active: self.active.clone(),
            tick: self.tick,
        }
    }

    fn names_true(&self) -> impl Iterator<Item = bool> + '_ {
        self.active.iter().map(|time| *time != 0)
    }
}

impl CommandList {
    /// Which names holding `recipe` from nothing leaves true, by their places, on the first
    /// tick of its last frame: its own, and every other its buttons make as well, as a
    /// motion that ends in a button makes that button's own command.
    pub fn names_true_after(&self, recipe: &InputRecipe) -> Vec<bool> {
        let mut played = Played::from_nothing(self);
        played.go_through(recipe);
        played.names_true().collect()
    }

    /// How `recipe` can follow `held_before`, by the commands' own reading of the buttons: what
    /// lets every name come out as it does for a player who held nothing first.
    pub fn lead_in(&self, recipe: &InputRecipe, held_before: ButtonSet) -> LeadIn {
        let mut clean = Played::from_nothing(self);
        clean.go_through(recipe);
        let wanted: Vec<bool> = clean.names_true().collect();
        let mut lead_in = LeadIn {
            straight_on: true,
            quiet_ticks: 1,
        };
        for hold_ticks in HOLDS_BEFORE {
            let mut played = Played::from_nothing(self);
            played.hold(held_before, hold_ticks);
            lead_in.straight_on = lead_in.straight_on && played.then_reads(recipe, &wanted);
            let mut quiet_ticks = 0;
            loop {
                played.hold(ButtonSet::EMPTY, 1);
                quiet_ticks += 1;
                let enough = quiet_ticks >= lead_in.quiet_ticks && played.then_reads(recipe, &wanted);
                if enough || quiet_ticks == MOST_QUIET_TICKS {
                    break;
                }
            }
            lead_in.quiet_ticks = quiet_ticks;
        }
        lead_in
    }

    /// For how many ticks of nothing held between the directions of `recipe`'s motion and the
    /// buttons of its last frame, pressed alone, those buttons still make every name the
    /// recipe makes that its last frame doesn't make by itself: how long a motion's directions, once
    /// held, wait for a button, by the commands' own reading. A player that held them for
    /// something else and presses that button within these ticks makes the motion. Nothing for
    /// a recipe of one frame, or one whose buttons make nothing more after its directions.
    pub fn reads_back(&self, recipe: &InputRecipe) -> u8 {
        let Some((last, before)) = recipe.frames.split_last() else {
            return 0;
        };
        let pressed = last.held.difference(DIRECTIONS);
        if before.is_empty() || pressed.is_empty() {
            return 0;
        }
        let mut clean = Played::from_nothing(self);
        clean.go_through(recipe);
        let mut alone = Played::from_nothing(self);
        alone.hold(last.held, 1);
        let made: Vec<bool> = clean
            .names_true()
            .zip(alone.names_true())
            .map(|(made, by_itself)| made && !by_itself)
            .collect();
        if !made.contains(&true) {
            return 0;
        }
        let mut played = Played::from_nothing(self);
        for frame in before {
            played.hold(frame.held, frame.ticks);
        }
        let makes_it = |played: &Played| {
            let mut then = played.copied();
            then.hold(pressed, 1);
            let made_now = then.names_true().zip(&made).all(|(true_now, made)| true_now || !made);
            made_now
        };
        let mut quiet_ticks = 0;
        while quiet_ticks < MOST_QUIET_TICKS {
            played.hold(ButtonSet::EMPTY, 1);
            if !makes_it(&played) {
                break;
            }
            quiet_ticks += 1;
        }
        quiet_ticks
    }
}
