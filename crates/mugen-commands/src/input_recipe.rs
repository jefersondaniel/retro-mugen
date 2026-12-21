//! [`InputRecipe`]: what to hold, tick by tick, for commands to be true.
//!
//! A recipe is worked out from a command's steps and then checked the only way that counts: it is
//! held, tick by tick, in front of the same [`CommandState`] a fight reads a player's buttons
//! with. One that doesn't make its commands true there isn't given, so whoever holds a recipe
//! presses what a person could, and nothing sets a command by itself.

use mugen_input::{ButtonSet, PlayerButton};

use crate::command_list::{HoldCommand, SequenceCommand};
use crate::command_step::StepShape;
use crate::{CommandList, CommandState};

const DIRECTIONS: [PlayerButton; 4] = [
    PlayerButton::Up,
    PlayerButton::Down,
    PlayerButton::Left,
    PlayerButton::Right,
];
/// How long a press or a release is held before the next step: the least a fight reads.
const STEP_TICKS: u16 = 1;
/// How many ways of entering a set of names are tried before giving up. Names with several
/// commands multiply, and the first few ways are the ones a file's author meant.
const MOST_WAYS_TRIED: usize = 32;

/// A command's name, and whether it has to be true or has to be false.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CommandNeed {
    /// The name's number in its [`CommandList`].
    pub name: u16,
    /// True for `command = "name"`, false for `command != "name"`.
    pub wanted: bool,
}

/// Buttons held for a number of ticks. Directions are as a fight reads them once relative to
/// facing: `Right` is forward and `Left` is back.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RecipeFrame {
    pub held: ButtonSet,
    pub ticks: u16,
}

impl RecipeFrame {
    /// Whether it holds a direction.
    pub fn holds_a_direction(&self) -> bool {
        !self.held.only(&DIRECTIONS).is_empty()
    }
}

/// What to hold, frame after frame, starting from nothing held. The commands it was made for are
/// true on the first tick of its last frame.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct InputRecipe {
    pub frames: Vec<RecipeFrame>,
}

impl InputRecipe {
    /// How many ticks it takes until its commands are true.
    pub fn ticks_to_enter(&self) -> u32 {
        let before_last = self.frames.len().saturating_sub(1);
        let ticks: u32 = self.frames[..before_last].iter().map(|frame| frame.ticks as u32).sum();
        ticks + 1
    }

    /// Whether it is one set of buttons held, with nothing to do before: a button, or a direction
    /// held.
    pub fn is_one_press(&self) -> bool {
        self.frames.len() == 1
    }

    /// What is held as its commands come true.
    pub fn held_at_the_end(&self) -> ButtonSet {
        self.frames.last().map_or(ButtonSet::EMPTY, |frame| frame.held)
    }

    /// Whether forward or back is held on any of its ticks: what it enters then depends on
    /// which way whoever reads the buttons faces.
    pub fn names_a_side(&self) -> bool {
        let sides = ButtonSet::EMPTY.with(PlayerButton::Left).with(PlayerButton::Right);
        self.frames.iter().any(|frame| frame.held.contains_any(sides))
    }
}

/// One of the commands a name has.
#[derive(Clone, Copy)]
enum Way<'a> {
    Sequence(&'a SequenceCommand),
    Hold(&'a HoldCommand),
}

/// Where the buttons a hold asks for go when a sequence has directions of its own.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HoldPlacement {
    /// Held from the first frame to the last.
    Throughout,
    /// Held only as the last step happens, so that a motion before it isn't spoiled.
    AtTheEnd,
}

impl CommandList {
    /// The buttons each command of one step that presses them names, in the order of the file,
    /// each set once: a button, or buttons pressed together, with no direction. What a person
    /// can press to find what a character's files read in a way nobody here does.
    pub fn buttons_pressed_alone(&self) -> Vec<ButtonSet> {
        let mut pressed: Vec<ButtonSet> = Vec::new();
        for command in self.sequences.iter().filter(|command| command.step_count == 1) {
            let StepShape::Press(buttons) = self.steps_of(command)[0].shape() else {
                continue;
            };
            let names_a_direction = !buttons.only(&DIRECTIONS).is_empty();
            if !buttons.is_empty() && !names_a_direction && !pressed.contains(&buttons) {
                pressed.push(buttons);
            }
        }
        pressed
    }
}

