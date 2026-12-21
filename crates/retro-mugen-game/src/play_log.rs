//! [`PlayLog`]: a record of each match that is played, for whoever studies afterwards how the
//! computer played it and how it was played against.
//!
//! The computer is tuned on matches against scripts. What tells whether it is good to play
//! against is matches against people, and those happen where nobody measures. So the game
//! writes down each match as it goes, and hands the text to its host, which keeps it where a
//! person can find it and send it on.
//!
//! A log is lines of JSON, one object a line, each with its kind in `"t"`:
//!
//! - `match`: once, first. The format, the build and the computer's policy version, the host's
//!   kind, the mode, how each side's team fights (`team_modes`: `Single`, `Simul` or `Turns`)
//!   and how many characters it chose (`team_members`), the first side first, the stage and
//!   the rules. A team in turns has members that no `player` line tells of until they come
//!   in; a log written before the two fields were added has neither.
//! - `player`: a root player: who plays it, at what level, and its character by name and by
//!   the digest of its move catalog. Once for each as the match starts, and again whenever
//!   one changes: the next member of a team in turns, survival's next opponent, training's
//!   dummy given to the computer, to its script (`"played_by":"script"`) or to a person, or
//!   its level changed. What follows of a slot is of its last `player` line.
//! - `round`: a round's fighting starts.
//! - `in`: what a person holds changed. `p` is the person, `held` the buttons as letters
//!   (`U D L R a b c x y z s`).
//! - `st`: a root player changed state: its state number, where it is, whether it attacks or
//!   is being hit, standing, crouching or in the air, and whether it has control.
//! - `life`: a root player's life changed, with its power.
//! - `ai`: a computer player decided: the situation, what it set about, what it expected of
//!   it, whether its level picked a runner-up or its hands slipped, and how many attacks
//!   were no candidates for having been started too often lately (`rested`, with
//!   `ranged_rested` when everything fired was among them), and whether its level kept it
//!   from setting about an attack just then (`hesitated`) or from defending (`off_guard`).
//!   `helpless` says it decided while its player could do nothing: being hit, lying down or
//!   thrown. A log written before that field was added has none, and whoever reads one takes
//!   a decision without it as one nothing is known of, not as one made free. While its
//!   player can do nothing a computer player decides only what to do when control comes
//!   back: `for_getting_up` says a decision is that choice, set about as its player got up
//!   (then it is `helpless` too) or was free again. `against` is the slot of the enemy it
//!   was made against: the one its player faced, or for a move pressed as a cancel of another the one
//!   that move was chosen against. A log written before that field was added has none.
//! - `recover`: a computer player pressed its character's way out of a fall for the first
//!   time in that fall (`"what":"tried"`), or its player was seen out of a fall in the state
//!   of recovering near the ground (`"ground"`) or in the air (`"air"`). A fall of a
//!   character whose files spell out no way out of one writes nothing.
//! - `out`: an action of a computer player's is over: what was expected and what it came to,
//!   with the slot of the enemy it was chosen against (`against`), whose loss is what it
//!   `dealt` whichever enemy its player faced meanwhile.
//! - `round_end`: who won the round and how, with everyone's life and the time left; then,
//!   for each computer player, a `habits` line for each enemy it watches, with what it has
//!   learned of that enemy and the enemy's slot (`of`), and a `counts` line with what it did
//!   and what its falls have cost it. A computer player lying knocked out while its partner
//!   fights on decides nothing, and writes no `ai` line until the next round.
//! - `watched`: once the match is won, before `match_end`, a line for each enemy each computer
//!   player watches (`of`, its slot): what it saw that enemy's moves do and what it saw it
//!   commit to, which is what it reads that enemy's moves by. `sightings` counts every move
//!   it followed, `evictions` the variants it let go for room and `unkept` the outcomes it
//!   had no room for. Each row of `moves` is a variant of a move, as numbers in this order:
//!   `source` (0 its body, 1 a projectile, 2 a helper), `state` (-1: the move it came out of
//!   wasn't seen), `action`, `then_action` (-1: none), `in_the_air`, `supporting`,
//!   `more_variants_seen`, then each kind of evidence followed by how many sightings showed
//!   it: `startup`, `reach` (`forward`, `top`, `bottom`), `active`, `length`, `damage_on_hit`,
//!   `damage_guarded`, `speed` (`forward`, `down`), and last `met`, the ways it was seen to
//!   meet the computer's player as bits. Ticks, game units, thousandths of a life bar and
//!   sixteenths of a unit a tick. Each row of `committed`, the newest first, is `source`,
//!   `state`, `action`, `kind` (a commitment's place, as `habits` counts them), `in_the_air`
//!   and `power`; `committed_ever` counts all it noted. `strikes` is the hits read on its
//!   own player: put down to one thing, to nothing seen, to more than one thing. A match left
//!   before it was won has none.
//! - `match_end`, or `match_left` when the match was left before it ended.
//!
//! `tick` is the fight's own count of ticks. Nothing in a log names the device it was played
//! on. A log is not enough to play the match again: it is a record for reading.
//!
//! # Formats
//!
//! The `match` line's `format` says which of these a log is, and it alone says how to read
//! one: the policy version beside it says which computer played, never what a line holds.
//!
//! - **1**: a fight as one player against one opponent. The `match` line has no `team_modes`
//!   and no `team_members`. An `ai` line and an `out` line name no enemy: there is one, the
//!   other side's player. A round's end has one `habits` line for each computer player, with
//!   no `of`. An `ai` line has no `helpless`, no `for_getting_up` and no `follow_ups`, there
//!   are no `recover` lines, and a `counts` line ends with `decisions_all_rested`: nothing
//!   of decisions made free or helpless, of falls, of what its cancels took or of how soon a
//!   choice followed what happened to its own player. Logs were written under this number
//!   while those were being added one by one, so in a log of format 1 any of them may be
//!   there all the same: whoever reads one asks field by field, and takes what is missing
//!   as not known.
//! - **2**: everything listed above but `watched` lines. A fight is told enemy by enemy: `against` on `ai` and
//!   `out`, a `habits` line for each enemy with `of`, `team_modes` and `team_members` on
//!   `match`. An `against` or an `of` is left out only where the enemy has no slot to name
//!   any more, as a member of a team in turns that has left the fight.
//! - **3**: everything listed above, `watched` lines among it. What a computer player
//!   pressed while still in the move before is called a link here, as in every format before
//!   it: an `ai` line's `preparation` says `Link`, and a `counts` line has `links_tried`,
//!   `links_entered`, `links_dealt`, `links_confirmed`, `links_precommitted` and
//!   `soonest_link_after_contact`.
//! - **4**: everything of 3, with that press called a cancel: `preparation` says `Cancel`,
//!   and the `counts` line has `cancels_tried`, `cancels_entered`, `cancels_dealt`,
//!   `cancels_confirmed`, `cancels_precommitted` and `soonest_cancel_after_contact`.
//!
//! Recording watches the game from outside, after each tick, and is no part of its state: a
//! game played with or without it goes the same way, and a state gone back in is not
//! recorded twice here, since nothing goes back in a match a person plays alone. It compares a
//! few numbers each tick and writes a line when one changed, into a text that was given its
//! room when the match started: a tick allocates nothing.

