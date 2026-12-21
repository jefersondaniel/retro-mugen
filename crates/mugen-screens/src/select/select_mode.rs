//! [`SelectMode`]: who chooses on the select screen, and who plays each side.

use crate::{
    ArcadeMatch, PadsGoingBack, PlayedBy, TeamChoice, TeamMenuTitle, TeamMode, SIMUL_MEMBERS, TEAM_MENU_ITEMS,
};

/// The first side, on the left: the home team's in versus-type modes.
const FIRST_SIDE: usize = 0;

/// `AILevel` of a side a person plays.
pub(crate) const PERSON_AI_LEVEL: i32 = 0;

/// Who chooses on the select screen, for which sides, and who plays them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SelectMode {
    /// Each side's player chooses their character, and either chooses the stage. People play
    /// both sides.
    Versus,
    /// The player on `side` chooses their character and plays it. The computer draws the other
    /// side's character and the stage, and plays that side.
    Arcade { side: usize },
    /// The player on `side` chooses a team and its characters for each side, then the stage. The
    /// computer plays both sides.
    Watch { side: usize },
    /// Each side's player chooses their team and its characters, and either chooses the stage.
    /// People play both sides; a Simul partner is the computer's.
    TeamVersus,
    /// The player on `side` chooses a team for their side and its characters, then how the
    /// computer's team on the other side fights. The computer draws that team's characters and
    /// plays them, and the player's Simul partner.
    TeamArcade { side: usize },
    /// The player on `side` picks their character, then the other person picks its partner with
    /// their own keys, and the two play them as a Simul team. Then the player on `side` chooses
    /// how the computer's team fights, as in team arcade.
    TeamCoop { side: usize },
    /// The player on `side` chooses a team for their side and its characters, then how the
    /// computer's team fights, then the stage. The computer draws its members at
    /// random, one after another, for one match without end.
    Survival { side: usize },
    /// The player on `side` picks their character and the other person its partner, as in team
    /// co-op, then the player on `side` chooses how the computer's team fights and the stage, as
    /// in survival.
    SurvivalCoop { side: usize },
    /// The player on `side` picks their character, then, with their own keys, the dummy's on the
    /// other side, then the stage. Each side is played with its own person's keys: the dummy's
    /// until training's menu says otherwise.
    Training { side: usize },
}

/// How the computer plays and chooses, from `mugen.cfg`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ComputerSettings {
    /// The level, from 1 to 8, the computer plays at: `[Options] Difficulty`, raised along
    /// `arcade.AIramp` in a run of the computer's characters alone.
    pub level: i32,
    /// The level in a run against the computer's teams of two or more, raised along
    /// `team.AIramp` instead. Every character the computer plays in the match, a person's Simul
    /// partner included, plays at the level of the computer's team.
    pub team_level: i32,
    /// `[Arcade] AI.RandomColor`: whether the computer's characters take a random palette rather
    /// than the first.
    pub random_palette: bool,
    /// Arcade mode's match: the opponent the computer plays and its stage. Without one, the
    /// computer draws its character and the stage from them all.
    pub arcade_match: Option<ArcadeMatch>,
}

