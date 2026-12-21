//! `expected_moves.rs` in a reference form, kept whole under `cfg(test)` as what the working
//! out is compared with: every move standing for every kind, and all it was worked out from,
//! must come to what the reference form's working out comes to. Only the comparisons at the end
//! are added. The reference form's own description of the file follows.
//!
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
/// How many states of a catalog a working out keeps what it found of on the stack: what one
/// state's ways ask of the bar, and which states a kind met already. More than the stock
/// character has, and few enough that the stack it takes stays on a few cache lines; past it, a
/// state is looked up in the catalog as it is met, to the same end.
const MOST_STATES_TABLED: usize = 64;
/// How many moves of a catalog a working out keeps on the stack what kind each is of
/// ([`KindOfMove`]); past it, a move is read in the catalog as it is met, to the same end.
const MOST_MOVES_TABLED: usize = 256;
/// How many moves of a kind a typical move is chosen among by their places on the stack
/// ([`typical_of`]); past it the catalog is gone over again for each, to the same end.
const MOST_TYPICAL_CANDIDATES: usize = 64;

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
        let tables = CatalogTables::of(inputs.catalog);
        for (place, kind) in KINDS.into_iter().enumerate() {
            let in_the_air = kind == Commitment::Jump || (kind == Commitment::Ranged && inputs.aloft);
            expected.kinds[place] = expected.work_out_kind(inputs, kind, in_the_air, level, &tables, &mut members);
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
        for (index, profile) in catalog.moves().iter().enumerate() {
            if let Some(need) = tables.of_the_kind(catalog, index, kind, in_the_air) {
                self.needs(inputs, tables.of_state(catalog, profile.state, need));
            }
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
            let need = catalog_need(catalog, identity);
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
        // The moves of the kind not seen, one for each state.
        let mut states_met = StatesMet::default();
        for (index, profile) in catalog.moves().iter().enumerate() {
            let Some(need) = unseen_need(catalog, tables, index, kind, in_the_air, &sample) else {
                continue;
            };
            let first = states_met.first_meeting(profile.state);
            if !first.unwrap_or_else(|| is_first_of_its_state(catalog, tables, index, kind, in_the_air, &sample)) {
                continue;
            }
            let Some(attack) = catalog.attack_of(profile) else {
                continue;
            };
            let need = tables.of_state(catalog, profile.state, need);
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
}

impl Shares {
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
        };
        let nothing_seen = Sample::default();
        let mut newly_unseen = 0;
        let mut states_met = StatesMet::default();
        for (index, profile) in catalog.moves().iter().enumerate() {
            if tables.of_the_kind(catalog, index, kind, in_the_air).is_none() {
                continue;
            }
            let first = states_met.first_meeting(profile.state);
            if !first.unwrap_or_else(|| is_first_of_its_state(catalog, tables, index, kind, in_the_air, &nothing_seen))
            {
                continue;
            }
            shares.catalog_moves += 1;
            if let Some(need) = unseen_need(catalog, tables, index, kind, in_the_air, sample) {
                shares.pooled_remainder += 1;
                let least = tables.of_state(catalog, profile.state, need);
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
            if shares.is_newly_paid_for(catalog_need(catalog, identity)) {
                shares.newly_pooled += shares.pooled_of_seen(sample, place);
                shares.newly_paid_for += 1;
            }
        }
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
        let pooled = self.pooled_unseen / self.pooled_remainder.max(1);
        let evidenced = self.level_unseen / self.level_remainder.max(1);
        self.posterior(evidenced, self.prior(pooled, self.is_newly_paid_for(Some(need))))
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
    let least = |ways: &mut dyn Iterator<Item = &MoveWay>| ways.map(|way| way.least_power).min();
    least(&mut ways.iter().filter(from_control))
        .or_else(|| least(&mut ways.iter()))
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
        && (catalog.moves().iter().enumerate()).any(|(index, profile)| {
            profile.state == identity.state && tables.of_the_kind(catalog, index, kind, in_the_air).is_some()
        })
}

/// What `profile` needs of power, when it is a move of `kind` made from the air or not as
/// `in_the_air` says, that can be made from standing free and that `sample` didn't show.
fn unseen_need(
    catalog: &MoveCatalog,
    tables: &CatalogTables,
    index: usize,
    kind: Commitment,
    in_the_air: bool,
    sample: &Sample,
) -> Option<i32> {
    let state = catalog.moves()[index].state;
    let seen = sample.identities[..sample.count]
        .iter()
        .any(|identity| identity.state == state);
    tables.of_the_kind(catalog, index, kind, in_the_air).filter(|_| !seen)
}

/// Whether the catalog's move at `index` is the first of its state to be one of `kind` not
/// seen: a state many buttons lead to is one move.
fn is_first_of_its_state(
    catalog: &MoveCatalog,
    tables: &CatalogTables,
    index: usize,
    kind: Commitment,
    in_the_air: bool,
    sample: &Sample,
) -> bool {
    let moves = catalog.moves();
    let state = moves[index].state;
    !(moves[..index].iter().enumerate()).any(|(other, profile)| {
        profile.state == state && unseen_need(catalog, tables, other, kind, in_the_air, sample).is_some()
    })
}

/// The least power any of the catalog's ways into `state` that start from standing free need,
/// `need` being one of them.
fn least_need(catalog: &MoveCatalog, state: i32, need: i32) -> i32 {
    catalog
        .moves()
        .iter()
        .filter(|profile| profile.state == state && starts_from_control(catalog, profile))
        .map(|profile| power_asked(catalog, profile))
        .min()
        .unwrap_or(need)
}

/// What a working out reads of a catalog, gone over once: what [`least_need`] says of each
/// state, the least power the ways into it that start from standing free ask, and what
/// [`of_the_kind`] says of each move. A working out reads them for many moves of many kinds,
/// each of which would go over the whole catalog, or a move's ways, again.
struct CatalogTables {
    states: [i32; MOST_STATES_TABLED],
    needs: [i32; MOST_STATES_TABLED],
    count: usize,
    /// Every state with a way from standing free is held: one not held has none.
    whole: bool,
    /// What kind each of the catalog's first moves is of, by its place.
    kinds: [Option<KindOfMove>; MOST_MOVES_TABLED],
}

/// The kind a move of the catalog stands for: the commitment it is filed as, whether it is
/// made in the air, and what it needs of power ([`of_the_kind`]).
#[derive(Clone, Copy)]
struct KindOfMove {
    kind: Commitment,
    in_the_air: bool,
    need: i32,
}

impl CatalogTables {
    fn of(catalog: &MoveCatalog) -> Self {
        let mut tables = Self {
            states: [0; MOST_STATES_TABLED],
            needs: [0; MOST_STATES_TABLED],
            count: 0,
            whole: true,
            kinds: [None; MOST_MOVES_TABLED],
        };
        for (index, profile) in catalog.moves().iter().enumerate() {
            if !starts_from_control(catalog, profile) {
                continue;
            }
            let asked = power_asked(catalog, profile);
            if let Some(kind) = tables.kinds.get_mut(index) {
                *kind = (catalog.attack_of(profile))
                    .filter(|_| profile.role.attacks())
                    .map(|attack| KindOfMove {
                        kind: filed(profile, attack),
                        in_the_air: profile.stance == Stance::Air,
                        need: asked,
                    });
            }
            match tables.place_of(profile.state) {
                Some(place) => tables.needs[place] = tables.needs[place].min(asked),
                None if tables.count < MOST_STATES_TABLED => {
                    tables.states[tables.count] = profile.state;
                    tables.needs[tables.count] = asked;
                    tables.count += 1;
                }
                None => tables.whole = false,
            }
        }
        tables
    }

    /// The same as [`of_the_kind`] for the catalog's move at `index`.
    fn of_the_kind(&self, catalog: &MoveCatalog, index: usize, kind: Commitment, in_the_air: bool) -> Option<i32> {
        if index >= MOST_MOVES_TABLED {
            return of_the_kind(catalog, &catalog.moves()[index], kind, in_the_air);
        }
        (self.kinds[index])
            .filter(|move_kind| move_kind.kind == kind && move_kind.in_the_air == in_the_air)
            .map(|move_kind| move_kind.need)
    }

    fn place_of(&self, state: i32) -> Option<usize> {
        self.states[..self.count].iter().position(|held| *held == state)
    }

    /// The same as [`least_need`] for `state`, `need` being one of its ways'.
    fn of_state(&self, catalog: &MoveCatalog, state: i32, need: i32) -> i32 {
        match self.place_of(state) {
            Some(place) => self.needs[place],
            None if self.whole => need,
            None => least_need(catalog, state, need),
        }
    }
}

/// The states a pass over the catalog's moves met a move of a kind in, in the order met: what
/// tells the first of each state, as [`is_first_of_its_state`] would, without going back over
/// the moves before it.
struct StatesMet {
    states: [i32; MOST_STATES_TABLED],
    count: usize,
    /// A state was met that there was no room to hold.
    overflowed: bool,
}

impl Default for StatesMet {
    fn default() -> Self {
        Self {
            states: [0; MOST_STATES_TABLED],
            count: 0,
            overflowed: false,
        }
    }
}

impl StatesMet {
    /// Whether a move of `state`, met now, is the first of its state met, holding it if so:
    /// `None` where that can't be told, a state having been met that wasn't held.
    fn first_meeting(&mut self, state: i32) -> Option<bool> {
        if self.states[..self.count].contains(&state) {
            return Some(false);
        }
        if self.overflowed {
            return None;
        }
        if self.count == MOST_STATES_TABLED {
            self.overflowed = true;
            return None;
        }
        self.states[self.count] = state;
        self.count += 1;
        Some(true)
    }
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
    let of_the_kind = |(index, profile): (usize, &MoveProfile)| {
        let attack = catalog.attack_of(profile)?;
        (tables.of_the_kind(catalog, index, kind, in_the_air))
            .filter(|need| tables.of_state(catalog, profile.state, *need) <= most_need)
            .map(|_| (threat_of(attack, catalog), attack.known.damage))
    };
    // The places of the moves of the kind, gone over once where there is room for them all.
    let moves = catalog.moves();
    let mut held = [0u16; MOST_TYPICAL_CANDIDATES];
    let mut count = 0;
    let mut all_held = true;
    for (place, profile) in moves.iter().enumerate() {
        if of_the_kind((place, profile)).is_none() {
            continue;
        }
        if count == MOST_TYPICAL_CANDIDATES {
            all_held = false;
            break;
        }
        held[count] = place as u16;
        count += 1;
    }
    let held_candidate = |place: &u16| {
        let attack = catalog.attack_of(&moves[*place as usize])?;
        Some((threat_of(attack, catalog), attack.known.damage))
    };
    if all_held {
        typical_among(|| held[..count].iter().filter_map(held_candidate))
    } else {
        typical_among(|| catalog.moves().iter().enumerate().filter_map(of_the_kind))
    }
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
    let apart = |one: [i64; 3], other: [i64; 3]| -> i64 {
        (0..3)
            .map(|axis| (one[axis] - other[axis]).abs() * SPREAD / spread[axis])
            .sum()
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
        let middle = sums[group].map(|sum| sum / masses[group].max(1));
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

/// What is worked out against what the reference form works out, over the test characters'
/// catalogs.
mod compared {
    use super::*;
    use crate::test_character::{
        catalog, catalog_of_text, catalog_with_a_cancel, catalog_with_a_low_kick, catalog_with_a_shot,
        catalog_with_a_sister, catalog_with_a_sweep, catalog_with_an_air_kick, catalog_with_an_air_kick_and_motion,
        catalog_with_button_motions, catalog_with_presses_together, plain_attack_and_action,
    };
    use crate::watched_moves::{ReachSeen, Sighting, WatchedMoves};
    use crate::{CharacterBrief, NO_ACTION_SHOWN};

    /// Three attacks, the second asking for a level of power and the third for two: what the
    /// bar shows changes which of them it pays for. The second has a way in that asks nothing
    /// too, and its state then needs nothing.
    const POWERED_COMMANDS: &str = "\
[Command]
name = \"x\"
command = x
time = 1
[Command]
name = \"y\"
command = y
time = 1
[Command]
name = \"z\"
command = z
time = 1
[Command]
name = \"a\"
command = a
time = 1
[Statedef -1]
[State -1, free]
type = ChangeState
value = 3000
triggerall = command = \"x\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, a level]
type = ChangeState
value = 3001
triggerall = command = \"y\"
triggerall = power >= 1000
trigger1 = statetype = S
trigger1 = ctrl
[State -1, a level free]
type = ChangeState
value = 3001
triggerall = command = \"a\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, two levels]
type = ChangeState
value = 3002
triggerall = command = \"z\"
triggerall = power >= 2000
trigger1 = statetype = S
trigger1 = ctrl
";

    /// A catalog whose attacks ask for power ([`POWERED_COMMANDS`]).
    fn powered() -> MoveCatalog {
        let attacks =
            [(3000, 40), (3001, 90), (3002, 160)].map(|(state, damage)| plain_attack_and_action(state, damage));
        let states: String = attacks.iter().map(|(state, _)| state.as_str()).collect();
        let actions: String = attacks.iter().map(|(_, action)| action.as_str()).collect();
        catalog_of_text(POWERED_COMMANDS, &states, &actions)
    }

    /// A state none of the tests' catalogs has a move into.
    const NO_MOVES_STATE: i32 = 9_999;

    /// The test characters' catalogs, one whose attacks ask for power, and one with no move.
    fn catalogs() -> Vec<MoveCatalog> {
        vec![
            MoveCatalog::empty(),
            powered(),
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

    /// A sighting of the move in `state`, as quick and as hurtful as `step` says.
    fn sighting(state: i32, step: usize, in_the_air: bool) -> Sighting {
        Sighting {
            key: MoveKey::of_body(state, state),
            then_action: NO_ACTION_SHOWN,
            in_the_air,
            seen_at: step as u32,
            startup: Some(3 + step as i16 % 9),
            reach: Some(ReachSeen {
                forward: 40 + 7 * step as i16,
                top: -60,
                bottom: 0,
            }),
            active: Some(2 + step as i16 % 4),
            length: Some(20 + step as i16),
            length_ended_otherwise: false,
            damage_on_hit: (!step.is_multiple_of(3)).then_some(30 + 11 * step as i16),
            damage_guarded: None,
            speed: None,
            met: Default::default(),
        }
    }

    /// Every move standing for every kind, and all it was worked out from, as the reference form
    /// works them out, whatever the bar shows and can hold, in the air or not, with commitments seen of
    /// every kind and with what was watched of the moves or without it.
    #[test]
    fn every_working_out_comes_to_mains() {
        let mut compared = 0;
        for catalog in catalogs() {
            let brief = CharacterBrief::of(&catalog);
            let mut committed = CommitmentsSeen::default();
            let mut watched = WatchedMoves::default();
            for (step, profile) in catalog.moves().iter().enumerate().take(KINDS.len() * 2) {
                let in_the_air = profile.stance == Stance::Air;
                committed.note(CommittedMove {
                    identity: MoveKey::of_body(profile.state, profile.state),
                    kind: KINDS[step % KINDS.len()],
                    in_the_air,
                    power: (step * 700 % 3_500) as u16,
                });
                // And the first move again, as a strike, with more or less on the bar: what was
                // seen of a kind weighs against what wasn't.
                let first = &catalog.moves()[0];
                committed.note(CommittedMove {
                    identity: MoveKey::of_body(first.state, first.state),
                    kind: Commitment::Strike,
                    in_the_air: first.stance == Stance::Air,
                    power: (step * 1_300 % 3_100) as u16,
                });
                // And now and then a move into a state no move of the catalog goes into, as
                // a helper's or a stolen state's.
                if step % 3 == 2 {
                    committed.note(CommittedMove {
                        identity: MoveKey::of_body(NO_MOVES_STATE, NO_MOVES_STATE),
                        kind: KINDS[(step / 3) % KINDS.len()],
                        in_the_air,
                        power: 0,
                    });
                }
                watched.record(&sighting(profile.state, step, in_the_air));
                for watched_moves in [None, Some(&watched)] {
                    for (power, most_power) in (0..=3_000)
                        .step_by(500)
                        .flat_map(|power| [(power, 1_000), (power, 3_000)])
                    {
                        for aloft in [false, true] {
                            let watched_of = WatchedOf {
                                moves: watched_moves,
                                under_way: None,
                                sightings_needed: 1 + step as u8 % 2,
                                my_life_maximum: 1000,
                            };
                            let now = crate::expected_moves::ExpectedInputs {
                                enemy: EnemyIdentity::new(2, 0),
                                catalog: &catalog,
                                committed: &committed,
                                watched: watched_of,
                                aloft,
                                power,
                                most_power,
                            };
                            let on_main = ExpectedInputs {
                                enemy: now.enemy,
                                catalog: &catalog,
                                committed: &committed,
                                watched: watched_of,
                                aloft,
                                power,
                                most_power,
                            };
                            let worked_out = crate::ExpectedMoves::work_out_with(&now, &brief.tables);
                            assert_eq!(
                                format!("{worked_out:?}"),
                                format!("{:?}", ExpectedMoves::work_out(&on_main)),
                                "step {step}, power {power} of {most_power}, aloft {aloft}"
                            );
                            compared += 1;
                        }
                    }
                }
            }
        }
        assert!(compared > 2_000, "{compared} workings out compared");
    }

    /// Moves grouped as the reference form groups them, spread as any catalog's are and so wide that their
    /// distances outgrow 32 bits.
    #[test]
    fn moves_are_grouped_as_main_groups_them() {
        let mut compared = 0;
        for scale in [1, 7, 1_000, 2_000_000, 100_000_000] {
            for count in [1, 3, 5, 9, 20, MOST_GROUPED] {
                let mut now = Vec::new();
                let mut on_main = Vec::new();
                for place in 0..count {
                    let spread = |factor: i64| ((place as i64 * factor) % 17 - 8) * scale;
                    let threat = ThreatMove {
                        startup: spread(5).clamp(i32::MIN as i64, i32::MAX as i64) as i32,
                        reach: spread(3).clamp(i32::MIN as i64, i32::MAX as i64) as i32,
                        damage: spread(11).clamp(i32::MIN as i64, i32::MAX as i64) as i32,
                        ..ThreatMove::default()
                    };
                    let mass = 1 + (place as i64 * 37) % 50;
                    let priced_alone = place < WATCHED_PRICED && count > 2;
                    now.push(crate::expected_moves::Member {
                        threat,
                        mass,
                        priced_alone,
                    });
                    on_main.push(Member {
                        threat,
                        mass,
                        priced_alone,
                    });
                }
                assert_eq!(
                    format!("{:?}", crate::expected_moves::stand_ins_of(&now)),
                    format!("{:?}", stand_ins_of(&on_main)),
                    "{count} moves spread by {scale}"
                );
                compared += 1;
            }
        }
        assert_eq!(compared, 30);
    }
}
