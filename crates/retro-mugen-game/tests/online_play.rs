//! Online play through the whole game, on the stock content: two games in one process, joined by
//! a scripted transport that also plays the lobby, each driven by its first person's buttons.
//!
//! - A room: the title, the online menu, the notice, a room made and joined with its code, the
//!   select screen, both picks and seat 0's stage, loading, a fight under the session, the same
//!   result on both, what comes after, a rematch, and leaving mid-fight, which ends the other at
//!   a message.
//! - The queue: both are seated, no stage is chosen, and both fight on the same stage.
//! - Refusals: another game's data is refused a room; a game that ships a manifest saying it holds
//!   what it doesn't is found out before tick 0, the rules named on both.
//! - A peer that goes silent mid-fight ends the other at the lost connection.
//!
//! Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "../../mugen-ai/tests/support/test_content.rs"]
mod test_content;

use std::path::{Path, PathBuf};

use mugen_fight::RoundPhase;
use mugen_file_system::{FileAnswer, FileCache, FileRequest, RangeBytes};
use mugen_input::{ButtonSet, FrameInput, PlayerButton};
use mugen_screens::MainMenuOption;
use mugen_stages::UNZOOMED;
use netplay::{MatchMessage, ScriptedTransport, TransportRequest, TransportScript};
use retro_mugen_game::loading::{LoadStep, Progress};
use retro_mugen_game::online::{
    engine_version, GameManifestLoader, OnlinePage, AFTER_ITEMS, MENU_ITEMS, SHIPPED_MANIFEST_PATH,
};
use retro_mugen_game::{GameEvent, RetroMugenGame, Screen};

/// What the games are told the service is: the scripted transport stands in for it.
const SCRIPTED_SERVICE: &str = "scripted://lobby";
/// `[Options] Life` low enough that a hit ends a round.
const ONE_HIT_LIFE: &str = "Life = 1";
/// Another game's rules.
const OTHER_LIFE: &str = "Life = 50";
const STOCK_LIFE: &str = "Life = 100";
/// The longest any one wait is let run: a minute at 60 frames a second.
const LONGEST_WAIT_FRAMES: u32 = 60 * 60;
/// Frames for a screen to settle after it starts: its fade-in, and a tick more.
const SETTLE_FRAMES: u32 = 40;
/// How often the first person kicks once close to the other, and how close that is, in the
/// the units of the stock game's size: a little more than a kick reaches.
const KICK_EVERY_FRAMES: u32 = 30;
const HITTING_DISTANCE: f64 = 200.0;
/// Longer than a quiet peer is waited for before it is lost: five seconds.
const SILENCE_FRAMES: u32 = 60 * 7;
/// How many times seat 1 presses a button on its versus screen.
const SKIP_PRESSES: u32 = 3;
/// How far apart the two fights may start: the start's way across the transport, and a frame.
const FIGHTS_APART_FRAMES: u32 = 3;
/// More taps than any cursor needs to cross the stock grid.
const LONGEST_CURSOR_WALK: u32 = 40;
/// A cell, or a stage, past any grid or stage list the stock game has.
const BEYOND_ANY_GRID: u32 = 10_000;

fn content() -> Option<PathBuf> {
    test_content::given()
}