impl SelectMode {
    /// What the select screen's title shows, by mode.
    pub fn title(self) -> &'static str {
        match self {
            SelectMode::Versus => "Versus Mode",
            SelectMode::Arcade { .. } => "Arcade",
            SelectMode::Watch { .. } => "Watch Mode",
            SelectMode::TeamVersus => "Team Versus",
            SelectMode::TeamArcade { .. } => "Team Arcade",
            SelectMode::TeamCoop { .. } => "Team Cooperative",
            SelectMode::Survival { .. } => "Survival",
            SelectMode::SurvivalCoop { .. } => "Survival Cooperative",
            SelectMode::Training { .. } => "Training Mode",
        }
    }

    /// The side the people play against a run of the computer's teams: arcade mode's, team
    /// arcade's and team co-op's.
    pub fn arcade_side(self) -> Option<usize> {
        match self {
            SelectMode::Arcade { side } | SelectMode::TeamArcade { side } | SelectMode::TeamCoop { side } => Some(side),
            SelectMode::Versus
            | SelectMode::Watch { .. }
            | SelectMode::TeamVersus
            | SelectMode::Survival { .. }
            | SelectMode::SurvivalCoop { .. }
            | SelectMode::Training { .. } => None,
        }
    }

    /// The side of the person who practises in training, the dummy being on the other.
    pub fn training_side(self) -> Option<usize> {
        match self {
            SelectMode::Training { side } => Some(side),
            _ => None,
        }
    }

    /// The side the people play in survival and survival co-op.
    pub fn survival_side(self) -> Option<usize> {
        match self {
            SelectMode::Survival { side } | SelectMode::SurvivalCoop { side } => Some(side),
            _ => None,
        }
    }

    /// The side, and player, that leads a mode where the other person picks the partner and
    /// plays it: team co-op and survival co-op. Its player picks first.
    pub(crate) fn cooperative_side(self) -> Option<usize> {
        match self {
            SelectMode::TeamCoop { side } | SelectMode::SurvivalCoop { side } => Some(side),
            _ => None,
        }
    }

    /// Whose pad's East goes back from the mode's select screen, and from the versus screen
    /// before its fights: any pad's, but where two people play one side, in team co-op and
    /// survival co-op, only the pad of the one who leads it.
    pub fn pads_going_back(self) -> PadsGoingBack {
        match self.cooperative_side() {
            Some(player) => PadsGoingBack::OnlyOf { player },
            None => PadsGoingBack::Any,
        }
    }

    /// The player whose input chooses `side`'s characters, or `None` when the computer does. In
    /// team co-op, the first character's: the other person picks its partner.
    pub fn chooser(self, side: usize) -> Option<usize> {
        match self {
            SelectMode::Versus | SelectMode::TeamVersus => Some(side),
            SelectMode::Arcade { side: person }
            | SelectMode::TeamArcade { side: person }
            | SelectMode::TeamCoop { side: person }
            | SelectMode::Survival { side: person }
            | SelectMode::SurvivalCoop { side: person } => (side == person).then_some(person),
            SelectMode::Watch { side: person } | SelectMode::Training { side: person } => Some(person),
        }
    }

    /// The player whose input picks `side`'s character at `index`, in the order its team picks:
    /// the side's chooser's, but for a co-op partner, the other person's.
    pub fn picker(self, side: usize, index: usize) -> Option<usize> {
        match self.cooperative_side() {
            Some(person) if side == person && index > 0 => Some(1 - person),
            _ => self.chooser(side),
        }
    }

    /// The player whose input chooses how `side`'s team fights on its team menu, or `None` when
    /// it has none. In team arcade and team co-op, the player on the mode's side chooses for the
    /// computer's team too; team co-op's own team is always Simul.
    pub(crate) fn team_chooser(self, side: usize) -> Option<usize> {
        match self {
            SelectMode::Versus | SelectMode::Arcade { .. } | SelectMode::Training { .. } => None,
            SelectMode::TeamVersus | SelectMode::Watch { .. } => self.chooser(side),
            SelectMode::TeamArcade { side: person } | SelectMode::Survival { side: person } => Some(person),
            SelectMode::TeamCoop { side: person } | SelectMode::SurvivalCoop { side: person } => {
                (side != person).then_some(person)
            }
        }
    }

    /// The title `side`'s team menu shows: the enemy's on the computer's side, whose menu the
    /// other side's player chooses, and in watch mode, where the computer plays both sides, on
    /// the second side whoever chose the mode; else the side's own. Ikemen-GO shows the enemy's
    /// title on the second side while the computer plays it, the person being on the first;
    /// here a person may play either side, so it goes on the computer's.
    pub(crate) fn team_menu_title(self, side: usize) -> TeamMenuTitle {
        let enemy = match self {
            SelectMode::Watch { .. } => side != FIRST_SIDE,
            _ => self.team_chooser(side) != Some(side),
        };
        if enemy {
            TeamMenuTitle::EnemyTeam
        } else {
            TeamMenuTitle::OwnTeam
        }
    }

    /// The team `side` fights as when it has no team menu: a co-op mode's two people as Simul,
    /// else one character alone.
    pub(crate) fn fixed_team(self, side: usize) -> TeamChoice {
        match self.cooperative_side() {
            Some(person) if side == person => TeamChoice {
                mode: TeamMode::Simul,
                character_count: SIMUL_MEMBERS,
            },
            _ => TeamChoice::SINGLE,
        }
    }

    /// The sides in the order they are chosen. In team arcade and team co-op the player's own side
    /// comes first; in watch mode the first side, whoever chose the mode, as its readme says.
    pub(crate) fn sides_in_order(self) -> [usize; 2] {
        match self {
            SelectMode::Versus | SelectMode::TeamVersus | SelectMode::Arcade { .. } | SelectMode::Watch { .. } => {
                [0, 1]
            }
            SelectMode::TeamArcade { side }
            | SelectMode::TeamCoop { side }
            | SelectMode::Survival { side }
            | SelectMode::SurvivalCoop { side }
            | SelectMode::Training { side } => [side, 1 - side],
        }
    }

    /// Whether the mode has team menus, and the item they start on until one is confirmed: the
    /// first, in every mode, as in Ikemen-GO.
    pub(crate) fn first_team_item(self) -> Option<TeamMode> {
        match self {
            SelectMode::TeamVersus
            | SelectMode::TeamArcade { .. }
            | SelectMode::TeamCoop { .. }
            | SelectMode::Watch { .. }
            | SelectMode::Survival { .. }
            | SelectMode::SurvivalCoop { .. } => Some(TEAM_MENU_ITEMS[0]),
            SelectMode::Versus | SelectMode::Arcade { .. } | SelectMode::Training { .. } => None,
        }
    }

    /// Whether a person chooses the stage. Against the computer's run the match is on its
    /// opponent's; survival's is chosen once for the whole run.
    pub(crate) fn chooses_stage(self) -> bool {
        self.arcade_side().is_none()
    }

    /// Who plays the character `side`'s team of `mode` picked at `index`, with the computer at
    /// `level`: the side's person, but for the sides the computer plays and a person's Simul
    /// partner, whom the computer plays. A co-op partner is played by the person who
    /// picked it.
    pub fn played_by(self, side: usize, index: usize, mode: TeamMode, level: i32) -> PlayedBy {
        let computer = PlayedBy::Computer { level };
        let partner = mode == TeamMode::Simul && index > 0;
        match self {
            SelectMode::Versus | SelectMode::TeamVersus if !partner => PlayedBy::Person { input: side },
            SelectMode::Training { .. } => PlayedBy::Person { input: side },
            SelectMode::Arcade { side: person }
            | SelectMode::TeamArcade { side: person }
            | SelectMode::Survival { side: person }
                if side == person && !partner =>
            {
                PlayedBy::Person { input: person }
            }
            SelectMode::TeamCoop { .. } | SelectMode::SurvivalCoop { .. } => match self.picker(side, index) {
                Some(input) => PlayedBy::Person { input },
                None => computer,
            },
            SelectMode::Versus
            | SelectMode::TeamVersus
            | SelectMode::Arcade { .. }
            | SelectMode::TeamArcade { .. }
            | SelectMode::Survival { .. }
            | SelectMode::Watch { .. } => computer,
        }
    }

    /// The side `IsHomeTeam` answers 1 for: the computer's against the people's run, in arcade
    /// mode, team arcade, team co-op, survival and survival co-op; else the first side, as in
    /// Ikemen-GO.
    pub fn home_side(self) -> usize {
        match self {
            SelectMode::Versus | SelectMode::TeamVersus | SelectMode::Watch { .. } | SelectMode::Training { .. } => {
                FIRST_SIDE
            }
            SelectMode::Arcade { side }
            | SelectMode::TeamArcade { side }
            | SelectMode::TeamCoop { side }
            | SelectMode::Survival { side }
            | SelectMode::SurvivalCoop { side } => 1 - side,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ai_levels(mode: SelectMode, level: i32) -> [i32; 2] {
        [0, 1].map(|side| mode.played_by(side, 0, TeamMode::Single, level).ai_level())
    }

    #[test]
    fn the_computer_plays_the_sides_no_person_does() {
        assert_eq!(ai_levels(SelectMode::Versus, 4), [0, 0]);
        assert_eq!(ai_levels(SelectMode::Arcade { side: 0 }, 4), [0, 4]);
        assert_eq!(ai_levels(SelectMode::Arcade { side: 1 }, 6), [6, 0]);
        assert_eq!(ai_levels(SelectMode::Watch { side: 1 }, 8), [8, 8]);
        assert_eq!(
            SelectMode::Versus.played_by(1, 0, TeamMode::Single, 4),
            PlayedBy::Person { input: 1 }
        );
    }

    #[test]
    fn a_persons_simul_partner_is_the_computers_and_turns_members_are_theirs() {
        let mode = SelectMode::TeamVersus;
        assert_eq!(mode.played_by(1, 0, TeamMode::Simul, 5), PlayedBy::Person { input: 1 });
        assert_eq!(
            mode.played_by(1, 1, TeamMode::Simul, 5),
            PlayedBy::Computer { level: 5 }
        );
        assert_eq!(mode.played_by(0, 2, TeamMode::Turns, 5), PlayedBy::Person { input: 0 });
        assert_eq!(mode.title(), "Team Versus");
        for side in [0, 1] {
            for mode in [
                SelectMode::TeamVersus,
                SelectMode::TeamArcade { side },
                SelectMode::TeamCoop { side },
                SelectMode::Watch { side },
                SelectMode::Survival { side },
                SelectMode::SurvivalCoop { side },
            ] {
                assert_eq!(mode.first_team_item(), Some(TeamMode::Single), "{mode:?}");
            }
        }
        assert_eq!(SelectMode::Versus.first_team_item(), None);
    }

    #[test]
    fn the_computer_is_the_home_team_in_arcade() {
        assert_eq!(SelectMode::Versus.home_side(), 0);
        assert_eq!(SelectMode::Arcade { side: 0 }.home_side(), 1);
        assert_eq!(SelectMode::Arcade { side: 1 }.home_side(), 0);
        assert_eq!(SelectMode::Watch { side: 1 }.home_side(), 0);
    }

    #[test]
    fn one_player_chooses_both_sides_in_watch_mode() {
        let watch = SelectMode::Watch { side: 1 };
        assert_eq!([watch.chooser(0), watch.chooser(1)], [Some(1), Some(1)]);
        assert_eq!(watch.sides_in_order(), [0, 1], "the first side first, whoever chose");
        assert_eq!(SelectMode::Watch { side: 0 }.sides_in_order(), [0, 1]);
        let arcade = SelectMode::Arcade { side: 1 };
        assert_eq!([arcade.chooser(0), arcade.chooser(1)], [None, Some(1)]);
    }

    #[test]
    fn the_enemys_title_is_on_the_computers_side_and_in_watch_mode_on_the_second() {
        use TeamMenuTitle::{EnemyTeam, OwnTeam};
        let titles = |mode: SelectMode| [0, 1].map(|side| mode.team_menu_title(side));
        for chooser in [0, 1] {
            assert_eq!(
                titles(SelectMode::Watch { side: chooser }),
                [OwnTeam, EnemyTeam],
                "whoever chose watch mode"
            );
        }
        assert_eq!(titles(SelectMode::TeamVersus), [OwnTeam, OwnTeam]);
        assert_eq!(titles(SelectMode::TeamArcade { side: 0 }), [OwnTeam, EnemyTeam]);
        assert_eq!(titles(SelectMode::TeamArcade { side: 1 }), [EnemyTeam, OwnTeam]);
        assert_eq!(titles(SelectMode::Survival { side: 1 })[0], EnemyTeam);
        assert_eq!(titles(SelectMode::TeamCoop { side: 0 })[1], EnemyTeam);
    }

    #[test]
    fn team_arcade_chooses_both_teams_menus_and_the_computer_plays_the_other_side() {
        let mode = SelectMode::TeamArcade { side: 1 };
        assert_eq!(mode.title(), "Team Arcade");
        assert_eq!([mode.chooser(0), mode.chooser(1)], [None, Some(1)]);
        assert_eq!([mode.team_chooser(0), mode.team_chooser(1)], [Some(1), Some(1)]);
        assert_eq!(mode.first_team_item(), Some(TeamMode::Single));
        assert!(!mode.chooses_stage());
        assert_eq!(mode.home_side(), 0, "the computer's side");
        assert_eq!(mode.played_by(1, 0, TeamMode::Simul, 5), PlayedBy::Person { input: 1 });
        assert_eq!(
            mode.played_by(1, 1, TeamMode::Simul, 5),
            PlayedBy::Computer { level: 5 }
        );
        assert_eq!(mode.played_by(1, 2, TeamMode::Turns, 5), PlayedBy::Person { input: 1 });
        assert_eq!(
            mode.played_by(0, 0, TeamMode::Turns, 5),
            PlayedBy::Computer { level: 5 }
        );
    }

    #[test]
    fn only_the_coop_modes_keep_east_for_the_pad_of_whoever_chose_them() {
        for side in [0, 1] {
            let only_the_chooser = PadsGoingBack::OnlyOf { player: side };
            assert_eq!(SelectMode::TeamCoop { side }.pads_going_back(), only_the_chooser);
            assert_eq!(SelectMode::SurvivalCoop { side }.pads_going_back(), only_the_chooser);
            for mode in [
                SelectMode::Versus,
                SelectMode::TeamVersus,
                SelectMode::Arcade { side },
                SelectMode::TeamArcade { side },
                SelectMode::Survival { side },
                SelectMode::Watch { side },
                SelectMode::Training { side },
            ] {
                assert_eq!(mode.pads_going_back(), PadsGoingBack::Any, "{mode:?}");
            }
        }
    }

    #[test]
    fn team_coop_partner_is_picked_and_played_by_the_other_person() {
        let mode = SelectMode::TeamCoop { side: 0 };
        assert_eq!(mode.title(), "Team Cooperative");
        assert_eq!(
            [mode.picker(0, 0), mode.picker(0, 1), mode.picker(1, 0)],
            [Some(0), Some(1), None]
        );
        assert_eq!(mode.team_chooser(0), None, "always Simul");
        assert_eq!(mode.fixed_team(0).mode, TeamMode::Simul);
        assert_eq!(
            mode.team_chooser(1),
            Some(0),
            "the opponents' menu is the first player's"
        );
        assert_eq!(mode.played_by(0, 1, TeamMode::Simul, 5), PlayedBy::Person { input: 1 });
        assert_eq!(
            mode.played_by(1, 1, TeamMode::Simul, 5),
            PlayedBy::Computer { level: 5 }
        );
        assert_eq!(mode.home_side(), 1);
        assert_eq!(mode.arcade_side(), Some(0));
    }

    #[test]
    fn survival_chooses_both_menus_and_the_stage_and_the_computer_plays_its_team() {
        let mode = SelectMode::Survival { side: 1 };
        assert_eq!(mode.title(), "Survival");
        assert_eq!([mode.chooser(0), mode.chooser(1)], [None, Some(1)]);
        assert_eq!([mode.team_chooser(0), mode.team_chooser(1)], [Some(1), Some(1)]);
        assert_eq!(mode.first_team_item(), Some(TeamMode::Single));
        assert_eq!(mode.home_side(), 0, "the computer's side");
        assert_eq!(SelectMode::SurvivalCoop { side: 0 }.home_side(), 1);
        assert!(mode.chooses_stage());
        assert_eq!((mode.arcade_side(), mode.survival_side()), (None, Some(1)));
        assert_eq!(mode.played_by(1, 0, TeamMode::Turns, 3), PlayedBy::Person { input: 1 });
        assert_eq!(
            mode.played_by(1, 1, TeamMode::Simul, 3),
            PlayedBy::Computer { level: 3 }
        );
        assert_eq!(
            mode.played_by(0, 1, TeamMode::Simul, 3),
            PlayedBy::Computer { level: 3 }
        );
    }

    #[test]
    fn training_picks_both_characters_with_the_choosers_keys_and_the_stage() {
        let mode = SelectMode::Training { side: 1 };
        assert_eq!(mode.title(), "Training Mode");
        assert_eq!([mode.chooser(0), mode.chooser(1)], [Some(1), Some(1)]);
        assert_eq!(mode.sides_in_order(), [1, 0], "their own first, then the dummy's");
        assert_eq!(
            [mode.team_chooser(0), mode.team_chooser(1)],
            [None, None],
            "no team menu"
        );
        assert_eq!(mode.first_team_item(), None);
        assert_eq!(mode.fixed_team(0), TeamChoice::SINGLE);
        assert!(mode.chooses_stage());
        assert_eq!(
            [0, 1].map(|side| mode.played_by(side, 0, TeamMode::Single, 4)),
            [PlayedBy::Person { input: 0 }, PlayedBy::Person { input: 1 }],
            "the dummy on the other person's keys"
        );
        assert_eq!(mode.home_side(), 0);
        assert_eq!(mode.training_side(), Some(1));
        assert_eq!((mode.arcade_side(), mode.survival_side()), (None, None));
    }

    #[test]
    fn survival_coop_is_two_people_as_simul() {
        let mode = SelectMode::SurvivalCoop { side: 0 };
        assert_eq!(mode.title(), "Survival Cooperative");
        assert_eq!([mode.picker(0, 0), mode.picker(0, 1)], [Some(0), Some(1)]);
        assert_eq!([mode.team_chooser(0), mode.team_chooser(1)], [None, Some(0)]);
        assert_eq!(mode.fixed_team(0).mode, TeamMode::Simul);
        assert_eq!(mode.played_by(0, 1, TeamMode::Simul, 3), PlayedBy::Person { input: 1 });
        assert_eq!(
            mode.played_by(1, 0, TeamMode::Single, 3),
            PlayedBy::Computer { level: 3 }
        );
        assert!(mode.chooses_stage());
    }
}
