//! [`CharacterStates`] and [`StatesBuilder`]: all of a character's states.

use std::collections::HashSet;

use mugen_commands::CommandList;
use mugen_expressions::{
    cell, parse_expression, parse_expression_list, MoveType, Names, ProgramBuilder, StateType, TriggerLine,
    TriggerProgram,
};
use mugen_text::value::parse_whole_integer;
use mugen_text::{TextFile, TextSection, ValueSource};

use crate::controller_reader::read_kind;
use crate::letters::{is_unchanged, move_type_of, physics_of, state_type_of};
use crate::move_analysis::{MoveAnalysisBuilder, ReadController};
use crate::parameter_reader::ParameterReader;
use crate::parameter_tables::ParameterTables;
use crate::requirements::constant;
use crate::who_plays::controller_asks_what_kind_of_fight;
use crate::{
    AfterImageParameters, ClipboardParameters, ControllerKind, ExplodParameters, ForceFeedbackParameters,
    HelperParameters, HelperType, HitDefinitionParameters, MoveAnalysis, NamedEffects, PaletteEffectParameters,
    Persistence, Physics, ProjectileParameters, StateController, StateDefinition, StateError,
};

/// The states that run on every tick before the current one, in that order.
pub const NEGATIVE_STATE_NUMBERS: [i32; 3] = [-3, -2, -1];

const STATE_DEFINITION_SECTION: &str = "Statedef";
const CONTROLLER_SECTION: &str = "State";
const CONTROLLER_TYPE_KEY: &str = "type";
const ALL_GROUPS_TRIGGER: &str = "triggerall";
const TRIGGER_PREFIX: &str = "trigger";
/// The group of `triggerall` lines.
pub(crate) const ALL_GROUPS: u16 = 0;

/// A character's states, controllers and compiled triggers, which never change. Fights read
/// them, characters can share them, and a rollback has nothing to do with them. They are plain
/// data throughout, tables and flat cells with no pointers, so with the `serde` feature they
/// cross whole to a background worker.
#[derive(Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CharacterStates {
    pub program: TriggerProgram,
    /// In order of their numbers.
    states: Vec<StateDefinition>,
    /// By the number [`Machine::next_firing`](mugen_expressions::Machine::next_firing) answers.
    controllers: Vec<StateController>,
    /// What controllers with many parameters say, by the index each holds.
    tables: ParameterTables,
    /// The fight's actions its parameters name.
    effects: NamedEffects,
    command_count: usize,
    persistence_cell_count: usize,
    negative_states: [Option<u32>; NEGATIVE_STATE_NUMBERS.len()],
    /// What its state code says about its moves, until someone takes it.
    move_analysis: MoveAnalysis,
}

impl CharacterStates {
    /// What its state code says about its moves, for whoever plans them. It is handed over
    /// whole, once: the states keep nothing of it, as nothing a fight runs reads it.
    pub fn take_move_analysis(&mut self) -> MoveAnalysis {
        std::mem::take(&mut self.move_analysis)
    }

    /// A character with no states at all: it stands where it is.
    pub fn none() -> Self {
        StatesBuilder::new(&CommandList::default()).finish()
    }

    /// The fight's own actions its states can show, as their parameters name them.
    pub fn named_effects(&self) -> &NamedEffects {
        &self.effects
    }

    /// Where the state `number` is, if the character has it.
    pub fn index_of(&self, number: i32) -> Option<u32> {
        self.states
            .binary_search_by_key(&number, |state| state.number)
            .ok()
            .map(|index| index as u32)
    }

    pub fn state(&self, index: u32) -> &StateDefinition {
        &self.states[index as usize]
    }

    /// What the `HitDef` or `ReversalDef` at `index` says.
    pub fn hit_definition(&self, index: u32) -> &HitDefinitionParameters {
        &self.tables.hit_definitions[index as usize]
    }

    /// What the `Explod` or `ModifyExplod` at `index` says.
    pub fn explod(&self, index: u32) -> &ExplodParameters {
        &self.tables.explods[index as usize]
    }

    /// What the `Projectile` at `index` says beyond its `HitDef`.
    pub fn projectile(&self, index: u32) -> &ProjectileParameters {
        &self.tables.projectiles[index as usize]
    }

    /// What the `PalFX` at `index` says.
    pub fn palette_effect(&self, index: u32) -> &PaletteEffectParameters {
        &self.tables.palette_effects[index as usize]
    }

    /// What the `AfterImage` at `index` says.
    pub fn after_image(&self, index: u32) -> &AfterImageParameters {
        &self.tables.after_images[index as usize]
    }

    /// What the `ForceFeedback` at `index` says.
    pub fn force_feedback(&self, index: u32) -> &ForceFeedbackParameters {
        &self.tables.force_feedbacks[index as usize]
    }

    /// What the `DisplayToClipboard` or `AppendToClipboard` at `index` says.
    pub fn clipboard(&self, index: u32) -> &ClipboardParameters {
        &self.tables.clipboards[index as usize]
    }

    /// Whether any of its controllers writes a clipboard.
    pub fn writes_clipboards(&self) -> bool {
        !self.tables.clipboards.is_empty()
    }

    /// What the `Helper` at `index` says.
    pub fn helper(&self, index: u32) -> &HelperParameters {
        &self.tables.helpers[index as usize]
    }

    pub fn state_count(&self) -> usize {
        self.states.len()
    }

    pub fn controller(&self, number: u32) -> &StateController {
        &self.controllers[number as usize]
    }

    pub fn controller_count(&self) -> usize {
        self.controllers.len()
    }

    /// Where [`NEGATIVE_STATE_NUMBERS`] are, for those the character has.
    pub fn negative_states(&self) -> [Option<u32>; NEGATIVE_STATE_NUMBERS.len()] {
        self.negative_states
    }

    /// The first cell its controllers count their waits in.
    pub fn first_persistence_cell(&self) -> usize {
        cell::FIRST_COMMAND + self.command_count
    }

    /// How many cells a player of this character has.
    pub fn cell_count(&self) -> usize {
        self.first_persistence_cell() + self.persistence_cell_count
    }

    /// Whether any of its states has a `Zoom`, which can zoom the camera's close-up.
    pub fn zooms(&self) -> bool {
        self.controllers
            .iter()
            .any(|controller| matches!(controller.kind, crate::ControllerKind::Zoom(_)))
    }

    /// How much memory it takes, in bytes.
    pub fn size_in_bytes(&self) -> usize {
        self.program.size_in_bytes()
            + self.states.len() * size_of::<StateDefinition>()
            + self.controllers.len() * size_of::<StateController>()
    }
}

/// Where the reading of a state file has got to.
pub struct StateFileCursor {
    file: TextFile,
    next_section: usize,
}

impl StateFileCursor {
    /// Starts on a file. Its second argument says whether the file is one read for its states,
    /// and changes nothing: any file a character's states are read from, its command file and
    /// the common states as much as a state file, may hold no `[Statedef]`, and then adds no
    /// state and refuses nothing. Follows Ikemen-GO.
    pub fn new(file: TextFile, _read_for_states: bool) -> Self {
        Self { file, next_section: 0 }
    }
}

/// Compiles a character's state files, in order, a state at a time.
pub struct StatesBuilder {
    names: Names,
    program: ProgramBuilder,
    states: Vec<StateDefinition>,
    controllers: Vec<StateController>,
    tables: ParameterTables,
    effects: NamedEffects,
    known_numbers: HashSet<i32>,
    /// Every change of state its controllers can make, from the state each is in.
    state_changes: Vec<StateChangeWritten>,
    command_count: usize,
    most_persistence_cells: usize,
    analysis: MoveAnalysisBuilder,
    problems: Vec<StateError>,
}

impl StatesBuilder {
    /// A builder for a character whose `.cmd` file names `commands`.
    pub fn new(commands: &CommandList) -> Self {
        Self {
            names: Names::new(commands.names().iter().cloned()),
            program: ProgramBuilder::new(),
            states: Vec::new(),
            controllers: Vec::new(),
            tables: ParameterTables::default(),
            effects: NamedEffects::default(),
            known_numbers: HashSet::new(),
            state_changes: Vec::new(),
            command_count: commands.names().len(),
            most_persistence_cells: 0,
            analysis: MoveAnalysisBuilder::default(),
            problems: Vec::new(),
        }
    }

    /// What couldn't be read so far, and so was left out: each a controller, or a parameter of a
    /// `[Statedef]`. Our own rule: a name or a value it doesn't know costs a character that one
    /// thing, and whoever loads it logs it. Ikemen-GO refuses the whole character.
    pub fn problems(&self) -> &[StateError] {
        &self.problems
    }

    /// Goes on through a file until about `budget` lines have been compiled. A state is never
    /// left half done. True once the file is finished.
    pub fn advance(&mut self, cursor: &mut StateFileCursor, budget: usize) -> Result<bool, StateError> {
        let mut spent = 0;
        let sections = cursor.file.sections();
        while spent < budget {
            let Some(section) = sections.get(cursor.next_section) else {
                // The file is finished. One with no state in it adds none and refuses nothing.
                return Ok(true);
            };
            cursor.next_section += 1;
            let Some(number) = state_number_of(section) else {
                continue;
            };
            // Its controllers are the sections right after it.
            let controllers: Vec<&TextSection> = sections[cursor.next_section..]
                .iter()
                .take_while(|section| is_controller_section(section))
                .collect();
            cursor.next_section += controllers.len();
            // The first definition of a number has it whole, as a character's own state overrides
            // a common one, and a later one is passed over unread. That holds for the negative
            // states too, as people found of M.U.G.E.N:
            // https://mugenguild.com/forum/topics/multiple-statedef-2sstatedef-3s-95013.msg843094.html#msg843094
            // Ikemen-GO merges the negative states of several files instead.
            if self.known_numbers.insert(number) {
                spent += self.add_state(number, section, &controllers)?;
            }
        }
        Ok(false)
    }