/// Answers a request as a desktop host would, ranges included, with `config` as `mugen.cfg` and
/// `manifest`, if any, as the shipped manifest.
fn answer(content: &Path, request: &FileRequest, config: &str, manifest: Option<&str>) -> FileAnswer {
    if request.path == "data/mugen.cfg" {
        return FileAnswer::Found(config.as_bytes().into());
    }
    if request.path == SHIPPED_MANIFEST_PATH {
        return match manifest {
            Some(text) => FileAnswer::Found(text.as_bytes().into()),
            None => FileAnswer::NotFound,
        };
    }
    let whole = match std::fs::read(content.join(&request.path)) {
        Ok(bytes) => FileAnswer::Found(bytes.into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => FileAnswer::NotFound,
        Err(error) => FileAnswer::Failed(error.to_string()),
    };
    let (Some(range), FileAnswer::Found(bytes)) = (request.range, &whole) else {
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

/// The stock `mugen.cfg` with `life` in place of its `[Options] Life`.
fn config_with(content: &Path, life: &str) -> String {
    std::fs::read_to_string(content.join("data/mugen.cfg"))
        .unwrap()
        .replace(STOCK_LIFE, life)
}

/// The stock `mugen.cfg`'s `[Misc] ForceStageZoomout`, left as a comment, and written.
const STOCK_FORCED_ZOOM_OUT_COMMENT: &str = ";ForceStageZoomout = .75";
const FORCED_ZOOM_OUT_LINE: &str = "ForceStageZoomout = .75";
/// What that line forces.
const FORCED_ZOOM_OUT: f32 = 0.75;

/// [`config_with`], forcing the stage zoom-out the stock file has as a comment.
fn forcing_stage_zoom_out(config: String) -> String {
    assert!(
        config.contains(STOCK_FORCED_ZOOM_OUT_COMMENT),
        "the stock file has the key as a comment"
    );
    config.replace(STOCK_FORCED_ZOOM_OUT_COMMENT, FORCED_ZOOM_OUT_LINE)
}

/// The manifest a game with `config` works out.
fn worked_out_manifest(content: &Path, config: &str) -> String {
    let mut files = FileCache::new();
    let mut loader = GameManifestLoader::working_out();
    loop {
        if let Progress::Done(manifest) = loader.poll(&mut files).unwrap() {
            return manifest.to_text();
        }
        for request in files.take_requests() {
            let answer = answer(content, &request, config, None);
            files.complete(request, answer);
        }
    }
}

/// One game and what it is served.
struct Peer {
    game: RetroMugenGame,
    config: String,
    manifest: Option<String>,
    events: Vec<GameEvent>,
    /// Whether the game runs at all: a silent peer doesn't.
    running: bool,
}

impl Peer {
    fn new(seed: i32, config: String, manifest: Option<String>) -> Self {
        let mut game = RetroMugenGame::new(seed);
        game.set_online_transport_available(true);
        game.set_online_service(Some(SCRIPTED_SERVICE.to_string()));
        Self {
            game,
            config,
            manifest,
            events: Vec::new(),
            running: true,
        }
    }

    fn frame(&mut self, content: &Path, input: FrameInput) {
        if !self.running {
            return;
        }
        let events = self.game.update(retro_mugen_game::TICK, input).unwrap();
        self.events.extend(events);
        while let Some(job) = self.game.move_catalogs.take_job() {
            let result = job.run();
            self.game.move_catalogs.complete(result);
        }
        for request in self.game.files.take_requests() {
            let answer = answer(content, &request, &self.config, self.manifest.as_deref());
            self.game.files.complete(request, answer);
        }
    }

    fn page(&self) -> Option<OnlinePage> {
        match self.game.screen() {
            Screen::Online(screen) => Some(screen.page),
            _ => None,
        }
    }

    fn message_lines(&self) -> Vec<String> {
        match self.game.screen() {
            Screen::Online(screen) if screen.page == OnlinePage::Message => screen.view.lines.clone(),
            other => panic!("not a message: {other:?}"),
        }
    }

    fn fighting(&self) -> bool {
        matches!(self.game.screen(), Screen::Fight(state) if state.fight.round.phase() == RoundPhase::Fight)
    }
}

/// The two games, the transport between them, and the content.
struct Pair {
    content: PathBuf,
    peers: [Peer; 2],
    transport: ScriptedTransport,
    frames: u32,
}

const FIRST: usize = 0;
const SECOND: usize = 1;

fn held(button: PlayerButton) -> FrameInput {
    FrameInput {
        held: [ButtonSet::EMPTY.with(button), ButtonSet::EMPTY],
        ..FrameInput::NONE
    }
}

impl Pair {
    fn new(content: PathBuf, peers: [Peer; 2]) -> Self {
        Self {
            content,
            peers,
            transport: ScriptedTransport::new(1, TransportScript::PERFECT),
            frames: 0,
        }
    }

    /// One frame of both games with these inputs, then the transport carries.
    fn frame_with(&mut self, inputs: [FrameInput; 2]) {
        for (peer, input) in self.peers.iter_mut().zip(inputs) {
            peer.frame(&self.content, input);
        }
        if self.peers.iter().all(|peer| peer.running) {
            let [first, second] = &mut self.peers;
            self.transport.step(&mut first.game.online, &mut second.game.online);
        }
        self.frames += 1;
    }

    fn idle(&mut self, frames: u32) {
        for _ in 0..frames {
            self.frame_with([FrameInput::NONE; 2]);
        }
    }

    /// `peer` presses `button` for a frame and lets go for one.
    fn tap(&mut self, peer: usize, button: PlayerButton) {
        let mut inputs = [FrameInput::NONE; 2];
        inputs[peer] = held(button);
        self.frame_with(inputs);
        self.idle(1);
    }

    fn tap_escape(&mut self, peer: usize) {
        let mut inputs = [FrameInput::NONE; 2];
        inputs[peer] = FrameInput {
            exit_held: true,
            ..FrameInput::NONE
        };
        self.frame_with(inputs);
        self.idle(1);
    }

    fn run_until(&mut self, what: &str, reached: impl Fn(&[Peer; 2]) -> bool) {
        for _ in 0..LONGEST_WAIT_FRAMES {
            if reached(&self.peers) {
                return;
            }
            self.idle(1);
        }
        panic!(
            "{what} never came: {:?} / {:?}",
            self.peers[FIRST].game.screen(),
            self.peers[SECOND].game.screen()
        );
    }

    /// From wherever it is, `peer` reaches the title, chooses Online, accepts the notice, and is
    /// on the online menu.
    fn open_online(&mut self, peer: usize) {
        self.run_until("the title", |peers| {
            matches!(peers[peer].game.screen(), Screen::Title(_))
        });
        self.idle(SETTLE_FRAMES);
        for _ in 0..MainMenuOption::ALL.len() {
            let Screen::Title(state) = self.peers[peer].game.screen() else {
                panic!("the title")
            };
            let items = &self.peers[peer].game.resources().unwrap().motif.title.menu.items;
            if items[state.selected].kind == MainMenuOption::Online {
                break;
            }
            self.tap(peer, PlayerButton::Down);
        }
        self.tap(peer, PlayerButton::A);
        self.run_until("the notice", |peers| {
            matches!(peers[peer].page(), Some(OnlinePage::Notice | OnlinePage::Menu))
        });
        if self.peers[peer].page() == Some(OnlinePage::Notice) {
            self.tap(peer, PlayerButton::A);
        }
        assert_eq!(self.peers[peer].page(), Some(OnlinePage::Menu));
        assert!(self.peers[peer]
            .events
            .iter()
            .any(|event| matches!(event, GameEvent::SaveSettings { text, .. } if text.contains("NoticeAccepted = 1"))));
    }

    /// On the online menu, `peer` chooses `item`.
    fn choose_on_the_menu(&mut self, peer: usize, item: &str) {
        let index = MENU_ITEMS.iter().position(|each| *each == item).unwrap();
        for _ in 0..index {
            self.tap(peer, PlayerButton::Down);
        }
        self.tap(peer, PlayerButton::A);
    }

    /// The first makes a room; the second joins it with its code.
    fn meet_in_a_room(&mut self) {
        self.choose_on_the_menu(FIRST, retro_mugen_game_texts::CREATE_ROOM);
        self.run_until("the room", |peers| {
            matches!(peers[FIRST].page(), Some(OnlinePage::RoomCreated(_)))
        });
        let Some(OnlinePage::RoomCreated(code)) = self.peers[FIRST].page() else {
            unreachable!("reached")
        };
        self.choose_on_the_menu(SECOND, retro_mugen_game_texts::JOIN_ROOM);
        assert!(matches!(self.peers[SECOND].page(), Some(OnlinePage::CodeEntry(_))));
        for digit in code.to_string().bytes().map(|digit| digit - b'0') {
            for _ in 0..digit {
                self.tap(SECOND, PlayerButton::Up);
            }
            self.tap(SECOND, PlayerButton::Right);
        }
        self.tap(SECOND, PlayerButton::A);
    }

    /// Both reach the select screen, pick the cell under their cursor, and the first chooses
    /// the stage when `first_chooses_stage`.
    fn pick(&mut self, first_chooses_stage: bool) {
        self.run_until("the select screens", |peers| {
            peers.iter().all(|peer| matches!(peer.game.screen(), Screen::Select(_)))
        });
        self.idle(SETTLE_FRAMES);
        self.tap(FIRST, PlayerButton::A);
        self.tap(SECOND, PlayerButton::A);
        if first_chooses_stage {
            self.idle(SETTLE_FRAMES);
            self.tap(FIRST, PlayerButton::A);
        }
    }

    /// Plays until both fight, then the first walks at the second, punching, until both are on
    /// what comes after the match.
    fn fight_to_the_end(&mut self) {
        self.run_until("the fights", |peers| peers.iter().all(Peer::fighting));
        for frame in 0..LONGEST_WAIT_FRAMES {
            if self
                .peers
                .iter()
                .all(|peer| peer.page() == Some(OnlinePage::AfterMatch))
            {
                return;
            }
            // Close enough to hit, the first kicks now and then; else it walks at the other.
            let distance = match self.peers[FIRST].game.screen() {
                Screen::Fight(state) => {
                    let players = state.fight.players.reached();
                    (players[1].position.x - players[0].position.x).abs()
                }
                _ => f64::MAX,
            };
            let buttons = if distance > HITTING_DISTANCE {
                ButtonSet::EMPTY.with(PlayerButton::Right)
            } else if frame % KICK_EVERY_FRAMES == 0 {
                ButtonSet::EMPTY.with(PlayerButton::A)
            } else {
                ButtonSet::EMPTY
            };
            let first = FrameInput {
                held: [buttons, ButtonSet::EMPTY],
                ..FrameInput::NONE
            };
            self.frame_with([first, FrameInput::NONE]);
        }
        panic!(
            "the match never ended: {} / {}",
            describe(&self.peers[FIRST]),
            describe(&self.peers[SECOND])
        );
    }

    fn replays(&self, peer: usize) -> usize {
        let events = &self.peers[peer].events;
        events
            .iter()
            .filter(|event| matches!(event, GameEvent::OnlineReplay(_)))
            .count()
    }
}

/// Where a peer is, in short.
fn describe(peer: &Peer) -> String {
    match peer.game.screen() {
        Screen::Fight(state) => {
            let online = state.online.as_ref().map(|online| {
                format!(
                    "tick {} confirmed {:?} settled {:?} end {:?} over {:?}",
                    online.fight.current_tick(),
                    online.fight.confirmed_tick(),
                    online.fight.settled_tick(),
                    online.fight.predicted_end(),
                    online.fight.match_is_over()
                )
            });
            format!(
                "fight {:?} wins {:?} over {} lives {:?}; {online:?}",
                state.fight.round.phase(),
                state.fight.score.wins,
                state.fight.score.is_over(),
                state
                    .fight
                    .players
                    .reached()
                    .iter()
                    .take(2)
                    .map(|player| (player.life(), player.position, player.state_number()))
                    .collect::<Vec<_>>()
            )
        }
        other => format!("{other:?}"),
    }
}

/// The online menu's item names, as the test chooses them.
mod retro_mugen_game_texts {
    pub const QUICK_MATCH: &str = "Quick match";
    pub const CREATE_ROOM: &str = "Create room";
    pub const JOIN_ROOM: &str = "Join room";
}

/// Two games on the stock content with one-hit rounds, or `None` when there is no content or the
/// build doesn't know its engine version.
fn one_hit_pair() -> Option<Pair> {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return None;
    };
    if engine_version().is_none() {
        eprintln!("this build doesn't know its engine version, so it isn't offered online play; skipping");
        return None;
    }
    let config = config_with(&content, ONE_HIT_LIFE);
    let peers = [Peer::new(1, config.clone(), None), Peer::new(2, config, None)];
    Some(Pair::new(content, peers))
}

#[test]
fn a_room_plays_a_match_a_rematch_and_is_left_mid_fight() {
    let Some(mut pair) = one_hit_pair() else { return };
    pair.open_online(FIRST);
    pair.open_online(SECOND);
    pair.meet_in_a_room();
    pair.pick(true);
    pair.fight_to_the_end();
    for peer in [FIRST, SECOND] {
        assert_eq!(pair.replays(peer), 1, "peer {peer} handed over its replay");
        assert!(pair.peers[peer].game.fight().is_none(), "the fight was let go of");
    }

    // Both choose a rematch: a fresh fight, the same characters.
    assert_eq!(AFTER_ITEMS[0], "Rematch");
    pair.tap(FIRST, PlayerButton::A);
    pair.tap(SECOND, PlayerButton::A);
    pair.run_until("the second fights", |peers| peers.iter().all(Peer::fighting));
    pair.idle(SETTLE_FRAMES);
    for peer in &pair.peers {
        let statistics = peer.game.online_statistics().expect("an online fight measures itself");
        assert!(statistics.prediction.new_ticks > 0, "{statistics:?}");
        assert!(statistics.datagrams.received > 0, "{statistics:?}");
    }

    // The first leaves mid-fight: Esc asks first, the fight going on meanwhile.
    pair.tap_escape(FIRST);
    assert!(pair.peers[FIRST].game.online_overlay().is_some(), "leave the match?");
    assert!(matches!(pair.peers[FIRST].game.screen(), Screen::Fight(_)));
    pair.tap(FIRST, PlayerButton::Down);
    pair.tap(FIRST, PlayerButton::A);
    assert_eq!(pair.peers[FIRST].page(), Some(OnlinePage::Menu));
    pair.run_until("the other's message", |peers| {
        peers[SECOND].page() == Some(OnlinePage::Message)
    });
    assert_eq!(pair.peers[SECOND].message_lines(), ["The other player left."]);
    pair.tap(SECOND, PlayerButton::A);
    assert_eq!(pair.peers[SECOND].page(), Some(OnlinePage::Menu));
    pair.idle(SETTLE_FRAMES);
    for peer in &pair.peers {
        assert!(peer.game.state().online.is_none(), "nothing of the match is left");
        assert!(peer.game.fight().is_none());
        assert!(
            peer.game.online_statistics().is_none(),
            "nothing is measured outside a fight"
        );
    }
    assert!(!pair.transport.is_connected(), "the transport was left");
}

#[test]
fn the_queue_seats_two_on_one_stage_without_a_choice() {
    let Some(mut pair) = one_hit_pair() else { return };
    pair.open_online(FIRST);
    pair.open_online(SECOND);
    pair.choose_on_the_menu(FIRST, retro_mugen_game_texts::QUICK_MATCH);
    pair.idle(SETTLE_FRAMES);
    assert_eq!(pair.peers[FIRST].page(), Some(OnlinePage::Searching));
    pair.choose_on_the_menu(SECOND, retro_mugen_game_texts::QUICK_MATCH);
    pair.pick(false);
    pair.run_until("the fights", |peers| peers.iter().all(Peer::fighting));
    let stages = pair.peers.each_ref().map(|peer| match peer.game.screen() {
        Screen::Fight(state) => state.parameters.selected_stage,
        _ => unreachable!("fighting"),
    });
    assert_eq!(stages[FIRST], stages[SECOND]);
    pair.fight_to_the_end();
}

#[test]
fn another_game_s_data_is_refused_the_room() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    if engine_version().is_none() {
        return;
    }
    let peers = [
        Peer::new(1, config_with(&content, ONE_HIT_LIFE), None),
        Peer::new(2, config_with(&content, OTHER_LIFE), None),
    ];
    let mut pair = Pair::new(content, peers);
    pair.open_online(FIRST);
    pair.open_online(SECOND);
    pair.meet_in_a_room();
    pair.run_until("the refusal", |peers| peers[SECOND].page() == Some(OnlinePage::Message));
    assert_eq!(
        pair.peers[SECOND].message_lines(),
        ["The other player's game data differs from yours."]
    );
    // The room's maker is never told of a refused join: it waits on, and can leave.
    assert!(matches!(pair.peers[FIRST].page(), Some(OnlinePage::RoomCreated(_))));
    pair.tap_escape(FIRST);
    assert_eq!(pair.peers[FIRST].page(), Some(OnlinePage::Menu));
}

#[test]
fn what_was_loaded_is_compared_before_tick_zero() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    if engine_version().is_none() {
        return;
    }
    // The second game ships the first's manifest, though its rules differ: the two are matched,
    // and what each loaded tells them apart.
    let config = config_with(&content, ONE_HIT_LIFE);
    let manifest = worked_out_manifest(&content, &config);
    let peers = [
        Peer::new(1, config, None),
        Peer::new(2, config_with(&content, OTHER_LIFE), Some(manifest)),
    ];
    let mut pair = Pair::new(content, peers);
    pair.open_online(FIRST);
    pair.open_online(SECOND);
    pair.meet_in_a_room();
    pair.pick(true);
    pair.run_until("both messages", |peers| {
        peers.iter().all(|peer| peer.page() == Some(OnlinePage::Message))
    });
    for peer in &pair.peers {
        assert_eq!(
            peer.message_lines(),
            ["The two games didn't load the same match:", "the rules differ."]
        );
        assert!(peer.game.state().online.is_none());
    }
}

