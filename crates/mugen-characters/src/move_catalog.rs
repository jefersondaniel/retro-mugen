//! [`MoveCatalog`]: every move of a character that buttons can enter, and what each of its
//! attacking states does, worked out once from its files.
//!
//! A catalog never changes once a fight has it, and is shared by every player of the character.
//! As [`MoveCatalog::build`] makes it, a plain function of a [`MoveCatalogInput`] that comes out
//! the same on a background worker or on the spot, it says what the files say and no more.
//! What a rehearsal then measured of the character goes in with
//! [`MoveCatalog::take_measurements`], before any fight, in the place of what the files left
//! unsaid or got wrong. What neither tells, a fight finds out by trying moves.

use std::hash::{Hash, Hasher};

use mugen_commands::{CommandList, CommandNeed, RecipeFrame};
use mugen_states::StateRange;

use crate::move_catalog_builder::CatalogBuilder;
use crate::probed_moves::{PressTemplate, TemplateWay};
use crate::stable_hasher::StableHasher;
use crate::{
    AttackProfile, BodyEdges, FallThroughs, GroundPace, LastPressAlone, Mobility, MoveCatalogInput, MoveMeasurements,
    MoveMode, MoveProfile, MoveWay, PressEntry, PressSlice, RecoveryRoute, ShotPath, UnreachedMove,
};

/// What of a character's commands made it into its catalog, and what didn't, for whoever wants
/// to know how much of a character the computer can play.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CatalogCoverage {
    /// Changes of state that a command leads to, as its state code writes them.
    pub command_transitions: u32,
    /// Those left out because the state they lead to is worked out as the fight runs.
    pub unknown_destinations: u32,
    /// Sets of commands left out because no buttons were found that enter them.
    pub without_recipe: u32,
    /// Ways of making a move whose triggers ask for something that couldn't be read.
    pub unproven_ways: u32,
    /// Controllers that ask whether the computer plays: the character's own decisions, which
    /// no fight runs.
    pub controllers_asking_who_plays: u32,
}

/// Where the names of the commands a move asks to be true are among the catalog's.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct NamesOfMove {
    pub first: u32,
    pub count: u16,
}