    /// Everything compiled so far, sorted for looking states up.
    pub fn finish(mut self) -> CharacterStates {
        self.states.sort_by_key(|state| state.number);
        let index_of = |number: i32| {
            self.states
                .binary_search_by_key(&number, |state| state.number)
                .ok()
                .map(|index| index as u32)
        };
        let negative_states = NEGATIVE_STATE_NUMBERS.map(index_of);
        mark_what_leads_to_a_hit(&mut self.states, &self.state_changes);
        CharacterStates {
            program: self.program.build(&self.names),
            states: self.states,
            controllers: self.controllers,
            tables: self.tables,
            effects: self.effects,
            command_count: self.command_count,
            persistence_cell_count: self.most_persistence_cells,
            negative_states,
            move_analysis: self.analysis.finish(),
        }
    }

    /// Compiles one state and answers how many lines it took.
    fn add_state(
        &mut self,
        number: i32,
        section: &TextSection,
        controllers: &[&TextSection],
    ) -> Result<usize, StateError> {
        // The docs say every state needs a controller. Nothing can come of one without, so a
        // character isn't lost over it.
        let first_persistence_cell = cell::FIRST_COMMAND + self.command_count;
        let counts_persistence = number >= 0;
        let mut definition = self.read_definition(number, section);
        let mut persistence_cells = 0;
        let mut lines = section.lines().len();
        // Everything is read before any of it is compiled into the walk, as it is only here
        // that the state's cells are numbered.
        let mut compiled = Vec::with_capacity(controllers.len());
        for controller in controllers {
            lines += controller.lines().len();
            // A controller that asks who plays the enemy is told who plays whoever it asks of,
            // in all that is read of it, here and below.
            let asks_what_kind_of_fight = controller_asks_what_kind_of_fight(controller, &mut self.names);
            self.names.tell_who_plays(asks_what_kind_of_fight);
            let read = self.read_controller(controller);
            self.names.tell_who_plays(false);
            let (mut read, trigger_lines) = match read {
                Ok(read) => read,
                Err(problem) => {
                    self.problems.push(problem);
                    continue;
                }
            };
            if !counts_persistence {
                read.persistence = Persistence::EveryTick;
            }
            if counts_persistence && read.persistence != Persistence::EveryTick {
                read.held_until_cell = Some((first_persistence_cell + persistence_cells) as u16);
                persistence_cells += 1;
            }
            compiled.push(ControllerRead {
                section: controller,
                controller: read,
                trigger_lines,
                asks_what_kind_of_fight,
            });
        }
        let first_controller = self.controllers.len() as u32;
        for ControllerRead {
            section,
            controller: read,
            asks_what_kind_of_fight,
            ..
        } in &compiled
        {
            self.names.tell_who_plays(*asks_what_kind_of_fight);
            if let ControllerKind::Helper(_) = read.kind {
                for to in helper_goes_to(section, &mut self.names) {
                    self.state_changes.push(StateChangeWritten {
                        from: number,
                        to,
                        by: Goer::AHelperItMakes,
                    });
                }
            } else if let Some(key) = state_change_key(&read.kind) {
                let written = written_state(section, key, &mut self.names);
                if let Some(to) = where_a_change_goes(&read.kind, written) {
                    self.state_changes.push(StateChangeWritten {
                        from: number,
                        to,
                        by: Goer::ItsPlayer,
                    });
                }
            }
            self.names.tell_who_plays(false);
        }
        let read_controllers: Vec<ReadController> = compiled
            .iter()
            .zip(first_controller..)
            .map(|(read, number)| ReadController {
                section: read.section,
                lines: &read.trigger_lines,
                number,
                asks_what_kind_of_fight: read.asks_what_kind_of_fight,
            })
            .collect();
        self.analysis
            .read_state(section, &definition, &read_controllers, &mut self.names);
        drop(read_controllers);
        definition.program = self.program.begin_state();
        for ControllerRead {
            section,
            controller: read,
            trigger_lines,
            ..
        } in compiled
        {
            let controller_number = self.controllers.len() as u32;
            self.controllers.push(read);
            self.program
                .add_gated_controller(
                    controller_number,
                    read.held_until_cell,
                    read.ignores_hit_pause,
                    &trigger_lines,
                )
                .map_err(|error| error_in(section, error.message))?;
        }
        self.program
            .end_state()
            .map_err(|error| error_in(section, error.message))?;
        definition.persistence_cell_count = persistence_cells as u16;
        definition.can_hit = definition.hit_definition_persist.is_some()
            || self.controllers[first_controller as usize..]
                .iter()
                .any(|controller| controller.kind.can_hit());
        self.most_persistence_cells = self.most_persistence_cells.max(persistence_cells);
        self.states.push(definition);
        Ok(lines)
    }

    /// Reads a `[Statedef]`. A parameter that can't be read counts as not written, and is noted.
    fn read_definition(&mut self, number: i32, section: &TextSection) -> StateDefinition {
        let problems = &mut self.problems;
        let mut reader = ParameterReader {
            section,
            names: &mut self.names,
            program: &mut self.program,
            tables: &mut self.tables,
            effects: &mut self.effects,
        };
        // A negative state reads no parameters, whatever it writes.
        let negative = number < 0;
        let letter = |key: &str| if negative { None } else { section.text(key) };
        let mut unknown_letter = |key: &str| {
            problems.push(error_in(section, format!("{key} isn't a letter it knows")));
        };
        let state_type = read_letter(letter("type"), Some(StateType::Standing), state_type_of).unwrap_or_else(|| {
            unknown_letter("type");
            Some(StateType::Standing)
        });
        let move_type = read_letter(letter("movetype"), Some(MoveType::Idle), move_type_of).unwrap_or_else(|| {
            unknown_letter("movetype");
            Some(MoveType::Idle)
        });
        let physics = read_letter(letter("physics"), Some(Physics::None), physics_of).unwrap_or_else(|| {
            unknown_letter("physics");
            Some(Physics::None)
        });
        let [velocity_x, velocity_y] = if negative {
            [None, None]
        } else {
            reader.pair("velset").unwrap_or_else(|problem| {
                problems.push(problem);
                [None, None]
            })
        };
        let mut optional = |key: &str| {
            if negative {
                return None;
            }
            reader.optional(key).unwrap_or_else(|problem| {
                problems.push(problem);
                None
            })
        };
        let control = optional("ctrl");
        let power_add = optional("poweradd");
        let juggle = optional("juggle");
        let face_opponent = optional("facep2");
        let hit_definition_persist = optional("hitdefpersist");
        let move_hit_persist = optional("movehitpersist");
        let hit_count_persist = optional("hitcountpersist");
        let sprite_priority = optional("sprpriority");
        // `anim` reads as a state change's does.
        let animation = optional("anim");
        StateDefinition {
            number,
            program: self.program.begin_state(),
            state_type,
            move_type,
            physics,
            animation,
            velocity_x,
            velocity_y,
            control,
            power_add,
            juggle,
            face_opponent,
            hit_definition_persist,
            move_hit_persist,
            hit_count_persist,
            sprite_priority,
            can_hit: false,
            leads_to_a_hit: false,
            sends_what_leads_to_a_hit: false,
            persistence_cell_count: 0,
        }
    }

    /// Reads a controller, and the trigger lines to compile for it.
    fn read_controller(&mut self, section: &TextSection) -> Result<(StateController, Vec<TriggerLine>), StateError> {
        let kind = section
            .text(CONTROLLER_TYPE_KEY)
            .ok_or_else(|| error_in(section, "a controller needs a type"))?;
        let trigger_lines = read_trigger_lines(section, &mut self.names)?;
        ProgramBuilder::check_controller(&trigger_lines).map_err(|error| error_in(section, error.message))?;
        // Kept apart until it is all read: one left out names no effect to load.
        let mut effects = NamedEffects::default();
        let mut reader = ParameterReader {
            section,
            names: &mut self.names,
            program: &mut self.program,
            tables: &mut self.tables,
            effects: &mut effects,
        };
        let kind = read_kind(kind, &mut reader)?;
        self.effects.add(effects);
        Ok((
            StateController {
                kind,
                persistence: Persistence::from_written(section.get_or("persistent", 1)),
                held_until_cell: None,
                ignores_hit_pause: section.get_or::<i32>("ignorehitpause", 0) != 0,
            },
            trigger_lines,
        ))
    }
}

/// A controller as it was read, before its state's walk is compiled.
struct ControllerRead<'a> {
    section: &'a TextSection,
    controller: StateController,
    trigger_lines: Vec<TriggerLine>,
    /// Whether it asks who plays the enemy, and so is told who plays whoever it asks of.
    asks_what_kind_of_fight: bool,
}

/// Where a controller of `kind` that changes its own player's state takes it, when its key says
/// `written`; `None` when it changes nothing. Follows Ikemen-GO: a `HitOverride` with no `stateno`,
/// or a negative one, leaves the state alone, so its player takes the hit as it would without
/// it; a `ChangeState` or `SelfState` to a negative number lands in the lowest state there is.
fn where_a_change_goes(kind: &ControllerKind, written: Option<StateChangeTarget>) -> Option<StateChangeTarget> {
    match (kind, written?) {
        (ControllerKind::HitOverride(_), StateChangeTarget::Number(number)) if number < 0 => None,
        (_, StateChangeTarget::Number(number)) => Some(StateChangeTarget::Number(number.max(LOWEST_STATE_LANDED_IN))),
        (_, other) => Some(other),
    }
}

/// The state a `Helper` that doesn't say starts its helper in.
const HELPER_FIRST_STATE: i32 = 0;

/// The lowest state a change of state lands in: one to a negative number lands in it, as
/// Ikemen-GO changes state, a helper's start included.
const LOWEST_STATE_LANDED_IN: i32 = 0;

