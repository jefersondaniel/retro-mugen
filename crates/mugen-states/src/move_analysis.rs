//! [`MoveAnalysis`]: what a character's state code says about its moves, read from the way it
//! is written.
//!
//! It is what someone reading a `.cmd` and `.cns` by eye would note down: which commands lead
//! to which states and under what conditions, and for each state what it is, what it hits with
//! and when, and where it goes next. It is plain numbers, made while the states compile and from
//! the same parsed lines, and nothing a fight runs depends on it. Whoever plans moves for a
//! character reads it; what it couldn't tell is left as unknown, never guessed.

use mugen_expressions::{
    parse_expression_list, BinaryOperator, ExpressionId, HitAttributes, MoveType, Names, Node, StateType, Trigger,
    TriggerLine, VariableKind,
};
use mugen_text::{TextSection, ValueSource};

use crate::requirements::{asks_about_another_explod, constant, mentions, own_variables_in, whole_id};
use crate::{HitFlags, OwnVariable, Physics, Requirements, StateDefinition, StateRange, VariableTest};

/// The group of `triggerall` lines.
const ALL_GROUPS: u16 = 0;
/// How many ways one transition is left with at most, once what its variables and explods
/// stand for is written out: each can be made several ways, and they multiply.
const MOST_WAYS_OF_A_TRANSITION: usize = 32;

/// When, in a state, something happens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Timing {
    /// On any tick, as far as its triggers say.
    Always,
    /// As the animation reaches this element, counted from 1.
    AtElement(i32),
    /// At this `Time` of the state.
    AtTime(i32),
    /// As the animation ends.
    AtAnimationEnd,
    /// Its triggers ask for something that isn't understood.
    Unknown,
}

/// A `ChangeState` that a command leads to.
#[derive(Clone, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CommandTransition {
    /// The state its controller is in: one of the negative states, or an ordinary one.
    pub in_state: i32,
    /// Its controller's place among all of the character's, which is the order of the file:
    /// among those of a state that pass on a tick, the first changes the state.
    pub controller: u32,
    /// The state it leads to. `None` when that is worked out as the fight runs.
    pub destination: Option<i32>,
    /// Each way its triggers pass that wants a command.
    pub ways: Vec<Requirements>,
}

/// A change of state of a negative state, to a state written as a number, of which no way is
/// left once what its variables and explods stand for is written out: no buttons can be read
/// from the files to make it. Some characters keep each step of a motion as an explod made
/// while the one before is out, which nothing true at once tells; pressing buttons in a
/// rehearsal may find what makes it.
#[derive(Clone, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct UnreachedEntry {
    /// The negative state its controller is in.
    pub in_state: i32,
    /// Its controller's place among all of the character's, which is the order of the file.
    pub controller: u32,
    pub destination: i32,
    /// What else each way of its triggers asks, its explods taken out, each such way once.
    pub ways: Vec<Requirements>,
    /// One of its ways asks for an explod made while another is out: a step of a motion.
    pub asks_a_motion_step: bool,
}

/// What a controller can change of its player that the conditions of a command file's
/// entries read.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Changes {
    /// The state it is in, and with it its state type.
    pub state: bool,
    pub control: bool,
    pub power: bool,
    /// Where it is, which way it faces or how wide it is: how far the opponent is, as it
    /// reads that.
    pub position: bool,
}

impl Changes {
    pub const NOTHING: Self = Self {
        state: false,
        control: false,
        power: false,
        position: false,
    };
    /// A change of state, which may bring all of it with it.
    pub const EVERYTHING: Self = Self {
        state: true,
        control: true,
        power: true,
        position: true,
    };

    /// What a controller of `kind`, as its type is written in lower case, can change.
    pub fn of_kind(kind: &str) -> Self {
        match kind {
            "changestate" | "selfstate" => Self::EVERYTHING,
            "statetypeset" => Self {
                state: true,
                ..Self::NOTHING
            },
            "ctrlset" => Self {
                control: true,
                ..Self::NOTHING
            },
            "poweradd" | "powerset" => Self {
                power: true,
                ..Self::NOTHING
            },
            "posset" | "posadd" | "turn" | "width" => Self {
                position: true,
                ..Self::NOTHING
            },
            _ => Self::NOTHING,
        }
    }

    pub const fn any(self) -> bool {
        self.state || self.control || self.power || self.position
    }

    /// Whether this changes anything of what `other` holds.
    pub const fn meets(self, other: Self) -> bool {
        self.state && other.state
            || self.control && other.control
            || self.power && other.power
            || self.position && other.position
    }

    pub const fn with(self, other: Self) -> Self {
        Self {
            state: self.state || other.state,
            control: self.control || other.control,
            power: self.power || other.power,
            position: self.position || other.position,
        }
    }
}

/// What a change of state leaves of its player's control, as its `ctrl` is written.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ControlAfter {
    /// It isn't written, or is written as what leaves it as it is.
    #[default]
    Keeps,
    /// It is written as a number: control, or none.
    Sets(bool),
    /// It is worked out as the fight runs.
    Unread,
}

/// A change of state's `ctrl` is read as a whole number, its fraction dropped, and one below
/// this leaves control as it is. Follows Ikemen-GO: the documentation names no such value.
const LOWEST_CONTROL_SET: i32 = 0;

/// A controller of a negative state that can change what the conditions of a command file's
/// entries read: a `ChangeState`, whether a command leads to it or not, or one that sets
/// control, power, position or state type. Every negative state runs its list each tick, -3
/// then -2 then -1, and a change of state stops only the rest of its own list.
#[derive(Clone, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct NegativeStateController {
    /// The negative state it is in.
    pub in_state: i32,
    /// Its place among all of the character's controllers, which is the order of the file.
    pub controller: u32,
    pub changes: Changes,
    /// It changes the state its player is in, `ChangeState` or `SelfState`.
    pub changes_state: bool,
    /// The state a change of state leads to. `None` for any other controller, and where it is
    /// worked out as the fight runs.
    pub destination: Option<i32>,
    /// What a change of state leaves of control. [`ControlAfter::Keeps`] for any other
    /// controller.
    pub control_after: ControlAfter,
    /// Every way its triggers pass, read as they are written: what a variable or an explod
    /// stands for isn't written out, and stays unread.
    pub ways: Vec<Requirements>,
    /// It has more ways than are kept.
    pub more_ways_than_kept: bool,
}

