//! [`OnlineBot`]: one online match, or a few with the same opponent, played without screens, the
//! same steps as the game's own online play: the lobby, the greeting, the rules, the picks, the
//! agreement, loading, the fight under its session, the result and what comes after.

use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mugen_random::Random;
use mugen_screens::{CharacterReference, StageBag, StageReference};
use netplay::{
    AfterChoice, AfterOutcome, EndReason, MatchDescription, MatchEvent, MatchFlow, MatchFlowSetup, MatchPhase,
    MatchResult, MatchSeat, PeerKind, Pick, SessionEvent, TransportDesk, TransportEvent, TransportRequest, MATCH_SEATS,
};
use netplay_protocol::{usable_ice_servers, LobbyReply, Seat};
use netplay_transport::NetplayTransport;
use retro_mugen_game::online::{
    character_of, describe_match, end_lines, engine_version, failure_lines, match_result, out_of_sync_report,
    palette_of, quick_match_stage, refusal_lines, resolve_palettes, OnlineRules,
};

use crate::bot_hands::BotHands;
use crate::bot_log::BotLog;
use crate::bot_options::{BotOptions, LobbyChoice};
use crate::character_choice::own_pick;
use crate::game_host::GameHost;
use crate::match_loading::{LoadedMatch, MatchLoading};
use crate::prepared_game::PreparedGame;
use crate::running_fight::RunningFight;

/// How long the loop rests between two passes: short beside a tick, so ticks are run close to
/// when they are due.
const LOOP_REST: Duration = Duration::from_millis(1);
/// How long a farewell to the peer is waited for to leave the desk before the transport is left
/// anyway, as the game waits.
const FAREWELL_TIMEOUT: Duration = Duration::from_secs(2);
/// How long the transport stays open once the farewell has left the desk, for the connection to
/// carry it before it closes.
const FAREWELL_CARRY_TIME: Duration = Duration::from_millis(500);
/// How long the bot stays after its last match before it leaves, the flow still alive: an
/// out-of-sync notice the opponent's own last check sent, already on its way, then still ends the
/// flow, and the run fails. This narrows the window and does not close it: a notice sent later
/// than this is never heard.
const LAST_MATCH_SETTLE_TIME: Duration = Duration::from_secs(1);
/// The first match of a connection is 1; each later one is one more.
const FIRST_MATCH_SEQUENCE: u32 = 1;
/// What ends a fight from its session's report.
enum FightStop {
    OutOfSync { tick: u32, ours: u64, theirs: u64 },
    Failed(&'static str),
}

const PEER_LOST: &str = "the connection to the other player was lost";
const PEER_MISBEHAVED: &str = "the other player sent what no peer keeping to the protocol sends";
const MATCH_TOO_LONG: &str = "the match ran too long";
/// What the opponent sent that no peer keeping to the protocol sends, as the game says it.
const PROTOCOL_ERROR: &str = "the other player's game sent something that can't be read";
const PICK_UNKNOWN: &str = "the opponent picked a character this game doesn't have";
/// What the exit code is when the matches were not all played.
const FAILURE_EXIT_CODE: u8 = 1;

/// How the bot's run ends.
#[derive(Clone, PartialEq, Eq, Debug)]
enum BotOutcome {
    /// Every match it began was played to a result both peers gave alike.
    Completed,
    /// Something ended it before that: why.
    Failed(String),
}

/// The run is ending: why, and since when the farewell has been waited for.
struct Ending {
    outcome: BotOutcome,
    since: Duration,
    /// When the farewell left the desk, after which the transport is left.
    farewell_gone_at: Option<Duration>,
}

/// The bot, from its game read to the transport left.
struct OnlineBot {
    options: BotOptions,
    log: BotLog,
    started: Instant,
    host: GameHost,
    game: PreparedGame,
    transport: NetplayTransport,
    desk: TransportDesk,
    /// What seat 0 draws seeds and stages from, and what the hands' seeds come from.
    random: Random,
    /// Seat 0 in a room: what its stages are drawn from, so that they go through every offered
    /// stage before one comes again.
    stage_bag: StageBag,
    own_pick: Pick,
    lobby_asked_at: Duration,
    seated_at: Option<Duration>,
    seat: Option<Seat>,
    flow: Option<MatchFlow>,
    rules: Option<OnlineRules>,
    /// Seat 0: the sequence of the next match it describes.
    next_sequence: u32,
    /// The match agreed on last, which a rematch plays again.
    last_description: Option<MatchDescription>,
    /// The agreed match while it is read.
    loading: Option<MatchLoading>,
    /// When the reading began.
    loading_since: Duration,
    /// The match read, waiting for the start.
    loaded: Option<LoadedMatch>,
    fight: Option<RunningFight>,
    matches_played: u32,
    /// After the last match: when the bot leaves.
    leave_at: Option<Duration>,
    ending: Option<Ending>,
}

/// Plays as `options` say, and says how it went as the program's exit code.
pub fn run(options: BotOptions) -> ExitCode {
    let started = Instant::now();
    let log = BotLog::new(started);
    log.print_transport_log();
    let mut host = GameHost::new(&options.game_folder);
    log.line(format!("reading the game at {}", options.game_folder.display()));
    let game = match PreparedGame::load(&mut host) {
        Ok(game) => game,
        Err(reason) => {
            log.line(reason);
            return ExitCode::from(FAILURE_EXIT_CODE);
        }
    };
    log.line(format!(
        "game read: {} characters, {} stages; engine {}, data {}",
        game.data.characters.len(),
        game.data.stages.len(),
        engine_version().unwrap_or("unknown"),
        game.key.game_data_digest
    ));
    let own_pick = match own_pick(options.character, &game.data, &game.manifest) {
        Ok(pick) => pick,
        Err(reason) => {
            log.line(reason);
            return ExitCode::from(FAILURE_EXIT_CODE);
        }
    };
    let transport = NetplayTransport::new(&options.service);
    let mut bot = OnlineBot {
        log,
        started,
        host,
        game,
        transport,
        desk: TransportDesk::new(),
        random: Random::new(clock_seed()),
        stage_bag: StageBag::default(),
        own_pick,
        lobby_asked_at: Duration::ZERO,
        seated_at: None,
        seat: None,
        flow: None,
        rules: None,
        next_sequence: FIRST_MATCH_SEQUENCE,
        last_description: None,
        loading: None,
        loading_since: Duration::ZERO,
        loaded: None,
        fight: None,
        matches_played: 0,
        leave_at: None,
        ending: None,
        options,
    };
    bot.play()
}

/// A seed that differs from one run to the next: the clock's nanoseconds.
fn clock_seed() -> i32 {
    let nanoseconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    nanoseconds as i32
}

impl OnlineBot {
    fn now(&self) -> Duration {
        self.started.elapsed()
    }

