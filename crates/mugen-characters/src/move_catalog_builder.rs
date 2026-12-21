//! Works a [`MoveCatalog`] out of a [`MoveCatalogInput`].
//!
//! Each state that hits gets an [`AttackProfile`]: when its `HitDef` fires is joined with the
//! action it shows, whose `Clsn1` boxes say when and where it reaches. Then each change of state
//! a command leads to becomes a [`MoveProfile`], once buttons are found that enter its commands.

use mugen_commands::{CommandNeed, HeldBefore, InputRecipe, LeadIn, RecipeFrame};
use mugen_expressions::{HitAttributes, MoveType, StateType};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_states::{
    CountTest, HitFlags, HitSummary, NegativeStateController, OpponentStateCondition, ProjectileSummary, Requirements,
    StateRange, StateSummary, StateTypes, Timing, VariableTest,
};

use crate::move_catalog::{CatalogCoverage, NamesOfMove};
use crate::move_catalog_input::ELEMENT_NEVER_ENDS;
use crate::press_entries::{OnThePress, MINUS_ONE};
use crate::probed_moves::{PressTemplate, TemplateWay};
use crate::recovery_route::{AIR_RECOVERY_STATE, FALLING_STATE, GROUND_RECOVERY_STATE};
use crate::{
    ActionSummary, AttackKind, AttackLevel, AttackProfile, CountTestsHeld, Extent, FallThroughs, Known, LastPressAlone,
    MoveCatalog, MoveCatalogInput, MoveProfile, MoveRole, MoveWay, OpponentCondition, Postures, PressEntry, PressSlice,
    RecoveryRoute, RecoveryWay, RoleTestsHeld, Stance, UnreachedMove, WayCondition, WaysRead, MOST_COUNT_TESTS,
    MOST_ROLE_TESTS,
};

/// Standing friction for the guard's slide, as the stock character's constants have it.
const STOCK_STAND_FRICTION: f32 = 0.85;

/// The states the common state file runs and hops back in, as 1.1 documents them.
const RUN_FORWARD_STATE: i32 = 100;
const HOP_BACK_STATE: i32 = 105;

/// How many states are followed from the one a command leads to, looking for the one that hits:
/// a move often starts in one state and strikes in the next.
const MOST_STATES_FOLLOWED: usize = 3;

/// What an attack is taken to be until a fight shows otherwise, when its files don't say: slow
/// enough and short enough that it is never preferred for what isn't known of it. A state
/// whose files say when it is over is never taken to hit later than that.
const UNKNOWN_STARTUP: i32 = 10;
const UNKNOWN_ACTIVE: i32 = 3;
const UNKNOWN_DURATION: i32 = 40;
/// An unknown reach, in the units of a game 320 wide, which is what [`REFERENCE_GAME_WIDTH`]
/// scales to the game's.
const UNKNOWN_REACH_FRONT: f32 = 40.0;
const UNKNOWN_REACH_TOP: f32 = -60.0;
const REFERENCE_GAME_WIDTH: f32 = 320.0;
/// How long an element that never ends is taken to hit for.
const NEVER_ENDING_ACTIVE: i32 = 60;
/// A startup up to this many ticks makes a normal attack a poke.
const POKE_STARTUP: i32 = 6;
/// What a projectile's speed is kept in: sixteenths of a game unit a tick.
const SPEED_FRACTION: f32 = 16.0;

/// The bits of [`HitAttributes::kinds`]: three kinds in each of three levels.
const KINDS_PER_LEVEL: u16 = 3;
const THROW_KINDS: u16 = 0b010_010_010;
const LEVEL_KINDS: u16 = 0b111;

/// A move before it is laid out flat: the state a set of commands leads to, and every way.
struct Draft {
    state: i32,
    needs: Vec<CommandNeed>,
    ways: Vec<Requirements>,
}

/// A draft with the buttons found for it.
struct Entered {
    state: i32,
    needs: Vec<CommandNeed>,
    ways: Vec<Requirements>,
    recipe: InputRecipe,
    /// Every way of it asks its commands of a helper.
    heard_only: bool,
}

pub(crate) struct CatalogBuilder<'a> {
    input: &'a MoveCatalogInput,
    catalog: MoveCatalog,
    /// What each of the catalog's way conditions asks of the opponent's state, as read: what a
    /// condition laid out once is told the same as another by.
    opponent_asked: Vec<Vec<OpponentStateCondition>>,
    /// By the catalog's press entries, whether the press laid out meets it through a command
    /// of its own: one of the entry's ways asks for a command the press makes, and every
    /// command it asks for holds. What a fall-through is told by ([`FallThroughs`]).
    entries_met_by_a_command: Vec<bool>,
    /// The entries of -3 and -2 the last press laid out met, which the next one shares where
    /// it meets the same.
    last_run_before_minus_one: Option<EntryRun>,
    /// Presses share the entries of -3 and -2 they meet alike: always, but in the tests that
    /// hold the readings of shared entries to those of entries each press has of its own.
    shares_runs: bool,
}

/// Where some of the catalog's press entries are, one after another, and how many.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct EntryRun {
    first: u32,
    count: u16,
}

impl<'a> CatalogBuilder<'a> {
    pub fn new(input: &'a MoveCatalogInput) -> Self {
        Self {
            input,
            catalog: MoveCatalog {
                commands: input.commands.clone(),
                ..MoveCatalog::empty()
            },
            opponent_asked: Vec::new(),
            entries_met_by_a_command: Vec::new(),
            last_run_before_minus_one: None,
            shares_runs: true,
        }
    }

    /// Has every press laid out with entries of -3 and -2 of its own.
    #[cfg(test)]
    pub fn with_runs_of_their_own(mut self) -> Self {
        self.shares_runs = false;
        self
    }

    pub fn build(mut self) -> MoveCatalog {
        self.catalog.role_tests = self.role_tests();
        self.catalog.count_tests = self.count_tests();
        self.add_attacks();
        let drafts = self.drafts();
        let entered: Vec<Entered> = drafts.iter().filter_map(|draft| self.entered(draft)).collect();
        let mut added = Vec::new();
        for (place, draft) in entered.iter().enumerate() {
            if !asks_more_than_another(&entered, place) {
                self.add_move(draft);
                added.push(draft);
            }
        }
        for draft in &added {
            self.add_press(draft, &added);
        }
        if self.input.analysis.reads_motions_in_explods() {
            self.add_unreached();
            self.add_press_templates(&added);
        }
        self.catalog.body_edges = self.input.body_edges;
        let scale = self.input.scale;
        self.catalog.own_markers = crate::own_markers::OwnMarkers::read(
            &self.input.analysis.markers,
            &self.catalog.commands,
            &self.catalog.moves,
            |way, ranges| lay_out(way, scale, ranges),
        );
        self.catalog.lasting_hints = self.lasting_hints();
        self.catalog.recovery = self.recovery_route();
        self.catalog.firing_as_written = self.firing_as_written();
        self.catalog.coverage = CatalogCoverage {
            command_transitions: self.input.analysis.transitions.len() as u32,
            controllers_asking_who_plays: self.input.analysis.controllers_asking_who_plays,
            ..self.catalog.coverage
        };
        self.catalog.way_columns = crate::WayColumns::of(&self.catalog);
        self.catalog.button_columns = crate::ButtonColumns::of(&self.catalog);
        self.catalog
    }

    /// An attack for every state that hits or fires, then for every state a command leads to
    /// that goes on to one, in order of their numbers. For a character that keeps motions as
    /// steps in explods, the states its unreached entries lead to are followed too, for buttons
    /// pressed may find them.
    fn add_attacks(&mut self) {
        let analysis = &self.input.analysis;
        let mut attacks: Vec<AttackProfile> = analysis
            .states
            .iter()
            .filter_map(|state| self.attack_of(state))
            .collect();
        let unreached = analysis
            .reads_motions_in_explods()
            .then_some(&analysis.unreached)
            .into_iter()
            .flatten()
            .map(|entry| Some(entry.destination));
        let destinations = analysis.transitions.iter().map(|transition| transition.destination);
        for destination in destinations.chain(unreached) {
            let Some(destination) = destination else {
                continue;
            };
            if attacks.iter().any(|attack| attack.state == destination) {
                continue;
            }
            attacks.extend(self.attack_after(destination, &attacks));
        }
        attacks.sort_by_key(|attack| attack.state);
        attacks.dedup_by_key(|attack| attack.state);
        // The guard numbers of each attack's first `HitDef`: its own state's,
        // or the first state it goes on to that has one.
        let mut holds = Vec::new();
        let mut hit_holds = Vec::new();
        for attack in &attacks {
            let mut state = analysis.state(attack.state);
            for _ in 0..=MOST_STATES_FOLLOWED {
                let Some(here) = state else {
                    break;
                };
                if let Some(hit) = here.hits.first() {
                    if let Some(hold) = self.guard_hold(attack.state, hit) {
                        holds.push(hold);
                    }
                    if let Some(hold) = hit_hold(attack.state, &here.hits) {
                        hit_holds.push(hold);
                    }
                    break;
                }
                let next = here
                    .exits
                    .iter()
                    .find(|exit| {
                        !exit.by_command && exit.destination.is_some_and(|next| next > 0 && next != here.number)
                    })
                    .and_then(|exit| exit.destination);
                state = next.and_then(|next| analysis.state(next));
            }
        }
        self.catalog.guard_holds = holds;
        // In the attacks' order, which is by their states': looked up by halves.
        self.catalog.hit_holds = hit_holds;
        self.catalog.attacks = attacks;
    }

