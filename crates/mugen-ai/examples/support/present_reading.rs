//! How far a computer player's reading of the present is from the fight: for every decision it
//! makes against a loop, what it took its opponent to be doing now ([`ReadingAhead`]) beside
//! what the opponent was really doing on that tick, and which kind of wrong reading it was.
//!
//! The truth is read off the fight after the match is over: on the tick of a decision, the
//! opponent's state, how long it had been in it and how far it was; when it next had control,
//! which is when it was free; and whether it began an attack after the tick the computer's sight
//! of it was of, which the computer couldn't have seen.
//!
//! Each decision is given one kind ([`ReadingKind`]), the first that fits in the order they are
//! written in, so that a decision is counted once: an attack begun unseen comes before an
//! opening that was over, which comes before a place that was wrong.
//!
//! It reads both players' bodies and the computer's reading, as only a harness may.

use std::collections::BTreeMap;

use mugen_ai::{Commitment, ProfileSource, ReadingAhead, Threat};
use mugen_characters::MoveCatalog;
use mugen_expressions::{MoveType, StateType};
use mugen_fight::Player;

/// A reading of where the opponent is that is off by no more than this, in game units, is right:
/// the margin the reading itself allows a seen attack's reach, bodies moving a little.
pub const DISTANCE_BOUND: i32 = 10;
/// A reading of when the opponent is free that is off by no more than this many ticks is right:
/// a person's press lands within a few ticks of the one meant.
pub const TICKS_BOUND: i32 = 3;
/// The percentile of the errors given beside their median.
const HIGH_PERCENTILE: usize = 90;
const PERCENT: usize = 100;

/// What the opponent is doing, as read or as it was.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Doing {
    /// In an attack of its, before it is over hitting.
    Attacking,
    /// In the air: on a jump, or in an attack made there.
    Jumping,
    /// Unable to defend itself, on its feet: recovering from its attack, or being hit.
    Open,
    /// Lying on the floor, or getting up.
    Down,
    /// Free to begin anything.
    Free,
}

impl Doing {
    /// What `threat` says the opponent is doing now.
    pub fn read_of(threat: Threat) -> Self {
        match threat {
            Threat::Incoming {
                commitment: Commitment::Jump,
                ..
            }
            | Threat::UnderWay {
                commitment: Commitment::Jump,
                ..
            } => Self::Jumping,
            Threat::Incoming { .. } | Threat::UnderWay { .. } => Self::Attacking,
            Threat::Open { .. } => Self::Open,
            Threat::Down { .. } => Self::Down,
            Threat::None => Self::Free,
        }
    }

    /// What `body`, of a character of `catalog`, is really doing.
    fn true_of(body: &TrueBody, catalog: &MoveCatalog) -> Self {
        if body.state_type == StateType::LyingDown {
            return Self::Down;
        }
        if body.move_type == MoveType::BeingHit {
            return Self::Open;
        }
        if body.state_type == StateType::Air {
            return Self::Jumping;
        }
        if body.move_type == MoveType::Attack {
            return match catalog.attack_in_state(body.state) {
                Some(attack) if body.time >= attack.duration => Self::Free,
                Some(attack) if body.time >= attack.active_until() => Self::Open,
                _ => Self::Attacking,
            };
        }
        Self::Free
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Attacking => "attacking",
            Self::Jumping => "jumping",
            Self::Open => "open",
            Self::Down => "down",
            Self::Free => "free",
        }
    }
}