    fn play(&mut self) -> ExitCode {
        self.ask_the_lobby();
        loop {
            let now = self.now();
            let now_milliseconds = now.as_millis() as u64;
            self.transport.carry(&mut self.desk, now_milliseconds);
            while let Some(event) = self.desk.next_event() {
                self.take_transport_event(event, now);
            }
            if let Some(flow) = &mut self.flow {
                flow.poll(now_milliseconds, &mut self.desk);
            }
            self.take_match_events(now);
            self.host.serve();
            self.poll_loading(now);
            self.run_due_ticks(now);
            // What the ticks wrote leaves now, not at the next turn's carry.
            self.transport.send(&mut self.desk, now_milliseconds);
            self.leave_once_settled(now);
            if let Some(code) = self.leave_once_said_farewell(now) {
                return code;
            }
            std::thread::sleep(LOOP_REST);
        }
    }

    fn ask_the_lobby(&mut self) {
        let key = self.game.key.clone();
        let (request, what) = match self.options.lobby {
            LobbyChoice::CreateRoom => (TransportRequest::CreateRoom { key }, "making a room".to_string()),
            LobbyChoice::JoinRoom(code) => (TransportRequest::JoinRoom { code, key }, format!("joining room {code}")),
            LobbyChoice::Queue => (TransportRequest::JoinQueue { key }, "joining the queue".to_string()),
        };
        self.log.line(format!("{what} at {}", self.options.service));
        self.lobby_asked_at = self.now();
        if self.desk.request(request).is_err() {
            self.finish(BotOutcome::Failed("the link's desk is full".into()));
        }
    }

    fn milliseconds_since(&self, then: Duration) -> u128 {
        self.now().saturating_sub(then).as_millis()
    }

    // What the transport brings.

