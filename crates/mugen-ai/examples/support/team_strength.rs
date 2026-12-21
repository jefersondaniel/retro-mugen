//! Two against two in the strength harness: a pair of computer players at one level against
//! a pair at another, all four fighting at once, on both sides and from several seeds.
//!
//! Besides who wins, it counts for every seat how steady its opponent is. A computer player
//! is shown the nearest of the other side's players, chosen anew each tick, and with two of
//! them about that can be one and then the other. Each change is counted, and so are the
//! ticks right after one on which the player, reading its opponent late, saw nobody: what it
//! remembered of the last ticks was of the opponent before.

use mugen_ai::{AttackStart, CharacterBriefs, ComputerSeats, PlayerCounters, Policy, RestRule, SIGHTS_KEPT};
use mugen_characters::MoveCatalog;
use mugen_fight::{Controller, FightCharacters, FightData, FightRules, FightState, Player, RootPlayer, Teams};
use mugen_input::ButtonSet;
use mugen_random::Random;

use crate::fight_files::FightFiles;
use crate::play_profile::{PlayProfile, ProfileWatch};

/// How many seats a fight of two against two has, and how many a side: its leader, then its
/// partner. A seat's slot is its side's first slot and its place on the side.
const SEATS: usize = 4;
const SEATS_A_SIDE: usize = 2;
const SIDES: usize = 2;
const NOTHING_HELD: [ButtonSet; 2] = [ButtonSet::EMPTY; 2];
const TICKS_A_MINUTE: u64 = 3600;
const WHOLE: u64 = 100;
/// What each seat is called in a line, counted from the side measured.
const SEAT_NAMES: [&str; SEATS] = ["its leader", "its partner", "their leader", "their partner"];
/// The same for a line of columns.
const SEAT_COLUMN_NAMES: [&str; SEATS] = ["leader", "partner", "their_leader", "their_partner"];

/// What a team match is played with, besides its files and the levels of its sides: what
/// its four computer players are set to, the counts of a round's timer, and the ticks after
/// which a match that hasn't ended is given up.
#[derive(Clone, Copy)]
pub struct TeamSetting {
    pub policy: Policy,
    pub ignores_modes: bool,
    pub rests: RestRule,
    pub round_time: i32,
    pub longest_match: usize,
}

/// The fight of `files` two against two, the computer on all four: each side's leader plays
/// the first character and its partner the second, at the side's level of `levels`.
pub fn team_data(files: &FightFiles, levels: [i32; SIDES]) -> FightData<'_> {
    let data = files.data();
    let (leader, partner) = (data.characters.get(0), data.characters.get(1));
    let computer = |side: usize| Controller::Computer { level: levels[side] };
    let leader_on = |side: usize| RootPlayer {
        character: side * SEATS_A_SIDE,
        controller: computer(side),
        ..RootPlayer::alone_on(side)
    };
    let partner_on = |side: usize| RootPlayer::partner_on(side, side * SEATS_A_SIDE + 1, computer(side));
    FightData {
        characters: FightCharacters::new([leader, partner, leader, partner]),
        teams: Teams::new(&[leader_on(0), partner_on(0), leader_on(1), partner_on(1)]),
        ..data
    }
}

/// What was seen of one seat, in one match or in many added up.
#[derive(Clone, Copy, Default)]
pub struct SeatSeen {
    pub fought_ticks: u32,
    /// The times the opponent it was shown became another one.
    pub opponent_changes: u32,
    /// The ticks it acted on and saw nobody though someone was there: all of them, those
    /// within as many ticks of a change as it remembers sights for, and the changes that
    /// were followed by at least one.
    pub ticks_seeing_nobody: u32,
    pub ticks_seeing_nobody_after_a_change: u32,
    pub changes_followed_by_seeing_nobody: u32,
    pub decisions: u32,
    pub decisions_free: u32,
    pub decisions_helpless: u32,
    /// The actions whose outcome it gave up because the enemy they were chosen against left
    /// the fight.
    pub outcomes_given_up: u32,
    /// Its decisions that were a choice for getting up, and the falls it pressed its
    /// recovery in.
    pub wake_up_choices: u32,
    pub recoveries_tried: u32,
    /// The moves it set about as cancels, those that came out, and what they took, in
    /// thousandths of a life bar.
    pub cancels_tried: u32,
    pub cancels_entered: u32,
    pub cancels_dealt: u32,
    /// Of the cancels tried, those said with the plan before the move before them touched.
    pub cancels_precommitted: u32,
    /// The outcomes it summed up and learned from.
    pub outcomes: u32,
    /// The attacks its player was seen to go into, and those of them that were one more of
    /// the same attack, or one more of anything fired, than the rest rule allows at once.
    pub attacks_started: u32,
    pub starts_over_the_rule: u32,
    pub profile: PlayProfile,
}

