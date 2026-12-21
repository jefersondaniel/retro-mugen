//! [`MoveCatalogInput`]: everything a [`MoveCatalog`](crate::MoveCatalog) is made from, as plain
//! values that can be handed to a background worker.

use mugen_animations::{Animation, CollisionTable, ElementDuration};
use mugen_commands::CommandList;
use mugen_expressions::ConstKey;
use mugen_states::MoveAnalysis;

use crate::{BodyEdges, CharacterData, Extent};

const HEIGHT: ConstKey = ConstKey::named("size.height");

/// How an element that never ends is written in [`ElementSummary::ticks`].
pub const ELEMENT_NEVER_ENDS: i32 = -1;

/// One element of an action: how long it shows, and where its `Clsn1` boxes reach.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ElementSummary {
    /// [`ELEMENT_NEVER_ENDS`] for one that stays.
    pub ticks: i32,
    /// Around its attack boxes, in game units. `None` when it has none.
    pub attack: Option<Extent>,
}

/// An action a state starts, as far as planning a move needs it.
#[derive(Clone, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ActionSummary {
    pub number: i32,
    pub elements: Vec<ElementSummary>,
}

impl ActionSummary {
    /// The tick, from the action's start, that the element at `index` shows on.
    pub fn start_of(&self, index: usize) -> i32 {
        let before = self.elements.iter().take(index);
        before.map(|element| element.ticks.max(0)).sum()
    }

    /// How long it takes to show once. `None` when an element never ends.
    pub fn total_ticks(&self) -> Option<i32> {
        let mut total = 0;
        for element in &self.elements {
            if element.ticks == ELEMENT_NEVER_ENDS {
                return None;
            }
            total += element.ticks;
        }
        Some(total)
    }
}

/// What a move catalog is made from. Nothing in it points anywhere: it is a copy, so whoever
/// builds the catalog can do it away from the game, and the same input always gives the same
/// catalog.
#[derive(Clone, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MoveCatalogInput {
    pub commands: CommandList,
    pub analysis: MoveAnalysis,
    /// The actions the analysed states start, in order of their numbers.
    pub actions: Vec<ActionSummary>,
    /// Game units per unit of the character's coordinates.
    pub scale: f32,
    /// `GameWidth`: what the fight's units are measured against.
    pub game_width: u32,
    /// How tall the character stands, in game units.
    pub body_height: i32,
    /// How far its body reaches from its axis standing, in game units, as `P2BodyDist`
    /// counts it. `None` where its states set a width of their own.
    pub body_edges: Option<BodyEdges>,
}

impl MoveCatalogInput {
    /// What `character`'s catalog is made from. It takes the move analysis out of the
    /// character's states, which keep nothing of it, so a character gives this once.
    pub fn of(character: &mut CharacterData, game_width: u32) -> Self {
        let analysis = character.states.take_move_analysis();
        let scale = character.local_scale_in(game_width).factor();
        let mut numbers: Vec<i32> = analysis.states.iter().filter_map(|state| state.animation).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let actions = numbers
            .into_iter()
            .filter_map(|number| {
                let index = character.animations.index_of(number)?;
                let animation = character.animations.at(index);
                Some(summary_of(animation, &character.collision, index))
            })
            .collect();
        let height = character.constants.value(HEIGHT);
        // What a width set by a state adds isn't in the constants.
        let in_game_units = |length: i32| (length as f32 * scale).round() as i32;
        let body_edges = (!analysis.sets_its_width).then(|| BodyEdges {
            front: in_game_units(character.constants.ground_front),
            back: in_game_units(character.constants.ground_back),
        });
        Self {
            commands: character.commands.clone(),
            analysis,
            actions,
            scale,
            game_width,
            body_height: (height * character.size.scale.y * scale) as i32,
            body_edges,
        }
    }

    /// The summary of action `number`, when a state starts it.
    pub fn action(&self, number: i32) -> Option<&ActionSummary> {
        let index = self
            .actions
            .binary_search_by_key(&number, |action| action.number)
            .ok()?;
        Some(&self.actions[index])
    }
}

fn summary_of(animation: &Animation, collision: &CollisionTable, animation_index: usize) -> ActionSummary {
    let first = collision.first_element(animation_index);
    let elements = animation.elements().iter().zip(first..).map(|(element, index)| {
        let boxes = collision.element(index);
        ElementSummary {
            ticks: match element.duration {
                ElementDuration::Ticks(ticks) => ticks as i32,
                ElementDuration::Forever => ELEMENT_NEVER_ENDS,
            },
            attack: boxes.has_attack().then_some(Extent {
                back: boxes.attack_bounds.top_left.x,
                front: boxes.attack_bounds.bottom_right.x,
                top: boxes.attack_bounds.top_left.y,
                bottom: boxes.attack_bounds.bottom_right.y,
            }),
        }
    });
    ActionSummary {
        number: animation.number,
        elements: elements.collect(),
    }
}
