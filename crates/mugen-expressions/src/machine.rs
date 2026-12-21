//! [`Machine`]: runs a [`TriggerProgram`]. It allocates nothing, and holds nothing between
//! calls that a rollback would care about.

use crate::assembler::{ReadEntry, ReadFrom};
use crate::instruction::Instruction;
use crate::program::{
    ExpressionId, ReadTest, StateProgram, Step, TriggerProgram, BYTECODE_FALSE_STEP, BYTECODE_STEP, END_STEP,
    FIRE_STEP, FIRST_SPECIAL_STEP, JUMP_STEP, MAXIMUM_REDIRECTION_DEPTH, PERSISTENCE_STEP, READ_STEP, STACK_SIZE,
};
use crate::{cell, truncate, PlayerIndex, Redirection, Trigger, TriggerSource, Value, VariableKind};

/// [`STACK_SIZE`] is a power of two, so masking keeps an index in range with no check. The
/// program builder has made sure it never needs to.
const STACK_MASK: usize = STACK_SIZE - 1;
const REDIRECTION_MASK: usize = MAXIMUM_REDIRECTION_DEPTH - 1;
const _: () = assert!(STACK_SIZE.is_power_of_two() && MAXIMUM_REDIRECTION_DEPTH.is_power_of_two());

const KIND_INT: u32 = 0;
const KIND_FLOAT: u32 = 1;
const KIND_BOTTOM: u32 = 2;

/// A value as two words. A bottom's bits are 0, so what counts it as 0 doesn't have to look.
#[derive(Clone, Copy)]
struct Slot {
    kind: u32,
    bits: u32,
}

impl Slot {
    const BOTTOM: Self = Self {
        kind: KIND_BOTTOM,
        bits: 0,
    };

    #[inline(always)]
    fn int(value: i32) -> Self {
        Self {
            kind: KIND_INT,
            bits: value as u32,
        }
    }

    #[inline(always)]
    fn boolean(value: bool) -> Self {
        Self {
            kind: KIND_INT,
            bits: value as u32,
        }
    }

    #[inline(always)]
    fn float(value: f32) -> Self {
        Self {
            kind: KIND_FLOAT,
            bits: value.to_bits(),
        }
    }

    #[inline(always)]
    fn from_value(value: Value) -> Self {
        match value {
            Value::Int(value) => Self::int(value),
            Value::Float(value) => Self::float(value),
            Value::Bottom => Self::BOTTOM,
        }
    }

    #[inline(always)]
    fn to_value(self) -> Value {
        match self.kind {
            KIND_INT => Value::Int(self.bits as i32),
            KIND_FLOAT => Value::Float(f32::from_bits(self.bits)),
            _ => Value::Bottom,
        }
    }

    /// A float result, or bottom for one that is not a number, as
    /// [`Value::float_result`] says.
    #[inline(always)]
    fn float_result(value: f32) -> Self {
        if value.is_nan() {
            Self::BOTTOM
        } else {
            Self::float(value)
        }
    }

    /// As [`Value::is_true`] says: bottom, a float zero of either sign and a float that is not a
    /// number are false.
    #[inline(always)]
    fn is_true(self) -> bool {
        match self.kind {
            KIND_INT => self.bits != 0,
            KIND_FLOAT => {
                let value = self.as_float();
                value != 0.0 && !value.is_nan()
            }
            _ => false,
        }
    }

    #[inline(always)]
    fn as_int(self) -> i32 {
        self.bits as i32
    }

    #[inline(always)]
    fn as_float(self) -> f32 {
        f32::from_bits(self.bits)
    }
}

/// Where a walk through a state's controllers has got to.
#[derive(Clone, Copy, Debug)]
pub struct ProgramCursor {
    step: usize,
}

impl StateProgram {
    /// A walk from the state's first controller.
    pub fn start(self) -> ProgramCursor {
        ProgramCursor {
            step: self.first_step as usize,
        }
    }
}

/// The room bytecode works in. Make one and keep using it.
pub struct Machine {
    stack: [Slot; STACK_SIZE],
    evaluators: [PlayerIndex; MAXIMUM_REDIRECTION_DEPTH],
}

impl Default for Machine {
    fn default() -> Self {
        Self::new()
    }
}

/// A cell of a player's array, where past the end reads as 0.
#[inline(always)]
fn cell_value(cells: &[i32], cell: usize) -> i32 {
    cells.get(cell).copied().unwrap_or(0)
}

