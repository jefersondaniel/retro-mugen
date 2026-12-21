//! Who fights: the two sides, the players that fight for them from the start, which person or
//! computer plays each, and which of the fight's characters each is.
//!
//! A side's team has one or more members, and each of the players that fight for it from the
//! start, its root players, is one of them. Root players are kept in the order they are made:
//! the first side's, then the second side's. In a fight of one against one that is P1, then P2.
//!
//! A team of two or more members fights in turns: one member at a time, in its side's one root
//! slot, the next coming in after a round the side didn't win.
//!
//! Survival's computer team is an endless one: it is given its members as the match goes on, and
//! keeps their characters in [`ENDLESS_SEATS`] seats of the fight's characters, taken in turn.

use mugen_expressions::TeamMode;

use crate::{Player, TeamProgress, ENDLESS_SEATS};

/// How many sides a fight has, and so how many of each bar.
pub const SIDE_COUNT: usize = 2;
/// The most root players a fight can have at once: two a side, in Simul.
pub const MOST_ROOT_PLAYERS: usize = 4;
/// The most root players a side can have at once: a leader and its Simul partner.
pub const MOST_ROOTS_A_SIDE: usize = MOST_ROOT_PLAYERS / SIDE_COUNT;
/// The most characters a fight can hold: a team of four in Turns on one side, and on the other
/// four in Turns too, or survival's endless team, a Simul pair in each of its seats.
pub const MOST_CHARACTERS: usize = MOST_TEAM_MEMBERS + ENDLESS_SEATS * MOST_ROOTS_A_SIDE;
/// The people whose buttons a fight reads: the first player's keys and the second's.
pub const PERSON_COUNT: usize = 2;
/// The most members a team can have, in Turns.
pub const MOST_TEAM_MEMBERS: usize = 4;
/// The fewest members of a team that fights in turns.
pub const FEWEST_TURNS_MEMBERS: usize = 2;

/// How many rounds the side facing survival's endless team needs to win the match: more than any
/// run can win, so it never wins it and the whole run is one match, ended only when that side is
/// knocked out. Our own rule.
pub const ENDLESS_WINS_NEEDED: i32 = i32::MAX;
/// How many rounds an endless team needs to win against a side that doesn't fight in turns: one
/// lost round ends the run.
const ENDLESS_WINS_AGAINST_ONE: i32 = 1;

/// The side a side fights.
pub const fn other_side(side: usize) -> usize {
    side ^ 1
}

/// The player number of the teammate of the player numbered `player_number`: P1 and P3 are
/// each other's, and so are P2 and P4.
pub(crate) const fn teammate_number(player_number: usize) -> usize {
    (player_number + SIDE_COUNT - 1) % MOST_ROOT_PLAYERS + 1
}

/// What a root player a person plays has in place of a level.
pub const PERSON_AI_LEVEL: i32 = 0;
/// The easiest level the computer plays at: `AILevel` runs from 1 to 8.
pub const LOWEST_AI_LEVEL: i32 = 1;
/// The hardest level the computer plays at.
pub const HIGHEST_AI_LEVEL: i32 = 8;

/// Who plays a root player.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Controller {
    /// A person, with the buttons of `input`: 0 for the first player's keys, 1 for the second's.
    Person { input: usize },
    /// The computer, at an `AILevel` from [`LOWEST_AI_LEVEL`](crate::LOWEST_AI_LEVEL) to
    /// [`HIGHEST_AI_LEVEL`](crate::HIGHEST_AI_LEVEL).
    Computer { level: i32 },
}

impl Controller {
    /// The person with the buttons of `input` for [`PERSON_AI_LEVEL`], else the computer at
    /// `level`.
    pub fn from_ai_level(input: usize, level: i32) -> Self {
        match level {
            PERSON_AI_LEVEL => Controller::Person { input },
            level => Controller::Computer { level },
        }
    }

    /// The pad that rumbles for a player of `side` it plays: its person's, or, played by the
    /// computer, the one of the side's keys.
    pub fn pad_on(self, side: usize) -> usize {
        match self {
            Controller::Person { input } => input,
            Controller::Computer { .. } => side,
        }
    }

    /// What `AILevel` answers where it says who plays: [`PERSON_AI_LEVEL`] for a person.
    pub fn ai_level(self) -> i32 {
        match self {
            Controller::Person { .. } => PERSON_AI_LEVEL,
            Controller::Computer { level } => level,
        }
    }
}

