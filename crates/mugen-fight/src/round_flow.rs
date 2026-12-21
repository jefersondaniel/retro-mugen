//! What a round does on each tick before players run: deciding it, moving through its phases,
//! giving and taking control, announcing, and counting it into the match.

use mugen_expressions::{cell, HitAttributes, MoveType, StateType, TeamMode};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_sounds::SoundId;
use mugen_states::{Assertion, Assertions};

use crate::announcements::AnnouncementKind;
use crate::fight_tick::FightWorld;
use crate::round::{MatchOutcome, RoundPhase, WonRound};
use crate::round_cover::{RoundFade, SkipBars, ROUND_FADE_TIME};
use crate::round_ending::{LifeBack, RootsWaiting, RoundEnding, WinPoses};
use crate::round_stage::RoundStage;
use crate::team::other_side;
use crate::{
    Controller, Facing, FightColors, FightData, FightPauses, FightSound, FightSoundFile, FightState, RoundEndSounds,
    RoundResult, ScreenShake, StoppedSounds, Teams, WinIcon, SIDE_COUNT,
};

/// `shutter.time` when it isn't written: how long the bars a skipped intro closes take to close,
/// and as long to open again, in every round. Follows Ikemen-GO's default.
const DEFAULT_SHUTTER_TIME: i32 = 15;
/// How long the round's end waits for players to be ready for the win poses, at most. Follows
/// Ikemen-GO, whose `over.forcewintime` is this unless written.
const READY_WAIT_LIMIT: i32 = 900;
/// What a round's tick adds to its clocks once its phase has run. The round's announcements,
/// which come after players run, take it back to read the time the tick had. Follows Ikemen-GO:
/// a sound plays on the tick its `*.sndtime` names, and an element shows from the tick its
/// `*.time` names, with nothing added but the delay `KO.time` and `KO.sndtime` are read with.
/// The round end's calls count every tick with the same step (see
/// [`FightState::call_round_end`]).
const CLOCK_STEP: i32 = 1;
/// The scale a time over rates each side's life on: its share of what it can have, in
/// thousandths, rounded. Follows Ikemen-GO, which rounds there so that a calculation error never
/// decides a round.
const LIFE_RATING_SCALE: f32 = 1000.0;
/// How many ticks after the win poses' end time less its own length the fade out starts: on the
/// tick after `RoundNotOver` last held the round. Follows Ikemen-GO.
const FADE_OUT_DELAY: i32 = 1;
/// The most life points a round's winner gets back on one tick. Follows Ikemen-GO.
const LIFE_BACK_PER_TICK: i32 = 3;
/// The buttons that skip an intro or win poses: the attack buttons, not start or directions.
const SKIP_BUTTONS: ButtonSet = ButtonSet::EMPTY
    .with(PlayerButton::A)
    .with(PlayerButton::B)
    .with(PlayerButton::C)
    .with(PlayerButton::X)
    .with(PlayerButton::Y)
    .with(PlayerButton::Z);

/// The state a player lies in once knocked out, which counts as ready for the win poses.
const KNOCKED_OUT_STATE: i32 = 5150;
const STANDING_STATE: i32 = 0;
const WIN_STATE: i32 = 180;
const LOSE_STATE: i32 = 170;
const DRAW_STATE: i32 = 175;
/// How loud the fight screen's sounds play, before the configured volumes.
const FIGHT_SCREEN_VOLUME: f32 = 1.0;

/// What a tick's round step leaves the rest of the tick to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RoundStep {
    /// The round goes on: players run.
    GoesOn,
    /// The round has ended and another starts: nothing else runs this tick.
    NextRound,
    /// The match has ended: nothing else runs, and the fight is left.
    MatchOver,
}

/// What a stage of the round does with the rest of the tick.
enum StageOutcome {
    /// It goes on next tick.
    Stays,
    /// It gives way to another, which runs at once.
    Next(RoundStage),
    /// The round is over.
    Ends(RoundStep),
}

