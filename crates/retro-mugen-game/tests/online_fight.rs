//! The fight under a rollback session, on the stock content: two peers, each with its own seat,
//! through a scripted transport that loses, repeats, delays and reorders, held to one straight
//! fight fed the same buttons the input delay later.
//!
//! - Every digest a peer takes of a confirmed tick is the straight fight's, no peer reports
//!   being out of step, ticks were run again, and at the end each peer's fight is the straight
//!   fight's.
//! - Every sound of the straight fight is heard by each peer as many times as the straight fight
//!   asks for it; a peer may hear besides a sound a prediction that turned out wrong asked for,
//!   which is never taken back.
//! - A fight that differs on one peer is out of step on both.
//! - A match is over for a peer only once the tick it ended on is settled there, and both give
//!   the same tick, digest and winner, the straight fight's.
//! - Saving and restoring the fight through its simulation allocates nothing once warm.
//!
//! Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "../../mugen-ai/tests/support/test_content.rs"]
mod test_content;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::{Path, PathBuf};

use mugen_ai::{CharacterBriefs, ComputerSeats};
use mugen_fight::{FightData, FightRumble, FightSound, FightSoundStop, FightState, SoundSource, PERSON_COUNT};
use mugen_file_system::{FileAnswer, FileRequest, RangeBytes};
use mugen_input::{ButtonSet, FrameInput, PlayerButton};
use netplay::{
    AdvanceReport, DatagramBytes, ScriptedTransport, SessionEvent, SessionSettings, Simulation, StepRange, TickDigest,
    TransportDesk, TransportEvent, TransportRequest, TransportScript, WIRE_VERSION,
};
use netplay_protocol::{GameDataDigest, LobbyReply, MatchKey};
use retro_mugen_game::online::{FightSimulation, FightTimeline, MatchEnd, OnlineFight};
use retro_mugen_game::{CarriedOutRequests, FightRequests, FightTick, RetroMugenGame, Screen, SoundRequest};

#[allow(dead_code)]
#[path = "../../mugen-ai/examples/support/test_tactics.rs"]
mod test_tactics;
use test_tactics::StandIn;

