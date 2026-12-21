//! [`CharacterBrief`]: a character's catalog in a few of its own moves and numbers, for weighing
//! what it threatens with before it does.
//!
//! Each move is filed by what it is ([`filed_as`]), not by the role its files give it: a
//! super that fires is ranged, a special that has to be guarded crouching is low.
//!
//! A kind of attack is told by moves the character really has: its quickest, its longest and
//! its heaviest of the kind, each with its own startup, reach and damage. The quickest
//! startup, the longest reach and the most damage put together would be a move that doesn't
//! exist, and a player that fears it guards against nothing.

use mugen_characters::{AttackKind, AttackProfile, JumpArc, MoveCatalog, MoveProfile, MoveRole, Stance};

use crate::commitment::filed_as;
use crate::expected_moves::CatalogTables;
use crate::situation::{UNKNOWN_ATTACK_TICKS, UNKNOWN_RECOVERY_TICKS};
use crate::{Commitment, Divisor, MOTION_FRACTION};

/// What is assumed of an attack whose character's files said nothing of it, in life points.
const UNKNOWN_DAMAGE: i32 = 50;
/// A normal attack that starts within this many ticks is one to poke with.
const QUICK_STARTUP: i32 = 8;
/// How many moves tell a kind of attack: the quickest, the longest and the heaviest.
pub const THREAT_MOVES: usize = 3;
/// How many ticks a jump takes to leave the ground, to bring its player down onto the
/// opponent and to land, for a character whose rehearsal didn't measure them: the stock
/// character leaves the ground in four. How far such a jump goes nobody knows: whoever asks
/// goes by the pace the character's constants give instead.
const TAKE_OFF_TICKS: i32 = 4;
const JUMP_IN_TICKS: i32 = 26;
const JUMP_TICKS: i32 = 40;

/// One move a character threatens with, as its catalog has it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ThreatMove {
    /// The state it runs in, which is what tells two moves apart.
    pub state: i32,
    /// Ticks from beginning it until it can first hit. For an attack made in the air, from
    /// leaving the ground.
    pub startup: i32,
    /// Ticks it can hit for, from then.
    pub active: i32,
    /// Ticks from beginning it until its player is free again.
    pub duration: i32,
    /// How far forward of where its player began it the farthest of what it hits with gets,
    /// in game units, and the nearest: past 0 for something sent out that starts away from
    /// its player.
    pub reach: i32,
    pub nearest: i32,
    /// How much nearer than [`reach`](Self::reach) it reaches on the first tick it can hit,
    /// in game units: what only gets there later in its active ticks, as a strike that
    /// carries its player does. 0 for what reaches as far at once, and for what is fired.
    /// Kept small, as [`speed`](Self::speed) is, so that a threat takes no more room.
    pub sweep: i16,
    /// In life points.
    pub damage: i32,
    pub guard_damage: i32,
    /// How fast what it fires goes forward, in sixteenths of a game unit a tick. 0 for what
    /// stays where it starts, and for what isn't fired.
    pub speed: i16,
    /// Whether a guard standing stops it, one crouching, and one in the air.
    pub stopped_standing: bool,
    pub stopped_crouching: bool,
    pub stopped_in_the_air: bool,
    /// Its timing and reach were measured or read, not stood in for.
    pub measured: bool,
}

/// The moves that tell one kind of attack of a character. Only the first `count` are moves.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ThreatMoves {
    pub moves: [ThreatMove; THREAT_MOVES],
    pub count: u8,
}

impl ThreatMoves {
    /// A kind told by one move.
    pub fn one(threat: ThreatMove) -> Self {
        let mut moves = [ThreatMove::default(); THREAT_MOVES];
        moves[0] = threat;
        Self { moves, count: 1 }
    }

    pub fn known(&self) -> &[ThreatMove] {
        &self.moves[..self.count as usize]
    }

    /// Whether every move of the kind was measured or read.
    pub fn measured(&self) -> bool {
        self.count > 0 && self.known().iter().all(|threat| threat.measured)
    }

    /// Takes `threat` in when it is quicker, longer or heavier than what is kept in that
    /// place: the places are the quickest, the longest and the heaviest, in that order.
    fn take_in(&mut self, threat: ThreatMove, first: bool) {
        let [quickest, longest, heaviest] = &mut self.moves;
        if first || threat.startup < quickest.startup {
            *quickest = threat;
        }
        if first || threat.reach > longest.reach {
            *longest = threat;
        }
        if first || threat.damage > heaviest.damage {
            *heaviest = threat;
        }
    }

