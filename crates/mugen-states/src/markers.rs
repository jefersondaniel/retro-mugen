//! A character's own markers, read from its negative states: the explods some characters make to
//! remember a press, a release or a step of a motion, the rules that make and remove them, and the entries that read
//! them ([`MarkerAnalysis`]).
//!
//! A rule's or an entry's triggers are read as alternatives (`trigger1`, `trigger2`, ..., each with the `triggerall`
//! lines, and more where a line offers one thing or another), each a conjunction of [`MarkerAtom`]s: its own commands
//! or a helper's, its own markers out or not, `HitPauseTime`, its own facing. What holds for a root player the fight
//! answers `AILevel` 0 for (who plays, being no helper, a helper being out) asks nothing more. A read of the opponent,
//! or anything else not understood, is kept as [`MarkerAtom::Unread`]: it may hold or not. An entry's other conditions
//! (state, control, contact, time, power) are left to [`Requirements`], as any entry's are.
//!
//! Nothing a fight runs depends on it.

use mugen_expressions::{BinaryOperator, Names, Node, Redirection, Trigger, TriggerLine, UnaryOperator};
use mugen_text::{TextSection, ValueSource};

use crate::requirements::{constant, whole_id};
use crate::Requirements;

/// The group of `triggerall` lines.
const ALL_GROUPS: u16 = 0;
/// How many alternatives one controller's triggers are read into at most: more than the rules of a character's button
/// buffer ever have. One with more is read as anything ([`MarkerRule::more_than_kept`]).
const MOST_ALTERNATIVES: usize = 64;
/// What `removetime` is written as for an explod that stays until it is removed.
const STAYS: i32 = -1;
/// What `Facing` answers for a player facing right.
const FACING_RIGHT: f32 = 1.0;
/// The tick a hit pause takes off the lengthening a marker made in one is written with: `HitPauseTime - 1`.
const LENGTHENING_OFFSET: f32 = 1.0;

/// One test of a marker rule's or entry's alternative.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MarkerAtom {
    /// A command of its player's, or of the helper with that id, true or not.
    Command {
        name: u16,
        wanted: bool,
        helper: Option<i32>,
    },
    /// One of its player's explods with that id out, or none.
    Marker { id: i32, out: bool },
    /// Its player in a hit pause, or not.
    HitPause { wanted: bool },
    /// Its player facing right, or not.
    FacingRight { wanted: bool },
    /// A helper with that id out: read once the helpers are known.
    HelperOut { id: i32 },
    /// Something not read here: of the opponent, or not understood. It may hold or not.
    Unread,
}

/// How long a marker is out once made.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MarkerLife {
    /// `removetime` as a number, with `HitPauseTime - 1` more when made in a hit pause where `lengthened`.
    Ticks { ticks: i32, lengthened: bool },
    /// Until a rule removes it.
    Stays,
    /// Not read: as long as anyone looks.
    Unread,
}

/// An `Explod` or `RemoveExplod` of a negative state, with a written id.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MarkerRule {
    pub id: i32,
    /// It makes one; else it removes every one with its id.
    pub makes: bool,
    pub in_state: i32,
    /// Its place among all of the character's controllers, which is the order they run in.
    pub controller: u32,
    /// It runs while its player is in a hit pause (`ignorehitpause`).
    pub runs_in_hit_pause: bool,
    pub life: MarkerLife,
    pub ways: Vec<Vec<MarkerAtom>>,
    /// Its triggers had more alternatives than are kept: it may pass whenever.
    pub more_than_kept: bool,
}

/// One alternative of an entry that reads a marker: its marker tests, and the rest of what it asks.
#[derive(Clone, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MarkerEntryWay {
    pub atoms: Vec<MarkerAtom>,
    pub rest: Requirements,
}

/// A change of state of a negative state, to a state written as a number, of which some alternative reads a marker.
#[derive(Clone, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MarkerEntry {
    pub in_state: i32,
    pub controller: u32,
    pub destination: i32,
    /// Only the alternatives that ask a marker to be out: the others are the command ways they are.
    pub ways: Vec<MarkerEntryWay>,
    /// The commands of its own player that one of its other alternatives asks to be true: an entry
    /// that reads a press's marker or the command of that press.
    pub command_names: Vec<u16>,
}