/// The state a helper that reads its player's buttons (`keyctrl`) runs on every tick before
/// its own, and those one that stands in the fight as a player does (`helpertype = player`)
/// runs: the character's -1, and its -3 and -2.
const STATE_OF_THE_BUTTONS: i32 = -1;
const STATES_OF_A_PLAYER: [i32; 2] = [-3, -2];

/// Where a controller that changes its player's state says it goes, or where the helper a
/// `Helper` makes runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum StateChangeTarget {
    /// A number written as one, or worked out of numbers alone.
    Number(i32),
    /// Worked out as the fight runs, so it can be anywhere.
    Unknown,
    /// A state that runs on every tick before the current one, which a made helper runs: one
    /// the character hasn't runs nothing.
    EveryTick(i32),
}

/// Who goes where a [`StateChangeWritten`] says: the player in the state, or a helper it makes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Goer {
    ItsPlayer,
    AHelperItMakes,
}

/// A change of state a controller of the state `from` can make, or a state the helper one of
/// its controllers makes runs in.
#[derive(Clone, Copy, Debug)]
struct StateChangeWritten {
    from: i32,
    to: StateChangeTarget,
    by: Goer,
}

/// The key that says where a controller of `kind` takes its own player, for those that do:
/// `ChangeState` and `SelfState` go where `value` says, and a `HitOverride` goes where its
/// `stateno` says when its player is hit. The fight also moves a player to states of its
/// own that no controller names: being hit or guarding, landing, getting up, a round's end,
/// and walking, jumping or crouching on its buttons. Those come of what happens to it, not
/// of where its code goes, and aren't followed.
fn state_change_key(kind: &ControllerKind) -> Option<&'static str> {
    match kind {
        ControllerKind::ChangeState(_) | ControllerKind::SelfState(_) => Some("value"),
        ControllerKind::HitOverride(_) => Some("stateno"),
        _ => None,
    }
}

/// Where the helper the `Helper` of `section` makes runs: the state it starts in (the first
/// state when that isn't written, or when it is written as a negative number), and the states
/// it runs on every tick, as far as its `keyctrl` and `helpertype` say: a `keyctrl` that isn't
/// the number 0 may read the buttons and run the -1 state.
fn helper_goes_to(section: &TextSection, names: &mut Names) -> Vec<StateChangeTarget> {
    let start = match written_state(section, "stateno", names) {
        None => StateChangeTarget::Number(HELPER_FIRST_STATE),
        Some(StateChangeTarget::Number(number)) => StateChangeTarget::Number(number.max(LOWEST_STATE_LANDED_IN)),
        Some(other) => other,
    };
    let mut goes_to = vec![start];
    let reads_buttons = !matches!(
        written_state(section, "keyctrl", names),
        None | Some(StateChangeTarget::Number(0))
    );
    if reads_buttons {
        goes_to.push(StateChangeTarget::EveryTick(STATE_OF_THE_BUTTONS));
    }
    let stands_as_a_player = section
        .text("helpertype")
        .and_then(HelperType::from_text)
        .is_some_and(|kind| kind == HelperType::Player);
    if stands_as_a_player {
        goes_to.extend(STATES_OF_A_PLAYER.map(StateChangeTarget::EveryTick));
    }
    goes_to
}

/// Where `key` of `section` says to go: `None` when it isn't written, and
/// [`StateChangeTarget::Unknown`] when it isn't a number known before the fight.
fn written_state(section: &TextSection, key: &str, names: &mut Names) -> Option<StateChangeTarget> {
    let text = section.text(key)?;
    let number = parse_expression_list(text, names)
        .ok()
        .and_then(|nodes| nodes.first().cloned().flatten())
        .and_then(|node| constant(&node))
        .filter(|number| number.fract() == 0.0);
    Some(number.map_or(StateChangeTarget::Unknown, |number| {
        StateChangeTarget::Number(number as i32)
    }))
}

/// Marks each of `states` that can lead to a hit ([`StateDefinition::leads_to_a_hit`]): one
/// that can hit, or that `changes` its player makes take into one that leads to a hit, however
/// many changes on. And each that sends out what leads to a hit
/// ([`StateDefinition::sends_what_leads_to_a_hit`]): one that makes a helper that starts in, or
/// runs on every tick, a state that leads to a hit or sends out what does, or that its player's
/// changes take into one that sends. A change to where isn't known before the fight, or to a
/// state the character hasn't, leads to a hit as far as anyone can tell, and a helper made
/// there is one that does. Marks are only ever added, so a loop of states, or of helpers
/// making helpers, ends once a pass adds none.
fn mark_what_leads_to_a_hit(states: &mut [StateDefinition], changes: &[StateChangeWritten]) {
    let index_of =
        |states: &[StateDefinition], number: i32| states.binary_search_by_key(&number, |state| state.number).ok();
    for state in states.iter_mut() {
        state.leads_to_a_hit = state.can_hit;
        state.sends_what_leads_to_a_hit = false;
    }
    // Whether the state `to` names is one that `marked` says of, as far as anyone can tell.
    let goes_where =
        |states: &[StateDefinition], to: StateChangeTarget, marked: &dyn Fn(&StateDefinition) -> bool| match to {
            StateChangeTarget::Unknown => true,
            StateChangeTarget::Number(to) => index_of(states, to).is_none_or(|to| marked(&states[to])),
            StateChangeTarget::EveryTick(to) => index_of(states, to).is_some_and(|to| marked(&states[to])),
        };
    let anything = |state: &StateDefinition| state.leads_to_a_hit || state.sends_what_leads_to_a_hit;
    loop {
        let mut marked = false;
        for change in changes {
            let Some(from) = index_of(states, change.from) else {
                continue;
            };
            let (leads, sends) = match change.by {
                Goer::ItsPlayer => (
                    goes_where(states, change.to, &|state| state.leads_to_a_hit),
                    !matches!(change.to, StateChangeTarget::Unknown)
                        && goes_where(states, change.to, &|state| state.sends_what_leads_to_a_hit),
                ),
                Goer::AHelperItMakes => (false, goes_where(states, change.to, &anything)),
            };
            let state = &mut states[from];
            if leads && !state.leads_to_a_hit {
                state.leads_to_a_hit = true;
                marked = true;
            }
            if sends && !state.sends_what_leads_to_a_hit {
                state.sends_what_leads_to_a_hit = true;
                marked = true;
            }
        }
        if !marked {
            return;
        }
    }
}

fn error_in(section: &TextSection, message: impl Into<String>) -> StateError {
    StateError {
        section: section.name().to_string(),
        message: message.into(),
    }
}

/// The number of a `[Statedef N]`, which may have a name after a comma. Every digit counts,
/// as `stateno` and `ChangeState` reach it by its exact number: helpers' states are often
/// numbered past what a float keeps whole. One with no number is state 0.
fn state_number_of(section: &TextSection) -> Option<i32> {
    let rest = section
        .name_after(STATE_DEFINITION_SECTION)
        .filter(|rest| !rest.is_empty())?;
    Some(parse_whole_integer(rest).unwrap_or(0))
}

/// Whether it is a `[State N, label]`, which isn't a `[Statedef N]`. The number and the label
/// can both be left out. The docs always write them, but a character author says that `[State]`
/// is all a controller needs:
/// <https://mugenguild.com/forum/topics/commonlyused-controllers-cns-169596.msg2172888.html#msg2172888>
/// Ikemen-GO reads `[State ]` too, but ends the state at a `[State]` with no space, which drops
/// the controllers after it:
/// <https://github.com/ikemen-engine/Ikemen-GO/blob/6a09392477650c527c75575a64dd728a2c200c8c/src/compiler.go#L7286>
fn is_controller_section(section: &TextSection) -> bool {
    section.name_after(CONTROLLER_SECTION).is_some()
}

/// The trigger lines of the controller `section`, compiled, in the order they are written, as
/// far as they are ever reached. Follows Ikemen-GO, and the docs on a gap in the numbers:
///
/// - Lines are read in the order written. One read while a lower number hasn't been read yet
///   lies past a gap: an error in it is passed over, and the line dropped. An error in any other
///   line, `triggerall` included, leaves the controller out, and so does a line written blank,
///   wherever it is.
/// - Of the lines kept, a group past the first number none of them has is never reached, and is
///   left out: with `trigger1`, `trigger2` and `trigger4`, `trigger4` is never read.
pub(crate) fn read_trigger_lines(section: &TextSection, names: &mut Names) -> Result<Vec<TriggerLine>, StateError> {
    let mut lines = Vec::new();
    let mut numbers = TriggerNumbersRead::default();
    for entry in section.entries() {
        let Some(group) = trigger_group(entry.key) else {
            continue;
        };
        if entry.value.trim().is_empty() {
            return Err(error_in(section, format!("{} is written blank", entry.key)));
        }
        let past_a_gap = numbers.is_past_a_gap(group);
        match parse_expression(entry.value, names) {
            Ok(node) => {
                numbers.add(group);
                lines.push(TriggerLine { group, node });
            }
            Err(_) if past_a_gap => {}
            Err(error) => return Err(error_in(section, format!("{}: {error}", entry.value))),
        }
    }
    let last_reached = numbers.reached;
    lines.retain(|line| line.group == ALL_GROUPS || line.group <= last_reached);
    Ok(lines)
}

/// The `triggerN` numbers of a controller read so far, as its lines are read in order.
#[derive(Default)]
struct TriggerNumbersRead {
    /// Every number from 1 up to this one has been read.
    reached: u16,
    /// Numbers read above `reached + 1`, past a gap.
    beyond: Vec<u16>,
}

impl TriggerNumbersRead {
    /// Whether a line of `group`, read now, lies past a gap: a number below it hasn't been read.
    fn is_past_a_gap(&self, group: u16) -> bool {
        group != ALL_GROUPS && u32::from(group) > u32::from(self.reached) + 1
    }