/// A `HitDef` of a state.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HitSummary {
    pub when: Timing,
    pub attributes: HitAttributes,
    pub hit_flags: HitFlags,
    pub guard_flags: HitFlags,
    /// What it takes when it hits. `None` when that is worked out as the fight runs.
    pub damage: Option<i32>,
    /// What it takes when it is guarded.
    pub guard_damage: Option<i32>,
    /// It knocks whoever it hits down.
    pub knocks_down: bool,
    /// `p1stateno`: the state its player goes to when it hits, as a throw's does.
    pub attacker_state: Option<i32>,
    /// What a guard of it does to the two players, as written: the pauses
    /// (`guard.pausetime`, else `pausetime`), the guarder's hold (`guard.ctrltime`, else
    /// `guard.slidetime`, else `ground.slidetime`; and `guard.hittime`, else `ground.hittime`,
    /// after which it is out of the guard's hit state), its slide (`guard.slidetime`, else
    /// `ground.slidetime`) and its push (`guard.velocity`, else `ground.velocity`'s x). `None`
    /// where not a number.
    pub guard_pause: [Option<f32>; 2],
    /// What a hit of it on someone on the ground does, as written: the two players' pauses
    /// (`pausetime`) and the ticks whoever it hits stays in its hit state after its shake
    /// (`ground.hittime`). Both 0 where not written; `None` where not a
    /// number.
    pub hit_pause: [Option<f32>; 2],
    pub ground_hit_time: Option<f32>,
    pub guard_control_time: Option<f32>,
    pub guard_hit_time: Option<f32>,
    pub guard_slide_time: Option<f32>,
    pub guard_velocity: Option<f32>,
    /// Whoever it hits on the ground stays on its feet in its hit state until its hit time is
    /// over: it is written not to knock down (`fall`), not to trip (`ground.type`), not to lift
    /// (`ground.velocity`'s y) and not to send whoever it hits to a state of its own player's
    /// (`p2stateno`). Where one of those isn't written as a number, nothing tells, and it isn't.
    #[cfg_attr(feature = "serde", serde(default))]
    pub holds_them_standing: bool,
}

/// A `Projectile` of a state.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ProjectileSummary {
    pub when: Timing,
    pub attributes: HitAttributes,
    pub guard_flags: HitFlags,
    pub damage: Option<i32>,
    pub guard_damage: Option<i32>,
    /// How fast it goes forward, in the character's coordinates a tick.
    pub velocity_x: Option<f32>,
    /// Where it starts, how it moves, what it shows and when it ends are written as numbers and
    /// counted from its own player, and every trigger of it says only when in its state it
    /// fires: nothing of the fight, of the opponent or of a variable changes where it goes.
    pub flies_as_written: bool,
}

/// What of a `Projectile` says where it starts, how it moves, what it shows and when it ends:
/// all of it written as numbers, it goes the same way whenever it is fired.
const PROJECTILE_COURSE_KEYS: [&str; 7] = [
    "offset",
    "velocity",
    "accel",
    "velmul",
    "projanim",
    "projremovetime",
    "projheightbound",
];
/// The `postype` that counts from the player that fires it, which is also what none says.
const FROM_ITS_PLAYER: &str = "p1";

/// A `ChangeState` of a state, to wherever it leads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StateExit {
    pub destination: Option<i32>,
    pub when: Timing,
    /// A command leads to it, so it happens only when its player asks.
    pub by_command: bool,
    /// Its triggers ask nothing but when in the state: it happens on the tick `when` says
    /// whatever else happens in the fight.
    #[cfg_attr(feature = "serde", serde(default))]
    pub unconditional: bool,
}

/// What a state with a number from 0 is and does.
#[derive(Clone, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StateSummary {
    pub number: i32,
    /// `None` keeps what the player had.
    pub state_type: Option<StateType>,
    pub move_type: Option<MoveType>,
    pub physics: Option<Physics>,
    /// The action it starts. `None` when it starts none, or one worked out as the fight runs.
    pub animation: Option<i32>,
    /// What `ctrl` it starts with, when it says.
    pub control: Option<bool>,
    /// The power entering it adds, which is less than 0 for a move that costs some.
    pub power_add: Option<i32>,
    /// The power its `PowerAdd`s take, for those written as numbers.
    pub power_spent: i32,
    /// Entering it, or one of its controllers, changes its player's power by what isn't read:
    /// a `poweradd` that isn't a number, a `PowerAdd` whose value isn't one, or a `PowerSet`.
    /// What it costs is unknown, which isn't nothing.
    pub power_unread: bool,
    /// `velset`, in the character's coordinates a tick.
    pub velocity_x: Option<f32>,
    pub velocity_y: Option<f32>,
    pub hits: Vec<HitSummary>,
    pub projectiles: Vec<ProjectileSummary>,
    /// The states of the helpers it makes, for those written as numbers.
    pub helper_states: Vec<i32>,
    pub exits: Vec<StateExit>,
    /// When a `CtrlSet` gives control back, if one does.
    pub control_back: Option<Timing>,
    /// A `CtrlSet` that gives control back asks more than when in the state: what happens in
    /// the fight can give control back sooner or later than [`control_back`](Self::control_back).
    #[cfg_attr(feature = "serde", serde(default))]
    pub control_back_varies: bool,
    /// The life its `TargetLifeAdd`s take from whoever it holds, for those written as numbers.
    pub target_life_taken: i32,
    /// One of its controllers writes a variable of its player's: a state that may leave its
    /// player in another condition than it found it in.
    pub writes_variables: bool,
}

/// What a character's state code says about its moves.
#[derive(Clone, PartialEq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MoveAnalysis {
    /// In the order of the file.
    pub transitions: Vec<CommandTransition>,
    /// In the order of the file.
    pub states: Vec<StateSummary>,
    /// How many controllers ask whether the computer plays: the character's own decisions,
    /// which no fight runs, as it tells no player that the computer plays it.
    pub controllers_asking_who_plays: u32,
    /// The controllers of the negative states that can change what a command file's entries
    /// read, in the order they run.
    pub negative_state_controllers: Vec<NegativeStateController>,
    /// A `Width` controller is somewhere in its states: how wide its body is, and so how far
    /// the opponent is between bodies, isn't only what its constants say.
    pub sets_its_width: bool,
    /// The changes of state of the negative states no buttons can be read to make, in the
    /// order of the file.
    pub unreached: Vec<UnreachedEntry>,
    /// Its own markers, the rules that make and remove them and the entries
    /// that read them. Nothing a fight runs depends on it.
    #[cfg_attr(feature = "serde", serde(default))]
    pub markers: crate::markers::MarkerAnalysis,
}