impl FightWorld<'_> {
    /// The round's part of a tick, before players run. What state code asserted on the last tick
    /// is still in force.
    ///
    /// The order is our own: the result is decided again first; then a skipped intro whose bars
    /// have closed lands; then the round's stage runs, with any it gives way to running in the same
    /// tick from its clock's start. Last, what the round's end stops is held, the knockout's slow
    /// motion moves on a tick, and the stage's clock advances. Ikemen-GO decides the result after
    /// the timer, and lands a skipped intro at the end of the tick.
    pub(crate) fn step_round(&mut self) -> RoundStep {
        let decided = self.decide_round();
        if let Some(result) = decided {
            self.change_result(result);
        }
        self.follow_intro_skip();
        loop {
            match self.run_stage(decided) {
                StageOutcome::Stays => break,
                StageOutcome::Next(stage) => self.round.stage = stage,
                StageOutcome::Ends(step) => return step,
            }
        }
        self.hold_input_at_the_round_end();
        let round = &mut *self.round;
        // Follows Ikemen-GO: slow motion's time counts down with every tick of the round's end
        // that runs, whether `NoKOSlow` lets it run at full speed or not.
        if round.ending().is_some() {
            round.slow_motion.follow(self.data.fight_screen.round.slow_time);
        }
        round.slow_motion.end_tick();
        round.stage.end_tick(round.moves_bars());
        RoundStep::GoesOn
    }

    /// Runs the round's stage for this tick, on which the round is `decided` so far.
    fn run_stage(&mut self, decided: Option<RoundResult>) -> StageOutcome {
        self.count_round_at_its_time();
        match self.round.stage {
            RoundStage::Opening { ticks, skip_pressed } => self.opening(ticks, skip_pressed),
            RoundStage::Intros { .. } => self.intros(),
            RoundStage::RoundCall { ticks } => self.round_call(ticks),
            RoundStage::Fight { ticks } => self.fight(ticks, decided),
            RoundStage::Ended(ending) => match ending.poses {
                None => self.wait_for_the_win_poses(ending),
                Some(poses) => self.win_poses(poses, ending.result.winner()),
            },
        }
    }

    /// How many ticks after its call the fight starts: `RoundState` becomes 2, the timer runs, the
    /// round can be decided, and the round gives control if it gives any. `ctrl.time`, or none in a
    /// demo fight. Follows Ikemen-GO, whose demo skips the fight's call and the wait after it. Our
    /// own choice for a `ctrl.time` below 0, which gives no control
    /// ([`control_time`](crate::FightScreenRound::control_time)): at once, as for 0. Ikemen-GO
    /// waits a tick for both.
    fn fight_start_time(&self) -> i32 {
        if self.rules.demo {
            0
        } else {
            self.data.fight_screen.round.control_time.unwrap_or(0)
        }
    }

    /// Whether the fight has started, so that the round can be decided.
    fn fight_started(&self) -> bool {
        let start_time = self.fight_start_time();
        self.round.fight_ticks().is_some_and(|ticks| ticks >= start_time)
    }

    /// `RoundState` 0, for `start.waittime`. The intros' first tick is the players' own: they run in
    /// it, at `RoundState` 1, before the round looks at whether one asserts `Intro`, so that a
    /// character can before anything is called. Follows Ikemen-GO.
    fn opening(&mut self, ticks: i32, skip_pressed: bool) -> StageOutcome {
        let round = &mut *self.round;
        if ticks >= self.data.fight_screen.round.start_wait_time {
            round.stage = RoundStage::Intros { skip_pressed };
        }
        StageOutcome::Stays
    }

    /// The characters' intros, for as long as one asserts `Intro`. On the first tick none does,
    /// the round's call starts, and `Intro` holds nothing from then on: nor does a press to skip
    /// the intros whose bars are still closing, which came too late. Follows Ikemen-GO.
    fn intros(&mut self) -> StageOutcome {
        if self.assertions.contains(Assertion::Intro) {
            return StageOutcome::Stays;
        }
        StageOutcome::Next(RoundStage::RoundCall { ticks: 0 })
    }

    /// The round's call, `ticks` ticks into it.
    ///
    /// Follows Ikemen-GO: the numbered round's sound plays `round.sndtime` ticks into it, its
    /// element shows from `round.time`, and the fight is called, with players back where they
    /// start, `callfight.time` ticks after that element starts to show
    /// ([`fight_call_time`](crate::FightScreenRound::fight_call_time)). A demo fight skips it all. While
    /// the bars of a skip are closing or opening, it stands still, and so does the wait for
    /// control, which only starts once the call is over.
    fn round_call(&mut self, ticks: i32) -> StageOutcome {
        if self.round.moves_bars() {
            return StageOutcome::Stays;
        }
        let definition = &self.data.fight_screen.round;
        if !self.rules.demo {
            if ticks == definition.round_sound_time {
                if let Some(sound) = definition.round_sound(self.score.round_number) {
                    self.play_fight_screen_sound(sound);
                }
            }
            if ticks < definition.fight_call_time() {
                return StageOutcome::Stays;
            }
        }
        self.place_players();
        StageOutcome::Next(RoundStage::Fight { ticks: 0 })
    }

    /// The fight, `ticks` ticks after its call: the timer, its sound, control, and its end once
    /// the round is `decided`, as it came to the tick or by the timer now.
    fn fight(&mut self, ticks: i32, mut decided: Option<RoundResult>) -> StageOutcome {
        let definition = &self.data.fight_screen.round;
        let start_time = self.fight_start_time();
        let round = &mut *self.round;
        let counts_down = self.pauses.in_force.is_none()
            && ticks >= start_time
            && round.time_left > 0
            && !self.assertions.contains(Assertion::TimerFreeze);
        if counts_down {
            round.time_left -= 1;
            // Follows Ikemen-GO: the ticks the timer counts are the round's time fought, which
            // the life a side gets back for winning it goes by.
            round.fought_ticks += 1;
            // Follows Ikemen-GO: a timer that runs out decides the round on that very tick, the
            // tick the fight starts included.
            if round.time_left == 0 {
                decided = self.decide_round();
            }
        } else if round.time_left == 0 && ticks >= start_time && decided.is_none() {
            // Follows Ikemen-GO: a round given no time at all is over by time once the fight
            // starts, as one whose timer runs out.
            decided = self.decide_round();
        }
        // Follows Ikemen-GO: a demo fight has no call of the fight, and so no sound of it.
        if !self.rules.demo && ticks == definition.fight_sound_time {
            if let Some(sound) = definition.fight_sound {
                self.play_fight_screen_sound(sound);
            }
        }
        if ticks == start_time && definition.control_time.is_some() {
            for slot in 0..self.players.root_count() {
                self.give_control(slot);
            }
        }
        // Follows Ikemen-GO: a round is decided only once the fight starts, and then leaves the
        // fight at once. A knockout `NoKO` holds back, or any in a demo fight, never knocks
        // anyone out, so it decides nothing.
        let Some(result) = decided else {
            return StageOutcome::Stays;
        };
        // Follows Ikemen-GO: slow motion follows a knockout that leaves time on the clock, never
        // a time over. `NoKOSlow` doesn't stop it from starting: on each tick it is in force,
        // the tick runs at full speed (see `announce`) while slow motion's time counts down.
        if self.round.time_left != 0 {
            self.round.slow_motion.start(definition.slow_time);
        }
        StageOutcome::Next(RoundStage::Ended(RoundEnding::of(result)))
    }

    /// `RoundState` 3: the round's end, before its win poses' part, which starts once
    /// `over.waittime` has passed and every root player is ready for it, or has had long enough.
    /// Follows Ikemen-GO, but for a player that has left the state 5150 for one of its own: that one
    /// isn't ready until it is back there. Characters' authors found that the win poses wait for it:
    /// <https://w.atwiki.jp/mugencns/pages/17.html> and
    /// https://mugenguild.com/forum/topics/death-animation-problem-190905.msg2487238.html#msg2487238
    fn wait_for_the_win_poses(&mut self, ending: RoundEnding) -> StageOutcome {
        let definition = &self.data.fight_screen.round;
        let ticks = ending.ticks;
        // Follows Ikemen-GO: the knockout's slow motion moves on with every tick of the round's
        // end that runs, and input stops as `hold_input_at_the_round_end` says: both in
        // `step_round`. The KO, DKO or TO call counts every tick (`FightState::call_round_end`).
        let ready = self.players.roots().iter().all(|player| {
            let standing_idle = player.has_control()
                && player.state_type() == StateType::Standing
                && player.move_type() == MoveType::Idle;
            standing_idle || (player.state_number() == KNOCKED_OUT_STATE && player.time() > 0)
        });
        if (ticks < READY_WAIT_LIMIT && !ready) || ticks < definition.over_wait_time {
            return StageOutcome::Stays;
        }
        // Helpers keep theirs: the round gives and takes only the root players' control.
        for player in self.players.roots_mut() {
            player.cells[cell::CONTROL] = 0;
        }
        // Follows Ikemen-GO: the knockout's slow motion runs on into the win poses for what it
        // has left.
        StageOutcome::Next(RoundStage::Ended(RoundEnding {
            poses: Some(WinPoses::lasting(definition.over_time)),
            ..ending
        }))
    }

    /// `RoundState` 4, for a round `winner` won, or nobody: at `over.wintime` its players go to
    /// their poses, which settles how it was won; then the screen fades out, and the round is over.
    fn win_poses(&mut self, mut poses: WinPoses, winner: Option<usize>) -> StageOutcome {
        let definition = &self.data.fight_screen.round;
        let poses_start = poses.ticks == definition.over_win_time;
        if poses_start {
            poses.posing = Some(std::array::from_fn(|slot| self.stands(slot)));
        }
        if let Some(waiting) = &mut poses.posing {
            self.send_to_win_poses(waiting, winner);
        }
        // Follows Ikemen-GO: while asserted, and nobody skipped the win poses, the round is held
        // just before its fade out starts, which starts on the tick after the assertion stops.
        if self.assertions.contains(Assertion::RoundNotOver) && !poses.skipped {
            poses.ends_at = poses.ends_at.max(poses.ticks + ROUND_FADE_TIME);
        }
        // The fade out to black, so that it starts once nothing holds the round any longer.
        if poses.ticks == poses.ends_at + FADE_OUT_DELAY - ROUND_FADE_TIME {
            self.round.fade = Some(RoundFade::to_black());
        }
        self.recover_life(&mut poses, LIFE_BACK_PER_TICK);
        if let Some(ending) = self.round.ending_mut() {
            ending.poses = Some(poses);
        }
        if poses_start && self.round.is_settled() {
            self.settle_round();
        }
        if poses.ticks < poses.ends_at {
            return StageOutcome::Stays;
        }
        // Our own rule: a round that ends before `over.hittime`, or before its win poses start, is
        // counted and settled as it ends. Ikemen-GO never counts such a draw, so a match of them
        // never ends.
        self.count_round();
        if poses.posing.is_none() {
            self.settle_round();
        }
        self.recover_life(&mut poses, i32::MAX);
        // Our own rule: the round's last tick is black, as the next one's first, so that nothing
        // of the stage shows between them, and a match that is over stays black. Ikemen-GO's fade
        // is a step short of black there.
        self.round.fade = Some(RoundFade::black());
        match self.score.outcome() {
            Some(MatchOutcome::Won(side)) => {
                self.score.winner = Some(side);
                return StageOutcome::Ends(RoundStep::MatchOver);
            }
            Some(MatchOutcome::Drawn) => {
                self.score.drawn = true;
                return StageOutcome::Ends(RoundStep::MatchOver);
            }
            None => {}
        }
        for player in self.players.roots_mut() {
            player.cells[cell::ROUNDS_EXISTED] = player.cells[cell::ROUNDS_EXISTED].saturating_add(1);
        }
        StageOutcome::Ends(RoundStep::NextRound)
    }

    /// Who wins the round and how, `None` while nobody has.
    ///
    /// A side knocked out has lost, and no life it gets back changes that. Until the round is
    /// counted another knockout can still change who wins and how, and after a time over so can the
    /// lives as they are now. One side knocked out is a knockout, both a double one, and either goes
    /// before the time. From the count on nothing changes it.
    ///
    /// Follows Ikemen-GO, but for how long a knockout can still change it, which is Ikemen-GO's
    /// first tick only. That it can until the round is counted is what the stock `fight.def` says of
    /// `over.hittime`, "Time after KO that players can still damage each other (for double KO)", and
    /// what authors found: <https://w.atwiki.jp/mugencns/pages/108.html>. That life given back
    /// changes nothing is Ikemen-GO's rule; the same page tells of a side brought back with a debug
    /// key that then won.
    ///
    /// Follows Ikemen-GO for which side is knocked out (see
    /// [`side_knocked_out`](Self::side_knocked_out)), and for a perfect win: a knockout's once
    /// its side has all its life, a time over's while it has.
    fn decide_round(&mut self) -> Option<RoundResult> {
        let is_open = self.fight_started() || (self.round.ending().is_some() && self.round.is_open());
        if !is_open {
            return self.round.result();
        }
        let knocked_out: [bool; SIDE_COUNT] = std::array::from_fn(|side| self.side_knocked_out(side));
        let result = match knocked_out {
            [true, true] => RoundResult::DoubleKnockOut,
            [false, true] => RoundResult::KnockOut { winner: 0 },
            [true, false] => RoundResult::KnockOut { winner: 1 },
            [false, false] if self.round.time_left == 0 => {
                self.round.ways = [WonRound::with(WinIcon::Time); SIDE_COUNT];
                let winner = self.time_over_winner();
                if let Some(winner) = winner {
                    self.round.ways[winner].perfect = self.side_has_full_life(winner);
                }
                return Some(RoundResult::TimeOver { winner });
            }
            [false, false] => return self.round.result(),
        };
        for side in (0..SIDE_COUNT).filter(|side| knocked_out[other_side(*side)]) {
            // A knockout that names no way of winning takes the place of a time over's all the same.
            if self.round.ways[side].icon == WinIcon::Time {
                self.round.ways[side] = WonRound::with(WinIcon::Normal);
            }
            self.round.ways[side].perfect |= self.side_has_full_life(side);
        }
        Some(result)
    }

    /// The round's end goes on as `result`. What it announced of another result that still shows
    /// shows this one's, with no second sound. Follows Ikemen-GO.
    fn change_result(&mut self, result: RoundResult) {
        let Some(ending) = self.round.ending_mut() else {
            return;
        };
        let before = std::mem::replace(&mut ending.result, result);
        if before == result {
            return;
        }
        let data = self.data;
        let (definition, animations) = (&data.fight_screen.round, &data.fight_screen.animations);
        self.announcements
            .change(end_call(before), Some(end_call(result)), definition, animations);
        if let Some(win_before) = win_call(before, &data.teams) {
            self.announcements
                .change(win_before, win_call(result, &data.teams), definition, animations);
        }
    }

    /// Whether `side` is knocked out: none of its root players stands, or one whose knockout
    /// loses its side the round has fallen.
    fn side_knocked_out(&self, side: usize) -> bool {
        let mut standing = false;
        for (slot, player) in self.players.roots().iter().enumerate() {
            if !player.in_use || player.side != side {
                continue;
            }
            if player.cells[cell::ALIVE] != 0 {
                standing = true;
            } else if self.loses_its_side_when_knocked_out(slot) {
                return true;
            }
        }
        !standing
    }

    /// Whether the knockout of the root player in `slot` loses its side the round, whoever of
    /// the side still stands. Follows Ikemen-GO's rule for Simul: a person's player does, unless
    /// `[Options] Team.LoseOnKO` lets a computer partner fight on.
    fn loses_its_side_when_knocked_out(&self, slot: usize) -> bool {
        let player = &self.players[slot];
        self.data.teams.mode_of(player.side) == TeamMode::Simultaneous
            && !self.rules.ai_partner_keeps_fighting
            && matches!(player.controller, Controller::Person { .. })
    }

    /// The side a time over gives the round to, `None` for a draw. Follows Ikemen-GO: the side
    /// rated higher, or of two rated alike, the one with all its life when the other hasn't.
    fn time_over_winner(&self) -> Option<usize> {
        let ratings: [i32; SIDE_COUNT] = std::array::from_fn(|side| self.life_rating(side));
        if ratings[0] != ratings[1] {
            return ratings.iter().position(|rating| *rating == ratings[0].max(ratings[1]));
        }
        let full: [bool; SIDE_COUNT] = std::array::from_fn(|side| self.side_has_full_life(side));
        if full[0] != full[1] {
            return full.iter().position(|full| *full);
        }
        None
    }

    /// What a time over rates `side` at. Follows Ikemen-GO: the share of its life each of its
    /// root players has left, averaged over them, on [`LIFE_RATING_SCALE`] and rounded.
    fn life_rating(&self, side: usize) -> i32 {
        let on_side = || {
            self.players
                .roots()
                .iter()
                .filter(move |player| player.in_use && player.side == side)
        };
        let count = on_side().count().max(1) as f32;
        let share: f32 = on_side()
            .map(|player| player.life() as f32 / count / player.life_maximum().max(1) as f32)
            .sum();
        (share * LIFE_RATING_SCALE).round() as i32
    }

    /// Whether every root player of `side` has all its life, which makes a win perfect.
    fn side_has_full_life(&self, side: usize) -> bool {
        self.players
            .roots()
            .iter()
            .filter(|player| player.in_use && player.side == side)
            .all(|player| player.life() == player.life_maximum())
    }

    /// At `ctrl.time`: control, and the standing state in its own states, for the root player in
    /// `slot` if it is still standing.
    fn give_control(&mut self, slot: usize) {
        let player = &mut self.players[slot];
        if player.cells[cell::ALIVE] == 0 {
            return;
        }
        player.cells[cell::CONTROL] = 1;
        if player.state_number() != STANDING_STATE {
            self.go_to_own_state(slot, STANDING_STATE);
        }
    }

    /// Back in its own states, at `number`.
    fn go_to_own_state(&mut self, slot: usize, number: i32) {
        self.players[slot].state_owner = self.players[slot].character;
        self.change_state(slot, number);
    }

    /// Root players back where the stage starts their player numbers, still, facing as it says.
    pub(crate) fn place_players(&mut self) {
        let stage_scale = self.data.stage_scale();
        let data = self.data;
        for player in self.players.roots_mut() {
            let start = data.stage_start(player.player_number);
            player.velocity = mugen_geometry::GameVector::ZERO;
            player.position = stage_scale.to_game(mugen_geometry::LocalVector::new(
                start.start_x as f64,
                start.start_y as f64,
            ));
            let facing = Facing::from_stage(start.facing);
            if player.facing != facing {
                player.set_facing(facing);
            }
        }
    }

    /// Whether the root player in `slot` is in the fight and still standing.
    fn stands(&self, slot: usize) -> bool {
        let root = self.players.roots().get(slot);
        root.is_some_and(|player| player.in_use && player.cells[cell::ALIVE] != 0)
    }

    /// Sends the root players still `waiting` for their win poses to them, in their own states: the
    /// win, lose or draw state of a round `winner` won, or nobody.
    ///
    /// Follows Ikemen-GO: each root player that stood as the poses started goes once; one in a
    /// hit pause waits for it to end, and one knocked out since goes nowhere. Input comes back as
    /// [`hold_input_at_the_round_end`](Self::hold_input_at_the_round_end) says.
    fn send_to_win_poses(&mut self, waiting: &mut RootsWaiting, winner: Option<usize>) {
        for (slot, waits) in waiting.iter_mut().enumerate() {
            if !*waits {
                continue;
            }
            let stands = self.stands(slot);
            let player = &self.players[slot];
            if stands && player.cells[cell::HIT_PAUSE_TIME] > 0 {
                continue;
            }
            *waits = false;
            if !stands {
                continue;
            }
            let state = match winner {
                Some(side) if side == player.side => WIN_STATE,
                Some(_) => LOSE_STATE,
                None => DRAW_STATE,
            };
            self.go_to_own_state(slot, state);
        }
    }

    /// Whether players act on their buttons now, in the round's end. Follows Ikemen-GO: not from
    /// the tick before the win-pose phase can start (`over.waittime` into the round's end) to
    /// the first tick of the win poses, and never again once the timer has run out.
    fn input_waits(&self) -> bool {
        let definition = &self.data.fight_screen.round;
        let round = &*self.round;
        if round.time_left == 0 {
            return true;
        }
        round.ending().is_some_and(|ending| match ending.poses {
            None => ending.ticks + CLOCK_STEP >= definition.over_wait_time,
            Some(poses) => poses.ticks <= definition.over_win_time,
        })
    }

    /// In the round's end, stops or gives back every player's buttons, helpers' too, as
    /// [`input_waits`](Self::input_waits) says.
    fn hold_input_at_the_round_end(&mut self) {
        if self.round.ending().is_none() {
            return;
        }
        let waits = self.input_waits();
        for player in self.players.reached_mut() {
            if player.in_use {
                player.input_stopped = waits;
            }
        }
    }

    /// Counts the round into the match at `over.hittime` in its end. Follows Ikemen-GO, where
    /// `MatchOver` answers from then on.
    /// <https://mugenguild.com/forum/topics/orochi-k-move-doesnt-hit-anymore-round-was-finished--106037.msg981417.html#msg981417>
    fn count_round_at_its_time(&mut self) {
        let over_hit_time = self.data.fight_screen.round.over_hit_time;
        let due = |ending: &RoundEnding| ending.ticks + CLOCK_STEP >= over_hit_time;
        if self.round.ending().is_some_and(due) {
            self.count_round();
        }
    }

    /// Counts a decided round, once: a win for its winner, or a draw as a win for both when there
    /// have been as many as the match allows. Follows Ikemen-GO. From here its result stands,
    /// which settles how it was won when its win poses have started.
    fn count_round(&mut self) {
        let next_draw_counts = self.draws_count_as_wins(self.score.draws + 1);
        let Some(ending) = self.round.ending_mut().filter(|ending| ending.wins.is_none()) else {
            return;
        };
        let wins = match ending.result.winner() {
            Some(winner) => std::array::from_fn(|side| side == winner),
            None => [next_draw_counts; SIDE_COUNT],
        };
        ending.wins = Some(wins);
        for (count, won) in self.score.wins.iter_mut().zip(wins) {
            *count += i32::from(won);
        }
        if self.round.is_settled() {
            self.settle_round();
        }
    }

    /// How a counted round was won is settled, once, as its win poses start: each side it counted
    /// as a win for adds the way it won, and a round that counted for neither is a draw. Follows
    /// Ikemen-GO.
    fn settle_round(&mut self) {
        let wins = self.round.wins().unwrap_or_default();
        for side in (0..SIDE_COUNT).filter(|side| wins[*side]) {
            self.score.won_rounds[side].push(self.round.ways[side]);
        }
        if !wins.contains(&true) {
            self.score.draws += 1;
        }
    }

    /// Gives the round's winner up to `points` more of the life it gets back, if the rules give any
    /// and the match goes on.
    ///
    /// Follows Ikemen-GO: each of the side's root players, one knocked out too, gets back what
    /// [`LifeRecovery`](crate::LifeRecovery) gives for the round's time left and the ticks fought,
    /// a little on each tick from the start of `RoundState` 4. Our own rule: it never holds the
    /// round, where Ikemen-GO makes everyone wait for it. What is left as the round ends, because it
    /// was skipped or is short, is given then.
    fn recover_life(&mut self, poses: &mut WinPoses, points: i32) {
        if self.round.wins().is_none() {
            return;
        }
        let life_back = poses.life_back.get_or_insert_with(|| self.life_won_back());
        for (player, left) in self.players.roots_mut().iter_mut().zip(life_back) {
            let given = points.min(*left);
            *left -= given;
            player.cells[cell::LIFE] = (player.life() + given).min(player.life_maximum());
        }
    }

    /// The life each root player gets back for the round just counted.
    fn life_won_back(&self) -> LifeBack {
        let winner = self.round.result().and_then(RoundResult::winner);
        let recovery = self.data.life_recovery().filter(|_| self.score.outcome().is_none());
        let (Some(side), Some(recovery)) = (winner, recovery) else {
            return LifeBack::default();
        };
        let (time_left, fought_ticks) = (self.round.time_left, self.round.fought_ticks);
        std::array::from_fn(|slot| {
            let root = self.players.roots().get(slot);
            root.filter(|player| player.in_use && player.side == side)
                .map_or(0, |player| {
                    recovery.life_back(player.life_maximum(), time_left, fought_ticks)
                })
        })
    }

    /// Whether `draws` draws are more than the match allows.
    fn draws_count_as_wins(&self, draws: i32) -> bool {
        self.data.draws_count_as_wins(draws)
    }

    /// Records how `side` won the round it is winning, for its icon.
    ///
    /// Follows Ikemen-GO, which keeps a way of winning for each side as the round goes and gives
    /// its icon to the side that won as the win poses start. While the round is open the icon is
    /// written, not yet perfect, over the side's way of winning so far.
    pub(crate) fn mark_win(&mut self, side: usize, icon: WinIcon) {
        self.round.ways[side] = WonRound::with(icon);
    }

    /// Records how a knockout of `target` was won.
    ///
    /// Follows Ikemen-GO: only a root player's knockout counts, the first time it falls. One not
    /// being hit gives the other side a suicide when it runs its own states, the teammate icon
    /// when it runs a teammate's, and nothing when another's. One being hit gives a suicide when
    /// it hit itself, the teammate icon when a teammate hit it, and otherwise the icon of the
    /// attack's attributes; a guard that takes the last life is marked a cheese where hits are
    /// resolved.
    pub(crate) fn mark_knock_out(&mut self, attacker: Option<usize>, target: usize, attributes: HitAttributes) {
        let player = &self.players[target];
        if player.helper.is_some() || player.cells[cell::ALIVE] == 0 {
            return;
        }
        let side = player.side;
        let teammate_runs =
            |character: usize| {
                self.players.roots().iter().enumerate().any(|(slot, root)| {
                    slot != target && root.in_use && root.side == side && root.character == character
                })
            };
        let icon = if player.move_type() != MoveType::BeingHit {
            if player.state_owner == player.character {
                WinIcon::Suicide
            } else if teammate_runs(player.state_owner) {
                WinIcon::Teammate
            } else {
                return;
            }
        } else {
            match attacker.map(|attacker| self.players.root_slot_of(attacker)) {
                Some(root) if root == target => WinIcon::Suicide,
                Some(root) if self.players[root].side == side => WinIcon::Teammate,
                _ => icon_of(attributes),
            }
        };
        self.mark_win(other_side(side), icon);
    }

    /// Whether the life of the player in `slot` can change now: not for one still standing once
    /// the round's end has stopped taking damage. Follows Ikemen-GO: players go on hitting each
    /// other all through the round's end, and only this stops.
    pub(crate) fn life_can_change(&self, slot: usize) -> bool {
        let stopped = self.round.pose_ticks().is_none()
            && self.round.ended(self.data.fight_screen.round.over_hit_time)
            && self.players[slot].cells[cell::ALIVE] != 0;
        !stopped
    }

    /// Whether power can change now: not once the round is decided. Follows Ikemen-GO.
    pub(crate) fn power_can_change(&self) -> bool {
        self.round.ending().is_none()
    }

    /// What a button skips this tick, after the round has stepped: the intro, which goes once
    /// the bars it closes have, or the rest of the win poses.
    ///
    /// Follows Ikemen-GO. The intro can be skipped from the round's first tick until its call
    /// starts, once, and only while a character asserts `Intro`: with nobody asserting it, a press
    /// skips nothing. It is the attack buttons held that skip, not only pressed, by any person
    /// playing a root player. The computer skips nothing.
    pub(crate) fn skip_on_buttons(&mut self) {
        let pressed = self.players.roots().iter().enumerate().any(|(slot, player)| {
            player.in_use
                && matches!(player.controller, Controller::Person { .. })
                && self.input.players[slot].held.contains_any(SKIP_BUTTONS)
        });
        if !pressed {
            return;
        }
        let definition = &self.data.fight_screen.round;
        let intro_asserted = self.assertions.contains(Assertion::Intro);
        let round = &mut *self.round;
        match round.stage {
            RoundStage::Opening {
                skip_pressed: false, ..
            }
            | RoundStage::Intros { skip_pressed: false }
                if intro_asserted =>
            {
                round.skip_intro(definition.shutter_time.unwrap_or(DEFAULT_SHUTTER_TIME));
            }
            // Follows Ikemen-GO: once, after the win poses start, a press moves the round on to
            // where its fade out starts.
            RoundStage::Ended(RoundEnding {
                poses: Some(ref mut poses),
                ..
            }) if poses.posing.is_some() && !poses.skipped => {
                poses.skipped = true;
                poses.ends_at = poses.ends_at.min(poses.ticks + ROUND_FADE_TIME);
            }
            _ => {}
        }
    }

    /// What the bars of a skipped intro do as the round steps: once they have closed, they open
    /// again over as long, and the skip they closed for lands, unless the round's call started
    /// first and left it behind. Bars that close at once are gone by now, and the skip lands all
    /// the same. A fade in that still ran under the bars ends with their closing. Follows
    /// Ikemen-GO.
    fn follow_intro_skip(&mut self) {
        let round = &mut *self.round;
        let opening = match round.bars {
            Some(bars) => bars.opening_again(),
            None => round.intro_skip_pressed().then_some(SkipBars::opening_over(0)),
        };
        let Some(opening) = opening else {
            return;
        };
        round.bars = Some(opening);
        round.fade = None;
        if round.intro_skip_pressed() {
            self.end_skipped_intro();
        }
    }

    /// Once a skipped intro's bars have closed.
    ///
    /// Follows Ikemen-GO: the round goes to its call, which plays as after any intro, and the
    /// bars open again. What the fight runs as a whole stops: pauses, the fight's palette effects
    /// and `EnvColor`, the screen's shake and what `AssertSpecial` asserted. So does what players
    /// made: helpers, projectiles, explods and sparks, `GameMakeAnim`s, targets and sounds. The
    /// fight screen goes on as it was. Every root player is back where it starts, without
    /// control, in its own state 0.
    fn end_skipped_intro(&mut self) {
        self.round.stage = RoundStage::RoundCall { ticks: 0 };
        *self.pauses = FightPauses::default();
        *self.colors = FightColors::default();
        *self.shake = ScreenShake::default();
        *self.assertions = Assertions::NONE;
        self.explods.clear();
        self.game_animations.clear();
        self.stop_sounds(StoppedSounds::All);
        for slot in self.players.helper_slots() {
            let player = &mut self.players[slot];
            if player.in_use {
                self.after_images.release_owned_by(player);
                player.in_use = false;
            }
        }
        self.players.freed();
        for slot in 0..self.players.root_count() {
            let player = &mut self.players[slot];
            for projectile in player.projectiles.iter_mut() {
                self.after_images.release(projectile.after_image.take());
            }
            player.projectiles.clear();
            player.attack.targets.clear();
            player.hold = None;
        }
        self.place_players();
        for slot in 0..self.players.root_count() {
            if self.players[slot].in_use {
                self.players[slot].cells[cell::CONTROL] = 0;
                self.go_to_own_state(slot, STANDING_STATE);
            }
        }
    }

    /// What the round announces this tick, after players have run; and, as players have just
    /// asserted what is in force for the next tick, whether `NoKOSlow` lets that tick run at
    /// full speed through the knockout's slow motion.
    ///
    /// Follows Ikemen-GO: the round's element from `round.time` into its call, and the fight's
    /// from `fight.time` into the fight. A demo fight has no call of the round or the fight. The
    /// round end's calls step on every tick, held ones too, so they come from
    /// [`FightState::call_round_end`].
    pub(crate) fn announce(&mut self) {
        let no_knock_out_slow = self.assertions.contains(Assertion::NoKoSlow);
        self.round.slow_motion.set_at_full_speed(no_knock_out_slow);
        if self.in_stage_scene {
            return;
        }
        let round = *self.round;
        let data = self.data;
        let definition = &data.fight_screen.round;
        let animations = &data.fight_screen.animations;
        let demo = self.rules.demo;
        match round.stage {
            RoundStage::RoundCall { ticks } => {
                if demo || ticks - CLOCK_STEP != definition.round_time.max(0) {
                    return;
                }
                let number = self.score.round_number;
                for announcement in definition.round_announcements(number) {
                    let kind = match definition.rounds.iter().position(|own| std::ptr::eq(own, announcement)) {
                        Some(index) => AnnouncementKind::NumberedRound(index),
                        None => AnnouncementKind::Round(number),
                    };
                    self.announcements.show(kind, definition, animations);
                }
            }
            RoundStage::Fight { ticks } if !demo && ticks - CLOCK_STEP == definition.fight_time.max(0) => {
                self.announcements.show(AnnouncementKind::Fight, definition, animations);
            }
            _ => {}
        }
    }

    /// Writes what round triggers read into each player's cells.
    pub(crate) fn write_round_cells(&mut self) {
        let round = *self.round;
        let match_over = self.score.outcome().is_some() as i32;
        let number = self.score.round_number;
        let round_state = match round.phase() {
            // Follows Ikemen-GO: the fight's state comes with control, after the fight's call.
            RoundPhase::Fight if !self.fight_started_before_the_clock() => RoundPhase::Intro.number(),
            phase => phase.number(),
        };
        let result = round.result();
        let winner = result.and_then(RoundResult::winner);
        let by_knock_out = matches!(result, Some(RoundResult::KnockOut { .. }));
        let by_time = matches!(result, Some(RoundResult::TimeOver { .. }));
        for slot in 0..self.players.root_count() {
            let side = self.players[slot].side;
            // Follows Ikemen-GO: as it was set while the round was being decided.
            let perfect = round.ways[side].perfect;
            let won = winner == Some(side);
            let lost = winner.is_some_and(|winner| winner != side);
            let cells = &mut self.players[slot].cells;
            cells[cell::ROUND_STATE] = round_state;
            cells[cell::ROUND_NUMBER] = number;
            cells[cell::MATCH_OVER] = match_over;
            cells[cell::WIN] = won as i32;
            cells[cell::WIN_KO] = (won && by_knock_out) as i32;
            cells[cell::WIN_TIME] = (won && by_time) as i32;
            cells[cell::WIN_PERFECT] = (won && perfect) as i32;
            cells[cell::LOSE] = lost as i32;
            cells[cell::LOSE_KO] = (lost && by_knock_out) as i32;
            cells[cell::LOSE_TIME] = (lost && by_time) as i32;
            cells[cell::DRAW_GAME] = (result.is_some() && winner.is_none()) as i32;
        }
        // A helper reads its root's.
        const ROUND_CELLS: [usize; 11] = [
            cell::ROUND_STATE,
            cell::ROUND_NUMBER,
            cell::MATCH_OVER,
            cell::WIN,
            cell::WIN_KO,
            cell::WIN_TIME,
            cell::WIN_PERFECT,
            cell::LOSE,
            cell::LOSE_KO,
            cell::LOSE_TIME,
            cell::DRAW_GAME,
        ];
        for helper in self.players.root_count()..self.players.reach() {
            if !self.players[helper].in_use {
                continue;
            }
            let (root, player) = self.players.read_and_write(self.players.root_slot_of(helper), helper);
            for round_cell in ROUND_CELLS {
                player.cells[round_cell] = root.cells[round_cell];
            }
        }
    }

    /// Whether the fight has started on a tick the round has stepped through, as the round's cells
    /// are written after the step that starts it has advanced the fight's clock.
    fn fight_started_before_the_clock(&self) -> bool {
        self.round
            .fight_ticks()
            .is_some_and(|ticks| ticks > self.fight_start_time())
    }

    fn play_fight_screen_sound(&mut self, sound: SoundId) {
        self.sounds.push(fight_screen_sound(self.tick, sound));
    }
}

