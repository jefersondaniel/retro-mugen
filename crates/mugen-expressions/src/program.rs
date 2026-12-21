//! [`TriggerProgram`]: a character's state code as flat data, built once when it loads.
//!
//! Every state is one list of [`Step`]s. Most steps are a plain test of one cell against a
//! range: passing goes to the next step, and failing jumps forward, to the next group of
//! `trigger`s or the next controller. So walking a state's hundreds of controllers takes
//! no dispatch, only a conditional branch per test, which is what the CPUs we care about
//! predict best, and it touches memory in ascending order, which they also like. What can't
//! be a plain test is a read or a piece of bytecode, reached from a step of its own.
//!
//! `&&`, `||` and `!` over tests can become jumps between steps. The list holds no pointers
//! and never changes, so it isn't part of a rollback.

use crate::assembler::{Assembler, ReadEntry, ReadFrom};
use crate::cell::CellTest;
use crate::instruction::Instruction;
use crate::node_analysis::{compared_with, StaticType};
use crate::{BinaryOperator, ExpressionError, IntegerRange, Names, Node, Redirection, Trigger, UnaryOperator, Value};

/// How many values a piece of bytecode may hold at once. The most in any game surveyed is 18.
pub(crate) const STACK_SIZE: usize = 64;
/// How many redirected `Cond`s may run inside each other.
pub(crate) const MAXIMUM_REDIRECTION_DEPTH: usize = 8;

/// Values of [`Step::cell`] from here up aren't cells.
pub(crate) const FIRST_SPECIAL_STEP: u16 = 0xFFF0;
/// Runs bytecode from `low`. Passes when it is true.
pub(crate) const BYTECODE_STEP: u16 = FIRST_SPECIAL_STEP;
/// Runs bytecode from `low`. Passes when it is false.
pub(crate) const BYTECODE_FALSE_STEP: u16 = FIRST_SPECIAL_STEP + 1;
/// Tests read test `low`.
pub(crate) const READ_STEP: u16 = FIRST_SPECIAL_STEP + 2;
/// All the controller's tests passed: `low` is its number, and `jump` leads to the next one.
pub(crate) const FIRE_STEP: u16 = FIRST_SPECIAL_STEP + 3;
/// Always jumps.
pub(crate) const JUMP_STEP: u16 = FIRST_SPECIAL_STEP + 4;
pub(crate) const END_STEP: u16 = FIRST_SPECIAL_STEP + 5;
/// Passes once `Time` has reached the value of cell `low`. It comes before a controller's
/// lines, so a controller that `persistent` is holding back doesn't run them, and what they
/// would do doesn't happen.
pub(crate) const PERSISTENCE_STEP: u16 = FIRST_SPECIAL_STEP + 6;

/// One step of a state. Twelve bytes, so five fit a cache line of the small CPUs.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[repr(C)]
pub(crate) struct Step {
    /// The cell to test, or what kind of step it is.
    pub cell: u16,
    /// How many steps forward when the test fails.
    pub jump: u16,
    pub low: i32,
    pub span: u32,
}

/// A read tested against fixed numbers: `numhelper(1400) = 0`, `enemy, life > 0`. Not worth
/// starting bytecode for, and these are common.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct ReadTest {
    pub entry: ReadEntry,
    pub argument: Option<i32>,
    pub redirection: Option<Redirection>,
    pub low: i32,
    pub span: u32,
}

/// A state's place in a [`TriggerProgram`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StateProgram {
    pub(crate) first_step: u32,
}

/// A parameter's expression in a [`TriggerProgram`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ExpressionId {
    pub(crate) first_instruction: u32,
}

/// One line of a controller.
#[derive(Clone, PartialEq, Debug)]
pub struct TriggerLine {
    /// 0 for `triggerall`, `n` for `triggern`.
    pub group: u16,
    pub node: Node,
}

/// What a character's expressions compiled to. It never changes, so characters can share one
/// and a rollback leaves it alone.
#[derive(Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TriggerProgram {
    pub(crate) steps: Vec<Step>,
    pub(crate) read_tests: Vec<ReadTest>,
    pub(crate) instructions: Vec<Instruction>,
    pub(crate) reads: Vec<ReadEntry>,
    /// The texts its expressions compare with, in lower case, by number. They belong to the
    /// program, not to whoever runs it, so a redirected `Name` or a state another character
    /// runs compares with what its own author wrote.
    pub(crate) texts: Vec<String>,
}