impl CommandList {
    /// What to hold for every name of `needs` that is wanted to be true at once, and every other
    /// to be false then. `None` when no way of holding buttons was found that the commands
    /// themselves take: a name remapped to nothing, steps nothing held can make, or names that
    /// can't be true together.
    pub fn input_recipe(&self, needs: &[CommandNeed]) -> Option<InputRecipe> {
        let wanted: Vec<u16> = needs.iter().filter(|need| need.wanted).map(|need| need.name).collect();
        if wanted.is_empty() {
            return None;
        }
        let ways: Vec<Vec<Way>> = wanted.iter().map(|name| self.ways_of(*name)).collect();
        if ways.iter().any(Vec::is_empty) {
            return None;
        }
        let mut choice = vec![0usize; ways.len()];
        let mut best: Option<InputRecipe> = None;
        for _ in 0..MOST_WAYS_TRIED {
            let chosen: Vec<Way> = choice.iter().zip(&ways).map(|(index, ways)| ways[*index]).collect();
            for placement in [HoldPlacement::Throughout, HoldPlacement::AtTheEnd] {
                let Some(recipe) = self.recipe_of(&chosen, placement) else {
                    continue;
                };
                let shorter = best
                    .as_ref()
                    .is_none_or(|best| recipe.ticks_to_enter() < best.ticks_to_enter());
                if shorter && self.enters(&recipe, needs) {
                    best = Some(recipe);
                }
            }
            if !next_choice(&mut choice, &ways) {
                break;
            }
        }
        best
    }

    /// Every command under `name`: those with steps to go through first, in the file's order,
    /// then those that only hold.
    fn ways_of(&self, name: u16) -> Vec<Way<'_>> {
        let sequences = self.sequences.iter().filter(|command| command.name == name);
        let holds = self.holds.iter().filter(|command| command.name == name);
        sequences.map(Way::Sequence).chain(holds.map(Way::Hold)).collect()
    }

    /// The frames that go through `ways` together: the longest sequence step by step, the others
    /// pressed with its last step, and what holds ask for kept down as `placement` says.
    fn recipe_of(&self, ways: &[Way], placement: HoldPlacement) -> Option<InputRecipe> {
        let mut sequences: Vec<&SequenceCommand> = Vec::new();
        let mut held_through = ButtonSet::EMPTY;
        for way in ways {
            match way {
                Way::Sequence(command) => sequences.push(command),
                Way::Hold(command) => held_through = held_through.union(buttons_held_for(command.step.shape())?),
            }
        }
        sequences.sort_by_key(|command| std::cmp::Reverse(command.step_count));
        let mut pressed_at_the_end = ButtonSet::EMPTY;
        for other in sequences.iter().skip(1) {
            // Only what is one press can be pressed along with another command's last step.
            match self.steps_of(other) {
                [step] => match step.shape() {
                    StepShape::Press(buttons) => pressed_at_the_end = pressed_at_the_end.union(buttons),
                    _ => return None,
                },
                _ => return None,
            }
        }
        let mut frames = FrameList::default();
        let Some(longest) = sequences.first() else {
            frames.through = held_through;
            frames.push(STEP_TICKS);
            return Some(frames.finish(ButtonSet::EMPTY));
        };
        let steps = self.steps_of(longest);
        for step in steps {
            if let StepShape::Held { all, .. } = step.shape() {
                held_through = held_through.union(all);
            }
        }
        let late = match placement {
            HoldPlacement::Throughout => {
                frames.through = held_through;
                ButtonSet::EMPTY
            }
            HoldPlacement::AtTheEnd => held_through,
        };
        if !frames.through.is_empty() {
            frames.push(STEP_TICKS);
        }
        for (index, step) in steps.iter().enumerate() {
            // A blank step is met on any tick, but a later one than the step before unless that
            // chains to it. One that chains to the step after is met on that step's tick.
            let blank_needs_a_tick =
                step.is_blank() && index > 0 && !steps[index - 1].chains_to_next() && !step.chains_to_next();
            match step.shape() {
                StepShape::Never => return None,
                StepShape::Press(buttons) => frames.press(buttons),
                StepShape::Release { buttons, held_for } => frames.release(buttons, held_for),
                StepShape::Held { .. } if blank_needs_a_tick => frames.wait(),
                StepShape::Held { .. } => {}
            }
        }
        if frames.frames.is_empty() {
            return None;
        }
        Some(frames.finish(pressed_at_the_end.union(late)))
    }

    /// Whether holding `recipe` from nothing makes every name of `needs` as true as it is wanted,
    /// on the first tick of its last frame, by the commands' own reading of the buttons.
    fn enters(&self, recipe: &InputRecipe, needs: &[CommandNeed]) -> bool {
        let mut state = CommandState::new(self);
        let mut active = vec![0; self.names().len()];
        let mut tick = 0;
        // A player who was holding nothing, as one who stands still.
        state.update(self, ButtonSet::EMPTY, tick, Some(0), &mut active);
        let last = recipe.frames.len() - 1;
        for (index, frame) in recipe.frames.iter().enumerate() {
            for _ in 0..frame.ticks {
                tick += 1;
                state.update(self, frame.held, tick, Some(0), &mut active);
                if index == last {
                    return needs
                        .iter()
                        .all(|need| (active[need.name as usize] != 0) == need.wanted);
                }
            }
        }
        false
    }
}