thread_local! {
    /// Allocations made on this thread: tests run side by side, each counting its own.
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

/// Counts the allocations of each thread.
struct CountingAllocator;

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.with(|count| count.set(count.get() + 1));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCATIONS.with(|count| count.set(count.get() + 1));
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn allocations() -> usize {
    ALLOCATIONS.with(Cell::get)
}

/// A step of the scripted transport is a tick at 60 a second, near enough.
const MILLISECONDS_PER_STEP: u64 = 16;
/// Twenty seconds: longer than the stock logo and intro together, or than loading a fight.
const TICKS_TO_WAIT: u32 = 60 * 20;
/// Steps played on the bad network: ten seconds of fighting.
const BAD_NETWORK_STEPS: u32 = 600;
/// Steps played on a perfect network after it, for every tick to be settled.
const SETTLING_STEPS: u32 = 60;
/// Steps played to see a difference reported: a few digests' worth.
const OUT_OF_STEP_STEPS: u32 = 200;
/// The longest a match of one-hit rounds is let run, a minute.
const LONGEST_MATCH_TICKS: u32 = 60 * 60;
/// How many ticks before the end of the match the other peer's datagrams are held back from:
/// fewer than the prediction window, so the peer runs past the end on predictions.
const HELD_BACK_BEFORE_END: u32 = 4;
/// How long they are held back: well under a second, which is when a quiet peer is reported.
const HELD_BACK_STEPS: u32 = 40;
/// Save and restore cycles that warm the saved fight's buffers, then those that are counted.
const WARMING_CYCLES: u32 = 60;
const COUNTED_CYCLES: u32 = 60;
/// `[Options] Life` low enough that a hit ends a round, for a match that ends soon.
const ONE_HIT_LIFE_PERCENT: i32 = 1;

/// A network that loses a fifth, repeats a tenth, and delays by up to six ticks in any order.
const BAD_NETWORK: TransportScript = TransportScript {
    loss_percent: 20,
    duplicate_percent: 10,
    datagram_delay: StepRange {
        shortest: 1,
        longest: 6,
    },
    reorder: true,
    message_delay: 3,
};

fn content() -> Option<PathBuf> {
    test_content::given()
}

/// Answers a request as a desktop host would, ranges included, with `config` as `mugen.cfg`.
fn answer(content: &Path, request: &FileRequest, config: &str) -> FileAnswer {
    if request.path == "data/mugen.cfg" {
        return FileAnswer::Found(config.as_bytes().into());
    }
    let whole = match std::fs::read(content.join(&request.path)) {
        Ok(bytes) => FileAnswer::Found(bytes.into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => FileAnswer::NotFound,
        Err(error) => FileAnswer::Failed(error.to_string()),
    };
    let Some(range) = request.range else {
        return whole;
    };
    let FileAnswer::Found(bytes) = whole else {
        return whole;
    };
    if range.start > bytes.len() as u64 {
        return FileAnswer::PastEnd;
    }
    let end = range.end().min(bytes.len() as u64) as usize;
    FileAnswer::FoundRange(RangeBytes {
        start: range.start,
        bytes: bytes[range.start as usize..end].into(),
        file_length: Some(bytes.len() as u64),
    })
}

/// A game on the stock content brought to the first tick of a versus fight of KFM against KFM,
/// with `[Options] Life` at `life_percent`, and the fight as it starts.
struct FightStart {
    game: RetroMugenGame,
    fight: FightState,
    computers: ComputerSeats,
}

impl FightStart {
    fn new(content: &Path, life_percent: i32) -> Self {
        let config = std::fs::read_to_string(content.join("data/mugen.cfg")).unwrap();
        let config = config.replace("Life = 100", &format!("Life = {life_percent}"));
        let mut game = RetroMugenGame::new(1);
        let frame = |game: &mut RetroMugenGame, held: [ButtonSet; PERSON_COUNT]| {
            let input = FrameInput {
                held,
                exit_held: false,
                ..FrameInput::NONE
            };
            game.update(retro_mugen_game::TICK, input).unwrap();
            while let Some(job) = game.move_catalogs.take_job() {
                let result = job.run();
                game.move_catalogs.complete(result);
            }
            for request in game.files.take_requests() {
                let answer = answer(content, &request, &config);
                game.files.complete(request, answer);
            }
        };
        let nothing = [ButtonSet::EMPTY; PERSON_COUNT];
        let first = |button: PlayerButton| [ButtonSet::EMPTY.with(button), ButtonSet::EMPTY];
        let run_until = |game: &mut RetroMugenGame, reached: fn(&Screen) -> bool| {
            for _ in 0..TICKS_TO_WAIT {
                if reached(game.screen()) {
                    return;
                }
                frame(game, nothing);
            }
            panic!("the wanted screen never came: {:?}", game.screen());
        };
        // The title's menu takes presses once its fade-in is over.
        run_until(
            &mut game,
            |screen| matches!(screen, Screen::Title(title) if title.is_waiting()),
        );
        // Versus is below Arcade; the first person picks, then the second, then the first's
        // choose button confirms the stage. Follows Ikemen-GO: the stage is chosen once every
        // side has picked.
        let tap = |game: &mut RetroMugenGame, held| {
            frame(game, held);
            frame(game, nothing);
        };
        tap(&mut game, first(PlayerButton::Down));
        tap(&mut game, first(PlayerButton::Start));
        run_until(&mut game, |screen| matches!(screen, Screen::Select(_)));
        tap(&mut game, first(PlayerButton::A));
        tap(&mut game, [ButtonSet::EMPTY, ButtonSet::EMPTY.with(PlayerButton::B)]);
        tap(&mut game, first(PlayerButton::A));
        run_until(&mut game, |screen| matches!(screen, Screen::Fight(_)));
        let Screen::Fight(state) = game.screen() else {
            unreachable!("reached");
        };
        let (fight, computers) = (state.fight.clone(), state.computers.clone());
        Self { game, fight, computers }
    }

    fn data(&self) -> FightData<'_> {
        self.game.fight().expect("it is fighting").data()
    }

    fn briefs(&self) -> &CharacterBriefs {
        &self.game.fight().expect("it is fighting").briefs
    }
}

/// What a fight's ticks handed over: its sounds, each as what tells it from another.
#[derive(Default)]
struct Heard {
    sounds: Vec<FightSound>,
}

impl FightRequests for Heard {
    fn stop_every_sound(&mut self) {}

    fn stop_sound(&mut self, _: &FightSoundStop) {}

    fn sound(&mut self, request: SoundRequest) {
        if let SoundRequest::Play(sound) = request {
            self.sounds.push(FightSound { order: 0, ..*sound });
        }
    }

    fn rumble(&mut self, _: &FightRumble) {}
}

/// The digest a session takes of `fight` and its `computers`.
fn digest_of(fight: &mut FightState, computers: &mut ComputerSeats, data: FightData, briefs: &CharacterBriefs) -> u64 {
    let mut carried_out = CarriedOutRequests::default();
    let simulation = FightSimulation {
        fight_tick: FightTick {
            fight,
            computers,
            data,
            briefs,
            carried_out: &mut carried_out,
            requests: &mut Heard::default(),
        },
        timeline: &mut FightTimeline::default(),
    };
    simulation.digest()
}

/// A fight run straight, every tick with the buttons both people hold on it.
struct Straight {
    fight: FightState,
    computers: ComputerSeats,
    /// By tick, the buttons of the fight's people.
    buttons: Vec<[ButtonSet; PERSON_COUNT]>,
    /// By tick, the digest of the state after it.
    digests: Vec<u64>,
    heard: Heard,
    end: Option<MatchEnd>,
}

impl Straight {
    /// `ticks` of the fight, its people played by stand-ins from the first tick past the input
    /// delay, as the peers' first ticks have no buttons; until the match ends and `after_end`
    /// ticks more, when `until_the_end`.
    fn played(start: &FightStart, ticks: u32, delay: u32, until_the_end: Option<u32>) -> Self {
        let mut stand_ins = [StandIn::new(1_234_567), StandIn::new(7_654_321)];
        Self::run(start, ticks, until_the_end, |tick, fight, data| {
            if tick < delay {
                [ButtonSet::EMPTY; PERSON_COUNT]
            } else {
                std::array::from_fn(|person| stand_ins[person].next_for_person(fight, &data, start.briefs(), person))
            }
        })
    }

    /// As [`Self::played`], but the second person presses nothing.
    fn played_against_one_standing_still(
        start: &FightStart,
        ticks: u32,
        delay: u32,
        until_the_end: Option<u32>,
    ) -> Self {
        let mut stand_in = StandIn::new(1_234_567);
        Self::run(start, ticks, until_the_end, |tick, fight, data| {
            let mut held = [ButtonSet::EMPTY; PERSON_COUNT];
            if tick >= delay {
                held[0] = stand_in.next_for_person(fight, &data, start.briefs(), 0);
            }
            held
        })
    }

    /// The first `ticks` of a fight given `buttons`.
    fn replayed(start: &FightStart, ticks: u32, buttons: &[[ButtonSet; PERSON_COUNT]]) -> Self {
        Self::run(start, ticks, None, |tick, _, _| buttons[tick as usize])
    }

    fn run(
        start: &FightStart,
        ticks: u32,
        after_end: Option<u32>,
        mut buttons_on: impl FnMut(u32, &FightState, FightData) -> [ButtonSet; PERSON_COUNT],
    ) -> Self {
        let data = start.data();
        let briefs = start.briefs();
        let mut straight = Self {
            fight: start.fight.clone(),
            computers: start.computers.clone(),
            buttons: Vec::new(),
            digests: Vec::new(),
            heard: Heard::default(),
            end: None,
        };
        let mut carried_out = CarriedOutRequests::default();
        for tick in 0..ticks {
            if let (Some(after_end), Some(end)) = (after_end, straight.end) {
                if tick > end.tick + after_end {
                    break;
                }
            }
            let held = buttons_on(tick, &straight.fight, data);
            straight.buttons.push(held);
            FightTick {
                fight: &mut straight.fight,
                computers: &mut straight.computers,
                data,
                briefs,
                carried_out: &mut carried_out,
                requests: &mut straight.heard,
            }
            .run(held);
            let digest = digest_of(&mut straight.fight, &mut straight.computers, data, briefs);
            straight.digests.push(digest);
            if straight.end.is_none() && straight.fight.score.is_over() {
                straight.end = Some(MatchEnd {
                    tick,
                    digest,
                    winner: straight.fight.score.winner,
                });
            }
        }
        straight
    }
}

/// One peer: its online fight, its own copy of the fight, and its desk.
struct Peer {
    online: OnlineFight,
    fight: FightState,
    computers: ComputerSeats,
    carried_out: CarriedOutRequests,
    heard: Heard,
    desk: TransportDesk,
    outgoing: DatagramBytes,
    reports: Vec<AdvanceReport>,
    /// Each digest of a confirmed tick the session took, once.
    digests: Vec<TickDigest>,
    /// Datagrams that came while the peer's are held back.
    held_back: Option<Vec<DatagramBytes>>,
}

impl Peer {
    fn new(start: &FightStart, local_seat: usize) -> Self {
        let online = OnlineFight::start(
            SessionSettings::default(),
            local_seat,
            &start.fight,
            &start.computers,
            start.data(),
            start.briefs(),
        )
        .unwrap();
        Self {
            online,
            fight: start.fight.clone(),
            computers: start.computers.clone(),
            carried_out: CarriedOutRequests::default(),
            heard: Heard::default(),
            desk: TransportDesk::new(),
            outgoing: DatagramBytes::new(),
            reports: Vec::new(),
            digests: Vec::new(),
            held_back: None,
        }
    }

    /// Hands every datagram on the desk to the session, or keeps it while they are held back.
    fn receive(&mut self, now_milliseconds: u64) {
        while let Some(event) = self.desk.next_event() {
            if let TransportEvent::Datagram(datagram) = event {
                match &mut self.held_back {
                    Some(kept) => kept.push(datagram),
                    None => {
                        self.online.receive(datagram.as_slice(), now_milliseconds);
                    }
                }
            }
        }
    }

    /// Hands over what was held back, and lets what comes through again.
    fn release(&mut self, now_milliseconds: u64) {
        for datagram in self.held_back.take().unwrap_or_default() {
            self.online.receive(datagram.as_slice(), now_milliseconds);
        }
    }

    /// Runs the tick that is due, the person here holding what `buttons` gives their seat on
    /// the tick that plays it, the input delay later.
    fn advance(
        &mut self,
        now_milliseconds: u64,
        data: FightData,
        briefs: &CharacterBriefs,
        buttons: &[[ButtonSet; PERSON_COUNT]],
    ) {
        let delay = self.online.settings().input_delay;
        let played_on = (self.online.current_tick() + delay) as usize;
        let local_held = buttons
            .get(played_on)
            .map_or(ButtonSet::EMPTY, |held| held[self.online.local_seat()]);
        let report = self.online.tick(
            now_milliseconds,
            local_held,
            FightTick {
                fight: &mut self.fight,
                computers: &mut self.computers,
                data,
                briefs,
                carried_out: &mut self.carried_out,
                requests: &mut self.heard,
            },
            &mut self.outgoing,
        );
        self.desk.send_datagram(&self.outgoing);
        self.reports.push(report);
        if let Some(digest) = self.online.latest_confirmed_digest() {
            if self.digests.last() != Some(&digest) {
                self.digests.push(digest);
            }
        }
    }

    fn replayed_ticks(&self) -> u32 {
        self.reports.iter().map(|report| report.replayed_ticks).sum()
    }

    fn reported(&self, wanted: impl Fn(SessionEvent) -> bool) -> bool {
        self.reports.iter().any(|report| report.events.iter().any(&wanted))
    }
}

fn the_test_key() -> MatchKey {
    MatchKey {
        protocol_version: u16::from(WIRE_VERSION),
        engine_version: "0.1.0".into(),
        game_data_digest: GameDataDigest::from_bytes([7; 32]),
    }
}

/// Two peers connected through a scripted transport: the first makes a room, the second joins it.
fn connected(seed: i32, script: TransportScript, first: &mut Peer, second: &mut Peer) -> ScriptedTransport {
    let mut transport = ScriptedTransport::new(seed, script);
    first
        .desk
        .request(TransportRequest::CreateRoom { key: the_test_key() })
        .unwrap();
    transport.step(&mut first.desk, &mut second.desk);
    let Some(TransportEvent::Lobby(LobbyReply::Seated(seat))) = first.desk.next_event() else {
        panic!("the room's maker is seated");
    };
    second
        .desk
        .request(TransportRequest::JoinRoom {
            code: seat.code,
            key: the_test_key(),
        })
        .unwrap();
    transport.step(&mut first.desk, &mut second.desk);
    while second.desk.next_event().is_some() {}
    while first.desk.next_event().is_some() {}
    assert!(transport.is_connected());
    transport
}

/// One step: the transport carries, then each peer takes what came and runs its tick.
fn step(
    transport: &mut ScriptedTransport,
    peers: [&mut Peer; 2],
    data: FightData,
    briefs: &CharacterBriefs,
    buttons: &[[ButtonSet; PERSON_COUNT]],
) {
    let [first, second] = peers;
    transport.step(&mut first.desk, &mut second.desk);
    let now = transport.steps() * MILLISECONDS_PER_STEP;
    for peer in [first, second] {
        peer.receive(now);
        peer.advance(now, data, briefs, buttons);
    }
}

/// How many of `sounds` are `sound`, wherever on the screen each was asked for and whatever it
/// follows: a sound a prediction started is the same sound when the tick is run again, and it
/// goes on from where it started, so its place may be the prediction's and not the straight
/// fight's. How often it is heard is the straight fight's all the same.
fn count_of(sound: &FightSound, sounds: &[FightSound]) -> usize {
    let placed_anywhere = |sound: &FightSound| FightSound {
        screen_x: 0,
        source: SoundSource::Screen,
        ..*sound
    };
    sounds
        .iter()
        .filter(|other| placed_anywhere(other) == placed_anywhere(sound))
        .count()
}

#[test]
fn two_peers_on_a_bad_network_play_the_straight_fight_and_hear_each_sound_once() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let start = FightStart::new(&content, 100);
    let data = start.data();
    let briefs = start.briefs();
    let delay = SessionSettings::default().input_delay;
    let all_steps = BAD_NETWORK_STEPS + SETTLING_STEPS;
    // A tick more than any peer runs, for the buttons it gives the delay later.
    let script = Straight::played(&start, all_steps + delay + 1, delay, None);
    let (mut first, mut second) = (Peer::new(&start, 0), Peer::new(&start, 1));
    let mut transport = connected(1, BAD_NETWORK, &mut first, &mut second);
    for _ in 0..BAD_NETWORK_STEPS {
        step(&mut transport, [&mut first, &mut second], data, briefs, &script.buttons);
    }
    transport.set_script(TransportScript::PERFECT);
    for _ in 0..SETTLING_STEPS {
        step(&mut transport, [&mut first, &mut second], data, briefs, &script.buttons);
    }
    for peer in [&first, &second] {
        let seat = peer.online.local_seat();
        assert!(!peer.reported(|event| matches!(event, SessionEvent::OutOfSync { .. })));
        assert!(peer.replayed_ticks() > 0, "seat {seat}: predictions were corrected");
        assert!(!peer.digests.is_empty(), "seat {seat}: digests were taken");
        for digest in &peer.digests {
            assert_eq!(
                digest.digest, script.digests[digest.tick as usize],
                "seat {seat}: the digest of tick {}",
                digest.tick
            );
        }
        // On the perfect network every tick run is settled, so the fight is the straight one.
        let ticks = peer.online.current_tick();
        assert_eq!(peer.online.settled_tick(), Some(ticks - 1), "seat {seat}");
        let straight = Straight::replayed(&start, ticks, &script.buttons);
        assert!(
            peer.fight == straight.fight,
            "seat {seat}: the fight after tick {}",
            ticks - 1
        );
        assert_eq!(peer.computers, straight.computers, "seat {seat}");

        let heard_straight = &straight.heard.sounds;
        assert!(
            !heard_straight.is_empty(),
            "the fight has to make sounds for this to say anything"
        );
        for sound in heard_straight {
            assert_eq!(
                count_of(sound, &peer.heard.sounds),
                count_of(sound, heard_straight),
                "seat {seat}: {sound:?}, heard as often as the straight fight asks"
            );
        }
        // Sounds no prediction moved are heard where the straight fight asked for them.
        let placed_as_straight = peer
            .heard
            .sounds
            .iter()
            .filter(|sound| heard_straight.contains(sound))
            .count();
        assert!(
            placed_as_straight > 0,
            "seat {seat}: some sounds where the straight fight has them"
        );
        let from_wrong_predictions = peer
            .heard
            .sounds
            .iter()
            .filter(|sound| count_of(sound, heard_straight) == 0)
            .count();
        eprintln!(
            "seat {seat}: {} ticks run again, {} sounds heard, {from_wrong_predictions} of them from predictions \
             that turned out wrong",
            peer.replayed_ticks(),
            peer.heard.sounds.len()
        );
    }
}

