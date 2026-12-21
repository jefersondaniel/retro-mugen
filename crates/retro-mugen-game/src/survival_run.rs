//! [`SurvivalRun`]: a run of survival or survival co-op, from the select screen's end until the
//! results screen, and who sits in each of the computer team's seats.
//!
//! The computer's team has its next member drawn ahead, while the one before fights, so that it
//! can be read in time. Here the next member is drawn from the run's roster, each character once
//! before any comes again, with the game's generator as soon as the one before comes in, inside
//! the fight's state, so a rollback draws it again the same. Its characters are read into the seat after the fighting
//! member's, of the [`ENDLESS_SEATS`] the fight's character table keeps for the team; the seat
//! of the member before the one fighting is read into only a whole round after it went, so a
//! rollback reaching back over a member coming in still finds it. A fight whose member isn't
//! read yet when its win poses start waits for it.

use mugen_config::Config;
use mugen_fight::{Controller, EndlessMember, EndlessTeam, FightState, RoundPhase, ENDLESS_SEATS, MOST_ROOTS_A_SIDE};
use mugen_random::Random;
use mugen_screens::{
    draw_survival_member, GameParameters, SelectData, SelectedCharacter, SurvivalMember, SurvivalRoster, TeamChoice,
    MOST_TEAM_MEMBERS, SIMUL_MEMBERS,
};

use crate::FightResources;

/// The number of the computer team's first member, which no opponent beaten comes before.
pub(crate) const FIRST_MEMBER: u32 = 0;

/// The level the computer team's member numbered `number` plays at, at the options'
/// `difficulty`: the members numbered before it were all beaten before it came in
/// ([`Config::survival_level`]).
pub(crate) fn survival_level(config: &Config, difficulty: i32, number: u32) -> i32 {
    let beaten = i32::try_from(number).unwrap_or(i32::MAX);
    config.survival_level(difficulty, beaten)
}

/// The most characters a member is drawn clear of the palettes of: the people's team and the
/// member before.
const MOST_ON_SCREEN: usize = MOST_TEAM_MEMBERS + SIMUL_MEMBERS;

/// The member of the computer's team a seat holds, or is to: its number, from 0 for the first
/// it fought with, and its characters.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SeatedMember {
    pub number: u32,
    pub member: SurvivalMember,
}

/// A survival run: whose side the people's is, how the computer's team fights, the members it
/// has drawn that its seats hold, and the roster it draws them from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SurvivalRun {
    /// The people's side.
    pub side: usize,
    pub computer_team: TeamChoice,
    /// By seat: the member each holds, as the fight's state has drawn them. Empty until a member
    /// has been drawn for it.
    pub seats: [Option<SeatedMember>; ENDLESS_SEATS],
    /// The characters the people's team shows, whose palettes a member drawn can't take.
    people: [SelectedCharacter; MOST_TEAM_MEMBERS],
    people_count: usize,
    /// The characters the computer's team has still to fight with before any comes again, which
    /// its members are drawn from.
    roster: SurvivalRoster,
}

impl SurvivalRun {
    /// The run `parameters` start, against the computer's team on the other side of `side`,
    /// whose first member the select screen drew from `roster`. Its second is drawn now, as select
    /// ends, from the same roster. Without one, a roster is made, without the first member's
    /// characters.
    pub fn new(
        side: usize,
        parameters: &GameParameters,
        data: &SelectData,
        roster: Option<&SurvivalRoster>,
        random_palette: bool,
        random: &mut Random,
    ) -> Self {
        let computer = parameters.teams[1 - side];
        let first: Vec<SelectedCharacter> = computer.members().iter().map(|member| member.character).collect();
        let roster = roster.cloned().unwrap_or_else(|| {
            let mut roster = SurvivalRoster::new(data);
            for character in &first {
                roster.mark_fought(character.reference);
            }
            roster
        });
        let people_members = parameters.teams[side].members();
        let mut people = [people_members[0].character; MOST_TEAM_MEMBERS];
        for (place, member) in people.iter_mut().zip(people_members) {
            *place = member.character;
        }
        let mut run = Self {
            side,
            computer_team: TeamChoice {
                mode: computer.mode,
                character_count: first.len(),
            },
            seats: [None; ENDLESS_SEATS],
            people,
            people_count: people_members.len(),
            roster,
        };
        run.seats[EndlessTeam::seat_of(0)] = Some(SeatedMember {
            number: 0,
            member: SurvivalMember::new(&first),
        });
        run.draw(1, data, random_palette, random);
        run
    }

    /// The member numbered `number`, drawn from the roster with `random` and put in its seat.
    fn draw(&mut self, number: u32, data: &SelectData, random_palette: bool, random: &mut Random) -> SurvivalMember {
        let mut on_screen = [self.people[0]; MOST_ON_SCREEN];
        on_screen[..self.people_count].copy_from_slice(&self.people[..self.people_count]);
        let mut shown = self.people_count;
        if let Some(before) = number.checked_sub(1).and_then(|before| self.seated(before)) {
            let characters = before.characters();
            on_screen[shown..shown + characters.len()].copy_from_slice(characters);
            shown += characters.len();
        }
        let member = draw_survival_member(
            data,
            &mut self.roster,
            self.computer_team,
            random_palette,
            &on_screen[..shown],
            random,
        );
        self.seats[EndlessTeam::seat_of(number)] = Some(SeatedMember { number, member });
        member
    }

    /// The member numbered `number`, if its seat still holds it.
    pub fn seated(&self, number: u32) -> Option<SurvivalMember> {
        self.seats[EndlessTeam::seat_of(number)]
            .filter(|seated| seated.number == number)
            .map(|seated| seated.member)
    }