#[test]
fn a_peer_gone_silent_mid_fight_is_lost() {
    let Some(mut pair) = one_hit_pair() else { return };
    pair.open_online(FIRST);
    pair.open_online(SECOND);
    pair.meet_in_a_room();
    pair.pick(true);
    pair.run_until("the fights", |peers| peers.iter().all(Peer::fighting));
    pair.peers[SECOND].running = false;
    for _ in 0..SILENCE_FRAMES {
        if pair.peers[FIRST].page() == Some(OnlinePage::Message) {
            break;
        }
        pair.idle(1);
    }
    assert_eq!(
        pair.peers[FIRST].message_lines(),
        ["The connection to the other player was lost."]
    );
    pair.tap(FIRST, PlayerButton::A);
    assert_eq!(pair.peers[FIRST].page(), Some(OnlinePage::Menu));
}

#[test]
fn the_versus_screens_end_together_whoever_presses_a_button() {
    let Some(mut pair) = one_hit_pair() else { return };
    pair.open_online(FIRST);
    pair.open_online(SECOND);
    pair.meet_in_a_room();
    pair.pick(true);
    pair.run_until("the versus screens", |peers| {
        peers.iter().all(|peer| matches!(peer.game.screen(), Screen::Versus(_)))
    });
    // Seat 1's button doesn't end its screen: seat 0's screen ends both.
    for _ in 0..SKIP_PRESSES {
        pair.tap(SECOND, PlayerButton::A);
    }
    for peer in &pair.peers {
        assert!(
            matches!(peer.game.screen(), Screen::Versus(versus) if !versus.fade.is_fading_out()),
            "{}",
            describe(peer)
        );
    }
    pair.tap(FIRST, PlayerButton::A);
    let mut entered = [None; 2];
    for _ in 0..LONGEST_WAIT_FRAMES {
        for (peer, frame) in pair.peers.iter().zip(&mut entered) {
            if frame.is_none() && matches!(peer.game.screen(), Screen::Fight(_)) {
                *frame = Some(pair.frames);
            }
        }
        if entered.iter().all(Option::is_some) {
            break;
        }
        pair.idle(1);
    }
    let [Some(first), Some(second)] = entered else {
        panic!("the fights never started: {entered:?}");
    };
    assert!(first.abs_diff(second) <= FIGHTS_APART_FRAMES, "{first} and {second}");
    // Nobody is taken for lost while the other's screen showed.
    pair.idle(SILENCE_FRAMES);
    for peer in &pair.peers {
        assert!(matches!(peer.game.screen(), Screen::Fight(_)), "{}", describe(peer));
    }
}

