//! [`RecoveryRoute`]: how a character gets back on its feet out of a fall, when its files
//! say so in the way every character is meant to.
//!
//! A player knocked off its feet falls in the common falling state, and the common states
//! let it out of the fall by a command: near the ground, to land on its feet, and in the
//! air. A character may write those states itself, ask for the command where it likes, and
//! give it any buttons. A route is recognised only where the character's own files, with
//! the common file they name, spell all of it out:
//!
//! - the falling state is one its definition makes a state of being hit in the air;
//! - a `ChangeState` leads, by a number written as one, to the common state of recovering
//!   near the ground or of recovering in the air, which the files define as a state in the
//!   air that takes no power to enter;
//! - its triggers name the falling state among the states they pass in: it is written in
//!   that state, or in a state that runs on every tick and asks for that state's number;
//! - it asks for a command, of the player and not of a helper, that buttons are found to
//!   enter, and for no power.
//!
//! Nothing else is a route. A command that leads out of a state of being hit somewhere
//! else, or out of another state, or for a price, may be an escape, or a mechanic of the
//! character's own: it is never guessed at, and a state's number by itself says nothing.
//! What else the triggers ask, how low the fall has come or whether this fall can be
//! recovered from at all, is left to the fight: the buttons cost nothing when it says no.

use mugen_commands::RecipeFrame;

/// The common state of falling after a hit that knocks down, as 1.1 documents it, and the
/// common states of recovering from the fall near the ground and in the air.
pub(crate) const FALLING_STATE: i32 = 5050;
pub(crate) const GROUND_RECOVERY_STATE: i32 = 5200;
pub(crate) const AIR_RECOVERY_STATE: i32 = 5210;

/// One way out of a fall: where it is asked for, where it leads, and what to hold.
#[derive(Clone, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RecoveryWay {
    /// The state it is asked for in, which is the falling state.
    pub from_state: i32,
    /// The state it leads to.
    pub to_state: i32,
    /// What to hold, frame after frame, starting from nothing held, for its command to be
    /// true.
    pub frames: Vec<RecipeFrame>,
    /// What its way asks that only the fight answers, by its place among the catalog's
    /// [way conditions](crate::MoveCatalog::way_conditions), as a move's way names it.
    #[cfg_attr(feature = "serde", serde(default))]
    pub condition: Option<u16>,
}

/// The ways a character gets out of a fall. Neither, for a character whose files spell out
/// no route: it then falls to the floor, as it would with nobody pressing anything.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RecoveryRoute {
    /// As it comes near the ground, landing on its feet.
    pub ground: Option<RecoveryWay>,
    /// In the air.
    pub air: Option<RecoveryWay>,
}

impl RecoveryRoute {
    /// Whether there is any way out of a fall.
    pub fn is_known(&self) -> bool {
        self.ground.is_some() || self.air.is_some()
    }

    /// The way to the ground, when it is asked for in state `number`.
    pub fn ground_from(&self, number: i32) -> Option<&RecoveryWay> {
        self.ground.as_ref().filter(|way| way.from_state == number)
    }

    /// The way in the air, when it is asked for in state `number`.
    pub fn air_from(&self, number: i32) -> Option<&RecoveryWay> {
        self.air.as_ref().filter(|way| way.from_state == number)
    }
}

#[cfg(test)]
mod tests {
    use mugen_commands::CommandList;
    use mugen_input::PlayerButton;
    use mugen_states::{StateFileCursor, StatesBuilder};
    use mugen_text::TextFile;

    use super::*;
    use crate::{MoveCatalog, MoveCatalogInput};

    /// Commands as a character names them: getting up out of a fall by two buttons at once,
    /// and a button by itself.
    const COMMANDS: &str = r#"
[Command]
name = "recovery"
command = x+y
time = 1
[Command]
name = "a"
command = a
time = 1
"#;

    /// The common states of a fall as a character may write them: the fall, the two
    /// recoveries, lying down, and a state of being hit standing.
    const DEFINITIONS: &str = r#"
[Statedef 5000]
type = S
movetype = H
[State 5000, stays]
type = Null
trigger1 = 0

[Statedef 5100]
type = L
movetype = H
[State 5100, stays]
type = Null
trigger1 = 0

[Statedef 5200]
type = A
movetype = H
[State 5200, lands]
type = ChangeState
trigger1 = Pos Y >= 0
value = 0

[Statedef 5210]
type = A
movetype = I
[State 5210, free]
type = CtrlSet
trigger1 = Time = 4
value = 1
"#;