mod log_line;

use mugen_ai::{
    Action, ApproachChange, Commitment, CommitmentsSeen, ComputerSeat, ComputerSeats, Evidence, MoveKey, MoveSource,
    StrikesRead, TacticalContext, WatchedMove, WatchedMoves, POLICY_VERSION,
};
use mugen_fight::{
    Controller, DummyControl, FightState, MatchOutcome, Player, RoundPhase, RoundResult, MOST_ROOT_PLAYERS,
};
use mugen_input::{ButtonSet, FrameInput, PlayerButton};

use crate::loading::FightResources;
use crate::{CombatScreenState, GameEvent, GameState, Screen};
use log_line::LogLine;

/// The version of what a log holds: whoever reads logs tells by it how to. It goes up when
/// a line gains or loses something a reader has to know of, and the module's *Formats* says
/// what each number holds. 2 is the first that tells a fight enemy by enemy, 3 the first with
/// what was watched of each enemy's moves, 4 the first that calls a press made in the move before a
/// cancel.
const FORMAT_VERSION: u32 = 4;
/// The room a match's log is given, in bytes: all a log can have, as a host's storage takes
/// a megabyte for one value at most, and the host adds a line of its own.
///
/// One against one, a match of two quick rounds writes a fifth of this, and one of three
/// rounds that each go to the end of the clock two thirds.
///
/// Two against two write more: four players' states, and with two computer players twice the
/// decisions. Measured on the stock characters, two people's buttons held by stand-ins that
/// press as the hardest computer does, against the computer's two at once:
///
/// - At stock life and level 8, a match of three rounds, each won by knockout in under half
///   a minute, wrote 411,430 bytes: under half the room.
/// - A round that goes to the end of the clock wrote 647,000 bytes at level 8, 479,000 at
///   level 4 and 344,000 at level 1. So a match of such rounds outgrows the room in its second
///   round at levels 4 and 8, and in its third at level 1, and with three times the stock
///   life a match of three rounds at level 8 does at its end (944,347 bytes).
///
/// At level 8 that is 65 to 100 bytes a tick, so the room left for the fighting once what
/// ends rounds and the match is kept holds two against two for 9,000 ticks of play at the
/// least. A longer match says where its log stops (`cut_short`) and
/// still ends as every log does; all of it doesn't fit one value of a host's storage.
const LOG_ROOM: usize = 960 * 1024;
/// How much of that is kept for the lines that end rounds and the match: once the rest is
/// full the log says it was cut short, and still ends as every log does.
///
/// What the rounds end with is given 48 KiB. A match's end adds what each computer player
/// watched of each enemy: 1,900 bytes a line when measured on the stock characters, and never
/// more than [`LONGEST_WATCHED_LINE`], so 32 KiB more holds the eight lines of four computer
/// players with two enemies each, however full their tables are.
const ROOM_KEPT_FOR_ENDINGS: usize = 48 * 1024 + MOST_WATCHED_LINES * LONGEST_WATCHED_LINE;
/// The most `watched` lines a match ends with: four computer players, two enemies each.
const MOST_WATCHED_LINES: usize = 8;
/// More than the longest line written while a round is fought.
const LONGEST_LINE: usize = 1024;
/// More than what a round's end writes: its result, and for each computer player what it has
/// learned of each of its enemies and what it has done. A line of what was learned of one
/// enemy was 567 bytes at the longest when measured and a line of what a player did 828, so
/// four computer players with two enemies each, the most a fight has, write 8,000 bytes with
/// the result: the room is half as much again, for numbers that grow longer.
const LONGEST_ENDING: usize = 12 * 1024;
/// More than the longest `watched` line can be: every variant a table holds and every
/// commitment its ring does, each number as long as it can be written, came to 3,797 bytes.
const LONGEST_WATCHED_LINE: usize = 4 * 1024;
/// What a `watched` line writes for a state that wasn't seen: a number no state is entered
/// as, since the state numbered so runs on every tick of a character.
const NO_STATE_WRITTEN: i32 = -1;
/// The room a name from someone's files is given in a line: a character's name, its author,
/// a stage. Names are a few dozen bytes; what is longer is cut.
const NAME_ROOM: usize = 96;
/// What a person can hold, with the letter each is written as.
const BUTTON_LETTERS: [(PlayerButton, char); PlayerButton::COUNT] = [
    (PlayerButton::Up, 'U'),
    (PlayerButton::Down, 'D'),
    (PlayerButton::Left, 'L'),
    (PlayerButton::Right, 'R'),
    (PlayerButton::A, 'a'),
    (PlayerButton::B, 'b'),
    (PlayerButton::C, 'c'),
    (PlayerButton::X, 'x'),
    (PlayerButton::Y, 'y'),
    (PlayerButton::Z, 'z'),
    (PlayerButton::Start, 's'),
];