#[test]
fn the_same_character_picked_second_on_the_first_seat_keeps_its_palette() {
    let Some(mut pair) = one_hit_pair() else { return };
    pair.open_online(FIRST);
    pair.open_online(SECOND);
    pair.meet_in_a_room();
    pair.run_until("the select screens", |peers| {
        peers.iter().all(|peer| matches!(peer.game.screen(), Screen::Select(_)))
    });
    pair.idle(SETTLE_FRAMES);
    // The second moves onto the first's cell, then picks first, with the same button.
    let cursor = |peer: &Peer, side: usize| match peer.game.screen() {
        Screen::Select(select) => select.players[side].cursor.current_cell,
        other => panic!("not selecting: {other:?}"),
    };
    let target = cursor(&pair.peers[FIRST], FIRST);
    for _ in 0..LONGEST_CURSOR_WALK {
        let at = cursor(&pair.peers[SECOND], SECOND);
        let button = if at.row > target.row {
            PlayerButton::Up
        } else if at.row < target.row {
            PlayerButton::Down
        } else if at.column > target.column {
            PlayerButton::Left
        } else if at.column < target.column {
            PlayerButton::Right
        } else {
            break;
        };
        pair.tap(SECOND, button);
    }
    assert_eq!(cursor(&pair.peers[SECOND], SECOND), target);
    pair.tap(SECOND, PlayerButton::A);
    pair.idle(SETTLE_FRAMES);
    pair.tap(FIRST, PlayerButton::A);
    let asked = match pair.peers[FIRST].game.screen() {
        Screen::Select(select) => select.players[FIRST].last_pick().expect("picked").asked_palette,
        other => panic!("not selecting: {other:?}"),
    };
    pair.idle(SETTLE_FRAMES);
    pair.tap(FIRST, PlayerButton::A);
    pair.run_until("the fights", |peers| peers.iter().all(Peer::fighting));
    let palettes = pair.peers.each_ref().map(|peer| match peer.game.screen() {
        Screen::Fight(state) => [0, 1].map(|side| state.parameters.leader(side).character),
        _ => unreachable!("fighting"),
    });
    assert_eq!(palettes[FIRST], palettes[SECOND], "both fight the same match");
    let [first, second] = palettes[FIRST];
    assert_eq!(first.reference, second.reference, "the same character");
    // The first seat keeps the palette its button asked for, though the second took it first
    // on its screen; the second moves on.
    assert_eq!(first.palette, asked);
    assert_ne!(second.palette, asked);
}