    /// What a guard of `hit`, the first of the attack in `state`, does, when every number of it
    /// is written.
    fn guard_hold(&self, state: i32, hit: &HitSummary) -> Option<crate::GuardHold> {
        let [attacker, guarder] = hit.guard_pause;
        let control = hit.guard_control_time?.min(hit.guard_hit_time?);
        // The guard's slide holds its push for the slide's ticks, slowed by standing friction each
        // tick (the stock character's, 0.85: the builder doesn't read constants).
        let slide = hit.guard_slide_time?.max(0.0) as i32;
        let push = hit.guard_velocity?.abs() * slid_over(slide) * self.input.scale;
        Some(crate::GuardHold {
            state,
            attacker_pause: attacker? as i32,
            guarder_pause: guarder? as i32,
            guarder_free: control as i32,
            push: push.round() as i32,
        })
    }

    /// What `state` itself hits with: its `HitDef`s first, else what it fires, else a helper
    /// of its own that hits.
    fn attack_of(&self, state: &StateSummary) -> Option<AttackProfile> {
        let action = state.animation.and_then(|number| self.input.action(number));
        let duration = duration_of(state, action);
        if !state.hits.is_empty() {
            return Some(self.strike(state, action, duration));
        }
        if let Some(projectile) = state.projectiles.first() {
            return Some(self.fired(state.number, projectile, duration));
        }
        let helper = state
            .helper_states
            .iter()
            .filter_map(|number| self.input.analysis.state(*number))
            .find(|helper| !helper.hits.is_empty() || !helper.projectiles.is_empty())?;
        // What a helper hits with is the helper's to say, and where it is nobody's: only that
        // the state attacks from a distance is known.
        let hit = helper.hits.first();
        let mut profile = self.unknown_attack(state.number, AttackKind::Projectile, duration);
        if let Some(hit) = hit {
            profile.level = level_of(hit.attributes);
            profile.guarded_by = postures_of(hit.guard_flags);
            profile.hits = postures_of(hit.hit_flags);
            profile.damage = hit.damage.unwrap_or_default();
            profile.guard_damage = hit.guard_damage.unwrap_or_default();
            // Nothing taken isn't a number to go by: it says what takes it is elsewhere.
            profile.known.damage = hit.damage.is_some_and(|damage| damage > 0);
            profile.known.guard = true;
        }
        Some(profile)
    }

    /// The states that fire projectiles that all fly as their files write them, and make no
    /// helper, in order of their numbers: what a path measured of them is theirs whatever the
    /// fight ([`MoveCatalog::fires_as_written`]).
    fn firing_as_written(&self) -> Vec<i32> {
        let mut states: Vec<i32> = (self.input.analysis.states.iter())
            .filter(|state| state.helper_states.is_empty() && !state.projectiles.is_empty())
            .filter(|state| state.projectiles.iter().all(|projectile| projectile.flies_as_written))
            .map(|state| state.number)
            .collect();
        states.sort_unstable();
        states.dedup();
        states
    }

    /// The attack of a state that doesn't hit itself but goes on, by itself, to one that does:
    /// that attack, later by the time it takes to get there.
    fn attack_after(&self, number: i32, attacks: &[AttackProfile]) -> Option<AttackProfile> {
        let analysis = &self.input.analysis;
        let mut state = analysis.state(number)?;
        let mut ticks_before = 0;
        let mut exact = true;
        for _ in 0..MOST_STATES_FOLLOWED {
            let action = state.animation.and_then(|number| self.input.action(number));
            let length = duration_of(state, action);
            let next = state
                .exits
                .iter()
                .find(|exit| !exit.by_command && exit.destination.is_some_and(|next| next > 0 && next != state.number))?
                .destination?;
            ticks_before += length.ticks;
            exact &= length.read;
            if let Some(attack) = attacks.iter().find(|attack| attack.state == next) {
                return Some(AttackProfile {
                    state: number,
                    startup: attack.startup + ticks_before,
                    duration: attack.duration + ticks_before,
                    known: Known {
                        startup: attack.known.startup && exact,
                        duration: attack.known.duration && exact,
                        ..attack.known
                    },
                    length_varies: attack.length_varies || length.varies,
                    ..*attack
                });
            }
            state = analysis.state(next)?;
        }
        None
    }

    /// An attack made of `HitDef`s: when the first fires and the action shows `Clsn1` is when
    /// it starts to hit, and the boxes from then on are where.
    fn strike(&self, state: &StateSummary, action: Option<&ActionSummary>, duration: Length) -> AttackProfile {
        let first = &state.hits[0];
        let kind = if first.attributes.kinds & THROW_KINDS != 0 {
            AttackKind::Throw
        } else {
            AttackKind::Strike
        };
        let mut profile = self.unknown_attack(state.number, kind, duration);
        profile.level = level_of(first.attributes);
        profile.guarded_by = postures_of(first.guard_flags);
        profile.known.guard = true;
        profile.hits = postures_of(first.hit_flags);
        profile.knocks_down = state.hits.iter().any(|hit| hit.knocks_down);
        let damage = taken_over_the_move(&state.hits, |hit| hit.damage);
        profile.damage = damage.unwrap_or_default();
        profile.guard_damage = taken_over_the_move(&state.hits, |hit| hit.guard_damage).unwrap_or_default();
        // A `HitDef` that takes nothing says what takes it is elsewhere, which isn't knowing
        // it takes nothing; one that may hit again and again takes what its hits that land
        // come to, which the files don't say.
        profile.known.damage = damage.is_some_and(|damage| damage > 0) && !hits_again_and_again(&state.hits);
        if profile.damage == 0 {
            // As a throw's does: the state it sends its player to takes it.
            let held_in = first
                .attacker_state
                .and_then(|number| self.input.analysis.state(number));
            let taken = held_in.map_or(0, |state| state.target_life_taken);
            profile.damage = taken;
            profile.known.damage = taken > 0;
        }
        let Some(action) = action else {
            return profile;
        };
        let earliest = state
            .hits
            .iter()
            .filter_map(|hit| hit_window(hit, action))
            .min_by_key(|window| window.startup);
        if let Some(window) = earliest {
            profile.startup = window.startup;
            profile.active = window.active;
            profile.reach = window.reach;
            profile.farthest_front = window.reach.front;
            profile.known.startup = window.timed;
            profile.known.reach = true;
        }
        profile
    }

    /// An attack that fires a projectile.
    fn fired(&self, state: i32, projectile: &ProjectileSummary, duration: Length) -> AttackProfile {
        let mut profile = self.unknown_attack(state, AttackKind::Projectile, duration);
        profile.level = level_of(projectile.attributes);
        profile.guarded_by = postures_of(projectile.guard_flags);
        profile.known.guard = true;
        profile.hits = postures_of(HitFlags::DEFAULT_HIT);
        if let Timing::AtTime(time) = projectile.when {
            profile.startup = time;
            profile.known.startup = true;
        }
        profile.damage = projectile.damage.unwrap_or_default();
        profile.guard_damage = projectile.guard_damage.unwrap_or_default();
        profile.known.damage = projectile.damage.is_some_and(|damage| damage > 0);
        let speed = projectile.velocity_x.unwrap_or_default() * self.input.scale * SPEED_FRACTION;
        profile.projectile_speed = speed as i32;
        profile
    }

    /// An attack of which only what `duration` says is known.
    fn unknown_attack(&self, state: i32, kind: AttackKind, length: Length) -> AttackProfile {
        let scale = self.input.game_width as f32 / REFERENCE_GAME_WIDTH;
        let ticks = length.ticks;
        // A duration that was read stands, however short: the stand-ins for what wasn't read
        // are cut to fit it. Only one that is itself a guess is kept long enough for them.
        let (startup, active, duration) = if length.read {
            let ticks = ticks.max(0);
            let startup = UNKNOWN_STARTUP.min(ticks);
            (startup, UNKNOWN_ACTIVE.min(ticks - startup), ticks)
        } else {
            (
                UNKNOWN_STARTUP,
                UNKNOWN_ACTIVE,
                ticks.max(UNKNOWN_STARTUP + UNKNOWN_ACTIVE),
            )
        };
        let front = (UNKNOWN_REACH_FRONT * scale) as i32;
        AttackProfile {
            state,
            kind,
            level: AttackLevel::Normal,
            startup,
            active,
            duration,
            reach: Extent {
                back: 0,
                front,
                top: (UNKNOWN_REACH_TOP * scale) as i32,
                bottom: 0,
            },
            farthest_front: front,
            ends_forward: 0,
            projectile_speed: 0,
            damage: 0,
            guard_damage: 0,
            guarded_by: Postures::default(),
            hits: postures_of(HitFlags::DEFAULT_HIT),
            knocks_down: false,
            known: Known {
                duration: length.read,
                ..Known::default()
            },
            length_varies: length.varies,
        }
    }

    /// The moves that hit nothing and whose files hint at a condition that outlasts them: the
    /// state they lead to, or one it goes on to by itself, is one a command's triggers name,
    /// as the state a flight's attacks are made from is, or one that writes a variable, as a
    /// transformation does. A hint only says where to look first: what the character does
    /// there is for a rehearsal to see.
    fn lasting_hints(&self) -> Vec<u16> {
        let analysis = &self.input.analysis;
        // The states a way names one by one. A range of states names a family of moves.
        let mut named: Vec<i32> = analysis
            .transitions
            .iter()
            .flat_map(|transition| &transition.ways)
            .flat_map(|way| &way.in_states)
            .filter(|range| range.low == range.high)
            .map(|range| range.low)
            .collect();
        named.sort_unstable();
        named.dedup();
        let hinted = |first: i32| {
            let mut number = first;
            for _ in 0..=MOST_STATES_FOLLOWED {
                let Some(state) = analysis.state(number) else {
                    return false;
                };
                if state.writes_variables || named.binary_search(&number).is_ok() {
                    return true;
                }
                let next = state
                    .exits
                    .iter()
                    .find(|exit| !exit.by_command && exit.destination.is_some_and(|next| next > 0 && next != number));
                match next.and_then(|exit| exit.destination) {
                    Some(next) => number = next,
                    None => return false,
                }
            }
            false
        };
        let moves = self.catalog.moves.iter().enumerate();
        moves
            .filter(|(_, profile)| profile.role == MoveRole::Utility && hinted(profile.state))
            .map(|(index, _)| index as u16)
            .collect()
    }