    fn take_transport_event(&mut self, event: TransportEvent, now: Duration) {
        // A transport being left only carries the flow's farewell.
        if self.ending.is_some() && !matches!(event, TransportEvent::Message(_)) {
            return;
        }
        let flow_runs = self.flow.as_ref().is_some_and(|flow| !flow.is_ended());
        match event {
            TransportEvent::Lobby(LobbyReply::Queued) => self.log.line("queued, waiting for an opponent"),
            TransportEvent::Lobby(LobbyReply::Seated(seat)) => self.seated(seat),
            TransportEvent::Lobby(LobbyReply::Refused(refusal)) => {
                let lines = refusal_lines(&refusal, engine_version().unwrap_or_default());
                self.finish(BotOutcome::Failed(format!("the service refused: {}", lines.join(" "))));
            }
            TransportEvent::PeerConnected => self.peer_connected(),
            TransportEvent::PeerLeft => match &mut self.flow {
                Some(flow) if flow_runs => flow.peer_left(),
                // The flow's own end, told already or still among its events, says how the
                // match went: the connection closing after it says nothing more.
                Some(_) => {}
                None => self.finish(BotOutcome::Failed("the other player left before the match".into())),
            },
            TransportEvent::Failed(failure) => {
                if let Some(flow) = &mut self.flow {
                    let _ = flow.leave(&mut self.desk);
                }
                let reason = format!("the link failed: {}", failure_lines(failure).join(" "));
                self.finish(BotOutcome::Failed(reason));
            }
            TransportEvent::Message(bytes) => match &mut self.flow {
                Some(flow) => flow.receive(&bytes, now.as_millis() as u64, &mut self.desk),
                // The transport tells of the peer before anything it sends: worth a line if not.
                None => self.log.line(format!(
                    "a message of {} bytes came before the other player connected, and was dropped",
                    bytes.len()
                )),
            },
            TransportEvent::Datagram(datagram) => {
                if let Some(running) = &mut self.fight {
                    let milliseconds = running.milliseconds_at(now);
                    running.fight.receive(datagram.as_slice(), milliseconds);
                }
            }
        }
    }

    fn seated(&mut self, seat: Seat) {
        if self.seat.is_some() || MatchSeat::from_index(seat.seat).is_none() {
            self.finish(BotOutcome::Failed(format!(
                "the service gave an unexpected seat: {}",
                seat.seat
            )));
            return;
        }
        self.seated_at = Some(self.now());
        let how = if seat.quick_match { "a quick match" } else { "a room" };
        let relay = seat
            .relay_name()
            .map_or_else(|| "no relay".to_string(), |name| format!("relay {name}"));
        let left_out = usable_ice_servers(&seat.ice_servers).left_out;
        if left_out > 0 {
            self.log.line(format!(
                "{left_out} of the seat's ICE servers were malformed and left out"
            ));
        }
        self.log.line(format!(
            "seated {} ms after asking: room {}, seat {}, {how}, {relay}",
            self.milliseconds_since(self.lobby_asked_at),
            seat.code,
            seat.seat
        ));
        if seat.seat == 0 && !seat.quick_match {
            self.log.line(format!("room code: {}", seat.code));
        }
        if let Some(note) = self.transport.take_seat_note() {
            if note.ice_servers.is_empty() {
                self.log
                    .line("online play: no ICE server: the peer connection tries with its own addresses only");
            } else {
                self.log
                    .line(format!("online play: ICE servers {}", note.ice_servers.join(", ")));
            }
        }
        self.seat = Some(seat);
    }

    fn peer_connected(&mut self) {
        let Some(seat) = &self.seat else {
            return;
        };
        let match_seat = MatchSeat::from_index(seat.seat).expect("checked when seated");
        let since_seated = self.seated_at.map_or(0, |seated| self.milliseconds_since(seated));
        self.log.line(format!(
            "connected to the other player {} ms after asking the lobby, {since_seated} ms after being seated",
            self.milliseconds_since(self.lobby_asked_at)
        ));
        let setup = MatchFlowSetup {
            seat: match_seat,
            key: self.game.key.clone(),
            kind: PeerKind::Bot,
            name: self.options.name.clone(),
            quick_match: seat.quick_match,
        };
        match MatchFlow::new(setup, &mut self.desk) {
            Ok(flow) => self.flow = Some(flow),
            Err(error) => self.finish(BotOutcome::Failed(format!("the greeting can't be sent: {error:?}"))),
        }
    }

