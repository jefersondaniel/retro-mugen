//! [`ExpectedMoves`]: which of its moves the opponent is expected to begin each kind of attack
//! with, and how likely each is.
//!
//! Whether the opponent begins anything in a window, and which kind, is for its habits to say
//! ([`OpponentHabits`](crate::OpponentHabits)). Which move stands for a kind is said here, from
//! what this opponent committed to lately ([`CommitmentsSeen`]) and from what its character
//! has ([`MoveCatalog`]), for the class of the moment: where it begins the kind from, on the
//! ground or up in the air, and the whole levels of power its bar was seen to hold, late as
//! the rest of it.
//!
//! The sample is the ring's commitments of the kind made from there: play on the ground says
//! nothing of what is made in the air. What it says with any power on the bar is the prior, and
//! what was made with at least the bar's level of power the evidence ([`PRIOR_COMMITMENTS`]
//! says how they are weighed): what was done with little power still stands once the bar has
//! more, and a move the bar now pays for and paid for at no commitment below its level weighs
//! what it would with nothing seen, since nothing that came before says anything of it.
//!
//! What a sample says of the moves it never shows is the share left for them: `(moves seen
//! once + 1) / (commitments + 2)`, a smoothing of the share of moves seen once
//! only[^unseen], and all of it when there is no sample. The smoothing is a
//! policy, not a guarantee: it keeps a share for what wasn't seen however often one move was,
//! and never leaves the seen moves nothing after a single sighting. The rest is split among
//! the moves seen, by how often each was; the share left among the moves of the kind its
//! character has that weren't seen and that it can make from there. A move never used never
//! goes to nothing, and nothing but a commitment changes the share left: a minute of nothing
//! begun is the habits' to count.
//!
//! The power bar is read. A move its character's files prove to need more power than the bar
//! showed weighs one part in [`BEYOND_THE_BAR_PARTS`] of one it can pay for: the bar is seen
//! late and may have risen since. One that needs more than the bar can ever hold is left out.
//! A need the files couldn't read can't be told from none: nothing proves such a move out of
//! reach, and it keeps its weight.
//!
//! The moves seen most are each priced as themselves, [`WATCHED_PRICED`] of a kind at the
//! most, by the numbers a move under way is read with ([`read_committed`]). The rest, seen less
//! or never, are put in groups of like start-up, reach and damage, each priced as the real move
//! nearest the middle of its group and weighing as much as the group: a heavy move left out of
//! the moves priced as themselves is priced as itself or one like it, never as the light ones
//! seen more.
//!
//! All of it is worked out on the tick something it goes by changes, and never by a decision:
//! a decision reads what was worked out.
//!
//! [^unseen]: I. J. Good, "The population frequencies of species and the estimation of
//!     population parameters", Biometrika 40, 1953: the share of a sample's kinds seen once
//!     estimates the share of what the sample hasn't shown.

use mugen_characters::{MoveCatalog, MoveProfile, MoveWay, Stance};

use crate::character_brief::{filed, starts_from_control, threat_of, unknown_threat};
use crate::commitment::CERTAIN;
use crate::commitments_seen::{CommitmentsSeen, CommittedMove, COMMITMENTS_KEPT};
use crate::move_reading::{read_committed, read_unreadable, WatchedOf};
use crate::{Commitment, EnemyIdentity, MoveKey, ThreatMove};

/// How many of the moves of a kind seen most are priced as themselves: the few a person leans
/// on. The others are priced by group. A starting policy.
pub const WATCHED_PRICED: usize = 2;
/// How many moves stand for a kind: those priced as themselves, and groups for the rest. Four
/// keeps what a decision weighs of a kind near the three moves that told a kind before, and
/// all of it in the room a computer player keeps for it.
pub const MOVES_A_KIND: usize = 4;
/// A move proven to need more power than the bar showed weighs one part in this many of a
/// move that can be paid for. A starting policy.
pub const BEYOND_THE_BAR_PARTS: i32 = 4;
/// How many commitments the share each move had over all the power its opponent was seen with
/// counts for against those made with the bar's level of power. Small: the moves a person makes
/// with more power are soon their own evidence, a few commitments in, and before then what they
/// did with less still stands. A starting policy.
pub const PRIOR_COMMITMENTS: i64 = 4;
/// The power of one level, as the power bar's counter counts levels.
pub const POWER_LEVEL: i32 = 1000;
/// What all the moves of a kind weigh together.
pub const WHOLE_KIND: i32 = CERTAIN as i32;
/// How many moves of one kind are grouped at once: more than any character measured has of a
/// kind. Beyond it, a move is put with the one held that is most like it.
const MOST_GROUPED: usize = 128;
/// How far apart two moves are, along one of start-up, reach and damage, when they are as far
/// apart as the moves grouped go along it.
const SPREAD: i64 = 1024;
/// The widest spread of the moves grouped along one measure that a distance along it, which is
/// at most the spread, times [`SPREAD`], fits 32 bits for.
const MOST_SPREAD_IN_32_BITS: i64 = i32::MAX as i64 / SPREAD;

/// The kinds a stand-in is worked out for, in the order they are kept.
const KINDS: [Commitment; 5] = [
    Commitment::Strike,
    Commitment::Low,
    Commitment::Ranged,
    Commitment::Throw,
    Commitment::Jump,
];

/// One move standing for part of a kind, in fewer bytes than a [`ThreatMove`]: what it is, as a
/// threat, and how much of its kind it stands for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct StandIn {
    pub state: i32,
    startup: i16,
    active: i16,
    duration: i16,
    reach: i16,
    nearest: i16,
    sweep: i16,
    damage: i16,
    guard_damage: i16,
    speed: i16,
    stopped_standing: bool,
    stopped_crouching: bool,
    stopped_in_the_air: bool,
    measured: bool,
    /// Of [`WHOLE_KIND`].
    pub weight: u16,
}

/// `value`, within what an `i16` holds.
fn narrow(value: i32) -> i16 {
    value.clamp(i16::MIN as i32, i16::MAX as i32) as i16
}

impl StandIn {
    fn of(threat: &ThreatMove, weight: u16) -> Self {
        Self {
            state: threat.state,
            startup: narrow(threat.startup),
            active: narrow(threat.active),
            duration: narrow(threat.duration),
            reach: narrow(threat.reach),
            nearest: narrow(threat.nearest),
            sweep: threat.sweep,
            damage: narrow(threat.damage),
            guard_damage: narrow(threat.guard_damage),
            speed: threat.speed,
            stopped_standing: threat.stopped_standing,
            stopped_crouching: threat.stopped_crouching,
            stopped_in_the_air: threat.stopped_in_the_air,
            measured: threat.measured,
            weight,
        }
    }