    /// Leaves each move in once: one move may be the quickest and the heaviest.
    fn settle(&mut self, any: bool) {
        if !any {
            return;
        }
        let [quickest, longest, heaviest] = self.moves;
        self.moves = [quickest; THREAT_MOVES];
        self.count = 1;
        for other in [longest, heaviest] {
            if !self.known().iter().any(|kept| kept.state == other.state) {
                self.moves[self.count as usize] = other;
                self.count += 1;
            }
        }
    }
}

/// How a character jumps, for whoever weighs jumping against what the other side does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct JumpBrief {
    /// Ticks from asking for a jump until its player is in the air.
    pub take_off_ticks: i32,
    /// Ticks from leaving the ground until it is on its way down.
    pub rise_ticks: i32,
    /// Ticks in the air.
    pub air_ticks: i32,
    /// How far forward a jump forward carries its player, in game units. 0 when that wasn't
    /// measured.
    pub travel: i32,
    /// How high its player's feet get, in game units. 0 when that wasn't measured.
    pub peak_height: i32,
    pub measured: bool,
    /// The ticks in the air, got ready to divide by.
    in_the_air: Divisor,
}

impl Default for JumpBrief {
    fn default() -> Self {
        Self::UNMEASURED
    }
}

impl JumpBrief {
    /// The jump of a character whose rehearsal didn't measure one.
    const UNMEASURED: Self = Self {
        take_off_ticks: TAKE_OFF_TICKS,
        rise_ticks: JUMP_IN_TICKS - TAKE_OFF_TICKS,
        air_ticks: JUMP_TICKS,
        travel: 0,
        peak_height: 0,
        measured: false,
        in_the_air: Divisor::of(JUMP_TICKS),
    };

    fn of(arc: Option<JumpArc>) -> Self {
        match arc {
            Some(arc) if arc.air_ticks > 0 => Self {
                take_off_ticks: arc.take_off_ticks,
                rise_ticks: arc.rise_ticks,
                air_ticks: arc.air_ticks,
                travel: arc.travel,
                peak_height: arc.peak_height,
                measured: true,
                in_the_air: Divisor::of(arc.air_ticks),
            },
            _ => Self::default(),
        }
    }

    /// How far forward the jump has carried its player `ticks` after leaving the ground.
    pub fn travel_by(&self, ticks: i32) -> i32 {
        self.in_the_air.divide(self.travel * ticks.clamp(0, self.air_ticks))
    }
}

/// A character's catalog in a few of its moves and numbers.
///
/// What every tick reads, the digest and how far the quick attacks reach, comes first and
/// stays together, as written: a computer player looks at them on ticks it decides nothing
/// on, when the rest of the brief, which is most of it, needn't be brought in.
#[derive(Clone, PartialEq, Eq, Debug)]
#[repr(C)]
pub struct CharacterBrief {
    /// The catalog these were worked out from.
    pub digest: u64,
    /// How far forward its quick attacks on the ground reach.
    pub useful_reach: i32,
    /// Which commitments the character has a move for. Guarding and jumping need none.
    pub can: [bool; Commitment::COUNT],
    pub strike: ThreatMoves,
    pub low: ThreatMoves,
    /// Its attacks in the air, each as it comes down on someone from a jump forward: later by
    /// the jump's rise, and farther by what the jump carries.
    pub air: ThreatMoves,
    /// The same attacks as they are made by a character that stays in the air: from where
    /// it is.
    pub aloft: ThreatMoves,
    pub ranged: ThreatMoves,
    pub throw: ThreatMoves,
    /// What an attack of its takes when nothing says what that one does: the mean of those
    /// that are known, in life points.
    pub usual_damage: i32,
    pub jump: JumpBrief,
    /// How fast it walks back, in sixteenths of a game unit a tick, as a number above 0.
    /// `None` when that wasn't measured.
    pub walk_back: Option<i32>,
    /// How fast it walks forward, as `walk_back` is; 0 when that wasn't measured. In the end
    /// padding: the brief is no bigger.
    pub walk_forward: i32,
    /// What working out the moves it is expected to begin reads of its catalog, made once
    /// here rather than on every working out. Last: read only then.
    pub(crate) tables: CatalogTables,
}

impl Default for CharacterBrief {
    fn default() -> Self {
        Self::OF_NO_CATALOG
    }
}

/// The brief a record of an enemy not met yet is weighed with, which knows of nothing: lent by
/// reference where no character's is.
pub(crate) static NO_BRIEF: CharacterBrief = CharacterBrief::OF_NO_CATALOG;

