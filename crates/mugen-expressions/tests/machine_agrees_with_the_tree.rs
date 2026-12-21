//! The fast paths give what the plainest evaluator gives, on what characters really write, over
//! a made-up fight. Reads every character when `RETRO_MUGEN_CONTENT` names a game.

mod support;

use std::path::{Path, PathBuf};

use mugen_expressions::{parse_expression, Machine, Names, Node};
use support::simulated_fight::SimulatedFight;
use support::state_code::{CompiledCode, StateCode};
use support::tree_evaluator;

const TICKS: usize = 300;
const OPPONENT_AI_LEVEL: i32 = 8;

/// What the expressions of `code` do over some ticks when walked in the plainest way.
fn walk_by_tree(code: &StateCode, compiled: &CompiledCode) -> Vec<u32> {
    let mut names = Names::new(code.commands.iter().cloned());
    let parsed: Vec<Vec<Vec<(u16, Node)>>> = code
        .states
        .iter()
        .map(|state| {
            state
                .controllers
                .iter()
                .map(|controller| {
                    controller
                        .iter()
                        .map(|(group, text)| (*group, parse_expression(text, &mut names).unwrap_or(Node::Int(0))))
                        .collect()
                })
                .collect()
        })
        .collect();
    let mut first_numbers = Vec::new();
    let mut number = 0u32;
    for state in &parsed {
        first_numbers.push(number);
        number += state.len() as u32;
    }
    let mut fight = SimulatedFight::new(compiled.command_count, compiled.state_cycle(), OPPONENT_AI_LEVEL);
    let special: Vec<usize> = [-3, -2, -1]
        .iter()
        .filter_map(|number| compiled.state_index(*number))
        .collect();
    let mut fired = Vec::new();
    for _ in 0..TICKS {
        fight.begin_tick();
        for player in 0..2 {
            let current = fight.players[player].current_state;
            for state in special.iter().copied().chain([current]) {
                for (place, controller) in parsed[state].iter().enumerate() {
                    if fires(controller, names.texts(), &mut fight, player) {
                        fired.push(first_numbers[state] + place as u32);
                    }
                }
            }
        }
        fired.push(fight.mix_results_into(0));
    }
    fired
}

fn fires(lines: &[(u16, Node)], texts: &[String], fight: &mut SimulatedFight, player: usize) -> bool {
    for (_, node) in lines.iter().filter(|line| line.0 == 0) {
        if !tree_evaluator::evaluate(node, texts, fight, player).is_true() {
            return false;
        }
    }
    let mut group = 1;
    while lines.iter().any(|line| line.0 == group) {
        let mut holds = true;
        for (_, node) in lines.iter().filter(|line| line.0 == group) {
            if !tree_evaluator::evaluate(node, texts, fight, player).is_true() {
                holds = false;
                break;
            }
        }
        if holds {
            return true;
        }
        group += 1;
    }
    false
}

fn walk_by_machine(compiled: &CompiledCode) -> Vec<u32> {
    let mut fight = SimulatedFight::new(compiled.command_count, compiled.state_cycle(), OPPONENT_AI_LEVEL);
    let special: Vec<usize> = [-3, -2, -1]
        .iter()
        .filter_map(|number| compiled.state_index(*number))
        .collect();
    let mut machine = Machine::new();
    let mut fired = Vec::new();
    for _ in 0..TICKS {
        fight.begin_tick();
        for player in 0..2 {
            let current = fight.players[player].current_state;
            for state in special.iter().copied().chain([current]) {
                let mut cursor = compiled.states[state].1.start();
                while let Some(number) = machine.next_firing(&compiled.program, &mut cursor, player, &mut fight) {
                    fired.push(number);
                }
            }
        }
        fired.push(fight.mix_results_into(0));
    }
    fired
}

fn check(name: &str, code: &StateCode) {
    let compiled = code.compile();
    assert_eq!(compiled.failures, 0, "{name} doesn't all load");
    let by_tree = walk_by_tree(code, &compiled);
    let by_machine = walk_by_machine(&compiled);
    assert_eq!(by_tree.len(), by_machine.len(), "{name}");
    if let Some(place) = by_tree.iter().zip(&by_machine).position(|(left, right)| left != right) {
        panic!(
            "{name} first differs at {place}: {} and {}",
            by_tree[place], by_machine[place]
        );
    }
}