    fn add(&mut self, group: u16) {
        let next = |reached: u16| u32::from(reached) + 1;
        if group == ALL_GROUPS || group <= self.reached {
            return;
        }
        if u32::from(group) != next(self.reached) {
            self.beyond.push(group);
            return;
        }
        self.reached = group;
        while let Some(place) = self
            .beyond
            .iter()
            .position(|number| u32::from(*number) == next(self.reached))
        {
            self.reached = self.beyond.swap_remove(place);
        }
    }
}

/// The group of a `trigger` key. A key is `trigger` and a number or `triggerall`, and
/// anything longer is some other parameter. Only the key's first word counts, so `trigger1 time =5`
/// is `trigger1 = 5`, as Ikemen-GO reads it.
pub(crate) fn trigger_group(key: &str) -> Option<u16> {
    let key = key.split_ascii_whitespace().next()?;
    if key.eq_ignore_ascii_case(ALL_GROUPS_TRIGGER) {
        return Some(ALL_GROUPS);
    }
    let digits = mugen_text::strip_prefix_ignore_case(key, TRIGGER_PREFIX)?;
    // Follows Ikemen-GO: digits alone, with no leading zero, from 1 up. A sign, a leading zero
    // or 0 makes the key some other parameter (`trigger01`, `trigger+1`, `trigger0`). Ikemen-GO
    // reads up to 65536, one past the largest group here, which only a controller with every
    // number below it could reach.
    let is_number = !digits.is_empty() && !digits.starts_with('0') && digits.bytes().all(|byte| byte.is_ascii_digit());
    if !is_number {
        return None;
    }
    digits.parse::<u16>().ok()
}

/// What a state's letter says: `None` inside when it is `U`, and the default when it isn't
/// written. `None` outside when it isn't a letter it knows.
fn read_letter<T: Copy>(
    written: Option<&str>,
    default: Option<T>,
    read: impl Fn(&str) -> Option<T>,
) -> Option<Option<T>> {
    match written {
        None => Some(default),
        Some(written) if is_unchanged(written) => Some(None),
        Some(written) => read(written).map(Some),
    }
}

#[cfg(test)]
mod tests {
    use mugen_expressions::HitAttributes;

    use super::*;
    use crate::{BindPoint, ControllerKind, HitFlags, PriorityClass};

    const COMMANDS: &str = "[Command]\nname = \"holdfwd\"\ncommand = /$F\n";

    fn commands() -> CommandList {
        CommandList::from_text(&TextFile::parse(COMMANDS), mugen_text::NO_LANGUAGE)
    }

    /// The states of `files`, and what of them couldn't be read.
    fn build_with_problems(files: &[&str]) -> (CharacterStates, Vec<StateError>) {
        let mut builder = StatesBuilder::new(&commands());
        for file in files {
            let mut cursor = StateFileCursor::new(TextFile::parse(file), true);
            while !builder.advance(&mut cursor, 1).unwrap() {}
        }
        let problems = builder.problems().to_vec();
        (builder.finish(), problems)
    }

    /// The states of `files`, or the first thing of them that couldn't be read.
    fn build(files: &[&str]) -> Result<CharacterStates, StateError> {
        let (states, problems) = build_with_problems(files);
        problems.into_iter().next().map_or(Ok(states), Err)
    }

    const STATE: &str = "\
[Statedef 20, walking]
type = C
movetype = U
physics = a
anim = 20
velset = 1, 2
ctrl = 0

[State 20, 1]
type = ChangeState
trigger1 = command = \"holdfwd\"
value = 0
ctrl = 1

[State 20, 2]
type = Zoom
trigger1 = time = 3
persistent = 0

[Statedef -1]
type = A
[State -1, 1]
type = Null
trigger1 = 1
persistent = 0
";

    #[test]
    fn it_reads_a_state_and_its_controllers() {
        let states = build(&[STATE]).unwrap();
        assert_eq!(states.state_count(), 2);
        let walking = states.state(states.index_of(20).unwrap());
        assert_eq!(walking.state_type, Some(StateType::Crouching));
        assert_eq!(walking.move_type, None);
        assert_eq!(walking.physics, Some(Physics::Air));
        assert!(walking.animation.is_some() && walking.velocity_x.is_some() && walking.velocity_y.is_some());
        assert_eq!(walking.persistence_cell_count, 1);
        assert_eq!(states.index_of(21), None);
        assert_eq!(states.controller_count(), 3);
        assert!(matches!(states.controller(0).kind, ControllerKind::ChangeState(_)));
        assert!(matches!(states.controller(1).kind, ControllerKind::Zoom(_)));
        assert_eq!(states.controller(1).persistence, Persistence::OnceInState);
    }

    #[test]
    fn a_controller_that_cant_be_read_is_left_out_and_noted_and_the_rest_stays() {
        for (unread, message) in [
            ("type = Nonsense\ntrigger1 = 1", "no controller is called nonsense"),
            ("trigger1 = 1", "a controller needs a type"),
            (
                "type = Null\ntrigger1 = GetHitVar(nonsense)",
                "invalid gethitvar: nonsense",
            ),
            (
                "type = VelSet\ntrigger1 = 1\nx = Const(size.nonsense)",
                "invalid const: size.nonsense",
            ),
            ("type = Null\ntrigger1 = nonsense", "nonsense"),
            ("type = Null\ntriggerall = 1", "a controller needs a trigger1"),
        ] {
            let (states, problems) = build_with_problems(&[&format!(
                "[Statedef 20]\nanim = 20\n[State 20, 1]\ntype = Turn\ntrigger1 = 1\npersistent = 0\n\
                 [State 20, 2]\n{unread}\npersistent = 0\n\
                 [State 20, 3]\ntype = Gravity\ntrigger1 = 1\npersistent = 0\n"
            )]);
            assert_eq!(states.controller_count(), 2, "{unread}");
            assert_eq!(states.controller(0).kind, ControllerKind::Turn, "{unread}");
            assert_eq!(states.controller(1).kind, ControllerKind::Gravity, "{unread}");
            let state = states.state(states.index_of(20).unwrap());
            assert_eq!(state.persistence_cell_count, 2, "{unread}");
            assert_eq!(problems.len(), 1, "{unread}");
            assert_eq!(problems[0].section, "State 20, 2");
            assert!(problems[0].message.contains(message), "{}", problems[0]);
        }
    }

    #[test]
    fn a_state_parameter_that_cant_be_read_counts_as_not_written_and_is_noted() {
        let (states, problems) = build_with_problems(&[
            "[Statedef 20]\ntype = Q\nmovetype = Q\nphysics = Q\nanim = nonsense\nvelset = 1, nonsense\nctrl = 0\n",
        ]);
        let state = states.state(states.index_of(20).unwrap());
        assert_eq!(state.state_type, Some(StateType::Standing));
        assert_eq!(state.move_type, Some(MoveType::Idle));
        assert_eq!(state.physics, Some(Physics::None));
        assert!(state.animation.is_none() && state.velocity_x.is_none() && state.velocity_y.is_none());
        assert!(state.control.is_some(), "what can be read is");
        assert_eq!(problems.len(), 5, "{problems:?}");
        assert!(problems.iter().all(|problem| problem.section == "Statedef 20"));
    }

    /// A state is found by the number written, every digit of it: a float would read
    /// 90000005 as 90000008, and a helper sent to 90000005 would find no state.
    #[test]
    fn a_state_numbered_past_what_a_float_keeps_whole_is_found_by_its_number() {
        let states =
            build(&["[Statedef 90000005]\ntype = A\nctrl = 0\n[State 90000005, 1]\ntype = Null\ntrigger1 = 1\n"])
                .unwrap();
        assert!(states.index_of(90_000_005).is_some());
        assert_eq!(states.index_of(90_000_008), None);
    }

    /// A state can hit when its code holds something that hits, whether or not its triggers
    /// ever pass, or when it may keep the attack it was entered with. Pushing, moving and an
    /// attack box in its picture are no hit.
    #[test]
    fn a_state_can_hit_by_what_its_code_holds() {
        let state = |number: i32, header: &str, controller: &str| {
            format!(
                "[Statedef {number}]\nmovetype = A\n{header}\
                 [State {number}, push]\ntype = PlayerPush\ntrigger1 = 1\nvalue = 1\n{controller}"
            )
        };
        let never = |kind: &str, parameters: &str| format!("[State never]\ntype = {kind}\ntrigger1 = 0\n{parameters}");
        let file = [
            state(1, "", ""),
            state(2, "", &never("HitDef", "attr = S, NA\n")),
            state(3, "", &never("ReversalDef", "reversal.attr = SCA, AA\n")),
            state(4, "", &never("Projectile", "attr = S, NP\n")),
            state(5, "", &never("TargetState", "value = 5000\n")),
            state(6, "", &never("TargetLifeAdd", "value = -10\n")),
            state(7, "hitdefpersist = 1\n", ""),
            state(8, "", &never("TargetVelSet", "x = 1\n")),
            state(9, "", &never("Helper", "stateno = 2\n")),
        ]
        .concat();
        let states = build(&[&file]).unwrap();
        let can_hit = |number: i32| states.state(states.index_of(number).unwrap()).can_hit;
        assert!(!can_hit(1), "pushing");
        for number in 2..=7 {
            assert!(can_hit(number), "state {number}");
        }
        assert!(!can_hit(8), "moving whoever it holds");
        assert!(!can_hit(9), "making a helper, whose own state says");
    }

