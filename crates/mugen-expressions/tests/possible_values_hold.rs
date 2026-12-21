//! What [`Node::possible_values`] says an expression can come to holds what the machine makes of
//! it, as an int, on every tick of a simulated fight.

mod support;

use mugen_expressions::{parse_expression, Machine, ProgramBuilder};
use support::simulated_fight::SimulatedFight;

const TICKS: usize = 600;

/// Ones it bounds, with what can fail, and ones from games' state files.
const BOUNDED: [&str; 21] = [
    "60 + (sysvar(1) > 5) + (sysvar(1) > 14)",
    "ifelse(teamside = 2, 207, 206)",
    "ifelse((time % 3) = 0, 10, 20) * 2",
    "cond(1 / 0, 10, 20)",
    "5 + cond(1 / 0, 10, 20)",
    "5 + cond(~1.0, 10, 20)",
    "cond(1.0 & 1, 10, 20) - cond(2.5 | 1, 1, 2)",
    "cond(1.0 ^ 1, 3, 4) + cond(time % 0, 5, 6)",
    "ifelse(1 / 0, 10, 20) + 1",
    "cond(time > 300, 1, 2) * 7",
    "cond(time % 7, 3, 4) * 10 - 2",
    "-ifelse(1 / (time % 2), 8, 9)",
    "(cond(var(0) / 0, 30, 40) + 1) / 2",
    "cond(vel x > 0, 30, 40) - 1",
    "(5 / 2) * 2",
    "(-7 / 2) + (time > 100)",
    "100 - (life < 300) * 2",
    "-(3 + (random < 500))",
    "8 + (time = [1, 5])",
    "10 + !ctrl",
    "300000 + ifelse(teamside = 1, 10, 20) + (var(9) > 3)",
];

#[test]
fn the_machine_comes_to_what_was_said_it_can() {
    let mut names = support::names();
    let mut builder = ProgramBuilder::new();
    let mut checked = Vec::new();
    for text in BOUNDED {
        let node = parse_expression(text, &mut names).unwrap();
        let values = node.possible_values().unwrap_or_else(|| panic!("{text} is bounded"));
        checked.push((text, values, builder.add_expression(&node).unwrap()));
    }
    let program = builder.build(&names);
    let mut fight = SimulatedFight::new(1, Vec::new(), 0);
    let mut machine = Machine::new();
    for _ in 0..TICKS {
        fight.begin_tick();
        for (text, values, expression) in &checked {
            let value = machine.evaluate(&program, *expression, 0, &mut fight).to_int();
            assert!(values.contains(value), "{text} came to {value}, outside {values:?}");
        }
    }
}