    /// The move, as a threat.
    pub fn threat(&self) -> ThreatMove {
        ThreatMove {
            state: self.state,
            startup: self.startup as i32,
            active: self.active as i32,
            duration: self.duration as i32,
            reach: self.reach as i32,
            nearest: self.nearest as i32,
            sweep: self.sweep,
            damage: self.damage as i32,
            guard_damage: self.guard_damage as i32,
            speed: self.speed,
            stopped_standing: self.stopped_standing,
            stopped_crouching: self.stopped_crouching,
            stopped_in_the_air: self.stopped_in_the_air,
            measured: self.measured,
        }
    }
}

/// The moves standing for one kind. Only the first `count` are moves; their weights add up to
/// [`WHOLE_KIND`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct KindStandIns {
    moves: [StandIn; MOVES_A_KIND],
    count: u8,
}

impl KindStandIns {
    pub fn known(&self) -> &[StandIn] {
        &self.moves[..self.count as usize]
    }

    fn push(&mut self, stand_in: StandIn) {
        self.moves[self.count as usize] = stand_in;
        self.count += 1;
    }
}

/// Everything [`ExpectedMoves`] is worked out from.
#[derive(Clone, Copy)]
pub struct ExpectedInputs<'a> {
    pub enemy: EnemyIdentity,
    /// Its character's.
    pub catalog: &'a MoveCatalog,
    pub committed: &'a CommitmentsSeen,
    /// What was watched of its moves, how many sightings it takes to stand for one, and the
    /// life the computer's own player can have.
    pub watched: WatchedOf<'a>,
    /// It stays up in the air: what it begins, it begins up there.
    pub aloft: bool,
    /// What its bar was seen to show, late, and the most it can ever hold, in power points.
    pub power: u16,
    pub most_power: u16,
}

/// What the moves standing for each kind were worked out from: while all of it is the same,
/// they are what they were.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct WorkedOutFrom {
    enemy: EnemyIdentity,
    digest: u64,
    recorded: u32,
    sightings: u32,
    sightings_needed: u8,
    aloft: bool,
    my_life_maximum: i32,
    most_power: u16,
    /// The power the bar can show without changing which moves it proves out of reach, or the
    /// level the sample is of: from the first, and up to but not with the second.
    power_from: i32,
    power_to: i32,
    /// The kind of the newest commitment held, `None` with none: what an attack seen to fire
    /// changes in place ([`CommitmentsSeen::newest_if`]), with no more recorded.
    newest: Option<Commitment>,
}

/// Which moves the opponent is expected to begin each kind of attack with, and how likely each.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ExpectedMoves {
    kinds: [KindStandIns; KINDS.len()],
    from: WorkedOutFrom,
    /// It was worked out at all.
    ready: bool,
}

/// A move of a kind on its way to standing for it: as a threat, how much it weighs (in units of
/// its own kind's working out), and whether it is one seen most, priced as itself.
#[derive(Clone, Copy, Debug, Default)]
struct Member {
    threat: ThreatMove,
    mass: i64,
    priced_alone: bool,
}

impl Member {
    fn along(&self) -> [i64; 3] {
        [
            self.threat.startup as i64,
            self.threat.reach as i64,
            self.threat.damage as i64,
        ]
    }
}

/// The ring's moves of one kind made in one class, each with how often whatever the bar
/// showed, and how often with at least the level's power.
#[derive(Default)]
struct Sample {
    identities: [MoveKey; COMMITMENTS_KEPT],
    in_the_air: [bool; COMMITMENTS_KEPT],
    pooled: [u8; COMMITMENTS_KEPT],
    at_the_level: [u8; COMMITMENTS_KEPT],
    /// The least power the bar showed when each was seen begun.
    least_power: [u16; COMMITMENTS_KEPT],
    count: usize,
    pooled_commitments: i64,
    pooled_singletons: i64,
    level_commitments: i64,
    level_singletons: i64,
    /// The most power any commitment below the level was made with: `None` with none.
    most_below: Option<i32>,
}

/// The kind of the newest of `committed`, `None` with none held.
fn newest_kind(committed: &CommitmentsSeen) -> Option<Commitment> {
    committed.newest_first().next().map(|newest| newest.kind)
}

impl ExpectedMoves {
    /// Whether these were worked out from `inputs`, or need working out again.
    pub fn is_of(&self, inputs: &ExpectedInputs) -> bool {
        let from = &self.from;
        let power = inputs.power as i32;
        self.ready
            && from.enemy == inputs.enemy
            && from.digest == inputs.catalog.digest()
            && from.recorded == inputs.committed.recorded()
            && from.sightings == inputs.watched.moves.map_or(0, |table| table.sightings)
            && from.sightings_needed == inputs.watched.sightings_needed
            && from.aloft == inputs.aloft
            && from.my_life_maximum == inputs.watched.my_life_maximum
            && from.most_power == inputs.most_power
            && (from.power_from..from.power_to).contains(&power)
    }

    /// Whether these were worked out from `inputs`, and the commitments they go by are as they
    /// were then, the newest one's kind with them: what was kept while another enemy was faced is
    /// put back only where working it out again would give the same. The enemy faced asks
    /// [`is_of`](Self::is_of) alone, as it always did.
    pub fn are_still_of(&self, inputs: &ExpectedInputs) -> bool {
        self.is_of(inputs) && self.from.newest == newest_kind(inputs.committed)
    }

    /// Whose they are.
    pub fn enemy(&self) -> Option<EnemyIdentity> {
        self.ready.then_some(self.from.enemy)
    }

    /// Whether they are of an opponent that stays up in the air.
    pub fn aloft(&self) -> bool {
        self.from.aloft
    }

    /// The moves standing for `commitment`: none for one that hits nothing. A jump's are its
    /// attacks as made up in the air, from where it is.
    pub fn of_kind(&self, commitment: Commitment) -> &[StandIn] {
        match KINDS.iter().position(|kind| *kind == commitment) {
            Some(place) => self.kinds[place].known(),
            None => &[],
        }
    }

    /// Works them out from `inputs`.
    pub fn work_out(inputs: &ExpectedInputs) -> Self {
        Self::work_out_with(inputs, &CatalogTables::of(inputs.catalog))
    }