impl SeatSeen {
    fn add(&mut self, other: &SeatSeen) {
        self.fought_ticks += other.fought_ticks;
        self.opponent_changes += other.opponent_changes;
        self.ticks_seeing_nobody += other.ticks_seeing_nobody;
        self.ticks_seeing_nobody_after_a_change += other.ticks_seeing_nobody_after_a_change;
        self.changes_followed_by_seeing_nobody += other.changes_followed_by_seeing_nobody;
        self.decisions += other.decisions;
        self.decisions_free += other.decisions_free;
        self.decisions_helpless += other.decisions_helpless;
        self.outcomes_given_up += other.outcomes_given_up;
        self.wake_up_choices += other.wake_up_choices;
        self.recoveries_tried += other.recoveries_tried;
        self.cancels_tried += other.cancels_tried;
        self.cancels_entered += other.cancels_entered;
        self.cancels_dealt += other.cancels_dealt;
        self.cancels_precommitted += other.cancels_precommitted;
        self.outcomes += other.outcomes;
        self.attacks_started += other.attacks_started;
        self.starts_over_the_rule += other.starts_over_the_rule;
        self.profile.add(&other.profile);
    }

    fn line(&self) -> String {
        let a_minute_in_tenths = self.opponent_changes as u64 * TICKS_A_MINUTE * 10 / self.fought_ticks.max(1) as u64;
        format!(
            "opponent changed {:>5} times ({:>3}.{} a minute), saw nobody on {:>5} ticks right after one ({:>4} of the changes), {:>5} in all; decisions {:>6}, helpless {:>2}%",
            self.opponent_changes,
            a_minute_in_tenths / 10,
            a_minute_in_tenths % 10,
            self.ticks_seeing_nobody_after_a_change,
            self.changes_followed_by_seeing_nobody,
            self.ticks_seeing_nobody,
            self.decisions,
            self.decisions_helpless as u64 * WHOLE / self.decisions.max(1) as u64,
        )
    }
}

/// An attack a seat's player was seen to go into, and the tick of the fight it was seen on.
struct SeenStart {
    tick: u32,
    start: AttackStart,
}

/// Watches one seat's player for the attacks it goes into, from outside: nothing is asked of
/// its computer player, so a start that one never heard of is seen too.
#[derive(Default)]
struct StartsWatch {
    starts: Vec<SeenStart>,
    last_state: i32,
    last_state_time: i32,
}

impl StartsWatch {
    /// One tick of `player`: takes note of the state of an attack it is seen to go into,
    /// from another state or again from itself.
    fn watch(&mut self, player: &Player, catalog: &MoveCatalog, tick: u32, fought: bool) {
        let (state, time) = (player.state_number(), player.time());
        let entered = state != self.last_state || time < self.last_state_time;
        self.last_state = state;
        self.last_state_time = time;
        if !(entered && fought && player.state_owner == player.character) {
            return;
        }
        if let Some(start) = AttackStart::of_state(state, catalog) {
            self.starts.push(SeenStart { tick, start });
        }
    }