    /// How the character gets out of a fall, where its files spell it out (see
    /// [`RecoveryRoute`]): for the ground and for the air, the first command that leads there
    /// from the falling state, in the order the state code writes them.
    fn recovery_route(&mut self) -> RecoveryRoute {
        let input = self.input;
        let analysis = &input.analysis;
        let mut route = RecoveryRoute::default();
        // The falling state is the character's own to define: one that isn't a state of
        // being hit in the air is something else that has its number.
        let falls = analysis.state(FALLING_STATE).is_some_and(|state| {
            state.state_type == Some(StateType::Air) && state.move_type == Some(MoveType::BeingHit)
        });
        if !falls {
            return route;
        }
        for transition in &analysis.transitions {
            let place = match transition.destination {
                Some(GROUND_RECOVERY_STATE) => &mut route.ground,
                Some(AIR_RECOVERY_STATE) => &mut route.air,
                _ => continue,
            };
            if place.is_some() {
                continue;
            }
            let Some(to_state) = transition
                .destination
                .filter(|number| self.recovers_for_nothing(*number))
            else {
                continue;
            };
            let found = (transition.ways.iter()).find_map(|way| Some((way, self.recovery_frames(way)?)));
            let Some((way, frames)) = found else {
                continue;
            };
            let condition = self.condition_of(way);
            *place = Some(RecoveryWay {
                from_state: FALLING_STATE,
                to_state,
                frames,
                condition,
            });
        }
        route
    }

    /// Whether state `number` is one the character's files define as a state in the air that
    /// takes no power to enter: what the common states of recovering from a fall are.
    fn recovers_for_nothing(&self, number: i32) -> bool {
        self.input
            .analysis
            .state(number)
            .is_some_and(|state| state.state_type == Some(StateType::Air) && state.power_add.unwrap_or_default() >= 0)
    }

    /// What to hold for `way`, when it is a way out of the falling state: its triggers name
    /// that state among those it passes in, as every way written in the state itself does;
    /// it asks for a command of its player's own, and for no power. `None` for any other
    /// way, and when no buttons are found. A way that names no state passes anywhere, and is
    /// nothing a fall is known to be left by.
    fn recovery_frames(&self, way: &Requirements) -> Option<Vec<RecipeFrame>> {
        let from_the_fall = way.in_states.iter().any(|range| range.contains(FALLING_STATE))
            && way.allows_state(FALLING_STATE)
            && way.state_types.contains(StateType::Air);
        let recovers = from_the_fall && way.wants_a_command() && way.through_helpers.is_empty() && way.least_power == 0;
        if !recovers {
            return None;
        }
        let mut needs = way.commands.clone();
        needs.sort_by_key(|need| (need.name, need.wanted));
        needs.dedup();
        Some(self.input.commands.input_recipe(&needs)?.frames)
    }

    /// Every set of commands that leads to a state, with all the ways it does, in the order
    /// the state code writes them.
    fn drafts(&mut self) -> Vec<Draft> {
        let mut drafts: Vec<Draft> = Vec::new();
        for transition in &self.input.analysis.transitions {
            let Some(state) = transition.destination else {
                self.catalog.coverage.unknown_destinations += 1;
                continue;
            };
            for way in &transition.ways {
                let mut needs = way.commands.clone();
                needs.sort_by_key(|need| (need.name, need.wanted));
                needs.dedup();
                match drafts
                    .iter_mut()
                    .find(|draft| draft.state == state && draft.needs == needs)
                {
                    Some(draft) => draft.ways.push(way.clone()),
                    None => drafts.push(Draft {
                        state,
                        needs,
                        ways: vec![way.clone()],
                    }),
                }
            }
        }
        drafts
    }

    /// `draft` with the buttons that enter its commands. `None`, and counted, when none are
    /// found.
    fn entered(&mut self, draft: &Draft) -> Option<Entered> {
        let Some(recipe) = self.input.commands.input_recipe(&draft.needs) else {
            self.catalog.coverage.without_recipe += 1;
            return None;
        };
        // A helper hears forward and back as it faces, which its files don't tell: a way
        // that asks its commands of one is only known to be entered by buttons that name
        // no side.
        let names_a_side = recipe.names_a_side();
        let heard_as_pressed = |way: &&Requirements| !names_a_side || way.through_helpers.is_empty();
        let ways: Vec<Requirements> = draft.ways.iter().filter(heard_as_pressed).cloned().collect();
        if ways.is_empty() {
            self.catalog.coverage.without_recipe += 1;
            return None;
        }
        Some(Entered {
            state: draft.state,
            needs: draft.needs.clone(),
            heard_only: ways.iter().all(|way| !way.through_helpers.is_empty()),
            ways,
            recipe,
        })
    }

    /// Lays `draft` out in the catalog.
    fn add_move(&mut self, draft: &Entered) {
        let recipe = &draft.recipe;
        let summary = self.input.analysis.state(draft.state);
        let attack = self
            .catalog
            .attacks
            .binary_search_by_key(&draft.state, |attack| attack.state)
            .ok();
        // Where it is made from is what its ways ask for; one that asks nothing is made from
        // where its state is, as an attack in the air is.
        let asks_a_stance = draft.ways.iter().any(|way| way.state_types != StateTypes::ALL);
        let stance = match summary.and_then(|summary| summary.state_type) {
            Some(state_type) if !asks_a_stance => Stance::of(state_type),
            _ => stance_asked_by(&draft.ways),
        };
        let power_add = summary.and_then(|summary| summary.power_add).unwrap_or_default();
        let power_spent = summary.map_or(0, |summary| summary.power_spent);
        let least_power = draft.ways.iter().map(|way| way.least_power).min().unwrap_or_default();
        let (first_frame, frame_count) = self.add_frames(recipe);
        let (first_way, way_count) = self.add_ways(&draft.ways);
        let role = role_of(draft.state, stance, attack.map(|index| &self.catalog.attacks[index]));
        let wanted = draft.needs.iter().filter(|need| need.wanted).map(|need| need.name);
        let first = self.catalog.command_names.len() as u32;
        self.catalog.command_names.extend(wanted);
        let count = (self.catalog.command_names.len() as u32 - first) as u16;
        self.catalog.names_of_moves.push(NamesOfMove { first, count });
        self.catalog.moves.push(MoveProfile {
            state: draft.state,
            role,
            stance,
            first_frame,
            frame_count,
            ticks_to_enter: recipe.ticks_to_enter().min(u16::MAX as u32) as u16,
            lead_ins: HeldBefore::ALL.map(|held| self.input.commands.lead_in(recipe, held.buttons())),
            reads_back: self.input.commands.reads_back(recipe),
            first_way,
            way_count,
            attack: attack.map(|index| index as u16),
            power_cost: power_add
                .saturating_neg()
                .max(0)
                .saturating_add(power_spent)
                .max(least_power),
            power_unread: summary.is_some_and(|summary| summary.power_unread),
        });
    }

    /// Lays out each of the analysis's unreached entries as a move with no frames: its state,
    /// role, stance, attack, power and ways, as a move of the files is laid out.
    fn add_unreached(&mut self) {
        let input = self.input;
        for entry in &input.analysis.unreached {
            let summary = self.input.analysis.state(entry.destination);
            let attack = (self.catalog.attacks)
                .binary_search_by_key(&entry.destination, |attack| attack.state)
                .ok();
            let asks_a_stance = entry.ways.iter().any(|way| way.state_types != StateTypes::ALL);
            let stance = match summary.and_then(|summary| summary.state_type) {
                Some(state_type) if !asks_a_stance => Stance::of(state_type),
                _ => stance_asked_by(&entry.ways),
            };
            let power_add = summary.and_then(|summary| summary.power_add).unwrap_or_default();
            // A cost written past what a whole number holds is the most one can hold.
            let power_of_its_state = power_add
                .saturating_neg()
                .max(0)
                .saturating_add(summary.map_or(0, |summary| summary.power_spent));
            let least_power = entry.ways.iter().map(|way| way.least_power).min().unwrap_or_default();
            let first_way = self.catalog.unreached_ways.len() as u32;
            for way in &entry.ways {
                let mut laid_out = lay_out(way, self.input.scale, &mut self.catalog.unreached_ranges);
                laid_out.condition = self.condition_of(way);
                laid_out.unproven |= self.makes_unkept_count_tests(way);
                self.catalog.unreached_ways.push(laid_out);
            }
            let role = role_of(
                entry.destination,
                stance,
                attack.map(|index| &self.catalog.attacks[index]),
            );
            self.catalog.unreached.push(UnreachedMove {
                profile: MoveProfile {
                    state: entry.destination,
                    role,
                    stance,
                    first_frame: 0,
                    frame_count: 0,
                    ticks_to_enter: 0,
                    lead_ins: [LeadIn::AFTER_NOTHING; HeldBefore::COUNT],
                    reads_back: 0,
                    first_way,
                    way_count: entry.ways.len() as u16,
                    attack: attack.map(|index| index as u16),
                    power_cost: power_of_its_state.max(least_power),
                    power_unread: summary.is_some_and(|summary| summary.power_unread),
                },
                negative_state: entry.in_state as i8,
                controller: entry.controller,
                power_of_its_state,
            });
        }
    }