/// Which way of reading the late sight said what the opponent is doing now: the branch of the
/// situation's reading of a body (`situation.rs`, `threat_of` and `seen_attacking`) that decided.
pub fn threat_branch(reading: &ReadingAhead) -> &'static str {
    let situation = &reading.situation;
    let body = &reading.their_body;
    let shot = matches!(situation.threat, Threat::Incoming { commitment: Commitment::Ranged, ticks }
        if Some(ticks) == situation.hazard_in);
    if shot {
        return "a-shot-flying";
    }
    if !body.in_own_states {
        return "in-anothers-states";
    }
    if body.state_type == StateType::LyingDown {
        return "lying-down-fixed";
    }
    if body.move_type == MoveType::BeingHit {
        return "being-hit-fixed-opening";
    }
    let elapsed = body.state_time as i32 + situation.seen_ago;
    if body.move_type == MoveType::Attack {
        match reading.their_move {
            None => {
                return match situation.threat {
                    Threat::Incoming { .. } => "unknown-attack-active",
                    Threat::Open { .. } => "unknown-attack-recovering",
                    _ => "unknown-attack-over",
                }
            }
            Some(read) if elapsed < read.active_until => {
                return match situation.threat {
                    Threat::None => "active-landed-or-missed",
                    Threat::UnderWay { .. } => "active-starting-out-of-reach",
                    Threat::Open { .. } => "active-out-of-reach",
                    _ => "active-coming",
                }
            }
            Some(read) if !read.ends_on_landing || body.state_type != StateType::Air => {
                return if elapsed < read.duration { "recovering" } else { "over" };
            }
            Some(_) => {}
        }
    }
    if body.state_type == StateType::Air {
        return match situation.threat {
            Threat::Incoming { .. } => "jump-coming-down",
            _ if situation.they_are_aloft => "aloft-free",
            _ => "jump-landed",
        };
    }
    "free"
}

/// Where the length of the move the opponent was seen in came from, as `name` says it.
fn length_source_name(reading: &ReadingAhead) -> &'static str {
    match reading.their_move {
        None => "-",
        Some(read) => match (read.source, read.recovery_certain) {
            (ProfileSource::Catalog, _) => "catalog-certain",
            (ProfileSource::Watched, _) => "watched-uncertain",
            (ProfileSource::Bounded, _) => "bounded",
        },
    }
}

/// The loop player's body and the computer's place on one tick of the fight.
#[derive(Clone, Copy, Debug)]
pub struct TrueBody {
    pub state: i32,
    pub time: i32,
    pub move_type: MoveType,
    pub state_type: StateType,
    pub x: f64,
    pub control: bool,
    /// Where the computer's player was on that tick.
    pub computer_x: f64,
}

impl TrueBody {
    pub fn of(player: &Player, computer: &Player) -> Self {
        Self {
            state: player.state_number(),
            time: player.time(),
            move_type: player.move_type(),
            state_type: player.state_type(),
            x: player.position.x,
            control: player.has_control(),
            computer_x: computer.position.x,
        }
    }

    /// Whether it is free to begin anything: it has control, or stands or crouches doing nothing,
    /// as before a round's first tick of control, which the reading takes as free too.
    fn is_free(&self) -> bool {
        self.control
            || (self.move_type == MoveType::Idle
                && matches!(self.state_type, StateType::Standing | StateType::Crouching))
    }

    fn gap(&self) -> i32 {
        (self.x - self.computer_x).abs().round() as i32
    }

    /// Whether this tick is the first of an attack: it is in one, and in a state it wasn't in
    /// on the tick before, or one begun again.
    fn begins_an_attack(&self, before: &TrueBody) -> bool {
        self.move_type == MoveType::Attack
            && (before.move_type != MoveType::Attack || before.state != self.state || self.time < before.time)
    }
}

/// The loop player's bodies on every tick of a match, by the fight's tick.
#[derive(Default)]
pub struct Truths {
    first_tick: u32,
    bodies: Vec<TrueBody>,
}

impl Truths {
    /// A new match: what was kept is let go.
    pub fn start_match(&mut self, first_tick: u32) {
        self.first_tick = first_tick;
        self.bodies.clear();
    }

    /// Keeps `body` as the one of `tick`, the next tick after the last kept.
    pub fn push(&mut self, tick: u32, body: TrueBody) {
        debug_assert_eq!(tick, self.first_tick + self.bodies.len() as u32);
        self.bodies.push(body);
    }

    fn at(&self, tick: i64) -> Option<&TrueBody> {
        let place = tick - self.first_tick as i64;
        (place >= 0).then(|| self.bodies.get(place as usize)).flatten()
    }

    /// Ticks from `tick` until the body is next free ([`TrueBody::is_free`]): 0 when it is then. `None` when it
    /// never does again in the match.
    fn free_in(&self, tick: u32) -> Option<i32> {
        let from = (tick - self.first_tick) as usize;
        self.bodies
            .get(from..)?
            .iter()
            .position(TrueBody::is_free)
            .map(|ticks| ticks as i32)
    }

