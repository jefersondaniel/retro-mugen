//! [`AnimationFile`]: every action of a text file, by number.

use std::collections::BTreeMap;

use mugen_text::{NumberedSection, TextFile};

use crate::{ActionProblem, Animation};

/// The sections that hold actions: `[Begin Action N]`.
const ACTION_SECTION: &str = "Begin Action";

/// Every action found in a text file, in order of their numbers.
///
/// Among actions sharing a number, the first in the file stays. An action without elements
/// takes those of the next action in the file, which keeps its own number too: the elements of
/// the first of that number when it is a later one of a number already kept. Follows Ikemen-GO.
/// With no action after it to take elements from, an action without elements is left out:
/// our own rule, as an action here always has an element.
///
/// A fight keeps where an action is in here, as what it plays is looked at on every tick:
/// [`index_of`](Self::index_of) finds it once, and [`at`](Self::at) costs a bounds check.
#[derive(Clone, PartialEq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AnimationFile {
    animations: Vec<Animation>,
    /// What its box lists say that isn't as their headers count, in file order.
    problems: Vec<ActionProblem>,
}

impl AnimationFile {
    /// Reads every `[Begin Action N]` section. A number without digits
    /// (`[Begin Action abc]`) reads as 0, as values do.
    pub fn from_text(file: &TextFile) -> Self {
        let mut kept: BTreeMap<i32, Animation> = BTreeMap::new();
        let mut problems = Vec::new();
        // The numbers of the actions without elements since the last action that has some.
        let mut waiting: Vec<i32> = Vec::new();
        for NumberedSection { number, section } in file.numbered_sections(ACTION_SECTION) {
            let found = match kept.get(&number) {
                // A later action of a kept number is left out, and its box lists untold.
                Some(_) if waiting.is_empty() => continue,
                Some(first) => first.clone(),
                None => match Animation::from_section(number, section, &mut problems) {
                    Some(animation) => animation,
                    None => {
                        waiting.push(number);
                        continue;
                    }
                },
            };
            for waiting_number in waiting.drain(..) {
                kept.entry(waiting_number).or_insert_with(|| {
                    let mut taken = found.clone();
                    taken.number = waiting_number;
                    taken
                });
            }
            kept.entry(number).or_insert(found);
        }
        Self {
            animations: kept.into_values().collect(),
            problems,
        }
    }

    /// The problems of its box lists, each a list or a line read otherwise than as written.
    pub fn problems(&self) -> &[ActionProblem] {
        &self.problems
    }

    pub fn get(&self, number: i32) -> Option<&Animation> {
        self.index_of(number).map(|index| &self.animations[index])
    }

    /// Where the action `number` is, to hold on to.
    pub fn index_of(&self, number: i32) -> Option<usize> {
        self.animations
            .binary_search_by_key(&number, |animation| animation.number)
            .ok()
    }

    /// The action at an index [`index_of`](Self::index_of) gave.
    pub fn at(&self, index: usize) -> &Animation {
        &self.animations[index]
    }

    /// The action with the lowest number.
    pub fn lowest(&self) -> Option<&Animation> {
        self.animations.first()
    }

    /// Every action, in order of their numbers.
    pub fn iter(&self) -> impl Iterator<Item = &Animation> {
        self.animations.iter()
    }

    pub fn len(&self) -> usize {
        self.animations.len()
    }

    pub fn is_empty(&self) -> bool {
        self.animations.is_empty()
    }
}