    // What the match flow says.

    fn take_match_events(&mut self, now: Duration) {
        while let Some(event) = self.flow.as_mut().and_then(MatchFlow::next_event) {
            self.follow_match_event(event, now);
        }
    }

    fn seat_of_flow(&self) -> Option<MatchSeat> {
        self.flow.as_ref().map(MatchFlow::seat)
    }

    fn follow_match_event(&mut self, event: MatchEvent, now: Duration) {
        match event {
            MatchEvent::PeerGreeted { kind, name } => {
                let kind = match kind {
                    PeerKind::Person => "a person",
                    PeerKind::Bot => "a bot",
                };
                self.log.line(format!("the opponent is {name:?}, {kind}"));
                if self.seat_of_flow() == Some(MatchSeat::First) {
                    self.send_rules();
                }
            }
            MatchEvent::RulesReceived(rules) => match OnlineRules::decode(&rules) {
                Some(rules) => {
                    self.log.line(format!("rules received: {}", rules_summary(&rules)));
                    self.rules = Some(rules);
                    self.pick();
                }
                None => self.fail("the rules received can't be read"),
            },
            MatchEvent::PeerCursorMoved { .. } | MatchEvent::StageCursorMoved { .. } => {}
            MatchEvent::PeerPicked(pick) => {
                match self.checked_pick(&pick) {
                    Ok((character, palette)) => {
                        let name = &self.game.data.characters[character.0].name;
                        self.log.line(format!(
                            "the opponent picked {name}, palette {}",
                            u16::from(palette) + 1
                        ));
                    }
                    Err(reason) => {
                        self.fail(reason);
                        return;
                    }
                }
                self.agree_when_ready();
            }
            MatchEvent::StagePicked { index } => match self.game.data.stages.get(index as usize) {
                Some(stage) => self.log.line(format!("the opponent picked the stage {}", stage.name)),
                None => self.fail(PROTOCOL_ERROR),
            },
            MatchEvent::Agreed(description) => self.adopt(description, now),
            MatchEvent::PeerLoaded { difference: None } => {
                self.log.line("both loaded the same match");
                if self.seat_of_flow() == Some(MatchSeat::First) {
                    let started = self
                        .flow
                        .as_mut()
                        .is_some_and(|flow| flow.start(&mut self.desk).is_ok());
                    if started {
                        self.begin_fight(now);
                    } else {
                        self.fail("the start can't be sent");
                    }
                }
            }
            MatchEvent::PeerLoaded {
                difference: Some(difference),
            } => {
                self.log.line(format!("the two loaded different data: {difference:?}"));
            }
            MatchEvent::Started => self.begin_fight(now),
            MatchEvent::PeerResult { result, equal } => {
                self.log.line(format!(
                    "the opponent's result: {}; {}",
                    result_summary(&result),
                    if equal {
                        "the same as ours"
                    } else {
                        "NOT the same as ours"
                    }
                ));
                // The match counts once a tick run after this reports nothing that ends it: a
                // datagram already taken may have left a difference for the session to tell.
                if let (true, Some(running)) = (equal, &mut self.fight) {
                    running.peer_result_equal = true;
                }
            }
            MatchEvent::PeerChoseAfter(choice) => self.log.line(format!("the opponent chose {choice:?}")),
            MatchEvent::AfterDecided(AfterOutcome::Rematch) => {
                self.log.line("a rematch");
                self.agree_rematch();
            }
            MatchEvent::AfterDecided(AfterOutcome::ChangeCharacters) => {
                self.log.line("back to picking characters");
                self.pick();
            }
            MatchEvent::AfterDecided(AfterOutcome::Left) => {}
            MatchEvent::Ended(reason) => self.flow_ended(reason, now),
        }
    }

    /// Seat 0, once greeted: the game's own rules, with the round time and life asked for.
    fn send_rules(&mut self) {
        let mut rules = OnlineRules::game_defaults(&self.game.resources.config);
        // A queue match is played with the game's own rules, whatever this bot was told.
        let in_a_room = self.flow.as_ref().is_some_and(|flow| !flow.is_quick_match());
        if let (Some(round_time), true) = (self.options.round_time, in_a_room) {
            rules.round_time = round_time;
        }
        if let (Some(life_percent), true) = (self.options.life_percent, in_a_room) {
            rules.life_percent = life_percent;
        }
        let sent = self
            .flow
            .as_mut()
            .is_some_and(|flow| flow.send_rules(rules.encode(), &mut self.desk).is_ok());
        if !sent {
            self.fail("the rules can't be sent");
            return;
        }
        self.log.line(format!("rules sent: {}", rules_summary(&rules)));
        self.rules = Some(rules);
        self.pick();
    }