/// Records each match that is played, one log a match, once a host has asked for it.
#[derive(Default)]
pub struct PlayLog {
    /// Whether matches are recorded. A host that keeps logs where a person can find them
    /// says so; on any other, nothing is written and no room is taken.
    recording: bool,
    /// How many matches were recorded in this run of the game.
    matches: u32,
    current: Option<MatchLog>,
    /// Ticks the versus screen has shown since the last match: what a person waited for the
    /// fight, its loading included.
    versus_ticks: u32,
}

impl PlayLog {
    /// Starts or stops recording, from the next match on.
    pub fn set_recording(&mut self, recording: bool) {
        self.recording = recording;
    }

    /// Takes in the game as a tick left it, with what was held on that tick. When a round or
    /// the match is over, the log so far goes to the host in a [`GameEvent::PlayLog`].
    pub fn watch(
        &mut self,
        state: &GameState,
        fight: Option<&FightResources>,
        input: FrameInput,
        events: &mut Vec<GameEvent>,
    ) {
        if !self.recording && self.current.is_none() {
            return;
        }
        let played = match (&state.screen, fight) {
            // A demo is nobody's match.
            (Screen::Fight(screen), Some(resources)) if screen.demo.is_none() => Some((screen, resources)),
            _ => None,
        };
        let Some((screen, resources)) = played else {
            if matches!(state.screen, Screen::Versus(_)) {
                self.versus_ticks = self.versus_ticks.saturating_add(1);
            }
            if let Some(mut log) = self.current.take() {
                log.close();
                events.push(log.into_event(true));
            }
            return;
        };
        if self.current.is_none() {
            self.matches += 1;
            let waited = std::mem::take(&mut self.versus_ticks);
            self.current = Some(MatchLog::begin(self.matches, state, screen, resources, waited));
        }
        let log = self.current.as_mut().expect("just begun");
        if log.observe(screen, resources, input) {
            events.push(log.event_so_far());
        }
    }
}

/// What was last seen of a root player.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct RootSeen {
    state: i32,
    life: i32,
}

/// Who plays a root player on a tick.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PlayedBy {
    /// A person, with the buttons of `input`.
    Person { input: usize },
    /// The engine's computer player, at `level`.
    Computer { level: i32 },
    /// Training's dummy on its own short script.
    Script,
}

impl PlayedBy {
    /// Who plays the root player in `slot` now. Training's dummy is played as its menu says,
    /// whatever the fight started it as.
    fn of(fight: &FightState, slot: usize, player: &Player) -> Self {
        let from_the_start = match player.controller {
            Controller::Person { input } => PlayedBy::Person { input },
            Controller::Computer { level } => PlayedBy::Computer { level },
        };
        match fight.training.filter(|training| training.dummy_slot == slot) {
            Some(training) => match training.dummy.control {
                DummyControl::Computer => PlayedBy::Computer {
                    level: training.dummy.ai_level,
                },
                DummyControl::Cooperative => PlayedBy::Script,
                DummyControl::Manual => from_the_start,
            },
            None => from_the_start,
        }
    }
}

/// Who a root player was when its `player` line was last written.
#[derive(Clone, Copy, PartialEq, Eq)]
struct RootIdentity {
    character: usize,
    played_by: PlayedBy,
    in_use: bool,
}

impl RootIdentity {
    fn of(fight: &FightState, slot: usize, player: &Player) -> Self {
        Self {
            character: player.character,
            played_by: PlayedBy::of(fight, slot, player),
            in_use: player.in_use,
        }
    }
}

/// How many decisions and outcomes of a computer player were written, and how many of its
/// tries at recovering from a fall and of its recoveries.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct ComputerSeen {
    decisions: u32,
    approach_changes: u32,
    outcomes: u32,
    recoveries_tried: u32,
    ground_recoveries: u32,
    air_recoveries: u32,
}

/// The log of the match being played.
struct MatchLog {
    number: u32,
    text: String,
    /// The room ran out, and the lines of the fighting stopped being written.
    cut_short: bool,
    /// The fight's tick last taken in: a tick the fight didn't run, paused or over, isn't
    /// taken in again.
    tick: u32,
    held: [ButtonSet; 2],
    roots: [RootSeen; MOST_ROOT_PLAYERS],
    identities: [Option<RootIdentity>; MOST_ROOT_PLAYERS],
    computers: [ComputerSeen; MOST_ROOT_PLAYERS],
    phase: RoundPhase,
    /// The round whose end was written last, 0 for none.
    round_ended: i32,
    match_ended: bool,
}