    /// The falling state with the two ways out of it, as the common file writes them.
    const FALL: &str = r#"
[Statedef 5050]
type = A
movetype = H
physics = N
[State 5050, to the ground]
type = ChangeState
triggerall = Vel Y > 0
triggerall = Pos Y >= -20
triggerall = alive
triggerall = CanRecover
trigger1 = command = "recovery"
value = 5200
[State 5050, in the air]
type = ChangeState
triggerall = Vel Y > -1
triggerall = alive
triggerall = CanRecover
trigger1 = command = "recovery"
value = 5210
[State 5050, floor]
type = ChangeState
trigger1 = Pos Y >= 0
value = 5100
"#;

    /// A falling state nothing leads out of but the floor.
    const FALL_TO_THE_FLOOR: &str = r#"
[Statedef 5050]
type = A
movetype = H
physics = N
[State 5050, floor]
type = ChangeState
trigger1 = Pos Y >= 0
value = 5100
"#;

    fn catalog_of(commands: &str, states: &[&str]) -> MoveCatalog {
        let commands = CommandList::from_text(&TextFile::parse(commands), mugen_text::NO_LANGUAGE);
        let mut builder = StatesBuilder::new(&commands);
        let mut cursor = StateFileCursor::new(TextFile::parse(&states.concat()), true);
        while !builder.advance(&mut cursor, usize::MAX).expect("the states compile") {}
        let mut states = builder.finish();
        MoveCatalog::build(&MoveCatalogInput {
            commands,
            analysis: states.take_move_analysis(),
            actions: Vec::new(),
            scale: 1.0,
            game_width: 320,
            body_height: 60,
            body_edges: None,
        })
    }

    fn route_of(states: &[&str]) -> RecoveryRoute {
        catalog_of(COMMANDS, states).recovery().clone()
    }

    /// The buttons `way` holds on its last frame.
    fn pressed(way: &RecoveryWay) -> Vec<PlayerButton> {
        let held = way.frames.last().expect("something to hold").held;
        PlayerButton::ALL
            .into_iter()
            .filter(|button| held.contains(*button))
            .collect()
    }

    #[test]
    fn the_two_ways_out_of_a_fall_are_read_with_the_buttons_of_their_command() {
        let route = route_of(&[FALL, DEFINITIONS]);
        let ground = route.ground.as_ref().expect("a way to the ground");
        let air = route.air.as_ref().expect("a way in the air");
        assert_eq!((ground.from_state, ground.to_state), (5050, 5200));
        assert_eq!((air.from_state, air.to_state), (5050, 5210));
        assert_eq!(pressed(ground), [PlayerButton::X, PlayerButton::Y]);
        assert_eq!(pressed(air), [PlayerButton::X, PlayerButton::Y]);
        assert!(route.is_known());
        assert!(route.ground_from(5050).is_some() && route.air_from(5050).is_some());
        assert!(route.ground_from(5000).is_none(), "it is asked for in the fall only");
    }

    #[test]
    fn the_buttons_are_whatever_the_character_gives_the_command() {
        let commands = COMMANDS.replace("command = x+y", "command = b");
        let route = catalog_of(&commands, &[FALL, DEFINITIONS]).recovery().clone();
        assert_eq!(pressed(route.ground.as_ref().unwrap()), [PlayerButton::B]);
        assert_eq!(pressed(route.air.as_ref().unwrap()), [PlayerButton::B]);
    }

    #[test]
    fn a_way_written_in_a_state_that_runs_every_tick_counts_when_it_names_the_fall() {
        let rolls = r#"
[Statedef -1]
[State -1, rolls out of a fall]
type = ChangeState
triggerall = Vel Y > 0 && Pos Y >= -20 && alive && (stateno = 5050 || stateno = 5071)
triggerall = GetHitVar(fall.recover) = 1
trigger1 = command = "recovery" || command = "a"
value = 5200
"#;
        let route = route_of(&[rolls, FALL_TO_THE_FLOOR, DEFINITIONS]);
        let ground = route.ground.as_ref().expect("a way to the ground");
        assert_eq!((ground.from_state, ground.to_state), (5050, 5200));
        assert_eq!(
            pressed(ground),
            [PlayerButton::X, PlayerButton::Y],
            "the first command offered"
        );
        assert!(route.air.is_none(), "nothing leads to the recovery in the air");
    }