    /// The bot's own pick, and seat 0's stage in a room.
    fn pick(&mut self) {
        let Some(flow) = &mut self.flow else {
            return;
        };
        if flow.pick(self.own_pick, &mut self.desk).is_err() {
            self.fail("the pick can't be sent");
            return;
        }
        let name = &self.game.data.characters[self.own_pick.roster_index as usize].name;
        self.log.line(format!("picked {name}"));
        let chooses_stage = flow.seat() == MatchSeat::First && !flow.is_quick_match();
        if chooses_stage {
            let stage = self.game.data.random_stage(&mut self.stage_bag, &mut self.random);
            if flow.pick_stage(stage.0 as u32, &mut self.desk).is_err() {
                self.fail("the stage can't be sent");
                return;
            }
            self.log
                .line(format!("picked the stage {}", self.game.data.stages[stage.0].name));
        }
        self.agree_when_ready();
    }

    /// Seat 0, once both picks are in, and the stage in a room: the match both play.
    fn agree_when_ready(&mut self) {
        let (Some(flow), Some(rules)) = (&self.flow, self.rules) else {
            return;
        };
        let quick_match = flow.is_quick_match();
        let chosen_stage = flow.stage();
        let ready = flow.seat() == MatchSeat::First
            && flow.phase() == MatchPhase::Picking
            && !flow.is_ended()
            && (quick_match || chosen_stage.is_some());
        let (true, Some(&first), Some(&second)) = (
            ready,
            flow.chosen_pick(MatchSeat::First),
            flow.chosen_pick(MatchSeat::Second),
        ) else {
            return;
        };
        let (data, manifest) = (&self.game.data, &self.game.manifest);
        let (Some(first_character), Some(second_character)) = (
            character_of(&first, data, manifest),
            character_of(&second, data, manifest),
        ) else {
            self.fail("a pick isn't of a character this game has");
            return;
        };
        let seed = self.new_seed();
        let data = &self.game.data;
        let picks = resolve_palettes([first, second], [first_character, second_character], data);
        let stage = match (quick_match, chosen_stage) {
            (false, Some(stage)) => StageReference(stage as usize),
            _ => quick_match_stage(seed, data),
        };
        let description = describe_match(picks, stage, seed, &rules, self.next_sequence);
        self.agree(description);
    }

    /// Seat 0, after both chose a rematch: the same picks and stage, from a new seed.
    fn agree_rematch(&mut self) {
        if self.seat_of_flow() != Some(MatchSeat::First) {
            return;
        }
        let Some(last) = self.last_description.clone() else {
            return;
        };
        let description = MatchDescription {
            seed: self.new_seed(),
            match_sequence: self.next_sequence,
            ..last
        };
        self.agree(description);
    }

    fn agree(&mut self, description: MatchDescription) {
        let agreed = self
            .flow
            .as_mut()
            .is_some_and(|flow| flow.agree(description.clone(), &mut self.desk).is_ok());
        if !agreed {
            self.fail("the match can't be agreed");
            return;
        }
        self.next_sequence += 1;
        self.adopt(description, self.now());
    }

    /// A fresh seed: two draws make its 64 bits.
    fn new_seed(&mut self) -> u64 {
        let high = self.random.random() as u32;
        let low = self.random.random() as u32;
        (u64::from(high) << u32::BITS) | u64::from(low)
    }

    /// The character and palette of a pick from the peer, checked as the game checks it: within
    /// the roster, with a palette a character can be picked in, and of a character this game has.
    fn checked_pick(&self, pick: &Pick) -> Result<(CharacterReference, u8), &'static str> {
        let data = &self.game.data;
        let within_roster = (pick.roster_index as usize) < data.characters.len();
        let (true, Some(palette)) = (within_roster, palette_of(pick)) else {
            return Err(PROTOCOL_ERROR);
        };
        let character = character_of(pick, data, &self.game.manifest).ok_or(PICK_UNKNOWN)?;
        Ok((character, palette))
    }