/// One of the players that fight from the start, as the fight is told of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RootPlayer {
    /// The side it fights for, from 0.
    pub side: usize,
    /// Its player number, from 1: 1 and 2 for the sides' first players, 3 and 4 for their
    /// partners. It says which of the stage's start positions it takes.
    pub player_number: usize,
    /// Which of the fight's characters it is.
    pub character: usize,
    /// The palette chosen for it, from 1, which is what `PalNo` answers.
    pub palette_number: i32,
    pub controller: Controller,
}

impl RootPlayer {
    /// The first player of `side` in a fight of one against one: P1 or P2, played by the person
    /// whose keys are the side's, as the side's own character in its first palette.
    pub fn alone_on(side: usize) -> Self {
        Self {
            side,
            player_number: side + 1,
            character: side,
            palette_number: 1,
            controller: Controller::Person { input: side },
        }
    }

    /// The partner of `side`'s leader in Simul, P3 or P4: the fight's character at `character`,
    /// in its first palette, played by `controller`.
    pub fn partner_on(side: usize, character: usize, controller: Controller) -> Self {
        Self {
            side,
            player_number: teammate_number(side + 1),
            character,
            palette_number: 1,
            controller,
        }
    }

    /// The pad that rumbles for it: its person's, or, played by the computer, the one of its
    /// side's keys.
    pub fn pad(&self) -> usize {
        self.controller.pad_on(self.side)
    }

    /// The same root player, fought by `member`: its character, palette and controller.
    pub fn fought_by(self, member: TeamMember) -> Self {
        Self {
            character: member.character,
            palette_number: member.palette_number,
            controller: member.controller,
            ..self
        }
    }

    /// What it is as a member of its team.
    pub fn as_member(&self) -> TeamMember {
        TeamMember {
            character: self.character,
            palette_number: self.palette_number,
            controller: self.controller,
        }
    }
}

/// A member of a team that fights in turns, as the fight is told of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TeamMember {
    /// Which of the fight's characters it is.
    pub character: usize,
    /// The palette chosen for it, from 1.
    pub palette_number: i32,
    pub controller: Controller,
}

/// A side's members, in the order they were picked. A side that doesn't fight in turns has one,
/// its leader.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct TeamMembers {
    /// Past `count`, a copy of the first, which means nothing.
    members: [TeamMember; MOST_TEAM_MEMBERS],
    count: usize,
}

impl TeamMembers {
    fn new(members: &[TeamMember]) -> Self {
        let mut all = [members[0]; MOST_TEAM_MEMBERS];
        all[..members.len()].copy_from_slice(members);
        Self {
            members: all,
            count: members.len(),
        }
    }
}

/// Where survival's endless team keeps its members' characters: `seat_count` seats of the fight's
/// characters from `first_character`, each as many characters as the side has root players. Its
/// members take the seats in turn, so the one before the member fighting is still in its seat
/// while the next is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EndlessSeats {
    pub side: usize,
    pub first_character: usize,
    pub seat_count: usize,
}

/// Every root player of a fight, in the order they are made, which is the order of their slots,
/// and each side's members. How many root players there are is fixed for the match.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Teams {
    /// Past `root_count`, a copy of the first, which means nothing.
    roots: [RootPlayer; MOST_ROOT_PLAYERS],
    root_count: usize,
    members: [TeamMembers; SIDE_COUNT],
    /// Survival's computer team, when the match is one.
    endless: Option<EndlessSeats>,
}

impl Teams {
    /// `roots`, in the order they are made: the first side's, then the second side's, each
    /// side's leader before its partner.
    pub fn new(roots: &[RootPlayer]) -> Self {
        assert!(
            (SIDE_COUNT..=MOST_ROOT_PLAYERS).contains(&roots.len()),
            "from one root player a side to {MOST_ROOT_PLAYERS}"
        );
        assert!(
            roots.windows(2).all(|pair| pair[0].side <= pair[1].side),
            "the first side's root players before the second side's"
        );
        let mut all = [roots[0]; MOST_ROOT_PLAYERS];
        all[..roots.len()].copy_from_slice(roots);
        let leader = |side: usize| {
            let root = roots.iter().find(|root| root.side == side);
            TeamMembers::new(&[root.expect("a root player on each side").as_member()])
        };
        Self {
            roots: all,
            root_count: roots.len(),
            members: std::array::from_fn(leader),
            endless: None,
        }
    }

