//! [`SelectedTeam`]: the characters a side chose, how they fight, and who plays each.

use crate::SelectedCharacter;

/// The most characters a team can pick: four, in Turns.
pub const MOST_TEAM_MEMBERS: usize = 4;
/// How many characters a team of two at once picks.
pub const SIMUL_MEMBERS: usize = 2;
/// The fewest characters a team that fights in turns picks.
pub const FEWEST_TURNS_MEMBERS: usize = 2;

/// How a side's team fights, as its team menu's items name it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TeamMode {
    /// One character.
    Single,
    /// Two characters at once, the second its leader's partner.
    Simul,
    /// Two to four characters, one at a time, the next coming in after a round lost.
    Turns,
}

/// Who plays a character a team picked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlayedBy {
    /// A person, with the buttons of `input`: 0 for the first player's keys, 1 for the second's.
    Person { input: usize },
    /// The computer, at an `AILevel` from 1 to 8.
    Computer { level: i32 },
}

impl PlayedBy {
    /// What `AILevel` answers: 0 for a person.
    pub fn ai_level(self) -> i32 {
        match self {
            PlayedBy::Person { .. } => crate::select::PERSON_AI_LEVEL,
            PlayedBy::Computer { level } => level,
        }
    }
}

/// One character a team picked: in Simul, the leader or its partner; in Turns, each member.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SelectedMember {
    pub character: SelectedCharacter,
    pub played_by: PlayedBy,
}

/// A side's team: how it fights and what it picked, in the order picked. It stays a plain copy,
/// whatever its size.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SelectedTeam {
    pub mode: TeamMode,
    /// Past `count`, a copy of the first, which means nothing.
    members: [SelectedMember; MOST_TEAM_MEMBERS],
    count: usize,
}

impl SelectedTeam {
    /// A team of `members`, in the order picked: one for Single, two for Simul, two to four for
    /// Turns.
    pub fn new(mode: TeamMode, members: &[SelectedMember]) -> Self {
        let counts = match mode {
            TeamMode::Single => 1..=1,
            TeamMode::Simul => SIMUL_MEMBERS..=SIMUL_MEMBERS,
            TeamMode::Turns => FEWEST_TURNS_MEMBERS..=MOST_TEAM_MEMBERS,
        };
        assert!(counts.contains(&members.len()), "{mode:?} picks {counts:?} characters");
        let mut all = [members[0]; MOST_TEAM_MEMBERS];
        all[..members.len()].copy_from_slice(members);
        Self {
            mode,
            members: all,
            count: members.len(),
        }
    }

    /// One character alone.
    pub fn single(member: SelectedMember) -> Self {
        Self::new(TeamMode::Single, &[member])
    }

    pub fn members(&self) -> &[SelectedMember] {
        &self.members[..self.count]
    }

    /// The first picked: the one alone, Simul's leader, or the member that fights first in Turns.
    pub fn leader(&self) -> SelectedMember {
        self.members[0]
    }

    /// Has the computer play the characters it plays at `level`.
    pub fn play_computers_at(&mut self, level: i32) {
        for member in &mut self.members {
            if let PlayedBy::Computer { .. } = member.played_by {
                member.played_by = PlayedBy::Computer { level };
            }
        }
    }

    /// The same team with its members in `order`, each given by its index now.
    pub fn in_order(&self, order: &[usize]) -> Self {
        assert_eq!(order.len(), self.count, "every member once");
        let mut ordered = *self;
        for (index, &from) in order.iter().enumerate() {
            ordered.members[index] = self.members[from];
        }
        ordered
    }

    /// The characters the versus screen shows: every member, whatever the team's mode, as
    /// Ikemen-GO names each of a side's characters there.
    pub fn versus_members(&self) -> &[SelectedMember] {
        self.members()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CharacterReference;

    fn member(character: usize, played_by: PlayedBy) -> SelectedMember {
        SelectedMember {
            character: SelectedCharacter {
                reference: CharacterReference(character),
                palette: 0,
            },
            played_by,
        }
    }

    #[test]
    fn a_turned_team_keeps_its_new_order_and_its_computers_take_the_next_level() {
        let person = PlayedBy::Person { input: 0 };
        let mut team = SelectedTeam::new(
            TeamMode::Turns,
            &[
                member(0, person),
                member(1, person),
                member(2, PlayedBy::Computer { level: 4 }),
            ],
        );
        team = team.in_order(&[1, 2, 0]);
        let characters: Vec<usize> = team
            .members()
            .iter()
            .map(|member| member.character.reference.0)
            .collect();
        assert_eq!(characters, [1, 2, 0]);
        assert_eq!(
            team.leader().character.reference,
            CharacterReference(1),
            "whose ending plays"
        );
        team.play_computers_at(6);
        let played_by: Vec<PlayedBy> = team.members().iter().map(|member| member.played_by).collect();
        assert_eq!(played_by, [person, PlayedBy::Computer { level: 6 }, person]);
    }

    #[test]
    fn the_versus_screen_shows_every_member_whatever_the_mode() {
        let person = PlayedBy::Person { input: 0 };
        let computer = PlayedBy::Computer { level: 4 };
        let single = SelectedTeam::single(member(0, person));
        assert_eq!(single.versus_members(), [member(0, person)]);
        let simul = SelectedTeam::new(TeamMode::Simul, &[member(0, person), member(1, computer)]);
        assert_eq!(simul.versus_members(), simul.members());
        let turns = SelectedTeam::new(
            TeamMode::Turns,
            &[member(2, person), member(0, person), member(1, person)],
        );
        assert_eq!(turns.versus_members().len(), 3);
    }
}