#[test]
fn a_fight_that_differs_on_one_peer_is_out_of_step_on_both() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let start = FightStart::new(&content, 100);
    let data = start.data();
    let briefs = start.briefs();
    let delay = SessionSettings::default().input_delay;
    let script = Straight::played(&start, OUT_OF_STEP_STEPS + delay + 1, delay, None);
    let (mut first, mut second) = (Peer::new(&start, 0), Peer::new(&start, 1));
    // One thing differs: the second peer's generator has drawn a number more.
    second.fight.random.random();
    let mut transport = connected(2, TransportScript::PERFECT, &mut first, &mut second);
    for _ in 0..OUT_OF_STEP_STEPS {
        step(&mut transport, [&mut first, &mut second], data, briefs, &script.buttons);
    }
    for peer in [&first, &second] {
        assert!(
            peer.reported(|event| matches!(event, SessionEvent::OutOfSync { .. })),
            "seat {}",
            peer.online.local_seat()
        );
    }
}

#[test]
fn a_match_is_over_once_the_tick_it_ended_on_is_settled() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let start = FightStart::new(&content, ONE_HIT_LIFE_PERCENT);
    let data = start.data();
    let briefs = start.briefs();
    let settings = SessionSettings::default();
    let delay = settings.input_delay;
    // Ticks enough past the end for a peer's buttons to cover the ticks it runs then.
    let past_the_end = settings.prediction_window + delay + HELD_BACK_STEPS + SETTLING_STEPS;
    // The second person stands still, so the first wins: with both pressing, one-hit rounds can
    // trade hits into draws until the match is drawn, which follows Ikemen-GO's draw rules and
    // leaves no winner.
    let script = Straight::played_against_one_standing_still(&start, LONGEST_MATCH_TICKS, delay, Some(past_the_end));
    let end = script.end.expect("a match of one-hit rounds ends within a minute");
    let (mut first, mut second) = (Peer::new(&start, 0), Peer::new(&start, 1));
    let mut transport = connected(3, BAD_NETWORK, &mut first, &mut second);

    // Played until the first peer has settled nearly up to the end, then nothing reaches it.
    while first
        .online
        .settled_tick()
        .is_none_or(|tick| tick + HELD_BACK_BEFORE_END < end.tick)
    {
        assert!(first.online.match_is_over().is_none());
        step(&mut transport, [&mut first, &mut second], data, briefs, &script.buttons);
    }
    first.held_back = Some(Vec::new());
    for _ in 0..HELD_BACK_STEPS {
        step(&mut transport, [&mut first, &mut second], data, briefs, &script.buttons);
        assert!(first.online.match_is_over().is_none(), "the end isn't settled");
    }
    assert_eq!(
        first.online.predicted_end(),
        Some(end),
        "on predictions, the first peer ran past the end"
    );
    assert!(first.online.settled_tick().unwrap() < end.tick);

    let now = transport.steps() * MILLISECONDS_PER_STEP;
    first.release(now);
    transport.set_script(TransportScript::PERFECT);
    for _ in 0..SETTLING_STEPS {
        step(&mut transport, [&mut first, &mut second], data, briefs, &script.buttons);
    }
    assert_eq!(first.online.match_is_over(), Some(end), "the straight fight's end");
    assert_eq!(second.online.match_is_over(), Some(end), "the same on both");
    assert!(end.winner.is_some());
}