    /// A state leads to a hit when it can hit, or goes on, however many changes away, to one
    /// that can: by `ChangeState`, `SelfState` or a `HitOverride`'s state, wherever that is
    /// written as a number. A loop that never reaches a hit leads to none; a change to a state
    /// worked out in the fight, or to one the character hasn't, may lead anywhere. A
    /// `HitOverride` to a negative state goes nowhere.
    #[test]
    fn a_state_leads_to_a_hit_by_where_its_changes_go() {
        let goes = |number: i32, kind: &str, key: &str, to: &str| {
            format!(
                "[Statedef {number}]\nmovetype = A\n[State {number}, go]\ntype = {kind}\ntrigger1 = 0\n{key} = {to}\n"
            )
        };
        let file = [
            "[Statedef 1]\nmovetype = A\n[State 1, hit]\ntype = HitDef\ntrigger1 = 0\nattr = S, NA\n".to_string(),
            goes(2, "ChangeState", "value", "1"),
            goes(3, "SelfState", "value", "2"),
            goes(4, "HitOverride", "stateno", "3"),
            goes(5, "ChangeState", "value", "6"),
            goes(6, "ChangeState", "value", "5"),
            goes(7, "ChangeState", "value", "var(0)"),
            goes(8, "ChangeState", "value", "99"),
            goes(9, "HitOverride", "stateno", "-1"),
            goes(10, "ChangeState", "value", "4 * 2 - 3"),
        ]
        .concat();
        let states = build(&[&file]).unwrap();
        let leads = |number: i32| states.state(states.index_of(number).unwrap()).leads_to_a_hit;
        for number in [1, 2, 3, 4, 7, 8] {
            assert!(leads(number), "state {number}");
        }
        for number in [5, 6, 9, 10] {
            assert!(!leads(number), "state {number}");
        }
    }

    /// Follows Ikemen-GO: a `HitOverride` with a negative `stateno`, or none, leaves its player's
    /// state alone, and a `ChangeState` or `SelfState` to a negative number lands in state 0.
    #[test]
    fn a_negative_state_number_is_no_change_for_a_hit_override_and_state_0_for_a_change() {
        let goes = |number: i32, kind: &str, parameters: &str| {
            format!("[Statedef {number}]\n[State {number}, go]\ntype = {kind}\ntrigger1 = 0\n{parameters}\n")
        };
        let file = [
            "[Statedef 0]\nmovetype = A\n[State 0, hit]\ntype = HitDef\ntrigger1 = 0\nattr = S, NA\n".to_string(),
            goes(1, "HitOverride", "attr = SCA, AA\nstateno = -1"),
            goes(2, "HitOverride", "attr = SCA, AA\nstateno = -2"),
            goes(3, "HitOverride", "attr = SCA, AA\nstateno = -100"),
            goes(4, "HitOverride", "attr = SCA, AA"),
            goes(5, "HitOverride", "attr = SCA, AA\nstateno = 0"),
            goes(6, "ChangeState", "value = -1"),
            goes(7, "SelfState", "value = -20"),
        ]
        .concat();
        let states = build(&[&file]).unwrap();
        let leads = |number: i32| states.state(states.index_of(number).unwrap()).leads_to_a_hit;
        for number in [1, 2, 3, 4] {
            assert!(!leads(number), "state {number}");
        }
        for number in [5, 6, 7] {
            assert!(leads(number), "state {number}");
        }
    }

    /// A state that makes a helper sends out what leads to a hit when the helper leads to one:
    /// where it starts, which is the first state when it doesn't say, or anywhere when that is
    /// worked out in the fight, and the -1 state when it reads the buttons, the -3 and -2 when
    /// it stands as a player does. Helpers making helpers are followed however far, and a loop
    /// of them that never reaches a hit sends none. Its own player isn't on its way to a hit
    /// for it: that stays told apart.
    #[test]
    fn a_state_that_makes_a_helper_sends_what_leads_to_a_hit_by_what_the_helper_does() {
        let makes = |number: i32, parameters: &str| {
            format!(
                "[Statedef {number}]\nmovetype = A\n[State {number}, make]\ntype = Helper\ntrigger1 = 0\n{parameters}"
            )
        };
        let idle = |number: i32| {
            format!("[Statedef {number}]\n[State {number}, push]\ntype = PlayerPush\ntrigger1 = 1\nvalue = 1\n")
        };
        let file = [
            idle(0),
            "[Statedef 1]\nmovetype = A\n[State 1, hit]\ntype = HitDef\ntrigger1 = 0\nattr = S, NA\n".to_string(),
            "[Statedef 2]\n[State 2, go]\ntype = ChangeState\ntrigger1 = 0\nvalue = 1\n".to_string(),
            idle(3),
            "[Statedef -1]\n[State -1, go]\ntype = ChangeState\ntrigger1 = 0\nvalue = 1\n".to_string(),
            makes(11, "stateno = 1\n"),
            makes(12, "stateno = 2\n"),
            makes(13, "stateno = var(0)\n"),
            makes(14, "stateno = 15\n"),
            makes(15, "stateno = 11\n"),
            makes(16, "stateno = 3\nkeyctrl = 1\n"),
            makes(17, "stateno = 3\nkeyctrl = var(1)\n"),
            makes(21, "stateno = 3\n"),
            makes(22, ""),
            makes(23, "stateno = -5\n"),
            makes(24, "stateno = 24\n"),
            makes(25, "stateno = 3\nkeyctrl = 0\n"),
            makes(26, "stateno = 3\nhelpertype = player\n"),
            "[Statedef 31]\nmovetype = A\n[State 31, go]\ntype = ChangeState\ntrigger1 = 0\nvalue = 11\n".to_string(),
        ]
        .concat();
        let states = build(&[&file]).unwrap();
        let state = |number: i32| states.state(states.index_of(number).unwrap());
        for number in [11, 12, 13, 14, 15, 16, 17, 31] {
            assert!(state(number).sends_what_leads_to_a_hit, "state {number}");
            assert!(!state(number).leads_to_a_hit, "state {number}'s own player");
        }
        for number in [21, 22, 23, 24, 25, 26] {
            assert!(!state(number).sends_what_leads_to_a_hit, "state {number}");
        }
    }

    #[test]
    fn a_state_that_doesnt_say_stands_idle_with_no_physics() {
        let states = build(&["[Statedef 1]\n[State 1, 1]\ntype = Null\ntrigger1 = 1\n"]).unwrap();
        let state = states.state(0);
        assert_eq!(state.state_type, Some(StateType::Standing));
        assert_eq!(state.move_type, Some(MoveType::Idle));
        assert_eq!(state.physics, Some(Physics::None));
    }

    #[test]
    fn negative_states_read_no_parameters_and_ignore_persistent() {
        let states = build(&[STATE]).unwrap();
        let negative = states.state(states.negative_states()[2].unwrap());
        assert_eq!(negative.number, -1);
        assert_eq!(negative.persistence_cell_count, 0);
        assert_eq!(states.controller(2).held_until_cell, None);
        assert_eq!(states.negative_states()[0], None);
    }

    #[test]
    fn the_first_file_to_define_a_number_has_it_even_for_negative_states() {
        let first = "[Statedef -1]\n[State -1, 1]\ntype = Null\ntrigger1 = 1\n";
        let second = "[Statedef -1]\n[State -1, 1]\ntype = Turn\ntrigger1 = 1\n[Statedef 7]\n[State 7, 1]\ntype = Turn\ntrigger1 = 1\n";
        let states = build(&[first, second]).unwrap();
        assert_eq!(states.state_count(), 2);
        assert_eq!(states.controller(0).kind, ControllerKind::Null);
        assert_eq!(states.controller(1).kind, ControllerKind::Turn);
        assert_eq!(states.controller_count(), 2);
    }

    #[test]
    fn the_first_definition_of_a_number_in_one_file_has_it_whole() {
        // Each definition has its own parameter and its own controller: the second leaves
        // nothing of itself.
        let file = "[Statedef 5]\nanim = 11\n[State 5, 1]\ntype = Null\ntrigger1 = 1\n\
                    [Statedef 5]\nctrl = 0\n[State 5, 1]\ntype = Turn\ntrigger1 = 1\n\
                    [Statedef -2]\n[State -2, 1]\ntype = Null\ntrigger1 = 1\n\
                    [Statedef -2]\n[State -2, 1]\ntype = Turn\ntrigger1 = 1\n";
        let states = build(&[file]).unwrap();
        assert_eq!(states.state_count(), 2);
        assert_eq!(states.controller_count(), 2);
        assert!((0..2).all(|number| states.controller(number).kind == ControllerKind::Null));
        let state = states.state(states.index_of(5).unwrap());
        assert!(state.animation.is_some(), "the first's parameter");
        assert!(state.control.is_none(), "and not the second's");
    }

    /// A number defined again, in the same file or in a later one, as a common state the character
    /// overrides, is passed over unread.
    #[test]
    fn a_later_definition_is_passed_over_unread() {
        let first = "[Statedef 5]\nanim = 11\n[State 5, 1]\ntype = Null\ntrigger1 = 1\n";
        let broken = [
            "[State 5, 1]\ntype = Nonsense\ntrigger1 = 1\n",
            "[State 5, 1]\ntype = Null\ntrigger1 = command = \"missing\"\n",
        ];
        for controller in broken {
            let again = format!("[Statedef 5]\nctrl = 0\n{controller}");
            let in_the_same_file = build(&[&format!("{first}{again}")]).unwrap();
            assert_eq!(in_the_same_file.controller_count(), 1, "{controller}");
            let in_a_later_file = build(&[first, &again]).unwrap();
            assert_eq!(in_a_later_file.controller_count(), 1, "{controller}");
        }
        let again = "[Statedef 5]\nctrl = 0\n[State 5, 1]\ntype = Turn\ntrigger1 = 1\n[State 5, 2]\ntype = Zoom\ntrigger1 = 1\npersistent = 0\n";
        for files in [
            vec![first.to_string(), again.to_string()],
            vec![format!("{first}{again}")],
        ] {
            let files: Vec<&str> = files.iter().map(String::as_str).collect();
            let states = build(&files).unwrap();
            assert_eq!(states.state_count(), 1);
            assert_eq!(states.controller_count(), 1);
            assert_eq!(states.controller(0).kind, ControllerKind::Null);
            let state = states.state(states.index_of(5).unwrap());
            assert!(
                state.animation.is_some() && state.control.is_none(),
                "the first's parameters"
            );
            assert_eq!(state.persistence_cell_count, 0);
            assert_eq!(
                states.cell_count(),
                states.first_persistence_cell(),
                "no cell of the second's"
            );
        }
        // A later file's definition, set aside, leaves a state it defines after it whole.
        let states = build(&[
            first,
            &format!("{again}[Statedef 6]\n[State 6, 1]\ntype = Turn\ntrigger1 = 1\n"),
        ])
        .unwrap();
        assert_eq!(states.controller_count(), 2);
        assert_eq!(states.controller(1).kind, ControllerKind::Turn);
    }

