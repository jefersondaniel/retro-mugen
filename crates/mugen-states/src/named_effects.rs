//! [`NamedEffects`]: the fight's own actions a character's states can show.

use std::ops::RangeInclusive;

use mugen_expressions::Node;

/// The actions of the fight's effects file (`fightfx.air`) a character's states can show, as far
/// as their parameters say when they are read: each spark not marked as the character's own, each
/// `Explod` and `SuperPause` action marked as the fight's, and each `GameMakeAnim`. A number
/// written as an expression names every number it can come to, which holds 0 where a part can
/// fail, as a failed number counts as 0; one it can't bound, such as a variable, names them all.
/// What a parameter left out means is the fight's to say, so that is kept as which were left out.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct NamedEffects {
    /// Each different range named, in the order first named.
    ranges: Vec<RangeInclusive<i32>>,
    /// Whether a parameter named a number that can't be bounded.
    any: bool,
    /// Whether a `SuperPause` showing one of the fight's actions left out which.
    super_pause_default: bool,
    /// Whether a `GameMakeAnim` left out which action.
    game_animation_default: bool,
}

impl NamedEffects {
    /// Names what `number`, as written, can come to.
    pub(crate) fn name(&mut self, number: &Node) {
        match number.possible_values() {
            Some(values) => {
                for range in values.ranges() {
                    if !self.ranges.contains(range) {
                        self.ranges.push(range.clone());
                    }
                }
            }
            None => self.any = true,
        }
    }

    /// Names all that `other` names too.
    pub(crate) fn add(&mut self, other: NamedEffects) {
        for range in other.ranges {
            if !self.ranges.contains(&range) {
                self.ranges.push(range);
            }
        }
        self.any |= other.any;
        self.super_pause_default |= other.super_pause_default;
        self.game_animation_default |= other.game_animation_default;
    }

    pub(crate) fn name_super_pause_default(&mut self) {
        self.super_pause_default = true;
    }

    pub(crate) fn name_game_animation_default(&mut self) {
        self.game_animation_default = true;
    }

    /// Whether some action named can't be bounded, so any can show.
    pub fn names_any(&self) -> bool {
        self.any
    }

    /// Whether the action `number` is named, given as a range or by a number that can't be
    /// bounded. Those left out aren't counted here: see
    /// [`names_super_pause_default`](Self::names_super_pause_default) and
    /// [`names_game_animation_default`](Self::names_game_animation_default).
    pub fn names(&self, number: i32) -> bool {
        self.any || self.ranges.iter().any(|range| range.contains(&number))
    }

    /// Whether some number named can be below `number`.
    pub fn names_below(&self, number: i32) -> bool {
        self.any || self.ranges.iter().any(|range| *range.start() < number)
    }

    /// Whether a `SuperPause` shows the fight's action without saying which.
    pub fn names_super_pause_default(&self) -> bool {
        self.super_pause_default
    }

    /// Whether a `GameMakeAnim` shows one without saying which.
    pub fn names_game_animation_default(&self) -> bool {
        self.game_animation_default
    }
}

#[cfg(test)]
mod tests {
    use mugen_commands::CommandList;
    use mugen_text::TextFile;

    use crate::{CharacterStates, StateFileCursor, StatesBuilder};

    fn states(controllers: &[(&str, &str)]) -> CharacterStates {
        let mut file = String::from("[Statedef -2]\n");
        for (kind, parameters) in controllers {
            file.push_str(&format!(
                "[State -2, {kind}]\ntype = {kind}\ntrigger1 = 1\n{parameters}\n"
            ));
        }
        let mut builder = StatesBuilder::new(&CommandList::default());
        let mut cursor = StateFileCursor::new(TextFile::parse(&file), true);
        while !builder.advance(&mut cursor, 1).unwrap() {}
        builder.finish()
    }

    #[test]
    fn a_controller_left_out_names_none() {
        let states = states(&[
            ("Explod", "anim = F var(50)\npostype = middle"),
            ("Explod", "anim = F60"),
        ]);
        assert_eq!(states.controller_count(), 1);
        let named = states.named_effects();
        assert!(named.names(60) && !named.names_any());
    }

    #[test]
    fn sparks_name_the_fights_actions_unless_marked_as_the_characters() {
        let states = states(&[("HitDef", "attr = S, NA\nsparkno = 5\nguard.sparkno = S7")]);
        let named = states.named_effects();
        assert!(named.names(5));
        assert!(!named.names(7), "the character's own");
        assert!(!named.names_any());
    }

    #[test]
    fn explods_name_the_fights_actions_only_after_an_f() {
        let states = states(&[
            ("Explod", "anim = Fifelse(teamside = 2, 207, 206)"),
            ("Explod", "anim = F60 + (sysvar(1) > 5) + (sysvar(1) > 14)"),
            ("Explod", "anim = 1000"),
        ]);
        let named = states.named_effects();
        assert!(named.names(206) && named.names(207));
        assert!((60..=62).all(|number| named.names(number)));
        assert!(!named.names(63));
        assert!(!named.names(1000), "the character's own");
    }

    #[test]
    fn a_number_read_from_a_variable_names_any() {
        let states = states(&[("Explod", "anim = F var(50)")]);
        assert!(states.named_effects().names_any());
        assert!(states.named_effects().names(12345));
    }

    #[test]
    fn what_is_left_out_is_told_apart() {
        let left_out = states(&[("SuperPause", "time = 30"), ("GameMakeAnim", "pos = 0, 0")]);
        let named = left_out.named_effects();
        assert!(named.names_super_pause_default());
        assert!(named.names_game_animation_default());
        let written = states(&[("SuperPause", "anim = S30"), ("GameMakeAnim", "value = 12")]);
        let named = written.named_effects();
        assert!(!named.names_super_pause_default(), "the character's own");
        assert!(!named.names_game_animation_default());
        assert!(named.names(12) && !named.names(30));
    }
}