    /// Whether an attack was begun on a tick after `seen` and no later than `now`.
    fn attack_begun_between(&self, seen: i64, now: u32) -> bool {
        let first = (seen + 1).max(self.first_tick as i64 + 1);
        (first..=now as i64).any(|tick| match (self.at(tick - 1), self.at(tick)) {
            (Some(before), Some(body)) => body.begins_an_attack(before),
            _ => false,
        })
    }
}

/// The kinds of wrong reading, and the right one. A decision is of the first
/// that fits, in this order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum ReadingKind {
    /// The opponent began an attack after the sight, and no start was placed in the unseen
    /// ticks, because its walk was carried through them (`unseen.rs`, `unseen_of`).
    UnseenStartRuledOutByTheWalk,
    /// The opponent began an attack after the sight, and none was placed in the unseen ticks,
    /// because the reading took it to be held still.
    UnseenStartWhileReadHeld,
    /// The opponent began an attack after the sight, and the reading did place a start of each
    /// kind in the unseen ticks: it wasn't ruled out, only not known.
    UnseenStartAllowedFor,
    /// Read open for longer than it was, in a recovery the length watched gives, longer than the
    /// catalog's (`move_reading.rs`, the watched variant over the catalog).
    OpeningTooLongByTheWatchedLength,
    /// Read open for being hit, a fixed time from now not shortened by the delay, and it was
    /// free sooner (`situation.rs`, `threat_of`).
    BeingHitReadTooLong,
    /// Read open for being hit, a fixed time from now, and it was held longer: it fell.
    BeingHitReadTooShort,
    /// Read lying down for a fixed time from now, and it got up at another.
    DownReadWrong,
    /// Read open for longer than it was, for an attack still active that doesn't reach.
    OpeningTooLongOutOfReach,
    /// Read open for longer than it was otherwise.
    OpeningTooLongOtherwise,
    /// A walk seen was carried farther in than the opponent came: the reading had it nearer.
    WalkCarriedTooFar,
    /// Seen not walking in, it walked in unseen: the reading had it farther.
    StillWalkedInUnseen,
    /// Its place read wrong otherwise.
    PlaceOtherwise,
    /// When it is free, or what it is doing, read wrong otherwise.
    TimingOtherwise,
    /// Right: what it was doing, when it is free and where it is.
    Right,
}

impl ReadingKind {
    pub const ALL: [Self; 14] = [
        Self::UnseenStartRuledOutByTheWalk,
        Self::UnseenStartWhileReadHeld,
        Self::UnseenStartAllowedFor,
        Self::OpeningTooLongByTheWatchedLength,
        Self::BeingHitReadTooLong,
        Self::BeingHitReadTooShort,
        Self::DownReadWrong,
        Self::OpeningTooLongOutOfReach,
        Self::OpeningTooLongOtherwise,
        Self::WalkCarriedTooFar,
        Self::StillWalkedInUnseen,
        Self::PlaceOtherwise,
        Self::TimingOtherwise,
        Self::Right,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::UnseenStartRuledOutByTheWalk => "unseen-start-ruled-out-by-the-walk",
            Self::UnseenStartWhileReadHeld => "unseen-start-while-read-held",
            Self::UnseenStartAllowedFor => "unseen-start-allowed-for",
            Self::OpeningTooLongByTheWatchedLength => "opening-too-long-by-the-watched-length",
            Self::BeingHitReadTooLong => "being-hit-read-too-long",
            Self::BeingHitReadTooShort => "being-hit-read-too-short",
            Self::DownReadWrong => "down-read-wrong",
            Self::OpeningTooLongOutOfReach => "opening-too-long-out-of-reach",
            Self::OpeningTooLongOtherwise => "opening-too-long-otherwise",
            Self::WalkCarriedTooFar => "walk-carried-too-far",
            Self::StillWalkedInUnseen => "still-walked-in-unseen",
            Self::PlaceOtherwise => "place-otherwise",
            Self::TimingOtherwise => "timing-otherwise",
            Self::Right => "right",
        }
    }
}