    /// Both peers: the match agreed starts loading, read from its description alone.
    fn adopt(&mut self, description: MatchDescription, now: Duration) {
        let mut palettes = [0; MATCH_SEATS];
        for (palette, pick) in palettes.iter_mut().zip(&description.picks) {
            match self.checked_pick(pick) {
                Ok((_, checked)) => *palette = u16::from(checked) + 1,
                Err(reason) => {
                    self.fail(reason);
                    return;
                }
            }
        }
        match MatchLoading::new(description.clone(), &self.game) {
            Ok(loading) => {
                let parameters = loading.parameters();
                let data = &self.game.data;
                let name_of = |side: usize| {
                    let character = &data.characters[parameters.leader(side).character.reference.0];
                    format!("{} ({})", character.name, character.definition_path)
                };
                self.log.line(format!(
                    "match {}: {}, palette {}, against {}, palette {}, on {}, seed {:016x}; loading",
                    description.match_sequence,
                    name_of(0),
                    palettes[0],
                    name_of(1),
                    palettes[1],
                    data.stages[parameters.selected_stage.0].name,
                    description.seed
                ));
                self.last_description = Some(description);
                self.loading = Some(loading);
                self.loading_since = now;
            }
            Err(reason) => self.fail(&reason),
        }
    }

    /// The agreed match is read; once it is, what was read goes to the other peer.
    fn poll_loading(&mut self, now: Duration) {
        let (Some(loading), Some(seat)) = (&mut self.loading, self.flow.as_ref().map(MatchFlow::seat)) else {
            return;
        };
        let level = self.options.level;
        let hands_seed = self.random.random();
        let make_hands = || BotHands::new(seat.index(), level, hands_seed);
        let loaded = loading.poll(
            &mut self.host,
            seat,
            make_hands,
            self.options.extra_latency_milliseconds,
        );
        match loaded {
            Ok(None) => {}
            Ok(Some(loaded)) => {
                self.loading = None;
                let sent = self
                    .flow
                    .as_mut()
                    .is_some_and(|flow| flow.loaded(loaded.digests.clone(), &mut self.desk).is_ok());
                if !sent {
                    self.fail("what was loaded can't be sent");
                    return;
                }
                self.log.line(format!(
                    "loaded in {} ms; starting state {:016x}",
                    now.saturating_sub(self.loading_since).as_millis(),
                    loaded.digests.starting_state
                ));
                self.loaded = Some(loaded);
            }
            Err(reason) => {
                self.loading = None;
                self.fail(&reason);
            }
        }
    }

    // The fight.

    fn begin_fight(&mut self, now: Duration) {
        let Some(loaded) = self.loaded.take() else {
            self.fail("the fight began before it was loaded");
            return;
        };
        let ticks_per_second = loaded.rules.fight_ticks_per_second;
        self.log.line(format!(
            "the fight begins: {} against {}, {ticks_per_second} ticks a second",
            loaded.fight.character_name(MatchSeat::First),
            loaded.fight.character_name(MatchSeat::Second)
        ));
        self.fight = Some(RunningFight::begin(loaded.fight, now, ticks_per_second));
    }

    /// Runs the ticks due, follows what the session reports, and sends the result once the
    /// end is settled. The fight goes on under its session until the other peer's result has
    /// come, as it may still need this peer's last buttons to settle the end.
    fn run_due_ticks(&mut self, now: Duration) {
        let Some(running) = &mut self.fight else {
            return;
        };
        let mut ticks = running.ticks_due(now);
        // Once the peer's same result is in, one more tick is run whatever the clock says, for
        // the session to tell what it holds.
        if running.peer_result_equal {
            ticks = ticks.max(1);
        }
        if let Some(stop) = self.advance_fight(ticks, now) {
            self.stop_fight(stop);
            return;
        }
        let Some(running) = &mut self.fight else {
            return;
        };
        if let Some(line) = running.interval_line(now) {
            self.log.line(line);
        }
        if running.peer_result_equal {
            self.finish_fight();
            return;
        }
        let (Some(end), false) = (running.fight.match_is_over(), running.result_sent) else {
            return;
        };
        let result = match_result(end);
        let counts = running.fight.counts();
        let sent = self
            .flow
            .as_mut()
            .is_some_and(|flow| flow.result(result, &mut self.desk).is_ok());
        running.result_sent = sent;
        if !sent {
            self.fail("the result can't be sent");
            return;
        }
        self.log.line(format!(
            "our result: {}; {}; {} ticks run new, {} run again, {} stalls, {} skips",
            result_summary(&result),
            running.fight.standing(),
            counts.new_ticks,
            counts.replayed_ticks,
            counts.stalls,
            counts.skips
        ));
    }

