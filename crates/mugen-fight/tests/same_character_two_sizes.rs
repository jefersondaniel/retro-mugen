//! Stock KFM and KFM720 are one character, written for 320 and for 1280, with every value
//! four times larger. So a fight between them has to show and behave alike whichever
//! `localcoord` is in use, and any value that misses a conversion shows up as a difference.
//!
//! Runs only when `RETRO_MUGEN_CONTENT` names the stock content. What characters do is added
//! to what is compared here as it comes, so a state can't work at only one size.

use std::path::{Path, PathBuf};

use mugen_fight::{Facing, FightScreenDefinition, FightState, PlayerLook};
use mugen_geometry::{GameVector, Size};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;
use mugen_text::TextFile;

#[path = "../examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;

use fight_files::{read_character, read_stage, stock_definition, FightFiles};

/// How far two placements may be, in output pixels: what `f32` leaves behind.
const TOLERANCE: f32 = 0.001;
/// How far two positions may be, in game units. What state code reads and writes goes through
/// 32-bit values at each size, so the two only stay this close, not equal.
const POSITION_TOLERANCE: f64 = 0.1;

fn content() -> Option<PathBuf> {
    std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from)
}

fn fight(content: &Path, stage: &str, name: &str, game_size: Size) -> FightFiles {
    let character = |name: &str| read_character(content, &stock_definition(content, name), game_size.width).unwrap();
    FightFiles {
        stage: read_stage(content, stage).unwrap(),
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::default()),
        first: character(name),
        second: character(name),
        game_size,
    }
}

/// The buttons of each tick: stand, walk both ways, crouch, walk through each other, jump.
fn held_on(tick: usize) -> [ButtonSet; 2] {
    let held = |buttons: &[PlayerButton]| buttons.iter().fold(ButtonSet::EMPTY, |set, button| set.with(*button));
    match tick {
        30..=89 => [held(&[PlayerButton::Right]), held(&[])],
        90..=129 => [held(&[PlayerButton::Left]), held(&[PlayerButton::Right])],
        130..=159 => [held(&[PlayerButton::Down]), held(&[PlayerButton::Down])],
        200..=229 => [
            held(&[PlayerButton::Right, PlayerButton::Up]),
            held(&[PlayerButton::Up]),
        ],
        300..=420 => [held(&[PlayerButton::Right]), held(&[PlayerButton::Left])],
        _ => [held(&[]), held(&[])],
    }
}

#[test]
fn kfm_moves_alike_at_both_sizes_on_every_stock_stage_and_game() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    for stage in ["kfm.def", "stage0-720.def"] {
        for output in [Size::new(640, 480), Size::new(1280, 720), Size::new(1024, 768)] {
            let small = fight(&content, stage, "kfm", output);
            let large = fight(&content, stage, "kfm720", output);
            let mut small_state = FightState::new(small.data(), Random::new(1), 99);
            let mut large_state = FightState::new(large.data(), Random::new(1), 99);
            small_state.skip_intro();
            large_state.skip_intro();
            for tick in 0..600 {
                small_state.tick(&small.data(), held_on(tick));
                large_state.tick(&large.data(), held_on(tick));
                let context = format!("{stage} on {output:?}, tick {tick}");
                for side in 0..2 {
                    let (one, other) = (&small_state.players[side], &large_state.players[side]);
                    let context = format!("{context}, side {side}");
                    assert_eq!(one.state_number(), other.state_number(), "{context}");
                    assert_eq!(one.animation_number(), other.animation_number(), "{context}");
                    assert_eq!(one.time(), other.time(), "{context}");
                    assert_eq!(one.facing, other.facing, "{context}");
                    assert_eq!(one.has_control(), other.has_control(), "{context}");
                    let moved = one.position - other.position;
                    assert!(
                        moved.x.abs() < POSITION_TOLERANCE && moved.y.abs() < POSITION_TOLERANCE,
                        "{context}: {:?} and {:?}",
                        one.position,
                        other.position
                    );
                    let sped = one.velocity - other.velocity;
                    assert!(
                        sped.x.abs() < POSITION_TOLERANCE && sped.y.abs() < POSITION_TOLERANCE,
                        "{context}: {:?} and {:?}",
                        one.velocity,
                        other.velocity
                    );
                }
                let camera = small_state.camera.position() - large_state.camera.position();
                assert!(camera.x.abs() < POSITION_TOLERANCE, "{context}: camera {camera:?}");
                assert!(camera.y.abs() < POSITION_TOLERANCE, "{context}: camera {camera:?}");
            }
        }
    }
}

