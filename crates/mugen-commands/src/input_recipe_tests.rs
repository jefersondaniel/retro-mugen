//! Recipes for the kinds of command a `.cmd` file writes: each is held in front of a fresh
//! [`CommandState`], which has to take it.

use mugen_input::{ButtonSet, PlayerButton};
use mugen_text::TextFile;

use crate::{CommandList, CommandNeed, CommandState, HeldBefore, InputRecipe};

const FILE: &str = r#"
[Command]
name = "quarter"
command = ~D, DF, F, x

[Command]
name = "run"
command = F, F

[Command]
name = "charge"
command = ~30$B, F, a
time = 10

[Command]
name = "x"
command = x

[Command]
name = "y"
command = y

[Command]
name = "both"
command = x+y

[Command]
name = "let_go"
command = ~20x

[Command]
name = "twice"
command = a, a

[Command]
name = "strict"
command = F, >a, >b

[Command]
name = "holddown"
command = /$D

[Command]
name = "holdfwd"
command = /$F

[Command]
name = "any_punch"
command = /x
command = /y

[Command]
name = "lost"
command = F+x

[Command]
name = "two_ways"
command = c, c, c, c

[Command]
name = "two_ways"
command = z
"#;

fn list() -> CommandList {
    CommandList::from_text(&TextFile::parse(FILE), mugen_text::NO_LANGUAGE)
}

fn number(list: &CommandList, name: &str) -> u16 {
    list.names().iter().position(|known| known == name).expect(name) as u16
}

fn wanted(list: &CommandList, names: &[&str]) -> Vec<CommandNeed> {
    names
        .iter()
        .map(|name| CommandNeed {
            name: number(list, name),
            wanted: true,
        })
        .collect()
}

/// Holds `recipe` in front of a new player, forward and back as it faces, which is how a fight
/// gives them to its commands, and says which names were true on the tick its last frame
/// started.
fn true_at_the_end(list: &CommandList, recipe: &InputRecipe) -> Vec<String> {
    let mut state = CommandState::new(list);
    let mut active = vec![0; list.names().len()];
    let mut tick = 0;
    state.update(list, ButtonSet::EMPTY, tick, Some(0), &mut active);
    let last = recipe.frames.len() - 1;
    for (index, frame) in recipe.frames.iter().enumerate() {
        for _ in 0..frame.ticks {
            tick += 1;
            state.update(list, frame.held, tick, Some(0), &mut active);
            if index == last {
                let names = list.names().iter().zip(&active);
                return names
                    .filter(|(_, time)| **time != 0)
                    .map(|(name, _)| name.clone())
                    .collect();
            }
        }
    }
    Vec::new()
}

#[test]
fn each_kind_of_command_gets_a_recipe_its_own_matcher_takes() {
    let list = list();
    for name in [
        "quarter",
        "run",
        "charge",
        "x",
        "both",
        "let_go",
        "twice",
        "strict",
        "holddown",
        "any_punch",
        "two_ways",
    ] {
        let recipe = list
            .input_recipe(&wanted(&list, &[name]))
            .unwrap_or_else(|| panic!("no recipe for {name}"));
        let names = true_at_the_end(&list, &recipe);
        assert!(
            names.iter().any(|known| known == name),
            "{name}: {recipe:?} gave {names:?}"
        );
    }
}

#[test]
fn a_recipe_is_the_same_whichever_way_the_player_looks() {
    let list = list();
    let recipe = list.input_recipe(&wanted(&list, &["quarter"])).unwrap();
    assert!(true_at_the_end(&list, &recipe).contains(&"quarter".to_string()));
    let forward = recipe.frames[recipe.frames.len() - 2].held;
    assert!(
        forward.contains(PlayerButton::Right),
        "forward is Right, relative to facing"
    );
}

#[test]
fn a_charge_is_held_for_as_long_as_it_asks() {
    let list = list();
    let recipe = list.input_recipe(&wanted(&list, &["charge"])).unwrap();
    let back = recipe.frames[0];
    assert_eq!(back.held, ButtonSet::EMPTY.with(PlayerButton::Left));
    assert!(back.ticks >= 30, "held back {} ticks", back.ticks);
    assert!(recipe.ticks_to_enter() <= 30 + 10);
}

