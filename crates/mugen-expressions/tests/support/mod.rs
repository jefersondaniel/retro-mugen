//! What the tests share.
#![allow(dead_code)]

#[path = "../../examples/support/simulated_fight.rs"]
pub mod simulated_fight;
#[path = "../../examples/support/state_code.rs"]
pub mod state_code;
pub mod tree_evaluator;

use mugen_expressions::{parse_expression, Machine, Names, Node, ProgramBuilder, TriggerLine, Value};
use simulated_fight::SimulatedFight;

/// A fight with one command, `x`, active for no one, where nothing has happened yet.
pub fn fight() -> SimulatedFight {
    SimulatedFight::new(1, Vec::new(), 0)
}

pub fn names() -> Names {
    Names::new(["x".to_string()])
}

pub fn parse(text: &str) -> Node {
    parse_into(text, &mut names())
}

/// `text` parsed with `names`, which keeps the texts it compares with for the program.
pub fn parse_into(text: &str, names: &mut Names) -> Node {
    parse_expression(text, names).unwrap_or_else(|error| panic!("{text}: {error}"))
}

/// Same value, bit for bit.
pub fn same(left: Value, right: Value) -> bool {
    match (left, right) {
        (Value::Float(left), Value::Float(right)) => left.to_bits() == right.to_bits(),
        (left, right) => left == right,
    }
}

/// What an expression gives through bytecode, which is how parameters run.
pub fn by_bytecode(text: &str, fight: &mut SimulatedFight) -> Value {
    let mut names = names();
    let node = parse_into(text, &mut names);
    let mut builder = ProgramBuilder::new();
    let expression = builder.add_expression(&node).unwrap();
    let program = builder.build(&names);
    Machine::new().evaluate(&program, expression, 0, fight)
}

/// Whether a controller with this expression as its only line fires, which is how triggers run.
pub fn by_steps(text: &str, fight: &mut SimulatedFight) -> bool {
    let mut names = names();
    let node = parse_into(text, &mut names);
    let mut builder = ProgramBuilder::new();
    let state = builder.begin_state();
    builder.add_controller(7, &[TriggerLine { group: 1, node }]).unwrap();
    builder.end_state().unwrap();
    let program = builder.build(&names);
    let mut cursor = state.start();
    Machine::new().next_firing(&program, &mut cursor, 0, fight).is_some()
}
