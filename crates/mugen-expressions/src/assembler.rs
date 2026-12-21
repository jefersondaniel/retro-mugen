//! [`Assembler`]: from a [`Node`] to [`Instruction`]s, and the table of what they read.

use crate::cell;
use crate::instruction::Instruction;
use crate::node_analysis::StaticType;
use crate::{BinaryOperator, IntegerRange, Node, Redirection, Trigger, UnaryOperator, Unit, ValueType};

/// Where a read gets its answer.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) enum ReadFrom {
    /// A cell of whoever is read.
    Cell(u16),
    /// A cell against what the trigger was written with: `StateType = S`.
    CellInRange { cell: u16, range: IntegerRange },
    /// A cell of whoever is read's opponent, its `P2`.
    OpponentCell(u16),
    /// A cell of whoever is read's opponent against what the trigger was written with:
    /// `P2StateType = L`.
    OpponentCellInRange { cell: u16, range: IntegerRange },
    /// `Var(n)` with `n` from an expression.
    CellAtArgument { first: u16, count: u8 },
    /// The fight, with [`Unit::convert`] applied to what it says.
    Source { unit: Unit, answers_as: ValueType },
    /// The fight, asked whether the trigger holds for the text it was written with, which the
    /// program keeps by this number: `Name = "Kung Fu Man"`.
    Text(u16),
}

/// A trigger as the machine reads it: how, decided once.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct ReadEntry {
    pub trigger: Trigger,
    pub from: ReadFrom,
}

impl ReadEntry {
    pub fn new(trigger: Trigger) -> Self {
        let from = if let Some(cell) = trigger.cell() {
            ReadFrom::Cell(cell as u16)
        } else if let Some(test) = trigger.cell_test() {
            ReadFrom::CellInRange {
                cell: test.cell as u16,
                range: test.range,
            }
        } else if let Some(cell) = trigger.opponent_cell() {
            ReadFrom::OpponentCell(cell as u16)
        } else if let Some(test) = trigger.opponent_cell_test() {
            ReadFrom::OpponentCellInRange {
                cell: test.cell as u16,
                range: test.range,
            }
        } else {
            match trigger {
                Trigger::Variable => ReadFrom::CellAtArgument {
                    first: cell::FIRST_VARIABLE as u16,
                    count: cell::VARIABLE_COUNT as u8,
                },
                Trigger::SystemVariable => ReadFrom::CellAtArgument {
                    first: cell::FIRST_SYSTEM_VARIABLE as u16,
                    count: cell::SYSTEM_VARIABLE_COUNT as u8,
                },
                Trigger::Name { text, .. } | Trigger::StageVariable { text, .. } => ReadFrom::Text(text),
                _ => ReadFrom::Source {
                    unit: trigger.unit(),
                    answers_as: trigger.value_type(),
                },
            }
        };
        Self { trigger, from }
    }
}

/// Writes bytecode. Expressions of a character share one list of instructions in the order
/// they load, so those of one state sit next to each other in memory.
#[derive(Default, Debug)]
pub(crate) struct Assembler {
    pub instructions: Vec<Instruction>,
    pub reads: Vec<ReadEntry>,
}

impl Assembler {
    fn read_index(&mut self, trigger: Trigger) -> u16 {
        let found = self.reads.iter().position(|entry| entry.trigger == trigger);
        let index = found.unwrap_or_else(|| {
            self.reads.push(ReadEntry::new(trigger));
            self.reads.len() - 1
        });
        index as u16
    }

    /// Bytecode that leaves `node`'s value, ending in a return. Answers where it starts.
    pub fn assemble(&mut self, node: &Node) -> u32 {
        let start = self.instructions.len() as u32;
        self.emit(node);
        self.instructions.push(Instruction::Return);
        start
    }