    /// The same teams, with `side` an endless team, survival's computer team: its root players
    /// are its first member, and their characters are the first of [`ENDLESS_SEATS`] seats, the
    /// leader's then the partner's in each, one after the other. Its members are given to the
    /// fight as it goes (see [`EndlessTeam`](crate::EndlessTeam)). It fights in turns, without
    /// a row of teammates, and needs one win, or as many as the other side has members in turns;
    /// the other side needs [`ENDLESS_WINS_NEEDED`].
    pub fn with_endless_team(mut self, side: usize) -> Self {
        let leader = self.leader_of(side);
        let first_character = self.roots[leader].character;
        let count = self.count_on(side);
        for index in 0..count {
            assert_eq!(
                self.roots[leader + index].character,
                first_character + index,
                "an endless team's players are its first seat's characters"
            );
        }
        let endless = EndlessSeats {
            side,
            first_character,
            seat_count: ENDLESS_SEATS,
        };
        self.endless = Some(endless);
        let leader_root = self.roots[leader];
        let seats: Vec<TeamMember> = (0..ENDLESS_SEATS)
            .map(|seat| TeamMember {
                character: endless.character(seat, 0, count),
                ..leader_root.as_member()
            })
            .collect();
        self.members[side] = TeamMembers::new(&seats);
        self
    }

    /// Survival's computer team, when the match is one.
    pub fn endless(&self) -> Option<EndlessSeats> {
        self.endless
    }

    /// Whether `side` is an endless team.
    pub fn is_endless(&self, side: usize) -> bool {
        self.endless.is_some_and(|endless| endless.side == side)
    }

    /// How many of its team's members a side shows in its row of teammates: all but the one
    /// fighting for a side in turns, and none for survival's endless team. Follows Ikemen-GO,
    /// whose survival makes each opponent a match of its own, with a team of its own: one fights,
    /// and none waits behind it to be shown.
    pub fn teammate_places(&self, side: usize) -> usize {
        if self.is_endless(side) {
            0
        } else {
            self.member_count(side) - 1
        }
    }

    /// The character the leader of the side of the root player in `slot` is, while that root
    /// player is `character`: in an endless team, its own seat's first.
    pub(crate) fn leader_character_of(&self, slot: usize, character: usize) -> usize {
        let side = self.roots()[slot].side;
        let leader = self.leader_of(side);
        if self.is_endless(side) {
            character - (slot - leader)
        } else if leader == slot {
            character
        } else {
            self.roots()[leader].character
        }
    }

    /// The same teams, with `side` fighting in turns: `members`, from two to
    /// [`MOST_TEAM_MEMBERS`], in the order they were picked, one at a time in the side's one root
    /// slot. The first fights first, unless its person turns the order around as the match
    /// starts.
    pub fn with_turns(mut self, side: usize, members: &[TeamMember]) -> Self {
        assert_eq!(
            self.count_on(side),
            1,
            "a side that fights in turns has one root player"
        );
        assert!(
            (FEWEST_TURNS_MEMBERS..=MOST_TEAM_MEMBERS).contains(&members.len()),
            "from {FEWEST_TURNS_MEMBERS} to {MOST_TEAM_MEMBERS} members in turns"
        );
        let slot = self.leader_of(side);
        self.roots[slot] = self.roots[slot].fought_by(members[0]);
        self.members[side] = TeamMembers::new(members);
        self
    }

    /// One against one, each side played by its person as its own character, in the first
    /// palette.
    pub fn versus() -> Self {
        Self::new(&[RootPlayer::alone_on(0), RootPlayer::alone_on(1)])
    }

    pub fn roots(&self) -> &[RootPlayer] {
        &self.roots[..self.root_count]
    }

    pub fn roots_mut(&mut self) -> &mut [RootPlayer] {
        &mut self.roots[..self.root_count]
    }

    /// How many root players fight for `side`.
    pub fn count_on(&self, side: usize) -> usize {
        self.roots().iter().filter(|root| root.side == side).count()
    }

    /// How many members `side`'s team has: one, unless it fights in turns.
    pub fn member_count(&self, side: usize) -> usize {
        self.members[side].count
    }

    /// `side`'s member at `index`, in the order they were picked.
    pub fn member(&self, side: usize, index: usize) -> TeamMember {
        let members = &self.members[side];
        assert!(index < members.count, "a member of the side");
        members.members[index]
    }

    /// Whether `side` fights in turns: whether its team has two members or more.
    pub fn fights_in_turns(&self, side: usize) -> bool {
        self.member_count(side) >= FEWEST_TURNS_MEMBERS
    }