    #[test]
    fn a_velset_of_one_value_leaves_the_other_velocity_as_it_was() {
        let file = "[Statedef 5]\nvelset = 0\n[State 5, 1]\ntype = Null\ntrigger1 = 1\n";
        let states = build(&[file]).unwrap();
        let state = states.state(states.index_of(5).unwrap());
        assert!(state.velocity_x.is_some());
        assert!(state.velocity_y.is_none(), "the part it doesn't write");
    }

    #[test]
    fn a_priority_may_hold_a_redirections_comma_and_ends_with_a_class_only_when_one_is_written() {
        let hit = |priority: &str| {
            let file = format!(
                "[Statedef 1]\nmovetype = A\n[State 1, hit]\ntype = HitDef\ntrigger1 = 1\nattr = S, NA\n\
                 priority = {priority}\n"
            );
            build(&[&file]).map(|states| {
                let hit = states.hit_definition(0);
                (hit.priority.is_some(), hit.priority_class)
            })
        };
        assert_eq!(hit("4, Miss").unwrap(), (true, PriorityClass::Miss));
        assert_eq!(hit("4").unwrap(), (true, PriorityClass::Hit));
        assert!(hit(", Miss").is_err(), "no number before the comma");
        assert!(hit(",").is_err(), "nothing but the comma");
        assert_eq!(hit("4,").unwrap(), (true, PriorityClass::Hit), "a comma and no class");
        assert_eq!(
            hit("3, dodge").unwrap(),
            (true, PriorityClass::Dodge),
            "by its first letter"
        );
        // The comma is the redirection's, inside the number: all of it is the number.
        assert_eq!(
            hit("6-((p2stateno = 620) && enemy,time > time)").unwrap(),
            (true, PriorityClass::Hit)
        );
        assert_eq!(hit("3 + (enemy, movetype = A)").unwrap(), (true, PriorityClass::Hit));
        assert_eq!(hit("enemy, time").unwrap(), (true, PriorityClass::Hit));
        assert_eq!(hit("4 + (enemy, time > 3), Miss").unwrap(), (true, PriorityClass::Miss));
        assert!(hit("4, Nonsense").is_err(), "a word that is no class");
        assert!(
            hit("4 + (enemy, time > 3), 2").is_err(),
            "a number where the class goes"
        );
    }

    #[test]
    fn a_controller_without_a_label_keeps_the_rest_of_the_state() {
        for header in ["[state ]", "[State]"] {
            let text = format!(
                "[Statedef 200]\n[State 200, Start]\ntype = Null\ntrigger1 = 1\n\
                 {header}\ntype = Turn\ntrigger1 = 0\n\
                 [State 200, End]\ntype = ChangeState\ntrigger1 = AnimTime = 0\nvalue = 0\nctrl = 1\n"
            );
            let states = build(&[&text]).unwrap();
            assert_eq!(states.controller_count(), 3, "{header}");
            assert!(matches!(states.controller(2).kind, ControllerKind::ChangeState(_)));
        }
    }

    #[test]
    fn controllers_end_at_the_first_other_section() {
        let text = "[Statedef 1]\n[State 1, 1]\ntype = Null\ntrigger1 = 1\n[Something]\n[State 1, 2]\ntype = Turn\n";
        assert_eq!(build(&[text]).unwrap().controller_count(), 1);
    }

    #[test]
    fn a_state_that_doesnt_read_is_an_error() {
        let refused = |controller: &str| {
            let text = format!("[Statedef 1]\n[State 1, 1]\n{controller}\n");
            build(&[&text]).is_err()
        };
        assert!(refused("type = Nonsense\ntrigger1 = 1"), "an unknown controller");
        assert!(refused("trigger1 = 1"), "no type");
        assert!(refused("type = Null\ntriggerall = 1"), "no trigger1");
        assert!(refused("type = ChangeState\ntrigger1 = 1"), "no value");
        assert!(
            refused("type = Null\ntrigger1 = command = \"nothing\""),
            "an unknown command"
        );
        assert!(
            refused("type = AssertSpecial\ntrigger1 = 1\nflag = nonsense"),
            "an unknown flag"
        );
        assert!(
            refused("type = StateTypeSet\ntrigger1 = 1\nstatetype = Q"),
            "a bad letter"
        );
        assert!(build(&["[Statedef 1]\ntype = Q\n[State 1, 1]\ntype = Null\ntrigger1 = 1\n"]).is_err());
    }

    /// A command file, the common states or a state file may hold no state: it adds none, and
    /// the character loads with the states its other files hold.
    #[test]
    fn a_file_read_for_states_that_holds_none_adds_none() {
        let no_states = "[Command]\nname = \"holdfwd\"\ncommand = /$F\n[Remap]\nx = x\n";
        let states = build(&[no_states, "", STATE]).unwrap();
        assert_eq!(states.state_count(), 2);
        assert_eq!(build(&[no_states]).unwrap().state_count(), 0);
    }

    #[test]
    fn a_hit_by_written_empty_is_hit_by_nothing() {
        let states = build(&["[Statedef 0]\n[State 0, 1]\ntype = HitBy\ntrigger1 = 1\nvalue =\nvalue2=\n"]).unwrap();
        let ControllerKind::HitBy(parameters) = states.controller(0).kind else {
            panic!("a HitBy");
        };
        assert_eq!((parameters.attributes, parameters.slot), (HitAttributes::NONE, 0));
    }