#[test]
fn a_hold_and_a_press_are_held_together() {
    let list = list();
    let recipe = list.input_recipe(&wanted(&list, &["x", "holddown"])).unwrap();
    let names = true_at_the_end(&list, &recipe);
    assert!(names.contains(&"x".to_string()) && names.contains(&"holddown".to_string()));
    let end = recipe.held_at_the_end();
    assert!(end.contains(PlayerButton::Down) && end.contains(PlayerButton::X));
}

#[test]
fn a_hold_wanted_with_a_motion_is_held_only_as_the_motion_ends() {
    let list = list();
    let recipe = list.input_recipe(&wanted(&list, &["quarter", "holdfwd"])).unwrap();
    let names = true_at_the_end(&list, &recipe);
    assert!(names.contains(&"quarter".to_string()) && names.contains(&"holdfwd".to_string()));
}

#[test]
fn a_name_that_has_to_be_false_is_false() {
    let list = list();
    let mut needs = wanted(&list, &["x"]);
    needs.push(CommandNeed {
        name: number(&list, "holddown"),
        wanted: false,
    });
    let recipe = list.input_recipe(&needs).unwrap();
    assert!(!recipe.held_at_the_end().contains(PlayerButton::Down));
    // What can't be: the same hold wanted and unwanted.
    let mut impossible = wanted(&list, &["holddown"]);
    impossible.push(CommandNeed {
        name: number(&list, "holddown"),
        wanted: false,
    });
    assert_eq!(list.input_recipe(&impossible), None);
}

#[test]
fn two_presses_wanted_at_once_are_pressed_at_once() {
    let list = list();
    let recipe = list.input_recipe(&wanted(&list, &["x", "y"])).unwrap();
    assert!(recipe.is_one_press());
    let names = true_at_the_end(&list, &recipe);
    assert!(names.contains(&"x".to_string()) && names.contains(&"y".to_string()));
}

#[test]
fn the_shortest_way_of_a_name_is_the_one_given() {
    let list = list();
    let recipe = list.input_recipe(&wanted(&list, &["two_ways"])).unwrap();
    assert!(recipe.is_one_press(), "{recipe:?}");
    assert!(recipe.held_at_the_end().contains(PlayerButton::Z));
}

/// A blank step is held as a tick of its own after the step before, unless that chains to it,
/// so that a command with one still gets a recipe its own matcher takes.
#[test]
fn a_command_with_a_blank_step_gets_a_recipe_its_own_matcher_takes() {
    let file = "[Command]\nname = \"after\"\ncommand = x,\n[Command]\nname = \"between\"\ncommand = x,,y\n\
                [Command]\nname = \"before\"\ncommand = ,F\n[Command]\nname = \"motion\"\ncommand = ~D, DF, F, x,\n\
                [Command]\nname = \"to a direction\"\ncommand = x,,F\n";
    let list = CommandList::from_text(&TextFile::parse(file), mugen_text::NO_LANGUAGE);
    for name in ["after", "between", "before", "motion", "to a direction"] {
        let recipe = list
            .input_recipe(&wanted(&list, &[name]))
            .unwrap_or_else(|| panic!("no recipe for {name}"));
        let names = true_at_the_end(&list, &recipe);
        assert!(
            names.iter().any(|known| known == name),
            "{name}: {recipe:?} gave {names:?}"
        );
    }
    let after = list.input_recipe(&wanted(&list, &["after"])).unwrap();
    assert_eq!(after.ticks_to_enter(), 2, "x, then any tick: {after:?}");
}

#[test]
fn what_no_buttons_can_enter_has_no_recipe() {
    let list = list();
    assert_eq!(list.input_recipe(&[]), None);
    let never = CommandList::from_text(
        &TextFile::parse("[Command]\nname = \"never\"\ncommand = D+F\n"),
        mugen_text::NO_LANGUAGE,
    );
    assert_eq!(
        never.input_recipe(&wanted(&never, &["never"])),
        None,
        "down and forward each alone"
    );
}

#[test]
fn a_direction_with_a_button_in_one_step_is_pressed_on_one_tick() {
    let list = list();
    let recipe = list
        .input_recipe(&wanted(&list, &["lost"]))
        .expect("forward and x pressed together");
    assert!(recipe.is_one_press(), "{recipe:?}");
    assert_eq!(
        recipe.held_at_the_end(),
        ButtonSet::EMPTY.with(PlayerButton::Right).with(PlayerButton::X)
    );
    assert!(true_at_the_end(&list, &recipe).contains(&"lost".to_string()));
}