impl FightState {
    /// The round end's calls, on every tick, those knockout slow motion holds back included,
    /// after the tick's players have run: the KO, DKO or TO element `KO.time` ticks after the
    /// tick that decided the round, and its sound `KO.sndtime` ticks after it, both counted on
    /// without a break into the win poses; then the win or draw `win.time` ticks into the
    /// win-pose phase. A draw is announced after a time over only.
    ///
    /// Follows Ikemen-GO, which keeps the round's outro independent of the slowdown: its calls
    /// count every frame, while the fight screen steps only on the ticks that run. Their times
    /// are read with the delay Ikemen-GO adds to `KO.time` and `KO.sndtime` for a fight screen
    /// written for 1.1 ([`FightScreenRound`](crate::FightScreenRound)).
    pub(crate) fn call_round_end(&mut self, data: &FightData) {
        if self.stage_scene.is_some() {
            return;
        }
        let Some(ending) = self.round.ending_mut() else {
            return;
        };
        let result = ending.result;
        let end_call_time = counted(&mut ending.call_ticks);
        let win_call_time = ending.poses.as_mut().map(|poses| counted(&mut poses.call_ticks));
        let definition = &data.fight_screen.round;
        let animations = &data.fight_screen.animations;
        if end_call_time == definition.knock_out_sound_time {
            if let Some(sound) = end_sound(result, definition.end_sounds) {
                self.sounds.push(fight_screen_sound(self.tick, sound));
            }
        }
        if end_call_time == definition.knock_out_time.max(0) {
            self.announcements.show(end_call(result), definition, animations);
        }
        if win_call_time != Some(definition.win_time.max(0)) {
            return;
        }
        if let Some(kind) = win_call(result, &data.teams) {
            self.announcements.show(kind, definition, animations);
        }
    }
}