/// Every move of a character, and what its attacking states do.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MoveCatalog {
    pub(crate) moves: Vec<MoveProfile>,
    pub(crate) ways: Vec<MoveWay>,
    pub(crate) ranges: Vec<StateRange>,
    pub(crate) frames: Vec<RecipeFrame>,
    /// In order of their states' numbers.
    pub(crate) attacks: Vec<AttackProfile>,
    /// What a guard of each attack's first `HitDef` does, in order of the attacks' states, where
    /// its files write it as numbers. No part of the digest.
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) guard_holds: Vec<crate::GuardHold>,
    /// What a hit of each attack's first `HitDef` does, in order of the attacks' states, where
    /// its files write it as numbers. No part of the digest.
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) hit_holds: Vec<crate::HitHold>,
    pub(crate) coverage: CatalogCoverage,
    /// The moves that hit nothing and whose files hint at a condition that outlasts them, by
    /// their places: what a rehearsal looks into first for modes.
    pub(crate) lasting_hints: Vec<u16>,
    /// What a rehearsal measured of the character. Nothing, until one did.
    pub(crate) measurements: MoveMeasurements,
    // What is worked out of the measurements once, where they are taken in, for a reader
    // that asks on every tick. No part of the digest: the measurements are.
    /// How fast a player of the character gets nearer or away at most
    /// ([`MoveCatalog::ground_pace`]).
    pub(crate) ground_pace: Option<GroundPace>,
    /// What the jump-in rehearsal measured. No part of the digest.
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) jump_ins: crate::jump_in_facts::JumpInFacts,
    /// What the landing rehearsal measured. No part of the digest.
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) landing: crate::landing_facts::LandingFacts,
    /// A bit for each move, by its place: whether it is made only in a mode. Worked out from
    /// the measurements, so no part of the digest by itself.
    pub(crate) only_in_a_mode: Vec<u64>,
    /// How the character gets out of a fall. Read from the same files as its moves, and no
    /// part of the digest: a digest names a character's moves, and what a rehearsal measures
    /// of them starts from it, so it is what it was before routes were read.
    pub(crate) recovery: RecoveryRoute,
    /// The states that fire only projectiles whose files write their whole course as numbers
    /// from their player, and make no helper, in order of their numbers. Read from the same
    /// files as its moves and no part of the digest, as the route out of a fall isn't: what a
    /// rehearsal makes of it is in the measurements, which are.
    pub(crate) firing_as_written: Vec<i32>,
    /// What each move's press meets in the negative states, by the move's place, laid out in
    /// `press_entries`, whose ways are `entry_ways` with their states in `entry_ranges`. Read
    /// from the same files as its moves and no part of the digest, as the route out of a fall
    /// isn't.
    pub(crate) presses: Vec<PressSlice>,
    /// By move, what a press of its buttons comes out as where its own entries don't pass.
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) fall_throughs: Vec<FallThroughs>,
    /// The same for the last frame of each move's buttons going in by itself, by the move's
    /// place, as hands that get its motion wrong press it: none for a move of one frame, or one
    /// found by pressing buttons ([`MoveCatalog::last_press_alone_makes`]).
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) last_presses_alone: Vec<Option<LastPressAlone>>,
    pub(crate) press_entries: Vec<PressEntry>,
    pub(crate) entry_ways: Vec<MoveWay>,
    pub(crate) entry_ranges: Vec<StateRange>,
    /// How far its body reaches from its axis, as `P2BodyDist` counts it. No part of the
    /// digest either.
    pub(crate) body_edges: Option<BodyEdges>,
    /// The entries its own press markers feed. No part of the digest.
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) own_markers: crate::own_markers::OwnMarkers,
    /// The changes of state of the negative states no buttons could be read to make, laid out
    /// as moves with no frames, their ways in `unreached_ways` with their states in
    /// `unreached_ranges`; and every controller of the negative states that can change what an
    /// entry reads, laid out once for any press in `press_templates`, with its ways, their
    /// commands and their states. Only for a character that keeps motions as steps in
    /// explods, and no part of the digest, as the route out of a fall isn't: what buttons find
    /// of them is in the measurements, which are.
    pub(crate) unreached: Vec<UnreachedMove>,
    pub(crate) unreached_ways: Vec<MoveWay>,
    pub(crate) unreached_ranges: Vec<StateRange>,
    pub(crate) press_templates: Vec<PressTemplate>,
    pub(crate) template_ways: Vec<TemplateWay>,
    pub(crate) template_needs: Vec<CommandNeed>,
    pub(crate) template_ranges: Vec<StateRange>,
    /// How many of the last moves were found by pressing buttons.
    pub(crate) probed_moves: u16,
    /// The character's commands, and for each move made of them, by its place, which of their
    /// names its triggers ask to be true together, laid out in `command_names`: what tells,
    /// by the commands' own reading, whether buttons held would enter a move. Read from the
    /// same files as its moves and no part of the digest, as the route out of a fall isn't. A
    /// move found by pressing buttons has none.
    pub(crate) commands: CommandList,
    pub(crate) names_of_moves: Vec<NamesOfMove>,
    pub(crate) command_names: Vec<u16>,
    /// The tests of its own character's variables whose writes depend on who plays that its ways
    /// make, at most [`MOST_ROLE_TESTS`](crate::MOST_ROLE_TESTS); and
    /// what its ways ask that only the fight answers, each condition once, with what they ask of
    /// the opponent's state laid out in `opponent_conditions` and `condition_ranges`. What a way
    /// names here is part of the digest with the way.
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) role_tests: Vec<mugen_states::VariableTest>,
    /// The tests of how many helpers or projectiles of its own its player has out that its ways
    /// make, at most [`MOST_COUNT_TESTS`](crate::MOST_COUNT_TESTS).
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) count_tests: Vec<mugen_states::CountTest>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) way_conditions: Vec<crate::WayCondition>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) opponent_conditions: Vec<crate::OpponentCondition>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) condition_ranges: Vec<StateRange>,
    /// The states its ways ask the opponent to be in that are its own, for a rehearsal to
    /// measure as finishing windows ([`MoveCatalog::window_candidates`]). Worked out from its
    /// ways' conditions and its states, and no part of the digest by itself: what a rehearsal
    /// measures of them is in the measurements, which are.
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) window_candidates: Vec<i32>,
    /// What the ways of each of its moves ask at the least, read before them. Worked out from
    /// the ways, so no part of the digest.
    pub(crate) way_columns: crate::WayColumns,
    /// What each of its moves' buttons are, beside the others'. Worked out from the frames, so
    /// no part of the digest.
    pub(crate) button_columns: crate::ButtonColumns,
    /// What its moves and what was measured of them hash to, the same on every host.
    pub(crate) digest: u64,
}