impl MoveAnalysis {
    /// Whether some change of state of the negative states is lost to a motion kept as steps
    /// in explods: what a rehearsal presses buttons to find.
    pub fn reads_motions_in_explods(&self) -> bool {
        self.unreached.iter().any(|entry| entry.asks_a_motion_step)
    }

    /// The summary of state `number`, when it has one.
    pub fn state(&self, number: i32) -> Option<&StateSummary> {
        self.states.iter().find(|state| state.number == number)
    }
}

/// What a controller that writes a variable, or makes an explod or a helper, goes by, as far as
/// who plays goes: whether it is one told who plays, and the variables of its own
/// player its triggers and what it writes read by written indexes.
#[derive(Clone, Default)]
struct WriteDependence {
    told: bool,
    reads: Vec<OwnVariable>,
}

impl WriteDependence {
    /// Whether what it does depends on who plays, once `found` are the variables known to.
    fn depends(&self, found: &RoleDependence) -> bool {
        self.told || self.reads.iter().any(|variable| found.of_variable(*variable))
    }
}

/// What of a character's own is shown to depend on who plays: what a controller told who plays
/// writes or makes, and what one writes or makes under triggers, or with a value, that read such
/// a variable, followed to a fixed point. Only links the files spell out are followed: a variable
/// written or read by an index worked out as the fight runs, or an explod asked for by an id that
/// isn't read, is one more unread condition of the player's own, which the rehearsal's witness
/// and a bounded live try settle as any other.
#[derive(Default)]
struct RoleDependence {
    variables: Vec<OwnVariable>,
    explods: Vec<i32>,
    helpers: Vec<i32>,
}

impl RoleDependence {
    fn of_variable(&self, variable: OwnVariable) -> bool {
        self.variables.contains(&variable)
    }
}

/// A write of a variable, by a controller or by `:=` in a trigger.
struct VariableWrite {
    state: i32,
    variable: OwnVariable,
    /// What it writes. `None` when that is worked out as the fight runs.
    value: Option<i32>,
    ways: Vec<Requirements>,
    dependence: WriteDependence,
}

/// An explod or a helper made with a written id, and what making it goes by.
struct MadeWithId {
    id: i32,
    dependence: WriteDependence,
}

/// An `Explod` a state that runs on every tick makes with a written id.
struct ExplodMade {
    id: i32,
    /// Each way its triggers pass. None for a step of a motion.
    ways: Vec<Requirements>,
    /// It is made while another explod is out: a step of a motion.
    step: bool,
}

/// Whether what a controller leaves in a variable is the number it is written with.
#[derive(Clone, Copy)]
enum WrittenValue {
    AsWritten,
    Unknown,
}

/// Collects a [`MoveAnalysis`] as a character's states compile.
#[derive(Default)]
pub(crate) struct MoveAnalysisBuilder {
    analysis: MoveAnalysis,
    writes: Vec<VariableWrite>,
    /// Something writes variables that couldn't be told apart.
    writes_unknown_variables: bool,
    /// The explods the negative states make, in the order of the file.
    explods_made: Vec<ExplodMade>,
    /// The ids of the helpers made to read their player's buttons.
    helpers_that_read_buttons: Vec<i32>,
    /// Every explod and helper made with a written id, in any state.
    explods_with_ids: Vec<MadeWithId>,
    helpers_with_ids: Vec<MadeWithId>,
}

/// What `ctrl` of a change of state in `section` leaves of control: kept when it isn't written
/// or is written below [`LOWEST_CONTROL_SET`], control when it is any other number but 0, none
/// at 0, and unread when it isn't written as a number.
fn control_after_of(section: &TextSection, names: &mut Names) -> ControlAfter {
    if section.text("ctrl").is_none() {
        return ControlAfter::Keeps;
    }
    match number_at(section, "ctrl", 0, names) {
        None => ControlAfter::Unread,
        // As a whole number, its fraction dropped.
        Some(written) => match written as i32 {
            whole if whole < LOWEST_CONTROL_SET => ControlAfter::Keeps,
            whole => ControlAfter::Sets(whole != 0),
        },
    }
}

/// A controller as the builder read it.
pub(crate) struct ReadController<'a> {
    pub section: &'a TextSection,
    pub lines: &'a [TriggerLine],
    /// Its place among all of the character's.
    pub number: u32,
    /// Whether it asks who plays the enemy, and so is told who plays whoever it asks of.
    pub asks_what_kind_of_fight: bool,
}

impl MoveAnalysisBuilder {
    /// Takes in one state: its `[Statedef]`, as written and as `read`, and its controllers, in the
    /// order they are written.
    pub fn read_state(
        &mut self,
        definition: &TextSection,
        read: &StateDefinition,
        controllers: &[ReadController],
        names: &mut Names,
    ) {
        let number = read.number;
        let mut summary = (number >= 0).then(|| summary_of(definition, read, names));
        for controller in controllers {
            // What is read again of the controller is read as it was the first time.
            names.tell_who_plays(controller.asks_what_kind_of_fight);
            self.read_controller(number, controller, summary.as_mut(), names);
            names.tell_who_plays(false);
        }
        self.analysis.states.extend(summary);
    }