/// What the fight really was on the tick of a decision.
#[derive(Clone, Copy, Debug)]
pub struct TruthAt {
    pub doing: Doing,
    pub state: i32,
    pub time: i32,
    pub gap: i32,
    /// Ticks until it was free again ([`TrueBody::is_free`]); `None` when it never was in the match.
    pub free_in: Option<i32>,
    /// It began an attack after the tick the sight was of.
    pub begun_unseen: bool,
    /// How far apart the two were on the tick the sight was of, both bodies taken then.
    pub gap_when_seen: Option<i32>,
    /// The body the sight showed is the one the fight had on that tick, and the computer's own
    /// body the one it has now: the study reads the right ticks.
    pub sight_matches: bool,
    pub own_body_matches: bool,
    /// The move it was seen in is the one it is in now, begun on the same tick: by how many
    /// ticks the reading put it further into it than it was.
    pub same_start_error: Option<i32>,
}

/// What `truths` say of the tick `now` a decision read `reading` on, the opponent being of
/// `catalog`.
pub fn truth_at(truths: &Truths, catalog: &MoveCatalog, now: u32, reading: &ReadingAhead) -> Option<TruthAt> {
    let body = *truths.at(now as i64)?;
    let situation = &reading.situation;
    let seen_tick = now as i64 - situation.seen_ago as i64;
    let seen = truths.at(seen_tick).copied();
    let sight_matches = seen.is_some_and(|seen| {
        seen.state == reading.their_body.state && (seen.x.round() as i32 - reading.their_body.spot.x).abs() <= 1
    });
    let own_body_matches = (body.computer_x.round() as i32 - situation.me.body.spot.x).abs() <= 1;
    let seen_entry = seen_tick - reading.their_body.state_time as i64;
    let entry_now = now as i64 - body.time as i64;
    let same_start = reading.their_body.state == body.state && seen_entry == entry_now;
    Some(TruthAt {
        doing: Doing::true_of(&body, catalog),
        state: body.state,
        time: body.time,
        gap: body.gap(),
        free_in: truths.free_in(now),
        begun_unseen: truths.attack_begun_between(seen_tick, now),
        gap_when_seen: seen.map(|seen| seen.gap()),
        sight_matches,
        own_body_matches,
        same_start_error: same_start.then(|| reading.their_body.state_time as i32 + situation.seen_ago - body.time),
    })
}

/// How many ticks later than it really was the reading took the opponent to be free: what it read
/// of when the opponent is free, as no sooner than now, less the truth. `None` where the truth
/// isn't known.
pub fn ticks_error(reading: &ReadingAhead, truth: &TruthAt) -> Option<i32> {
    truth
        .free_in
        .map(|free_in| reading.situation.their_free_in.max(0) - free_in)
}

/// How much farther than it really was the reading took the opponent to be.
pub fn distance_error(reading: &ReadingAhead, truth: &TruthAt) -> i32 {
    reading.situation.gap - truth.gap
}

/// The one kind of `reading`, given `truth`, the opponent being of `catalog`.
pub fn kind_of(reading: &ReadingAhead, truth: &TruthAt, catalog: &MoveCatalog) -> ReadingKind {
    let read = Doing::read_of(reading.situation.threat);
    let read_attacking = matches!(read, Doing::Attacking | Doing::Jumping);
    if truth.begun_unseen && !read_attacking {
        return if reading.unseen_ruled_out_by_motion && reading.unseen_ticks == 0 {
            ReadingKind::UnseenStartRuledOutByTheWalk
        } else if reading.unseen_ticks == 0 {
            ReadingKind::UnseenStartWhileReadHeld
        } else {
            ReadingKind::UnseenStartAllowedFor
        };
    }
    let ticks = ticks_error(reading, truth).unwrap_or(0);
    let truly_open = matches!(truth.doing, Doing::Open | Doing::Down);
    let branch = threat_branch(reading);
    if branch == "being-hit-fixed-opening" && ticks.abs() > TICKS_BOUND {
        return if ticks > 0 {
            ReadingKind::BeingHitReadTooLong
        } else {
            ReadingKind::BeingHitReadTooShort
        };
    }
    if read == Doing::Down && ticks.abs() > TICKS_BOUND {
        return ReadingKind::DownReadWrong;
    }
    if read == Doing::Open && ticks > TICKS_BOUND {
        let watched_longer = reading.their_move.is_some_and(|read| {
            read.source == ProfileSource::Watched
                && catalog
                    .attack_in_state(reading.their_body.state)
                    .is_some_and(|attack| read.duration > attack.duration)
        });
        return match branch {
            "recovering" if watched_longer => ReadingKind::OpeningTooLongByTheWatchedLength,
            "active-out-of-reach" => ReadingKind::OpeningTooLongOutOfReach,
            _ => ReadingKind::OpeningTooLongOtherwise,
        };
    }
    let distance = distance_error(reading, truth);
    let situation = &reading.situation;
    if distance < -DISTANCE_BOUND && situation.their_carried_ticks > 0 && situation.closing > 0 {
        return ReadingKind::WalkCarriedTooFar;
    }
    if distance > DISTANCE_BOUND && situation.closing == 0 {
        return ReadingKind::StillWalkedInUnseen;
    }
    if distance.abs() > DISTANCE_BOUND {
        return ReadingKind::PlaceOtherwise;
    }
    let same_doing = read == truth.doing || (read == Doing::Open && truly_open);
    if ticks.abs() > TICKS_BOUND || !same_doing {
        return ReadingKind::TimingOtherwise;
    }
    ReadingKind::Right
}