/// The stage zoom-out each peer's fight runs with, the first peer with `first_config` making the
/// room and the second with `second_config` joining it, once both fight and a moment after:
/// neither is told the two went out of step.
fn zoom_outs_fought_with(content: PathBuf, first_config: String, second_config: String) -> [f32; 2] {
    let peers = [Peer::new(1, first_config, None), Peer::new(2, second_config, None)];
    let mut pair = Pair::new(content, peers);
    pair.open_online(FIRST);
    pair.open_online(SECOND);
    pair.meet_in_a_room();
    pair.pick(true);
    pair.run_until("the fights", |peers| peers.iter().all(Peer::fighting));
    pair.idle(SETTLE_FRAMES);
    for peer in &pair.peers {
        assert!(peer.fighting(), "{}", describe(peer));
    }
    pair.peers
        .each_ref()
        .map(|peer| peer.game.fight().expect("fighting").stage.camera.zoom_out)
}

#[test]
fn both_peers_fight_with_the_stage_zoom_out_the_room_s_maker_forces() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    if engine_version().is_none() {
        return;
    }
    // Follows Ikemen-GO, which takes `ForceStageZoomout` from the host for both peers: what the
    // other's `mugen.cfg` says of it changes nothing, and the two games still meet, as it isn't
    // part of the game data they are matched on. The stock stages zoom neither way, so the key
    // reaches them.
    let plain = config_with(&content, ONE_HIT_LIFE);
    let forcing = forcing_stage_zoom_out(plain.clone());
    assert_eq!(
        zoom_outs_fought_with(content.clone(), forcing.clone(), plain.clone()),
        [FORCED_ZOOM_OUT; 2],
        "the maker forces it"
    );
    assert_eq!(
        zoom_outs_fought_with(content, plain, forcing),
        [UNZOOMED; 2],
        "the one who joins doesn't"
    );
}