    /// Whether the match is fought under team rules, which is when either side fights in
    /// turns: life carries from round to round, and a side that wins a round gets some back. A
    /// draw is a win for both only once there have been more draws than `match.maxdrawgames`
    /// allows, as in any match.
    pub fn under_team_rules(&self) -> bool {
        (0..SIDE_COUNT).any(|side| self.fights_in_turns(side))
    }

    /// How many rounds each side needs to win the match, out of `match_wins`: under team rules,
    /// as many as the other side has members, if it has two or more. Against an endless team a
    /// side needs [`ENDLESS_WINS_NEEDED`], and the endless team one, or as many as that side has
    /// members in turns.
    pub fn wins_needed(&self, match_wins: i32) -> [i32; SIDE_COUNT] {
        let Some(endless) = self.endless else {
            return self.wins_needed_by_members(match_wins);
        };
        std::array::from_fn(|side| {
            if side != endless.side {
                ENDLESS_WINS_NEEDED
            } else if self.fights_in_turns(other_side(side)) {
                self.member_count(other_side(side)) as i32
            } else {
                ENDLESS_WINS_AGAINST_ONE
            }
        })
    }

    /// The wins team rules need: as many as the other side has members if it fights in turns,
    /// else `match_wins`.
    fn wins_needed_by_members(&self, match_wins: i32) -> [i32; SIDE_COUNT] {
        std::array::from_fn(|side| {
            let other = other_side(side);
            if self.fights_in_turns(other) {
                self.member_count(other) as i32
            } else {
                match_wins
            }
        })
    }

    /// How `side`'s team fights: in turns, two at once, or alone.
    pub fn mode_of(&self, side: usize) -> TeamMode {
        if self.fights_in_turns(side) {
            TeamMode::Turns
        } else if self.count_on(side) > 1 {
            TeamMode::Simultaneous
        } else {
            TeamMode::Single
        }
    }

    /// The root player in `slot` as it fights now, with how far each side's team has got in
    /// `progress`: for a side that fights in turns, as its member fighting now.
    pub fn fighting(&self, slot: usize, progress: &[TeamProgress; SIDE_COUNT]) -> RootPlayer {
        let root = self.roots()[slot];
        if self.fights_in_turns(root.side) {
            root.fought_by(self.member(root.side, progress[root.side].fighting_member()))
        } else {
            root
        }
    }

    /// The characters the root player in `slot` can be, by member index: each member's for a side
    /// that fights in turns, each seat's for an endless team, else its own alone.
    pub fn characters_of(&self, slot: usize) -> impl Iterator<Item = usize> + '_ {
        let root = self.roots()[slot];
        let in_turns = self.fights_in_turns(root.side);
        let count = if in_turns { self.member_count(root.side) } else { 1 };
        let endless = self.endless.filter(|endless| endless.side == root.side);
        let index_on_side = slot - self.leader_of(root.side);
        let players_on_side = self.count_on(root.side);
        (0..count).map(move |index| match endless {
            Some(endless) => endless.character(index, index_on_side, players_on_side),
            None if in_turns => self.member(root.side, index).character,
            None => root.character,
        })
    }

    /// The slot of `side`'s first root player, its leader.
    pub fn leader_of(&self, side: usize) -> usize {
        self.roots()
            .iter()
            .position(|root| root.side == side)
            .expect("a root player on each side")
    }
}

impl EndlessSeats {
    /// The character of the player at `index_on_side` in `seat`, on a side of `players_on_side`
    /// root players.
    pub fn character(&self, seat: usize, index_on_side: usize, players_on_side: usize) -> usize {
        self.first_character + seat * players_on_side + index_on_side
    }

    /// How many of the fight's characters its seats take, on a side of `players_on_side`.
    pub fn character_count(&self, players_on_side: usize) -> usize {
        self.seat_count * players_on_side
    }
}

/// The slot of `side`'s first root player among `roots`, its leader: the one whose power the side
/// shares, and whose bars a fight of one against one shows.
pub(crate) fn leader_slot(roots: &[Player], side: usize) -> usize {
    roots
        .iter()
        .position(|root| root.side == side)
        .expect("a root player on each side")
}