    /// Runs `ticks` of the fight at `now`, and says what of the session's report ends it.
    fn advance_fight(&mut self, ticks: u32, now: Duration) -> Option<FightStop> {
        let running = self.fight.as_mut()?;
        let milliseconds = running.milliseconds_at(now);
        running.fight.send_due(milliseconds, &mut self.desk);
        let mut stop = None;
        let mut quiet = false;
        for _ in 0..ticks {
            let report = running.fight.tick(milliseconds, &mut self.desk);
            for event in report.events.iter() {
                match event {
                    SessionEvent::OutOfSync { tick, ours, theirs } => {
                        stop = Some(FightStop::OutOfSync { tick, ours, theirs });
                    }
                    SessionEvent::PeerQuiet => quiet = true,
                    SessionEvent::PeerLost => stop = stop.or(Some(FightStop::Failed(PEER_LOST))),
                    SessionEvent::PeerMisbehaved => stop = stop.or(Some(FightStop::Failed(PEER_MISBEHAVED))),
                    SessionEvent::TickLimitReached => stop = stop.or(Some(FightStop::Failed(MATCH_TOO_LONG))),
                }
            }
            if stop.is_some() {
                break;
            }
        }
        if quiet {
            self.log.line("the other player has gone quiet");
        }
        stop
    }

    /// The session ended the fight: the match failed, whatever results were given.
    fn stop_fight(&mut self, stop: FightStop) {
        match stop {
            FightStop::OutOfSync { tick, ours, theirs } => {
                let online = self.fight.as_ref().map(|running| running.fight.online());
                let report = out_of_sync_report(&self.game.key, online, tick, Some(ours), Some(theirs));
                self.log.line("OUT OF SYNC; the report:");
                self.log.lines(report.lines());
                if let Some(flow) = &mut self.flow {
                    // The peer is told the match ended, if not why when the flow is past saying it.
                    if flow.out_of_sync(tick, &mut self.desk).is_err() && !flow.is_ended() {
                        let _ = flow.leave(&mut self.desk);
                    }
                }
                self.finish(BotOutcome::Failed(format!("out of sync at tick {tick}")));
            }
            FightStop::Failed(reason) => self.fail(reason),
        }
    }

    /// Both peers gave the same result: the fight goes, and the bot chooses what comes after.
    fn finish_fight(&mut self) {
        let Some(running) = self.fight.take() else {
            return;
        };
        self.log.line(running.summary_line("both gave the same result"));
        self.matches_played += 1;
        let counts = running.fight.counts();
        self.log.line(format!(
            "match over, {} of {} played; in all {} ticks run new, {} run again, {} stalls, {} skips",
            self.matches_played,
            self.options.matches,
            counts.new_ticks,
            counts.replayed_ticks,
            counts.stalls,
            counts.skips
        ));
        if self.flow.as_ref().is_none_or(MatchFlow::is_ended) {
            // The peer left once both gave the same result: the match was played.
            self.finish(BotOutcome::Completed);
            return;
        }
        if self.matches_played >= self.options.matches {
            self.leave_at = Some(self.now() + LAST_MATCH_SETTLE_TIME);
            return;
        }
        self.choose_after(AfterChoice::Rematch);
    }

    /// After the last match, once it has settled: the bot leaves, and its run is complete.
    fn leave_once_settled(&mut self, now: Duration) {
        if self.ending.is_some() || self.leave_at.is_none_or(|leave_at| now < leave_at) {
            return;
        }
        self.leave_at = None;
        if self.choose_after(AfterChoice::Leave) {
            self.finish(BotOutcome::Completed);
        }
    }

    /// Tells the peer what the bot chose after the match, and says whether it could.
    fn choose_after(&mut self, choice: AfterChoice) -> bool {
        let chosen = self
            .flow
            .as_mut()
            .is_some_and(|flow| flow.after(choice, &mut self.desk).is_ok());
        if !chosen {
            self.fail("what comes after can't be sent");
            return false;
        }
        self.log.line(format!("chose {choice:?}"));
        true
    }