/// What a round that ended as `result` announces first.
fn end_call(result: RoundResult) -> AnnouncementKind {
    match result {
        RoundResult::KnockOut { .. } => AnnouncementKind::KnockOut,
        RoundResult::DoubleKnockOut => AnnouncementKind::DoubleKnockOut,
        RoundResult::TimeOver { .. } => AnnouncementKind::TimeOver,
    }
}

/// What it announces of who won: nothing after a double knockout.
fn win_call(result: RoundResult, teams: &Teams) -> Option<AnnouncementKind> {
    match result {
        RoundResult::KnockOut { winner } | RoundResult::TimeOver { winner: Some(winner) } => {
            Some(if teams.count_on(winner) > 1 {
                AnnouncementKind::TeamWin(winner)
            } else {
                AnnouncementKind::Win(winner)
            })
        }
        RoundResult::TimeOver { winner: None } => Some(AnnouncementKind::Draw),
        RoundResult::DoubleKnockOut => None,
    }
}

/// Counts one more tick on `clock`, giving what it read before.
fn counted(clock: &mut i32) -> i32 {
    let before = *clock;
    *clock += 1;
    before
}

/// The round end's KO, DKO or TO sound for a round that ended as `result`, of `sounds`.
fn end_sound(result: RoundResult, sounds: RoundEndSounds) -> Option<SoundId> {
    match result {
        RoundResult::KnockOut { .. } => sounds.knock_out,
        RoundResult::DoubleKnockOut => sounds.double_knock_out,
        RoundResult::TimeOver { .. } => sounds.time_over,
    }
}

/// A sound of the fight screen's, asked for on `tick`.
fn fight_screen_sound(tick: u32, sound: SoundId) -> FightSound {
    FightSound {
        tick,
        file: FightSoundFile::FightScreen,
        sound,
        channel: None,
        low_priority: false,
        volume: FIGHT_SCREEN_VOLUME,
        frequency_multiplier: 1.0,
        looping: false,
        screen_x: 0,
        source: crate::SoundSource::Screen,
        order: crate::fight_sound::AFTER_EVERY_REQUEST,
    }
}

/// The icon of a round won by an attack of `attributes`. Follows Ikemen-GO: hyper before
/// special, then throw, else normal.
fn icon_of(attributes: HitAttributes) -> WinIcon {
    if attributes.is_hyper() {
        WinIcon::Hyper
    } else if attributes.is_special() {
        WinIcon::Special
    } else if attributes.is_throw() {
        WinIcon::Throw
    } else {
        WinIcon::Normal
    }
}