    /// Works them out from `inputs`, reading `tables`, which are those of its catalog: made
    /// once with its character's brief ([`CharacterBrief::of`](crate::CharacterBrief::of)),
    /// where a computer player works them out, rather than on every working out.
    pub(crate) fn work_out_with(inputs: &ExpectedInputs, tables: &CatalogTables) -> Self {
        let power = inputs.power as i32;
        let level = power / POWER_LEVEL * POWER_LEVEL;
        let mut expected = Self {
            from: WorkedOutFrom {
                enemy: inputs.enemy,
                digest: inputs.catalog.digest(),
                recorded: inputs.committed.recorded(),
                sightings: inputs.watched.moves.map_or(0, |table| table.sightings),
                sightings_needed: inputs.watched.sightings_needed,
                aloft: inputs.aloft,
                my_life_maximum: inputs.watched.my_life_maximum,
                most_power: inputs.most_power,
                power_from: level,
                power_to: level + POWER_LEVEL,
                newest: newest_kind(inputs.committed),
            },
            ready: true,
            ..Self::default()
        };
        let mut members = [Member::default(); MOST_GROUPED];
        for (place, kind) in KINDS.into_iter().enumerate() {
            let in_the_air = kind == Commitment::Jump || (kind == Commitment::Ranged && inputs.aloft);
            expected.kinds[place] = expected.work_out_kind(inputs, kind, in_the_air, level, tables, &mut members);
        }
        expected
    }

    /// How many parts a move that needs `need` power weighs, with the bar as `inputs` saw it.
    fn needs(&mut self, inputs: &ExpectedInputs, need: i32) -> i32 {
        // Whether the bar proves a move out of reach changes only where it crosses what one
        // needs: until then nothing is worked out again.
        let power = inputs.power as i32;
        if need <= power {
            self.from.power_from = self.from.power_from.max(need);
        } else {
            self.from.power_to = self.from.power_to.min(need);
        }
        // Weighed in parts: one that can be paid for, one that the bar showed too little for,
        // and one that no bar holds enough for.
        if need > inputs.most_power as i32 {
            0
        } else if need > power {
            1
        } else {
            BEYOND_THE_BAR_PARTS
        }
    }

    /// A move of `kind` typical of those the bar as `inputs` saw it pays for at full weight
    /// ([`typical_of`]): which those are changes only where the bar crosses what one needs.
    fn typical_now(
        &mut self,
        inputs: &ExpectedInputs,
        kind: Commitment,
        in_the_air: bool,
        tables: &CatalogTables,
    ) -> Option<ThreatMove> {
        let catalog = inputs.catalog;
        for listed in tables.moves_of_kind(kind, in_the_air) {
            self.needs(inputs, listed.need_of_its_state);
        }
        typical_of(catalog, kind, in_the_air, inputs.power as i32, tables)
    }

    /// The moves standing for `kind`, made from the air when `in_the_air`, by an opponent whose
    /// bar shows at least `level`.
    fn work_out_kind(
        &mut self,
        inputs: &ExpectedInputs,
        kind: Commitment,
        in_the_air: bool,
        level: i32,
        tables: &CatalogTables,
        members: &mut [Member; MOST_GROUPED],
    ) -> KindStandIns {
        let catalog = inputs.catalog;
        let sample = sample_of(inputs.committed, kind, in_the_air, level);
        let shares = Shares::of(catalog, &sample, kind, in_the_air, level, tables);
        let always = matches!(kind, Commitment::Strike | Commitment::Jump);
        let mut count = 0;
        // The moves seen, the most seen with this much power first, each priced as what was
        // watched of it.
        let mut order = [0usize; COMMITMENTS_KEPT];
        for (place, slot) in order.iter_mut().enumerate().take(sample.count) {
            *slot = place;
        }
        // The newest first among those seen as often: the sample holds them newest first.
        order[..sample.count].sort_unstable_by_key(|place| {
            (
                std::cmp::Reverse(sample.at_the_level[*place]),
                std::cmp::Reverse(sample.pooled[*place]),
                *place,
            )
        });
        for (rank, place) in order[..sample.count].iter().enumerate() {
            let identity = sample.identities[*place];
            let made_up_there = sample.in_the_air[*place];
            let need = tables.catalog_need(identity);
            let of_the_catalog = is_of_the_catalog(catalog, tables, identity, kind, in_the_air);
            let share = shares.of_seen(&sample, *place, need, of_the_catalog);
            // A need the files couldn't read can't be told from none.
            let parts = need.map_or(BEYOND_THE_BAR_PARTS, |need| self.needs(inputs, need)) as i64;
            let mass = share * parts;
            if mass == 0 {
                continue;
            }
            // One nothing can read is priced as uncertain: by what was seen of it, and by a move
            // like the kind's in its catalog for the rest.
            let threat = read_committed(identity, kind, made_up_there, catalog, &inputs.watched).unwrap_or_else(|| {
                read_unreadable(
                    identity,
                    kind,
                    // Stood for only by what the bar paid for whenever it was seen begun.
                    typical_of(catalog, kind, made_up_there, sample.least_power[*place] as i32, tables),
                    &inputs.watched,
                )
            });
            let member = Member {
                threat,
                mass,
                priced_alone: rank < WATCHED_PRICED,
            };
            count = keep(members, count, member);
        }
        // The moves of the kind not seen, one for each state: all of a state are seen or not.
        for listed in tables.moves_of_kind(kind, in_the_air) {
            let index = listed.index;
            let profile = &catalog.moves()[index];
            if is_seen(&sample, profile.state) || !listed.first_of_its_state {
                continue;
            }
            let Some(attack) = catalog.attack_of(profile) else {
                continue;
            };
            let need = listed.need_of_its_state;
            let parts = self.needs(inputs, need) as i64;
            let mass = shares.of_unseen(need) * parts;
            if mass > 0 {
                let threat = threat_of(attack, catalog);
                count = keep(
                    members,
                    count,
                    Member {
                        threat,
                        mass,
                        priced_alone: false,
                    },
                );
            }
        }
        // With nothing of the kind left in its catalog, what wasn't seen is an attack nothing
        // is known of: where something of the kind was seen, and for the strikes and jumps every
        // character has.
        if sample.pooled_commitments > 0 || always {
            let mass = shares.of_nothing_left() * BEYOND_THE_BAR_PARTS as i64;
            if mass > 0 {
                let member = Member {
                    threat: self
                        .typical_now(inputs, kind, in_the_air, tables)
                        .unwrap_or_else(unknown_threat),
                    mass,
                    priced_alone: false,
                };
                count = keep(members, count, member);
            }
        }
        stand_ins_of(&members[..count])
    }
}

/// A share of a kind in [`SHARE_WHOLE`]: finer than [`WHOLE_KIND`], so that what is split and
/// scaled more than once keeps its parts.
const SHARE_WHOLE: i64 = 1 << 24;

/// The share of a sample of `commitments`, `singletons` of its moves seen once, left for the
/// moves of the catalog it doesn't show: all of it with no sample, and otherwise a smoothing of
/// the share of moves seen once, which is a policy, not a guarantee.
fn unseen_share(commitments: i64, singletons: i64) -> i64 {
    if commitments == 0 {
        SHARE_WHOLE
    } else {
        SHARE_WHOLE * (singletons + 1) / (commitments + 2)
    }
}