impl MatchLog {
    /// Starts the log of the match `screen` shows, with its first line.
    fn begin(
        number: u32,
        state: &GameState,
        screen: &CombatScreenState,
        resources: &FightResources,
        versus_ticks: u32,
    ) -> Self {
        let fight = &screen.fight;
        let mut text = String::with_capacity(LOG_ROOM);
        let rules = &fight.rules;
        LogLine::begin(&mut text, "match")
            .number("format", FORMAT_VERSION)
            .number("number", number)
            .text("build", env!("CARGO_PKG_VERSION"))
            .number("policy", POLICY_VERSION)
            .text("host", std::env::consts::OS)
            .text("processor", std::env::consts::ARCH)
            .name("mode", state.mode)
            .names("team_modes", screen.parameters.teams.map(|team| team.mode))
            .numbers("team_members", screen.parameters.teams.map(|team| team.members().len()))
            .text_within("stage", &resources.stage.name, NAME_ROOM)
            .number("match_number", resources.match_number)
            .number("difficulty", state.settings.difficulty)
            .number("life_percent", rules.life_percent)
            .number("ticks_per_second", rules.ticks_per_second)
            .number("round_ticks", fight.round_time)
            .numbers("wins_needed", fight.score.wins_needed)
            .flag("training", rules.training.is_some())
            .number("versus_ticks", versus_ticks)
            .end();
        let mut identities = [None; MOST_ROOT_PLAYERS];
        for (slot, player) in fight.players.roots().iter().enumerate() {
            Self::write_player(&mut text, fight.tick, slot, player, fight, &screen.computers, resources);
            identities[slot] = Some(RootIdentity::of(fight, slot, player));
        }
        let mut log = Self {
            number,
            text,
            cut_short: false,
            tick: fight.tick,
            held: [ButtonSet::EMPTY; 2],
            roots: [RootSeen::default(); MOST_ROOT_PLAYERS],
            identities,
            computers: [ComputerSeen::default(); MOST_ROOT_PLAYERS],
            phase: fight.round.phase(),
            round_ended: 0,
            match_ended: false,
        };
        for (seen, player) in log.roots.iter_mut().zip(fight.players.roots()) {
            *seen = RootSeen {
                state: player.state_number(),
                life: player.life(),
            };
        }
        log
    }

    /// Who the root player in `slot` is from `tick` on: its side, who plays it, and its
    /// character.
    fn write_player(
        text: &mut String,
        tick: u32,
        slot: usize,
        player: &Player,
        fight: &FightState,
        computers: &ComputerSeats,
        resources: &FightResources,
    ) {
        let computer = computers.player(slot);
        let line = LogLine::begin(text, "player")
            .number("tick", tick)
            .number("slot", slot)
            .number("side", player.side)
            .flag("in_use", player.in_use);
        let line = match PlayedBy::of(fight, slot, player) {
            PlayedBy::Person { input } => line.text("played_by", "person").number("person", input),
            PlayedBy::Computer { level } => line.text("played_by", "computer").number("level", level),
            PlayedBy::Script => line.text("played_by", "script"),
        };
        // Training's dummy and a person's partner have a computer player whoever holds them.
        let line = match computer {
            Some(computer) => line.name("policy", computer.policy()),
            None => line,
        };
        let line = line.number("life", player.life_maximum());
        match resources.characters.get(player.character) {
            Some(character) => line
                .text_within("name", &character.name, NAME_ROOM)
                .text_within("display_name", &character.display_name, NAME_ROOM)
                .text_within("author", &character.author, NAME_ROOM)
                // As text: a digest doesn't fit the numbers every reader of JSON has.
                .shown("moves_digest", format_args!("{:016x}", character.moves.digest()))
                .number("moves", character.moves.moves().len())
                .number("modes", character.moves.modes().len()),
            None => line,
        }
        .end();
    }

    /// Whether a line of the fighting still fits.
    fn has_room(&mut self) -> bool {
        let fits = self.text.len() + LONGEST_LINE <= LOG_ROOM - ROOM_KEPT_FOR_ENDINGS;
        if !fits && !self.cut_short {
            self.cut_short = true;
            LogLine::begin(&mut self.text, "cut_short")
                .number("tick", self.tick)
                .end();
        }
        fits
    }

    /// Whether what ends a round or the match still fits. The room kept for them is many
    /// times what a match's endings take.
    fn has_room_for_an_ending(&self) -> bool {
        self.text.len() + LONGEST_ENDING <= LOG_ROOM
    }

    /// Takes in the fight as its last tick left it. Says whether a round or the match just
    /// ended: the log so far is then worth handing over.
    fn observe(&mut self, screen: &CombatScreenState, resources: &FightResources, input: FrameInput) -> bool {
        let fight = &screen.fight;
        let computers = &screen.computers;
        // Paused, or over with something playing on its stage: nothing new.
        if fight.tick == self.tick {
            return false;
        }
        self.tick = fight.tick;
        let tick = fight.tick;
        if fight.round.phase() != self.phase {
            self.phase = fight.round.phase();
            if self.phase == RoundPhase::Fight && self.has_room() {
                LogLine::begin(&mut self.text, "round")
                    .number("tick", tick)
                    .number("number", fight.score.round_number)
                    .end();
            }
        }
        for (person, held) in input.held.into_iter().enumerate() {
            if held != self.held[person] && self.has_room() {
                self.held[person] = held;
                Self::write_held(&mut self.text, tick, person, held);
            }
        }
        for (slot, player) in fight.players.roots().iter().enumerate() {
            // Someone else in the slot is told of before anything of theirs.
            let identity = Some(RootIdentity::of(fight, slot, player));
            if identity != self.identities[slot] {
                self.identities[slot] = identity;
                if self.has_room() {
                    Self::write_player(&mut self.text, tick, slot, player, fight, computers, resources);
                }
            }
            self.observe_root(tick, slot, player);
        }
        for seat in computers.seats() {
            self.observe_computer(tick, seat, fight, resources);
        }
        self.observe_endings(fight, computers)
    }