#[test]
fn on_expressions_written_to_be_awkward() {
    let lines = [
        "1",
        "0",
        "time",
        "!time",
        "!(!time)",
        "time !",
        "(ctrl!)",
        "-time ! ! && ctrl",
        "time || ctrl",
        "time && ctrl",
        "!(time && ctrl)",
        "!(time || ctrl)",
        "(time || ctrl) && (stateno = 20 || stateno != 3)",
        "1 || time",
        "0 || time",
        "1 && time",
        "0 && time",
        "time = (1,2)",
        "time != (1,2)",
        "!(time = (1,2))",
        "time = [5,5)",
        "numhelper(3) = (1,2)",
        "numhelper(3)",
        "!numhelper(3)",
        "numhelper(3) > 0",
        "numhelper(3) = [0,1]",
        "numhelper(3) != [0,1]",
        "enemy,life > 0",
        "enemy,statetype = S",
        "enemy,statetype != S",
        "!(enemy,statetype = S)",
        "enemy,time",
        "partner,life > 0",
        "partner,life < 0",
        "partner,time = 0",
        "partner,statetype != S",
        "!(partner,statetype != S)",
        "partner,time = [0,1]",
        "partner,time != [0,1]",
        "enemy,animelemtime(99) = [0,1]",
        "animelemtime(99) = [0,1]",
        "animelemtime(99) != [0,1]",
        "animelemtime(99) = 0",
        "animelemtime(99)",
        "helper(99),time < 5",
        "helper(99),statetype = A",
        "parent,life",
        "root,life",
        "target,life",
        "random < 500",
        "random < 500 || random > 900",
        "0 && random",
        "1 || random",
        "time && random",
        "!random",
        "var(0) := var(0) + 1",
        "var(1) := 5 || var(2) := 6",
        "0 && var(3) := 7",
        "1 || var(3) := 8",
        "ifelse(time, 1.5, 2)",
        "ifelse(time, 1.5, 2) = 2",
        "cond(time, 1.5, 2) > 1",
        "abs(ifelse(time, -1.5, 2))",
        "cond(1/0, 1, 2)",
        "ifelse(1/0, 1, 2)",
        "helper(1),cond(1, var(0) := 3, 0)",
        "enemy,cond(1, pos y, 0) = 0",
        "enemy,cond(1, enemy,cond(1, life, 0), 0)",
        "enemy,ifelse(1, life, 0)",
        "enemy,abs(time)",
        "enemy,var(time)",
        "partner,var(var(9) := 4)",
        "pos x > 0",
        "pos y = 0",
        "vel x * 2 > 1",
        "p2dist x < 100 && p2bodydist y = 0",
        "const(velocity.walk.fwd.x) > 1",
        "const(size.height) > 1",
        "const(data.life) > 1",
        "const720p(4) = 2",
        "gethitvar(xvel) > 0",
        "gethitvar(hittime) > 0",
        "frontedgedist > 10",
        "backedgebodydist / 2 > 10",
        "floor(vel x) = 0",
        "ceil(pos y / 3) < 0",
        "sin(time) > 0",
        "exp(1) > 2",
        "(time % 3) = 0",
        "time % 0",
        "time / 0",
        "(time / 0) = 0",
        "time & 3",
        "time | 3",
        "time ^ 3",
        "~time",
        "time ^^ ctrl",
        "time ** 2 > 3",
        "2 ** time > 3",
        "1.5 + time > 3",
        "time + 1.5 > 3",
        "time * 2 > 3",
        "time + 2 > 3",
        "- time < 0",
        "-(pos x) > 0",
        "!(pos x)",
        "1.5",
        "0.0",
        "-0.0",
        "var(70)",
        "var(70) = 0",
        "fvar(70)",
        "fvar(70) = 0",
        "sysvar(1) > 0",
        "sysfvar(1) > 0",
        "var(time) > 0",
        "name = \"a\"",
        "p2name != \"a\"",
        "teammode = single",
        "hitdefattr = SCA, NA",
        "command = \"x\"",
        "command != \"x\"",
        "!(command = \"x\")",
        "animelem = 1",
        "animelem = 1, >= 0",
        "timemod = 2, 0",
        "projhit = 1",
        "(stateno = [10, 21]) || (stateno = [100, 104]) || ctrl",
        "!((stateno = [10, 21]) && !ctrl)",
        "ifelse(stateno = 5, command = \"x\", time > 1)",
        "time = 0 = 0",
        "1 = time",
        "(time > 1) = (ctrl > 0)",
    ];
    let mut code = StateCode {
        commands: vec!["x".to_string()],
        states: Vec::new(),
    };
    for number in [-3, -2, -1, 0] {
        let controllers = lines
            .iter()
            .enumerate()
            .map(|(place, line)| {
                // Everything alone, and everything with its neighbours in groups.
                let next = lines[(place + 1) % lines.len()].to_string();
                let last = lines[(place + 7) % lines.len()].to_string();
                match (number, place % 3) {
                    (-3, _) | (_, 0) => vec![(1, line.to_string())],
                    (_, 1) => vec![(0, line.to_string()), (1, next)],
                    _ => vec![(1, line.to_string()), (1, next), (2, last)],
                }
            })
            .collect();
        code.states.push(mugen_expressions_state(number, controllers));
    }
    check("awkward expressions", &code);
}

fn mugen_expressions_state(number: i32, controllers: Vec<Vec<(u16, String)>>) -> support::state_code::StateText {
    support::state_code::StateText { number, controllers }
}

fn definitions(game: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(folders) = std::fs::read_dir(game.join("chars")) else {
        return found;
    };
    for folder in folders.flatten() {
        let Ok(files) = std::fs::read_dir(folder.path()) else {
            continue;
        };
        for file in files.flatten() {
            let path = file.path();
            if path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("def"))
            {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

#[test]
fn on_every_character_of_a_game() {
    let Some(game) = std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from) else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    for definition in definitions(&game) {
        let Some(code) = StateCode::from_definition(&game, &definition) else {
            continue;
        };
        if !code.states.is_empty() {
            check(&definition.display().to_string(), &code);
        }
    }
}