    /// How many of the starts seen were over what the rest rule every game plays by allows
    /// at once: one more of the same attack, or one more of anything fired.
    fn over_the_rule(&self) -> u32 {
        let rule = RestRule::FAIR;
        let window = rule.rested_for as u32;
        let mut over = 0;
        for (place, seen) in self.starts.iter().enumerate() {
            let counting = |other: &&SeenStart| seen.tick - other.tick < window;
            let earlier = self.starts[..=place].iter().filter(counting);
            let of_one = earlier
                .clone()
                .filter(|other| other.start.state == seen.start.state)
                .count() as u32;
            let ranged = earlier.filter(|other| other.start.ranged).count() as u32;
            let over_of_one = of_one > rule.most_starts as u32;
            let over_ranged = seen.start.ranged && ranged > rule.most_ranged_starts as u32;
            over += (over_of_one || over_ranged) as u32;
        }
        over
    }
}

/// Watches one seat of a match for its [`SeatSeen`].
#[derive(Default)]
struct SeatWatch {
    seen: SeatSeen,
    starts: StartsWatch,
    last: PlayerCounters,
    /// Ticks since its opponent last changed, and whether it has seen nobody since.
    since_a_change: Option<usize>,
    saw_nobody_since: bool,
    profile: ProfileWatch,
}

impl SeatWatch {
    /// One tick is over, after which the seat's player has counted `counters`.
    fn watch(&mut self, counters: PlayerCounters, fought: bool) {
        self.seen.fought_ticks += fought as u32;
        if counters.opponent_changes != self.last.opponent_changes {
            self.since_a_change = Some(0);
            self.saw_nobody_since = false;
        }
        let saw_nobody = counters.ticks_seeing_nobody != self.last.ticks_seeing_nobody;
        if saw_nobody && self.since_a_change.is_some_and(|ticks| ticks < SIGHTS_KEPT) {
            self.seen.ticks_seeing_nobody_after_a_change += 1;
            self.seen.changes_followed_by_seeing_nobody += !self.saw_nobody_since as u32;
            self.saw_nobody_since = true;
        }
        self.since_a_change = self.since_a_change.map(|ticks| ticks.saturating_add(1));
        self.last = counters;
    }

    fn seen(&self) -> SeatSeen {
        SeatSeen {
            opponent_changes: self.last.opponent_changes,
            ticks_seeing_nobody: self.last.ticks_seeing_nobody,
            decisions: self.last.decisions,
            decisions_free: self.last.decisions_free,
            decisions_helpless: self.last.decisions_helpless,
            outcomes_given_up: self.last.outcomes_given_up,
            wake_up_choices: self.last.wake_up_choices,
            recoveries_tried: self.last.recoveries_tried,
            cancels_tried: self.last.cancels_tried,
            cancels_entered: self.last.cancels_entered,
            cancels_dealt: self.last.cancels_dealt,
            cancels_precommitted: self.last.cancels_precommitted,
            outcomes: self.last.outcomes,
            attacks_started: self.starts.starts.len() as u32,
            starts_over_the_rule: self.starts.over_the_rule(),
            profile: self.profile.profile(),
            ..self.seen
        }
    }
}

/// How one match of two against two went.
pub struct TeamOutcome {
    pub winner: Option<usize>,
    pub rounds: u32,
    pub drawn_rounds: u32,
    /// The life the first side had left over the second, each side's the mean of its two
    /// players', summed over rounds, in percent of a bar.
    pub life_lead_of_first: i64,
    /// By slot.
    pub seats: [SeatSeen; SEATS],
}

