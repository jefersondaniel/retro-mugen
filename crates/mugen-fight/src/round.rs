//! [`Round`] and [`MatchScore`]: where a match is, as plain values a rollback copies.

use crate::round_cover::{RoundFade, SkipBars};
use crate::round_ending::{RoundEnding, RoundResult, WinPoses};
use crate::round_stage::RoundStage;
use crate::team::other_side;
use crate::{EndlessTeam, RootPlayer, SlowMotion, TeamProgress, Teams, WinIcon, SIDE_COUNT};

/// The part of a round it is, as `RoundState` numbers them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RoundPhase {
    /// 0: before the intro, for `start.waittime`, while the screen fades in. Characters already
    /// run their states.
    PreIntro,
    /// 1: characters play their intros, and the round is announced.
    Intro,
    /// 2: the fight, from its call. `RoundState` itself answers 1 until `ctrl.time`.
    Fight,
    /// 3: a knockout or the time running out has decided the round.
    PreOver,
    /// 4: win poses.
    Over,
}

impl RoundPhase {
    /// What `RoundState` reads.
    pub const fn number(self) -> i32 {
        self as i32
    }
}

/// The state of the round being fought.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Round {
    pub(crate) stage: RoundStage,
    /// Ticks left on the timer. Negative when the round has no limit.
    pub time_left: i32,
    pub slow_motion: SlowMotion,
    /// Its fade in or out, while one runs.
    pub(crate) fade: Option<RoundFade>,
    /// The bars of a skipped intro, while they close or open.
    pub(crate) bars: Option<SkipBars>,
    /// How each side is winning the round, or would be. It stands from when the round is settled.
    pub(crate) ways: [WonRound; SIDE_COUNT],
    /// Ticks the round has been fought for, which is what the life a side gets back for winning
    /// it goes by.
    pub fought_ticks: i32,
}

impl Round {
    /// A round about to start, with `time` ticks on its timer, on a black screen.
    pub(crate) fn new(time: i32) -> Self {
        Self {
            stage: RoundStage::START,
            time_left: time,
            slow_motion: SlowMotion::default(),
            fade: Some(RoundFade::out_of_black()),
            bars: None,
            // Follows Ikemen-GO, whose sides start each round winning it by a normal attack.
            ways: [WonRound::with(WinIcon::Normal); SIDE_COUNT],
            fought_ticks: 0,
        }
    }

    /// Whether the round's end has stopped taking damage, `over_hit_time` ticks into a decided
    /// round, or in its win poses.
    pub(crate) fn ended(&self, over_hit_time: i32) -> bool {
        self.ending()
            .is_some_and(|ending| ending.poses.is_some() || ending.ticks >= over_hit_time)
    }

    /// Which part of the round it is.
    pub fn phase(&self) -> RoundPhase {
        match self.stage {
            RoundStage::Opening { .. } => RoundPhase::PreIntro,
            RoundStage::Intros { .. } | RoundStage::RoundCall { .. } => RoundPhase::Intro,
            RoundStage::Fight { .. } => RoundPhase::Fight,
            RoundStage::Ended(RoundEnding { poses: None, .. }) => RoundPhase::PreOver,
            RoundStage::Ended(RoundEnding { poses: Some(_), .. }) => RoundPhase::Over,
        }
    }

    /// How many ticks the round's call has run, once the characters' intros are over and until
    /// the fight is called.
    pub fn call_ticks(&self) -> Option<i32> {
        match self.stage {
            RoundStage::RoundCall { ticks } => Some(ticks),
            _ => None,
        }
    }

    /// How many ticks the fight has run since it was called, until the round is decided.
    pub fn fight_ticks(&self) -> Option<i32> {
        match self.stage {
            RoundStage::Fight { ticks } => Some(ticks),
            _ => None,
        }
    }

    /// How many ticks the round's end has run, its win poses included: those knockout slow motion
    /// holds back don't count.
    pub fn ending_ticks(&self) -> Option<i32> {
        self.ending().map(|ending| ending.ticks)
    }

    /// How many ticks the win poses' part of the round's end has run.
    pub fn pose_ticks(&self) -> Option<i32> {
        self.poses().map(|poses| poses.ticks)
    }

    /// How many ticks have passed since the one that decided the round, those knockout slow motion
    /// held back included.
    pub fn ticks_since_decided(&self) -> Option<i32> {
        self.ending().map(|ending| ending.call_ticks - 1)
    }

    /// How the round ended, once it is decided.
    pub fn result(&self) -> Option<RoundResult> {
        self.ending().map(|ending| ending.result)
    }

    /// The sides the round counted as a win for, both or neither after a draw. `None` until it is
    /// counted, from when its result no longer changes.
    pub fn wins(&self) -> Option<[bool; SIDE_COUNT]> {
        self.ending()?.wins
    }