    /// Lays out every controller of the negative states that can change what an entry reads,
    /// in the order they run, with all of its ways and the commands each asks for: what the
    /// press of a move found by pressing buttons is laid out from, once its buttons are known.
    /// `moves` are the drafts of every move of the catalog, in its order.
    fn add_press_templates(&mut self, moves: &[&Entered]) {
        let input = self.input;
        let analysis = &input.analysis;
        let mut controllers: Vec<&NegativeStateController> = analysis.negative_state_controllers.iter().collect();
        controllers.sort_by_key(|controller| (controller.in_state, controller.controller));
        for controller in controllers {
            let in_the_catalog = |state: i32| moves.iter().any(|other| other.state == state);
            let destination = controller.destination.filter(|state| in_the_catalog(*state));
            let first_way = self.catalog.template_ways.len() as u32;
            for way in &controller.ways {
                let mut laid_out = lay_out(way, self.input.scale, &mut self.catalog.template_ranges);
                laid_out.condition = self.condition_of(way);
                laid_out.unproven |= self.makes_unkept_count_tests(way);
                laid_out.unproven |=
                    !way.flags.is_empty() || !way.explods.is_empty() || !way.through_helpers.is_empty();
                let mut needs = way.commands.clone();
                needs.sort_by_key(|need| (need.name, need.wanted));
                needs.dedup();
                let way_of_move = (moves.iter())
                    .position(|other| Some(other.state) == destination && other.needs == needs)
                    .map(|place| place as u16);
                let first_need = self.catalog.template_needs.len() as u32;
                self.catalog.template_needs.extend_from_slice(&needs);
                self.catalog.template_ways.push(TemplateWay {
                    way: laid_out,
                    first_need,
                    need_count: needs.len() as u16,
                    heard_through_a_helper: !way.through_helpers.is_empty(),
                    way_of_move,
                });
            }
            self.catalog.press_templates.push(PressTemplate {
                negative_state: controller.in_state as i8,
                changes: controller.changes,
                changes_state: controller.changes_state,
                destination: controller.destination,
                control_after: controller.control_after,
                more_ways_than_kept: controller.more_ways_than_kept,
                first_way,
                way_count: controller.ways.len() as u16,
            });
        }
    }

    /// The tests of its own character's variables whose writes depend on who plays that its ways
    /// make: those of its moves, of what its presses meet and of what no buttons were read to
    /// make, each once, at most [`MOST_ROLE_TESTS`] of them, the first found.
    fn role_tests(&self) -> Vec<VariableTest> {
        let analysis = &self.input.analysis;
        let moves = analysis.transitions.iter().flat_map(|transition| &transition.ways);
        let entries = analysis.negative_state_controllers.iter().flat_map(|entry| &entry.ways);
        let unreached = analysis.unreached.iter().flat_map(|entry| &entry.ways);
        let mut tests: Vec<VariableTest> = Vec::new();
        for test in (moves.chain(entries).chain(unreached)).flat_map(|way| way.role_tests.iter()) {
            if tests.len() < MOST_ROLE_TESTS && !tests.contains(test) {
                tests.push(*test);
            }
        }
        tests
    }

    /// The tests of how many helpers or projectiles of its own its player has out that the ways
    /// of its moves and entries make, each once, at most [`MOST_COUNT_TESTS`].
    fn count_tests(&self) -> Vec<CountTest> {
        let analysis = &self.input.analysis;
        let moves = analysis.transitions.iter().flat_map(|transition| &transition.ways);
        let entries = analysis.negative_state_controllers.iter().flat_map(|entry| &entry.ways);
        let unreached = analysis.unreached.iter().flat_map(|entry| &entry.ways);
        let mut tests: Vec<CountTest> = Vec::new();
        for test in (moves.chain(entries).chain(unreached)).flat_map(|way| way.count_tests.iter()) {
            if tests.len() < MOST_COUNT_TESTS && !tests.contains(test) {
                tests.push(*test);
            }
        }
        tests
    }

    /// Whether `way` makes a count test past those the catalog follows: it is left to a live
    /// try, as it was before the tests were read.
    fn makes_unkept_count_tests(&self, way: &Requirements) -> bool {
        (way.count_tests.iter()).any(|test| !self.catalog.count_tests.contains(test))
    }

    /// What `way` asks that only the fight answers, as the place of its condition among the
    /// catalog's, each laid out once. `None` for a way that asks none of it.
    fn condition_of(&mut self, way: &Requirements) -> Option<u16> {
        let mut withheld = way.role_unresolved;
        let mut tests_held = RoleTestsHeld::NONE;
        for test in &way.role_tests {
            match self.catalog.role_tests.iter().position(|kept| kept == test) {
                Some(place) => tests_held = tests_held.with(place),
                None => withheld = true,
            }
        }
        let mut counts_held = CountTestsHeld::NONE;
        for test in &way.count_tests {
            if let Some(place) = self.catalog.count_tests.iter().position(|kept| kept == test) {
                counts_held = counts_held.with(place);
            }
        }
        let asked = &way.opponent_states.conditions;
        let asks_nothing = tests_held.is_empty() && counts_held.is_empty() && asked.is_empty();
        if way.roles.always() && asks_nothing && !withheld {
            return None;
        }
        let same = |(place, condition): (usize, &WayCondition)| {
            let alike = condition.roles == way.roles
                && condition.tests_held == tests_held
                && condition.counts_held == counts_held
                && condition.withheld == withheld;
            (alike && self.opponent_asked[place] == *asked).then_some(place)
        };
        if let Some(place) = self.catalog.way_conditions.iter().enumerate().find_map(same) {
            return Some(place as u16);
        }
        let place = self.catalog.way_conditions.len();
        if place > u16::MAX as usize {
            // More conditions than are named: what is asked can't be kept, and the way isn't
            // pressed for.
            return u16::try_from(self.catalog.way_conditions.iter().position(|kept| kept.withheld)?).ok();
        }
        let first_opponent = self.catalog.opponent_conditions.len() as u32;
        for condition in asked {
            let first_range = self.catalog.condition_ranges.len() as u32;
            self.catalog.condition_ranges.extend_from_slice(&condition.in_states);
            self.catalog
                .condition_ranges
                .extend_from_slice(&condition.not_in_states);
            self.catalog.opponent_conditions.push(OpponentCondition {
                reader: condition.reader,
                first_range,
                allowed_count: condition.in_states.len() as u16,
                refused_count: condition.not_in_states.len() as u16,
                contradictory: condition.contradictory,
            });
        }
        self.catalog.way_conditions.push(WayCondition {
            roles: way.roles,
            tests_held,
            withheld,
            counts_held,
            first_opponent,
            opponent_count: asked.len() as u16,
        });
        self.opponent_asked.push(asked.clone());
        Some(place as u16)
    }

    fn add_frames(&mut self, recipe: &InputRecipe) -> (u32, u16) {
        let first = self.catalog.frames.len() as u32;
        self.catalog.frames.extend_from_slice(&recipe.frames);
        (first, recipe.frames.len() as u16)
    }

    /// Lays `ways` out in the catalog, with their distances in game units. Whether a way asks
    /// that the round be fought isn't kept: a catalog is only read while it is.
    fn add_ways(&mut self, ways: &[Requirements]) -> (u32, u16) {
        let first = self.catalog.ways.len() as u32;
        for way in ways {
            self.catalog.coverage.unproven_ways += way.unproven as u32;
            let mut laid_out = lay_out(way, self.input.scale, &mut self.catalog.ranges);
            laid_out.condition = self.condition_of(way);
            laid_out.unproven |= self.makes_unkept_count_tests(way);
            self.catalog.ways.push(laid_out);
        }
        (first, ways.len() as u16)
    }

    /// Lays out what the press of `draft`'s buttons meets in the negative states: every
    /// controller there that can change what an entry reads, in the order they run, with the
    /// ways its triggers pass once the press's commands are true. `moves` are the drafts of
    /// every move of the catalog, in its order, which has `draft`'s move at the place its press
    /// is laid out for. A move of more than one frame has the last of them laid out as well, as
    /// it goes in by itself ([`last_frame_alone`]).
    fn add_press(&mut self, draft: &Entered, moves: &[&Entered]) {
        let made = self.input.commands.names_true_after(&draft.recipe);
        // What the commands are on the tick the last buttons go in, which is when the move's own
        // come true and when what would catch the press instead is read.
        let mut on_the_press = draft.recipe.clone();
        if let Some(last) = on_the_press.frames.last_mut() {
            last.ticks = 1;
        }
        let made_on_the_press = self.input.commands.names_true_after(&on_the_press);
        let mut before_the_press = draft.recipe.clone();
        before_the_press.frames.pop();
        let made_before_the_press = self.input.commands.names_true_after(&before_the_press);
        let on_the_press = OnThePress {
            true_then: &made_on_the_press,
            true_before: &made_before_the_press,
        };
        let mut press = self.lay_out_press(&made, on_the_press, moves);
        press.made_outside_the_negative_states = self.input.analysis.transitions.iter().any(|transition| {
            transition.in_state >= 0
                && transition.destination == Some(draft.state)
                && transition.ways.iter().any(|way| {
                    let mut needs = way.commands.clone();
                    needs.sort_by_key(|need| (need.name, need.wanted));
                    needs.dedup();
                    needs == draft.needs
                })
        });
        let stance = self.catalog.moves[self.catalog.presses.len()].stance;
        let alone = last_frame_alone(&draft.recipe, stance).map(|recipe| {
            let made = self.input.commands.names_true_after(&recipe);
            LastPressAlone {
                press: self.lay_out_press(&made, OnThePress::NOTHING, moves),
                lead_ins: HeldBefore::ALL.map(|held| self.input.commands.lead_in(&recipe, held.buttons())),
            }
        });
        let first = press.first_entry as usize;
        let entries = &self.catalog.press_entries[first..first + press.entry_count as usize];
        let met = &self.entries_met_by_a_command[first..first + press.entry_count as usize];
        let fall_throughs = FallThroughs::below(entries, met, draft.state, |entry| {
            let destination = entry.destination?;
            entry.ways_of_move.or_else(|| {
                (moves.iter())
                    .position(|other| other.state == destination)
                    .map(|place| place as u16)
            })
        });
        self.catalog.presses.push(press);
        self.catalog.fall_throughs.push(fall_throughs);
        self.catalog.last_presses_alone.push(alone);
    }