    fn read_controller(
        &mut self,
        state: i32,
        controller: &ReadController,
        summary: Option<&mut StateSummary>,
        names: &mut Names,
    ) {
        let section = controller.section;
        let lines = controller.lines;
        let asks_who_plays = lines
            .iter()
            .any(|line| mentions(&line.node, crate::who_plays::asks_who_plays));
        self.analysis.controllers_asking_who_plays += asks_who_plays as u32;
        let kind = section.text("type").unwrap_or_default().trim().to_ascii_lowercase();
        let dependence = dependence_of(controller, &kind, names);
        for line in lines {
            self.note_assignments(state, &line.node, &dependence);
        }
        self.analysis
            .markers
            .read_controller(state, &kind, controller.number, section, lines, names);
        let number_at = |key: &str, place: usize, names: &mut Names| number_at(section, key, place, names);
        self.analysis.sets_its_width |= kind == "width";
        let changes = Changes::of_kind(&kind);
        let changes_state = changes == Changes::EVERYTHING;
        // Where a change of state leads and what it leaves of control, read once for all that
        // ask.
        let (destination, control_after) = if changes_state {
            (
                number_at("value", 0, names).and_then(whole),
                control_after_of(section, names),
            )
        } else {
            (None, ControlAfter::Keeps)
        };
        if state < 0 && changes.any() {
            let read = Requirements::ways_read(lines);
            self.analysis.negative_state_controllers.push(NegativeStateController {
                in_state: state,
                controller: controller.number,
                changes,
                changes_state,
                destination,
                control_after,
                ways: read.ways,
                more_ways_than_kept: read.more_than_kept,
            });
        }
        match kind.as_str() {
            "changestate" => {
                let mut ways = Requirements::ways_of(lines);
                // An explod asked for may stand for a command: that is known once every
                // state is read.
                ways.retain(|way| way.wants_a_command() || !way.explods.is_empty());
                let by_command = ways.iter().any(Requirements::wants_a_command);
                let leads_somewhere = !ways.is_empty();
                if state >= 0 {
                    // In an ordinary state, being in it is one more thing asked.
                    for way in ways.iter_mut().filter(|way| way.in_states.is_empty()) {
                        way.in_states.push(StateRange {
                            low: state,
                            high: state,
                        });
                    }
                }
                if leads_somewhere {
                    self.analysis.transitions.push(CommandTransition {
                        in_state: state,
                        controller: controller.number,
                        destination,
                        ways,
                    });
                }
                if let Some(summary) = summary {
                    summary.exits.push(StateExit {
                        destination,
                        when: timing_of(lines),
                        by_command,
                        unconditional: asks_only_when(lines),
                    });
                }
            }
            "hitdef" => {
                if let Some(summary) = summary {
                    let hit = HitSummary {
                        when: Timing::Unknown,
                        attributes: HitAttributes::from_text(section.text("attr").unwrap_or_default())
                            .unwrap_or(HitAttributes::NONE),
                        hit_flags: HitFlags::from_hit_flag(section.raw("hitflag")),
                        guard_flags: section.text("guardflag").map(HitFlags::from_text).unwrap_or_default(),
                        damage: number_at("damage", 0, names).and_then(whole),
                        guard_damage: number_at("damage", 1, names).and_then(whole),
                        knocks_down: number_at("fall", 0, names).is_some_and(|fall| fall != 0.0),
                        attacker_state: number_at("p1stateno", 0, names).and_then(whole),
                        guard_pause: [0, 1].map(|place| {
                            if section.text("guard.pausetime").is_some() {
                                number_at("guard.pausetime", place, names)
                            } else if section.text("pausetime").is_some() {
                                number_at("pausetime", place, names)
                            } else {
                                Some(0.0)
                            }
                        }),
                        hit_pause: [0, 1].map(|place| {
                            if section.text("pausetime").is_some() {
                                number_at("pausetime", place, names)
                            } else {
                                Some(0.0)
                            }
                        }),
                        ground_hit_time: if section.text("ground.hittime").is_some() {
                            number_at("ground.hittime", 0, names)
                        } else {
                            Some(0.0)
                        },
                        guard_hit_time: ["guard.hittime", "ground.hittime"]
                            .iter()
                            .find(|key| section.text(key).is_some())
                            .map_or(Some(0.0), |key| number_at(key, 0, names)),
                        guard_slide_time: ["guard.slidetime", "ground.slidetime"]
                            .iter()
                            .find(|key| section.text(key).is_some())
                            .map_or(Some(0.0), |key| number_at(key, 0, names)),
                        guard_control_time: ["guard.ctrltime", "guard.slidetime", "ground.slidetime"]
                            .iter()
                            .find(|key| section.text(key).is_some())
                            .map_or(Some(0.0), |key| number_at(key, 0, names)),
                        guard_velocity: if section.text("guard.velocity").is_some() {
                            number_at("guard.velocity", 0, names)
                        } else if section.text("ground.velocity").is_some() {
                            number_at("ground.velocity", 0, names)
                        } else {
                            Some(0.0)
                        },
                        holds_them_standing: holds_them_standing(section, names),
                    };
                    for when in timings_of_each_group(lines) {
                        summary.hits.push(HitSummary { when, ..hit });
                    }
                }
            }
            "projectile" => {
                if let Some(summary) = summary {
                    summary.projectiles.push(ProjectileSummary {
                        when: timing_of(lines),
                        attributes: HitAttributes::from_text(section.text("attr").unwrap_or_default())
                            .unwrap_or(HitAttributes::NONE),
                        guard_flags: section.text("guardflag").map(HitFlags::from_text).unwrap_or_default(),
                        damage: number_at("damage", 0, names).and_then(whole),
                        guard_damage: number_at("damage", 1, names).and_then(whole),
                        velocity_x: number_at("velocity", 0, names),
                        flies_as_written: flies_as_written(section, lines, names),
                    });
                }
            }
            "helper" => {
                let reads_buttons = number_at("keyctrl", 0, names).is_some_and(|reads| reads != 0.0);
                if let (Some(id), true) = (id_at(section, names), reads_buttons) {
                    self.helpers_that_read_buttons.push(id);
                }
                if let Some(id) = id_at(section, names) {
                    self.helpers_with_ids.push(MadeWithId {
                        id,
                        dependence: dependence.clone(),
                    });
                }
                if let Some(summary) = summary {
                    summary
                        .helper_states
                        .extend(number_at("stateno", 0, names).and_then(whole));
                }
            }
            // In a state that runs on every tick, an explod made as a command comes true is
            // out for as long as it lasts after the command: a way to remember the command.
            "explod" if state < 0 => {
                if let Some(id) = id_at(section, names) {
                    self.explods_with_ids.push(MadeWithId {
                        id,
                        dependence: dependence.clone(),
                    });
                    // One made while another is out is a step of a motion spelled in
                    // explods: its order in time no set of commands true at once tells.
                    let a_step = lines.iter().any(|line| asks_about_another_explod(&line.node, id));
                    let ways = if a_step {
                        Vec::new()
                    } else {
                        Requirements::ways_of(lines)
                    };
                    self.explods_made.push(ExplodMade { id, ways, step: a_step });
                }
            }
            "explod" => {
                if let Some(id) = id_at(section, names) {
                    self.explods_with_ids.push(MadeWithId { id, dependence });
                }
            }
            "poweradd" => {
                if let Some(summary) = summary {
                    match number_at("value", 0, names).and_then(whole) {
                        Some(added) => summary.power_spent = summary.power_spent.saturating_add(taken_by(added)),
                        None => summary.power_unread = true,
                    }
                }
            }
            "powerset" => {
                if let Some(summary) = summary {
                    summary.power_unread = true;
                }
            }
            "targetlifeadd" => {
                let added = number_at("value", 0, names).and_then(whole).unwrap_or_default();
                if let Some(summary) = summary {
                    summary.target_life_taken = summary.target_life_taken.saturating_add(taken_by(added));
                }
            }
            "ctrlset" => {
                let gives = number_at("value", 0, names).is_some_and(|value| value != 0.0);
                if let (Some(summary), true) = (summary, gives) {
                    summary.control_back.get_or_insert(timing_of(lines));
                    summary.control_back_varies |= !asks_only_when(lines);
                }
            }
            "varset" => {
                if let Some(summary) = summary {
                    summary.writes_variables = true;
                }
                self.note_variable_write(state, controller, names, WrittenValue::AsWritten, dependence)
            }
            // What these leave in the variable depends on what it held, or on chance.
            "varadd" | "varrandom" => {
                if let Some(summary) = summary {
                    summary.writes_variables = true;
                }
                self.note_variable_write(state, controller, names, WrittenValue::Unknown, dependence)
            }
            // A helper writes its parent's variable, from a state that isn't the parent's own.
            "parentvarset" | "parentvaradd" => {
                self.note_variable_write(state, controller, names, WrittenValue::Unknown, dependence)
            }
            "varrangeset" => {
                // One that clears variables can only turn a flag off, which is harmless here,
                // and one with only `fvalue` writes no int variable.
                let clears = number_at("value", 0, names) == Some(0.0);
                let writes_ints = section.text("value").is_some();
                self.writes_unknown_variables |= writes_ints && !clears;
            }
            _ => {}
        }
    }