    /// Whether a knockout can still change who wins the round and how: it is fought, or it ended and
    /// isn't counted yet.
    pub(crate) fn is_open(&self) -> bool {
        match &self.stage {
            RoundStage::Fight { .. } => true,
            RoundStage::Ended(ending) => ending.wins.is_none(),
            _ => false,
        }
    }

    /// Whether how the round was won is settled: it is counted, and its win poses have started.
    pub fn is_settled(&self) -> bool {
        self.wins().is_some() && self.poses().is_some_and(|poses| poses.posing.is_some())
    }

    /// Its end, once it is decided.
    pub(crate) fn ending(&self) -> Option<&RoundEnding> {
        match &self.stage {
            RoundStage::Ended(ending) => Some(ending),
            _ => None,
        }
    }

    /// The same, to change.
    pub(crate) fn ending_mut(&mut self) -> Option<&mut RoundEnding> {
        match &mut self.stage {
            RoundStage::Ended(ending) => Some(ending),
            _ => None,
        }
    }

    /// The win poses' part of its end, once it has started.
    fn poses(&self) -> Option<&WinPoses> {
        self.ending()?.poses.as_ref()
    }

    /// How dark the round's fade makes the screen, from 0, as it is, to 1, black.
    pub fn darkness(&self) -> f32 {
        self.fade.map_or(0.0, |fade| fade.darkness())
    }

    /// How far the bars of a skipped intro have closed, from 0 to 1, where they meet. `None` when
    /// there are none.
    pub fn bars_closed(&self) -> Option<f32> {
        self.bars.map(|bars| bars.closed())
    }

    /// Whether a button was pressed to skip the intro, and the skip has neither landed nor come
    /// too late.
    pub fn intro_skip_pressed(&self) -> bool {
        self.stage.intro_skip_pressed()
    }

    /// A press to skip the intro: bars close over `closing_time` ticks, and the skip lands once
    /// they have, if the round is still before its call.
    pub(crate) fn skip_intro(&mut self, closing_time: i32) {
        self.stage.press_intro_skip();
        self.bars = Some(SkipBars::closing_over(closing_time));
    }

    /// Whether the bars of a skip are still closing or opening.
    pub(crate) fn moves_bars(&self) -> bool {
        self.bars.is_some_and(|bars| bars.are_moving())
    }
}

/// How a round was won, for its icon: the icon and whether the winner lost no life.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WonRound {
    pub icon: WinIcon,
    pub perfect: bool,
}

impl WonRound {
    /// Won with `icon`, not perfect.
    pub(crate) const fn with(icon: WinIcon) -> Self {
        Self { icon, perfect: false }
    }
}

/// How one side won each of its rounds, in the order it won them. Follows Ikemen-GO, which keeps
/// a side's wins in a list that grows with each: no number of rounds bounds what is kept.
///
/// A copy has the room its source has, so that neither a win nor a save over an older copy
/// allocates once the room is there. Each round starts by making sure of room for one more win
/// ([`make_room`](Self::make_room)), which only grows the list of a side that meets survival's
/// endless team: any other has room for every win the match needs from its start.
#[derive(PartialEq, Eq, Debug, Default)]
pub struct WonRounds {
    rounds: Vec<WonRound>,
}

impl WonRounds {
    /// None won yet, with room for `wins`.
    fn with_room_for(wins: usize) -> Self {
        Self {
            rounds: Vec::with_capacity(wins),
        }
    }

    /// Room for one win more than it has.
    pub(crate) fn make_room(&mut self) {
        self.rounds.reserve(1);
    }

    /// Every round won, in order.
    pub fn as_slice(&self) -> &[WonRound] {
        &self.rounds
    }

    /// One more round won.
    pub fn push(&mut self, won: WonRound) {
        self.rounds.push(won);
    }

    /// How many rounds it has won.
    pub fn count(&self) -> i32 {
        i32::try_from(self.rounds.len()).unwrap_or(i32::MAX)
    }
}

impl Clone for WonRounds {
    /// With the room it has, so that saving over the copy allocates nothing.
    fn clone(&self) -> Self {
        let mut copy = Self::with_room_for(self.rounds.capacity());
        copy.rounds.extend_from_slice(&self.rounds);
        copy
    }

    /// Into the room the older copy has, made as much as `source` has when it is less.
    fn clone_from(&mut self, source: &Self) {
        self.rounds.clear();
        self.rounds.reserve_exact(source.rounds.capacity());
        self.rounds.extend_from_slice(&source.rounds);
    }
}

crate::digest_fields!(WonRounds { rounds });

/// How a match ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MatchOutcome {
    /// The side won it.
    Won(usize),
    /// Both sides reached the wins they needed with the same round. Follows Ikemen-GO: nobody
    /// wins it.
    Drawn,
}