/// How much longer the command numbered `index`, in the list the program running in `home`'s
/// code was made with, is true for `target`: what `home`'s cells show of it, or, for anyone a
/// redirection leads to however deep, what the fight answers, which reads that player by that
/// same list ([`TriggerSource::redirected_command`]).
#[inline(always)]
fn command_time<S: TriggerSource>(source: &S, home: PlayerIndex, target: PlayerIndex, index: u16) -> i32 {
    if target == home {
        cell_value(source.cells(home), cell::FIRST_COMMAND + usize::from(index))
    } else {
        source.redirected_command(home, target, index)
    }
}

/// Whether `value` lies `span` or less above `low`, wrapping round. See
/// [`IntegerRange`](crate::IntegerRange).
#[inline(always)]
fn in_range(value: i32, low: i32, span: u32) -> bool {
    (value.wrapping_sub(low) as u32) <= span
}

/// The one way anything is read, so units are only converted here.
#[inline]
fn read_entry<S: TriggerSource>(
    entry: &ReadEntry,
    texts: &[String],
    source: &mut S,
    home: PlayerIndex,
    evaluator: PlayerIndex,
    target: PlayerIndex,
    argument: Value,
) -> Slot {
    match entry.from {
        ReadFrom::Cell(cell) => Slot::int(cell_value(source.cells(target), cell as usize)),
        ReadFrom::CellInRange { cell, range } => {
            let value = match entry.trigger {
                Trigger::Command { index, .. } => command_time(source, home, target, index),
                _ => cell_value(source.cells(target), cell as usize),
            };
            Slot::boolean(range.contains(value))
        }
        ReadFrom::OpponentCell(cell) => match source.opponent(target) {
            Some(opponent) => Slot::int(cell_value(source.cells(opponent), cell as usize)),
            None => Slot::BOTTOM,
        },
        ReadFrom::OpponentCellInRange { cell, range } => match source.opponent(target) {
            Some(opponent) => Slot::boolean(range.contains(cell_value(source.cells(opponent), cell as usize))),
            None => Slot::BOTTOM,
        },
        ReadFrom::CellAtArgument { first, count } => cell_at(source.cells(target), first, count, argument),
        ReadFrom::Source { unit, answers_as } => {
            if argument.is_bottom() {
                return Slot::BOTTOM;
            }
            let stored = source.read(target, &entry.trigger, argument);
            Slot::from_value(unit.convert(stored, source.scale(evaluator), answers_as))
        }
        ReadFrom::Text(text) => Slot::boolean(source.text_matches(target, &entry.trigger, &texts[text as usize])),
    }
}

#[inline(always)]
fn cell_at(cells: &[i32], first: u16, count: u8, index: Value) -> Slot {
    if index.is_bottom() {
        return Slot::BOTTOM;
    }
    let index = index.to_int();
    if (0..count as i32).contains(&index) {
        Slot::int(cell_value(cells, first as usize + index as usize))
    } else {
        Slot::BOTTOM
    }
}

#[inline(always)]
fn find_target<S: TriggerSource>(
    source: &S,
    from: PlayerIndex,
    redirection: Redirection,
    argument: Option<Slot>,
) -> Option<PlayerIndex> {
    match argument {
        Some(slot) if slot.kind == KIND_BOTTOM => None,
        Some(slot) => source.redirect(from, redirection, Some(slot.to_value().to_int())),
        None => source.redirect(from, redirection, None),
    }
}

impl Machine {
    pub fn new() -> Self {
        Self {
            stack: [Slot::int(0); STACK_SIZE],
            evaluators: [0; MAXIMUM_REDIRECTION_DEPTH],
        }
    }

    /// Walks on through a state's controllers, and answers the number of the next one that
    /// fires, or none at the end of the state. Running that controller is up to the caller,
    /// which may change anything, then calls this again to go on from where it left off.
    pub fn next_firing<S: TriggerSource>(
        &mut self,
        program: &TriggerProgram,
        cursor: &mut ProgramCursor,
        player: PlayerIndex,
        source: &mut S,
    ) -> Option<u32> {
        let steps: &[Step] = &program.steps;
        let mut at = cursor.step;
        loop {
            // A plain test changes nothing, so its cells can be held for as long as these last.
            let cells = source.cells(player);
            let step = loop {
                let step = steps[at];
                if step.cell >= FIRST_SPECIAL_STEP {
                    break step;
                }
                let passes = in_range(cell_value(cells, step.cell as usize), step.low, step.span);
                at += if passes { 1 } else { step.jump as usize };
            };
            match step.cell {
                READ_STEP => {
                    let test = &program.read_tests[step.low as usize];
                    let passes = run_read_test(test, &program.texts, source, player);
                    at += if passes { 1 } else { step.jump as usize };
                }
                BYTECODE_STEP | BYTECODE_FALSE_STEP => {
                    let is_true = self.run(program, step.low as usize, player, source).is_true();
                    at += if is_true == (step.cell == BYTECODE_STEP) {
                        1
                    } else {
                        step.jump as usize
                    };
                }
                FIRE_STEP => {
                    cursor.step = at + step.jump as usize;
                    return Some(step.low as u32);
                }
                JUMP_STEP => at += step.jump as usize,
                // Its `span` names the clock it is held by.
                PERSISTENCE_STEP => {
                    let held_until = cell::persistence_tick(cell_value(cells, step.low as usize));
                    at += if cell_value(cells, step.span as usize) >= held_until {
                        1
                    } else {
                        step.jump as usize
                    };
                }
                END_STEP => {
                    cursor.step = at;
                    return None;
                }
                _ => unreachable!("a step kind the builder doesn't make"),
            }
        }
    }