    /// A controller that writes one variable: `var(n) = value`, or `v = n` (`fv = n`) with
    /// `value`. `dependence` is what the controller goes by as far as who plays goes.
    fn note_variable_write(
        &mut self,
        state: i32,
        controller: &ReadController,
        names: &mut Names,
        written: WrittenValue,
        dependence: WriteDependence,
    ) {
        let section = controller.section;
        let named = section.entries().find_map(|entry| {
            let (kind, index) = crate::controller_reader::named_variable(entry.key)?;
            Some((kind, index.to_string(), entry.value.to_string()))
        });
        let (kind, variable, value) = match named {
            Some((kind, index, value)) => (kind, first_number(&index, names), first_number(&value, names)),
            None if section.text("fv").is_some() => {
                (crate::VariableKind::Float, number_at(section, "fv", 0, names), None)
            }
            None => (
                crate::VariableKind::Int,
                number_at(section, "v", 0, names),
                number_at(section, "value", 0, names),
            ),
        };
        let Some(index) = variable.and_then(whole) else {
            // Only an int variable is ever a flag a way is read through.
            self.writes_unknown_variables |= kind == crate::VariableKind::Int;
            return;
        };
        let is_int = kind == crate::VariableKind::Int;
        self.writes.push(VariableWrite {
            state,
            variable: OwnVariable { kind, index },
            value: match written {
                WrittenValue::AsWritten if is_int => value.and_then(whole),
                _ => None,
            },
            ways: Requirements::ways_of(controller.lines),
            dependence,
        });
    }

    /// Every `var(n) := value` in `node`, which a controller that goes by `dependence` reads.
    fn note_assignments(&mut self, state: i32, node: &Node, dependence: &WriteDependence) {
        let mut parts: Vec<&Node> = Vec::new();
        match node {
            Node::Assign { kind, index, value } => {
                let kind = match kind {
                    VariableKind::Int => crate::VariableKind::Int,
                    VariableKind::Float => crate::VariableKind::Float,
                };
                match constant(index).and_then(whole) {
                    Some(index) => self.writes.push(VariableWrite {
                        state,
                        variable: OwnVariable { kind, index },
                        value: (kind == crate::VariableKind::Int)
                            .then(|| constant(value).and_then(whole))
                            .flatten(),
                        ways: Vec::new(),
                        dependence: dependence.clone(),
                    }),
                    None => {
                        self.writes_unknown_variables |= kind == crate::VariableKind::Int;
                    }
                }
                parts.push(value);
            }
            Node::Int(_) | Node::Float(_) => {}
            Node::Unary { operand, .. } => parts.push(operand),
            Node::Binary { left, right, .. } => parts.extend([left.as_ref(), right.as_ref()]),
            Node::Interval { value, low, high, .. } => parts.extend([value.as_ref(), low.as_ref(), high.as_ref()]),
            Node::Read { arguments, .. } | Node::Math { arguments, .. } => parts.extend(arguments.iter()),
            Node::IfElse {
                condition,
                when_true,
                when_false,
            }
            | Node::Cond {
                condition,
                when_true,
                when_false,
            } => parts.extend([condition.as_ref(), when_true.as_ref(), when_false.as_ref()]),
            Node::Redirected { argument, read, .. } => {
                parts.extend(argument.as_deref());
                parts.push(read);
            }
        }
        for part in parts {
            self.note_assignments(state, part, dependence);
        }
    }

    /// The analysis, with each variable a transition asks for replaced by what sets it, and
    /// each explod by the commands that make it, where that can be told.
    pub fn finish(mut self) -> MoveAnalysis {
        let roles = self.role_dependence();
        let mut transitions = std::mem::take(&mut self.analysis.transitions);
        for transition in &mut transitions {
            let ways = std::mem::take(&mut transition.ways);
            transition.ways = ways
                .iter()
                .cloned()
                .flat_map(|way| self.without_flags(way, &roles))
                .flat_map(|way| self.without_explods(way, &roles))
                .filter(|way| way.wants_a_command() && self.hears_its_commands(way))
                .map(|way| settled_by_roles(way, &roles))
                .take(MOST_WAYS_OF_A_TRANSITION)
                .collect();
            if transition.ways.is_empty() {
                let unreached = self.unreached(transition, ways, &roles);
                self.analysis.unreached.extend(unreached);
            }
        }
        transitions.retain(|transition| !transition.ways.is_empty());
        self.analysis.transitions = transitions;
        // What a press meets in the negative states is read as written, its variables and
        // explods unread: what of it goes by who plays is told the same way as of a move.
        for controller in &mut self.analysis.negative_state_controllers {
            let ways = std::mem::take(&mut controller.ways);
            controller.ways = ways.into_iter().map(|way| settled_by_roles(way, &roles)).collect();
        }
        self.analysis.markers.finish(&self.helpers_that_read_buttons);
        self.analysis
    }