/// What a match has counted so far. It lasts from round to round.
#[derive(PartialEq, Eq, Debug)]
pub struct MatchScore {
    /// What `RoundNo` answers, from 1.
    pub round_number: i32,
    /// Drawn rounds that counted as a win for neither side.
    pub draws: i32,
    /// How many rounds each side has won, draws that counted as wins included.
    pub wins: [i32; SIDE_COUNT],
    /// How each side won each of its rounds, which its icons show: one behind
    /// [`wins`](Self::wins) from when a round is counted until how it was won is settled.
    pub won_rounds: [WonRounds; SIDE_COUNT],
    /// The side that won the match, once it is over.
    pub winner: Option<usize>,
    /// Whether the match is over with nobody winning it, as both sides reached the wins they
    /// needed with the same round.
    pub drawn: bool,
    /// How many rounds each side needs to win the match, which is how many win icons it shows.
    pub wins_needed: [i32; SIDE_COUNT],
    /// How far each side's team has got through its members, and their order.
    pub teams: [TeamProgress; SIDE_COUNT],
    /// Survival's computer team: its member fighting and the next, when the match has one.
    pub endless: Option<EndlessTeam>,
}

impl MatchScore {
    /// A match about to start between `teams`, each side needing `wins_needed` rounds.
    pub fn new(teams: &Teams, wins_needed: [i32; SIDE_COUNT]) -> Self {
        Self {
            round_number: 1,
            draws: 0,
            wins: [0; SIDE_COUNT],
            won_rounds: std::array::from_fn(|side| {
                // A side facing survival's endless team never wins the match, so it has no number
                // of wins to make room for: its list grows as it wins.
                let without_end = teams.is_endless(other_side(side));
                let room = if without_end { 0 } else { wins_needed[side] };
                let mut won = WonRounds::with_room_for(usize::try_from(room).unwrap_or(0));
                won.make_room();
                won
            }),
            winner: None,
            drawn: false,
            wins_needed,
            teams: std::array::from_fn(|side| {
                if teams.is_endless(side) {
                    TeamProgress::endless(teams.member_count(side))
                } else {
                    TeamProgress::new(teams.member_count(side))
                }
            }),
            endless: teams.endless().map(|endless| {
                let leader = teams.leader_of(endless.side);
                let roots = &teams.roots()[leader..leader + teams.count_on(endless.side)];
                let mut first = crate::EndlessMember {
                    palette_numbers: [roots[0].palette_number; crate::MOST_ROOTS_A_SIDE],
                    controllers: [roots[0].controller; crate::MOST_ROOTS_A_SIDE],
                };
                for (index, root) in roots.iter().enumerate() {
                    first.palette_numbers[index] = root.palette_number;
                    first.controllers[index] = root.controller;
                }
                EndlessTeam::new(first)
            }),
        }
    }

    /// The root player in `slot` of `teams` as it fights now: for a side in turns as its member
    /// fighting, for an endless team as the member it was given, in its seat.
    pub fn fighting(&self, teams: &Teams, slot: usize) -> RootPlayer {
        let root = teams.fighting(slot, &self.teams);
        let (Some(seats), Some(endless)) = (teams.endless(), &self.endless) else {
            return root;
        };
        if seats.side != root.side {
            return root;
        }
        let index_on_side = slot - teams.leader_of(root.side);
        let seat = self.teams[root.side].fighting_member();
        let character = seats.character(seat, index_on_side, teams.count_on(root.side));
        root.fought_by(endless.fighting.as_member(index_on_side, character))
    }

    /// Whether the match has ended, won or drawn, which is when the fight is left.
    pub fn is_over(&self) -> bool {
        self.winner.is_some() || self.drawn
    }

    /// Counts another round, with room for either side to win it.
    pub(crate) fn start_next_round(&mut self) {
        self.round_number += 1;
        for won in &mut self.won_rounds {
            won.make_room();
        }
    }

    /// How the match ended by the rounds counted, `None` while it goes on. Follows Ikemen-GO: a
    /// side that has won none hasn't won the match, whatever it needs.
    pub fn outcome(&self) -> Option<MatchOutcome> {
        let has_won = |side: usize| self.wins[side] > 0 && self.wins[side] >= self.wins_needed[side];
        match (has_won(0), has_won(1)) {
            (true, true) => Some(MatchOutcome::Drawn),
            (true, false) => Some(MatchOutcome::Won(0)),
            (false, true) => Some(MatchOutcome::Won(1)),
            (false, false) => None,
        }
    }
}

impl Clone for MatchScore {
    fn clone(&self) -> Self {
        Self {
            round_number: self.round_number,
            draws: self.draws,
            wins: self.wins,
            won_rounds: self.won_rounds.clone(),
            winner: self.winner,
            drawn: self.drawn,
            wins_needed: self.wins_needed,
            teams: self.teams,
            endless: self.endless,
        }
    }

