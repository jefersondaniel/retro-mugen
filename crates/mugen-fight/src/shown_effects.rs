//! [`FightData::can_show_effect`]: which of the fight's own actions it can show.

use crate::dust::DUST_ACTION;
use crate::game_animation::DEFAULT_GAME_ANIMATION_ACTION;
use crate::state_controllers::SUPER_PAUSE_DEFAULT_ACTION;
use crate::FightData;

impl FightData<'_> {
    /// Whether the fight's effects action `number` (of `fightfx.air`) can show in this fight: the
    /// dust of landings and `MakeDust`, the sparks each character's `[Data]` gives its hits, and
    /// whatever its states' parameters name (see
    /// [`NamedEffects`](mugen_states::NamedEffects)), with what a parameter left out or out of
    /// range comes to. A number the fight's effects haven't, a negative one among them, shows
    /// nothing, so it makes nothing ready. A host makes these ready before the fight shows, so
    /// that the first frame of each is drawn on time; any other can't show.
    pub fn can_show_effect(&self, number: i32) -> bool {
        number == DUST_ACTION
            || self.characters.iter().any(|character| {
                let named = character.states.named_effects();
                named.names(number)
                    || number == character.constants.spark_number
                    || number == character.constants.guard_spark_number
                    || (number == SUPER_PAUSE_DEFAULT_ACTION && named.names_super_pause_default())
                    || (number == DEFAULT_GAME_ANIMATION_ACTION && named.names_game_animation_default())
            })
    }
}

#[cfg(test)]
mod tests {
    use mugen_animations::AnimationFile;
    use mugen_characters::{CharacterData, CharacterSize};
    use mugen_commands::CommandList;
    use mugen_geometry::Size;
    use mugen_stages::StageDefinition;
    use mugen_states::{StateFileCursor, StatesBuilder};
    use mugen_text::TextFile;

    use crate::{FightData, FightScreenDefinition};

    /// A character whose `-2` state has `controllers`, with the sparks of its `[Data]`.
    fn character(controllers: &[(&str, &str)], sparks: [i32; 2]) -> CharacterData {
        let mut file = String::from("[Statedef -2]\n");
        for (kind, parameters) in controllers {
            file.push_str(&format!(
                "[State -2, {kind}]\ntype = {kind}\ntrigger1 = 1\n{parameters}\n"
            ));
        }
        let mut builder = StatesBuilder::new(&CommandList::default());
        let mut cursor = StateFileCursor::new(TextFile::parse(&file), true);
        while !builder.advance(&mut cursor, 1).unwrap() {}
        let actions = AnimationFile::from_text(&TextFile::parse("[Begin Action 0]\n0,0, 0,0, 2\n"));
        let mut character =
            CharacterData::standing(Size::new(320, 240), CharacterSize::default(), actions, 320).unwrap();
        character.states = builder.finish();
        [character.constants.spark_number, character.constants.guard_spark_number] = sparks;
        character
    }

    fn can_show(characters: [&CharacterData; 2]) -> Vec<i32> {
        let stage = StageDefinition::from_text("stages/a.def", &TextFile::parse(""), mugen_text::NO_LANGUAGE);
        let fight_screen = FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(""));
        let data = FightData::versus(&stage, &fight_screen, characters, Size::new(640, 480));
        (0..=300).filter(|&number| data.can_show_effect(number)).collect()
    }

    #[test]
    fn what_either_side_names_with_its_sparks_and_the_dust() {
        let one = character(&[("Explod", "anim = Fifelse(teamside = 2, 207, 206)")], [2, 40]);
        let other = character(&[("HitDef", "attr = S, NA\nsparkno = 5\nguard.sparkno = S7")], [3, 41]);
        assert_eq!(can_show([&one, &other]), [2, 3, 5, 40, 41, 120, 206, 207]);
    }

    #[test]
    fn what_a_parameter_left_out_or_below_the_first_comes_to() {
        let left_out = character(&[("SuperPause", "time = 30"), ("GameMakeAnim", "pos = 0, 0")], [2, 40]);
        assert_eq!(can_show([&left_out, &left_out]), [0, 2, 40, 100, 120]);
        // A number below the first action shows nothing, so it makes nothing more ready.
        let below = character(&[("Explod", "anim = Fifelse(teamside = 2, -3, 30)")], [2, 40]);
        assert_eq!(can_show([&below, &below]), [2, 30, 40, 120]);
        let below = character(&[("GameMakeAnim", "value = ifelse(teamside = 2, -3, 30)")], [2, 40]);
        assert_eq!(can_show([&below, &below]), [2, 30, 40, 120]);
    }

    #[test]
    fn a_number_that_cant_be_bounded_can_be_any() {
        let open = character(&[("GameMakeAnim", "value = var(3)")], [2, 40]);
        let plain = character(&[], [2, 40]);
        assert_eq!(can_show([&plain, &open]).len(), 301);
    }
}