/// The columns [`reading_columns`] writes, tab-separated, for the file of decisions.
pub const READING_COLUMNS: &str = "read_state\tread_elapsed\tread_doing\tbranch\tthreat_weight\tread_free_in\t\
read_gap\tgap_source\ttheir_seen_gap\tcarried_ticks\tclosing\tlength\tlength_source\tcatalog_length\tunseen_ticks\t\
unseen_ruled_out\ttrue_state\ttrue_time\ttrue_doing\ttrue_free_in\ttrue_gap\tgap_when_seen\tbegun_unseen\t\
ticks_error\tdistance_error\tsame_start_error\tkind\tsight_matches";

/// The reading and the truth of one decision, as columns under [`READING_COLUMNS`].
pub fn reading_columns(reading: &ReadingAhead, truth: Option<&TruthAt>, catalog: &MoveCatalog) -> String {
    let situation = &reading.situation;
    let body = &reading.their_body;
    let gap_source = if situation.their_carried_ticks > 0 {
        format!(
            "carried-{}-ticks-at-{}",
            situation.their_carried_ticks, situation.their_motion_toward
        )
    } else {
        "seen-still".to_string()
    };
    let mut line = format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{gap_source}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        body.state,
        body.state_time as i32 + situation.seen_ago,
        Doing::read_of(situation.threat).name(),
        threat_branch(reading),
        situation.threat_weight,
        situation.their_free_in,
        situation.gap,
        situation.their_seen_gap,
        situation.their_carried_ticks,
        situation.closing,
        reading
            .their_move
            .map_or("-".to_string(), |read| read.duration.to_string()),
        length_source_name(reading),
        catalog
            .attack_in_state(body.state)
            .map_or("-".to_string(), |attack| attack.duration.to_string()),
        reading.unseen_ticks,
        reading.unseen_ruled_out_by_motion as u8,
    );
    match truth {
        Some(truth) => line.push_str(&format!(
            "\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            truth.state,
            truth.time,
            truth.doing.name(),
            truth.free_in.map_or("-".to_string(), |ticks| ticks.to_string()),
            truth.gap,
            truth.gap_when_seen.map_or("-".to_string(), |gap| gap.to_string()),
            truth.begun_unseen as u8,
            ticks_error(reading, truth).map_or("-".to_string(), |ticks| ticks.to_string()),
            distance_error(reading, truth),
            truth
                .same_start_error
                .map_or("-".to_string(), |ticks| ticks.to_string()),
            kind_of(reading, truth, catalog).name(),
            (truth.sight_matches && truth.own_body_matches) as u8,
        )),
        None => line.push_str(&"\t-".repeat(12)),
    }
    line
}