    fn emit(&mut self, node: &Node) {
        if let Some(cell) = node.cell() {
            self.instructions.push(Instruction::PushCell(cell as u16));
            return;
        }
        if let Some(test) = node.cell_test() {
            let instruction = if test.range.is_empty {
                Instruction::PushInt(0)
            } else if test.cell >= cell::FIRST_COMMAND {
                // Past the variables, an expression reads only commands: persistence cells are
                // read by the steps that hold controllers back.
                Instruction::PushCommandInRange {
                    index: (test.cell - cell::FIRST_COMMAND) as u16,
                    low: test.range.low,
                    span: test.range.span,
                }
            } else {
                Instruction::PushCellInRange {
                    cell: test.cell as u16,
                    low: test.range.low,
                    span: test.range.span,
                }
            };
            self.instructions.push(instruction);
            return;
        }
        match node {
            Node::Int(value) => self.instructions.push(Instruction::PushInt(*value)),
            Node::Float(value) => self.instructions.push(Instruction::PushFloatBits(value.to_bits())),
            Node::Unary { operator, operand } => {
                self.emit(operand);
                self.instructions.push(match operator {
                    UnaryOperator::LogicalNot => Instruction::Not,
                    other => Instruction::AnyUnary(*other),
                });
            }
            Node::Binary { operator, left, right } => self.binary(*operator, left, right),
            Node::Interval {
                value,
                low,
                high,
                low_open,
                high_open,
                negated,
            } => {
                let numbers = match (&**low, &**high) {
                    (Node::Int(low), Node::Int(high)) => {
                        Some(IntegerRange::interval(*low, *high, *low_open, *high_open))
                    }
                    _ => None,
                };
                // Only what can't be bottom can skip the check that gives bottom for one.
                match numbers {
                    Some(range) if value.cell().is_some() => {
                        self.emit(value);
                        let range = if *negated { range.negated() } else { range };
                        self.top_in_range(range);
                    }
                    _ => {
                        self.emit(value);
                        self.emit(low);
                        self.emit(high);
                        self.instructions.push(Instruction::Interval {
                            low_open: *low_open,
                            high_open: *high_open,
                            negated: *negated,
                        });
                    }
                }
            }
            Node::Assign { kind, index, value } => {
                self.emit(index);
                self.emit(value);
                self.instructions.push(Instruction::Assign(*kind));
            }
            Node::Read { trigger, arguments } => {
                if let Some(argument) = arguments.first() {
                    self.emit(argument);
                }
                let read = self.read_index(*trigger);
                self.instructions.push(Instruction::Read {
                    read,
                    takes_argument: !arguments.is_empty(),
                });
            }
            Node::Math { function, arguments } => {
                for argument in arguments {
                    self.emit(argument);
                }
                self.instructions.push(Instruction::Math {
                    function: *function,
                    argument_count: arguments.len() as u8,
                });
            }
            Node::IfElse {
                condition,
                when_true,
                when_false,
            } => {
                self.emit(condition);
                self.emit(when_true);
                self.emit(when_false);
                self.instructions.push(Instruction::IfElse);
            }
            Node::Cond {
                condition,
                when_true,
                when_false,
            } => self.cond(condition, when_true, when_false),
            Node::Redirected {
                redirection,
                argument,
                read,
            } => self.redirected(*redirection, argument.as_deref(), read),
        }
    }

    fn top_in_range(&mut self, range: IntegerRange) {
        self.instructions.push(if range.is_empty {
            Instruction::SetTopInt(0)
        } else {
            Instruction::TopInRange {
                low: range.low,
                span: range.span,
            }
        });
    }

    fn binary(&mut self, operator: BinaryOperator, left: &Node, right: &Node) {
        use BinaryOperator as Binary;
        let (left_type, right_type) = (left.static_type(), right.static_type());
        let both_ints = left_type == StaticType::Int && right_type == StaticType::Int;
        match operator {
            // The right side runs only when the left one doesn't settle it, and what it comes to
            // is made 1 or 0.
            Binary::LogicalAnd | Binary::LogicalOr => {
                self.emit(left);
                let skip = self.instructions.len();
                self.instructions.push(Instruction::Return);
                self.emit(right);
                self.instructions.push(Instruction::Truthy);
                let end = self.instructions.len() as u32;
                self.instructions[skip] = if operator == Binary::LogicalAnd {
                    Instruction::FalseSkip(end)
                } else {
                    Instruction::TrueSkip(end)
                };
            }
            Binary::LogicalXor => {
                self.emit(left);
                self.emit(right);
                self.instructions.push(Instruction::LogicalXor);
            }
            Binary::Power => self.any_binary(operator, left, right),
            Binary::Divide | Binary::Modulo | Binary::BitAnd | Binary::BitOr | Binary::BitXor if !both_ints => {
                self.any_binary(operator, left, right)
            }
            _ if left_type == StaticType::Either || right_type == StaticType::Either => {
                self.any_binary(operator, left, right)
            }
            _ => {
                self.emit(left);
                match (operator, right, both_ints) {
                    (Binary::Add, Node::Int(number), true) => {
                        self.instructions.push(Instruction::AddImmediate(*number));
                        return;
                    }
                    (Binary::Multiply, Node::Int(number), true) => {
                        self.instructions.push(Instruction::MultiplyImmediate(*number));
                        return;
                    }
                    _ => {}
                }
                if !both_ints && left_type == StaticType::Int {
                    self.instructions.push(Instruction::IntToFloat);
                }
                self.emit(right);
                if !both_ints && right_type == StaticType::Int {
                    self.instructions.push(Instruction::IntToFloat);
                }
                self.instructions.push(typed_binary(operator, both_ints));
            }
        }
    }

