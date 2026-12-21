//! Evaluates a [`Node`] by walking it, in the plainest way there is. Tests hold the fast
//! paths to its answers.

use mugen_expressions::cell::FIRST_SYSTEM_VARIABLE;
use mugen_expressions::{
    cell, truncate, BinaryOperator, Node, PlayerIndex, Trigger, TriggerSource, Value, VariableKind,
    FLOAT_VARIABLE_COUNT,
};

/// `node`'s value for `evaluator`, with `texts` the texts it compares with, as its
/// [`Names`](mugen_expressions::Names) keeps them.
pub fn evaluate<S: TriggerSource>(node: &Node, texts: &[String], source: &mut S, evaluator: PlayerIndex) -> Value {
    evaluate_node(node, texts, source, evaluator, evaluator)
}

/// `node`'s value for `evaluator`, in the code of `home`: what a redirection leads to is read
/// with `home` still the one whose code runs.
fn evaluate_node<S: TriggerSource>(
    node: &Node,
    texts: &[String],
    source: &mut S,
    home: PlayerIndex,
    evaluator: PlayerIndex,
) -> Value {
    match node {
        Node::Int(value) => Value::Int(*value),
        Node::Float(value) => Value::Float(*value),
        Node::Unary { operator, operand } => {
            let value = evaluate_node(operand, texts, source, home, evaluator);
            operator.apply(value)
        }
        // The right side only when the left one doesn't settle it: false for `&&`, true for `||`.
        Node::Binary {
            operator: operator @ (BinaryOperator::LogicalAnd | BinaryOperator::LogicalOr),
            left,
            right,
        } => {
            let settles_on = *operator == BinaryOperator::LogicalOr;
            if evaluate_node(left, texts, source, home, evaluator).is_true() == settles_on {
                Value::from_bool(settles_on)
            } else {
                Value::from_bool(evaluate_node(right, texts, source, home, evaluator).is_true())
            }
        }
        Node::Binary { operator, left, right } => {
            let left = evaluate_node(left, texts, source, home, evaluator);
            let right = evaluate_node(right, texts, source, home, evaluator);
            operator.apply(left, right)
        }
        Node::Interval {
            value,
            low,
            high,
            low_open,
            high_open,
            negated,
        } => {
            let value = evaluate_node(value, texts, source, home, evaluator);
            let low = evaluate_node(low, texts, source, home, evaluator);
            let high = evaluate_node(high, texts, source, home, evaluator);
            let inside = value.in_interval(low, high, *low_open, *high_open);
            if *negated && !inside.is_bottom() {
                inside.logical_not()
            } else {
                inside
            }
        }
        Node::Assign { kind, index, value } => {
            let index = evaluate_node(index, texts, source, home, evaluator);
            let value = evaluate_node(value, texts, source, home, evaluator);
            assign(source, evaluator, *kind, index, value)
        }
        Node::Read { trigger, arguments } => {
            let argument = arguments.first().map_or(Value::Int(0), |node| {
                evaluate_node(node, texts, source, home, evaluator)
            });
            read(texts, source, home, evaluator, evaluator, *trigger, argument)
        }
        Node::Math { function, arguments } => {
            let values: Vec<Value> = arguments
                .iter()
                .map(|node| evaluate_node(node, texts, source, home, evaluator))
                .collect();
            function.apply(&values)
        }
        Node::IfElse {
            condition,
            when_true,
            when_false,
        } => {
            let condition = evaluate_node(condition, texts, source, home, evaluator);
            let when_true = evaluate_node(when_true, texts, source, home, evaluator);
            let when_false = evaluate_node(when_false, texts, source, home, evaluator);
            if condition.is_true() {
                when_true
            } else {
                when_false
            }
        }
        Node::Cond {
            condition,
            when_true,
            when_false,
        } => cond(condition, when_true, when_false, texts, source, home, evaluator),
        Node::Redirected {
            redirection,
            argument,
            read: inner,
        } => {
            let chosen = argument
                .as_ref()
                .map(|node| evaluate_node(node, texts, source, home, evaluator));
            let target = match chosen {
                Some(Value::Bottom) => None,
                other => source.redirect(evaluator, *redirection, other.map(Value::to_int)),
            };
            match &**inner {
                Node::Cond {
                    condition,
                    when_true,
                    when_false,
                } => match target {
                    Some(target) => cond(condition, when_true, when_false, texts, source, home, target),
                    None => Value::Bottom,
                },
                Node::Read { trigger, arguments } => {
                    let argument = arguments.first().map_or(Value::Int(0), |node| {
                        evaluate_node(node, texts, source, home, evaluator)
                    });
                    match target {
                        Some(target) => read(texts, source, home, evaluator, target, *trigger, argument),
                        None => Value::Bottom,
                    }
                }
                other => {
                    let value = evaluate_node(other, texts, source, home, evaluator);
                    if target.is_some() {
                        value
                    } else {
                        Value::Bottom
                    }
                }
            }
        }
    }
}