    fn write_held(text: &mut String, tick: u32, person: usize, held: ButtonSet) {
        let line = LogLine::begin(text, "in").number("tick", tick).number("p", person);
        // The letters go in as one text, which no letter of them needs written another way.
        let mut letters = [0u8; PlayerButton::COUNT];
        let mut count = 0;
        for (button, letter) in BUTTON_LETTERS {
            if held.contains(button) {
                letters[count] = letter as u8;
                count += 1;
            }
        }
        let letters = std::str::from_utf8(&letters[..count]).unwrap_or_default();
        line.text("held", letters).end();
    }

    fn observe_root(&mut self, tick: u32, slot: usize, player: &Player) {
        let now = RootSeen {
            state: player.state_number(),
            life: player.life(),
        };
        let before = self.roots[slot];
        if now == before {
            return;
        }
        self.roots[slot] = now;
        if now.state != before.state && self.has_room() {
            LogLine::begin(&mut self.text, "st")
                .number("tick", tick)
                .number("slot", slot)
                .number("state", now.state)
                .number("x", player.position.x as i32)
                .number("y", player.position.y as i32)
                .name("doing", player.move_type())
                .name("posture", player.state_type())
                .flag("control", player.has_control())
                .end();
        }
        if now.life != before.life && self.has_room() {
            LogLine::begin(&mut self.text, "life")
                .number("tick", tick)
                .number("slot", slot)
                .number("life", now.life)
                .number("power", player.power())
                .end();
        }
    }

    fn observe_computer(&mut self, tick: u32, seat: &ComputerSeat, fight: &FightState, resources: &FightResources) {
        let slot = seat.slot as usize;
        let counters = seat.player.counters;
        let notes = seat.player.notes();
        let seen = self.computers[slot];
        // An outcome is of the action before the one a decision of the same tick starts. A
        // count that went back is a player that started afresh, which decided nothing yet.
        if counters.outcomes != seen.outcomes {
            self.computers[slot].outcomes = counters.outcomes;
            if counters.outcomes > seen.outcomes && self.has_room() {
                let outcome = notes.outcome;
                LogLine::begin(&mut self.text, "out")
                    .number("tick", tick)
                    .number("slot", slot)
                    .number("situation", outcome.context.index())
                    .number("kind", outcome.kind)
                    .number("expected", outcome.expected)
                    .number("came_to", outcome.came_to)
                    .number("dealt", outcome.dealt)
                    .number("taken", outcome.taken)
                    // The slot of the enemy the action was chosen against.
                    .number_if_any("against", seat.enemy_slot(outcome.against))
                    .end();
            }
        }
        if counters.decisions != seen.decisions {
            self.computers[slot].decisions = counters.decisions;
            if counters.decisions > seen.decisions && self.has_room() {
                let decision = notes.decision;
                let plan = decision.plan;
                let line = LogLine::begin(&mut self.text, "ai")
                    .number("tick", tick)
                    .number("slot", slot)
                    .number("situation", decision.context.index())
                    .text("action", action_name(plan.action));
                let line = match plan.action {
                    Action::Move(index) => {
                        let character = resources.characters.get(fight.players[slot].character);
                        let state = character
                            .and_then(|character| character.moves.moves().get(index as usize))
                            .map(|profile| profile.state);
                        line.number("move", index).number_if_any("state", state)
                    }
                    _ => line,
                };
                line.name("preparation", plan.preparation)
                    // How many moves it means to follow this one with, said with the plan.
                    .number("follow_ups", plan.string.len())
                    .number("kind", decision.kind)
                    .number("expected", plan.expected)
                    .number("from_experience", plan.from_experience)
                    .flag("runner_up", decision.runner_up)
                    .flag("changed_by_learning", decision.differs_from_unlearned)
                    .flag("slipped", decision.slipped)
                    .number("weighed", decision.candidates_weighed)
                    .number("rested", decision.rested.attacks)
                    .flag("ranged_rested", decision.rested.ranged)
                    .flag("all_rested", decision.rested.everything)
                    .flag("hesitated", decision.hesitated)
                    .flag("off_guard", decision.off_guard)
                    .flag("helpless", decision.helpless)
                    .flag("for_getting_up", decision.for_getting_up)
                    // The slot of the enemy the decision was made against.
                    .number_if_any("against", seat.enemy_slot(decision.against))
                    .end();
            }
        }
        // A fall is tried once and recovered from once at most, so each count goes up by
        // one, and one line says which.
        let recoveries = [
            ("tried", counters.recoveries_tried, seen.recoveries_tried),
            ("ground", counters.ground_recoveries, seen.ground_recoveries),
            ("air", counters.air_recoveries, seen.air_recoveries),
        ];
        for (what, counted, written) in recoveries {
            if counted > written && self.has_room() {
                LogLine::begin(&mut self.text, "recover")
                    .number("tick", tick)
                    .number("slot", slot)
                    .text("what", what)
                    .end();
            }
        }
        // Coming in on an enemy that keeps firing: one line when it is taken up and one when
        // it is given up, with why.
        let approach = seat.player.approach_plan();
        if approach.changes > seen.approach_changes && self.has_room() {
            LogLine::begin(&mut self.text, "approach")
                .number("tick", tick)
                .number("slot", slot)
                .flag("held", approach.is_held())
                .text("why", approach_change_name(approach.last_change))
                .end();
        }
        let seen = &mut self.computers[slot];
        seen.approach_changes = approach.changes;
        seen.recoveries_tried = counters.recoveries_tried;
        seen.ground_recoveries = counters.ground_recoveries;
        seen.air_recoveries = counters.air_recoveries;
    }