/// What a character's negative states make of its markers.
#[derive(Clone, PartialEq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MarkerAnalysis {
    /// In the order they run: -3, then -2, then -1, each in the order of the file.
    pub rules: Vec<MarkerRule>,
    pub entries: Vec<MarkerEntry>,
    /// The states of 0 and up that remove the explod with an id: (state, id).
    pub removed_in_states: Vec<(i32, i32)>,
}

impl MarkerAnalysis {
    /// Takes in a controller of `state` of `kind` (in lower case), read as `lines` with its `section`.
    pub(crate) fn read_controller(
        &mut self,
        state: i32,
        kind: &str,
        number: u32,
        section: &TextSection,
        lines: &[TriggerLine],
        names: &mut Names,
    ) {
        match kind {
            "explod" | "removeexplod" if state < 0 => {
                let Some(id) = id_of(section, names) else {
                    return;
                };
                let makes = kind == "explod";
                let life = if makes {
                    life_of(section, names)
                } else {
                    MarkerLife::Stays
                };
                let runs_in_hit_pause = section
                    .text("ignorehitpause")
                    .and_then(|text| mugen_expressions::parse_expression_list(text, names).ok())
                    .and_then(|nodes| nodes.first().cloned().flatten())
                    .and_then(|node| constant(&node))
                    .is_some_and(|value| value != 0.0);
                let (ways, more_than_kept) = alternatives(lines);
                let ways = ways
                    .into_iter()
                    .map(|way| way.into_iter().map(|piece| piece.atom()).collect())
                    .collect();
                self.rules.push(MarkerRule {
                    id,
                    makes,
                    in_state: state,
                    controller: number,
                    runs_in_hit_pause,
                    life,
                    ways,
                    more_than_kept,
                });
            }
            "removeexplod" => {
                if let Some(id) = id_of(section, names) {
                    self.removed_in_states.push((state, id));
                }
            }
            "changestate" if state < 0 => {
                let Some(destination) =
                    mugen_expressions::parse_expression_list(section.text("value").unwrap_or_default(), names)
                        .ok()
                        .and_then(|nodes| nodes.first().cloned().flatten())
                        .and_then(|node| whole_id(&node))
                else {
                    return;
                };
                let (alternatives, _) = alternatives(lines);
                let mut ways = Vec::new();
                let mut command_names = Vec::new();
                for way in alternatives {
                    let asks_a_marker = way
                        .iter()
                        .any(|piece| matches!(piece, Piece::Atom(MarkerAtom::Marker { out: true, .. })));
                    if !asks_a_marker {
                        for piece in &way {
                            if let Piece::Atom(MarkerAtom::Command {
                                name,
                                wanted: true,
                                helper: None,
                            }) = piece
                            {
                                if !command_names.contains(name) {
                                    command_names.push(*name);
                                }
                            }
                        }
                        continue;
                    }
                    let mut atoms = Vec::new();
                    let mut rest_lines = Vec::new();
                    for piece in way {
                        match piece {
                            Piece::Atom(atom) => atoms.push(atom),
                            Piece::Rest(node) => rest_lines.push(TriggerLine { group: 1, node }),
                        }
                    }
                    // What else it asks, as any entry's is read: one way, or none where it can't pass.
                    let rest = if rest_lines.is_empty() {
                        vec![Requirements::default()]
                    } else {
                        Requirements::ways_of(&rest_lines)
                    };
                    for rest in rest {
                        ways.push(MarkerEntryWay {
                            atoms: atoms.clone(),
                            rest,
                        });
                    }
                }
                if !ways.is_empty() {
                    self.entries.push(MarkerEntry {
                        in_state: state,
                        controller: number,
                        destination,
                        ways,
                        command_names,
                    });
                }
            }
            _ => {}
        }
    }

    /// Once every state is read: the rules in the order they run, and a helper asked to be out read as out where it is
    /// one made to read its player's buttons (it is, for as long as its player plays), else as not read.
    pub(crate) fn finish(&mut self, helpers_that_read_buttons: &[i32]) {
        self.rules.sort_by_key(|rule| (rule.in_state, rule.controller));
        self.entries.sort_by_key(|entry| (entry.in_state, entry.controller));
        let settle = |atoms: &mut Vec<MarkerAtom>| {
            atoms
                .retain(|atom| !matches!(atom, MarkerAtom::HelperOut { id } if helpers_that_read_buttons.contains(id)));
            for atom in atoms.iter_mut() {
                if let MarkerAtom::HelperOut { .. } = atom {
                    *atom = MarkerAtom::Unread;
                }
                if let MarkerAtom::Command { helper: Some(id), .. } = atom {
                    if !helpers_that_read_buttons.contains(id) {
                        *atom = MarkerAtom::Unread;
                    }
                }
            }
        };
        for rule in &mut self.rules {
            rule.ways.iter_mut().for_each(settle);
        }
        for entry in &mut self.entries {
            for way in &mut entry.ways {
                settle(&mut way.atoms);
            }
        }
    }
}