impl TriggerProgram {
    /// How much memory its parts take, in bytes.
    pub fn size_in_bytes(&self) -> usize {
        self.steps.len() * size_of::<Step>()
            + self.read_tests.len() * size_of::<ReadTest>()
            + self.instructions.len() * size_of::<Instruction>()
            + self.reads.len() * size_of::<ReadEntry>()
            + self.texts.iter().map(String::len).sum::<usize>()
    }
}

/// Builds a [`TriggerProgram`], one state at a time.
#[derive(Default)]
pub struct ProgramBuilder {
    steps: Vec<Step>,
    read_tests: Vec<ReadTest>,
    assembler: Assembler,
    too_far: bool,
}

impl ProgramBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a state. Its controllers come next, in the order they are written.
    pub fn begin_state(&mut self) -> StateProgram {
        StateProgram {
            first_step: self.steps.len() as u32,
        }
    }

    pub fn end_state(&mut self) -> Result<(), ExpressionError> {
        self.steps.push(Step {
            cell: END_STEP,
            jump: 0,
            low: 0,
            span: 0,
        });
        if self.too_far {
            return Err(ExpressionError {
                message: "a state has more tests than a jump can cross".to_string(),
                position: 0,
            });
        }
        Ok(())
    }

    /// Whether a controller with these `lines` can be added: one without a `trigger1`, or with an
    /// expression past a limit, can't.
    pub fn check_controller(lines: &[TriggerLine]) -> Result<(), ExpressionError> {
        if !lines.iter().any(|line| line.group == 1) {
            return Err(ExpressionError {
                message: "a controller needs a trigger1".to_string(),
                position: 0,
            });
        }
        lines.iter().try_for_each(|line| check_limits(&line.node))
    }

    /// Adds a controller, whose `lines` are its `triggerall`s and `trigger`s. Each group's lines
    /// keep their order. `trigger1` is needed, and a gap in the numbers ends the groups.
    pub fn add_controller(&mut self, number: u32, lines: &[TriggerLine]) -> Result<(), ExpressionError> {
        self.add_gated_controller(number, None, true, lines)
    }

    /// Adds a controller as [`add_controller`](Self::add_controller) does. With a
    /// `held_until_cell`, it isn't looked at until `Time` has reached what that cell holds, or
    /// for one that `runs_in_hit_pause`, the ticks its state has run, which go on in a hit pause.
    /// Unless it `runs_in_hit_pause`, it isn't looked at while its player is in a hit pause:
    /// one test of a cell, so its triggers don't run either.
    pub fn add_gated_controller(
        &mut self,
        number: u32,
        held_until_cell: Option<u16>,
        runs_in_hit_pause: bool,
        lines: &[TriggerLine],
    ) -> Result<(), ExpressionError> {
        Self::check_controller(lines)?;
        let mut to_next_controller = Vec::new();
        if !runs_in_hit_pause {
            to_next_controller.push(self.steps.len());
            // Passes while the pause left is 0.
            self.steps.push(Step {
                cell: crate::cell::HIT_PAUSE_TIME as u16,
                jump: 0,
                low: 0,
                span: 0,
            });
        }
        if let Some(cell) = held_until_cell {
            to_next_controller.push(self.steps.len());
            let clock = if runs_in_hit_pause {
                crate::cell::STATE_TICKS
            } else {
                crate::cell::TIME
            };
            self.steps.push(Step {
                cell: PERSISTENCE_STEP,
                jump: 0,
                low: cell as i32,
                span: clock as u32,
            });
        }
        for line in lines.iter().filter(|line| line.group == 0) {
            to_next_controller.extend(self.branch(&line.node, false));
        }
        let mut to_next_group: Vec<usize> = Vec::new();
        let mut group = 1;
        while lines.iter().any(|line| line.group == group) {
            self.jump_here(&to_next_group);
            to_next_group.clear();
            for line in lines.iter().filter(|line| line.group == group) {
                to_next_group.extend(self.branch(&line.node, false));
            }
            to_next_controller.push(self.steps.len());
            self.steps.push(Step {
                cell: FIRE_STEP,
                jump: 0,
                low: number as i32,
                span: 0,
            });
            group += 1;
        }
        self.jump_here(&to_next_group);
        self.jump_here(&to_next_controller);
        Ok(())
    }

    /// Adds an expression evaluated by itself, as a parameter is.
    pub fn add_expression(&mut self, node: &Node) -> Result<ExpressionId, ExpressionError> {
        check_limits(node)?;
        Ok(ExpressionId {
            first_instruction: self.assembler.assemble(node),
        })
    }

    /// The program, with the texts of `names` that its expressions compare with.
    pub fn build(self, names: &Names) -> TriggerProgram {
        TriggerProgram {
            steps: self.steps,
            read_tests: self.read_tests,
            instructions: self.assembler.instructions,
            reads: self.assembler.reads,
            texts: names.texts().to_vec(),
        }
    }

    /// Adds steps that jump when `node` is as truthful as `jump_when`, and carry on otherwise.
    /// Answers which steps jump, for their target to be filled in.
    fn branch(&mut self, node: &Node, jump_when: bool) -> Vec<usize> {
        if let Some(CellTest { cell, range }) = node.cell_test() {
            let range = if jump_when { range.negated() } else { range };
            return self.range_step(cell as u16, range);
        }
        match node {
            Node::Int(value) => self.constant_step(Value::Int(*value), jump_when),
            Node::Float(value) => self.constant_step(Value::Float(*value), jump_when),
            Node::Binary {
                operator: BinaryOperator::LogicalAnd,
                left,
                right,
            } => self.both(left, right, false, jump_when),
            Node::Binary {
                operator: BinaryOperator::LogicalOr,
                left,
                right,
            } => self.both(left, right, true, jump_when),
            // The not of bottom is bottom, which is false, as is what it is the not of: only what
            // can't be bottom turns into the opposite jump.
            Node::Unary {
                operator: UnaryOperator::LogicalNot,
                operand,
            } if !can_be_bottom(operand) => self.branch(operand, !jump_when),
            _ => match read_test_of(node) {
                Some((entry, argument, redirection, range)) => {
                    let range = if jump_when { range.negated() } else { range };
                    self.read_step(entry, argument, redirection, range)
                }
                None => {
                    let first_instruction = self.assembler.assemble(node);
                    self.steps.push(Step {
                        cell: if jump_when { BYTECODE_FALSE_STEP } else { BYTECODE_STEP },
                        jump: 0,
                        low: first_instruction as i32,
                        span: 0,
                    });
                    vec![self.steps.len() - 1]
                }
            },
        }
    }

    /// `left && right` when `stop_on` is false, `left || right` when it is true: `left` being
    /// as truthful as `stop_on` settles it without `right`, whose steps it then jumps over, as
    /// [`BinaryOperator`] says.
    fn both(&mut self, left: &Node, right: &Node, stop_on: bool, jump_when: bool) -> Vec<usize> {
        if stop_on == jump_when {
            // What settles it is also what jumps: either side can.
            let mut jumps = self.branch(left, jump_when);
            jumps.extend(self.branch(right, jump_when));
            jumps
        } else {
            // What settles it carries on past the right side, which alone decides the jump.
            let settled = self.branch(left, stop_on);
            let jumps = self.branch(right, jump_when);
            self.jump_here(&settled);
            jumps
        }
    }

    /// A number written as a whole line, or a side of one: a step that always jumps, or none.
    fn constant_step(&mut self, value: Value, jump_when: bool) -> Vec<usize> {
        if value.is_true() == jump_when {
            self.jump_step()
        } else {
            Vec::new()
        }
    }

    /// A step that always jumps.
    fn jump_step(&mut self) -> Vec<usize> {
        self.steps.push(Step {
            cell: JUMP_STEP,
            jump: 0,
            low: 0,
            span: 0,
        });
        vec![self.steps.len() - 1]
    }

    fn range_step(&mut self, cell: u16, range: IntegerRange) -> Vec<usize> {
        self.steps.push(if range.is_empty {
            Step {
                cell: JUMP_STEP,
                jump: 0,
                low: 0,
                span: 0,
            }
        } else {
            Step {
                cell,
                jump: 0,
                low: range.low,
                span: range.span,
            }
        });
        vec![self.steps.len() - 1]
    }

    fn read_step(
        &mut self,
        entry: ReadEntry,
        argument: Option<i32>,
        redirection: Option<Redirection>,
        range: IntegerRange,
    ) -> Vec<usize> {
        if range.is_empty {
            // The read could still be asked for its answer, but nothing it does can be seen.
            return self.range_step(0, range);
        }
        self.read_tests.push(ReadTest {
            entry,
            argument,
            redirection,
            low: range.low,
            span: range.span,
        });
        let index = (self.read_tests.len() - 1) as i32;
        self.steps.push(Step {
            cell: READ_STEP,
            jump: 0,
            low: index,
            span: 0,
        });
        vec![self.steps.len() - 1]
    }

    /// Makes `jumps` land on the next step.
    fn jump_here(&mut self, jumps: &[usize]) {
        let here = self.steps.len();
        for at in jumps {
            match u16::try_from(here - at) {
                Ok(distance) => self.steps[*at].jump = distance,
                Err(_) => self.too_far = true,
            }
        }
    }
}