    /// Lays out what a press that leaves the commands `made` true, by their numbers, meets in the
    /// negative states, as [`add_press`](Self::add_press) says, with whether it meets each through
    /// a command of its own, by what its commands are `on_the_press`.
    fn lay_out_press(&mut self, made: &[bool], on_the_press: OnThePress, moves: &[&Entered]) -> PressSlice {
        let input = self.input;
        let analysis = &input.analysis;
        let commands_hold = |way: &Requirements| {
            way.commands
                .iter()
                .all(|need| made.get(need.name as usize).copied().unwrap_or(false) == need.wanted)
        };
        let mut controllers: Vec<&NegativeStateController> = analysis.negative_state_controllers.iter().collect();
        // -3 runs first, then -2, then -1.
        controllers.sort_by_key(|controller| (controller.in_state, controller.controller));
        let first_entry = self.catalog.press_entries.len() as u32;
        let mut before_minus_one = None;
        for controller in controllers {
            if before_minus_one.is_none() && controller.in_state == i32::from(MINUS_ONE) {
                before_minus_one = Some(self.share_run_before_minus_one(first_entry));
            }
            // Commands a helper hears are its own, which its files' facing may turn: what it
            // asks of them isn't read, so its way stays.
            let ways: Vec<&Requirements> = (controller.ways.iter())
                .filter(|way| !way.through_helpers.is_empty() || commands_hold(way))
                .collect();
            if ways.is_empty() && !controller.more_ways_than_kept {
                continue;
            }
            let in_the_catalog = |state: i32| moves.iter().any(|other| other.state == state);
            let destination = controller.destination.filter(|state| in_the_catalog(*state));
            let move_of = |way: &&Requirements| {
                let mut needs = way.commands.clone();
                needs.sort_by_key(|need| (need.name, need.wanted));
                needs.dedup();
                (moves.iter()).position(|other| Some(other.state) == destination && other.needs == needs)
            };
            let first_of_them = ways.first().and_then(move_of);
            let ways_of_move = first_of_them
                .filter(|place| ways.iter().all(|way| move_of(way) == Some(*place)))
                .map(|place| place as u16);
            let first_way = self.catalog.entry_ways.len() as u32;
            for way in &ways {
                let mut laid_out = lay_out(way, self.input.scale, &mut self.catalog.entry_ranges);
                laid_out.condition = self.condition_of(way);
                laid_out.unproven |= self.makes_unkept_count_tests(way);
                // What a variable or an explod stands for, and what a helper hears, aren't
                // written out here.
                laid_out.unproven |=
                    !way.flags.is_empty() || !way.explods.is_empty() || !way.through_helpers.is_empty();
                self.catalog.entry_ways.push(laid_out);
            }
            let met_by_a_command =
                (controller.ways.iter()).any(|way| way.through_helpers.is_empty() && on_the_press.meets(&way.commands));
            self.entries_met_by_a_command.push(met_by_a_command);
            self.catalog.press_entries.push(PressEntry {
                negative_state: controller.in_state as i8,
                changes: controller.changes,
                changes_state: controller.changes_state,
                destination,
                leads_elsewhere: controller.destination.is_some() && destination.is_none(),
                control_after: controller.control_after,
                first_way,
                way_count: ways.len() as u16,
                more_ways_than_kept: controller.more_ways_than_kept,
                ways_of_move,
                ways_read: WaysRead::of(&self.catalog.entry_ways[first_way as usize..]),
            });
        }
        let before_minus_one = before_minus_one.unwrap_or_else(|| self.share_run_before_minus_one(first_entry));
        let first_of_minus_one = before_minus_one.first_of_what_follows;
        PressSlice {
            first_entry: first_of_minus_one,
            entry_count: (self.catalog.press_entries.len() as u32 - first_of_minus_one) as u16,
            first_before_minus_one: before_minus_one.run.first,
            before_minus_one: before_minus_one.run.count,
            made_outside_the_negative_states: false,
        }
    }

    /// Ends the entries of -3 and -2 of a press laid out from `first`, the last of the catalog's
    /// entries: where they are the same as those of the last press, the press shares those, and
    /// its own, with their ways and their states, are let go.
    fn share_run_before_minus_one(&mut self, first: u32) -> SharedRun {
        let run = EntryRun {
            first,
            count: (self.catalog.press_entries.len() as u32 - first) as u16,
        };
        let shared = (self.last_run_before_minus_one).filter(|last| self.shares_runs && self.same_entries(*last, run));
        let Some(shared) = shared else {
            self.last_run_before_minus_one = Some(run);
            return SharedRun {
                run,
                first_of_what_follows: first + u32::from(run.count),
            };
        };
        let first_way = self
            .catalog
            .press_entries
            .get(first as usize)
            .map(|entry| entry.first_way);
        if let Some(first_way) = first_way {
            let first_range = (self.catalog.entry_ways.get(first_way as usize))
                .map_or(self.catalog.entry_ranges.len(), |way| way.first_range as usize);
            self.catalog.entry_ranges.truncate(first_range);
            self.catalog.entry_ways.truncate(first_way as usize);
        }
        self.catalog.press_entries.truncate(first as usize);
        self.entries_met_by_a_command.truncate(first as usize);
        SharedRun {
            run: shared,
            first_of_what_follows: first,
        }
    }

    /// Whether the entries of `one` and `other` are the same, with the same ways in the same
    /// states, wherever they are laid out.
    fn same_entries(&self, one: EntryRun, other: EntryRun) -> bool {
        let catalog = &self.catalog;
        let entries_of = |run: EntryRun| &catalog.press_entries[run.first as usize..][..run.count as usize];
        let ranges_of = |way: &MoveWay| {
            let first = way.first_range as usize;
            &catalog.entry_ranges[first..first + way.allowed_count as usize + way.refused_count as usize]
        };
        let same_way = |one: &MoveWay, other: &MoveWay| {
            let placed = |way: &MoveWay| MoveWay { first_range: 0, ..*way };
            placed(one) == placed(other) && ranges_of(one) == ranges_of(other)
        };
        let same_entry = |one: &PressEntry, other: &PressEntry| {
            let placed = |entry: &PressEntry| PressEntry { first_way: 0, ..*entry };
            let (its_ways, their_ways) = (catalog.ways_of_entry(one), catalog.ways_of_entry(other));
            placed(one) == placed(other) && its_ways.iter().zip(their_ways).all(|(one, other)| same_way(one, other))
        };
        one.count == other.count
            && entries_of(one)
                .iter()
                .zip(entries_of(other))
                .all(|(one, other)| same_entry(one, other))
    }
}

/// Where a press's entries of -3 and -2 are, its own or those it shares, and where what it
/// lays out after them starts.
#[derive(Clone, Copy)]
struct SharedRun {
    run: EntryRun,
    first_of_what_follows: u32,
}

/// The last frame of `recipe`, the buttons of a move made in `stance`, as it goes in by itself
/// when the frames before it aren't held: their ticks pass with nothing held, or with down alone
/// where that last frame holds down from the ground, since down held there crouches its player
/// on the way. `None` for a recipe of one frame, which is its last frame alone already, and for
/// a last frame that holds up from the ground, which starts a jump before its buttons are read.
fn last_frame_alone(recipe: &InputRecipe, stance: Stance) -> Option<InputRecipe> {
    let (last, before) = recipe.frames.split_last()?;
    if before.is_empty() {
        return None;
    }
    let from_the_ground = stance != Stance::Air;
    if from_the_ground && last.held.contains(PlayerButton::Up) {
        return None;
    }
    let held = if from_the_ground && last.held.contains(PlayerButton::Down) {
        ButtonSet::EMPTY.with(PlayerButton::Down)
    } else {
        ButtonSet::EMPTY
    };
    let ticks = before.iter().map(|frame| frame.ticks.max(1)).sum();
    Some(InputRecipe {
        frames: vec![RecipeFrame { held, ticks }, *last],
    })
}