/// The `id` of a controller, written as a whole number.
fn id_of(section: &TextSection, names: &mut Names) -> Option<i32> {
    let nodes = mugen_expressions::parse_expression_list(section.text("id")?, names).ok()?;
    nodes.first()?.as_ref().and_then(whole_id)
}

/// `removetime` of an explod: a number, a number with `ifElse(HitPauseTime, HitPauseTime - 1, 0)` added, -1, or not
/// read (left out, which is until its action ends, or anything else).
fn life_of(section: &TextSection, names: &mut Names) -> MarkerLife {
    let Some(node) = section
        .text("removetime")
        .and_then(|text| mugen_expressions::parse_expression_list(text, names).ok())
        .and_then(|nodes| nodes.first().cloned().flatten())
    else {
        return MarkerLife::Unread;
    };
    if let Some(value) = constant(&node) {
        return if value == STAYS as f32 {
            MarkerLife::Stays
        } else if value >= 0.0 && value.fract() == 0.0 {
            MarkerLife::Ticks {
                ticks: value as i32,
                lengthened: false,
            }
        } else {
            MarkerLife::Unread
        };
    }
    if let Node::Binary {
        operator: BinaryOperator::Add,
        left,
        right,
    } = &node
    {
        let (number, other) = match (constant(left), constant(right)) {
            (Some(number), None) => (number, right.as_ref()),
            (None, Some(number)) => (number, left.as_ref()),
            _ => return MarkerLife::Unread,
        };
        if number >= 0.0 && is_hit_pause_lengthening(other) {
            return MarkerLife::Ticks {
                ticks: number as i32,
                lengthened: true,
            };
        }
    }
    MarkerLife::Unread
}

/// `ifElse(HitPauseTime, HitPauseTime - 1, 0)`, or `cond(...)` alike.
fn is_hit_pause_lengthening(node: &Node) -> bool {
    let (Node::IfElse {
        condition,
        when_true,
        when_false,
    }
    | Node::Cond {
        condition,
        when_true,
        when_false,
    }) = node
    else {
        return false;
    };
    let reads_hit_pause = |node: &Node| {
        matches!(
            node,
            Node::Read {
                trigger: Trigger::HitPauseTime,
                ..
            }
        )
    };
    let minus_one = matches!(when_true.as_ref(), Node::Binary { operator: BinaryOperator::Subtract, left, right }
        if reads_hit_pause(left) && constant(right) == Some(LENGTHENING_OFFSET));
    reads_hit_pause(condition) && minus_one && constant(when_false) == Some(0.0)
}

/// One part of an alternative: a test read here, or something left to [`Requirements`].
#[derive(Clone, Debug)]
enum Piece {
    Atom(MarkerAtom),
    Rest(Node),
}

impl Piece {
    /// As a marker rule reads it: what is left to [`Requirements`] isn't read in a rule.
    fn atom(self) -> MarkerAtom {
        match self {
            Piece::Atom(atom) => atom,
            Piece::Rest(_) => MarkerAtom::Unread,
        }
    }
}

/// Every alternative `lines` pass by, as conjunctions of pieces, and whether some were left out.
fn alternatives(lines: &[TriggerLine]) -> (Vec<Vec<Piece>>, bool) {
    let mut cut = false;
    let mut shared: Vec<Vec<Piece>> = vec![Vec::new()];
    for line in lines.iter().filter(|line| line.group == ALL_GROUPS) {
        shared = and(shared, expand(&line.node, false), &mut cut);
    }
    let mut groups: Vec<u16> = lines
        .iter()
        .map(|line| line.group)
        .filter(|group| *group != ALL_GROUPS)
        .collect();
    groups.sort_unstable();
    groups.dedup();
    let mut ways = Vec::new();
    for group in groups {
        let mut of_group = shared.clone();
        for line in lines.iter().filter(|line| line.group == group) {
            of_group = and(of_group, expand(&line.node, false), &mut cut);
        }
        ways.extend(of_group);
    }
    if ways.len() > MOST_ALTERNATIVES {
        cut = true;
        ways.truncate(MOST_ALTERNATIVES);
    }
    (ways, cut)
}

