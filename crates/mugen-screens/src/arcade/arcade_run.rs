//! [`ArcadeRun`]: a run of arcade mode, team arcade or team co-op, from the first match to its
//! end.

use mugen_random::Random;

use crate::select::PaletteReservations;
use crate::{
    ArcadeRoster, CharacterReference, GameParameters, PlayedBy, SelectData, SelectedCharacter, SelectedMember,
    SelectedTeam, StageBag, StageReference, TeamChoice, TeamMode, MOST_TEAM_MEMBERS,
};

/// One match of a run: who the computer plays, where, and which match it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ArcadeMatch {
    /// The computer's character the match takes its stage and `music` from: its team's first
    /// member, its leader. Follows Ikemen-GO, which takes the stage from the first member and
    /// the music from the leader.
    pub opponent: CharacterReference,
    /// The computer's characters, in the order its team takes them. Past their count, the
    /// first again, which means nothing.
    members: [CharacterReference; MOST_TEAM_MEMBERS],
    member_count: usize,
    /// The opponent's stage, or one drawn at random when its line names none. Drawn once, so
    /// a match fought again after a continue is on the same stage.
    pub stage: StageReference,
    /// From 1. It goes up with each match won, not with a continue.
    pub number: i32,
}

impl ArcadeMatch {
    /// The computer's characters, in the order its team takes them.
    pub fn opponents(&self) -> &[CharacterReference] {
        &self.members[..self.member_count]
    }
}

/// How far a run has come. It is made when the player first leaves the select screen, and
/// lasts until the run is won or lost.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ArcadeRun {
    /// The side the people play.
    pub side: usize,
    /// How the computer's team fights and how many characters it takes a match: one alone in
    /// arcade mode, the team its menu chose in team arcade and team co-op.
    pub computer_team: TeamChoice,
    pub roster: ArcadeRoster,
    /// The match being fought, or about to be.
    pub current: ArcadeMatch,
    /// What the run's stages left to chance are drawn from, so that they go through every offered
    /// stage before one comes again.
    stage_bag: StageBag,
}

impl ArcadeRun {
    /// Draws the opponents of arcade mode, one at a time, then the first match. `None` when there
    /// is nobody to fight.
    pub fn new(side: usize, data: &SelectData, random: &mut Random) -> Option<Self> {
        Self::against(side, TeamChoice::SINGLE, data, random)
    }

    /// Draws the opponents for the computer's team of `computer_team`, then the first match.
    /// `team.maxmatches` sets how many teams of two or more are fought, `arcade.maxmatches` how
    /// many characters alone, even in team arcade. `None` when there is nobody to
    /// fight.
    pub fn against(side: usize, computer_team: TeamChoice, data: &SelectData, random: &mut Random) -> Option<Self> {
        let max_matches = match computer_team.mode {
            TeamMode::Single => &data.arcade_max_matches,
            TeamMode::Simul | TeamMode::Turns => &data.team_max_matches,
        };
        let roster = ArcadeRoster::for_teams(data, computer_team.character_count, max_matches, random);
        let mut stage_bag = StageBag::default();
        let current = arcade_match(&roster, computer_team, 0, data, &mut stage_bag, random)?;
        Some(Self {
            side,
            computer_team,
            roster,
            current,
            stage_bag,
        })
    }

    /// How many matches have been won.
    pub fn matches_won(&self) -> i32 {
        self.current.number - 1
    }

    /// Whether the match being fought is the run's last.
    pub fn is_last_match(&self) -> bool {
        self.current.number as usize * self.computer_team.character_count >= self.roster.opponents.len()
    }

    /// The match being fought was won: on to the next. False when it was the last.
    pub fn win(&mut self, data: &SelectData, random: &mut Random) -> bool {
        let next = self.current.number as usize;
        match arcade_match(
            &self.roster,
            self.computer_team,
            next,
            data,
            &mut self.stage_bag,
            random,
        ) {
            Some(next) => {
                self.current = next;
                true
            }
            None => false,
        }
    }

    /// The match being fought, for `person`'s choice alone, with the computer at `level`.
    pub fn parameters(
        &self,
        data: &SelectData,
        person: SelectedCharacter,
        level: i32,
        random_palette: bool,
        random: &mut Random,
    ) -> GameParameters {
        let people = SelectedTeam::single(SelectedMember {
            character: person,
            played_by: PlayedBy::Person { input: self.side },
        });
        self.team_parameters(data, people, level, random_palette, random)
    }

    /// The match being fought, for the people's team, with the computer's team at `level`. Each
    /// computer character takes the palette the computer gives with no button, with
    /// `random_palette` as `AI.RandomColor`, after the people's characters and those before it
    /// have theirs: [`PaletteReservations::reserve_for_computer`], as on the select screen.
    pub fn team_parameters(
        &self,
        data: &SelectData,
        people: SelectedTeam,
        level: i32,
        random_palette: bool,
        random: &mut Random,
    ) -> GameParameters {
        let mut palettes = PaletteReservations::default();
        for member in people.members() {
            let character = member.character;
            palettes.reserve(
                character.reference,
                data.characters[character.reference.0].palettes,
                character.palette,
            );
        }
        let opponents = self.current.opponents();
        let members: [SelectedMember; MOST_TEAM_MEMBERS] = std::array::from_fn(|index| {
            let opponent = opponents[index.min(opponents.len() - 1)];
            let character = |palette| SelectedMember {
                character: SelectedCharacter {
                    reference: opponent,
                    palette,
                },
                played_by: PlayedBy::Computer { level },
            };
            if index >= opponents.len() {
                return character(0);
            }
            character(palettes.reserve_for_computer(opponent, &data.characters[opponent.0], random_palette, random))
        });
        let computer = SelectedTeam::new(self.computer_team.mode, &members[..opponents.len()]);
        let mut teams = [computer; 2];
        teams[self.side] = people;
        GameParameters {
            teams,
            selected_stage: self.current.stage,
            home_side: 1 - self.side,
            match_number: Some(self.current.number),
            music_from: Some(self.current.opponent),
        }
    }
}

/// The match against the roster's team at `index`, from 0.
fn arcade_match(
    roster: &ArcadeRoster,
    team: TeamChoice,
    index: usize,
    data: &SelectData,
    stage_bag: &mut StageBag,
    random: &mut Random,
) -> Option<ArcadeMatch> {
    let size = team.character_count;
    let opponents = roster.opponents.get(index * size..(index + 1) * size)?;
    // The team's first member gives the match its stage and music.
    let opponent = opponents[0];
    let mut members = [opponents[0]; MOST_TEAM_MEMBERS];
    members[..size].copy_from_slice(opponents);
    let stage = data.arcade[opponent.0]
        .stage
        .unwrap_or_else(|| data.random_stage(stage_bag, random));
    Some(ArcadeMatch {
        opponent,
        members,
        member_count: size,
        stage,
        number: index as i32 + 1,
    })
}