#[test]
fn saving_and_restoring_the_fight_allocates_nothing_once_warm() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let start = FightStart::new(&content, 100);
    let data = start.data();
    let briefs = start.briefs();
    let (mut fight, mut computers) = (start.fight.clone(), start.computers.clone());
    let (mut carried_out, mut heard, mut timeline) = (
        CarriedOutRequests::default(),
        Heard::default(),
        FightTimeline::default(),
    );
    let mut stand_ins = [StandIn::new(1), StandIn::new(2)];
    let mut simulation = FightSimulation {
        fight_tick: FightTick {
            fight: &mut fight,
            computers: &mut computers,
            data,
            briefs,
            carried_out: &mut carried_out,
            requests: &mut heard,
        },
        timeline: &mut timeline,
    };
    let mut saved = simulation.new_saved();
    let mut counted = 0;
    for cycle in 0..WARMING_CYCLES + COUNTED_CYCLES {
        let buttons = std::array::from_fn(|seat| {
            if seat < PERSON_COUNT {
                stand_ins[seat].next_for_person(simulation.fight_tick.fight, &data, briefs, seat)
            } else {
                ButtonSet::EMPTY
            }
        });
        let before = allocations();
        simulation.save(&mut saved);
        let after_save = allocations();
        simulation.advance(&buttons, false);
        let before_restore = allocations();
        simulation.restore(&saved);
        let after_restore = allocations();
        simulation.advance(&buttons, true);
        if cycle >= WARMING_CYCLES {
            counted += (after_save - before) + (after_restore - before_restore);
        }
    }
    assert_eq!(counted, 0, "allocations in {COUNTED_CYCLES} saves and restores");
}