/// Every conjunction of `left` with every one of `right`.
fn and(left: Vec<Vec<Piece>>, right: Option<Vec<Vec<Piece>>>, cut: &mut bool) -> Vec<Vec<Piece>> {
    // `None`: it never passes.
    let Some(right) = right else {
        return Vec::new();
    };
    let mut both = Vec::new();
    for way in &left {
        for other in &right {
            if both.len() == MOST_ALTERNATIVES {
                *cut = true;
                return both;
            }
            let mut joined = way.clone();
            joined.extend(other.iter().cloned());
            both.push(joined);
        }
    }
    both
}

/// Whether `node` reads anything this reading splits by: a command, an explod, `HitPauseTime`, facing.
fn worth_splitting(node: &Node) -> bool {
    crate::requirements::mentions(node, |trigger| {
        matches!(
            trigger,
            Trigger::Command { .. } | Trigger::ExplodCount | Trigger::HitPauseTime | Trigger::Facing
        )
    }) || matches!(node, Node::Redirected { .. })
}

/// The alternatives `node` passes by (`negated`: by which it fails), as conjunctions; `None` where it never passes;
/// `Some(vec![vec![]])` where it asks nothing.
fn expand(node: &Node, negated: bool) -> Option<Vec<Vec<Piece>>> {
    let asks_nothing = Some(vec![Vec::new()]);
    match node {
        // A conjunction is always split; an alternative only where it reads what is split by here (an alternative of
        // states or the like is left whole to `Requirements`, which reads it as one).
        Node::Binary {
            operator: operator @ (BinaryOperator::LogicalAnd | BinaryOperator::LogicalOr),
            left,
            right,
        } if worth_splitting(node) || (*operator == BinaryOperator::LogicalAnd) != negated => {
            let both = (*operator == BinaryOperator::LogicalAnd) != negated;
            let (left, right) = (expand(left, negated), expand(right, negated));
            if both {
                let mut cut = false;
                Some(and(left?, right, &mut cut))
            } else {
                let mut either = left.unwrap_or_default();
                either.extend(right.unwrap_or_default());
                (!either.is_empty()).then_some(either)
            }
        }
        Node::Unary {
            operator: UnaryOperator::LogicalNot,
            operand,
        } => expand(operand, !negated),
        Node::IfElse {
            condition,
            when_true,
            when_false,
        }
        | Node::Cond {
            condition,
            when_true,
            when_false,
        } if worth_splitting(node) => {
            let mut cut = false;
            let mut either = and(
                expand(condition, false).unwrap_or_default(),
                expand(when_true, negated),
                &mut cut,
            );
            either.extend(and(
                expand(condition, true).unwrap_or_default(),
                expand(when_false, negated),
                &mut cut,
            ));
            (!either.is_empty()).then_some(either)
        }
        _ => {
            if let Some(number) = constant(node) {
                return if (number != 0.0) != negated { asks_nothing } else { None };
            }
            match atom_of(node) {
                Some(Leaf::Atom(atom)) => Some(vec![vec![Piece::Atom(if negated { negate(atom) } else { atom })]]),
                Some(Leaf::Holds(holds)) => {
                    if holds != negated {
                        asks_nothing
                    } else {
                        None
                    }
                }
                None if negated => Some(vec![vec![Piece::Rest(Node::Unary {
                    operator: UnaryOperator::LogicalNot,
                    operand: Box::new(node.clone()),
                })]]),
                None => Some(vec![vec![Piece::Rest(node.clone())]]),
            }
        }
    }
}

/// A test read by itself.
enum Leaf {
    Atom(MarkerAtom),
    /// Settled for a root player played as a person: true or false.
    Holds(bool),
}

fn negate(atom: MarkerAtom) -> MarkerAtom {
    match atom {
        MarkerAtom::Command { name, wanted, helper } => MarkerAtom::Command {
            name,
            wanted: !wanted,
            helper,
        },
        MarkerAtom::Marker { id, out } => MarkerAtom::Marker { id, out: !out },
        MarkerAtom::HitPause { wanted } => MarkerAtom::HitPause { wanted: !wanted },
        MarkerAtom::FacingRight { wanted } => MarkerAtom::FacingRight { wanted: !wanted },
        // A helper asked not to be out, or anything not read negated, isn't read.
        MarkerAtom::HelperOut { .. } | MarkerAtom::Unread => MarkerAtom::Unread,
    }
}