/// The next choice of one way for each name, counting up like an odometer. False after the last.
fn next_choice(choice: &mut [usize], ways: &[Vec<Way>]) -> bool {
    for (index, ways) in choice.iter_mut().zip(ways) {
        *index += 1;
        if *index < ways.len() {
            return true;
        }
        *index = 0;
    }
    false
}

/// The buttons that make a command that only holds true.
fn buttons_held_for(shape: StepShape) -> Option<ButtonSet> {
    match shape {
        StepShape::Held { all, .. } => Some(all),
        _ => None,
    }
}

/// Frames as they are worked out, with what is held as each one starts.
#[derive(Default)]
struct FrameList {
    frames: Vec<RecipeFrame>,
    directions: ButtonSet,
    buttons: ButtonSet,
    /// Held on every frame.
    through: ButtonSet,
}

impl FrameList {
    /// What is held now, for `ticks` more. Holding the same as the frame before makes it longer.
    fn push(&mut self, ticks: u16) {
        let held = self.directions.union(self.buttons).union(self.through);
        match self.frames.last_mut() {
            Some(last) if last.held == held => last.ticks = last.ticks.saturating_add(ticks),
            _ => self.frames.push(RecipeFrame { held, ticks }),
        }
    }

    /// One more tick of what is held, as a frame of its own even when it holds the same as the
    /// frame before, so that what comes true on that tick does on the first tick of a frame.
    fn wait(&mut self) {
        let held = self.directions.union(self.buttons).union(self.through);
        self.frames.push(RecipeFrame {
            held,
            ticks: STEP_TICKS,
        });
    }

    /// A step that presses: its directions take the place of those held, and its buttons go down,
    /// all on one tick, after what was down already of them comes up first. Buttons stay down
    /// afterwards, as letting go of one is something happening, which a strict step after it
    /// wouldn't allow.
    fn press(&mut self, pressed: ButtonSet) {
        let directions = pressed.only(&DIRECTIONS);
        let buttons = pressed.difference(directions);
        let directions_again = !directions.is_empty() && self.directions == directions;
        let buttons_again = self.buttons.contains_any(buttons);
        if directions_again {
            self.directions = ButtonSet::EMPTY;
        }
        if buttons_again {
            self.buttons = self.buttons.difference(buttons);
        }
        if directions_again || buttons_again {
            self.push(STEP_TICKS);
        }
        if !directions.is_empty() {
            self.directions = directions;
        }
        self.buttons = self.buttons.union(buttons);
        self.push(STEP_TICKS);
    }

    /// A step that lets go: what it names is held first, for as long as it asks, then let go.
    fn release(&mut self, released: ButtonSet, held_for: u16) {
        let directions = released.only(&DIRECTIONS);
        let buttons = released.difference(directions);
        let hold_ticks = held_for.max(STEP_TICKS);
        if !directions.is_empty() {
            if self.directions != directions {
                self.directions = directions;
                self.push(hold_ticks);
            } else if held_for > STEP_TICKS {
                self.push(held_for);
            }
            self.directions = ButtonSet::EMPTY;
            self.push(STEP_TICKS);
        }
        if !buttons.is_empty() {
            if !self.buttons.contains_all(buttons) {
                self.buttons = self.buttons.union(buttons);
                self.push(hold_ticks);
            } else if held_for > STEP_TICKS {
                self.push(held_for);
            }
            self.buttons = self.buttons.difference(buttons);
            self.push(STEP_TICKS);
        }
    }

    /// The recipe, with `with_the_last_step` held too on its last frame.
    fn finish(mut self, with_the_last_step: ButtonSet) -> InputRecipe {
        if let Some(last) = self.frames.last_mut() {
            last.held = last.held.union(with_the_last_step);
        }
        InputRecipe { frames: self.frames }
    }
}