/// Whether the draft at `place`, when it is one heard only through a helper, is entered by
/// the buttons of another into the same state and more, or by the very same as one before
/// it. What characters remember as explods they make "as any button is pressed while down is
/// held", and ask for beside the button itself, held or pressed alike: the other buttons are
/// more to press for nothing, and the same buttons are the same move.
/// `way` as a catalog keeps it, with its distances in game units, `scale` being game units
/// per unit of the character's coordinates, and the states it names put in `ranges`.
fn lay_out(way: &Requirements, scale: f32, ranges: &mut Vec<StateRange>) -> MoveWay {
    let in_game_units = |distance: f32| (distance * scale) as i32;
    let first_range = ranges.len() as u32;
    ranges.extend_from_slice(&way.in_states);
    ranges.extend_from_slice(&way.not_in_states);
    MoveWay {
        state_types: way.state_types,
        control: way.control,
        least_power: way.least_power,
        first_range,
        allowed_count: way.in_states.len() as u16,
        refused_count: way.not_in_states.len() as u16,
        after_contact: way.after_contact,
        least_time: way.least_time,
        opponent_within: way.opponent_within.map(in_game_units),
        opponent_beyond: way.opponent_beyond.map(in_game_units),
        distance_measure: way.distance_measure,
        // What the fight decides of it, who plays and the state the opponent is in, is its
        // condition's, laid out beside it: unproven is what is left of it unread.
        unproven: way.unproven_otherwise,
        power_unread: way.power_unread,
        unread_without_control: way.unread_without_control,
        asks_of_the_opponents_state: way.asks_of_the_opponents_state,
        asks_what_kind_of_fight: way.asks_what_kind_of_fight,
        reads_the_opponents_unseen: way.reads_the_opponents_unseen,
        condition: None,
    }
}

fn asks_more_than_another(drafts: &[Entered], place: usize) -> bool {
    let draft = &drafts[place];
    if !draft.heard_only {
        return false;
    }
    let held = draft.recipe.held_at_the_end();
    drafts.iter().enumerate().any(|(other_place, other)| {
        let same_state = other.state == draft.state && other_place != place;
        let both_one_press = other.recipe.is_one_press() && draft.recipe.is_one_press();
        let other_held = other.recipe.held_at_the_end();
        let same = other_held == held && other.recipe.frames == draft.recipe.frames;
        let fewer = both_one_press && other_held != held && held.contains_all(other_held);
        same_state && (fewer || same && (!other.heard_only || other_place < place))
    })
}

/// When and where one `HitDef` reaches, by the action its state shows.
struct HitWindow {
    startup: i32,
    active: i32,
    reach: Extent,
    /// When it fires was read, not taken as the state's start.
    timed: bool,
}

/// The first of `action`'s elements with `Clsn1` that shows once `hit` has fired, and the
/// elements with `Clsn1` that follow it without a gap.
fn hit_window(hit: &HitSummary, action: &ActionSummary) -> Option<HitWindow> {
    let (fires_at, timed) = match hit.when {
        Timing::AtElement(element) => (action.start_of((element.max(1) - 1) as usize), true),
        Timing::AtTime(time) => (time, true),
        Timing::Always => (0, true),
        Timing::AtAnimationEnd | Timing::Unknown => (0, false),
    };
    let mut startup = None;
    let mut active = 0;
    let mut reach: Option<Extent> = None;
    let mut start = 0;
    for element in &action.elements {
        let never_ends = element.ticks == ELEMENT_NEVER_ENDS;
        let end = if never_ends { i32::MAX } else { start + element.ticks };
        if let (Some(extent), true) = (element.attack, end > fires_at) {
            let from = start.max(fires_at);
            startup.get_or_insert(from);
            active += if never_ends { NEVER_ENDING_ACTIVE } else { end - from };
            reach = Some(reach.map_or(extent, |reach| reach.around(extent)));
        } else if startup.is_some() {
            break;
        }
        if never_ends {
            break;
        }
        start = end;
    }
    Some(HitWindow {
        startup: startup?,
        active,
        reach: reach?,
        timed,
    })
}

/// What a hit of the attack in `state`, whose `HitDef`s are `hits`, does to whoever it hits on
/// the ground: only where every one of them leaves it standing
/// ([`HitSummary::holds_them_standing`]) and holds it alike, each number written as one. A
/// state whose hits hold for different times, or one that knocks down, lifts or throws, has
/// none: which of them landed isn't told, and what it holds for is then what is watched. A hit
/// time written past what an `i32` holds stays the most it holds.
fn hit_hold(state: i32, hits: &[HitSummary]) -> Option<crate::HitHold> {
    let hold_of = |hit: &HitSummary| {
        if !hit.holds_them_standing {
            return None;
        }
        let [attacker, hit_pause] = hit.hit_pause;
        Some(crate::HitHold {
            state,
            attacker_pause: attacker?.max(0.0) as i32,
            hit_pause: hit_pause?.max(0.0) as i32,
            hit_time: hit.ground_hit_time?.max(0.0) as i32,
        })
    };
    let first = hold_of(hits.first()?)?;
    hits[1..].iter().all(|hit| hold_of(hit) == Some(first)).then_some(first)
}

/// How far a push of one unit a tick carries over `slide` ticks, each slowed by standing
/// friction: the sum of the friction's powers from the first to the slide's length.
///
/// Characters write hit times no fight lasts, a billion ticks and more, to hold the one hit
/// for good, and the slide is taken from them when it isn't written. The powers only shrink,
/// so once one adds nothing to the sum, none after it can: the sum stops there, the same
/// number it would come to tick by tick, in about a hundred ticks whatever the slide.
fn slid_over(slide: i32) -> f32 {
    let mut slid = 0.0_f32;
    for tick in 1..=slide {
        let further = slid + STOCK_STAND_FRICTION.powi(tick);
        if further == slid {
            break;
        }
        slid = further;
    }
    slid
}

/// How long a state lasts, as its files say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Length {
    ticks: i32,
    /// The ticks are what its files say of when it is left or gives control back, and no
    /// stand-in.
    read: bool,
    /// Something in the fight can have it left, or give control back, sooner than `ticks` or
    /// on a tick no file says: a hit, a distance, a variable.
    varies: bool,
}

/// How long `state` lasts, whether that was read, and whether it can vary: until it leaves by
/// itself or gives control back, else for as long as its action shows. The soonest a file says
/// it can be left by itself is how long it is taken to last, which its own player times what
/// follows it by; only where nothing but when in the state is asked of that tick, and of every
/// tick before it on which it may be left, is that how long it lasts whatever happens, which
/// is what reading someone else's move needs.
fn duration_of(state: &StateSummary, action: Option<&ActionSummary>) -> Length {
    let total = action.and_then(ActionSummary::total_ticks);
    let ticks_at = |when: Timing| match when {
        Timing::AtTime(time) => Some(time),
        Timing::AtAnimationEnd => total,
        Timing::AtElement(element) => action.map(|action| action.start_of((element.max(1) - 1) as usize)),
        Timing::Always | Timing::Unknown => None,
    };
    let exits = || state.exits.iter().filter(|exit| !exit.by_command);
    let leaves = exits().filter_map(|exit| ticks_at(exit.when));
    let control_back = state.control_back.and_then(ticks_at);
    // The soonest it is left whatever happens.
    let sure_control = control_back.filter(|_| !state.control_back_varies);
    let surely_left = exits()
        .filter(|exit| exit.unconditional)
        .filter_map(|exit| ticks_at(exit.when))
        .chain(sure_control)
        .min();
    // A way out that asks more than when may be taken on any tick it names, or on any tick
    // at all where it names none.
    let left_sooner = exits()
        .filter(|exit| !exit.unconditional)
        .any(|exit| match (ticks_at(exit.when), surely_left) {
            (Some(ticks), Some(sure)) => ticks < sure,
            _ => true,
        });
    let varies = state.control_back_varies || left_sooner;
    // In the air a move lasts until it lands, which no file says.
    let in_the_air = state.state_type == Some(StateType::Air);
    match leaves.chain(control_back).min() {
        Some(ticks) => Length {
            ticks,
            read: !in_the_air,
            varies,
        },
        None => Length {
            ticks: total.unwrap_or(UNKNOWN_DURATION),
            read: false,
            varies,
        },
    }
}

fn level_of(attributes: HitAttributes) -> AttackLevel {
    let level = |level: u16| attributes.kinds & (LEVEL_KINDS << (level * KINDS_PER_LEVEL)) != 0;
    if level(2) {
        AttackLevel::Hyper
    } else if level(1) {
        AttackLevel::Special
    } else {
        AttackLevel::Normal
    }
}

fn postures_of(flags: HitFlags) -> Postures {
    Postures {
        standing: flags.standing,
        crouching: flags.crouching,
        air: flags.air,
        lying_down: flags.lying_down,
    }
}

/// Where a move whose state says nothing of its type is made from: what its ways ask for.
fn stance_asked_by(ways: &[Requirements]) -> Stance {
    // The ways that need control are the ones a move starts from; the others follow a move.
    let starts = |way: &&Requirements| way.control == Some(true);
    let from_control = ways.iter().filter(starts).count() > 0;
    let asks = |state_type: StateType| {
        let mut considered = ways.iter().filter(|way| !from_control || starts(way));
        considered.all(|way| way.state_types.contains(state_type))
    };
    if asks(StateType::Standing) {
        Stance::Standing
    } else if asks(StateType::Crouching) {
        Stance::Crouching
    } else if asks(StateType::Air) {
        Stance::Air
    } else {
        Stance::Standing
    }
}