    /// The flow is over: why, and whether that was after every match begun had its result.
    fn flow_ended(&mut self, reason: EndReason, now: Duration) {
        if self.ending.is_some() {
            return;
        }
        self.log.line(format!(
            "the match flow ended: {reason:?}: {}",
            end_lines(reason).join(" ")
        ));
        if let EndReason::OutOfSync { tick } = reason {
            if let Some(running) = &self.fight {
                let ours = running
                    .fight
                    .online()
                    .latest_confirmed_digest()
                    .map(|digest| digest.digest);
                let report = out_of_sync_report(&self.game.key, Some(running.fight.online()), tick, ours, None);
                self.log.line("OUT OF SYNC, found by the other player; our report:");
                self.log.lines(report.lines());
            }
        }
        let left = matches!(reason, EndReason::Left | EndReason::PeerLeft);
        let results_equal = self.fight.as_ref().is_some_and(|running| running.peer_result_equal);
        if left && results_equal {
            // The peer left right after the same results: the match counts once the session's
            // last word passes, as it would have had the bot chosen first.
            match self.advance_fight(1, now) {
                Some(stop) => self.stop_fight(stop),
                None => self.finish_fight(),
            }
            return;
        }
        let between_matches = self.fight.is_none() && self.loading.is_none() && self.loaded.is_none();
        if left && between_matches && self.matches_played > 0 {
            self.finish(BotOutcome::Completed);
        } else {
            self.finish(BotOutcome::Failed(end_lines(reason).join(" ")));
        }
    }

    // Ending.

    /// A local reason ends the match: the other peer is told.
    fn fail(&mut self, reason: &str) {
        if let Some(flow) = &mut self.flow {
            if !flow.is_ended() {
                let _ = flow.leave(&mut self.desk);
            }
        }
        self.finish(BotOutcome::Failed(reason.to_string()));
    }

    /// The run ends: the transport is left once the flow's farewell has gone.
    fn finish(&mut self, outcome: BotOutcome) {
        if self.ending.is_some() {
            return;
        }
        self.loading = None;
        self.loaded = None;
        if let Some(running) = self.fight.take() {
            let how_it_ended = match &outcome {
                BotOutcome::Completed => "completed".to_string(),
                BotOutcome::Failed(reason) => format!("ended: {reason}"),
            };
            self.log.line(running.summary_line(&how_it_ended));
        }
        self.ending = Some(Ending {
            outcome,
            since: self.now(),
            farewell_gone_at: None,
        });
    }

    /// Once the farewell has left the desk and had time to go, or was waited for long enough,
    /// the transport is left and the exit code is given.
    fn leave_once_said_farewell(&mut self, now: Duration) -> Option<ExitCode> {
        let ending = self.ending.as_mut()?;
        let waiting = self.flow.as_ref().is_some_and(MatchFlow::has_unsent_farewell);
        let waited_enough = now.saturating_sub(ending.since) >= FAREWELL_TIMEOUT;
        if waiting && !waited_enough {
            return None;
        }
        let gone_at = *ending.farewell_gone_at.get_or_insert(now);
        if now.saturating_sub(gone_at) < FAREWELL_CARRY_TIME {
            return None;
        }
        let _ = self.desk.request(TransportRequest::Leave);
        self.transport.carry(&mut self.desk, now.as_millis() as u64);
        let outcome = ending.outcome.clone();
        Some(match outcome {
            BotOutcome::Completed => {
                self.log.line(format!("done: {} matches played", self.matches_played));
                ExitCode::SUCCESS
            }
            BotOutcome::Failed(reason) => {
                self.log.line(format!("ended without completing: {reason}"));
                ExitCode::from(FAILURE_EXIT_CODE)
            }
        })
    }
}

/// The rules as a line says them.
fn rules_summary(rules: &OnlineRules) -> String {
    format!(
        "life {}%, round time {}, {} ticks a second",
        rules.life_percent, rules.round_time, rules.fight_ticks_per_second
    )
}

/// A result as a line says it.
fn result_summary(result: &MatchResult) -> String {
    format!(
        "tick {}, digest {:016x}, winner {:?}",
        result.tick, result.digest, result.winner
    )
}