/// How the shares of a kind are put together at one level of the bar: what all the
/// commitments of the kind say whatever the bar showed (the pooled estimate), what those made
/// with at least the level's power say (the evidence), and how much each counts for.
///
/// The pooled estimate is the prior, except that a move the bar now pays for and paid for at no
/// commitment pooled below the level is given what it would weigh with nothing seen: what those
/// commitments didn't show says nothing of it, before its first sighting or after. The rest of
/// the prior is scaled to what is left. The evidence counts for as many commitments as were made
/// with the level's power, the prior for [`PRIOR_COMMITMENTS`]: where no commitment was made
/// below the level, both are the same estimate, and it is that.
struct Shares {
    /// The pooled estimate's share left for the catalog's moves it doesn't show, and how many
    /// those are.
    pooled_unseen: i64,
    pooled_remainder: i64,
    /// The same of the evidence: the catalog's moves it doesn't show include those seen only
    /// below the level.
    level_unseen: i64,
    level_remainder: i64,
    /// How many commitments the evidence holds.
    evidence: i64,
    /// How many moves of the kind its catalog has, a state being one move: each weighs one of
    /// these where nothing was seen.
    catalog_moves: i64,
    /// The moves newly paid for: how much they weigh of the pooled estimate, and how many there
    /// are.
    newly_pooled: i64,
    newly_paid_for: i64,
    /// The level the bar is at, and the most power any commitment pooled below it was made with.
    level: i32,
    most_below: Option<i32>,
    /// The share of a move of the catalog no commitment showed, by whether the bar newly pays
    /// for it ([`of_unseen`](Self::of_unseen)): worked out once, as it is all an unseen move's
    /// need changes, rather than with five 64-bit divisions for each such move.
    unseen: [i64; 2],
}

impl Shares {
    /// Kept out of line: inlined where the shares are read, the compiler turns the unseen
    /// share chosen from the two worked out here back into a division made for each move.
    #[inline(never)]
    fn of(
        catalog: &MoveCatalog,
        sample: &Sample,
        kind: Commitment,
        in_the_air: bool,
        level: i32,
        tables: &CatalogTables,
    ) -> Self {
        let mut shares = Self {
            pooled_unseen: unseen_share(sample.pooled_commitments, sample.pooled_singletons),
            pooled_remainder: 0,
            level_unseen: unseen_share(sample.level_commitments, sample.level_singletons),
            level_remainder: 0,
            evidence: sample.level_commitments,
            catalog_moves: 0,
            newly_pooled: 0,
            newly_paid_for: 0,
            level,
            most_below: sample.most_below,
            unseen: [0; 2],
        };
        let mut newly_unseen = 0;
        for listed in tables.moves_of_kind(kind, in_the_air) {
            let index = listed.index;
            let profile = &catalog.moves()[index];
            if !listed.first_of_its_state {
                continue;
            }
            shares.catalog_moves += 1;
            if !is_seen(sample, profile.state) {
                shares.pooled_remainder += 1;
                let least = listed.need_of_its_state;
                newly_unseen += shares.is_newly_paid_for(Some(least)) as i64;
            }
        }
        shares.level_remainder = shares.pooled_remainder;
        shares.newly_pooled = shares.pooled_unseen * newly_unseen / shares.pooled_remainder.max(1);
        shares.newly_paid_for = newly_unseen;
        for place in 0..sample.count {
            let identity = sample.identities[place];
            if sample.at_the_level[place] == 0 && is_of_the_catalog(catalog, tables, identity, kind, in_the_air) {
                shares.level_remainder += 1;
            }
            if shares.is_newly_paid_for(tables.catalog_need(identity)) {
                shares.newly_pooled += shares.pooled_of_seen(sample, place);
                shares.newly_paid_for += 1;
            }
        }
        shares.unseen = [false, true].map(|newly| shares.share_of_an_unseen_move(newly));
        shares
    }

    /// Whether a move that needs `need` is one the bar now pays for that it paid for at no
    /// commitment pooled below the level. A need not read is taken to be paid for, and never
    /// new.
    fn is_newly_paid_for(&self, need: Option<i32>) -> bool {
        match (need, self.most_below) {
            (Some(need), Some(most_below)) => need > most_below && need < self.level + POWER_LEVEL,
            _ => false,
        }
    }

    /// The pooled estimate's share of the seen move at `place` in `sample`.
    fn pooled_of_seen(&self, sample: &Sample, place: usize) -> i64 {
        (SHARE_WHOLE - self.pooled_unseen) * sample.pooled[place] as i64 / sample.pooled_commitments.max(1)
    }

    /// The prior of a move the pooled estimate gives `pooled`, `newly` paid for or not.
    fn prior(&self, pooled: i64, newly: bool) -> i64 {
        let given = (SHARE_WHOLE * self.newly_paid_for / self.catalog_moves.max(1)).min(SHARE_WHOLE);
        if newly {
            given / self.newly_paid_for.max(1)
        } else {
            pooled * (SHARE_WHOLE - given) / (SHARE_WHOLE - self.newly_pooled).max(1)
        }
    }

    /// What a move weighs whose share of the evidence is `evidenced` and whose prior is `prior`.
    fn posterior(&self, evidenced: i64, prior: i64) -> i64 {
        (self.evidence * evidenced + PRIOR_COMMITMENTS * prior) / (self.evidence + PRIOR_COMMITMENTS)
    }

    /// The share of the seen move at `place` in `sample`, which needs `need` and is a move of
    /// the kind its catalog has where `of_the_catalog`.
    fn of_seen(&self, sample: &Sample, place: usize, need: Option<i32>, of_the_catalog: bool) -> i64 {
        let at_the_level = sample.at_the_level[place] as i64;
        let evidenced = if at_the_level > 0 {
            (SHARE_WHOLE - self.level_unseen) * at_the_level / sample.level_commitments.max(1)
        } else if of_the_catalog {
            self.level_unseen / self.level_remainder.max(1)
        } else {
            0
        };
        let prior = self.prior(self.pooled_of_seen(sample, place), self.is_newly_paid_for(need));
        self.posterior(evidenced, prior)
    }

    /// The share of a move of the catalog no commitment showed, which needs `need`.
    fn of_unseen(&self, need: i32) -> i64 {
        self.unseen[self.is_newly_paid_for(Some(need)) as usize]
    }

    /// The share of a move of the catalog no commitment showed, `newly` paid for or not.
    fn share_of_an_unseen_move(&self, newly: bool) -> i64 {
        let pooled = self.pooled_unseen / self.pooled_remainder.max(1);
        let evidenced = self.level_unseen / self.level_remainder.max(1);
        self.posterior(evidenced, self.prior(pooled, newly))
    }

