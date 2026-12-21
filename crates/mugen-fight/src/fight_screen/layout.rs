//! [`FightScreenLayout`]: which of `fight.def`'s layouts a side's life bars, faces and names
//! follow, and [`LayoutParts`], what each layout holds.

use mugen_text::{TextFile, TextSection};

use super::{FightScreenFace, FightScreenName, FightScreenTeammates, LifeBar};
use crate::{Teams, MOST_ROOT_PLAYERS, SIDE_COUNT};

/// The keys of the player numbered `player_number`, from 1, start with this: `p1`, `p3`.
pub(crate) fn player_keys(player_number: usize) -> String {
    format!("p{player_number}")
}

/// Which sections a side's life bars, faces and names are read from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FightScreenLayout {
    /// `[Lifebar]`, `[Face]` and `[Name]`: a side of one.
    Single,
    /// `[Simul Lifebar]`, `[Simul Face]` and `[Simul Name]`: a side with a partner, whose
    /// leader shows as `pN` and partner as `pN+2`.
    Simul,
    /// `[Turns Lifebar]`, `[Turns Face]` and `[Turns Name]`: a side that fights in turns, which
    /// also shows its other members in a row of teammates.
    Turns,
}

impl FightScreenLayout {
    pub const ALL: [Self; 3] = [Self::Single, Self::Simul, Self::Turns];

    /// How many of its players, from `p1`, it draws: `p1` to `p4` in Simul, else `p1` and `p2`.
    pub fn players_shown(self) -> usize {
        match self {
            Self::Simul => MOST_ROOT_PLAYERS,
            Self::Single | Self::Turns => SIDE_COUNT,
        }
    }

    /// The layout `side` of `teams` follows, chosen for each side on its own: Simul when it has a
    /// partner, else Turns when its team has two members or more, else the plain one.
    pub fn of(teams: &Teams, side: usize) -> Self {
        if teams.count_on(side) > 1 {
            Self::Simul
        } else if teams.fights_in_turns(side) {
            Self::Turns
        } else {
            Self::Single
        }
    }

    /// The layout of each side of `teams`.
    pub fn of_each_side(teams: &Teams) -> [Self; SIDE_COUNT] {
        std::array::from_fn(|side| Self::of(teams, side))
    }

    /// The sections of its life bars, faces and names.
    fn sections(self) -> LayoutSections {
        match self {
            Self::Single => LayoutSections {
                life_bars: "Lifebar",
                faces: "Face",
                names: "Name",
            },
            Self::Simul => LayoutSections {
                life_bars: "Simul Lifebar",
                faces: "Simul Face",
                names: "Simul Name",
            },
            Self::Turns => LayoutSections {
                life_bars: "Turns Lifebar",
                faces: "Turns Face",
                names: "Turns Name",
            },
        }
    }
}

/// The names of a layout's sections.
struct LayoutSections {
    life_bars: &'static str,
    faces: &'static str,
    names: &'static str,
}

/// One layout's life bars, faces and names, by player number from 1: `[0]` is `p1`. Every
/// section is read for `p1` to `p4`; only Simul draws `p3` and `p4`.
#[derive(Clone, PartialEq, Debug)]
pub struct LayoutParts {
    pub life_bars: [LifeBar; MOST_ROOT_PLAYERS],
    pub faces: [FightScreenFace; MOST_ROOT_PLAYERS],
    pub names: [FightScreenName; MOST_ROOT_PLAYERS],
}

impl LayoutParts {
    /// Reads `layout`'s sections of `text`, each `[<language>.<name>]` in place of `[<name>]` when
    /// the file has it. A team layout's section that the file doesn't have is
    /// read from the plain one.
    pub(crate) fn from_text(text: &TextFile, language: &str, layout: FightScreenLayout) -> Self {
        let plain = FightScreenLayout::Single.sections();
        let wanted = layout.sections();
        let section = |name: &str, plain: &str| {
            text.localized_section(name, language)
                .unwrap_or_else(|| text.localized_section_or_empty(plain, language))
        };
        let life_bars = section(wanted.life_bars, plain.life_bars);
        let faces = section(wanted.faces, plain.faces);
        let names = section(wanted.names, plain.names);
        let numbers: [usize; MOST_ROOT_PLAYERS] = std::array::from_fn(|index| index + 1);
        Self {
            life_bars: numbers.map(|number| LifeBar::from_section(life_bars, &player_keys(number))),
            faces: numbers.map(|number| FightScreenFace::from_section(faces, number)),
            names: numbers.map(|number| FightScreenName::from_section(names, &player_keys(number))),
        }
    }
}

/// Reads the rows of teammates of `[Turns Face]`, or of `[Face]` when the file hasn't one.
pub(crate) fn read_teammates(text: &TextFile, language: &str) -> [FightScreenTeammates; SIDE_COUNT] {
    let names = FightScreenLayout::Turns.sections();
    let section: &TextSection = text
        .localized_section(names.faces, language)
        .unwrap_or_else(|| text.localized_section_or_empty(FightScreenLayout::Single.sections().faces, language));
    std::array::from_fn(|side| FightScreenTeammates::from_section(section, &player_keys(side + 1)))
}

crate::digest_variants!(FightScreenLayout {
    Single => 0,
    Simul => 1,
    Turns => 2,
});

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Controller, RootPlayer, TeamMember};

    fn member(character: usize) -> TeamMember {
        TeamMember {
            character,
            palette_number: 1,
            controller: Controller::Computer { level: 4 },
        }
    }

    fn with_partner(side: usize) -> Teams {
        let mut roots = vec![RootPlayer::alone_on(0), RootPlayer::alone_on(1)];
        roots.insert(
            side + 1,
            RootPlayer::partner_on(side, 2, Controller::Computer { level: 4 }),
        );
        Teams::new(&roots)
    }

    #[test]
    fn each_side_follows_its_own_layout() {
        use FightScreenLayout::{Simul, Single, Turns};
        assert_eq!(FightScreenLayout::of_each_side(&Teams::versus()), [Single, Single]);
        assert_eq!(FightScreenLayout::of_each_side(&with_partner(0)), [Simul, Single]);
        assert_eq!(FightScreenLayout::of_each_side(&with_partner(1)), [Single, Simul]);
        let turns = Teams::versus().with_turns(1, &[member(2), member(3)]);
        assert_eq!(FightScreenLayout::of_each_side(&turns), [Single, Turns]);
        let simul_against_turns = with_partner(0).with_turns(1, &[member(3), member(4), member(5)]);
        assert_eq!(FightScreenLayout::of_each_side(&simul_against_turns), [Simul, Turns]);
        let both_in_turns = turns.with_turns(0, &[member(4), member(5)]);
        assert_eq!(FightScreenLayout::of_each_side(&both_in_turns), [Turns, Turns]);
    }
}