    /// The value of an expression.
    pub fn evaluate<S: TriggerSource>(
        &mut self,
        program: &TriggerProgram,
        expression: ExpressionId,
        player: PlayerIndex,
        source: &mut S,
    ) -> Value {
        self.run(program, expression.first_instruction as usize, player, source)
            .to_value()
    }

    /// Runs bytecode from `start`. The top of the stack stays in a local, so most
    /// instructions touch no memory for it, which on a phone's browser also saves a bounds
    /// check per value.
    fn run<S: TriggerSource>(
        &mut self,
        program: &TriggerProgram,
        start: usize,
        player: PlayerIndex,
        source: &mut S,
    ) -> Slot {
        let instructions: &[Instruction] = &program.instructions;
        let reads: &[ReadEntry] = &program.reads;
        let texts: &[String] = &program.texts;
        let stack = &mut self.stack;
        let mut pc = start;
        let mut height = 0usize;
        let mut top = Slot::int(0);
        let mut evaluator = player;
        let mut redirections = 0usize;

        macro_rules! push_top {
            () => {{
                stack[height & STACK_MASK] = top;
                height += 1;
            }};
        }
        macro_rules! pop {
            () => {{
                height -= 1;
                stack[height & STACK_MASK]
            }};
        }
        macro_rules! ints {
            ($left:ident, $right:ident, $result:expr) => {{
                let $left = pop!().as_int();
                let $right = top.as_int();
                top = $result;
            }};
        }
        macro_rules! floats {
            ($left:ident, $right:ident, $result:expr) => {{
                let $left = pop!().as_float();
                let $right = top.as_float();
                top = $result;
            }};
        }

        loop {
            let instruction = instructions[pc];
            pc += 1;
            match instruction {
                Instruction::PushInt(value) => {
                    push_top!();
                    top = Slot::int(value);
                }
                Instruction::PushFloatBits(bits) => {
                    push_top!();
                    top = Slot { kind: KIND_FLOAT, bits };
                }
                Instruction::PushCell(cell) => {
                    push_top!();
                    top = Slot::int(cell_value(source.cells(evaluator), cell as usize));
                }
                Instruction::PushCellInRange { cell, low, span } => {
                    push_top!();
                    top = Slot::boolean(in_range(cell_value(source.cells(evaluator), cell as usize), low, span));
                }
                Instruction::PushCommandInRange { index, low, span } => {
                    push_top!();
                    top = Slot::boolean(in_range(command_time(source, player, evaluator, index), low, span));
                }
                Instruction::TopInRange { low, span } => top = Slot::boolean(in_range(top.as_int(), low, span)),
                Instruction::SetTopInt(value) => top = Slot::int(value),
                Instruction::AddImmediate(number) => top = Slot::int(top.as_int().wrapping_add(number)),
                Instruction::MultiplyImmediate(number) => top = Slot::int(top.as_int().wrapping_mul(number)),

                Instruction::IntAdd => ints!(left, right, Slot::int(left.wrapping_add(right))),
                Instruction::IntSubtract => ints!(left, right, Slot::int(left.wrapping_sub(right))),
                Instruction::IntMultiply => ints!(left, right, Slot::int(left.wrapping_mul(right))),
                Instruction::IntDivide => ints!(
                    left,
                    right,
                    if right == 0 {
                        Slot::BOTTOM
                    } else {
                        Slot::int(left.wrapping_div(right))
                    }
                ),
                Instruction::IntModulo => ints!(
                    left,
                    right,
                    if right == 0 {
                        Slot::BOTTOM
                    } else {
                        Slot::int(left.wrapping_rem(right))
                    }
                ),
                Instruction::BitAnd => ints!(left, right, Slot::int(left & right)),
                Instruction::BitOr => ints!(left, right, Slot::int(left | right)),
                Instruction::BitXor => ints!(left, right, Slot::int(left ^ right)),
                Instruction::FloatAdd => floats!(left, right, Slot::float_result(left + right)),
                Instruction::FloatSubtract => floats!(left, right, Slot::float_result(left - right)),
                Instruction::FloatMultiply => floats!(left, right, Slot::float_result(left * right)),
                Instruction::IntGreater => ints!(left, right, Slot::boolean(left > right)),
                Instruction::IntGreaterOrEqual => ints!(left, right, Slot::boolean(left >= right)),
                Instruction::IntLess => ints!(left, right, Slot::boolean(left < right)),
                Instruction::IntLessOrEqual => ints!(left, right, Slot::boolean(left <= right)),
                Instruction::IntEqual => ints!(left, right, Slot::boolean(left == right)),
                Instruction::IntNotEqual => ints!(left, right, Slot::boolean(left != right)),
                Instruction::FloatGreater => floats!(left, right, Slot::boolean(left > right)),
                Instruction::FloatGreaterOrEqual => floats!(left, right, Slot::boolean(left >= right)),
                Instruction::FloatLess => floats!(left, right, Slot::boolean(left < right)),
                Instruction::FloatLessOrEqual => floats!(left, right, Slot::boolean(left <= right)),
                Instruction::FloatEqual => floats!(left, right, Slot::boolean(left == right)),
                Instruction::FloatNotEqual => floats!(left, right, Slot::boolean(left != right)),
                Instruction::IntToFloat => top = Slot::float(top.as_int() as f32),

                // As `Value::logical_not` says: bottom stays bottom.
                Instruction::Not => {
                    if top.kind != KIND_BOTTOM {
                        top = Slot::boolean(!top.is_true());
                    }
                }
                Instruction::Truthy => top = Slot::boolean(top.is_true()),
                Instruction::FalseSkip(end) => {
                    if top.is_true() {
                        top = pop!();
                    } else {
                        top = Slot::boolean(false);
                        pc = end as usize;
                    }
                }
                Instruction::TrueSkip(end) => {
                    if top.is_true() {
                        top = Slot::boolean(true);
                        pc = end as usize;
                    } else {
                        top = pop!();
                    }
                }
                Instruction::LogicalXor => {
                    let left = pop!();
                    top = Slot::boolean(left.is_true() != top.is_true());
                }

                Instruction::AnyBinary(operator) => {
                    let left = pop!().to_value();
                    top = Slot::from_value(operator.apply(left, top.to_value()));
                }
                Instruction::AnyUnary(operator) => top = Slot::from_value(operator.apply(top.to_value())),
                Instruction::Interval {
                    low_open,
                    high_open,
                    negated,
                } => {
                    let high = top.to_value();
                    let low = pop!().to_value();
                    let value = pop!().to_value();
                    let inside = value.in_interval(low, high, low_open, high_open);
                    top = Slot::from_value(if negated && !inside.is_bottom() {
                        inside.logical_not()
                    } else {
                        inside
                    });
                }
                Instruction::Math {
                    function,
                    argument_count,
                } => {
                    let mut arguments = [Value::Int(0); 2];
                    let count = argument_count as usize;
                    arguments[count - 1] = top.to_value();
                    if count == 2 {
                        arguments[0] = pop!().to_value();
                    }
                    top = Slot::from_value(function.apply(&arguments[..count]));
                }

                Instruction::Read { read, takes_argument } => {
                    let argument = if takes_argument {
                        top.to_value()
                    } else {
                        push_top!();
                        Value::Int(0)
                    };
                    top = read_entry(
                        &reads[read as usize],
                        texts,
                        source,
                        player,
                        evaluator,
                        evaluator,
                        argument,
                    );
                }
                Instruction::RedirectedRead {
                    read,
                    takes_argument,
                    redirection,
                    has_argument,
                } => {
                    let mut argument = Value::Int(0);
                    if takes_argument {
                        argument = top.to_value();
                        top = pop!();
                    }
                    let target = if has_argument {
                        let chosen = top;
                        top = pop!();
                        find_target(source, evaluator, redirection, Some(chosen))
                    } else {
                        find_target(source, evaluator, redirection, None)
                    };
                    push_top!();
                    top = match target {
                        Some(target) => read_entry(
                            &reads[read as usize],
                            texts,
                            source,
                            player,
                            evaluator,
                            target,
                            argument,
                        ),
                        None => Slot::BOTTOM,
                    };
                }

                Instruction::IfElse => {
                    let when_false = top;
                    let when_true = pop!();
                    let condition = pop!();
                    top = if condition.is_true() { when_true } else { when_false };
                }
                Instruction::ConditionalJump { otherwise, end } => {
                    if top.kind == KIND_BOTTOM {
                        pc = end as usize;
                    } else {
                        let holds = top.is_true();
                        top = pop!();
                        if !holds {
                            pc = otherwise as usize;
                        }
                    }
                }
                Instruction::Jump(to) => pc = to as usize,
                Instruction::Assign(kind) => {
                    let value = top.to_value();
                    let index = pop!().to_value();
                    top = Slot::from_value(assign(source, evaluator, kind, index, value));
                }

                Instruction::EnterRedirection {
                    redirection,
                    has_argument,
                    end,
                } => {
                    let target = if has_argument {
                        let chosen = top;
                        top = pop!();
                        find_target(source, evaluator, redirection, Some(chosen))
                    } else {
                        find_target(source, evaluator, redirection, None)
                    };
                    match target {
                        Some(target) => {
                            self.evaluators[redirections & REDIRECTION_MASK] = evaluator;
                            redirections += 1;
                            evaluator = target;
                        }
                        None => {
                            push_top!();
                            top = Slot::BOTTOM;
                            pc = end as usize;
                        }
                    }
                }
                Instruction::LeaveRedirection => {
                    redirections -= 1;
                    evaluator = self.evaluators[redirections & REDIRECTION_MASK];
                }
                Instruction::RedirectionExists {
                    redirection,
                    has_argument,
                } => {
                    let target = if has_argument {
                        let chosen = top;
                        top = pop!();
                        find_target(source, evaluator, redirection, Some(chosen))
                    } else {
                        find_target(source, evaluator, redirection, None)
                    };
                    push_top!();
                    top = Slot::boolean(target.is_some());
                }
                Instruction::BottomUnless => {
                    let exists = pop!();
                    if !exists.is_true() {
                        top = Slot::BOTTOM;
                    }
                }

                Instruction::Return => return top,
            }
        }
    }
}