    /// The share of an attack nothing is known of, which takes what is left for the moves not
    /// seen where the catalog has none of the kind.
    fn of_nothing_left(&self) -> i64 {
        let pooled = if self.pooled_remainder == 0 {
            self.pooled_unseen
        } else {
            0
        };
        let evidenced = if self.level_remainder == 0 {
            self.level_unseen
        } else {
            0
        };
        self.posterior(evidenced, self.prior(pooled, false))
    }
}

/// The ring's commitments of `kind` made in the air or not as `in_the_air` says, whatever the
/// bar showed, with how many of each were made with at least `level` power on it. The attacks
/// of a jump are what is made in the air that isn't fired or a throw.
fn sample_of(committed: &CommitmentsSeen, kind: Commitment, in_the_air: bool, level: i32) -> Sample {
    let mut sample = Sample::default();
    let of_the_kind = |committed: &CommittedMove| {
        let filed = match committed.kind {
            Commitment::Strike | Commitment::Low if committed.in_the_air => Commitment::Jump,
            other => other,
        };
        filed == kind && committed.in_the_air == in_the_air
    };
    for committed in committed.newest_first().filter(|committed| of_the_kind(committed)) {
        let power = committed.power as i32;
        let at_the_level = power >= level;
        sample.pooled_commitments += 1;
        sample.level_commitments += at_the_level as i64;
        if !at_the_level {
            sample.most_below = Some(sample.most_below.map_or(power, |most| most.max(power)));
        }
        let held = &sample.identities[..sample.count];
        let place = match held.iter().position(|identity| *identity == committed.identity) {
            Some(place) => place,
            None => {
                sample.identities[sample.count] = committed.identity;
                sample.in_the_air[sample.count] = committed.in_the_air;
                sample.least_power[sample.count] = committed.power;
                sample.count += 1;
                sample.count - 1
            }
        };
        sample.least_power[place] = sample.least_power[place].min(committed.power);
        sample.pooled[place] += 1;
        sample.at_the_level[place] += at_the_level as u8;
    }
    let once = |counts: &[u8]| counts.iter().filter(|count| **count == 1).count() as i64;
    sample.pooled_singletons = once(&sample.pooled[..sample.count]);
    sample.level_singletons = once(&sample.at_the_level[..sample.count]);
    sample
}

/// What `profile` needs of power, when it is a move of `kind` made from the air or not as
/// `in_the_air` says that can be made from standing free.
#[cfg(test)]
fn of_the_kind(catalog: &MoveCatalog, profile: &MoveProfile, kind: Commitment, in_the_air: bool) -> Option<i32> {
    let attack = catalog.attack_of(profile)?;
    let made_up_there = profile.stance == Stance::Air;
    (profile.role.attacks()
        && filed(profile, attack) == kind
        && made_up_there == in_the_air
        && starts_from_control(catalog, profile))
    .then_some(power_asked(catalog, profile))
}

/// What `profile`'s triggers ask of its player's power to enter it from standing free: the
/// least any of its ways from control asks, or of all its ways when none is from control. What
/// its state takes once entered isn't asked: a fight enters the move with less, and the bar is
/// emptied, as the player's own moves are weighed.
fn power_asked(catalog: &MoveCatalog, profile: &MoveProfile) -> i32 {
    let ways = catalog.ways_of(profile);
    let from_control = |way: &&MoveWay| way.control != Some(false) && way.allowed_count == 0 && !way.after_contact;
    let least_from_control = ways.iter().filter(from_control).map(|way| way.least_power).min();
    least_from_control
        .or_else(|| ways.iter().map(|way| way.least_power).min())
        .unwrap_or_default()
}

/// Whether `identity` is of a state its catalog has a move of `kind` in.
fn is_of_the_catalog(
    catalog: &MoveCatalog,
    tables: &CatalogTables,
    identity: MoveKey,
    kind: Commitment,
    in_the_air: bool,
) -> bool {
    identity.state != MoveKey::NO_STATE
        && (tables.moves_of_kind(kind, in_the_air)).any(|listed| catalog.moves()[listed.index].state == identity.state)
}

/// Whether `sample` showed a move of `state`.
fn is_seen(sample: &Sample, state: i32) -> bool {
    sample.identities[..sample.count]
        .iter()
        .any(|identity| identity.state == state)
}

/// The least power any of the catalog's ways into `state` that start from standing free need,
/// `need` being one of them.
#[cfg(test)]
fn least_need(catalog: &MoveCatalog, state: i32, need: i32) -> i32 {
    catalog
        .moves()
        .iter()
        .filter(|profile| profile.state == state && starts_from_control(catalog, profile))
        .map(|profile| power_asked(catalog, profile))
        .min()
        .unwrap_or(need)
}

/// What a working out reads of a catalog, gone over once: what each state's moves ask of the
/// bar ([`least_need`] and [`catalog_need`]), what kind each move is of ([`of_the_kind`]), and
/// the moves of each kind. A working out reads them for many moves of many kinds, each of
/// which would go over the whole catalog, or a move's ways, again: for a catalog of hundreds
/// of moves, hundreds of times each. They depend on the catalog alone, are made with its
/// character's brief, and hold the whole catalog, whatever its size.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct CatalogTables {
    /// The states the catalog's moves go into, in order, each with what they ask of the bar.
    states: Vec<StateNeeds>,
    /// What kind each move of the catalog is of, by its place.
    kinds: Vec<Option<KindOfMove>>,
    /// The moves of each kind, made in the air or not, in the catalog's order: those of a kind
    /// from where `kind_starts` says it starts to where the next one does.
    moves_by_kind: Vec<ListedMove>,
    kind_starts: [u32; KINDS_LISTED + 1],
}

/// How many kinds the moves are listed by: each commitment, made in the air or not.
const KINDS_LISTED: usize = Commitment::COUNT * 2;

/// Where the moves of `kind` made in the air or not, as `in_the_air` says, are listed.
fn listed_as(kind: Commitment, in_the_air: bool) -> usize {
    kind.index() * 2 + in_the_air as usize
}

/// What the moves into a state ask of the bar: the least any of them asks, as [`catalog_need`]
/// says, and the least those that start from standing free ask, as [`least_need`] says, none
/// where none does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct StateNeeds {
    state: i32,
    of_any_move: i32,
    from_standing_free: Option<i32>,
}

/// The kind a move of the catalog stands for: the commitment it is filed as, whether it is
/// made in the air, and what it needs of power ([`of_the_kind`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct KindOfMove {
    kind: Commitment,
    in_the_air: bool,
    need: i32,
}

/// A move of a kind as its kind lists it: its place in the catalog, what it needs of power and
/// what its state does ([`least_need`]), and whether it is the first of its kind into its state,
/// a state many buttons lead to being one move.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct ListedMove {
    index: usize,
    need: i32,
    need_of_its_state: i32,
    first_of_its_state: bool,
}

