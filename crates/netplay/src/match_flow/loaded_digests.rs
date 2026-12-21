//! [`LoadedDigests`]: what a peer loaded for the match, so that the two can tell they hold the
//! same game before tick 0.

use serde::{Deserialize, Serialize};

use crate::match_flow::match_description::EntryDigest;

/// A part of the game a fight is parsed from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum LoadedComponent {
    FirstCharacter,
    SecondCharacter,
    Stage,
    FightScreen,
    Rules,
}

impl LoadedComponent {
    pub const ALL: [LoadedComponent; 5] = [
        LoadedComponent::FirstCharacter,
        LoadedComponent::SecondCharacter,
        LoadedComponent::Stage,
        LoadedComponent::FightScreen,
        LoadedComponent::Rules,
    ];
}

/// The digest of one component, recomputed from the files this match read.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct ComponentDigest {
    pub component: LoadedComponent,
    pub digest: EntryDigest,
}

/// What two peers' loads differ in: a component, or the starting state built from them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum DifferingData {
    Component(LoadedComponent),
    StartingState,
}

/// Each component's digest, each of [`LoadedComponent::ALL`] exactly once, and the digest of the
/// state before tick 0.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct LoadedDigests {
    pub components: Vec<ComponentDigest>,
    pub starting_state: u64,
}

impl LoadedDigests {
    /// What differs between this load and `other`, components first in the order of
    /// [`LoadedComponent::ALL`], then the starting state.
    pub fn first_difference(&self, other: &LoadedDigests) -> Option<DifferingData> {
        LoadedComponent::ALL
            .into_iter()
            .find(|component| self.digest_of(*component) != other.digest_of(*component))
            .map(DifferingData::Component)
            .or_else(|| (self.starting_state != other.starting_state).then_some(DifferingData::StartingState))
    }

    pub fn digest_of(&self, component: LoadedComponent) -> Option<&EntryDigest> {
        self.components
            .iter()
            .find(|entry| entry.component == component)
            .map(|entry| &entry.digest)
    }

    /// Each component exactly once: two peers that both left one out would otherwise pass the
    /// check without having compared it.
    pub(crate) fn is_well_formed(&self) -> bool {
        self.components.len() == LoadedComponent::ALL.len()
            && LoadedComponent::ALL.iter().all(|component| {
                self.components
                    .iter()
                    .filter(|entry| entry.component == *component)
                    .count()
                    == 1
            })
    }
}