impl MoveCatalog {
    /// The catalog of a character with nothing to enter: it can walk, jump and guard.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Works a catalog out. The same input gives the same catalog, wherever this runs.
    pub fn build(input: &MoveCatalogInput) -> Self {
        Self::finished(CatalogBuilder::new(input).build(), input)
    }

    /// The same, every press laid out with entries of -3 and -2 of its own, none shared.
    #[cfg(test)]
    pub(crate) fn build_with_runs_of_their_own(input: &MoveCatalogInput) -> Self {
        Self::finished(CatalogBuilder::new(input).with_runs_of_their_own().build(), input)
    }

    /// `catalog`, built from `input`, with what is worked out of it once it is whole.
    fn finished(mut catalog: Self, input: &MoveCatalogInput) -> Self {
        catalog.window_candidates = crate::finishing_windows::window_candidates_of(&catalog, &input.analysis);
        catalog.digest = catalog.hash_of_contents();
        catalog.ground_pace = catalog.work_out_ground_pace();
        catalog
    }

    /// Every move, in the order its state code writes them. A move's place here is its number.
    pub fn moves(&self) -> &[MoveProfile] {
        &self.moves
    }

    /// What to hold, frame after frame, to enter `profile`.
    #[inline]
    pub fn frames_of(&self, profile: &MoveProfile) -> &[RecipeFrame] {
        let first = profile.first_frame as usize;
        &self.frames[first..first + profile.frame_count as usize]
    }

    /// The character's commands, as its files write them.
    pub fn commands(&self) -> &CommandList {
        &self.commands
    }

    /// The names of [`commands`](Self::commands) that the triggers of the move at `index` ask
    /// to be true, all at once, for it to be entered: what its buttons are worked out from.
    /// Those asked to be false aren't among them. None for a move found by pressing buttons,
    /// which no command of the files names.
    pub fn command_names_of(&self, index: u16) -> &[u16] {
        let Some(names) = self.names_of_moves.get(index as usize) else {
            return &[];
        };
        let first = names.first as usize;
        &self.command_names[first..first + names.count as usize]
    }

    /// The ways `profile`'s triggers pass, any of which is enough.
    #[inline]
    pub fn ways_of(&self, profile: &MoveProfile) -> &[MoveWay] {
        let first = profile.first_way as usize;
        &self.ways[first..first + profile.way_count as usize]
    }

    /// Whether what `profile` needs or costs of its player's power couldn't all be read: it is
    /// unknown, not what was read.
    pub fn power_is_unread(&self, profile: &MoveProfile) -> bool {
        profile.power_unread || self.power_need_is_unread(profile)
    }