impl CatalogTables {
    /// The tables of a catalog with no move.
    pub(crate) const OF_NO_CATALOG: Self = Self {
        states: Vec::new(),
        kinds: Vec::new(),
        moves_by_kind: Vec::new(),
        kind_starts: [0; KINDS_LISTED + 1],
    };

    /// The tables of `catalog`.
    pub(crate) fn of(catalog: &MoveCatalog) -> Self {
        let moves = catalog.moves();
        let mut asked_of_states = Vec::with_capacity(moves.len());
        let mut kinds = Vec::with_capacity(moves.len());
        for profile in moves {
            let asked = power_asked(catalog, profile);
            let from_standing_free = starts_from_control(catalog, profile);
            asked_of_states.push(StateNeeds {
                state: profile.state,
                of_any_move: asked,
                from_standing_free: from_standing_free.then_some(asked),
            });
            let kind = (catalog.attack_of(profile))
                .filter(|_| from_standing_free && profile.role.attacks())
                .map(|attack| KindOfMove {
                    kind: filed(profile, attack),
                    in_the_air: profile.stance == Stance::Air,
                    need: asked,
                });
            kinds.push(kind);
        }
        let mut tables = Self {
            states: states_of(asked_of_states),
            kinds,
            ..Self::OF_NO_CATALOG
        };
        tables.list_by_kind(catalog);
        tables
    }

    /// Lists the moves of the catalog by their kinds, each kind's in the catalog's order.
    fn list_by_kind(&mut self, catalog: &MoveCatalog) {
        let mut counts = [0u32; KINDS_LISTED];
        for kind in self.kinds.iter().flatten() {
            counts[listed_as(kind.kind, kind.in_the_air)] += 1;
        }
        for (listed, count) in counts.into_iter().enumerate() {
            self.kind_starts[listed + 1] = self.kind_starts[listed] + count;
        }
        let empty = ListedMove {
            index: 0,
            need: 0,
            need_of_its_state: 0,
            first_of_its_state: false,
        };
        let mut listed_moves = vec![empty; self.kind_starts[KINDS_LISTED] as usize];
        let mut next = self.kind_starts;
        let mut states_met = vec![std::collections::BTreeSet::new(); KINDS_LISTED];
        for (index, kind) in self.kinds.iter().enumerate() {
            let Some(kind) = kind else {
                continue;
            };
            let listed = listed_as(kind.kind, kind.in_the_air);
            let state = catalog.moves()[index].state;
            listed_moves[next[listed] as usize] = ListedMove {
                index,
                need: kind.need,
                need_of_its_state: self.of_state(state, kind.need),
                first_of_its_state: states_met[listed].insert(state),
            };
            next[listed] += 1;
        }
        self.moves_by_kind = listed_moves;
    }

    /// The catalog's moves of `kind`, made in the air or not as `in_the_air` says, in the
    /// catalog's order: those [`of_the_kind`] says are, without going over the others.
    fn moves_of_kind(&self, kind: Commitment, in_the_air: bool) -> impl Iterator<Item = &ListedMove> + '_ {
        let at = listed_as(kind, in_the_air);
        self.moves_by_kind[self.kind_starts[at] as usize..self.kind_starts[at + 1] as usize].iter()
    }

    /// What the moves into `state` ask of the bar, where any move goes into it.
    fn needs_of(&self, state: i32) -> Option<&StateNeeds> {
        let place = self.states.binary_search_by_key(&state, |needs| needs.state).ok()?;
        Some(&self.states[place])
    }

    /// The same as [`catalog_need`] for `identity`.
    fn catalog_need(&self, identity: MoveKey) -> Option<i32> {
        if identity.state == MoveKey::NO_STATE {
            return None;
        }
        self.needs_of(identity.state).map(|needs| needs.of_any_move)
    }

    /// The same as [`least_need`] for `state`, `need` being one of its ways'.
    fn of_state(&self, state: i32, need: i32) -> i32 {
        (self.needs_of(state))
            .and_then(|needs| needs.from_standing_free)
            .unwrap_or(need)
    }
}

/// What each state of `asked`, one for each move, asks of the bar, the states in order.
fn states_of(mut asked: Vec<StateNeeds>) -> Vec<StateNeeds> {
    asked.sort_by_key(|needs| needs.state);
    let mut states: Vec<StateNeeds> = Vec::with_capacity(asked.len());
    for needs in asked {
        match states.last_mut() {
            Some(last) if last.state == needs.state => {
                last.of_any_move = last.of_any_move.min(needs.of_any_move);
                last.from_standing_free = match (last.from_standing_free, needs.from_standing_free) {
                    (Some(held), Some(more)) => Some(held.min(more)),
                    (held, more) => held.or(more),
                };
            }
            _ => states.push(needs),
        }
    }
    states
}

/// A move of `kind` made from the air or not as `in_the_air` says, that can be made from
/// standing free with `most_need` power at the most, typical of those its catalog has: the one
/// nearest the middle of them in how soon it hits, how far it reaches and what it takes, among
/// those all three were measured of where there are any, under no state of its own. A move
/// that needs more never stands for one made with less: what a move could have been is only
/// what could be paid for. `None` where the catalog has no such move. Worked out only for what
/// nothing else reads, so going over the catalog once for each of its moves is no cost a tick
/// pays.
fn typical_of(
    catalog: &MoveCatalog,
    kind: Commitment,
    in_the_air: bool,
    most_need: i32,
    tables: &CatalogTables,
) -> Option<ThreatMove> {
    let moves = catalog.moves();
    let candidate = |listed: &ListedMove| {
        let attack = catalog.attack_of(&moves[listed.index])?;
        (listed.need_of_its_state <= most_need).then(|| (threat_of(attack, catalog), attack.known.damage))
    };
    typical_among(|| tables.moves_of_kind(kind, in_the_air).filter_map(candidate))
}

/// The move nearest the middle of those `candidates` gives, each with whether its damage is
/// known, as [`typical_of`] tells it.
fn typical_among<Candidates: Iterator<Item = (ThreatMove, bool)>>(
    candidates: impl Fn() -> Candidates,
) -> Option<ThreatMove> {
    let all_measured = |(threat, damage_known): (ThreatMove, bool)| threat.measured && damage_known;
    let any_measured = candidates().any(all_measured);
    let pool = || {
        candidates()
            .filter(move |candidate| !any_measured || all_measured(*candidate))
            .map(|(threat, _)| threat)
    };
    // How far from the middle one is: in each of the three, how many more of the others lie on
    // one side of it than on the other.
    let off_the_middle = |threat: &ThreatMove| {
        let mut below = [0i32; 3];
        let mut above = [0i32; 3];
        let measures = |threat: &ThreatMove| [threat.startup, threat.reach, threat.damage];
        let own = measures(threat);
        for other in pool() {
            for (part, value) in measures(&other).into_iter().enumerate() {
                below[part] += (value < own[part]) as i32;
                above[part] += (value > own[part]) as i32;
            }
        }
        (0..own.len())
            .map(|part| (below[part] - above[part]).abs())
            .sum::<i32>()
    };
    // It stands for no move of its own: not taken for the move it is like.
    pool().min_by_key(off_the_middle).map(|threat| ThreatMove {
        state: unknown_threat().state,
        measured: false,
        ..threat
    })
}