fn role_of(state: i32, stance: Stance, attack: Option<&AttackProfile>) -> MoveRole {
    let Some(attack) = attack else {
        return match state {
            RUN_FORWARD_STATE => MoveRole::Dash,
            HOP_BACK_STATE => MoveRole::BackDash,
            _ => MoveRole::Utility,
        };
    };
    match (attack.kind, attack.level, stance) {
        (AttackKind::Throw, _, _) => MoveRole::Throw,
        (AttackKind::Projectile, AttackLevel::Hyper, _) | (AttackKind::Strike, AttackLevel::Hyper, _) => {
            MoveRole::Super
        }
        (AttackKind::Projectile, _, _) => MoveRole::Projectile,
        (AttackKind::Strike, _, Stance::Air) => MoveRole::AirAttack,
        (AttackKind::Strike, AttackLevel::Special, _) => MoveRole::Special,
        (AttackKind::Strike, AttackLevel::Normal, _) if attack.must_be_guarded_low() => MoveRole::Low,
        (AttackKind::Strike, AttackLevel::Normal, _) if attack.must_be_guarded_high() => MoveRole::Overhead,
        (AttackKind::Strike, AttackLevel::Normal, _) if attack.startup <= POKE_STARTUP => MoveRole::Poke,
        (AttackKind::Strike, AttackLevel::Normal, _) => MoveRole::Heavy,
    }
}

/// What a move's `hits` take over the whole move, as `amount` reads each: one hit at each
/// moment the files set one off, the largest of those set off at the same moment (they are
/// one hit written for different cases), added up over the moments. `None` when none says.
fn taken_over_the_move(hits: &[HitSummary], amount: impl Fn(&HitSummary) -> Option<i32>) -> Option<i32> {
    let mut total = None;
    for (place, hit) in hits.iter().enumerate() {
        let Some(taken) = amount(hit) else {
            continue;
        };
        // Counted once for its moment, by the largest of the hits set off then.
        if hits[..place]
            .iter()
            .any(|earlier| earlier.when == hit.when && amount(earlier).is_some())
        {
            continue;
        }
        let largest = hits
            .iter()
            .filter(|other| other.when == hit.when)
            .filter_map(&amount)
            .fold(taken, i32::max);
        total = Some(total.unwrap_or(0) + largest);
    }
    total
}