    /// Whether what `profile`'s triggers ask of its player's power, to enter it, couldn't all
    /// be read. What its state adds or sets once entered isn't asked to enter it.
    pub fn power_need_is_unread(&self, profile: &MoveProfile) -> bool {
        self.ways_of(profile).iter().any(|way| way.power_unread)
    }

    /// What the ways of each move ask at the least, by the move's place: what rules a move out
    /// before its ways are read.
    pub fn way_columns(&self) -> &crate::WayColumns {
        &self.way_columns
    }

    /// What each move's buttons are beside the others', by the move's place: what tells which
    /// other moves a move's buttons are also the buttons of, without reading every move.
    pub fn button_columns(&self) -> &crate::ButtonColumns {
        &self.button_columns
    }

    /// What `profile`'s state hits with, when it hits.
    #[inline]
    pub fn attack_of(&self, profile: &MoveProfile) -> Option<&AttackProfile> {
        profile.attack.map(|index| &self.attacks[index as usize])
    }

    /// What a player seen in state `number` of this character can hit with, when the state
    /// attacks.
    pub fn attack_in_state(&self, number: i32) -> Option<&AttackProfile> {
        let index = self.attacks.binary_search_by_key(&number, |attack| attack.state).ok()?;
        Some(&self.attacks[index])
    }

    /// What a guard of the attack of `state` does, where its files say.
    pub fn guard_hold_of(&self, state: i32) -> Option<crate::GuardHold> {
        self.guard_holds.iter().find(|hold| hold.state == state).copied()
    }

    /// What a hit of the attack in `state` does to whoever it hits on the ground, where its files
    /// write it as numbers and it is one hold whichever of its hits landed. The holds are kept
    /// in the order of their states, one a state, and looked up by halves.
    pub fn hit_hold_of(&self, state: i32) -> Option<crate::HitHold> {
        let index = self.hit_holds.binary_search_by_key(&state, |hold| hold.state).ok()?;
        Some(self.hit_holds[index])
    }

    /// Every state that attacks, in order of their numbers.
    pub fn attacks(&self) -> &[AttackProfile] {
        &self.attacks
    }

    /// Whether `way` can be made from state `number`, as far as the states it names go.
    #[inline]
    pub fn way_allows_state(&self, way: &MoveWay, number: i32) -> bool {
        let first = way.first_range as usize;
        let allowed = &self.ranges[first..first + way.allowed_count as usize];
        let refused_from = first + way.allowed_count as usize;
        let refused = &self.ranges[refused_from..refused_from + way.refused_count as usize];
        let is_allowed = allowed.is_empty() || allowed.iter().any(|range| range.contains(number));
        is_allowed && !refused.iter().any(|range| range.contains(number))
    }

    pub fn coverage(&self) -> CatalogCoverage {
        self.coverage
    }

    /// What the jump-in rehearsal measured.
    pub fn jump_ins(&self) -> &crate::jump_in_facts::JumpInFacts {
        &self.jump_ins
    }

    /// Keeps what the jump-in rehearsal measured.
    pub fn set_jump_ins(&mut self, jump_ins: crate::jump_in_facts::JumpInFacts) {
        self.jump_ins = jump_ins;
    }

    /// What the landing rehearsal measured.
    pub fn landing(&self) -> &crate::landing_facts::LandingFacts {
        &self.landing
    }

    /// Keeps what the landing rehearsal measured.
    pub fn set_landing(&mut self, landing: crate::landing_facts::LandingFacts) {
        self.landing = landing;
    }

    /// How the character gets about, as far as a rehearsal measured it.
    pub fn mobility(&self) -> &Mobility {
        &self.measurements.mobility
    }

    /// Everything a rehearsal measured of the character: what went into the attacks above, and
    /// what has no place there.
    pub fn measurements(&self) -> &MoveMeasurements {
        &self.measurements
    }

    /// The lasting conditions a rehearsal saw the character's moves leave it in. None, until
    /// one did.
    pub fn modes(&self) -> &[MoveMode] {
        &self.measurements.modes
    }