    /// Writes the end of a round once its result stands, and of the match once it is over.
    /// Says whether it wrote either.
    fn observe_endings(&mut self, fight: &FightState, computers: &ComputerSeats) -> bool {
        let mut ended = false;
        let round = fight.score.round_number;
        // Once the round is counted, nothing changes its result any more.
        let counted = fight.round.wins().is_some();
        if counted && self.round_ended != round && self.has_room_for_an_ending() {
            self.round_ended = round;
            self.write_round_end(fight, computers);
            ended = true;
        }
        // The match is over once a round counted gives a side the wins it needs. The score itself
        // only names its winner on the tick the fight is left, which is a tick this never sees.
        let outcome = fight.score.outcome();
        if let Some(outcome) = outcome.filter(|_| !self.match_ended && self.has_room_for_an_ending()) {
            let winner = match outcome {
                MatchOutcome::Won(side) => Some(side),
                MatchOutcome::Drawn => None,
            };
            self.match_ended = true;
            for seat in computers.seats() {
                self.write_what_a_computer_watched(fight.tick, seat);
            }
            LogLine::begin(&mut self.text, "match_end")
                .number("tick", fight.tick)
                .number_if_any("winner", winner)
                .numbers("wins", fight.score.wins)
                .number("draws", fight.score.draws)
                .flag("cut_short", self.cut_short)
                .end();
            ended = true;
        }
        ended
    }

    fn write_round_end(&mut self, fight: &FightState, computers: &ComputerSeats) {
        let result = fight.round.result();
        let line = LogLine::begin(&mut self.text, "round_end")
            .number("tick", fight.tick)
            .number("number", fight.score.round_number)
            .number_if_any("winner", result.and_then(RoundResult::winner));
        let line = match result {
            Some(result) => line.text("end", name_of_end(result)),
            None => line,
        };
        line.number("time_left", fight.round.time_left)
            .number("fought_ticks", fight.round.fought_ticks)
            .numbers("lives", fight.players.roots().iter().map(Player::life))
            .numbers("powers", fight.players.roots().iter().map(Player::power))
            .numbers("wins", fight.score.wins)
            .end();
        for seat in computers.seats() {
            Self::write_what_a_computer_learned(&mut self.text, fight.tick, seat);
        }
    }