/// What a single test asks, when it is one read here. `None` for anything else: left to [`Requirements`].
fn atom_of(node: &Node) -> Option<Leaf> {
    // A read of someone else's: a helper's commands are read, anything of the opponent's or else isn't.
    if let Node::Redirected {
        redirection,
        argument,
        read,
    } = node
    {
        let helper = match (redirection, argument) {
            (Redirection::Helper, Some(id)) => whole_id(id),
            _ => None,
        };
        return match (helper, test_of(read)) {
            (Some(helper), Some((Trigger::Command { index, negated }, _, wanted))) => {
                Some(Leaf::Atom(MarkerAtom::Command {
                    name: index,
                    wanted: wanted != negated,
                    helper: Some(helper),
                }))
            }
            _ => Some(Leaf::Atom(MarkerAtom::Unread)),
        };
    }
    if crate::requirements::mentions(node, |trigger| trigger == Trigger::AiLevel) {
        return crate::requirements::truth_for_a_person(node).map(Leaf::Holds);
    }
    if let Some(wanted) = facing_test(node) {
        return Some(Leaf::Atom(MarkerAtom::FacingRight { wanted }));
    }
    let (trigger, arguments, wanted) = test_of(node)?;
    let atom = match trigger {
        Trigger::Command { index, negated } => MarkerAtom::Command {
            name: index,
            wanted: wanted != negated,
            helper: None,
        },
        Trigger::ExplodCount => MarkerAtom::Marker {
            id: arguments.first().and_then(whole_id)?,
            out: wanted,
        },
        Trigger::HitPauseTime => MarkerAtom::HitPause { wanted },
        // A root player is no helper.
        Trigger::IsHelper | Trigger::IsHelperWithId => return Some(Leaf::Holds(!wanted)),
        Trigger::HelperCount if wanted => MarkerAtom::HelperOut {
            id: arguments.first().and_then(whole_id)?,
        },
        _ => return None,
    };
    Some(Leaf::Atom(atom))
}

/// `Facing = 1`, `Facing = -1`, `Facing != 1`, ...: whether it wants its player facing right.
fn facing_test(node: &Node) -> Option<bool> {
    let Node::Binary { operator, left, right } = node else {
        return None;
    };
    if !matches!(
        left.as_ref(),
        Node::Read {
            trigger: Trigger::Facing,
            ..
        }
    ) {
        return None;
    }
    let right_wanted = constant(right)? == FACING_RIGHT;
    match operator {
        BinaryOperator::Equal => Some(right_wanted),
        BinaryOperator::NotEqual => Some(!right_wanted),
        _ => None,
    }
}

/// A read wanted true or false by itself: `x`, `!x`, `x = 0`, `x != 0`, `x > 0`, `x = 1` for yes-or-no reads.
fn test_of(node: &Node) -> Option<(Trigger, &[Node], bool)> {
    match node {
        Node::Read { trigger, arguments } => Some((*trigger, arguments, true)),
        Node::Unary {
            operator: UnaryOperator::LogicalNot,
            operand,
        } => test_of(operand).map(|(trigger, arguments, wanted)| (trigger, arguments, !wanted)),
        Node::Binary { operator, left, right } => {
            let Node::Read { trigger, arguments } = left.as_ref() else {
                return None;
            };
            let number = constant(right)?;
            let counts = matches!(
                trigger,
                Trigger::ExplodCount | Trigger::HelperCount | Trigger::HitPauseTime
            );
            let answers_yes_or_no = matches!(
                trigger,
                Trigger::Command { .. } | Trigger::IsHelper | Trigger::IsHelperWithId
            );
            let wanted = match (operator, number == 0.0, number == 1.0) {
                (BinaryOperator::Equal, true, _) => false,
                (BinaryOperator::NotEqual | BinaryOperator::Greater, true, _) => true,
                (BinaryOperator::GreaterOrEqual, _, true) if counts => true,
                (BinaryOperator::Equal, _, true) if answers_yes_or_no => true,
                (BinaryOperator::NotEqual, _, true) if answers_yes_or_no => false,
                _ => return None,
            };
            Some((*trigger, arguments, wanted))
        }
        _ => None,
    }
}