/// Whether one of `hits` may be set off on tick after tick, or on ticks the files don't say:
/// a move that hits as often as it touches, whose hits that land depend on where its target is.
fn hits_again_and_again(hits: &[HitSummary]) -> bool {
    hits.iter()
        .any(|hit| matches!(hit.when, Timing::Always | Timing::Unknown))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATE: i32 = 200;

    fn input_with(state: StateSummary) -> MoveCatalogInput {
        let mut input = MoveCatalogInput {
            commands: Default::default(),
            analysis: Default::default(),
            actions: Vec::new(),
            scale: 1.0,
            game_width: 320,
            body_height: 60,
            body_edges: None,
        };
        input.analysis.states.push(state);
        input
    }

    /// A state that fires at `fires_at` and gives control back at `control_back`, with no
    /// action to read anything else from.
    fn firing_state(fires_at: i32, control_back: Option<i32>) -> StateSummary {
        StateSummary {
            number: STATE,
            state_type: Some(StateType::Standing),
            move_type: None,
            physics: None,
            animation: None,
            control: Some(false),
            power_add: None,
            power_spent: 0,
            power_unread: false,
            velocity_x: None,
            velocity_y: None,
            hits: Vec::new(),
            projectiles: vec![ProjectileSummary {
                when: Timing::AtTime(fires_at),
                attributes: HitAttributes::default(),
                guard_flags: HitFlags::DEFAULT_HIT,
                damage: Some(30),
                guard_damage: None,
                velocity_x: Some(3.0),
                flies_as_written: true,
            }],
            helper_states: Vec::new(),
            exits: Vec::new(),
            control_back: control_back.map(Timing::AtTime),
            control_back_varies: false,
            target_life_taken: 0,
            writes_variables: false,
        }
    }

    #[test]
    fn a_state_that_gives_control_back_early_is_as_short_as_its_files_say() {
        for control_back in [6, 12] {
            let catalog = MoveCatalog::build(&input_with(firing_state(3, Some(control_back))));
            let attack = catalog.attack_in_state(STATE).expect("the state fires");
            assert_eq!(attack.duration, control_back, "not held up to the stand-ins' length");
            assert!(attack.known.duration);
            assert_eq!(attack.startup, 3);
            assert!(attack.active_until() <= attack.duration.max(attack.startup + attack.active));
        }
    }

    /// A length of `ticks` read of a state's files, which nothing in the fight changes.
    fn read_length(ticks: i32) -> Length {
        Length {
            ticks,
            read: true,
            varies: false,
        }
    }

    #[test]
    fn what_is_not_read_of_a_short_state_fits_inside_it() {
        let input = input_with(firing_state(0, Some(6)));
        let builder = CatalogBuilder::new(&input);
        let attack = builder.unknown_attack(STATE, AttackKind::Strike, read_length(6));
        assert_eq!((attack.startup, attack.active, attack.duration), (6, 0, 6));
        let attack = builder.unknown_attack(STATE, AttackKind::Strike, read_length(12));
        assert_eq!((attack.startup, attack.active, attack.duration), (10, 2, 12));
        assert_eq!(attack.recovery(), 0);
    }

    #[test]
    fn a_duration_that_is_a_guess_leaves_room_for_the_stand_ins() {
        let input = input_with(firing_state(0, None));
        let builder = CatalogBuilder::new(&input);
        let attack = builder.unknown_attack(
            STATE,
            AttackKind::Strike,
            Length {
                ticks: 6,
                read: false,
                varies: false,
            },
        );
        assert_eq!(
            (attack.startup, attack.active, attack.duration),
            (UNKNOWN_STARTUP, UNKNOWN_ACTIVE, UNKNOWN_STARTUP + UNKNOWN_ACTIVE)
        );
        assert!(!attack.known.duration);
    }

    /// A `HitDef` set off `when`, taking `damage`.
    fn hit(when: Timing, damage: i32) -> HitSummary {
        HitSummary {
            when,
            attributes: HitAttributes::default(),
            hit_flags: HitFlags::DEFAULT_HIT,
            guard_flags: HitFlags::DEFAULT_HIT,
            damage: Some(damage),
            guard_damage: None,
            knocks_down: false,
            attacker_state: None,
            guard_pause: [None; 2],
            hit_pause: [None; 2],
            ground_hit_time: None,
            guard_control_time: None,
            guard_hit_time: None,
            guard_slide_time: None,
            guard_velocity: None,
            holds_them_standing: true,
        }
    }

    #[test]
    fn a_move_takes_what_its_hits_come_to_and_one_that_hits_again_and_again_says_no_amount() {
        let damage_of = |hits: &[HitSummary]| {
            let striking = StateSummary {
                hits: hits.to_vec(),
                projectiles: Vec::new(),
                ..firing_state(0, None)
            };
            let catalog = MoveCatalog::build(&input_with(striking));
            let attack = catalog.attack_in_state(STATE).expect("the state hits");
            (attack.damage, attack.known.damage)
        };
        // Hits set off at three moments: what the move takes is the three together.
        let three = [
            hit(Timing::AtElement(2), 20),
            hit(Timing::AtElement(4), 20),
            hit(Timing::AtElement(6), 40),
        ];
        assert_eq!(damage_of(&three), (80, true));
        // Two hits written for the same moment are one hit, the larger.
        assert_eq!(
            damage_of(&[hit(Timing::AtTime(3), 30), hit(Timing::AtTime(3), 50)]),
            (50, true)
        );
        // One set off on every tick it touches takes what its hits that land come to.
        assert!(!damage_of(&[hit(Timing::Always, 8)]).1);
        assert!(!damage_of(&[hit(Timing::AtElement(2), 20), hit(Timing::Unknown, 8)]).1);
    }

    /// A character of one attack, whose `HitDef` writes `hit_time` for its ground hit time and
    /// its ground slide time, which its guard's are taken from.
    fn catalog_with_hit_time(hit_time: &str) -> MoveCatalog {
        catalog_of_states(&format!(
            "[Statedef {STATE}]\ntype = S\n\
             [State {STATE}, the hit]\ntype = HitDef\ntrigger1 = Time = 2\ndamage = 30\n\
             pausetime = 8, 8\nguard.velocity = -6\nground.hittime = {hit_time}\n\
             ground.slidetime = {hit_time}\n"
        ))
    }

    /// The catalog of a character whose states are `states`, as written.
    fn catalog_of_states(states: &str) -> MoveCatalog {
        let commands = mugen_commands::CommandList::default();
        let mut builder = mugen_states::StatesBuilder::new(&commands);
        let mut cursor = mugen_states::StateFileCursor::new(mugen_text::TextFile::parse(states), true);
        while !builder.advance(&mut cursor, usize::MAX).expect("the states compile") {}
        MoveCatalog::build(&MoveCatalogInput {
            analysis: builder.finish().take_move_analysis(),
            ..input_with(firing_state(0, None))
        })
    }

    #[test]
    fn a_slide_is_summed_as_tick_by_tick_however_long_it_is_written() {
        let tick_by_tick = |slide: i32| -> f32 { (1..=slide).map(|tick| STOCK_STAND_FRICTION.powi(tick)).sum() };
        // Every slide up to well past the hundred ticks where the powers stop counting, and the
        // longest one there is against ten thousand ticks, as far as a test sums tick by tick.
        for slide in 0..300 {
            assert_eq!(slid_over(slide), tick_by_tick(slide), "a slide of {slide} ticks");
        }
        assert_eq!(slid_over(i32::MAX), tick_by_tick(10_000));
    }

    #[test]
    fn a_hit_held_for_good_slides_its_guard_as_far_as_a_long_one_and_the_catalog_ends() {
        // A hit time no fight lasts, as characters write it to hold the one hit for good: past
        // what an `i32` holds, so the slide is the longest one there is.
        let held = catalog_with_hit_time("999999999999");
        let long = catalog_with_hit_time("200");
        let [held, long] = [held, long].map(|catalog| catalog.guard_hold_of(STATE).expect("its numbers are written"));
        assert_eq!(held.push, long.push);
        // Six units a tick slowed by 0.85 a tick comes to 6 × 0.85 / 0.15, 34 units.
        assert_eq!(held.push, 34);
        assert_eq!(held.guarder_free, i32::MAX, "held for good");
    }

    /// A guard's times that aren't written are the ground's: its hit time `ground.hittime`, its
    /// slide and with it the time to control `ground.slidetime`. The sooner of the two frees.
    #[test]
    fn a_guards_times_default_to_the_grounds_own() {
        let hold_of = |lines: &str| {
            catalog_with_hits(&[&format!("guard.velocity = -6\n{lines}")])
                .guard_hold_of(STATE)
                .map(|hold| (hold.guarder_free, hold.push))
        };
        let pushed = |slide: i32| (6.0 * slid_over(slide)).round() as i32;
        let long_hit = "ground.hittime = 60\nground.slidetime = 10\n";
        assert_eq!(hold_of(long_hit), Some((10, pushed(10))));
        let long_slide = "ground.hittime = 10\nground.slidetime = 60\n";
        assert_eq!(hold_of(long_slide), Some((10, pushed(60))));
        let with = |line: &str| hold_of(&format!("{long_hit}{line}"));
        assert_eq!(with("guard.hittime = 5"), Some((5, pushed(10))));
        assert_eq!(with("guard.slidetime = 35"), Some((35, pushed(35))));
        assert_eq!(with("guard.ctrltime = 20"), Some((20, pushed(10))));
    }

    #[test]
    fn a_hit_holds_whoever_it_hits_for_its_shake_and_its_hit_time() {
        let hold = catalog_with_hit_time("12")
            .hit_hold_of(STATE)
            .expect("its numbers are written");
        assert_eq!((hold.attacker_pause, hold.hit_pause, hold.hit_time), (8, 8, 12));
        assert_eq!(hold.holds_for(), 20);
        let held = catalog_with_hit_time("999999999999")
            .hit_hold_of(STATE)
            .expect("written");
        assert_eq!(held.holds_for(), i32::MAX, "held for good");
    }

    /// The catalog of an attack whose `HitDef`s are each written with the lines of one of
    /// `hits`, and pauses of 8 and 8 and a hit time of 12 where those lines don't write them.
    fn catalog_with_hits(hits: &[&str]) -> MoveCatalog {
        let mut states = format!("[Statedef {STATE}]\ntype = S\nmovetype = A\n");
        for (place, lines) in hits.iter().enumerate() {
            let unless_written = |key: &str, line: &str| {
                if lines.contains(key) {
                    String::new()
                } else {
                    format!("{line}\n")
                }
            };
            states += &format!(
                "[State {STATE}, hit {place}]\ntype = HitDef\ntrigger1 = AnimElem = {}\ndamage = 30\n{}{}{lines}\n",
                place + 1,
                unless_written("pausetime", "pausetime = 8, 8"),
                unless_written("ground.hittime", "ground.hittime = 12"),
            );
        }
        catalog_of_states(&states)
    }

    /// A hit's hold is told of the state it lands from only where whichever of its `HitDef`s
    /// landed would hold the same, and leave whoever it hits on its feet for it: one that knocks
    /// down, trips, lifts or takes whoever it hits to a state of its player's holds it for
    /// longer than its hit time, and two that hold for different times can't be told apart by
    /// the state they land from.
    #[test]
    fn a_hit_has_a_hold_only_where_every_hit_of_its_state_holds_alike_on_the_feet() {
        let hold_of = |hits: &[&str]| catalog_with_hits(hits).hit_hold_of(STATE).map(|hold| hold.holds_for());
        assert_eq!(hold_of(&[""]), Some(20));
        assert_eq!(hold_of(&["", ""]), Some(20), "two that hold alike");
        assert_eq!(hold_of(&["ground.velocity = -4"]), Some(20), "pushed back, not lifted");
        assert_eq!(hold_of(&["fall = 0"]), Some(20));
        assert_eq!(hold_of(&["", "ground.hittime = 30"]), None, "held for 20 or for 38");
        assert_eq!(hold_of(&["", "pausetime = 2, 2"]), None);
        assert_eq!(hold_of(&["fall = 1"]), None, "knocked down");
        assert_eq!(hold_of(&["", "fall = 1"]), None, "the last hit knocks down");
        assert_eq!(hold_of(&["fall = var(3)"]), None, "nothing tells");
        assert_eq!(hold_of(&["ground.type = Trip"]), None, "tripped");
        assert_eq!(hold_of(&["ground.velocity = -4, -6"]), None, "lifted off its feet");
        assert_eq!(hold_of(&["p2stateno = 888"]), None, "taken to a state of its player's");
    }

    /// Each attack's hold is found by its state, wherever its files write it: the holds are
    /// kept by state, which they are looked up by.
    #[test]
    fn each_attacks_hold_is_found_by_its_state() {
        let states: String = [(600, 3), (200, 5), (450, 7), (210, 9)]
            .iter()
            .map(|(state, hit_time)| {
                format!(
                    "[Statedef {state}]\ntype = S\nmovetype = A\n\
                     [State {state}, hit]\ntype = HitDef\ntrigger1 = Time = 2\ndamage = 10\n\
                     pausetime = 4, 4\nground.hittime = {hit_time}\n"
                )
            })
            .collect();
        let catalog = catalog_of_states(&states);
        let holds = [200, 210, 450, 600, 300].map(|state| catalog.hit_hold_of(state).map(|hold| hold.hit_time));
        assert_eq!(holds, [Some(5), Some(9), Some(7), Some(3), None]);
    }

    /// The catalog of an attack of a hit, left at tick 40 whatever happens and on any tick
    /// `more` says.
    fn catalog_left_at_forty_and(more: &str) -> MoveCatalog {
        catalog_of_states(&format!(
            "[Statedef {STATE}]\ntype = S\nmovetype = A\nctrl = 0\n\
             [State {STATE}, the hit]\ntype = HitDef\ntrigger1 = Time = 2\ndamage = 30\n\
             {more}\
             [State {STATE}, over]\ntype = ChangeState\ntrigger1 = Time = 40\nvalue = 0\nctrl = 1\n"
        ))
    }

    /// How long a move lasts can vary where a way out its files take sooner asks for something
    /// of the fight, or names no tick, or control is given back on a condition: the soonest a
    /// file says stays its length, read, and it is marked as one the fight can change. A way out
    /// only later, or one that asks nothing but when, changes nothing.
    #[test]
    fn a_length_the_fight_can_change_is_marked_as_varying() {
        let length_of = |more: &str| {
            let catalog = catalog_left_at_forty_and(more);
            let attack = catalog.attack_in_state(STATE).expect("the state hits");
            (attack.duration, attack.known.duration, attack.length_varies)
        };
        assert_eq!(length_of(""), (40, true, false));
        let left_on =
            |triggers: &str| format!("[State {STATE}, left on]\ntype = ChangeState\n{triggers}\nvalue = 0\nctrl = 1\n");
        assert_eq!(
            length_of(&left_on("trigger1 = Time = 50")),
            (40, true, false),
            "later still"
        );
        assert_eq!(
            length_of(&left_on("trigger1 = Time = 50 && MoveHit")),
            (40, true, false),
            "only later"
        );
        assert_eq!(
            length_of(&left_on("trigger1 = Time = 12\ntrigger1 = MoveHit")),
            (12, true, true),
            "sooner on a hit"
        );
        assert_eq!(length_of(&left_on("trigger1 = Time = 12 && MoveHit")), (12, true, true));
        assert_eq!(
            length_of(&left_on("trigger1 = P2BodyDist X < 10")),
            (40, true, true),
            "on any tick"
        );
        assert_eq!(
            length_of(&left_on("trigger1 = Time = 12")),
            (12, true, false),
            "sooner, whatever happens"
        );
        let control_on = |triggers: &str| format!("[State {STATE}, control]\ntype = CtrlSet\n{triggers}\nvalue = 1\n");
        assert_eq!(length_of(&control_on("trigger1 = Time = 20")), (20, true, false));
        assert_eq!(
            length_of(&control_on("trigger1 = Time = 20 && MoveHit")),
            (20, true, true),
            "control back on a hit"
        );
    }

    #[test]
    fn what_a_way_asks_of_the_opponents_distance_is_carried_in_game_units_with_its_marks() {
        let mut input = input_with(firing_state(3, None));
        // A character drawn at half the game's size: its numbers are doubled in the fight.
        input.scale = 2.0;
        let mut builder = CatalogBuilder::new(&input);
        let mut asked = Requirements::default();
        asked.opponent_beyond = Some(-5.0);
        asked.opponent_within = Some(45.5);
        asked.distance_measure = mugen_states::DistanceMeasure::BetweenAxes;
        asked.unread_without_control = true;
        asked.asks_of_the_opponents_state = true;
        builder.add_ways(&[asked]);
        let [way] = builder.catalog.ways[..] else {
            panic!("{:?}", builder.catalog.ways)
        };
        assert_eq!((way.opponent_beyond, way.opponent_within), (Some(-10), Some(91)));
        assert_eq!(
            way.body_within(),
            None,
            "what decisions test is the distance between bodies"
        );
        assert!(way.asks_of_the_opponents_state);
        assert!(way.unproven_with(false) && !way.unproven_with(true));
        assert_eq!(builder.catalog.coverage.unproven_ways, 0);
    }
}