    /// Before a tick of the run's fight: whether it has to wait, because what its computer's team
    /// needs isn't read yet: its member fighting, or, once the win poses have started, the next.
    pub fn fight_waits(&self, fight: &FightState, resources: &FightResources) -> bool {
        let Some(team) = fight.endless_team() else {
            return false;
        };
        let read = |number: u32| resources.seat_holds(EndlessTeam::seat_of(number), number);
        if !read(team.fighting_number) {
            return true;
        }
        fight.round.phase() == RoundPhase::Over && team.next.is_some() && !read(team.next_number())
    }

    /// After a tick of the run's fight: once a member has come in, the next is drawn from the
    /// fight's generator, so a rollback draws it the same, and given to the fight at the level it
    /// plays at when it comes in, at the options' `difficulty` (see [`survival_level`]).
    pub fn follow(&mut self, fight: &mut FightState, data: &SelectData, config: &Config, difficulty: i32) {
        let Some(team) = fight.endless_team() else {
            return;
        };
        if team.next.is_some() {
            return;
        }
        let number = team.next_number();
        let member = self.draw(number, data, config.computer_random_palette, &mut fight.random);
        fight.give_next_member(endless_member(&member, survival_level(config, difficulty, number)));
    }

    /// The fight's next member as the run started, which the select screen's end drew: given to
    /// the fight before its first tick, at the level it plays at when it comes in.
    pub fn start(&self, fight: &mut FightState, config: &Config, difficulty: i32) {
        let Some(team) = fight.endless_team() else {
            return;
        };
        let number = team.next_number();
        let Some(member) = self.seated(number) else {
            return;
        };
        fight.give_next_member(endless_member(&member, survival_level(config, difficulty, number)));
    }
}

/// `member` as the fight's state knows it: each character's palette, from 1, all played by the
/// computer at `level`.
fn endless_member(member: &SurvivalMember, level: i32) -> EndlessMember {
    let characters = member.characters();
    let mut palette_numbers = [i32::from(characters[0].palette) + 1; MOST_ROOTS_A_SIDE];
    for (number, character) in palette_numbers.iter_mut().zip(characters) {
        *number = i32::from(character.palette) + 1;
    }
    EndlessMember {
        palette_numbers,
        controllers: [Controller::Computer { level }; MOST_ROOTS_A_SIDE],
    }
}

#[cfg(test)]
mod tests {
    use mugen_screens::{
        PlayedBy, SelectCharacter, SelectFile, SelectStage, SelectedMember, SelectedTeam, StageReference,
    };
    use mugen_text::TextFile;

    use super::*;

    /// Five characters of order 1, each with two palettes.
    fn data() -> SelectData {
        let file = SelectFile::from_text(
            &TextFile::parse("[Characters]\na\nb\nc\nd\ne\n"),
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
        SelectData::new(2, 3, &file, characters, Vec::new(), Vec::new(), start)
    }

    /// The person on the first side with the first character, against the computer's second.
    fn parameters() -> GameParameters {
        let member = |reference: usize, played_by: PlayedBy| SelectedMember {
            character: SelectedCharacter {
                reference: mugen_screens::CharacterReference(reference),
                palette: 0,
            },
            played_by,
        };
        GameParameters {
            teams: [
                SelectedTeam::single(member(0, PlayedBy::Person { input: 0 })),
                SelectedTeam::single(member(1, PlayedBy::Computer { level: 4 })),
            ],
            selected_stage: StageReference(0),
            home_side: 1,
            match_number: None,
            music_from: None,
        }
    }

    #[test]
    fn a_cloned_run_draws_the_same_next_member() {
        let data = data();
        let mut random = Random::new(4);
        let mut run = SurvivalRun::new(0, &parameters(), &data, None, false, &mut random);
        let (mut copy, mut copy_random) = (run.clone(), random);
        assert_eq!(copy, run);
        for number in 2..8 {
            assert_eq!(
                run.draw(number, &data, false, &mut random),
                copy.draw(number, &data, false, &mut copy_random)
            );
        }
    }

    #[test]
    fn a_run_fights_each_character_once_before_any_comes_again() {
        let data = data();
        let mut random = Random::new(6);
        let mut run = SurvivalRun::new(0, &parameters(), &data, None, false, &mut random);
        // The select screen's member, then the one drawn as select ended, then three more.
        let mut fought: Vec<usize> = vec![1, run.seated(1).unwrap().characters()[0].reference.0];
        for number in 2..5 {
            fought.push(run.draw(number, &data, false, &mut random).characters()[0].reference.0);
        }
        fought.sort_unstable();
        assert_eq!(fought, [0, 1, 2, 3, 4]);
    }

    #[test]
    fn each_member_plays_at_the_level_of_the_members_beaten_before_it() {
        let config = Config::from_text(&TextFile::parse(
            "[Arcade]\nsurvival.AIramp.start = 0, 0\nsurvival.AIramp.end = 1, 4\n",
        ));
        // Member 0 has no opponent beaten before it and member 1 has one.
        assert_eq!(survival_level(&config, 4, FIRST_MEMBER), config.survival_level(4, 0));
        assert_eq!(survival_level(&config, 4, FIRST_MEMBER), 4, "the ramp's start");
        assert_eq!(survival_level(&config, 4, 1), config.survival_level(4, 1));
        assert_eq!(survival_level(&config, 4, 1), 8, "one beaten reaches this ramp's end");
        let stock = Config::default();
        assert_eq!(survival_level(&stock, 4, 16), stock.survival_level(4, 16));
    }
}
