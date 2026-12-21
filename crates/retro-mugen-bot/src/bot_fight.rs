//! [`BotFight`]: the fight of one match under its rollback session, the bot's player played by
//! its hands.

use std::time::Instant;

use mugen_ai::ComputerSeats;
use mugen_fight::{FightRumble, FightSoundStop, FightState};
use mugen_screens::GameParameters;
use netplay::{
    AdvanceReport, DatagramBytes, DatagramReceipt, MatchDescription, MatchSeat, NewTick, SessionSetupError,
    SessionStatistics, TransportDesk,
};
use retro_mugen_game::online::{starting_digest, starting_fight, MatchEnd, OnlineFight, OnlineRules};
use retro_mugen_game::{CarriedOutRequests, FightRequests, FightResources, FightTick, SoundRequest};

use crate::bot_hands::BotHands;
use crate::delayed_datagrams::DelayedDatagrams;
use crate::fight_report::AdvanceTimes;

/// What the session did with the ticks it was given, over one fight.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FightCounts {
    /// Ticks run for the first time.
    pub new_ticks: u32,
    /// Ticks run again because the other player's buttons came other than predicted.
    pub replayed_ticks: u32,
    /// Ticks due on which nothing ran, as the session would have gone too far past what it
    /// knows of the other player.
    pub stalls: u32,
    /// Ticks due that were left out, for the other player to catch up.
    pub skips: u32,
}

/// One match's fight on this machine: what it was loaded from, its state, the session it runs
/// under, and the bot's hands, which are outside of all of it.
pub struct BotFight {
    resources: FightResources,
    fight: FightState,
    /// The fight's own computer players: none, as both of its players are people to it.
    computers: ComputerSeats,
    carried_out: CarriedOutRequests,
    online: OnlineFight,
    hands: BotHands,
    outgoing: DatagramBytes,
    sending: DelayedDatagrams,
    counts: FightCounts,
    /// How long each of the session's advances took.
    advance_times: AdvanceTimes,
}

impl BotFight {
    /// The fight the match `description` starts, from `resources`, with the bot on `seat` played
    /// by `hands`, its datagrams sent through `sending`, and the digest of its state before
    /// tick 0.
    pub fn start(
        resources: FightResources,
        parameters: GameParameters,
        description: &MatchDescription,
        rules: &OnlineRules,
        seat: MatchSeat,
        hands: BotHands,
        sending: DelayedDatagrams,
    ) -> Result<(Self, u64), SessionSetupError> {
        let combat = starting_fight(resources.data(), parameters, description, rules);
        let digest = starting_digest(&combat);
        let online = OnlineFight::start(
            description.session_settings(),
            seat.index(),
            &combat.fight,
            &combat.computers,
            resources.data(),
            &resources.briefs,
        )?;
        let fight = Self {
            fight: combat.fight,
            computers: combat.computers,
            resources,
            carried_out: CarriedOutRequests::default(),
            online,
            hands,
            outgoing: DatagramBytes::new(),
            sending,
            counts: FightCounts::default(),
            advance_times: AdvanceTimes::default(),
        };
        Ok((fight, digest))
    }

    /// Takes a datagram from the other player, `now_milliseconds` into the fight.
    pub fn receive(&mut self, datagram: &[u8], now_milliseconds: u64) -> DatagramReceipt {
        self.online.receive(datagram, now_milliseconds)
    }

    /// Runs the tick due, `now_milliseconds` into the fight, with what the hands hold, and leaves
    /// its datagram on `desk`. After a new tick, the hands look at the fight and choose what to
    /// hold for the next.
    pub fn tick(&mut self, now_milliseconds: u64, desk: &mut TransportDesk) -> AdvanceReport {
        let data = self.resources.data();
        let started = Instant::now();
        let report = self.online.tick(
            now_milliseconds,
            self.hands.held(),
            FightTick {
                fight: &mut self.fight,
                computers: &mut self.computers,
                data,
                briefs: &self.resources.briefs,
                carried_out: &mut self.carried_out,
                requests: &mut Unheard,
            },
            &mut self.outgoing,
        );
        let microseconds = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
        self.advance_times.take(microseconds, report.replayed_ticks);
        self.sending.send(&self.outgoing, now_milliseconds, desk);
        match report.new_tick {
            NewTick::Ran => {
                self.counts.new_ticks += 1;
                self.hands.look(&self.fight, &data, &self.resources.briefs);
            }
            NewTick::Stalled => self.counts.stalls += 1,
            NewTick::Skipped => self.counts.skips += 1,
        }
        self.counts.replayed_ticks += report.replayed_ticks;
        report
    }

    /// Sends the datagrams held back whose wait is over, `now_milliseconds` into the fight.
    pub fn send_due(&mut self, now_milliseconds: u64, desk: &mut TransportDesk) {
        self.sending.send_due(now_milliseconds, desk);
    }

    /// How the match ended, once the tick it ended on is settled.
    pub fn match_is_over(&self) -> Option<MatchEnd> {
        self.online.match_is_over()
    }

    pub fn online(&self) -> &OnlineFight {
        &self.online
    }

    pub fn counts(&self) -> FightCounts {
        self.counts
    }

    pub fn statistics(&self) -> &SessionStatistics {
        self.online.statistics()
    }

    pub fn advance_times(&self) -> &AdvanceTimes {
        &self.advance_times
    }

    /// Starts the recent peaks of the session's statistics and of the advance times again.
    pub fn restart_recent_peaks(&mut self) {
        self.online.restart_recent_peaks();
        crate::fight_report::FightReport::restart(&mut self.advance_times);
    }

    /// Where the fight stands now, as a line says it: the rounds each side won, and each side's
    /// life.
    pub fn standing(&self) -> String {
        let wins = self.fight.score.wins;
        let players = self.fight.players.reached();
        let life = |seat: MatchSeat| players.get(seat.index()).map_or(0, |player| player.life());
        format!(
            "rounds won {} to {}, life {} and {}",
            wins[0],
            wins[1],
            life(MatchSeat::First),
            life(MatchSeat::Second)
        )
    }

    /// The display name of the character on `seat`.
    pub fn character_name(&self, seat: MatchSeat) -> &str {
        self.resources.display_name(seat.index())
    }
}

/// Where a fight's sounds and rumbles go when nobody hears them.
struct Unheard;

impl FightRequests for Unheard {
    fn stop_every_sound(&mut self) {}

    fn stop_sound(&mut self, _: &FightSoundStop) {}

    fn sound(&mut self, _: SoundRequest) {}

    fn rumble(&mut self, _: &FightRumble) {}
}