/// Who plays, then which person's buttons or at what level.
impl crate::StateDigest for Controller {
    fn digest_into(&self, hasher: &mut crate::StateHasher) {
        match self {
            Self::Person { input } => {
                hasher.write_word(0);
                crate::StateDigest::digest_into(input, hasher);
            }
            Self::Computer { level } => {
                hasher.write_word(1);
                crate::StateDigest::digest_into(level, hasher);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teammates_are_two_player_numbers_apart() {
        assert_eq!([1, 2, 3, 4].map(teammate_number), [3, 4, 1, 2]);
    }

    #[test]
    fn a_side_of_two_fights_in_simul() {
        let person = |input| Controller::Person { input };
        let teams = Teams::new(&[
            RootPlayer::alone_on(0),
            RootPlayer::partner_on(0, 2, person(1)),
            RootPlayer::alone_on(1),
        ]);
        assert_eq!((teams.count_on(0), teams.count_on(1)), (2, 1));
        assert_eq!(teams.mode_of(0), TeamMode::Simultaneous);
        assert_eq!(teams.mode_of(1), TeamMode::Single);
        assert_eq!(teams.roots()[1].player_number, 3);
        assert_eq!(teams.leader_of(1), 2);
        assert!(!teams.under_team_rules());
        assert_eq!(teams.wins_needed(2), [2, 2]);
    }

    fn member(character: usize) -> TeamMember {
        TeamMember {
            character,
            palette_number: 1,
            controller: Controller::Computer { level: 4 },
        }
    }

    #[test]
    fn a_side_of_members_fights_in_turns_its_first_member_first() {
        let teams = Teams::versus().with_turns(0, &[member(2), member(3), member(4)]);
        assert_eq!(teams.mode_of(0), TeamMode::Turns);
        assert_eq!(teams.mode_of(1), TeamMode::Single);
        assert_eq!(teams.count_on(0), 1);
        assert_eq!((teams.member_count(0), teams.member_count(1)), (3, 1));
        assert_eq!(teams.roots()[0].character, 2);
        assert_eq!(teams.member(0, 2).character, 4);
        assert_eq!(teams.teammate_places(0), 2, "all but the one fighting");
        assert!(teams.under_team_rules());
        assert_eq!(teams.characters_of(0).collect::<Vec<_>>(), [2, 3, 4]);
        assert_eq!(teams.characters_of(1).collect::<Vec<_>>(), [1]);
    }

    #[test]
    fn a_side_needs_as_many_wins_as_the_other_side_has_members() {
        let three = [member(2), member(3), member(4)];
        let two = [member(5), member(6)];
        let turns_against_single = Teams::versus().with_turns(0, &three);
        assert_eq!(turns_against_single.wins_needed(2), [2, 3]);
        let turns_against_turns = turns_against_single.with_turns(1, &two);
        assert_eq!(turns_against_turns.wins_needed(2), [2, 3]);
        let simul_against_turns = Teams::new(&[
            RootPlayer::alone_on(0),
            RootPlayer::partner_on(0, 2, Controller::Computer { level: 4 }),
            RootPlayer::alone_on(1),
        ])
        .with_turns(1, &[member(3), member(4), member(5), member(6)]);
        assert_eq!(simul_against_turns.wins_needed(2), [4, 2]);
    }

    #[test]
    fn an_endless_team_fights_in_turns_from_its_seats_and_needs_one_win() {
        let teams = Teams::versus().with_endless_team(1);
        assert_eq!(teams.mode_of(1), TeamMode::Turns);
        assert!(teams.under_team_rules());
        assert_eq!(teams.member_count(1), ENDLESS_SEATS);
        assert_eq!(teams.teammate_places(1), 0, "no row of teammates");
        assert_eq!(teams.teammate_places(0), 0, "the single side's row is empty too");
        assert_eq!(teams.characters_of(1).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(
            teams.wins_needed(2),
            [ENDLESS_WINS_NEEDED, 1],
            "the run never wins, and one lost round ends it"
        );

        let turns_against_pairs = Teams::new(&[
            RootPlayer::alone_on(0),
            RootPlayer {
                character: 4,
                ..RootPlayer::alone_on(1)
            },
            RootPlayer::partner_on(1, 5, Controller::Computer { level: 1 }),
        ])
        .with_turns(0, &[member(0), member(1), member(2)])
        .with_endless_team(1);
        assert_eq!(
            turns_against_pairs.wins_needed(2),
            [ENDLESS_WINS_NEEDED, 3],
            "the endless team beats each of the three members"
        );
        assert_eq!(turns_against_pairs.characters_of(2).collect::<Vec<_>>(), [5, 7, 9]);
        assert_eq!(turns_against_pairs.leader_character_of(2, 7), 6);
        assert_eq!(
            crate::match_life_multipliers(&turns_against_pairs, 150),
            [crate::survival_turns_life(3), 1.0],
            "no team rule changes the life against the endless team but survival's own"
        );
    }
}