    #[test]
    fn a_character_with_one_way_has_only_that_one() {
        let only_the_air = FALL.replace("value = 5200", "value = 5100");
        let route = route_of(&[&only_the_air, DEFINITIONS]);
        assert!(route.ground.is_none());
        assert!(route.air.is_some());
        assert!(route.is_known());
    }

    #[test]
    fn a_character_whose_files_spell_out_no_way_has_none() {
        assert!(!route_of(&[FALL_TO_THE_FLOOR, DEFINITIONS]).is_known());
        assert!(!MoveCatalog::empty().recovery().is_known());
    }

    #[test]
    fn a_command_out_of_a_hit_state_that_is_not_the_fall_is_no_route() {
        // An escape out of being hit standing, which leads to the very state a recovery in
        // the air leads to.
        let escape = r#"
[Statedef -1]
[State -1, out of any hit]
type = ChangeState
triggerall = stateno = [5000, 5020]
trigger1 = command = "recovery"
value = 5210
"#;
        assert!(!route_of(&[escape, FALL_TO_THE_FLOOR, DEFINITIONS]).is_known());
        // And one that names no state at all: it passes anywhere.
        let anywhere = escape.replace("triggerall = stateno = [5000, 5020]\n", "");
        assert!(!route_of(&[&anywhere, FALL_TO_THE_FLOOR, DEFINITIONS]).is_known());
    }

    #[test]
    fn a_way_out_of_the_fall_that_costs_power_or_leads_elsewhere_is_no_route() {
        let for_a_price = FALL.replace(
            "triggerall = CanRecover",
            "triggerall = CanRecover\ntriggerall = power >= 500",
        );
        assert!(!route_of(&[&for_a_price, DEFINITIONS]).is_known());
        // The state it leads to takes the power as it is entered.
        let paid_on_arrival = DEFINITIONS.replace("type = A\nmovetype = I", "type = A\nmovetype = I\npoweradd = -500");
        let route = route_of(&[FALL, &paid_on_arrival]);
        assert!(route.air.is_none());
        assert!(route.ground.is_some(), "the way to the ground asks nothing");
        // A mechanic of the character's own: out of the fall into a state of its own.
        let own = FALL
            .replace("value = 5200", "value = 7000")
            .replace("value = 5210", "value = 7010");
        let states = "\n[Statedef 7000]\ntype = A\n[State 7000, stays]\ntype = Null\ntrigger1 = 0\n";
        assert!(!route_of(&[&own, DEFINITIONS, states]).is_known());
    }

    #[test]
    fn numbers_alone_make_no_route() {
        // A state numbered as the falling state that is no fall.
        let no_fall = FALL.replace("type = A\nmovetype = H", "type = S\nmovetype = I");
        assert!(!route_of(&[&no_fall, DEFINITIONS]).is_known());
        // And states numbered as the recoveries that the files don't define, or define on
        // the ground.
        let undefined: String = DEFINITIONS.split("[Statedef 5200]").next().unwrap().to_string();
        assert!(!route_of(&[FALL, &undefined]).is_known());
        let on_the_ground = DEFINITIONS.replace("type = A", "type = S");
        assert!(!route_of(&[FALL, &on_the_ground]).is_known());
    }

    #[test]
    fn a_route_is_no_part_of_what_names_a_characters_moves() {
        let mut catalog = catalog_of(COMMANDS, &[FALL, DEFINITIONS]);
        assert!(catalog.recovery().is_known());
        let digest = catalog.digest();
        assert_eq!(digest, catalog.hash_of_contents());
        // The digest is of the moves and of what was measured of them: the same catalog
        // with no route read has it too, as catalogs had before routes were.
        catalog.recovery = RecoveryRoute::default();
        assert_eq!(catalog.hash_of_contents(), digest);
    }
}