    /// `transition`, which lost every one of `ways` to what its explods and variables stand for,
    /// as an entry no buttons can be read to make: when it is in a negative state and leads to
    /// a state written as a number.
    fn unreached(
        &self,
        transition: &CommandTransition,
        ways: Vec<Requirements>,
        roles: &RoleDependence,
    ) -> Option<UnreachedEntry> {
        let destination = transition.destination.filter(|_| transition.in_state < 0)?;
        let mut asks_a_motion_step = false;
        let mut left: Vec<Requirements> = Vec::new();
        for way in ways.into_iter().flat_map(|way| self.without_flags(way, roles)) {
            asks_a_motion_step |= way.explods.iter().any(|id| self.is_a_motion_step(*id));
            let mut way = settled_by_roles(way, roles);
            way.explods.clear();
            if !left.iter().any(|kept| kept.same_but_for_the_opponents_state(&way)) {
                left.push(way);
            }
        }
        left.truncate(MOST_WAYS_OF_A_TRANSITION);
        (!left.is_empty()).then_some(UnreachedEntry {
            in_state: transition.in_state,
            controller: transition.controller,
            destination,
            ways: left,
            asks_a_motion_step,
        })
    }

    /// Whether some controller makes the explod with `id` while another is out.
    fn is_a_motion_step(&self, id: i32) -> bool {
        self.explods_made.iter().any(|made| made.id == id && made.step)
    }

    /// `way` with the explods it asks for replaced by the ways commands make each. An explod
    /// no command is seen to make leaves a way that names commands of its own unproven, as
    /// anything not understood does; a way that would be left with only the commands of
    /// other explods is no way: its buttons would be half of what it asks.
    fn without_explods(&self, mut way: Requirements, roles: &RoleDependence) -> Vec<Requirements> {
        let explods = std::mem::take(&mut way.explods);
        let names_commands_itself = way.wants_a_command();
        let mut ways = vec![way];
        for explod in explods {
            let made_ways = self.ways_commands_make(explod);
            if made_ways.is_empty() {
                if !names_commands_itself {
                    return Vec::new();
                }
                // What makes it, unread, may go by who plays.
                let by_roles = roles.explods.contains(&explod);
                for way in &mut ways {
                    way.mark_unproven();
                    way.role_unresolved |= by_roles;
                }
                continue;
            }
            let both: Vec<Requirements> = ways
                .iter()
                .flat_map(|way| made_ways.iter().filter_map(|made| way.and(made)))
                .collect();
            ways = the_least_asked(both);
            ways.truncate(MOST_WAYS_OF_A_TRANSITION);
        }
        ways
    }

    /// The ways the explod with `id` is made by commands alone: those that ask for no
    /// variable, and for no explod, another player's among them, in a way that isn't read.
    /// None when any controller makes it as a step of a motion: an id that may stand for a
    /// motion is never read as its last button.
    fn ways_commands_make(&self, id: i32) -> Vec<&Requirements> {
        let made = self.explods_made.iter().filter(|made| made.id == id);
        if made.clone().any(|made| made.ways.is_empty()) {
            return Vec::new();
        }
        made.flat_map(|made| &made.ways)
            .filter(|way| way.wants_a_command() && way.flags.is_empty() && way.explods.is_empty())
            .collect()
    }

    /// Whether every helper `way` asks commands of is one made to read its player's buttons.
    fn hears_its_commands(&self, way: &Requirements) -> bool {
        way.through_helpers
            .iter()
            .all(|helper| self.helpers_that_read_buttons.contains(helper))
    }

    /// `way` with the variables it asks for replaced by the ways each is set. One that isn't a
    /// flag set anew on every tick leaves the way unproven, unless what is written to it depends
    /// on who plays: then it is one of the way's [role tests](Requirements::role_tests), which
    /// the fight's own variable decides.
    fn without_flags(&self, mut way: Requirements, roles: &RoleDependence) -> Vec<Requirements> {
        let flags = std::mem::take(&mut way.flags);
        let mut ways = vec![way];
        for flag in flags {
            match self.ways_flag_is_set(flag) {
                Some(set_ways) => {
                    ways = ways
                        .iter()
                        .flat_map(|way| set_ways.iter().filter_map(|set| way.and(set)))
                        .collect();
                }
                None if roles.of_variable(int_variable(flag)) => {
                    for way in &mut ways {
                        way.role_tests.push(VariableTest::set(flag));
                    }
                }
                None => {
                    for way in &mut ways {
                        way.mark_unproven();
                    }
                }
            }
        }
        for way in &mut ways {
            // What sets a flag may ask for another: that far isn't followed, but for one whose
            // writes depend on who plays, which the fight's variable decides.
            for flag in std::mem::take(&mut way.flags) {
                if roles.of_variable(int_variable(flag)) {
                    way.role_tests.push(VariableTest::set(flag));
                } else {
                    way.mark_unproven();
                }
            }
        }
        ways
    }