/// What a move seen, `identity`, needs of power as its catalog says: `None` where the catalog
/// has no move of its state, or it is something that flew out of no move known.
#[cfg(test)]
fn catalog_need(catalog: &MoveCatalog, identity: MoveKey) -> Option<i32> {
    catalog
        .moves()
        .iter()
        .filter(|profile| profile.state == identity.state && identity.state != MoveKey::NO_STATE)
        .map(|profile| power_asked(catalog, profile))
        .min()
}

/// Puts `member` in `members`, of which `count` are held, and says how many are held after: once
/// there is no more room, it is put with the one held most like it.
fn keep(members: &mut [Member; MOST_GROUPED], count: usize, member: Member) -> usize {
    if count < MOST_GROUPED {
        members[count] = member;
        return count + 1;
    }
    let along = member.along();
    let unlike = |held: &Member| -> i64 {
        held.along()
            .iter()
            .zip(along)
            .map(|(held, other)| (held - other).abs())
            .sum()
    };
    if let Some(nearest) = members
        .iter_mut()
        .filter(|held| !held.priced_alone)
        .min_by_key(|held| unlike(held))
    {
        nearest.mass += member.mass;
    }
    count
}

/// `numerator / denominator`, in 32 bits where both fit them and `denominator` is positive, as
/// a group's middle and its mass mostly do: a 64-bit division is a call on a 32-bit processor,
/// and in WebAssembly there. In range the two give the same, both rounding toward zero.
fn divided(numerator: i64, denominator: i64) -> i64 {
    match (i32::try_from(numerator), i32::try_from(denominator)) {
        (Ok(numerator), Ok(denominator)) if denominator > 0 => (numerator / denominator) as i64,
        _ => numerator / denominator,
    }
}

/// The moves standing for a kind, of `members`: those seen most, each as itself, and groups of
/// the rest, their weights put in [`WHOLE_KIND`].
fn stand_ins_of(members: &[Member]) -> KindStandIns {
    let mut stand_ins = KindStandIns::default();
    let total: i64 = members.iter().map(|member| member.mass).sum();
    if total == 0 {
        return stand_ins;
    }
    let weight = |mass: i64| (mass * WHOLE_KIND as i64 / total).clamp(1, WHOLE_KIND as i64) as u16;
    for member in members.iter().filter(|member| member.priced_alone) {
        stand_ins.push(StandIn::of(&member.threat, weight(member.mass)));
    }
    let groups = MOVES_A_KIND - stand_ins.count as usize;
    let grouped = |member: &&Member| !member.priced_alone;
    if members.iter().filter(grouped).count() == 0 {
        return settled(stand_ins);
    }
    // How far the moves grouped go along each of start-up, reach and damage.
    let mut least = [i64::MAX; 3];
    let mut most = [i64::MIN; 3];
    for member in members.iter().filter(grouped) {
        for (axis, value) in member.along().into_iter().enumerate() {
            least[axis] = least[axis].min(value);
            most[axis] = most[axis].max(value);
        }
    }
    let spread = [0, 1, 2].map(|axis| (most[axis] - least[axis]).max(1));
    // Every distance asked is between two moves grouped, or a move and a group's middle, which
    // lies among them: along each it is at most `spread`. So it is divided in 32 bits wherever
    // `spread` times `SPREAD` fits them, which it does for any moves a catalog holds; a 64-bit
    // division is a call on a 32-bit processor, and in WebAssembly there.
    let narrow = spread.iter().all(|spread| *spread <= MOST_SPREAD_IN_32_BITS);
    let narrow_spread = spread.map(|spread| spread.min(MOST_SPREAD_IN_32_BITS) as i32);
    let apart = |one: [i64; 3], other: [i64; 3]| -> i64 {
        if narrow {
            (0..3)
                .map(|axis| ((one[axis] - other[axis]).abs() as i32 * SPREAD as i32 / narrow_spread[axis]) as i64)
                .sum()
        } else {
            (0..3)
                .map(|axis| (one[axis] - other[axis]).abs() * SPREAD / spread[axis])
                .sum()
        }
    };
    // The first group is around the move that weighs most; each next around the move farthest
    // from those already chosen, while one is apart from them at all. How far each move is from
    // the nearest seed is kept as the seeds are chosen, so that no distance is reckoned twice: a
    // distance is a division for each of the three, and a division of 64 bits is a call on a
    // 32-bit phone. Each is at most [`SPREAD`] along each, the moves grouped lying within
    // `spread` of each other.
    let mut seeds = [0usize; MOVES_A_KIND];
    let mut seed_count = 0;
    let heaviest = members
        .iter()
        .enumerate()
        .filter(|(_, member)| grouped(member))
        .min_by_key(|(place, member)| (std::cmp::Reverse(member.mass), *place));
    if let Some((place, _)) = heaviest {
        seeds[0] = place;
        seed_count = 1;
    }
    let mut nearest_seed = [0i32; MOST_GROUPED];
    let nearer = |seed: usize, nearest_seed: &mut [i32; MOST_GROUPED], first: bool| {
        for (place, member) in members.iter().enumerate().filter(|(_, member)| grouped(member)) {
            let distance = apart(members[seed].along(), member.along()) as i32;
            nearest_seed[place] = if first {
                distance
            } else {
                nearest_seed[place].min(distance)
            };
        }
    };
    if seed_count > 0 {
        nearer(seeds[0], &mut nearest_seed, true);
    }
    while seed_count < groups {
        let farthest = members
            .iter()
            .enumerate()
            .filter(|(_, member)| grouped(member))
            .map(|(place, _)| (place, if seed_count > 0 { nearest_seed[place] } else { 0 }))
            .min_by_key(|(place, distance)| (std::cmp::Reverse(*distance), *place));
        match farthest {
            Some((place, distance)) if distance > 0 => {
                seeds[seed_count] = place;
                seed_count += 1;
                nearer(place, &mut nearest_seed, false);
            }
            _ => break,
        }
    }
    // Each move goes with the seed nearest it; each group weighs what its moves do, and is
    // stood for by its move nearest the middle of the group, weighed by mass. Which group each
    // move goes with is told once.
    let group_of = |member: &Member| {
        (0..seed_count)
            .min_by_key(|group| (apart(members[seeds[*group]].along(), member.along()), *group))
            .unwrap_or(0)
    };
    let mut groups_of = [0u8; MOST_GROUPED];
    let mut masses = [0i64; MOVES_A_KIND];
    let mut sums = [[0i64; 3]; MOVES_A_KIND];
    for (place, member) in members.iter().enumerate().filter(|(_, member)| grouped(member)) {
        let group = group_of(member);
        groups_of[place] = group as u8;
        masses[group] += member.mass;
        for (axis, value) in member.along().into_iter().enumerate() {
            sums[group][axis] += value * member.mass;
        }
    }
    for group in 0..seed_count {
        let middle = sums[group].map(|sum| divided(sum, masses[group].max(1)));
        let stood_for_by = members
            .iter()
            .enumerate()
            .filter(|(place, member)| grouped(member) && groups_of[*place] as usize == group)
            .min_by_key(|(place, member)| (apart(member.along(), middle), std::cmp::Reverse(member.mass), *place));
        if let Some((_, member)) = stood_for_by {
            stand_ins.push(StandIn::of(&member.threat, weight(masses[group])));
        }
    }
    settled(stand_ins)
}