#[test]
fn a_cursor_this_grid_cannot_show_is_left_where_it_was() {
    let Some(mut pair) = one_hit_pair() else { return };
    pair.open_online(FIRST);
    pair.open_online(SECOND);
    pair.meet_in_a_room();
    pair.run_until("the select screens", |peers| {
        peers.iter().all(|peer| matches!(peer.game.screen(), Screen::Select(_)))
    });
    pair.idle(SETTLE_FRAMES);
    let remote_cursor = |peer: &Peer, side: usize| match peer.game.screen() {
        Screen::Select(select) => select.players[side].cursor.current_cell,
        other => panic!("not selecting: {other:?}"),
    };
    let before = remote_cursor(&pair.peers[FIRST], SECOND);
    // As a larger grid, or a longer stage list, of another motif over the same roster sends.
    let beyond = [
        (SECOND, MatchMessage::Cursor { cell: BEYOND_ANY_GRID }),
        (FIRST, MatchMessage::StageCursor { index: BEYOND_ANY_GRID }),
    ];
    for (peer, message) in beyond {
        let request = TransportRequest::Message(message.encode());
        pair.peers[peer].game.online.request(request).unwrap();
    }
    pair.idle(SETTLE_FRAMES);
    assert_eq!(remote_cursor(&pair.peers[FIRST], SECOND), before);
    for peer in &pair.peers {
        assert!(matches!(peer.game.screen(), Screen::Select(_)), "{}", describe(peer));
    }
    pair.tap(FIRST, PlayerButton::A);
    pair.tap(SECOND, PlayerButton::A);
    pair.idle(SETTLE_FRAMES);
    pair.tap(FIRST, PlayerButton::A);
    pair.run_until("the fights", |peers| peers.iter().all(Peer::fighting));
}