    /// What of the character depends on who plays, followed to a fixed point: see
    /// [`RoleDependence`].
    fn role_dependence(&self) -> RoleDependence {
        let mut found = RoleDependence::default();
        loop {
            let mut changed = false;
            for write in &self.writes {
                if !found.of_variable(write.variable) && write.dependence.depends(&found) {
                    found.variables.push(write.variable);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let made_by_roles = |made: &[MadeWithId]| -> Vec<i32> {
            let mut ids: Vec<i32> = (made.iter())
                .filter(|made| made.dependence.depends(&found))
                .map(|made| made.id)
                .collect();
            ids.sort_unstable();
            ids.dedup();
            ids
        };
        let (explods, helpers) = (
            made_by_roles(&self.explods_with_ids),
            made_by_roles(&self.helpers_with_ids),
        );
        RoleDependence {
            explods,
            helpers,
            ..found
        }
    }

    /// The ways `variable` comes to be other than 0 on a tick, when it is a flag of the kind
    /// characters keep in a negative state: cleared there on every tick, and set there again
    /// under conditions, with nothing else in the character writing it but to clear it.
    fn ways_flag_is_set(&self, variable: i32) -> Option<Vec<Requirements>> {
        if self.writes_unknown_variables {
            return None;
        }
        let variable = OwnVariable {
            kind: crate::VariableKind::Int,
            index: variable,
        };
        let mut writes = self.writes.iter().filter(|write| write.variable == variable);
        let clears = |write: &&VariableWrite| write.value == Some(0);
        let sets: Vec<&VariableWrite> = writes.clone().filter(|write| !clears(write)).collect();
        let first_set = sets.first()?;
        let state = first_set.state;
        if state >= 0 || sets.iter().any(|set| set.state != state || set.value.is_none()) {
            return None;
        }
        let cleared_every_tick = writes.any(|write| {
            let unconditional = write.ways.len() == 1 && write.ways[0] == Requirements::default();
            clears(&write) && write.state == state && unconditional
        });
        if !cleared_every_tick {
            return None;
        }
        Some(sets.iter().flat_map(|set| set.ways.iter().cloned()).collect())
    }
}

/// The int variable at `index`, which is what a flag is.
fn int_variable(index: i32) -> OwnVariable {
    OwnVariable {
        kind: crate::VariableKind::Int,
        index,
    }
}

/// What `controller`, of `kind`, goes by as far as who plays goes: whether it is told who plays,
/// and the variables its triggers and, for one that writes a variable, its `value` read.
fn dependence_of(controller: &ReadController, kind: &str, names: &mut Names) -> WriteDependence {
    let mut dependence = WriteDependence {
        told: controller.asks_what_kind_of_fight,
        ..WriteDependence::default()
    };
    let writes = matches!(
        kind,
        "varset" | "varadd" | "varrandom" | "parentvarset" | "parentvaradd" | "varrangeset"
    );
    let makes = matches!(kind, "explod" | "helper");
    if !writes && !makes {
        return dependence;
    }
    for line in controller.lines {
        own_variables_in(&line.node, &mut dependence.reads);
    }
    if writes {
        let written = (controller.section.entries())
            .filter(|entry| {
                entry.key.trim().eq_ignore_ascii_case("value")
                    || crate::controller_reader::named_variable(entry.key).is_some()
            })
            .map(|entry| entry.value);
        for text in written {
            // What isn't read of what it writes is no link that can be shown.
            let Ok(nodes) = parse_expression_list(text, names) else {
                continue;
            };
            for node in nodes.iter().flatten() {
                own_variables_in(node, &mut dependence.reads);
            }
        }
    }
    dependence
}

/// `way`, as what of it depends on who plays says: a variable whose writes do that it still asks
/// to be other than 0, or compares with a number, is one of its
/// [role tests](Requirements::role_tests); and it is [unresolved](Requirements::role_unresolved)
/// where it reads such a variable another way, asks for such an explod, or asks a command of such
/// a helper.
fn settled_by_roles(mut way: Requirements, roles: &RoleDependence) -> Requirements {
    let flags = std::mem::take(&mut way.flags);
    for flag in flags {
        if roles.of_variable(int_variable(flag)) {
            way.role_tests.push(VariableTest::set(flag));
        } else {
            way.flags.push(flag);
        }
    }
    // A test of such a variable against a number is its player's to see held; one of another
    // variable stays as it was read, unproven.
    let tests = std::mem::take(&mut way.variable_tests);
    let by_roles = tests.into_iter().filter(|test| roles.of_variable(test.variable));
    way.role_tests.extend(by_roles);
    let mut kept: Vec<VariableTest> = Vec::with_capacity(way.role_tests.len());
    for test in std::mem::take(&mut way.role_tests) {
        if !kept.contains(&test) {
            kept.push(test);
        }
    }
    way.role_tests = kept;
    let reads_one = way.variables_read.iter().any(|variable| roles.of_variable(*variable));
    let explod = way.explods.iter().any(|id| roles.explods.contains(id));
    let helper = way.through_helpers.iter().any(|id| roles.helpers.contains(id));
    way.role_unresolved |= reads_one || explod || helper;
    way
}

/// `ways` without those that want every command another of them wants and more, and with
/// one of those that want the same. An explod made "as any button is pressed while down is
/// held" is made by each button: beside the button a move asks for, the others are more to
/// press for nothing.
fn the_least_asked(ways: Vec<Requirements>) -> Vec<Requirements> {
    let wanted = |way: &Requirements| -> Vec<u16> {
        let mut names: Vec<u16> = way
            .commands
            .iter()
            .filter(|need| need.wanted)
            .map(|need| need.name)
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    };
    let asked: Vec<Vec<u16>> = ways.iter().map(wanted).collect();
    let asks_all_of = |more: &[u16], fewer: &[u16]| fewer.iter().all(|name| more.contains(name));
    let kept = |place: usize| {
        !asked.iter().enumerate().any(|(other, fewer)| {
            let more = &asked[place];
            let same = more.len() == fewer.len();
            other != place && asks_all_of(more, fewer) && (!same || other < place)
        })
    };
    let keep: Vec<bool> = (0..ways.len()).map(kept).collect();
    let mut keep = keep.into_iter();
    ways.into_iter().filter(|_| keep.next() == Some(true)).collect()
}

/// What a `[Statedef]` says by itself: the numbers `definition` writes, of the parameters a fight
/// has `read`. One it left out, as it couldn't be read, counts as not written here too.
fn summary_of(definition: &TextSection, read: &StateDefinition, names: &mut Names) -> StateSummary {
    let mut number_of = |parameter: Option<ExpressionId>, key: &str, place: usize| {
        parameter.and_then(|_| number_at(definition, key, place, names))
    };
    let power_add = number_of(read.power_add, "poweradd", 0).and_then(whole);
    StateSummary {
        number: read.number,
        state_type: read.state_type,
        move_type: read.move_type,
        physics: read.physics,
        animation: number_of(read.animation, "anim", 0).and_then(whole),
        control: number_of(read.control, "ctrl", 0).map(|control| control != 0.0),
        power_add,
        power_spent: 0,
        power_unread: read.power_add.is_some() && power_add.is_none(),
        velocity_x: number_of(read.velocity_x, "velset", 0),
        velocity_y: number_of(read.velocity_y, "velset", 1),
        hits: Vec::new(),
        projectiles: Vec::new(),
        helper_states: Vec::new(),
        exits: Vec::new(),
        control_back: None,
        control_back_varies: false,
        target_life_taken: 0,
        writes_variables: false,
    }
}

/// The number written at `place` of the list under `key`, when it is written as a number.
fn number_at(section: &TextSection, key: &str, place: usize, names: &mut Names) -> Option<f32> {
    let nodes = parse_expression_list(section.text(key)?, names).ok()?;
    nodes.get(place)?.as_ref().and_then(constant)
}

/// The `id` of the controller in `section`, when it is written as a whole number: exactly, as
/// the fight reads it, however large.
fn id_at(section: &TextSection, names: &mut Names) -> Option<i32> {
    let nodes = parse_expression_list(section.text("id")?, names).ok()?;
    nodes.first()?.as_ref().and_then(whole_id)
}

/// Whether the `Projectile` of `section`, fired as `lines` say, goes the same way whenever it
/// is fired: see [`ProjectileSummary::flies_as_written`].
fn flies_as_written(section: &TextSection, lines: &[TriggerLine], names: &mut Names) -> bool {
    let written_as_numbers = |key: &str, names: &mut Names| {
        let Some(text) = section.text(key) else {
            return true;
        };
        parse_expression_list(text, names)
            .is_ok_and(|nodes| nodes.iter().flatten().all(|node| constant(node).is_some()))
    };
    let from_its_player = section
        .text("postype")
        .is_none_or(|kind| kind.trim().eq_ignore_ascii_case(FROM_ITS_PLAYER));
    let only_when = lines.iter().all(|line| timing_in(&line.node).is_some());
    from_its_player && only_when && PROJECTILE_COURSE_KEYS.iter().all(|key| written_as_numbers(key, names))
}

/// The first number of `text`, when it is written as a number.
fn first_number(text: &str, names: &mut Names) -> Option<f32> {
    let nodes = parse_expression_list(text, names).ok()?;
    nodes.first()?.as_ref().and_then(constant)
}

/// What an amount `added` takes away: nothing when it gives. A drain written past what a
/// whole number holds is read as the lowest one, and takes the most one can hold.
fn taken_by(added: i32) -> i32 {
    added.saturating_neg().max(0)
}

/// A number with no fraction.
fn whole(number: f32) -> Option<i32> {
    (number.fract() == 0.0).then_some(number as i32)
}

/// Whether a `HitDef` written as `section` leaves whoever it hits on the ground standing in its
/// hit state: see [`HitSummary::holds_them_standing`].
fn holds_them_standing(section: &TextSection, names: &mut Names) -> bool {
    // What isn't written reads as no fall, a hit that isn't a trip, no lift.
    let written_or = |key: &str, place: usize, unwritten: f32, names: &mut Names| match section.text(key) {
        None => Some(unwritten),
        Some(text) => match parse_expression_list(text, names) {
            Ok(nodes) if nodes.len() <= place => Some(unwritten),
            Ok(nodes) => nodes[place].as_ref().and_then(constant),
            Err(_) => None,
        },
    };
    let falls = written_or("fall", 0, 0.0, names).is_none_or(|fall| fall != 0.0);
    // Any y but 0 knocks whoever it hits into the air, up or down, as the documentation says
    // and Ikemen-GO does.
    let lifted = written_or("ground.velocity", 1, 0.0, names).is_none_or(|y| y != 0.0);
    let trips = section
        .text("ground.type")
        .is_some_and(|kind| kind.trim().to_ascii_lowercase().starts_with('t'));
    let sent_away = section.text("p2stateno").is_some();
    !(falls || lifted || trips || sent_away)
}

/// Whether every line of `lines` asks nothing but when in the state: a time, an animation's
/// element or end, or a number other than 0. A controller written so fires on its tick
/// whatever else happens.
fn asks_only_when(lines: &[TriggerLine]) -> bool {
    fn only_when(node: &Node) -> bool {
        match node {
            Node::Binary {
                operator: BinaryOperator::LogicalAnd,
                left,
                right,
            } => only_when(left) && only_when(right),
            _ => timing_in(node).is_some(),
        }
    }
    lines.iter().all(|line| only_when(&line.node))
}

/// When a controller with `lines` fires, by the first of its groups that says.
fn timing_of(lines: &[TriggerLine]) -> Timing {
    timings_of_each_group(lines)
        .into_iter()
        .next()
        .unwrap_or(Timing::Unknown)
}

/// When each numbered group of `lines` fires, with the `triggerall` lines in each.
fn timings_of_each_group(lines: &[TriggerLine]) -> Vec<Timing> {
    let mut groups: Vec<u16> = lines.iter().map(|line| line.group).collect();
    groups.retain(|group| *group != ALL_GROUPS);
    groups.sort_unstable();
    groups.dedup();
    let timing_of_group = |group: u16| {
        let mut timing = None;
        let mut understood = true;
        for line in lines
            .iter()
            .filter(|line| line.group == group || line.group == ALL_GROUPS)
        {
            match timing_in(&line.node) {
                Some(Timing::Always) => {}
                Some(found) => timing = timing.or(Some(found)),
                None => understood = false,
            }
        }
        match timing {
            Some(timing) => timing,
            None if understood => Timing::Always,
            None => Timing::Unknown,
        }
    };
    groups.into_iter().map(timing_of_group).collect()
}

/// What one line says about when. `Some(Always)` for a line that is only a number other than 0,
/// and `None` for a line that isn't about time.
fn timing_in(node: &Node) -> Option<Timing> {
    match node {
        Node::Binary {
            operator: BinaryOperator::LogicalAnd,
            left,
            right,
        } => match (timing_in(left), timing_in(right)) {
            (Some(Timing::Always), other) | (other, Some(Timing::Always)) => other,
            (Some(timing), _) | (_, Some(timing)) => Some(timing),
            (None, None) => None,
        },
        Node::Read {
            trigger: Trigger::AnimationElement { element, .. },
            ..
        } => Some(Timing::AtElement(*element)),
        Node::Binary { operator, left, right } => {
            let Node::Read { trigger, .. } = left.as_ref() else {
                return None;
            };
            let number = constant(right).and_then(whole)?;
            use BinaryOperator as Operator;
            match (trigger, operator) {
                (Trigger::Time, Operator::Equal | Operator::GreaterOrEqual) => Some(Timing::AtTime(number)),
                (Trigger::Time, Operator::Greater) => number.checked_add(1).map(Timing::AtTime),
                (Trigger::AnimationTime, Operator::Equal | Operator::GreaterOrEqual) if number == 0 => {
                    Some(Timing::AtAnimationEnd)
                }
                (Trigger::AnimationElementNumber, Operator::Equal | Operator::GreaterOrEqual) => {
                    Some(Timing::AtElement(number))
                }
                _ => None,
            }
        }
        _ => constant(node).filter(|number| *number != 0.0).map(|_| Timing::Always),
    }
}