impl CharacterBrief {
    /// The brief of no catalog: of nothing, not even of the moves every character is taken to
    /// have, which [`of`](Self::of) gives even an empty catalog.
    const OF_NO_CATALOG: Self = Self {
        digest: 0,
        useful_reach: 0,
        can: [false; Commitment::COUNT],
        strike: NO_THREATS,
        low: NO_THREATS,
        air: NO_THREATS,
        aloft: NO_THREATS,
        ranged: NO_THREATS,
        throw: NO_THREATS,
        usual_damage: 0,
        jump: JumpBrief::UNMEASURED,
        walk_back: None,
        walk_forward: 0,
        tables: CatalogTables::OF_NO_CATALOG,
    };

    /// The brief of `catalog`. A character with no catalog is taken to strike and jump.
    pub fn of(catalog: &MoveCatalog) -> Self {
        let mobility = catalog.mobility();
        let mut brief = Self {
            digest: catalog.digest(),
            jump: JumpBrief::of(mobility.jump_forward),
            walk_back: mobility.walk_back.map(i32::abs).filter(|speed| *speed > 0),
            walk_forward: mobility.walk_forward.map_or(0, i32::abs),
            usual_damage: UNKNOWN_DAMAGE,
            tables: CatalogTables::of(catalog),
            ..Self::default()
        };
        brief.can[Commitment::Nothing.index()] = true;
        brief.can[Commitment::Guard.index()] = true;
        brief.can[Commitment::Jump.index()] = true;
        brief.can[Commitment::Strike.index()] = true;
        let mut seen = [false; Commitment::COUNT];
        let mut air_seen = false;
        let (mut damage_known, mut damages) = (0, 0);
        for profile in catalog
            .moves()
            .iter()
            .filter(|profile| starts_from_control(catalog, profile))
        {
            let Some(attack) = catalog.attack_of(profile) else {
                continue;
            };
            if attack.known.damage {
                damage_known += attack.damage;
                damages += 1;
            }
            if !profile.role.attacks() {
                continue;
            }
            let threat = threat_of(attack, catalog);
            let (threats, commitment) = match filed(profile, attack) {
                Commitment::Low => (&mut brief.low, Commitment::Low),
                Commitment::Ranged => (&mut brief.ranged, Commitment::Ranged),
                Commitment::Throw => (&mut brief.throw, Commitment::Throw),
                Commitment::Jump => {
                    brief.aloft.take_in(threat, !air_seen);
                    brief.air.take_in(from_a_jump(threat, &brief.jump), !air_seen);
                    air_seen = true;
                    continue;
                }
                _ => (&mut brief.strike, Commitment::Strike),
            };
            threats.take_in(threat, !seen[commitment.index()]);
            seen[commitment.index()] = true;
            brief.can[commitment.index()] = true;
            let quick = attack.startup <= QUICK_STARTUP && profile.stance != Stance::Air;
            let normal = matches!(profile.role, MoveRole::Poke | MoveRole::Heavy | MoveRole::Low);
            if quick && normal {
                brief.useful_reach = brief.useful_reach.max(attack.reach.front);
            }
        }
        if damages > 0 {
            brief.usual_damage = damage_known / damages;
        }
        brief.strike.settle(seen[Commitment::Strike.index()]);
        brief.low.settle(seen[Commitment::Low.index()]);
        brief.ranged.settle(seen[Commitment::Ranged.index()]);
        brief.throw.settle(seen[Commitment::Throw.index()]);
        brief.air.settle(air_seen);
        brief.aloft.settle(air_seen);
        // Every character strikes and jumps in, whatever its files told.
        if !seen[Commitment::Strike.index()] {
            brief.strike = ThreatMoves::one(unknown_threat());
        }
        if !air_seen {
            brief.air = ThreatMoves::one(from_a_jump(unknown_threat(), &brief.jump));
            brief.aloft = ThreatMoves::one(unknown_threat());
        }
        brief
    }

    /// What something of the character's seen flying is like: the heaviest of its ranged
    /// moves, or, when its files told of none, an attack nothing is known of. Helpers and
    /// states the catalog couldn't follow fire things too.
    pub fn seen_flying(&self) -> ThreatMove {
        let heaviest = self.ranged.known().iter().max_by_key(|threat| threat.damage);
        heaviest.copied().unwrap_or_else(unknown_threat)
    }