    #[test]
    fn bind_to_target_reads_where_on_the_target_after_its_position() {
        let states = build(&["[Statedef 0]
[State 0, 1]
type = BindToTarget
trigger1 = 1
pos = 10, -20, Head
[State 0, 2]
type = BindToTarget
trigger1 = 1
pos = target, const(size.mid.pos.x), 5,mid
[State 0, 3]
type = BindToTarget
trigger1 = 1
pos = 0, time
"])
        .unwrap();
        let point = |number| match states.controller(number).kind {
            ControllerKind::BindToTarget(parameters) => {
                (parameters.point, parameters.position.map(|value| value.is_some()))
            }
            _ => panic!("a BindToTarget"),
        };
        assert_eq!(point(0), (BindPoint::Head, [true, true]));
        assert_eq!(point(1), (BindPoint::Mid, [true, true]));
        assert_eq!(point(2), (BindPoint::Foot, [true, true]), "an expression, not a word");
        let refused = build(&["[Statedef 0]\n[State 0, 1]\ntype = BindToTarget\ntrigger1 = 1\npos = 0, 0, Knee\n"]);
        assert!(refused.is_err());
    }

    #[test]
    fn a_state_with_no_controllers_does_nothing_and_costs_no_character() {
        let states = build(&["[Statedef 1]\ntype = A\n"]).unwrap();
        assert_eq!(states.state_count(), 1);
        assert_eq!(states.controller_count(), 0);
    }

    #[test]
    fn variables_can_be_written_in_each_form() {
        let states = build(&["[Statedef 1]
[State 1, 1]
type = VarSet
trigger1 = 1
sysvar(1) = 3
[State 1, 2]
type = VarAdd
trigger1 = 1
v = 4
value = 2
[State 1, 3]
type = VarSet
trigger1 = 1
fv = 1
value = 2.5
[State 1, 4]
type = VarSet
trigger1 = 1
fvar(var(0)) = 1
[State 1, 5]
type = VarSet
trigger1 = 1
var (19) = 0
[State 1, 6]
type = VarSet
trigger1 = 1
SysFVar  (2) = 0
"])
        .unwrap();
        let kinds: Vec<_> = (0..6)
            .map(|number| match states.controller(number).kind {
                ControllerKind::VariableSet(write) | ControllerKind::VariableAdd(write) => write.kind,
                other => panic!("{other:?}"),
            })
            .collect();
        use crate::VariableKind::{Float, Int, SystemFloat, SystemInt};
        assert_eq!(kinds, [SystemInt, Int, Float, Float, Int, SystemFloat]);
    }

    /// Follows Ikemen-GO: past a gap, even a line naming a missing command does no harm. One the
    /// groups reach still leaves the controller out.
    #[test]
    fn a_group_past_a_gap_in_the_numbers_is_never_read() {
        let gap = "[Statedef 1]\n[State 1, 1]\ntype = Null\ntrigger1 = 0\ntrigger3 = Command = \"missing\"\n";
        assert!(build(&[gap]).is_ok());
        let reached = "[Statedef 1]\n[State 1, 1]\ntype = Null\ntrigger1 = 0\ntrigger2 = Command = \"missing\"\n";
        assert!(build(&[reached]).is_err());
        let shared = "[Statedef 1]\n[State 1, 1]\ntype = Null\ntrigger1 = 0\ntriggerall = Command = \"missing\"\n";
        assert!(build(&[shared]).is_err());
    }

    /// Whether a line lies past a gap is decided as it is read, as Ikemen-GO does: a broken
    /// `trigger3` written before `trigger2` is dropped, and one that reads is kept and reached
    /// once `trigger2` comes. A blank line leaves the controller out wherever it is.
    #[test]
    fn a_line_is_past_a_gap_when_it_is_read_before_a_lower_number() {
        let lines = |triggers: &str| {
            let file = TextFile::parse(&format!("[State 1, 1]\ntype = Null\n{triggers}\n"));
            read_trigger_lines(&file.sections()[0], &mut Names::new(commands().names().iter().cloned()))
                .map(|lines| lines.iter().map(|line| line.group).collect::<Vec<_>>())
        };
        assert_eq!(
            lines("trigger1 = 1\ntrigger3 = Command = \"missing\"\ntrigger2 = 1"),
            Ok(vec![1, 2])
        );
        assert_eq!(lines("trigger1 = 1\ntrigger3 = 1\ntrigger2 = 1"), Ok(vec![1, 3, 2]));
        assert_eq!(lines("trigger1 = 1\ntrigger2 = 1\ntrigger4 = 1"), Ok(vec![1, 2]));
        assert_eq!(lines("trigger2 = 1\ntriggerall = 1"), Ok(vec![0]), "no trigger1");
        assert_eq!(
            lines("trigger1 = 1\ntrigger3 = 1\ntrigger3 = )\ntrigger2 = 1\ntrigger3 = 2"),
            Ok(vec![1, 3, 2, 3])
        );
        assert!(lines("trigger1 = 1\ntrigger3 = 1\ntrigger2 = 1\ntrigger3 = )").is_err());
        assert!(lines("trigger1 = 1\ntrigger3 =").is_err(), "blank, past a gap");
        assert!(lines("trigger1 =").is_err(), "blank");
        assert!(lines("triggerall =\ntrigger1 = 1").is_err(), "blank");
    }

    /// Follows Ikemen-GO: `trigger`, then digits with no sign or leading zero, from 1 up to the
    /// largest group; anything else is some other parameter.
    #[test]
    fn a_trigger_number_is_digits_from_1() {
        assert_eq!(trigger_group("trigger1"), Some(1));
        assert_eq!(trigger_group("trigger12"), Some(12));
        assert_eq!(trigger_group("TRIGGER3"), Some(3));
        assert_eq!(trigger_group("triggerall"), Some(ALL_GROUPS));
        assert_eq!(trigger_group("TRIGGERALL"), Some(ALL_GROUPS));
        assert_eq!(trigger_group("trigger65535"), Some(u16::MAX));
        for key in [
            "trigger01",
            "trigger+1",
            "trigger-1",
            "trigger0",
            "trigger65536",
            "trigger65537",
            "trigger",
            "trigger1a",
            "triggerallx",
        ] {
            assert_eq!(trigger_group(key), None, "{key}");
        }
    }

    /// Follows Ikemen-GO, which passes over what stands between the key's name and its `=`.
    #[test]
    fn only_the_first_word_of_a_trigger_key_counts() {
        assert_eq!(trigger_group("trigger1 time"), Some(1));
        assert_eq!(trigger_group("trigger2 p2dist x <"), Some(2));
        assert_eq!(trigger_group("triggerall\tx"), Some(ALL_GROUPS));
        assert_eq!(trigger_group("trigger1time"), None);
        assert_eq!(trigger_group("trigger x"), None);
        let states = build(&["[Statedef 1]\n[State 1, 1]\ntype = Null\ntrigger1 time =5\n"]).unwrap();
        assert_eq!(states.controller_count(), 1);
    }

    fn pause_controller(kind: &str, parameter: &str) -> Result<ControllerKind, StateError> {
        let file = format!("[Statedef 1]\n[State 1, 1]\ntype = {kind}\ntrigger1 = 1\n{parameter}\ntime = 30\n");
        build(&[&file]).map(|states| states.controller(0).kind)
    }

    #[test]
    fn a_super_pause_keeps_the_default_of_a_pause_value_it_cant_read() {
        for parameter in [
            "pausebg = 1 (winmugen only)",
            "pausebg = ))) not an expression (((",
            "endcmdbuftime = 1 (note)",
            "movetime = 1 (note)",
        ] {
            let Ok(ControllerKind::SuperPause(super_pause)) = pause_controller("SuperPause", parameter) else {
                panic!("{parameter} should load");
            };
            let pause = super_pause.pause;
            assert_eq!(
                (pause.move_time, pause.end_command_buffer_time, pause.pause_background),
                (None, None, None),
                "{parameter}"
            );
        }
        let Ok(ControllerKind::SuperPause(super_pause)) = pause_controller("SuperPause", "pausebg = 0") else {
            panic!("pausebg = 0 should load");
        };
        assert!(
            super_pause.pause.pause_background.is_some(),
            "a value it can read is kept"
        );
    }

    fn one_controller(kind: &str, parameters: &str) -> Result<ControllerKind, StateError> {
        let file = format!("[Statedef 1]\n[State 1, 1]\ntype = {kind}\ntrigger1 = 1\n{parameters}\n");
        build(&[&file]).map(|states| states.controller(0).kind)
    }

    #[test]
    fn a_play_sound_needs_a_value() {
        assert!(one_controller("PlaySnd", "channel = 2").is_err());
        assert!(one_controller("PlaySnd", "value =\nchannel = 2").is_err());
        let Ok(ControllerKind::PlaySound(sound)) = one_controller("PlaySnd", "value = 1, 0") else {
            panic!("a value should load");
        };
        assert!(sound.sound.group.is_some() && sound.sound.number.is_some());
    }

    /// `anim` of `ChangeState` and `SelfState` is an expression, as the documentation gives it,
    /// naming one of the character's actions. A letter before the number, which Ikemen-GO reads
    /// as its own feature, doesn't compile, and leaves the controller out as any parameter that
    /// doesn't.
    #[test]
    fn a_state_change_anim_is_an_expression() {
        for kind in ["ChangeState", "SelfState"] {
            for written in ["anim = 5", "anim = 60 + 1", "anim = fvar(1)"] {
                let change = match one_controller(kind, &format!("value = 0\n{written}")) {
                    Ok(ControllerKind::ChangeState(change) | ControllerKind::SelfState(change)) => change,
                    other => panic!("{kind}, {written}: {other:?}"),
                };
                assert!(change.animation.is_some(), "{kind}, {written}");
            }
            for written in ["anim = F60", "anim = S20", "anim = )("] {
                assert!(
                    one_controller(kind, &format!("value = 0\n{written}")).is_err(),
                    "{kind}, {written}"
                );
            }
            let change = match one_controller(kind, "value = 0") {
                Ok(ControllerKind::ChangeState(change) | ControllerKind::SelfState(change)) => change,
                other => panic!("{kind} with no anim: {other:?}"),
            };
            assert_eq!(change.animation, None, "{kind}");
        }
    }

    /// A statedef's `anim` reads as a state change's does.
    #[test]
    fn a_statedef_anim_is_an_expression() {
        let states = build(&["[Statedef 5]\nanim = 5\n[Statedef 7]\n"]).unwrap();
        let state = |number| states.state(states.index_of(number).unwrap());
        assert!(state(5).animation.is_some());
        assert_eq!(state(7).animation, None);
        assert!(build(&["[Statedef 5]\nanim = F60\n"]).is_err());
    }

    /// What a `HitDef` (or `ReversalDef`) with `parameters` says, or why it doesn't load.
    fn hit_definition(kind: &str, parameters: &str) -> Result<HitDefinitionParameters, StateError> {
        let file = format!("[Statedef 1]\n[State 1, 1]\ntype = {kind}\ntrigger1 = 1\n{parameters}\n");
        let states = build(&[&file])?;
        match states.controller(0).kind {
            ControllerKind::HitDefinition(index) | ControllerKind::ReversalDefinition(index) => {
                Ok(states.hit_definition(index).clone())
            }
            other => panic!("{other:?}"),
        }
    }

    /// Follows Ikemen-GO and the docs: `reversal.attr` is required; written blank, as KFM does to
    /// stop reversing, it reverses nothing.
    #[test]
    fn a_reversal_needs_its_attributes_key() {
        assert!(hit_definition("ReversalDef", "pausetime = 1, 1").is_err());
        let blank = hit_definition("ReversalDef", "reversal.attr =").unwrap();
        assert_eq!(blank.reversal_attributes, Some(HitAttributes::NONE));
        let written = hit_definition("ReversalDef", "reversal.attr = SCA, AA").unwrap();
        assert_eq!(written.reversal_attributes, HitAttributes::from_text("SCA, AA"));
        assert_eq!(
            hit_definition("HitDef", "attr = S, NA").unwrap().reversal_attributes,
            None
        );
    }

    #[test]
    fn hit_attributes_with_a_letter_that_is_no_state_refuse_the_character() {
        assert!(hit_definition("HitDef", "attr = SX, NA").is_err());
        assert!(hit_definition("ReversalDef", "reversal.attr = Q").is_err());
        assert!(one_controller("HitBy", "value = SX, NA").is_err());
        assert!(one_controller("HitOverride", "attr = SX, NA\nstateno = 1").is_err());
        let loose = hit_definition("HitDef", "attr = S C, NA").unwrap();
        assert_eq!(loose.attributes, HitAttributes::from_text("S").unwrap());
    }

    /// Follows Ikemen-GO: these words, written blank or as one they don't know (by its first
    /// letter), leave the controller out; unwritten, they keep their defaults.
    #[test]
    fn hit_words_written_blank_or_unknown_refuse_the_character() {
        use crate::{AffectedTeam, HitAnimationType, HitType};
        let hit = |parameters: &str| hit_definition("HitDef", &format!("attr = S, NA\n{parameters}"));
        let unwritten = hit("").unwrap();
        assert_eq!(unwritten.affected_team, AffectedTeam::Enemy);
        assert_eq!(unwritten.animation_type, HitAnimationType::Light);
        assert_eq!(unwritten.ground_type, HitType::High);
        assert_eq!(
            (
                unwritten.air_animation_type,
                unwritten.fall_animation_type,
                unwritten.air_type
            ),
            (None, None, None)
        );
        assert_eq!(hit("affectteam = F").unwrap().affected_team, AffectedTeam::Friend);
        assert_eq!(hit("affectteam = both").unwrap().affected_team, AffectedTeam::Both);
        assert_eq!(hit("animtype = Med").unwrap().animation_type, HitAnimationType::Medium);
        assert_eq!(
            hit("air.animtype = diagup").unwrap().air_animation_type,
            Some(HitAnimationType::DiagonalUp)
        );
        assert_eq!(
            hit("fall.animtype = U").unwrap().fall_animation_type,
            Some(HitAnimationType::Up)
        );
        assert_eq!(hit("ground.type = Low").unwrap().ground_type, HitType::Low);
        assert_eq!(hit("air.type = t").unwrap().air_type, Some(HitType::Trip));
        for key in [
            "affectteam",
            "animtype",
            "air.animtype",
            "fall.animtype",
            "ground.type",
            "air.type",
        ] {
            assert!(hit(&format!("{key} =")).is_err(), "{key} blank");
            assert!(hit(&format!("{key} = zigzag")).is_err(), "{key} unknown");
        }
    }

    /// Follows Ikemen-GO: a `helpertype` is `normal`, `player` or a word starting with `proj`, and
    /// anything else, blank included, leaves the controller out.
    #[test]
    fn a_helper_type_is_one_it_knows() {
        let helper_type = |parameters: &str| {
            let file = format!("[Statedef 1]\n[State 1, 1]\ntype = Helper\ntrigger1 = 1\n{parameters}\n");
            build(&[&file]).map(|states| match states.controller(0).kind {
                ControllerKind::Helper(index) => states.helper(index).helper_type,
                other => panic!("{other:?}"),
            })
        };
        assert_eq!(helper_type("helpertype = normal"), Ok(Some(HelperType::Normal)));
        assert_eq!(helper_type("helpertype = Player"), Ok(Some(HelperType::Player)));
        assert_eq!(helper_type("helpertype = projectile"), Ok(Some(HelperType::Normal)));
        assert_eq!(helper_type("helpertype = proj"), Ok(Some(HelperType::Normal)));
        assert_eq!(helper_type("id = 1"), Ok(None));
        assert!(helper_type("helpertype =").is_err());
        assert!(helper_type("helpertype = ghost").is_err());
        assert!(helper_type("postype = sideways").is_err());
    }

    /// Follows Ikemen-GO: a leading `F` or `S` says where an action, a sound or a spark comes from
    /// when a number, or a name an expression reads, follows it; otherwise it begins the
    /// expression, which is from the default source.
    #[test]
    fn an_action_a_sound_and_a_spark_tell_a_prefix_from_an_expression() {
        use crate::ActionSource;
        // Whether a fight's `F` (true) or a character's `S` (false) was read, if either.
        let cases = [
            ("F60", Some(true)),
            ("f 60", Some(true)),
            ("S7000", Some(false)),
            ("60", None),
            ("fvar(3)", Some(true)),
            ("floor(2.5)", None),
            ("sin(0)", None),
            ("ifelse(1, 2, 3)", None),
            ("Fifelse(1, 2, 3)", Some(true)),
        ];
        for (written, from_fight) in cases {
            let file = format!("[Statedef 1]\n[State 1, 1]\ntype = Explod\ntrigger1 = 1\nanim = {written}\n");
            let states = build(&[&file]).unwrap();
            let ControllerKind::Explod(index) = states.controller(0).kind else {
                panic!("{written}");
            };
            let explod = states.explod(index);
            assert!(explod.animation.number.is_some(), "{written}");
            assert_eq!(
                explod.animation.source == ActionSource::Fight,
                from_fight == Some(true),
                "{written}"
            );
            let Ok(ControllerKind::SuperPause(pause)) =
                one_controller("SuperPause", &format!("anim = {written}\nsound = {written}"))
            else {
                panic!("{written}");
            };
            assert_eq!(
                pause.animation.source == ActionSource::Fight,
                from_fight != Some(false),
                "{written}"
            );
            assert_eq!(pause.sound.from_fight, from_fight != Some(false), "{written}");
            let Ok(ControllerKind::PlaySound(sound)) = one_controller("PlaySnd", &format!("value = {written}")) else {
                panic!("{written}");
            };
            assert_eq!(sound.sound.from_fight, from_fight == Some(true), "{written}");
            let hit = hit_definition(
                "HitDef",
                &format!("attr = S, NA\nsparkno = {written}\nhitsound = {written}"),
            )
            .unwrap();
            assert!(hit.spark.number.is_some(), "{written}");
            assert_eq!(hit.spark.from_character, from_fight == Some(false), "{written}");
            assert_eq!(hit.hit_sound.from_fight, from_fight != Some(false), "{written}");
        }
    }

    /// Follows Ikemen-GO: every flag key written goes through the same reading, so a blank one
    /// leaves the controller out.
    #[test]
    fn an_assert_special_with_a_flag_written_blank_is_left_out() {
        assert!(one_controller("AssertSpecial", "flag = noautoturn").is_ok());
        assert!(one_controller("AssertSpecial", "flag = noautoturn\nflag2 = nowalk\nflag3 = intro").is_ok());
        assert!(one_controller("AssertSpecial", "flag = noautoturn\nflag2 =").is_err());
        assert!(one_controller("AssertSpecial", "flag = noautoturn\nflag3 =").is_err());
        assert!(one_controller("AssertSpecial", "flag2 = nowalk").is_err(), "no flag");
    }

    /// Follows Ikemen-GO: `v` or `fv` with `value` names the variable, `fv` over `v`, and keys
    /// naming one are then passed over; `value` with neither writes nothing; without `value`,
    /// the first key naming a variable is the one.
    #[test]
    fn a_var_set_picks_one_way_of_naming_its_variable() {
        use crate::VariableKind::{Float, Int, SystemInt};
        let kind = |parameters: &str| match one_controller("VarSet", parameters) {
            Ok(ControllerKind::VariableSet(write)) => Ok(write.kind),
            Ok(other) => panic!("{other:?}"),
            Err(error) => Err(error),
        };
        assert_eq!(kind("v = 1\nvalue = 2"), Ok(Int));
        assert_eq!(kind("fv = 1\nvalue = 2.5"), Ok(Float));
        assert_eq!(kind("var(2) = 1"), Ok(Int));
        assert_eq!(kind("sysvar(2) = 1"), Ok(SystemInt));
        assert_eq!(kind("v = 1\nfv = 2\nvalue = 3"), Ok(Float), "fv over v");
        assert_eq!(kind("fv = 2\nv = 1\nvalue = 3"), Ok(Float), "whatever the order");
        assert_eq!(kind("v = 1\nvalue = 3\nfvar(2) = 1"), Ok(Int), "the key passed over");
        assert_eq!(kind("value = 3\nfvar(2) = 1"), Ok(Int), "writes nothing");
        assert_eq!(kind("value = 3"), Ok(Int), "writes nothing");
        assert_eq!(kind("fvar(1) = 1\nvar(2) = 1"), Ok(Float), "the first key");
        assert_eq!(kind("v = 1\nfvar(2) = 1"), Ok(Float), "no value: the key");
        assert!(kind("v = 1").is_err());
        assert!(kind("trigger2 = 1").is_err());
        assert!(kind("var() = 1").is_err());
        assert!(
            kind("v = 1\nvalue = 2\nvar(nonsense) = 1").is_err(),
            "every key's index reads"
        );
        assert!(kind("v = )\nvalue = 2").is_err());
    }

    #[test]
    fn a_variable_key_ends_its_index_at_the_matching_parenthesis() {
        use crate::controller_reader::named_variable;
        use crate::VariableKind::{Float, Int};
        assert_eq!(named_variable("var(1)"), Some((Int, "1")));
        assert_eq!(named_variable("var (19)"), Some((Int, "19")));
        assert_eq!(named_variable("fvar(var(0))"), Some((Float, "var(0)")));
        assert_eq!(named_variable("var(1) (x)"), Some((Int, "1")));
        assert_eq!(named_variable("var((1)+2)"), Some((Int, "(1)+2")));
        assert_eq!(named_variable("var(1"), None);
        assert_eq!(named_variable("value"), None);
        let states = build(&["[Statedef 1]\n[State 1, 1]\ntype = VarSet\ntrigger1 = 1\nvar(1) (note) = 2\n"]);
        assert!(states.is_ok());
    }

    #[test]
    fn a_hit_flag_written_blank_reaches_nobody() {
        let hit_flags = |parameters: &str| {
            let states = build(&[&format!(
                "[Statedef 1]\n[State 1, 1]\ntype = HitDef\ntrigger1 = 1\nattr = S, NA\n{parameters}\n"
            )])
            .unwrap();
            let ControllerKind::HitDefinition(index) = states.controller(0).kind else {
                panic!("{:?}", states.controller(0).kind);
            };
            states.hit_definition(index).hit_flags
        };
        assert_eq!(hit_flags("hitflag ="), HitFlags::default());
        assert_eq!(hit_flags(""), HitFlags::DEFAULT_HIT);
        assert_eq!(hit_flags("hitflag = MA"), HitFlags::from_text("MA"));
    }

    #[test]
    fn a_pause_and_a_super_pause_time_refuse_a_value_they_cant_read() {
        assert!(pause_controller("Pause", "pausebg = 1 (note)").is_err());
        assert!(pause_controller("Pause", "movetime = 1 (note)").is_err());
        assert!(pause_controller("SuperPause", "time = 30 (note)").is_err());
    }
}