#[test]
fn a_press_with_forward_held_follows_walking_straight_on_or_once_the_double_tap_is_over() {
    let list = list();
    // A throw's buttons: a press with forward held.
    let recipe = list.input_recipe(&wanted(&list, &["y", "holdfwd"])).unwrap();
    let lead_in = list.lead_in(&recipe, HeldBefore::Forward.buttons());
    assert!(lead_in.straight_on, "forward stays held from the walk into the press");
    // Forward, nothing, forward is the run's double tap, but y pressed on the tick of its
    // strict last forward breaks it: "run" stays false after one tick of nothing.
    assert_eq!(lead_in.quiet_ticks, 1, "{lead_in:?}");
    let after_back = list.lead_in(&recipe, HeldBefore::Back.buttons());
    assert_eq!(after_back.quiet_ticks, 1, "back leaves nothing that forward completes");
}

#[test]
fn a_button_alone_follows_any_direction_after_one_tick_of_nothing() {
    let list = list();
    let recipe = list.input_recipe(&wanted(&list, &["x"])).unwrap();
    for held in HeldBefore::ALL {
        let lead_in = list.lead_in(&recipe, held.buttons());
        assert_eq!(lead_in.quiet_ticks, 1, "{held:?}");
    }
}

#[test]
fn a_motions_directions_wait_for_its_button_as_long_as_its_command_reads_back() {
    let text = "[Command]\nname = \"quarter\"\ncommand = ~D, DF, F, x\ntime = 15\n\
                [Command]\nname = \"longer\"\ncommand = ~D, DB, B, x\ntime = 25\n\
                [Command]\nname = \"x\"\ncommand = x\n";
    let list = CommandList::from_text(&TextFile::parse(text), mugen_text::NO_LANGUAGE);
    let quarter = list.input_recipe(&wanted(&list, &["quarter"])).unwrap();
    let longer = list.input_recipe(&wanted(&list, &["longer"])).unwrap();
    let (short_wait, long_wait) = (list.reads_back(&quarter), list.reads_back(&longer));
    assert!(short_wait > 0, "a button soon after the directions is the motion");
    assert!(short_wait < 15, "and not once the command's time is over: {short_wait}");
    assert!(
        long_wait > short_wait,
        "a command given more time waits longer: {long_wait}"
    );
    assert!(long_wait < 25, "but not past its own time: {long_wait}");
    let button = list.input_recipe(&wanted(&list, &["x"])).unwrap();
    assert_eq!(list.reads_back(&button), 0, "a button alone has no directions to wait");
}

#[test]
fn a_charge_held_before_is_let_run_out() {
    let text =
        "[Command]\nname = \"fa\"\ncommand = F, a\n[Command]\nname = \"charge\"\ncommand = ~30$B, F, a\ntime = 10\n";
    let list = CommandList::from_text(&TextFile::parse(text), mugen_text::NO_LANGUAGE);
    let recipe = list.input_recipe(&wanted(&list, &["fa"])).unwrap();
    // Forward and a kick, straight after guarding for a long while, is the charge's motion.
    let lead_in = list.lead_in(&recipe, HeldBefore::Back.buttons());
    assert!(!lead_in.straight_on, "it would be the charge");
    assert!(lead_in.quiet_ticks > 1, "{lead_in:?}");
    // Nothing that was held forward makes it anything else.
    let after_forward = list.lead_in(&recipe, HeldBefore::Down.buttons());
    assert_eq!(after_forward.quiet_ticks, 1);
}

#[test]
fn a_motion_that_ends_in_a_button_leaves_the_buttons_own_command_true_too() {
    let list = list();
    let recipe = list.input_recipe(&wanted(&list, &["quarter"])).unwrap();
    let names = list.names_true_after(&recipe);
    let made: Vec<&str> = list
        .names()
        .iter()
        .zip(&names)
        .filter(|(_, made)| **made)
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(made, true_at_the_end(&list, &recipe), "as the commands read them");
    assert!(made.contains(&"quarter") && made.contains(&"x"), "{made:?}");
    assert!(!made.contains(&"y"), "{made:?}");
}

#[test]
fn the_buttons_pressed_alone_are_listed_once_in_the_order_of_the_file() {
    let x = ButtonSet::EMPTY.with(PlayerButton::X);
    let y = ButtonSet::EMPTY.with(PlayerButton::Y);
    let z = ButtonSet::EMPTY.with(PlayerButton::Z);
    // Motions, holds, releases, taps twice and a direction with a button are left out; a pair
    // pressed together is one set.
    assert_eq!(list().buttons_pressed_alone(), [x, y, x.union(y), z]);
}