    /// Over an older copy it allocates nothing while the record of wins fits the room that copy
    /// has. Naming every field means a new one can't be left out of a save.
    fn clone_from(&mut self, source: &Self) {
        let Self {
            round_number,
            draws,
            wins,
            won_rounds,
            winner,
            drawn,
            wins_needed,
            teams,
            endless,
        } = source;
        self.round_number = *round_number;
        self.draws = *draws;
        self.wins = *wins;
        for (kept, source) in self.won_rounds.iter_mut().zip(won_rounds) {
            kept.clone_from(source);
        }
        self.winner = *winner;
        self.drawn = *drawn;
        self.wins_needed = *wins_needed;
        self.teams = *teams;
        self.endless = *endless;
    }
}

crate::digest_fields!(Round {
    stage,
    time_left,
    slow_motion,
    fade,
    bars,
    ways,
    fought_ticks,
});
crate::digest_fields!(WonRound { icon, perfect });
crate::digest_fields!(MatchScore {
    round_number,
    draws,
    wins,
    won_rounds,
    winner,
    drawn,
    wins_needed,
    teams,
    endless,
});

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state_digest::StateDigest;

    fn digest_of(value: &impl StateDigest) -> u64 {
        let mut hasher = crate::state_digest::StateHasher::new();
        value.digest_into(&mut hasher);
        hasher.finish()
    }

    const PERFECT_THROW: WonRound = WonRound {
        icon: WinIcon::Throw,
        perfect: true,
    };

    #[test]
    fn every_win_is_kept_however_many() {
        const WINS: usize = 30;
        let mut score = MatchScore::new(&Teams::versus(), [2; SIDE_COUNT]);
        let won = |win: usize| WonRound::with(WinIcon::ALL[win % WinIcon::ALL.len()]);
        for win in 0..WINS {
            score.won_rounds[0].push(won(win));
        }
        assert_eq!(score.won_rounds[0].count(), WINS as i32);
        let expected: Vec<WonRound> = (0..WINS).map(won).collect();
        assert_eq!(score.won_rounds[0].as_slice(), expected);
        assert_eq!(score.won_rounds[1].as_slice(), []);
    }

    #[test]
    fn a_match_goes_to_the_side_with_the_wins_it_needs_and_to_nobody_when_both_have_them() {
        let outcome_with = |wins, wins_needed| {
            let mut score = MatchScore::new(&Teams::versus(), wins_needed);
            score.wins = wins;
            score.outcome()
        };
        assert_eq!(outcome_with([1, 1], [2, 2]), None);
        assert_eq!(outcome_with([2, 1], [2, 2]), Some(MatchOutcome::Won(0)));
        assert_eq!(outcome_with([1, 2], [2, 2]), Some(MatchOutcome::Won(1)));
        assert_eq!(outcome_with([2, 2], [2, 2]), Some(MatchOutcome::Drawn));
        assert_eq!(outcome_with([0, 0], [0, 0]), None, "nobody has won a round");
        assert_eq!(outcome_with([0, 1], [0, 0]), Some(MatchOutcome::Won(1)));
    }

    #[test]
    fn the_digest_changes_with_the_wins_and_with_the_ways_of_winning() {
        let digest_after = |wins: &[WonRound]| {
            let mut score = MatchScore::new(&Teams::versus(), [5; SIDE_COUNT]);
            for won in wins {
                score.won_rounds[0].push(*won);
            }
            digest_of(&score)
        };
        let plain_throw = WonRound::with(WinIcon::Throw);
        let plain_hyper = WonRound::with(WinIcon::Hyper);
        let digests = [
            digest_after(&[]),
            digest_after(&[plain_throw]),
            digest_after(&[PERFECT_THROW]),
            digest_after(&[plain_hyper]),
            digest_after(&[plain_hyper, plain_hyper]),
        ];
        for (index, digest) in digests.iter().enumerate() {
            assert!(!digests[..index].contains(digest), "{index}");
        }
        let mut round = Round::new(0);
        let before = digest_of(&round);
        round.ways[1] = plain_throw;
        assert_ne!(digest_of(&round), before);
    }

    #[test]
    fn a_save_has_the_room_of_what_it_saves_before_a_win_needs_it() {
        let mut score = MatchScore::new(&Teams::versus(), [0; SIDE_COUNT]);
        let mut saved = score.clone();
        for win in 0..40 {
            score.won_rounds[0].make_room();
            saved.clone_from(&score);
            let room = [&score, &saved].map(|score| score.won_rounds[0].rounds.capacity());
            score.won_rounds[0].push(PERFECT_THROW);
            saved.clone_from(&score);
            assert_eq!(saved, score);
            let room_now = [&score, &saved].map(|score| score.won_rounds[0].rounds.capacity());
            assert_eq!(room_now, room, "no new room for win {win}");
        }
    }
}