    /// What the computer player of `seat` has learned by now of the habits of each enemy it
    /// watches, a line for each, and what it has done since the match started.
    fn write_what_a_computer_learned(text: &mut String, tick: u32, seat: &ComputerSeat) {
        let slot = seat.slot as usize;
        let player = &seat.player;
        for enemy in player.enemies_watched() {
            let Some(habits) = player.habits_of(enemy) else {
                continue;
            };
            let shares = |index: usize| player.shares_of(enemy, TacticalContext::from_index(index));
            LogLine::begin(text, "habits")
                .number("tick", tick)
                .number("slot", slot)
                .shown("of_moves_digest", format_args!("{:016x}", habits.digest()))
                // By situation, then by what was begun, in 256ths of a time, the older faded.
                .rows("seen_to_begin", habits.seen_to_begin().iter().map(|row| row.iter()))
                // What it takes that enemy to do in each situation with that, in 4096ths.
                .rows("expected", (0..TacticalContext::COUNT).filter_map(shares))
                .number("situations", TacticalContext::COUNT)
                .number("commitments", Commitment::COUNT)
                // The slot of the enemy these are the habits of.
                .number_if_any("of", seat.enemy_slot(enemy))
                .end();
        }
        let counters = player.counters;
        let costs = player.fall_costs();
        LogLine::begin(text, "counts")
            .number("tick", tick)
            .number("slot", slot)
            .number("level", player.level())
            .number("decisions", counters.decisions)
            .number("changed_by_learning", counters.decisions_changed_by_learning)
            .number("runners_up", counters.runners_up_picked)
            .number("slips", counters.slips)
            .number("moves_tried", counters.moves_tried)
            .number("moves_entered", counters.moves_entered)
            .number("cancels_tried", counters.cancels_tried)
            .number("cancels_entered", counters.cancels_entered)
            .number("outcomes", counters.outcomes)
            .number("cells_weighed", counters.cells_weighed)
            .number("cells_unmeasured", counters.cells_unmeasured)
            .number("attacks_started", counters.attacks_started)
            .number("decisions_with_a_rest", counters.decisions_with_a_rest)
            .number("decisions_ranged_rested", counters.decisions_ranged_rested)
            .number("decisions_all_rested", counters.decisions_all_rested)
            .number("decisions_free", counters.decisions_free)
            .number("decisions_helpless", counters.decisions_helpless)
            .number("opponent_changes", counters.opponent_changes)
            .number("ticks_seeing_nobody", counters.ticks_seeing_nobody)
            .number("outcomes_given_up", counters.outcomes_given_up)
            .number("wake_up_choices", counters.wake_up_choices)
            .number("falls_with_a_way_out", counters.falls_with_a_way_out)
            .number("recoveries_tried", counters.recoveries_tried)
            .number("ground_recoveries", counters.ground_recoveries)
            .number("air_recoveries", counters.air_recoveries)
            // What its cancels took, in thousandths of a life bar, and how soon a choice
            // followed something that happened to its own player, in ticks, at the soonest:
            // a cancel its move's contact, anything weighed its last interruption, a
            // recovery's first press the beginning of the spell that led to the fall.
            .number("cancels_dealt", counters.cancels_dealt)
            // Of the cancels tried: those chosen once a contact was known, those said with
            // the plan, and of the latter those that came out, were guarded, never came out.
            .number("cancels_confirmed", counters.cancels_confirmed)
            .number("cancels_precommitted", counters.cancels_precommitted)
            .number("follow_ups_came_out", counters.follow_ups_came_out)
            .number("follow_ups_guarded", counters.follow_ups_guarded)
            .number("follow_ups_never_came_out", counters.follow_ups_never_came_out)
            .number_if_any(
                "soonest_cancel_after_contact",
                counters.soonest_cancel_after_contact.ticks(),
            )
            .number_if_any(
                "soonest_choice_after_interruption",
                counters.soonest_choice_after_interruption.ticks(),
            )
            .number_if_any(
                "soonest_recovery_after_spell",
                counters.soonest_recovery_after_spell.ticks(),
            )
            // What its falls cost it, for a player that learns: of the falls it could have
            // recovered from, those it declined to and those it tried to near the ground and
            // in the air, with what each kind cost on average, in thousandths of a life bar;
            // the tries that came to a recovery; the stretches a round's end closed; and in
            // how many falls of a hundred it presses by now, and waits for the ground.
            .number("declined_falls_costed", costs.declined_falls)
            .number("declined_cost", costs.declined_cost)
            .number("ground_tries_costed", costs.ground_tries)
            .number("ground_cost", costs.ground_cost)
            .number("ground_tries_recovered", costs.ground_recoveries)
            .number("air_tries_costed", costs.air_tries)
            .number("air_cost", costs.air_cost)
            .number("air_tries_recovered", costs.air_recoveries)
            .number("fall_stretches_ended_by_a_round", costs.ended_by_a_round)
            .number("recovery_percent", costs.tries_percent)
            .number("ground_percent", costs.ground_percent)
            .end();
    }

    /// What the computer player of `seat` watched of each enemy's moves, a line for each, for
    /// as many as there is room for: a line that doesn't fit isn't written, and the log says
    /// it was cut short.
    fn write_what_a_computer_watched(&mut self, tick: u32, seat: &ComputerSeat) {
        let player = &seat.player;
        for enemy in player.enemies_watched() {
            let (Some(watched), Some(committed)) = (player.watched_moves_of(enemy), player.commitments_of(enemy))
            else {
                continue;
            };
            if self.text.len() + LONGEST_WATCHED_LINE > LOG_ROOM {
                self.cut_short = true;
                return;
            }
            let line = Watched {
                tick,
                slot: seat.slot as usize,
                of: seat.enemy_slot(enemy),
                watched,
                committed,
                strikes: player.strikes_read(),
            };
            line.write(&mut self.text);
        }
    }

    /// The match's screen is gone: a match that wasn't over was left.
    fn close(&mut self) {
        if !self.match_ended && self.has_room_for_an_ending() {
            LogLine::begin(&mut self.text, "match_left")
                .number("tick", self.tick)
                .flag("cut_short", self.cut_short)
                .end();
        }
    }

    /// The log as it stands, for the host to keep in case the game is closed before the
    /// match is over.
    fn event_so_far(&self) -> GameEvent {
        GameEvent::PlayLog {
            number: self.number,
            text: self.text.clone(),
            finished: false,
        }
    }

    fn into_event(self, finished: bool) -> GameEvent {
        GameEvent::PlayLog {
            number: self.number,
            text: self.text,
            finished,
        }
    }
}

/// What a `watched` line tells of what one computer player watched of one enemy.
struct Watched<'a> {
    tick: u32,
    slot: usize,
    of: Option<usize>,
    watched: &'a WatchedMoves,
    committed: &'a CommitmentsSeen,
    strikes: StrikesRead,
}