#[inline]
fn run_read_test<S: TriggerSource>(test: &ReadTest, texts: &[String], source: &mut S, player: PlayerIndex) -> bool {
    let argument = test.argument.map_or(Value::Int(0), Value::Int);
    let target = match test.redirection {
        Some(redirection) => match source.redirect(player, redirection, None) {
            Some(target) => target,
            // With no one to read, the read is bottom, which the comparison counts as 0, as
            // Ikemen-GO's does, and so does a read taken as true or false. The program builder
            // makes no read test of a form where bottom would give anything else.
            None => return in_range(0, test.low, test.span),
        },
        None => player,
    };
    let answer = read_entry(&test.entry, texts, source, player, player, target, argument);
    in_range(answer.as_int(), test.low, test.span)
}

/// `var(index) := value`. The expression has the value written, an `fvar`'s as a float and a
/// `var`'s cut down to an int, as the docs say. The docs don't say what bottom writes: 0, as in
/// Ikemen-GO.
///
/// Follows Ikemen-GO for a negative index: nothing is written, and the expression is bottom. Our
/// own rule for a bottom index, which Ikemen-GO reads as 0: the same as a negative one. Our own
/// rule for an index past the last variable: nothing is written, as there is no such variable,
/// and the expression still has the value, as it has in Ikemen-GO, whose variables have no last
/// one and where it is written.
#[inline]
fn assign<S: TriggerSource>(
    source: &mut S,
    player: PlayerIndex,
    kind: VariableKind,
    index: Value,
    value: Value,
) -> Value {
    let at = index.to_int();
    if index.is_bottom() || at < 0 {
        return Value::Bottom;
    }
    match kind {
        VariableKind::Int => {
            let written = match value {
                Value::Int(value) => value,
                Value::Float(value) => truncate(value),
                Value::Bottom => 0,
            };
            if at < cell::VARIABLE_COUNT as i32 {
                source.set_variable(player, at as usize, written);
            }
            Value::Int(written)
        }
        VariableKind::Float => {
            let written = value.to_float();
            if at < FLOAT_VARIABLE_COUNT as i32 {
                source.set_float_variable(player, at as usize, written);
            }
            Value::Float(written)
        }
    }
}

/// `FVar(0)` to `FVar(39)`.
pub const FLOAT_VARIABLE_COUNT: usize = 40;