    fn any_binary(&mut self, operator: BinaryOperator, left: &Node, right: &Node) {
        self.emit(left);
        self.emit(right);
        self.instructions.push(Instruction::AnyBinary(operator));
    }

    fn cond(&mut self, condition: &Node, when_true: &Node, when_false: &Node) {
        self.emit(condition);
        let test = self.instructions.len();
        self.instructions.push(Instruction::Return);
        self.emit(when_true);
        let jump = self.instructions.len();
        self.instructions.push(Instruction::Return);
        let otherwise = self.instructions.len() as u32;
        self.emit(when_false);
        let end = self.instructions.len() as u32;
        self.instructions[test] = Instruction::ConditionalJump { otherwise, end };
        self.instructions[jump] = Instruction::Jump(end);
    }

    fn redirected(&mut self, redirection: Redirection, argument: Option<&Node>, read: &Node) {
        if let Some(argument) = argument {
            self.emit(argument);
        }
        let has_argument = argument.is_some();
        match read {
            Node::Cond {
                condition,
                when_true,
                when_false,
            } => {
                let enter = self.instructions.len();
                self.instructions.push(Instruction::Return);
                self.cond(condition, when_true, when_false);
                self.instructions.push(Instruction::LeaveRedirection);
                let end = self.instructions.len() as u32;
                self.instructions[enter] = Instruction::EnterRedirection {
                    redirection,
                    has_argument,
                    end,
                };
            }
            Node::Read { trigger, arguments } => {
                if let Some(argument) = arguments.first() {
                    self.emit(argument);
                }
                let index = self.read_index(*trigger);
                self.instructions.push(Instruction::RedirectedRead {
                    read: index,
                    takes_argument: !arguments.is_empty(),
                    redirection,
                    has_argument,
                });
            }
            other => {
                self.instructions.push(Instruction::RedirectionExists {
                    redirection,
                    has_argument,
                });
                self.emit(other);
                self.instructions.push(Instruction::BottomUnless);
            }
        }
    }
}

fn typed_binary(operator: BinaryOperator, both_ints: bool) -> Instruction {
    use BinaryOperator as Binary;
    use Instruction as I;
    match (operator, both_ints) {
        (Binary::Add, true) => I::IntAdd,
        (Binary::Subtract, true) => I::IntSubtract,
        (Binary::Multiply, true) => I::IntMultiply,
        (Binary::Divide, true) => I::IntDivide,
        (Binary::Modulo, _) => I::IntModulo,
        (Binary::BitAnd, _) => I::BitAnd,
        (Binary::BitOr, _) => I::BitOr,
        (Binary::BitXor, _) => I::BitXor,
        (Binary::Add, false) => I::FloatAdd,
        (Binary::Subtract, false) => I::FloatSubtract,
        (Binary::Multiply, false) => I::FloatMultiply,
        (Binary::Greater, true) => I::IntGreater,
        (Binary::GreaterOrEqual, true) => I::IntGreaterOrEqual,
        (Binary::Less, true) => I::IntLess,
        (Binary::LessOrEqual, true) => I::IntLessOrEqual,
        (Binary::Equal, true) => I::IntEqual,
        (Binary::NotEqual, true) => I::IntNotEqual,
        (Binary::Greater, false) => I::FloatGreater,
        (Binary::GreaterOrEqual, false) => I::FloatGreaterOrEqual,
        (Binary::Less, false) => I::FloatLess,
        (Binary::LessOrEqual, false) => I::FloatLessOrEqual,
        (Binary::Equal, false) => I::FloatEqual,
        (Binary::NotEqual, false) => I::FloatNotEqual,
        (other, _) => I::AnyBinary(other),
    }
}