impl Watched<'_> {
    fn write(&self, text: &mut String) {
        let state = |state: i32| {
            if state == MoveKey::NO_STATE {
                NO_STATE_WRITTEN
            } else {
                state
            }
        };
        let source = |source: MoveSource| source as i32;
        let moves = self.watched.kept().iter().map(|watched| {
            let WatchedMove {
                key,
                then_action,
                startup,
                reach,
                active,
                length,
                damage_on_hit,
                damage_guarded,
                speed,
                met,
                supporting,
                in_the_air,
                more_variants_seen,
                ..
            } = *watched;
            let evidence = |evidence: Evidence| [evidence.value as i32, evidence.sightings as i32];
            let [startup, startup_seen] = evidence(startup);
            let [active, active_seen] = evidence(active);
            let [length, length_seen] = evidence(length);
            let [hit, hit_seen] = evidence(damage_on_hit);
            let [guarded, guarded_seen] = evidence(damage_guarded);
            [
                source(key.source),
                state(key.state),
                key.action,
                then_action,
                in_the_air as i32,
                supporting as i32,
                more_variants_seen as i32,
                startup,
                startup_seen,
                reach.forward as i32,
                reach.top as i32,
                reach.bottom as i32,
                reach.sightings as i32,
                active,
                active_seen,
                length,
                length_seen,
                hit,
                hit_seen,
                guarded,
                guarded_seen,
                speed.forward as i32,
                speed.down as i32,
                speed.sightings as i32,
                met.bits() as i32,
            ]
        });
        let committed = self.committed.newest_first().map(|committed| {
            let identity = committed.identity;
            [
                source(identity.source),
                state(identity.state),
                identity.action,
                committed.kind.index() as i32,
                committed.in_the_air as i32,
                committed.power as i32,
            ]
        });
        let strikes = self.strikes;
        LogLine::begin(text, "watched")
            .number("tick", self.tick)
            .number("slot", self.slot)
            .number("sightings", self.watched.sightings)
            .number("evictions", self.watched.evictions)
            .number("unkept", self.watched.sightings_unkept)
            .rows("moves", moves)
            .number("committed_ever", self.committed.recorded())
            .rows("committed", committed)
            .numbers(
                "strikes",
                [strikes.credited, strikes.from_nothing_seen, strikes.from_more_than_one],
            )
            .number_if_any("of", self.of)
            .end();
    }
}

/// What an action is called in a log.
/// What took coming in up or gave it up, as a log names it.
fn approach_change_name(change: ApproachChange) -> &'static str {
    match change {
        ApproachChange::None => "none",
        ApproachChange::TakenUp => "kept_firing",
        ApproachChange::Interrupted => "interrupted",
        ApproachChange::Resumed => "resumed",
        ApproachChange::Arrived => "arrived",
        ApproachChange::Hit => "hit",
        ApproachChange::KnockedDown => "knocked_down",
        ApproachChange::NoDestination => "no_destination",
        ApproachChange::FiringStopped => "firing_stopped",
        ApproachChange::TheyComeIn => "they_come_in",
        ApproachChange::AnotherEnemy => "another_enemy",
        ApproachChange::TooLong => "too_long",
    }
}

fn action_name(action: Action) -> &'static str {
    match action {
        Action::Wait => "wait",
        Action::GuardBack => "guard_back",
        Action::GuardLow => "guard_low",
        Action::WalkForward => "walk_forward",
        Action::JumpForward => "jump_forward",
        Action::JumpBack => "jump_back",
        Action::JumpUp => "jump_up",
        Action::Move(_) => "move",
    }
}

/// How a round ended, as the log names it.
fn name_of_end(result: RoundResult) -> &'static str {
    match result {
        RoundResult::KnockOut { .. } => "KnockOut",
        RoundResult::DoubleKnockOut => "DoubleKnockOut",
        RoundResult::TimeOver { .. } => "TimeOver",
    }
}

#[cfg(test)]
mod tests {
    use mugen_ai::{
        CommittedMove, Met, ReachSeen, Sighting, SpeedSeen, COMMITMENTS_KEPT, MOVES_WATCHED, NO_ACTION_SHOWN,
    };

    use super::*;

    #[test]
    fn a_watched_line_is_never_longer_than_its_room() {
        // Every variant and every commitment kept, each number as long as it can be written.
        let longest = -i32::MAX;
        let mut watched = WatchedMoves::default();
        for place in 0..MOVES_WATCHED as i32 {
            let sighting = Sighting {
                key: MoveKey::of_flying(MoveSource::Helper, longest + place, longest),
                then_action: longest,
                in_the_air: true,
                seen_at: u32::MAX,
                startup: Some(i16::MIN),
                reach: Some(ReachSeen {
                    forward: i16::MIN,
                    top: i16::MIN,
                    bottom: i16::MIN,
                }),
                active: Some(i16::MIN),
                length: Some(i16::MIN),
                length_ended_otherwise: true,
                damage_on_hit: Some(i16::MIN),
                damage_guarded: Some(i16::MIN),
                speed: Some(SpeedSeen {
                    forward: i16::MIN,
                    down: i16::MIN,
                }),
                met: Met::THROUGH_A_CROUCHING_GUARD.with(Met::HIT_IN_THE_AIR),
            };
            for _ in 0..u8::MAX {
                watched.record(&sighting);
            }
        }
        let mut committed = CommitmentsSeen::default();
        for _ in 0..COMMITMENTS_KEPT {
            committed.note(CommittedMove {
                identity: MoveKey::of_flying(MoveSource::Helper, longest, longest),
                kind: Commitment::Throw,
                in_the_air: true,
                power: u16::MAX,
            });
        }
        let line = Watched {
            tick: u32::MAX,
            slot: MOST_ROOT_PLAYERS,
            of: Some(MOST_ROOT_PLAYERS),
            watched: &watched,
            committed: &committed,
            strikes: StrikesRead {
                credited: u32::MAX,
                from_nothing_seen: u32::MAX,
                from_more_than_one: u32::MAX,
            },
        };
        let mut text = String::new();
        line.write(&mut text);
        eprintln!("the longest watched line: {} bytes", text.len());
        assert_eq!(watched.kept().len(), MOVES_WATCHED);
        assert!(text.len() <= LONGEST_WATCHED_LINE, "{} bytes", text.len());
        assert_ne!(NO_ACTION_SHOWN, longest);
    }
}