/// The median and the high percentile of `values`, and the share of them beyond `bound`.
fn spread(values: &mut [i32], bound: i32) -> String {
    if values.is_empty() {
        return "none".to_string();
    }
    values.sort_unstable();
    let at = |percentile: usize| values[(values.len() - 1) * percentile / PERCENT];
    let beyond = values.iter().filter(|value| value.abs() > bound).count();
    let beyond_twice = values.iter().filter(|value| value.abs() > 2 * bound).count();
    format!(
        "median {} p{HIGH_PERCENTILE} {}; beyond {bound}: {}%, beyond {}: {}% (of {})",
        at(PERCENT / 2),
        at(HIGH_PERCENTILE),
        beyond * PERCENT / values.len(),
        2 * bound,
        beyond_twice * PERCENT / values.len(),
        values.len()
    )
}

/// What every decision of a study came to, read against the truth.
#[derive(Default)]
pub struct ReadingSummary {
    /// The errors, unsigned, of every decision whose truth is known.
    ticks_errors: Vec<i32>,
    distance_errors: Vec<i32>,
    /// The same of the decisions before which nothing was begun unseen: what the sight showed,
    /// carried forward.
    seen_ticks_errors: Vec<i32>,
    seen_distance_errors: Vec<i32>,
    /// The same signed: positive for a reading later, or farther, than the truth.
    signed_ticks: i64,
    signed_distance: i64,
    pub kinds: BTreeMap<ReadingKind, u32>,
    /// Of the decisions that were the last before a hit.
    pub kinds_before_hits: BTreeMap<ReadingKind, u32>,
    /// Of decisions read with the opponent in the same move as it was, begun on the same tick:
    /// how many, and how many were put further or less far into it than it was.
    same_start: u32,
    same_start_off: u32,
    /// Decisions whose sight, or own body, wasn't the fight's on the ticks the study took.
    mismatched: u32,
    /// How far the gap the reading takes from the opponent's old place and the player's present
    /// place is from the gap of the tick it was seen on, both bodies taken then.
    seen_gap_errors: Vec<i32>,
    /// Decisions read as the opponent not closing beyond the reach of its longest move on the
    /// ground, and of those, how many were the last before a hit by a move on the ground.
    pub still_beyond_reach: u32,
    pub still_beyond_reach_before_hits: u32,
    /// Decisions read with a walk in carried forward; of those, how many had it nearer than it
    /// was, and how many of these with an attack begun unseen besides: one wrong guess, two
    /// errors.
    carried_walks: u32,
    carried_too_near: u32,
    carried_too_near_and_begun_unseen: u32,
    /// Decisions read with the opponent lying down, read getting up later than it did, and sooner.
    down_read_late: u32,
    down_read_early: u32,
}

impl ReadingSummary {
    /// Counts one decision.
    pub fn add(&mut self, reading: &ReadingAhead, truth: &TruthAt, catalog: &MoveCatalog, longest_reach: i32) {
        if let Some(ticks) = ticks_error(reading, truth) {
            self.ticks_errors.push(ticks.abs());
            self.signed_ticks += ticks as i64;
        }
        let distance = distance_error(reading, truth);
        self.distance_errors.push(distance.abs());
        if !truth.begun_unseen {
            if let Some(ticks) = ticks_error(reading, truth) {
                self.seen_ticks_errors.push(ticks.abs());
            }
            self.seen_distance_errors.push(distance.abs());
        }
        self.signed_distance += distance as i64;
        *self.kinds.entry(kind_of(reading, truth, catalog)).or_default() += 1;
        if let Some(error) = truth.same_start_error {
            self.same_start += 1;
            self.same_start_off += (error != 0) as u32;
        }
        self.mismatched += !(truth.sight_matches && truth.own_body_matches) as u32;
        if let Some(gap) = truth.gap_when_seen {
            self.seen_gap_errors
                .push((reading.situation.their_seen_gap - gap).abs());
        }
        self.still_beyond_reach += is_still_beyond_reach(reading, longest_reach) as u32;
        let situation = &reading.situation;
        if situation.their_carried_ticks > 0 && situation.closing > 0 {
            self.carried_walks += 1;
            if distance < -DISTANCE_BOUND {
                self.carried_too_near += 1;
                self.carried_too_near_and_begun_unseen += truth.begun_unseen as u32;
            }
        }
        if Doing::read_of(situation.threat) == Doing::Down {
            let ticks = ticks_error(reading, truth).unwrap_or(0);
            self.down_read_late += (ticks > TICKS_BOUND) as u32;
            self.down_read_early += (ticks < -TICKS_BOUND) as u32;
        }
    }