    /// The farthest an attack of the character made from the floor surely reaches, in game
    /// units: of those whose timing and reach were measured or read. A move of unknown reach
    /// is no sure way to reach anyone. 0 for a character with none.
    pub fn surest_reach(&self) -> i32 {
        [&self.strike, &self.low, &self.throw, &self.ranged]
            .into_iter()
            .flat_map(ThreatMoves::known)
            .filter(|threat| threat.measured)
            .map(|threat| threat.reach)
            .max()
            .unwrap_or(0)
    }

    /// The moves that tell what `commitment` threatens with. None, for one that hits nothing.
    pub fn threats_of(&self, commitment: Commitment) -> &ThreatMoves {
        match commitment {
            Commitment::Strike => &self.strike,
            Commitment::Low => &self.low,
            Commitment::Jump => &self.air,
            Commitment::Ranged => &self.ranged,
            Commitment::Throw => &self.throw,
            Commitment::Nothing | Commitment::Guard => &NO_THREATS,
        }
    }
}

const NO_THREATS: ThreatMoves = ThreatMoves {
    moves: [ThreatMove {
        state: 0,
        startup: 0,
        active: 0,
        duration: 0,
        reach: 0,
        nearest: 0,
        sweep: 0,
        damage: 0,
        guard_damage: 0,
        speed: 0,
        stopped_standing: false,
        stopped_crouching: false,
        stopped_in_the_air: false,
        measured: false,
    }; THREAT_MOVES],
    count: 0,
};

/// What `profile`, whose state hits as `attack` says, is filed as ([`filed_as`]): a move made in
/// the air comes down from a jump, unless what it does is fire or throw.
pub fn filed(profile: &MoveProfile, attack: &AttackProfile) -> Commitment {
    filed_as(attack.kind, attack.must_be_guarded_low(), profile.stance == Stance::Air)
}

/// An attack nothing is known of: it hits at once, where its player stands, for what attacks
/// are assumed to take, for as long as an attack nothing is known of hits and its player is
/// then held as long as such an attack's recovery; any guard stops it. Never one that lasts
/// no time: what can't be read is uncertain, not harmless.
pub(crate) fn unknown_threat() -> ThreatMove {
    ThreatMove {
        damage: UNKNOWN_DAMAGE,
        active: UNKNOWN_ATTACK_TICKS,
        duration: UNKNOWN_ATTACK_TICKS + UNKNOWN_RECOVERY_TICKS,
        stopped_standing: true,
        stopped_crouching: true,
        stopped_in_the_air: true,
        ..ThreatMove::default()
    }
}

/// `attack`, of `catalog`, as a threat.
pub fn threat_of(attack: &AttackProfile, catalog: &MoveCatalog) -> ThreatMove {
    let fired = attack.kind == AttackKind::Projectile;
    ThreatMove {
        state: attack.state,
        startup: attack.startup,
        active: if fired {
            sent_lasts(attack, catalog)
        } else {
            attack.active
        },
        duration: attack.duration,
        reach: attack.farthest_front.max(attack.reach.front),
        nearest: if fired { attack.reach.back.max(0) } else { 0 },
        sweep: if fired {
            0
        } else {
            (attack.farthest_front - attack.reach.front).clamp(0, i16::MAX as i32) as i16
        },
        damage: if attack.known.damage {
            attack.damage
        } else {
            UNKNOWN_DAMAGE
        },
        guard_damage: attack.guard_damage,
        speed: if fired {
            attack.projectile_speed.clamp(0, i16::MAX as i32) as i16
        } else {
            0
        },
        stopped_standing: attack.guarded_by.standing,
        stopped_crouching: attack.guarded_by.crouching,
        stopped_in_the_air: attack.guarded_by.air,
        measured: attack.known.startup && attack.known.reach,
    }
}

/// For how many ticks what `attack` sends out can hit, from the first: as its rehearsal saw what
/// it sent, when that was seen. A file says how long a state that fires hits, which isn't how
/// long what it fired stays: a shot placed where it bursts may stay many times that. Where
/// nothing was seen, it is taken to stay until its maker is free of the move that sent it,
/// and never to be gone sooner than the files say.
pub fn sent_lasts(attack: &AttackProfile, catalog: &MoveCatalog) -> i32 {
    let seen = catalog
        .measurements()
        .attack_in_state(attack.state)
        .and_then(|measured| measured.sent);
    match seen {
        Some(span) => span.ticks(),
        None => (attack.duration - attack.startup).max(attack.active),
    }
}