/// `stand_ins` with weights that add up to [`WHOLE_KIND`] exactly: what rounding left over goes
/// to the one that weighs most.
fn settled(mut stand_ins: KindStandIns) -> KindStandIns {
    let count = stand_ins.count as usize;
    if count == 0 {
        return stand_ins;
    }
    let sum: i32 = stand_ins.moves[..count]
        .iter()
        .map(|stand_in| stand_in.weight as i32)
        .sum();
    let heaviest = (0..count)
        .max_by_key(|place| (stand_ins.moves[*place].weight, std::cmp::Reverse(*place)))
        .unwrap_or(0);
    let weight = &mut stand_ins.moves[heaviest].weight;
    *weight = (*weight as i32 + WHOLE_KIND - sum).clamp(1, WHOLE_KIND) as u16;
    stand_ins
}

impl ExpectedMoves {
    /// Folds what it holds into numbers, for telling two computer players apart.
    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.ready as u32 | (self.from.aloft as u32) << 1);
        self.from.enemy.fold(&mut fold);
        fold(self.from.recorded);
        fold(self.from.sightings);
        fold(self.from.power_from as u32);
        fold(self.from.power_to as u32);
        for kind in &self.kinds {
            for stand_in in kind.known() {
                fold(stand_in.state as u32);
                fold(stand_in.weight as u32 | (stand_in.damage as u16 as u32) << 16);
                fold(stand_in.startup as u16 as u32 | (stand_in.reach as u16 as u32) << 16);
            }
        }
    }
}

#[cfg(test)]
#[allow(dead_code)]
mod reference_form;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_character::{
        catalog, catalog_with_a_cancel, catalog_with_a_low_kick, catalog_with_a_shot, catalog_with_a_sister,
        catalog_with_a_sweep, catalog_with_an_air_kick, catalog_with_an_air_kick_and_motion,
        catalog_with_button_motions, catalog_with_presses_together,
    };
    use crate::CharacterBrief;

    /// The test characters' catalogs, and one with no move.
    fn catalogs() -> Vec<MoveCatalog> {
        vec![
            MoveCatalog::empty(),
            catalog(),
            catalog_with_a_sister(),
            catalog_with_a_cancel(),
            catalog_with_presses_together(),
            catalog_with_button_motions(),
            catalog_with_an_air_kick_and_motion(),
            catalog_with_an_air_kick(),
            catalog_with_a_low_kick(),
            catalog_with_a_sweep(),
            catalog_with_a_shot(),
        ]
    }

    /// A working out reads the tables its character's brief was made with: they are the ones
    /// the reference form makes of the catalog on every working out, and what is worked out of
    /// them is what the reference form's working out comes to, whatever the bar shows and
    /// whatever was seen begun. Going over the moves of each kind as the tables list them comes to
    /// what going over every move of the catalog, as the reference form does, comes to.
    #[test]
    fn a_division_in_32_bits_gives_what_one_in_64_does() {
        let edges = [i32::MIN as i64, i32::MAX as i64];
        let numerators = (edges.into_iter()).flat_map(|edge| [edge - 1, edge, edge + 1]).chain([
            -1_000_007,
            -7,
            -1,
            0,
            1,
            7,
            1_000_007,
            i64::MIN,
            i64::MAX,
        ]);
        for numerator in numerators {
            let denominators =
                (edges.into_iter())
                    .flat_map(|edge| [edge - 1, edge, edge + 1])
                    .chain([-7, -1, 1, 2, 7, 1 << 20]);
            for denominator in denominators.filter(|denominator| !(numerator == i64::MIN && *denominator == -1)) {
                assert_eq!(
                    divided(numerator, denominator),
                    numerator / denominator,
                    "{numerator} / {denominator}"
                );
            }
        }
    }

    #[test]
    fn the_tables_made_with_a_brief_say_what_going_over_the_catalog_says() {
        let mut compared = 0;
        for catalog in catalogs() {
            let brief = CharacterBrief::of(&catalog);
            let tables = &brief.tables;
            assert_eq!(*tables, CatalogTables::of(&catalog));
            let moves = catalog.moves();
            // Every state a move goes into, and one none does.
            let states = moves
                .iter()
                .map(|profile| profile.state)
                .chain([MoveKey::NO_STATE, 9_999]);
            for state in states {
                for need in [0, 1_000] {
                    assert_eq!(
                        tables.of_state(state, need),
                        least_need(&catalog, state, need),
                        "state {state}"
                    );
                }
                let identity = MoveKey::of_body(state, state);
                assert_eq!(
                    tables.catalog_need(identity),
                    catalog_need(&catalog, identity),
                    "state {state}"
                );
                compared += 1;
            }
            for kind in KINDS {
                for in_the_air in [false, true] {
                    let mut states_met = Vec::new();
                    let mut listed = tables.moves_of_kind(kind, in_the_air);
                    for (index, profile) in moves.iter().enumerate() {
                        let Some(need) = of_the_kind(&catalog, profile, kind, in_the_air) else {
                            continue;
                        };
                        let first_of_its_state = !states_met.contains(&profile.state);
                        states_met.push(profile.state);
                        let expected = ListedMove {
                            index,
                            need,
                            need_of_its_state: least_need(&catalog, profile.state, need),
                            first_of_its_state,
                        };
                        assert_eq!(listed.next(), Some(&expected), "{kind:?}, in the air {in_the_air}");
                        compared += 1;
                    }
                    assert_eq!(listed.next(), None, "no other move of the kind");
                }
            }
        }
        assert!(compared > 100, "{compared} compared");
    }
}