    /// Which of its modes a player of the character shows, in `state` of its own and with
    /// these variables: the place of the first that does. `None` for the plain condition.
    pub fn mode_shown(&self, state: i32, variables: &[i32], float_variables: &[f32]) -> Option<u8> {
        let shows = |mode: &MoveMode| mode.sign.shows(state, variables, float_variables);
        self.modes().iter().position(shows).map(|place| place as u8)
    }

    /// Which of its modes someone watching a player of the character in `state` of its own
    /// can tell it is in: only one told by its states.
    pub fn mode_seen_in_state(&self, state: i32) -> Option<u8> {
        let shows = |mode: &MoveMode| mode.sign.shows_in_state(state);
        self.modes().iter().position(shows).map(|place| place as u8)
    }

    /// Whether the move at `index` is made only in a mode: a rehearsal saw it come out in
    /// one, and not come out otherwise.
    pub fn is_made_only_in_a_mode(&self, index: u16) -> bool {
        let word = self.only_in_a_mode.get(index as usize / u64::BITS as usize);
        word.is_some_and(|word| word >> (index as u32 % u64::BITS) & 1 == 1)
    }

    /// How the character gets back on its feet out of a fall, as far as its files spell it
    /// out. No way at all, for most characters' own mechanics and for a catalog with nothing
    /// in it.
    pub fn recovery(&self) -> &RecoveryRoute {
        &self.recovery
    }

    /// Whether state `number` fires projectiles, every one of which goes where its files write
    /// whatever the fight: where it starts, how it moves, what it shows and when it ends are
    /// numbers counted from its player, and it is fired at a time of the state its triggers
    /// say and on nothing else. And it makes no helper, whose states may aim, follow the
    /// opponent or go by a variable. What can't be told from the files: whether something the
    /// fight changes, a variable read in another state, leads to the state at all.
    pub fn fires_as_written(&self, number: i32) -> bool {
        self.firing_as_written.binary_search(&number).is_ok()
    }

    /// Where what the attacking state `number` sent out went, as a rehearsal followed it, and
    /// the path's place among the character's: none, for a state that sent out nothing or
    /// wasn't rehearsed.
    pub fn shot_path(&self, number: i32) -> Option<(u16, &ShotPath)> {
        self.measurements.path_in_state(number)
    }

    /// The moves that hit nothing and whose files hint at a condition that outlasts them, by
    /// their places, in order.
    pub fn lasting_hints(&self) -> &[u16] {
        &self.lasting_hints
    }

    /// How fast a player of the character was measured to get nearer or away at most. `None`
    /// until a rehearsal measured how it walks.
    pub fn ground_pace(&self) -> Option<GroundPace> {
        self.ground_pace
    }

    /// What the catalog hashes to: the same for the same catalog on every host, and different,
    /// as near as makes no difference, for any other.
    pub fn digest(&self) -> u64 {
        self.digest
    }

    pub(crate) fn hash_of_contents(&self) -> u64 {
        let mut hasher = StableHasher::default();
        self.moves.hash(&mut hasher);
        self.ways.hash(&mut hasher);
        self.ranges.hash(&mut hasher);
        self.frames.hash(&mut hasher);
        self.attacks.hash(&mut hasher);
        self.coverage.hash(&mut hasher);
        self.lasting_hints.hash(&mut hasher);
        self.measurements.hash(&mut hasher);
        // What the ways' conditions name, where any does: as nothing else, for a catalog
        // whose ways ask nothing of the fight.
        if !self.way_conditions.is_empty() {
            self.role_tests.hash(&mut hasher);
            self.count_tests.hash(&mut hasher);
            self.way_conditions.hash(&mut hasher);
            self.opponent_conditions.hash(&mut hasher);
            self.condition_ranges.hash(&mut hasher);
        }
        hasher.finish()
    }
}