/// An attack made in the air as it comes down on someone from a jump forward: it goes in on
/// the way down, so it lands later by the jump's rise and farther by what the jump has
/// carried its player by then.
pub(crate) fn from_a_jump(threat: ThreatMove, jump: &JumpBrief) -> ThreatMove {
    let lands = jump.rise_ticks + threat.startup;
    ThreatMove {
        startup: lands,
        duration: jump.air_ticks.max(lands),
        reach: threat.reach + jump.travel_by(lands),
        measured: threat.measured && jump.measured,
        ..threat
    }
}

/// How many ticks something that goes `speed` sixteenths of a game unit a tick takes to go
/// `distance` game units. `None` for what doesn't go forward.
pub fn ticks_to_travel(distance: i32, speed: i32) -> Option<i32> {
    (speed > 0).then(|| distance.max(0) * MOTION_FRACTION / speed)
}

/// Whether `profile` can be made by someone standing free, rather than only after another
/// move: one of its ways names no state it has to be made from, doesn't wait for a move to
/// touch, and doesn't ask for no control. A way whose triggers don't say whether it needs
/// control counts, as the planner counts it when it makes the move: many characters ask for
/// control in ways no reading of their triggers tells, and a brief that left their moves
/// out took them to have nothing to hit with.
pub fn starts_from_control(catalog: &MoveCatalog, profile: &MoveProfile) -> bool {
    catalog
        .ways_of(profile)
        .iter()
        .any(|way| way.control != Some(false) && way.allowed_count == 0 && !way.after_contact)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn threat(state: i32, startup: i32, reach: i32, damage: i32) -> ThreatMove {
        ThreatMove {
            state,
            startup,
            reach,
            damage,
            ..ThreatMove::default()
        }
    }

    #[test]
    fn a_character_nothing_is_known_of_still_strikes_and_jumps() {
        let brief = CharacterBrief::of(&MoveCatalog::empty());
        assert!(brief.can[Commitment::Strike.index()]);
        assert!(brief.can[Commitment::Jump.index()]);
        assert!(!brief.can[Commitment::Throw.index()]);
        assert!(!brief.can[Commitment::Ranged.index()]);
        assert_eq!(brief.ranged.count, 0, "not expected to fire");
        assert_eq!(
            brief.seen_flying().damage,
            UNKNOWN_DAMAGE,
            "but what is seen flying hurts"
        );
        assert_eq!(brief.strike.known()[0].damage, UNKNOWN_DAMAGE);
        assert!(!brief.strike.measured());
        assert_eq!(brief.air.known()[0].startup, JUMP_IN_TICKS - TAKE_OFF_TICKS);
        assert!(!brief.jump.measured);
    }

    #[test]
    fn the_brief_of_no_catalog_holds_nothing() {
        assert_eq!(NO_THREATS, ThreatMoves::default());
        assert_eq!(CharacterBrief::default().jump, JumpBrief::of(None));
        assert_eq!(NO_BRIEF.digest, 0);
        assert!(NO_BRIEF.can.iter().all(|can| !can));
    }

    #[test]
    fn a_kind_is_told_by_moves_that_exist_and_each_once() {
        let jab = threat(200, 3, 30, 20);
        let sweep = threat(210, 9, 80, 60);
        let lunge = threat(220, 14, 120, 90);
        let mut threats = ThreatMoves::default();
        for (place, one) in [jab, sweep, lunge].into_iter().enumerate() {
            threats.take_in(one, place == 0);
        }
        threats.settle(true);
        // The quickest, and one move that is both the longest and the heaviest: never a
        // move as quick as the jab that reaches and hurts as the lunge does.
        assert_eq!(threats.known(), [jab, lunge]);
        let mut alone = ThreatMoves::default();
        alone.take_in(sweep, true);
        alone.settle(true);
        assert_eq!(alone.known(), [sweep]);
    }

    #[test]
    fn an_attack_in_the_air_comes_down_later_and_farther() {
        let jump = JumpBrief {
            take_off_ticks: 6,
            rise_ticks: 18,
            air_ticks: 40,
            travel: 200,
            peak_height: 100,
            measured: true,
            in_the_air: Divisor::of(40),
        };
        let kick = ThreatMove {
            measured: true,
            ..threat(600, 4, 50, 70)
        };
        let coming_down = from_a_jump(kick, &jump);
        assert_eq!(coming_down.startup, 22);
        assert_eq!(coming_down.reach, 50 + 200 * 22 / 40);
        assert!(coming_down.measured);
        assert_eq!(ticks_to_travel(96, 48), Some(32));
        assert_eq!(ticks_to_travel(96, 0), None);
    }
}