    /// Counts the decision that was the last before a hit, by a move on the ground or not.
    pub fn add_before_a_hit(
        &mut self,
        reading: &ReadingAhead,
        truth: &TruthAt,
        catalog: &MoveCatalog,
        longest_reach: i32,
        hit_on_the_ground: bool,
    ) {
        *self
            .kinds_before_hits
            .entry(kind_of(reading, truth, catalog))
            .or_default() += 1;
        self.still_beyond_reach_before_hits +=
            (hit_on_the_ground && is_still_beyond_reach(reading, longest_reach)) as u32;
    }

    /// The summary as lines of text.
    pub fn lines(&self) -> Vec<String> {
        let decisions = self.distance_errors.len() as u32;
        let mut lines = vec![
            format!(
                "reading of when the opponent is free, ticks off: {}; mean signed {:+}",
                spread(&mut self.ticks_errors.clone(), TICKS_BOUND),
                self.signed_ticks / (self.ticks_errors.len().max(1) as i64)
            ),
            format!(
                "reading of where the opponent is, units off: {}; mean signed {:+}",
                spread(&mut self.distance_errors.clone(), DISTANCE_BOUND),
                self.signed_distance / (decisions.max(1) as i64)
            ),
            format!(
                "the same where nothing was begun unseen: ticks off {}; units off {}",
                spread(&mut self.seen_ticks_errors.clone(), TICKS_BOUND),
                spread(&mut self.seen_distance_errors.clone(), DISTANCE_BOUND)
            ),
            format!(
                "the gap from its old place and the player's present one, against both taken when seen, units off: {}",
                spread(&mut self.seen_gap_errors.clone(), DISTANCE_BOUND)
            ),
            format!(
                "seen in the move it is in, from the same start: {} decisions, {} put further or less far into it; \
                 sights not the fight's: {}",
                self.same_start, self.same_start_off, self.mismatched
            ),
            format!(
                "read as not closing beyond its longest reach on the ground: {} decisions, {} of them the last before a hit on the ground",
                self.still_beyond_reach, self.still_beyond_reach_before_hits
            ),
            format!(
                "a walk in carried forward: {} decisions, {} read nearer than it was, {} of them with an attack begun unseen too; \
                 read lying down: getting up later than it did {}, sooner {}",
                self.carried_walks,
                self.carried_too_near,
                self.carried_too_near_and_begun_unseen,
                self.down_read_late,
                self.down_read_early
            ),
            "kinds of reading, every decision / the last before each hit:".to_string(),
        ];
        let hits: u32 = self.kinds_before_hits.values().sum();
        for kind in ReadingKind::ALL {
            let all = self.kinds.get(&kind).copied().unwrap_or(0);
            let before = self.kinds_before_hits.get(&kind).copied().unwrap_or(0);
            lines.push(format!(
                "    {:>5} ({:>3}%)  {:>4} ({:>3}%)  {}",
                all,
                all * 100 / decisions.max(1),
                before,
                before * 100 / hits.max(1),
                kind.name()
            ));
        }
        lines
    }
}

/// Whether `reading` has the opponent not closing, farther than its longest move on the ground
/// reaches: what the planner prices as never reaching (`planner.rs`, `against`).
fn is_still_beyond_reach(reading: &ReadingAhead, longest_reach: i32) -> bool {
    let situation = &reading.situation;
    situation.closing == 0 && situation.my_body_gap() > longest_reach && Doing::read_of(situation.threat) == Doing::Free
}

/// How far the longest-reaching attack on the ground of `catalog` reaches forward.
pub fn longest_ground_reach(catalog: &MoveCatalog) -> i32 {
    catalog
        .moves()
        .iter()
        .filter(|profile| {
            matches!(
                profile.stance,
                mugen_characters::Stance::Standing | mugen_characters::Stance::Crouching
            )
        })
        .filter_map(|profile| catalog.attack_of(profile))
        .filter(|attack| attack.kind == mugen_characters::AttackKind::Strike)
        .map(|attack| attack.reach.front)
        .max()
        .unwrap_or(0)
}