/// `numhelper(1400) = 0`, and `enemy, life > 0`: a read that needs no bytecode, compared with
/// fixed numbers or taken as true or false.
///
/// A read test compares 0 when the read is bottom or has no one to read, which is what a
/// comparison and a test of truth make of bottom. An interval makes bottom of it instead, so
/// only a read that can never be bottom is tested against one here.
fn read_test_of(node: &Node) -> Option<(ReadEntry, Option<i32>, Option<Redirection>, IntegerRange)> {
    match node {
        Node::Binary { operator, left, right } => {
            let Node::Int(number) = **right else {
                return None;
            };
            let range = compared_with(*operator, number)?;
            let (entry, argument, redirection) = plain_read(left)?;
            Some((entry, argument, redirection, range))
        }
        Node::Interval {
            value,
            low,
            high,
            low_open,
            high_open,
            negated,
        } => {
            let (Node::Int(low), Node::Int(high)) = (&**low, &**high) else {
                return None;
            };
            let (entry, argument, redirection) = plain_read(value)?;
            if redirection.is_some() || !cannot_be_bottom(entry.trigger) {
                return None;
            }
            let range = IntegerRange::interval(*low, *high, *low_open, *high_open);
            Some((entry, argument, None, if *negated { range.negated() } else { range }))
        }
        _ => {
            let (entry, argument, redirection) = plain_read(node)?;
            Some((entry, argument, redirection, IntegerRange::not_equal(0)))
        }
    }
}