/// Plays one match of `files` two against two from `seed`, the sides at `levels`.
pub fn play_teams(files: &FightFiles, levels: [i32; SIDES], setting: &TeamSetting, seed: i32) -> TeamOutcome {
    let data = team_data(files, levels);
    let mut state =
        FightState::new(data, Random::new(seed), setting.round_time).with_rules(data, FightRules::default());
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    for slot in 0..SEATS {
        computers.set_policy(slot, setting.policy);
        computers.set_ignores_modes(slot, setting.ignores_modes);
        computers.set_rest_rule(slot, setting.rests);
    }
    let mut watches: [SeatWatch; SEATS] = Default::default();
    let mut life_lead_of_first = 0;
    let mut rounds = 0;
    let mut round_counted = false;
    for _ in 0..setting.longest_match {
        state.tick_with(&data, NOTHING_HELD, &mut computers.lent(&briefs));
        let fought = state.is_fought();
        let roots = state.players.roots();
        for seat in computers.seats() {
            let slot = seat.slot as usize;
            let Some(watch) = watches.get_mut(slot) else {
                continue;
            };
            watch.watch(seat.player.counters, fought);
            let catalog = &data.characters.get(roots[slot].character).moves;
            watch.profile.watch(&roots[slot], catalog, fought);
            watch.starts.watch(&roots[slot], catalog, state.tick, fought);
        }
        let decided = state.round.result().is_some();
        if decided && !round_counted {
            let percent_of_side = |side: usize| {
                let of_side = roots.iter().filter(|root| root.side == side);
                let percents =
                    of_side.map(|root| root.life().max(0) as i64 * WHOLE as i64 / root.life_maximum().max(1) as i64);
                percents.sum::<i64>() / SEATS_A_SIDE as i64
            };
            life_lead_of_first += percent_of_side(0) - percent_of_side(1);
            rounds += 1;
        }
        round_counted = decided;
        if state.score.is_over() {
            break;
        }
    }
    TeamOutcome {
        winner: state.score.winner,
        rounds,
        drawn_rounds: state.score.draws.max(0) as u32,
        life_lead_of_first,
        seats: std::array::from_fn(|slot| watches[slot].seen()),
    }
}

/// What the matches of one pair against another came to, for the pair measured.
#[derive(Default)]
pub struct TeamTally {
    matches: u32,
    wins: u32,
    draws: u32,
    losses: u32,
    faults: u32,
    rounds: u32,
    drawn_rounds: u32,
    life_lead: i64,
    /// The side measured's leader and partner, then the other side's.
    seats: [SeatSeen; SEATS],
}

impl TeamTally {
    /// Takes in a match the pair measured fought on `side`.
    pub fn add(&mut self, outcome: &TeamOutcome, side: usize) {
        self.matches += 1;
        match outcome.winner {
            Some(winner) if winner == side => self.wins += 1,
            Some(_) => self.losses += 1,
            None => self.draws += 1,
        }
        self.rounds += outcome.rounds;
        self.drawn_rounds += outcome.drawn_rounds;
        let lead = outcome.life_lead_of_first;
        self.life_lead += if side == 0 { lead } else { -lead };
        for (place, seat) in self.seats.iter_mut().enumerate() {
            // The measured side's seats come first, whichever side it fought on.
            let slot = (side * SEATS_A_SIDE + place) % SEATS;
            seat.add(&outcome.seats[slot]);
        }
    }

    /// Takes in a match that panicked, which counts as nothing else.
    pub fn add_fault(&mut self) {
        self.faults += 1;
    }

    pub fn print(&self, label: &str) {
        println!(
            "{label:<44} W/D/L {:>3}/{:>2}/{:>3}  life lead {:>+4}%  rounds {:>3}, drawn {:>2}, faults {}",
            self.wins,
            self.draws,
            self.losses,
            self.life_lead / self.rounds.max(1) as i64,
            self.rounds,
            self.drawn_rounds,
            self.faults,
        );
        for (name, seat) in SEAT_NAMES.iter().zip(&self.seats) {
            println!("{:<44} {name:<14} {}", "", seat.line());
            println!("{:<44} {:<14} {}", "", "", seat.profile.line());
            println!("{:<44} {:<14} {}", "", "", seat.profile.falls_line());
        }
    }