#[test]
fn kfm_stands_alike_at_both_sizes_on_every_stock_stage_and_game() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    for stage in ["kfm.def", "stage0-720.def"] {
        for output in [Size::new(640, 480), Size::new(1280, 720), Size::new(1024, 768)] {
            let small = fight(&content, stage, "kfm", output);
            let large = fight(&content, stage, "kfm720", output);
            let space = small.stage.player_space(output);
            let mut small_state = FightState::new(small.data(), Random::new(1), 99);
            let mut large_state = FightState::new(large.data(), Random::new(1), 99);
            for side in 0..2 {
                assert_ne!(small_state.players[side].position, GameVector::ZERO);
                let facing = if side == 0 { Facing::Right } else { Facing::Left };
                assert_eq!(small_state.players[side].facing, facing);
            }
            for tick in 0..300 {
                small_state.tick(&small.data(), [ButtonSet::EMPTY; 2]);
                large_state.tick(&large.data(), [ButtonSet::EMPTY; 2]);
                for side in 0..2 {
                    let character = if side == 0 { &small.first } else { &small.second };
                    let large_character = if side == 0 { &large.first } else { &large.second };
                    let shown = PlayerLook::new(
                        &small_state.players[side],
                        character,
                        character,
                        &small.stage,
                        &small_state.camera_view(&small.data()),
                        &space,
                    );
                    let other = PlayerLook::new(
                        &large_state.players[side],
                        large_character,
                        large_character,
                        &large.stage,
                        &large_state.camera_view(&large.data()),
                        &space,
                    );
                    let context = format!("{stage} on {output:?}, side {side}, tick {tick}");
                    assert_eq!(shown.sprite, other.sprite, "{context}");
                    let moved = shown.body.position - other.body.position;
                    assert!(moved.length() < TOLERANCE, "{context}: {moved}");
                    assert_eq!(shown.body.flip, other.body.flip, "{context}");
                    let ratio = shown.body.scale / other.body.scale;
                    assert!((ratio - 4.0).abs().max_element() < TOLERANCE, "{context}: {ratio}");
                    let [shadow, other_shadow] = [shown, other].map(|look| look.shadow.unwrap().darkening.unwrap());
                    assert!(
                        (shadow.position - other_shadow.position).length() < TOLERANCE,
                        "{context}"
                    );
                    assert_eq!(shadow.blending, other_shadow.blending, "{context}");
                }
            }
        }
    }
}

#[path = "../../mugen-expressions/examples/support/simulated_fight.rs"]
#[allow(dead_code)]
mod simulated_fight;
#[path = "../../mugen-expressions/examples/support/state_code.rs"]
#[allow(dead_code)]
mod state_code;

/// Game units per unit of a character written for this width, in a 640 game.
fn scale_of(local_width: f64) -> f64 {
    640.0 / local_width
}

/// The answer of each of these lines, each tick of a fight that is the same in game units, for a
/// character whose state runs in `local_width` coordinates. Every line runs every tick, so what it
/// compares a length with is tested whether or not a fight would get that far.
fn answers(code: &state_code::StateCode, lines: &[LinePlace], local_width: f64) -> Vec<bool> {
    let mut names = mugen_expressions::Names::new(code.commands.iter().cloned());
    let mut builder = mugen_expressions::ProgramBuilder::new();
    let expressions: Vec<_> = lines
        .iter()
        .map(|line| {
            let text = &code.states[line.state].controllers[line.controller][line.line].1;
            let node = mugen_expressions::parse_expression(text, &mut names).unwrap();
            builder.add_expression(&node).unwrap()
        })
        .collect();
    let program = builder.build(&names);
    let compiled = code.compile();
    let mut fight = simulated_fight::SimulatedFight::new(compiled.command_count, compiled.state_cycle(), 0);
    fight.set_scale(0, scale_of(local_width));
    fight.set_scale(1, scale_of(local_width));
    let mut machine = mugen_expressions::Machine::new();
    let mut answers = Vec::new();
    for _ in 0..600 {
        fight.begin_tick();
        for expression in &expressions {
            answers.push(machine.evaluate(&program, *expression, 0, &mut fight).is_true());
        }
    }
    answers
}

/// Where a line is written.
#[derive(Clone, Copy)]
struct LinePlace {
    state: usize,
    controller: usize,
    line: usize,
}

/// A controller's lines with their numbers taken out, which is all that may tell two sizes apart.
fn shape(lines: &[(u16, String)]) -> String {
    let mut shape = String::new();
    for (group, text) in lines {
        shape.push_str(&group.to_string());
        let mut in_number = false;
        for character in text.chars() {
            let part_of_number = character.is_ascii_digit() || character == '.';
            if !part_of_number {
                shape.push(character.to_ascii_lowercase());
            } else if !in_number {
                shape.push('#');
            }
            in_number = part_of_number;
        }
    }
    shape
}