fn plain_read(node: &Node) -> Option<(ReadEntry, Option<i32>, Option<Redirection>)> {
    match node {
        Node::Read { trigger, arguments } if StaticType::from(trigger.value_type()) == StaticType::Int => {
            let argument = match arguments.as_slice() {
                [] => None,
                [Node::Int(value)] => Some(*value),
                _ => return None,
            };
            trigger.is_pure().then(|| (ReadEntry::new(*trigger), argument, None))
        }
        Node::Redirected {
            redirection,
            argument: None,
            read,
        } if matches!(**read, Node::Read { .. }) => {
            let (entry, argument, _) = plain_read(read)?;
            Some((entry, argument, Some(*redirection)))
        }
        _ => None,
    }
}

/// Whether a trigger's answer can never be bottom: those read from a cell of whoever is read, or
/// compared with a text. Anything the fight answers can be, and so can an opponent's cell, as
/// there may be no opponent, and a variable, whose index may be out of range.
fn cannot_be_bottom(trigger: Trigger) -> bool {
    matches!(
        ReadEntry::new(trigger).from,
        ReadFrom::Cell(_) | ReadFrom::CellInRange { .. } | ReadFrom::Text(_)
    )
}

/// Whether `node` can come to bottom, as far as its form tells: anything it can't tell is taken
/// as one that can. Comparisons and logical operators count bottom as 0 and give 1 or 0, and a
/// negation and arithmetic on ints count it as 0 too.
fn can_be_bottom(node: &Node) -> bool {
    use BinaryOperator as Binary;
    if node.cell_test().is_some() {
        return false;
    }
    match node {
        Node::Int(_) | Node::Float(_) => false,
        Node::Binary {
            operator: Binary::Add | Binary::Subtract | Binary::Multiply,
            left,
            right,
        } => left.static_type() != StaticType::Int || right.static_type() != StaticType::Int,
        Node::Unary {
            operator: UnaryOperator::Negate,
            ..
        } => false,
        Node::Unary {
            operator: UnaryOperator::LogicalNot,
            operand,
        } => can_be_bottom(operand),
        Node::Binary {
            operator:
                Binary::Greater
                | Binary::GreaterOrEqual
                | Binary::Less
                | Binary::LessOrEqual
                | Binary::Equal
                | Binary::NotEqual
                | Binary::LogicalAnd
                | Binary::LogicalXor
                | Binary::LogicalOr,
            ..
        } => false,
        Node::Read { trigger, .. } => !cannot_be_bottom(*trigger),
        _ => true,
    }
}

fn check_limits(node: &Node) -> Result<(), ExpressionError> {
    if node.stack_depth() >= STACK_SIZE {
        return Err(ExpressionError {
            message: "the expression holds too many values at once".to_string(),
            position: 0,
        });
    }
    if node.redirection_depth() >= MAXIMUM_REDIRECTION_DEPTH {
        return Err(ExpressionError {
            message: "too many redirections inside each other".to_string(),
            position: 0,
        });
    }
    Ok(())
}