    /// The same as lines of columns: one for the pairing, and one for each seat.
    pub fn print_columns(&self, levels: [i32; SIDES], characters: [&str; 2]) {
        let [level, opponent_level] = levels;
        println!(
            "#columns\tteams\tlevel\topponent_level\tleader_character\tpartner_character\tmatches\twins\tdraws\t\
             losses\tfaults\tlife_lead_percent\trounds\tdrawn_rounds"
        );
        println!(
            "teams\t{level}\t{opponent_level}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            characters[0],
            characters[1],
            self.matches,
            self.wins,
            self.draws,
            self.losses,
            self.faults,
            self.life_lead / self.rounds.max(1) as i64,
            self.rounds,
            self.drawn_rounds,
        );
        println!(
            "#columns\tteam-seat\tlevel\topponent_level\tseat\tfought_ticks\topponent_changes\tticks_seeing_nobody\t\
             ticks_seeing_nobody_after_a_change\tchanges_followed_by_seeing_nobody\tdecisions\tdecisions_free\t\
             decisions_helpless\tfalls\tfalls_to_the_floor\tair_recoveries\tground_recoveries\tlying_ticks\t\
             get_hit_ticks\tno_control_ticks\toutcomes_given_up\twake_up_choices\trecoveries_tried\toutcomes\t\
             attacks_started\tstarts_over_the_rule\tcancels_tried\tcancels_entered\tcancels_dealt\tcancels_precommitted"
        );
        for (name, seat) in SEAT_COLUMN_NAMES.iter().zip(&self.seats) {
            let profile = &seat.profile;
            let columns = [
                seat.fought_ticks,
                seat.opponent_changes,
                seat.ticks_seeing_nobody,
                seat.ticks_seeing_nobody_after_a_change,
                seat.changes_followed_by_seeing_nobody,
                seat.decisions,
                seat.decisions_free,
                seat.decisions_helpless,
                profile.falls,
                profile.falls_to_the_floor,
                profile.air_recoveries,
                profile.ground_recoveries,
                profile.lying_ticks,
                profile.get_hit_ticks,
                profile.no_control_ticks,
                seat.outcomes_given_up,
                seat.wake_up_choices,
                seat.recoveries_tried,
                seat.outcomes,
                seat.attacks_started,
                seat.starts_over_the_rule,
                seat.cancels_tried,
                seat.cancels_entered,
                seat.cancels_dealt,
                seat.cancels_precommitted,
            ];
            let columns: Vec<String> = columns.iter().map(u32::to_string).collect();
            println!("team-seat\t{level}\t{opponent_level}\t{name}\t{}", columns.join("\t"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counted(opponent_changes: u32, ticks_seeing_nobody: u32) -> PlayerCounters {
        PlayerCounters {
            opponent_changes,
            ticks_seeing_nobody,
            ..PlayerCounters::default()
        }
    }

    #[test]
    fn ticks_seeing_nobody_count_as_after_a_change_only_right_after_one() {
        let mut watch = SeatWatch::default();
        // Nobody seen before any change: the first ticks of a fight.
        watch.watch(counted(0, 1), true);
        watch.watch(counted(0, 2), true);
        // A change, and nobody seen on its tick and the two after.
        watch.watch(counted(1, 3), true);
        watch.watch(counted(1, 4), true);
        watch.watch(counted(1, 5), true);
        // Long after it, a tick seeing nobody is not the change's.
        for _ in 0..SIGHTS_KEPT {
            watch.watch(counted(1, 5), true);
        }
        watch.watch(counted(1, 6), true);
        // A change after which it goes on seeing.
        watch.watch(counted(2, 6), true);
        let seen = watch.seen();
        assert_eq!(seen.opponent_changes, 2);
        assert_eq!(seen.ticks_seeing_nobody, 6);
        assert_eq!(seen.ticks_seeing_nobody_after_a_change, 3);
        assert_eq!(seen.changes_followed_by_seeing_nobody, 1);
    }

    #[test]
    fn the_measured_sides_seats_come_first_whichever_side_it_fought_on() {
        let seat = |opponent_changes: u32| SeatSeen {
            opponent_changes,
            ..SeatSeen::default()
        };
        let outcome = TeamOutcome {
            winner: Some(1),
            rounds: 2,
            drawn_rounds: 0,
            life_lead_of_first: -30,
            seats: [seat(1), seat(2), seat(3), seat(4)],
        };
        let mut tally = TeamTally::default();
        tally.add(&outcome, 1);
        assert_eq!((tally.wins, tally.losses, tally.life_lead), (1, 0, 30));
        assert_eq!(tally.seats.map(|seat| seat.opponent_changes), [3, 4, 1, 2]);
    }
}