fn cond<S: TriggerSource>(
    condition: &Node,
    when_true: &Node,
    when_false: &Node,
    texts: &[String],
    source: &mut S,
    home: PlayerIndex,
    evaluator: PlayerIndex,
) -> Value {
    match evaluate_node(condition, texts, source, home, evaluator) {
        Value::Bottom => Value::Bottom,
        value if value.is_true() => evaluate_node(when_true, texts, source, home, evaluator),
        _ => evaluate_node(when_false, texts, source, home, evaluator),
    }
}

fn cell_of<S: TriggerSource>(source: &S, target: PlayerIndex, cell: usize) -> i32 {
    source.cells(target).get(cell).copied().unwrap_or(0)
}

fn read<S: TriggerSource>(
    texts: &[String],
    source: &mut S,
    home: PlayerIndex,
    evaluator: PlayerIndex,
    target: PlayerIndex,
    trigger: Trigger,
    argument: Value,
) -> Value {
    let test = |value: i32, expected: i32, negated: bool| Value::from_bool((value == expected) != negated);
    let in_cells = |source: &S, first: usize, count: usize, index: Value| {
        if index.is_bottom() {
            return Value::Bottom;
        }
        let index = index.to_int();
        if (0..count as i32).contains(&index) {
            Value::Int(cell_of(source, target, first + index as usize))
        } else {
            Value::Bottom
        }
    };
    match trigger {
        Trigger::StateType { value, negated } => test(
            cell_of(source, target, cell::STATE_TYPE),
            cell::state_type_number(value),
            negated,
        ),
        Trigger::MoveType { value, negated } => test(
            cell_of(source, target, cell::MOVE_TYPE),
            cell::move_type_number(value),
            negated,
        ),
        Trigger::OpponentLife
        | Trigger::OpponentStateNumber
        | Trigger::OpponentStateType { .. }
        | Trigger::OpponentMoveType { .. } => {
            let Some(opponent) = source.opponent(target) else {
                return Value::Bottom;
            };
            match trigger {
                Trigger::OpponentLife => Value::Int(cell_of(source, opponent, cell::LIFE)),
                Trigger::OpponentStateNumber => Value::Int(cell_of(source, opponent, cell::STATE_NUMBER)),
                Trigger::OpponentStateType { value, negated } => test(
                    cell_of(source, opponent, cell::STATE_TYPE),
                    cell::state_type_number(value),
                    negated,
                ),
                Trigger::OpponentMoveType { value, negated } => test(
                    cell_of(source, opponent, cell::MOVE_TYPE),
                    cell::move_type_number(value),
                    negated,
                ),
                _ => unreachable!("an opponent's cell"),
            }
        }
        Trigger::Command { index, negated } => {
            // A command of anyone but the one whose code runs is read by that code's list.
            let time = if target == home {
                cell_of(source, target, cell::FIRST_COMMAND + index as usize)
            } else {
                source.redirected_command(home, target, index)
            };
            Value::from_bool((time > 0) != negated)
        }
        Trigger::Variable => in_cells(source, cell::FIRST_VARIABLE, cell::VARIABLE_COUNT, argument),
        Trigger::SystemVariable => in_cells(source, FIRST_SYSTEM_VARIABLE, cell::SYSTEM_VARIABLE_COUNT, argument),
        Trigger::Name { text, .. } | Trigger::StageVariable { text, .. } => {
            Value::from_bool(source.text_matches(target, &trigger, &texts[text as usize]))
        }
        other => match other.cell() {
            Some(cell) => Value::Int(cell_of(source, target, cell)),
            None => {
                if argument.is_bottom() {
                    return Value::Bottom;
                }
                let stored = source.read(target, &other, argument);
                other
                    .unit()
                    .convert(stored, source.scale(evaluator), other.value_type())
            }
        },
    }
}

fn assign<S: TriggerSource>(
    source: &mut S,
    player: PlayerIndex,
    kind: VariableKind,
    index: Value,
    value: Value,
) -> Value {
    let at = index.to_int();
    // A bottom or negative index writes nothing and gives bottom; one past the last variable
    // writes nothing and gives the value.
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
