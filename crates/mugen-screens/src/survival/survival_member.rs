//! [`SurvivalMember`]: one member of survival's computer team, drawn at random.

use mugen_random::Random;

use crate::select::{self, PaletteReservations};
use crate::{CharacterReference, SelectData, SelectedCharacter, SurvivalRoster, TeamChoice, TeamMode, SIMUL_MEMBERS};

/// One member of survival's computer team: one character, or, when the computer's team fights
/// as Simul, a pair fighting at the same time. Survival's computer side is an endless stream of
/// turns, as the 1.1 documentation's `TeamMode` says; a pair is one of its turns.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SurvivalMember {
    characters: [SelectedCharacter; SIMUL_MEMBERS],
    count: usize,
}

impl SurvivalMember {
    /// A member of `characters`, which are one or a pair: past [`SIMUL_MEMBERS`], the rest are
    /// left out. There must be at least one.
    pub fn new(characters: &[SelectedCharacter]) -> Self {
        let count = characters.len().clamp(1, SIMUL_MEMBERS);
        let mut kept = [characters[0]; SIMUL_MEMBERS];
        kept[..count].copy_from_slice(&characters[..count]);
        Self {
            characters: kept,
            count,
        }
    }

    /// Its characters, its leader's first.
    pub fn characters(&self) -> &[SelectedCharacter] {
        &self.characters[..self.count]
    }
}

/// The next member of survival's computer team of `team`, drawn from `roster`: one character, or
/// a Simul pair of two while the roster has two. Each takes the first palette or, with
/// `random_palette`, a random one, and never one a character in `on_screen` shows with.
pub fn draw_survival_member(
    data: &SelectData,
    roster: &mut SurvivalRoster,
    team: TeamChoice,
    random_palette: bool,
    on_screen: &[SelectedCharacter],
    random: &mut Random,
) -> SurvivalMember {
    let count = match team.mode {
        TeamMode::Simul => team.character_count.clamp(1, SIMUL_MEMBERS),
        TeamMode::Single | TeamMode::Turns => 1,
    };
    let mut palettes = PaletteReservations::default();
    for character in on_screen {
        let existing = data.characters[character.reference.0].palettes;
        palettes.reserve(character.reference, existing, character.palette);
    }
    let mut drawn = [SelectedCharacter {
        reference: CharacterReference(0),
        palette: 0,
    }; SIMUL_MEMBERS];
    let mut taken = [CharacterReference(0); SIMUL_MEMBERS];
    for place in 0..count {
        let reference = roster
            .draw(data, &taken[..place], random)
            .expect("survival has characters to draw from");
        taken[place] = reference;
        let existing = data.characters[reference.0].palettes;
        let wanted = if random_palette {
            select::random_palette(existing, random)
        } else {
            0
        };
        drawn[place] = SelectedCharacter {
            reference,
            palette: palettes.reserve(reference, existing, wanted),
        };
    }
    SurvivalMember::new(&drawn[..count])
}

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;
    use crate::{SelectCharacter, SelectFile, SelectStage};

    /// Three characters of order 1 and one of order 2, each with two palettes.
    fn data() -> SelectData {
        let file = SelectFile::from_text(
            &TextFile::parse("[Characters]\na\nb\nc\nboss, order=2\n"),
            mugen_text::NO_LANGUAGE,
        );
        let characters = file
            .character_lines()
            .map(|line| {
                let text = "[Files]\nsprite = a.sff\npal1 = a.act\npal2 = b.act\n";
                SelectCharacter::from_text(&line.definition_path, &TextFile::parse(text), mugen_text::NO_LANGUAGE)
            })
            .collect();
        let start = SelectStage::from_text("stages/start.def", &TextFile::parse(""), mugen_text::NO_LANGUAGE);
        SelectData::new(4, 4, &file, characters, Vec::new(), Vec::new(), start)
    }

    fn character(reference: usize, palette: u8) -> SelectedCharacter {
        SelectedCharacter {
            reference: CharacterReference(reference),
            palette,
        }
    }

    #[test]
    fn a_member_is_one_character_or_a_simul_pair() {
        assert_eq!(SurvivalMember::new(&[character(1, 0)]).characters(), [character(1, 0)]);
        let pair = [character(1, 0), character(2, 1)];
        assert_eq!(SurvivalMember::new(&pair).characters(), pair);
        let three = [character(1, 0), character(2, 1), character(0, 0)];
        assert_eq!(SurvivalMember::new(&three).characters(), pair, "a pair at most");
    }

    #[test]
    fn members_are_drawn_from_order_1_one_or_a_pair_by_the_teams_mode() {
        let data = data();
        let mut roster = SurvivalRoster::new(&data);
        let mut random = Random::new(77);
        let single = TeamChoice::SINGLE;
        let simul = TeamChoice {
            mode: TeamMode::Simul,
            character_count: 2,
        };
        let turns = TeamChoice {
            mode: TeamMode::Turns,
            character_count: 3,
        };
        let mut seen = std::collections::HashSet::new();
        for _ in 0..60 {
            let member = draw_survival_member(&data, &mut roster, single, false, &[], &mut random);
            let [drawn] = member.characters() else {
                panic!("one character: {member:?}");
            };
            assert!(drawn.reference.0 < 3, "order 1 alone");
            seen.insert(drawn.reference);
            assert_eq!(
                draw_survival_member(&data, &mut roster, turns, false, &[], &mut random)
                    .characters()
                    .len(),
                1
            );
            let pair = draw_survival_member(&data, &mut roster, simul, false, &[], &mut random);
            let [first, second] = pair.characters() else {
                panic!("a pair: {pair:?}");
            };
            assert_ne!(first.reference, second.reference);
        }
        assert_eq!(seen.len(), 3, "each of order 1 comes, the person's own included");
    }

    #[test]
    fn a_member_keeps_clear_of_the_palettes_on_screen() {
        let data = data();
        let mut roster = SurvivalRoster::new(&data);
        let mut random = Random::new(3);
        let on_screen = [character(0, 0), character(1, 0), character(2, 0)];
        for _ in 0..20 {
            let member = draw_survival_member(&data, &mut roster, TeamChoice::SINGLE, false, &on_screen, &mut random);
            assert_eq!(member.characters()[0].palette, 1, "the first palette is shown already");
        }
    }
}