/// The numbers written in a line.
fn numbers(text: &str) -> Vec<f64> {
    let mut found = Vec::new();
    let mut current = String::new();
    for character in text.chars().chain([' ']) {
        if character.is_ascii_digit() || character == '.' {
            current.push(character);
        } else if !current.is_empty() {
            found.extend(current.parse::<f64>());
            current.clear();
        }
    }
    found
}

/// Whether a line is the same at both sizes: each number as written, or four times larger as a
/// length is. Others were written differently on purpose, as `AnimElem` numbers are, because the
/// two have animations of their own. And KFM720 leaves a few speeds as they were, such as
/// `vel x < -1`, which then really mean something else at its size, in 1.1 too.
fn same_but_for_lengths(small: &str, large: &str) -> bool {
    const SIZES_APART: f64 = 4.0;
    const ROUNDING: f64 = 0.0051;
    let lowered = small.to_ascii_lowercase();
    let asks_for_a_length = ["vel ", "pos ", "dist", "edge"]
        .iter()
        .any(|word| lowered.contains(word));
    let (small, large) = (numbers(small), numbers(large));
    small.len() == large.len()
        && small.iter().zip(&large).all(|(small, large)| {
            let unchanged = small == large && (*small == 0.0 || !asks_for_a_length);
            unchanged || (small * SIZES_APART - large).abs() < ROUNDING * SIZES_APART
        })
}

/// The lines the two sizes both have, in the same order. They write their controllers in the same
/// order, so a controller only one of them has is all that can get in the way.
fn matching_lines(small: &state_code::StateCode, large: &state_code::StateCode) -> Vec<(LinePlace, LinePlace)> {
    let mut matches = Vec::new();
    for (state, (small_state, large_state)) in small.states.iter().zip(&large.states).enumerate() {
        assert_eq!(small_state.number, large_state.number);
        let mut next = 0;
        for (small_controller, lines) in small_state.controllers.iter().enumerate() {
            let wanted = shape(lines);
            let found = large_state.controllers[next..]
                .iter()
                .position(|other| shape(other) == wanted);
            if let Some(skipped) = found {
                let large_controller = next + skipped;
                next = large_controller + 1;
                let large_lines = &large_state.controllers[large_controller];
                matches.extend(
                    (0..lines.len())
                        .filter(|line| same_but_for_lengths(&lines[*line].1, &large_lines[*line].1))
                        .map(|line| {
                            (
                                LinePlace {
                                    state,
                                    controller: small_controller,
                                    line,
                                },
                                LinePlace {
                                    state,
                                    controller: large_controller,
                                    line,
                                },
                            )
                        }),
                );
            }
        }
    }
    matches
}

#[test]
fn kfm_decides_alike_at_both_sizes() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let code = |name: &str| {
        let definition = content.join("chars").join(name).join(format!("{name}.def"));
        state_code::StateCode::from_definition(&content, &definition).unwrap()
    };
    let (small, large) = (code("kfm"), code("kfm720"));
    let matches = matching_lines(&small, &large);
    let line_count: usize = small
        .states
        .iter()
        .flat_map(|state| &state.controllers)
        .map(Vec::len)
        .sum();
    assert!(
        matches.len() * 10 >= line_count * 9,
        "only {} of {line_count} lines match",
        matches.len()
    );
    let small_lines: Vec<LinePlace> = matches.iter().map(|pair| pair.0).collect();
    let large_lines: Vec<LinePlace> = matches.iter().map(|pair| pair.1).collect();
    let small_answers = answers(&small, &small_lines, 320.0);
    let large_answers = answers(&large, &large_lines, 1280.0);
    assert_eq!(small_answers.len(), large_answers.len());
    let differences: Vec<usize> = (0..small_answers.len())
        .filter(|place| small_answers[*place] != large_answers[*place])
        .collect();
    if let Some(first) = differences.first() {
        let line = first % matches.len();
        let (small_place, large_place) = matches[line];
        let text = |code: &state_code::StateCode, place: LinePlace| {
            code.states[place.state].controllers[place.controller][place.line]
                .1
                .clone()
        };
        let mut lines: Vec<String> = differences
            .iter()
            .map(|place| {
                let (small_place, large_place) = matches[place % matches.len()];
                format!("`{}` and `{}`", text(&small, small_place), text(&large, large_place))
            })
            .collect();
        lines.sort();
        lines.dedup();
        panic!(
            "{} answers differ. First, on tick {}: `{}` at 320 and `{}` at 1280. All:\n{}",
            differences.len(),
            first / matches.len(),
            text(&small, small_place),
            text(&large, large_place),
            lines.join("\n"),
        );
    }
}
