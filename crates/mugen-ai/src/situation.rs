//! [`Situation`]: what a computer player makes of what it sees, before it decides.
//!
//! Its own player it takes as it is. Its opponent it takes from a sight that is some ticks old,
//! and works out where that leaves it now: where it has likely moved to, and whether the attack
//! it was seen starting is about to hit, or already over and leaving it open.

use mugen_characters::{GroundPace, JumpArc, MoveCatalog};
use mugen_expressions::{MoveType, StateType};

use crate::character_brief::{ticks_to_travel, unknown_threat};
use crate::commitment::is_guarding;
use crate::held_times::is_held;
use crate::move_reading::{read_body_move, read_flying, MoveReading, WatchedOf};
use crate::move_watch::MoveWatching;
use crate::planner::SURE;
use crate::{
    Area, BodySight, BodySize, Commitment, EnemySight, Hazard, HeldTimes, OpponentSight, OwnHit, OwnSight, SeenWindow,
    Sight, ThreatMove, MOTION_FRACTION, WHOLE_LIFE,
};

/// How many ticks of an opponent's seen motion are counted on continuing while it is in the
/// air, where a jump's arc soon turns it. On the ground it is counted on for as long ago as it
/// was seen: someone walking in has usually walked on.
const MOST_TICKS_OF_DRIFT_IN_THE_AIR: i32 = 10;
/// How long an attack nothing is known of is taken to stay dangerous, and then to leave its
/// player open.
pub(crate) const UNKNOWN_ATTACK_TICKS: i32 = 14;
pub(crate) const UNKNOWN_RECOVERY_TICKS: i32 = 10;
/// How long a jump is taken to stay in the air, for a character of which that wasn't measured.
const JUMP_TICKS: i32 = 40;
/// How long someone seen being hit is taken to stay open, and someone seen lying down to stay
/// down, where nothing is known of how long that holds it: no hit of the computer's own says,
/// and it wasn't watched held in that state yet.
const HELPLESS_TICKS: i32 = 8;
/// An attack seen is taken to reach the player when the farthest it hits comes within this
/// of the player's body, in game units: bodies move a little, and boxes with them.
const SEEN_REACH_MARGIN: i32 = 10;
/// Something seen flying at the player is heeded once it is this many ticks away or fewer.
const FLYING_HEEDED_TICKS: i32 = 40;
/// A hazard that passes this near above or below the player, in game units, is taken to meet it.
const HAZARD_MARGIN: i32 = 8;
/// How often, in 256ths, an attack only ever seen showing what it hits with is taken to be
/// that attack, and an opening read off what was watched to be there: a starting policy, as
/// likely as not, waiting on the levels' final calibration.
pub(crate) const POSSIBLE_ATTACK_WEIGHT: i32 = SURE / 2;
pub(crate) const UNSURE_OPENING_WEIGHT: i32 = SURE / 2;
/// A player this near the edge of the screen behind it, in game units, has nowhere to go.
const CORNER_ROOM: i32 = 60;

/// What the opponent, as last seen, threatens or offers right now.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Threat {
    /// Nothing that was seen.
    #[default]
    None,
    /// It was seen starting something that lands in `ticks`.
    Incoming { commitment: Commitment, ticks: i32 },
    /// It is in a move that can first hit in `ticks` and doesn't reach the player where it
    /// stands: it can do nothing else until the move is over, and whoever comes into it is
    /// met by it.
    UnderWay { commitment: Commitment, ticks: i32 },
    /// It can't defend itself for `ticks` more: its attack is over or doesn't reach, or it is
    /// being hit.
    Open { ticks: i32 },
    /// It lies on the floor for `ticks` more, where next to nothing reaches it, and does
    /// nothing.
    Down { ticks: i32 },
}

/// The attack the opponent was seen making, as its character's catalog has the move.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SeenAttack {
    pub threat: ThreatMove,
    /// How far short of the player's body the farthest it hits gets, in game units. 0 or less
    /// when it reaches the player where it stands.
    pub short_by: i32,
    /// Ticks, from now, for which it still hits.
    pub hits_for: i32,
}

/// What whoever watches the opponent knows beyond what one sight shows.
#[derive(Clone, Copy, Debug)]
pub struct Watched<'a> {
    /// For how many ticks on end it had been off the ground, and not being hit, when it was
    /// seen.
    pub airborne_for: i32,
    /// What its moves were watched to do, and the move its body is in.
    pub moves: WatchedOf<'a>,
    /// What follows the things of its that fly, which says which move each came out of.
    pub flying: Option<&'a MoveWatching>,
    /// How long it was watched to stay held, being hit or down, state by state.
    pub held: Option<&'a HeldTimes>,
    /// The computer's own last hit on it, as of now.
    pub my_hit: Option<OwnHit>,
    /// The tick, of the computer's own clock, the sight read is of.
    pub seen_at: u32,
    /// How many ticks ahead its level plans ([`Difficulty::horizon`](crate::Difficulty)): what
    /// is left of its own hit's hold is never taken past the tick after, which nothing it plans
    /// reaches, so that a hold written to last for good adds up with whatever follows it.
    pub horizon: i32,
    /// A finishing window is looked for: not where no enemy's catalog has one, nor with another
    /// enemy alive as it was read, since a finishing window is one with nobody else to fear.
    pub window_looked_for: bool,
}

impl Default for Watched<'_> {
    /// Nothing watched, planning as far ahead as the hardest level, against one enemy.
    fn default() -> Self {
        Self {
            airborne_for: 0,
            moves: WatchedOf::default(),
            flying: None,
            held: None,
            my_hit: None,
            seen_at: 0,
            horizon: crate::Difficulty::of_level(crate::HIGHEST_LEVEL).horizon as i32,
            window_looked_for: true,
        }
    }
}

/// A jump the opponent was seen on: where it has it on the ticks to come. It goes on from
/// how high it was seen and how fast it was rising, falling as its character's rehearsal
/// measured its jumps to fall. A second jump made in the air, or a jump higher or lower than
/// the ones measured, is followed the same way from the sight that shows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SeenJump {
    /// How high its feet were when it was seen, in game units, and how fast they were
    /// rising, in [`MOTION_FRACTION`]ths of a game unit a tick. Falling is less than 0.
    pub height: i32,
    pub rising: i32,
    /// How its character falls: from the top of a jump, `peak_height` game units in
    /// `rise_ticks` ticks.
    pub peak_height: i32,
    pub rise_ticks: i32,
    /// How many ticks ago it was seen, and how many ticks after it was seen it lands.
    pub seen_ago: i32,
    pub air_ticks: i32,
    /// How fast it comes nearer along the ground while it is up, in [`MOTION_FRACTION`]ths
    /// of a game unit a tick. Away is less than 0.
    pub closing: i32,
}

impl SeenJump {
    /// The jump of a body seen `seen_ago` ticks ago `height` above the floor and `rising`,
    /// for a character that falls as `fall`, one of its jumps, was measured to. `None` when
    /// no jump of its was measured.
    pub fn seen(height: i32, rising: i32, fall: Option<JumpArc>, seen_ago: i32, closing: i32) -> Option<Self> {
        let fall = fall.filter(|fall| fall.peak_height > 0 && fall.rise_ticks > 0)?;
        let mut jump = Self {
            height: height.max(0),
            rising,
            peak_height: fall.peak_height,
            rise_ticks: fall.rise_ticks,
            seen_ago,
            air_ticks: 0,
            closing,
        };
        jump.air_ticks = jump.ticks_to_the_floor();
        Some(jump)
    }

    /// How high its feet are `ticks` after it was seen, with no floor under it: what it
    /// has risen at the speed it had, less what it has fallen, which grows with the square
    /// of the ticks as it does from the top of a jump.
    fn height_after(&self, ticks: i32) -> i32 {
        self.height + self.rising * ticks / MOTION_FRACTION
            - self.peak_height * ticks * ticks / (self.rise_ticks * self.rise_ticks)
    }

    /// How many ticks after it was seen it is back on the floor: where [`Self::height_after`]
    /// comes to nothing, rounded up.
    fn ticks_to_the_floor(&self) -> i32 {
        // Times fraction * rise * rise, the height after some ticks is
        //   constant + linear * ticks - squared * ticks * ticks,
        // which comes to nothing ahead at
        //   ticks = (linear + root(linear * linear + 4 * squared * constant)) / (2 * squared).
        let fraction = MOTION_FRACTION as i64;
        let rise_squared = self.rise_ticks as i64 * self.rise_ticks as i64;
        let squared = fraction * self.peak_height as i64;
        let linear = self.rising as i64 * rise_squared;
        let constant = fraction * rise_squared * self.height as i64;
        let root = (linear * linear + 4 * squared * constant).isqrt();
        let ticks = (linear + root + 2 * squared - 1) / (2 * squared);
        ticks.clamp(0, i32::MAX as i64) as i32
    }

    /// How many ticks from now it lands. 0 once it has.
    pub fn lands_in(&self) -> i32 {
        (self.air_ticks - self.seen_ago).max(0)
    }

    /// How high its feet are `ticks` from now, in game units, and on the floor once it has
    /// landed.
    pub fn height_in(&self, ticks: i32) -> i32 {
        let since = self.seen_ago + ticks;
        if since >= self.air_ticks {
            0
        } else {
            self.height_after(since).max(0)
        }
    }

    /// How much nearer it is `ticks` from now, in game units: it goes on as it went until it
    /// lands.
    pub fn nearer_in(&self, ticks: i32) -> i32 {
        self.closing * ticks.clamp(0, self.lands_in()) / MOTION_FRACTION
    }
}

/// How many steps of a side's time-over rating make a thousandth of a bar: two, so that of two
/// sides whose shares round to the same thousandth, one with all its life can be rated a step
/// above the other, as a time over gives it the round.
const RATING_STEPS_PER_THOUSANDTH: i32 = 2;

/// What a side's life bars come to, as a round the clock ends rates a side.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SideLife {
    /// The mean of its players' bars, in thousandths of a bar.
    pub life: i32,
    /// What a time over is taken to rate the side at, told from its bars: of two sides, the one
    /// rated higher wins a round the clock ends, and two rated alike draw it.
    ///
    /// The round's own time-over rule, which follows Ikemen-GO, on the bars the computer is
    /// shown: the share of a bar its players have left, averaged over them and rounded to the
    /// thousandth, halves up. The round rounds once, from the points of life left; the computer
    /// isn't told those, only each bar in whole thousandths, cut down. So this can come to a
    /// thousandth less than the round's, and two sides a thousandth apart be taken for alike, or
    /// two alike for a thousandth apart. Of two sides whose shares round alike, one whose players all have their
    /// whole bar wins, so a side counts [`RATING_STEPS_PER_THOUSANDTH`] steps to a thousandth and
    /// one more when it has all its life.
    pub rating: i32,
}

impl SideLife {
    /// What the bars of a side's players come to, each in thousandths.
    pub fn of<const PLAYERS: usize>(bars: [Option<i32>; PLAYERS]) -> Self {
        let (mut total, mut count, mut every_bar_whole) = (0, 0, true);
        for life in bars.into_iter().flatten() {
            total += life;
            count += 1;
            every_bar_whole &= life >= WHOLE_LIFE;
        }
        // A side of nobody seen has no life to be whole.
        let has_all_its_life = count > 0 && every_bar_whole;
        let count = count.max(1);
        Self {
            life: total / count,
            rating: rounded_mean(total, count) * RATING_STEPS_PER_THOUSANDTH + has_all_its_life as i32,
        }
    }
}

/// `total` shared among `count` (at least one), rounded to the nearest whole, halves away from
/// nothing as a time over rounds a side's share.
fn rounded_mean(total: i32, count: i32) -> i32 {
    (2 * total + total.signum() * count) / (2 * count)
}

/// What of a [`Situation`] a tick that decides nothing reads: where the enemy is and whether
/// the player faces it, for carrying out what is under way and for telling the tactical
/// context, whether it stays up in the air, for what it is expected to begin, and its life
/// and any finishing window it was seen held in. Each is what the situation's field of the
/// same name holds: [`Situation::read`] reads them through the same [`TickReading::read`], the
/// window aside.
/// The rest of a situation is read only on a tick that weighs something.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TickReading {
    pub gap: i32,
    pub facing_opponent: bool,
    pub their_front: i32,
    pub their_bottom_up: i32,
    pub they_are_in_the_air: bool,
    pub they_are_aloft: bool,
    pub their_life: i32,
    pub their_life_maximum: i32,
    pub window: Option<SeenWindow>,
}

impl TickReading {
    /// What `sight` and one enemy as seen `delay` ticks ago come to, as [`Situation::read`]
    /// reads it of the same, of which it is a part: `seen` is what was seen of its body, and
    /// `airborne_for` is [`Watched::airborne_for`]. The finishing window is `window`, which
    /// the caller tells ([`SeenWindow::of`]), as the situation does where one is looked for.
    pub fn read(
        sight: &Sight,
        enemy: Option<&EnemySight>,
        seen: Option<BodySeen>,
        delay: i32,
        theirs: &MoveCatalog,
        airborne_for: i32,
    ) -> Self {
        Placing::of(sight, enemy, seen, delay, theirs, airborne_for).reading
    }
}

/// What a sight of an enemy shows of its body: the body, and around what of it can be hit as
/// the screen showed it. All [`TickReading::read`] reads of the sight.
#[derive(Clone, Copy)]
pub struct BodySeen<'a> {
    pub body: &'a BodySight,
    pub area: Area,
}

impl<'a> BodySeen<'a> {
    /// What `seen` shows of the body.
    pub fn of(seen: &'a OpponentSight) -> Self {
        Self {
            body: &seen.body,
            area: seen.area,
        }
    }
}

/// Where a tick puts the enemy seen `delay` ticks ago, which [`TickReading`] and the rest of a
/// [`Situation`] are read from.
struct Placing {
    reading: TickReading,
    /// Where its own player is along the ground, whether the enemy was seen to its right and
    /// how fast it was moving toward it, as [`Situation::their_motion_toward`] says.
    my_x: i32,
    seen_right: bool,
    toward_me: i32,
    /// It was seen on its feet: not in the air, lying down or being hit.
    on_its_feet: bool,
    /// The jump it is on, where its character's jumps were measured, whether or not it has
    /// landed by now.
    jump: Option<SeenJump>,
    /// For how many ticks after the sight its motion is carried on in where it is taken to be
    /// ([`Situation::their_carried_ticks`]).
    carried_ticks: i32,
    /// Where it is taken to be along the ground by now, and whether that is to the right.
    their_x: i32,
    they_are_right: bool,
}

impl Placing {
    fn of(
        sight: &Sight,
        enemy: Option<&EnemySight>,
        seen: Option<BodySeen>,
        delay: i32,
        theirs: &MoveCatalog,
        airborne_for: i32,
    ) -> Self {
        let me = &sight.me;
        let their_size = enemy.map_or(BodySize::default(), |enemy| enemy.size);
        let mut placing = Self {
            reading: TickReading {
                gap: 0,
                facing_opponent: true,
                their_front: their_size.front as i32,
                their_bottom_up: 0,
                they_are_in_the_air: false,
                they_are_aloft: false,
                their_life: WHOLE_LIFE,
                their_life_maximum: enemy.map_or(1, |enemy| enemy.life_maximum).max(1),
                window: None,
            },
            my_x: me.body.spot.x,
            seen_right: false,
            toward_me: 0,
            on_its_feet: false,
            jump: None,
            carried_ticks: 0,
            their_x: 0,
            they_are_right: false,
        };
        let Some(seen) = seen else {
            return placing;
        };
        let body = seen.body;
        let my_x = me.body.spot.x;
        let on_its_feet = body.state_type != StateType::Air
            && body.state_type != StateType::LyingDown
            && body.move_type != MoveType::BeingHit;
        let seen_right = body.spot.x >= my_x;
        let toward_me = if seen_right {
            -(body.motion.x as i32)
        } else {
            body.motion.x as i32
        };
        // Someone on a jump goes on as it went until it lands, where its character's jumps
        // were measured.
        let jumping = body.state_type == StateType::Air && body.move_type != MoveType::BeingHit;
        // What the screen shows of a mode is the state its player is in: one whose
        // character was measured to rest off the floor in that state stays up, from the
        // first tick it is seen there, and is on no jump.
        let rests_up = rests_up_in_a_mode(body, theirs);
        let jump = if jumping && !rests_up {
            SeenJump::seen(-body.spot.y, -(body.motion.y as i32), fall_of(theirs), delay, toward_me)
        } else {
            None
        };
        let drift_ticks = match jump {
            _ if on_its_feet => delay,
            Some(jump) => delay.min(jump.air_ticks),
            None => delay.min(MOST_TICKS_OF_DRIFT_IN_THE_AIR),
        };
        let drift = body.motion.x as i32 * drift_ticks / MOTION_FRACTION;
        // Walking in, it stops at the player: it is never taken to have walked through.
        let drifted = body.spot.x + drift;
        let stopped = if seen_right {
            drifted.max(my_x)
        } else {
            drifted.min(my_x)
        };
        let their_x = stopped.clamp(sight.left_edge, sight.right_edge);
        let they_are_right = their_x >= my_x;
        let reading = &mut placing.reading;
        reading.their_life = body.life as i32;
        reading.gap = (their_x - my_x).abs();
        reading.their_bottom_up = if seen.area.is_shown() {
            -(seen.area.bottom as i32)
        } else {
            -body.spot.y
        };
        reading.facing_opponent = they_are_right != me.body.facing_left;
        reading.they_are_in_the_air = body.state_type == StateType::Air;
        let airborne_for = airborne_for + delay;
        reading.they_are_aloft = body.move_type != MoveType::BeingHit
            && (rests_up || reading.they_are_in_the_air && airborne_for > longest_jump_of(theirs));
        Self {
            my_x,
            seen_right,
            toward_me,
            on_its_feet,
            jump,
            carried_ticks: if body.motion.x != 0 { drift_ticks } else { 0 },
            their_x,
            they_are_right,
            ..placing
        }
    }
}

/// What a computer player makes of one tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Situation {
    pub me: OwnSight,
    /// Whether an opponent was seen at all.
    pub opponent_seen: bool,
    /// How far the opponent is taken to be, axis to axis, in game units.
    pub gap: i32,
    /// How fast the opponent was seen coming nearer along the ground, in
    /// [`MOTION_FRACTION`]ths of a game unit a tick. 0 when it wasn't, or was going away.
    pub closing: i32,
    /// Where the opponent was when it was seen, before anything is made of where it has gone
    /// since: how far its axis was from the player's, in game units, and how fast it was moving
    /// toward the player's axis along the ground, on its feet or not, in
    /// [`MOTION_FRACTION`]ths of a game unit a tick, away being less than 0; and how many ticks
    /// ago that was.
    pub their_seen_gap: i32,
    pub their_motion_toward: i32,
    pub seen_ago: i32,
    /// Whether the opponent is to the side the player faces.
    pub facing_opponent: bool,
    /// How high the opponent's feet were seen, in game units above the floor.
    pub their_height_up: i32,
    pub their_front: i32,
    /// How far the opponent's body, as the screen showed it, comes toward the player from
    /// its axis, and how far the player's own does toward the opponent: what a reach has to
    /// cover is the gap less the first, for the player's attacks, and less the second, for
    /// the opponent's.
    pub their_near_edge: i32,
    pub my_near_edge: i32,
    /// How far the opponent's body, as the screen showed it, goes on from its axis on the far
    /// side from the player.
    pub their_far_edge: i32,
    /// How high the opponent's body, as the screen showed it, comes above the floor at its
    /// top and at its bottom, in game units: what hits someone on the ground has to come
    /// between the two.
    pub their_top_up: i32,
    pub their_bottom_up: i32,
    /// How fast the opponent was seen going away along the ground, in [`MOTION_FRACTION`]ths
    /// of a game unit a tick. 0 when it wasn't.
    pub receding: i32,
    pub their_body_height: i32,
    /// The attack the opponent was seen making, while it still hits: what is coming, or what
    /// is there to walk into when it doesn't reach.
    pub seen_attack: Option<SeenAttack>,
    pub they_are_in_the_air: bool,
    /// The jump it is on, when it is on one that was measured.
    pub their_jump: Option<SeenJump>,
    /// It has been off the ground for longer than any jump of its character lasts: it stays
    /// up, by jumping again, hovering or flying, and no landing is waited for. What reaches
    /// it is what reaches the height it is at.
    pub they_are_aloft: bool,
    /// It was seen being hit: a throw doesn't take it.
    pub they_are_being_hit: bool,
    pub they_are_crouching: bool,
    pub they_are_guarding: bool,
    pub their_life_maximum: i32,
    pub threat: Threat,
    /// How many ticks from now the opponent is free to begin something, going by what it
    /// was seen doing: 0 or less for one that is already, by as many ticks as it has been.
    pub their_free_in: i32,
    /// How many ticks until the soonest of the hazards seen meets the player's body.
    pub hazard_in: Option<i32>,
    /// The name that hazard was shown under ([`HazardIdentity`](crate::HazardIdentity)): no
    /// name where none comes.
    pub hazard_named: crate::HazardIdentity,
    /// What that hazard is taken to be by what it was watched to do, when that says anything
    /// ([`read_flying`]): `None` reads it as its maker's catalog fires.
    pub seen_flying: Option<ThreatMove>,
    /// How surely, in 256ths, what `threat` says is so: an attack only ever seen showing what
    /// it hits with may hit nobody, and an opening read off what was watched may be over
    /// before it says. The rest of the time the opponent is taken to be as if nothing was seen.
    pub threat_weight: i32,
    /// How much room the player has behind it, to the edge of the screen, in game units.
    pub room_behind: i32,
    /// Whether the player, and the opponent, have their back to the edge of the screen.
    pub cornered: bool,
    pub they_are_cornered: bool,
    /// The opponent's life as it was seen, in thousandths of its bar: a whole bar, for one
    /// that wasn't seen.
    pub their_life: i32,
    /// What each side's life bars come to, as a round the clock ends rates them: the mean of
    /// its players' bars, in thousandths, and the time-over rating the side with the more of
    /// wins by ([`SideLife::rating`]). Its own side's are as the bars are now; the other
    /// side's as each enemy was last read, late.
    pub my_side_life: i32,
    pub their_side_life: i32,
    pub my_side_rating: i32,
    pub their_side_rating: i32,
    /// The ticks left on the round's timer, which the screen shows counting down: none, or
    /// fewer, when the round has no time limit. And the ticks the round has been fought for,
    /// which whoever watched it has seen go by.
    pub round_ticks_left: i32,
    pub round_ticks_fought: i32,
    /// Where the screen's edges are on the stage, and the stage's walls, as the sight shows
    /// them.
    pub screen_left: i32,
    pub screen_right: i32,
    pub stage_left: i32,
    pub stage_right: i32,
    /// How far the opponent's body reaches toward the player from its axis, as `P2BodyDist`
    /// counts it: its front where it faces the player, else its back, by its character's
    /// constants. `None` where its character sets a width of its own somewhere.
    pub their_body_edge: Option<i32>,
    /// How fast the opponent's character was measured to come nearer and go away at most.
    pub their_pace: Option<GroundPace>,
    /// For how many ticks after the sight its motion along the ground is carried on in where it
    /// is taken to be: 0 for one seen not moving.
    pub their_carried_ticks: i32,
    /// The finishing window of its own character's it was seen held in, when it was
    /// ([`SeenWindow`]). Nothing with another enemy alive beside it, which whoever reads every
    /// enemy tells beforehand ([`Watched::window_looked_for`]).
    pub window: Option<SeenWindow>,
}

impl Situation {
    /// Whether the player would have its back to an edge after moving `travel` game units
    /// toward the opponent. Back is less than 0.
    pub fn is_cornered_after(&self, travel: i32) -> bool {
        self.room_behind + travel < CORNER_ROOM
    }

    /// What `sight` and one enemy as seen `delay` ticks ago come to. `enemy` is that enemy
    /// as the sight shows it, for how big it is and the life it can have, `theirs` its
    /// character's catalog, which says what a state it is seen in hits with, and `watched`
    /// what whoever watches it knows besides.
    pub fn read(
        sight: &Sight,
        enemy: Option<&EnemySight>,
        seen: Option<&OpponentSight>,
        delay: i32,
        theirs: &MoveCatalog,
        watched: &Watched,
    ) -> Self {
        let me = sight.me;
        let their_size = enemy.map_or(BodySize::default(), |enemy| enemy.size);
        let placing = Placing::of(
            sight,
            enemy,
            seen.map(BodySeen::of),
            delay,
            theirs,
            watched.airborne_for,
        );
        let reading = placing.reading;
        let mut situation = Self {
            me,
            their_front: reading.their_front,
            their_near_edge: their_size.front as i32,
            their_far_edge: their_size.front as i32,
            my_near_edge: me.size.front as i32,
            their_body_height: their_size.height as i32,
            their_life_maximum: reading.their_life_maximum,
            facing_opponent: reading.facing_opponent,
            their_life: reading.their_life,
            threat_weight: SURE,
            round_ticks_left: sight.round_ticks_left,
            round_ticks_fought: sight.round_ticks_fought,
            screen_left: sight.screen_left,
            screen_right: sight.screen_right,
            stage_left: sight.stage_left,
            stage_right: sight.stage_right,
            ..Self::default()
        };
        // Alone, its own bar is its side's. Beside a partner the two bars are averaged, as a
        // time over averages them.
        let my_life = me.body.life as i32;
        let mine = SideLife::of([Some(my_life), sight.partner_life.map(|life| life as i32)]);
        (situation.my_side_life, situation.my_side_rating) = (mine.life, mine.rating);
        situation.see_their_side(SideLife::of([Some(WHOLE_LIFE), None]));
        let Some(seen) = seen else {
            return situation;
        };
        let body = &seen.body;
        situation.see_their_side(SideLife::of([Some(body.life as i32), None]));
        let Placing {
            my_x,
            seen_right,
            toward_me,
            on_its_feet,
            jump,
            their_x,
            they_are_right,
            ..
        } = placing;
        situation.their_seen_gap = (body.spot.x - my_x).abs();
        situation.their_motion_toward = toward_me;
        situation.seen_ago = delay;
        situation.their_carried_ticks = placing.carried_ticks;
        situation.opponent_seen = true;
        situation.gap = reading.gap;
        situation.their_jump = jump.filter(|jump| jump.lands_in() > 0);
        situation.closing = if on_its_feet { toward_me.max(0) } else { 0 };
        situation.receding = if on_its_feet { (-toward_me).max(0) } else { 0 };
        situation.their_bottom_up = reading.their_bottom_up;
        situation.their_top_up = situation.their_bottom_up + situation.their_body_height;
        if seen.area.is_shown() {
            let toward_me = if seen_right {
                body.spot.x - seen.area.left as i32
            } else {
                seen.area.right as i32 - body.spot.x
            };
            situation.their_near_edge = toward_me.max(0);
            let away_from_me = if seen_right {
                seen.area.right as i32 - body.spot.x
            } else {
                body.spot.x - seen.area.left as i32
            };
            situation.their_far_edge = away_from_me.max(0);
            situation.their_top_up = -(seen.area.top as i32);
        }
        if me.area.is_shown() {
            let toward_them = if they_are_right {
                me.area.right as i32 - my_x
            } else {
                my_x - me.area.left as i32
            };
            situation.my_near_edge = toward_them.max(0);
        }
        let they_face_me = they_are_right == body.facing_left;
        situation.their_body_edge = theirs
            .body_edges()
            .map(|edges| if they_face_me { edges.front } else { edges.back });
        situation.their_pace = theirs.ground_pace();
        situation.their_height_up = -body.spot.y;
        situation.they_are_in_the_air = reading.they_are_in_the_air;
        situation.they_are_aloft = reading.they_are_aloft;
        situation.they_are_being_hit = body.move_type == MoveType::BeingHit;
        situation.they_are_crouching = body.state_type == StateType::Crouching;
        situation.they_are_guarding = is_guarding(body);
        // An attack's reach counts from where its player was seen: what it has carried its
        // player since is in the reach measured.
        let seen_gap = (body.spot.x - my_x).abs() - situation.my_near_edge;
        let touched = if me.body.move_type == MoveType::BeingHit {
            Touched::Hit
        } else if is_guarding(&me.body) {
            Touched::Guarding
        } else {
            Touched::No
        };
        let ends = EndsIn {
            landing: jump.map(|jump| jump.air_ticks - delay),
            held: held_left(body, delay, watched),
        };
        let watched_moves = WatchedOf {
            my_life_maximum: me.life_maximum,
            ..watched.moves
        };
        let reading = if body.move_type == MoveType::Attack && body.in_own_states {
            read_body_move(body, theirs, &watched_moves)
        } else {
            None
        };
        let seen_doing = threat_of(body, delay, theirs, reading, seen_gap, touched, ends);
        // A jump comes down, and is answered as it does. What stays up doesn't: it is free to
        // begin what it does up there, now.
        let seen_doing = match seen_doing.threat {
            Threat::Incoming {
                commitment: Commitment::Jump,
                ..
            } if situation.they_are_aloft && seen_doing.attack.is_none() => SeenDoing {
                threat: Threat::None,
                attack: None,
                free_in: Some(0),
                weight: SURE,
            },
            _ => seen_doing,
        };
        (situation.threat, situation.seen_attack) = (seen_doing.threat, seen_doing.attack);
        situation.threat_weight = seen_doing.weight;
        situation.their_free_in = seen_doing.free_in.unwrap_or(-delay);
        let soonest = soonest_hazard(seen, enemy, me.area, delay, watched);
        situation.hazard_in = soonest.map(|(ticks, _)| ticks);
        situation.hazard_named = soonest.map_or(crate::HazardIdentity::NONE, |(_, hazard)| hazard.identity);
        let before = situation.threat;
        situation.threat = sooner_of(situation.threat, situation.hazard_in);
        if situation.threat != before {
            // What flies is what comes, and nobody is told which move sent it: it is read by
            // what it was watched to do, when it is this enemy's.
            situation.seen_attack = None;
            situation.threat_weight = SURE;
            let its_own = soonest.filter(|(_, hazard)| enemy.is_some_and(|enemy| hazard.maker == enemy.identity));
            situation.seen_flying = its_own.and_then(|(_, hazard)| {
                let key = watched.flying.and_then(|flying| flying.key_of_flying(hazard.identity));
                read_flying(hazard, key, theirs, &watched_moves)
            });
        }
        let room = |x: i32, edge_behind_is_left: bool| {
            if edge_behind_is_left {
                x - sight.left_edge
            } else {
                sight.right_edge - x
            }
        };
        situation.room_behind = room(my_x, they_are_right);
        situation.cornered = situation.room_behind < CORNER_ROOM;
        situation.they_are_cornered = room(their_x, !they_are_right) < CORNER_ROOM;
        situation.window = (watched.window_looked_for)
            .then(|| SeenWindow::of(seen, theirs, delay))
            .flatten();
        situation
    }

    /// What of it a tick that decides nothing reads ([`TickReading`]).
    pub fn reading(&self) -> TickReading {
        TickReading {
            gap: self.gap,
            facing_opponent: self.facing_opponent,
            their_front: self.their_front,
            their_bottom_up: self.their_bottom_up,
            they_are_in_the_air: self.they_are_in_the_air,
            they_are_aloft: self.they_are_aloft,
            their_life: self.their_life,
            their_life_maximum: self.their_life_maximum,
            window: self.window,
        }
    }

    /// Takes `theirs` as what the other side's bars come to: said by whoever reads every
    /// enemy, since one sight is of one of them.
    pub fn see_their_side(&mut self, theirs: SideLife) {
        (self.their_side_life, self.their_side_rating) = (theirs.life, theirs.rating);
    }

    /// How far the nearest part of the opponent's body is from the player's axis.
    pub fn body_gap(&self) -> i32 {
        self.gap - self.their_near_edge
    }

    /// How far the nearest part of the player's body is from the opponent's axis.
    pub fn my_body_gap(&self) -> i32 {
        self.gap - self.my_near_edge
    }

    /// Whether the player is on the back foot: being hit, guarding, or down.
    pub fn on_the_back_foot(&self) -> bool {
        is_on_the_back_foot(&self.me)
    }
}

/// The soonest hazard seen coming at the player, as [`Situation::hazard_in`] and
/// [`Situation::hazard_named`] say it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HazardSeen {
    pub hazard_in: Option<i32>,
    pub hazard_named: crate::HazardIdentity,
}

impl HazardSeen {
    /// No hazard coming.
    pub const NONE: Self = Self {
        hazard_in: None,
        hazard_named: crate::HazardIdentity::NONE,
    };
}

/// The soonest of the hazards `seen` holds, seen `delay` ticks ago, to meet `mine`, the area
/// of the player's body, with how many ticks from now it does, `enemy` being the enemy seen
/// and `watched` what whoever watches it knows: what [`Situation::hazard_in`] and
/// [`Situation::hazard_named`] say.
pub fn soonest_hazard<'s>(
    seen: &'s OpponentSight,
    enemy: Option<&EnemySight>,
    mine: Area,
    delay: i32,
    watched: &Watched,
) -> Option<(i32, &'s Hazard)> {
    seen.all_hazards()
        .filter_map(|hazard| {
            let left = ticks_left(hazard, enemy, watched, delay);
            meets_in(hazard, mine, delay, left).map(|ticks| (ticks, hazard))
        })
        .min_by_key(|(ticks, _)| *ticks)
}

/// Whether the player, as `me` shows it, is on the back foot ([`Situation::on_the_back_foot`]).
pub fn is_on_the_back_foot(me: &OwnSight) -> bool {
    let body = &me.body;
    body.move_type == MoveType::BeingHit || body.state_type == StateType::LyingDown || is_guarding(body)
}

/// Whether `body` is seen off the floor in a state its character was measured to rest off the
/// floor in: a mode told by that state, which is all the screen shows of one.
fn rests_up_in_a_mode(body: &BodySight, theirs: &MoveCatalog) -> bool {
    let mode = theirs
        .mode_seen_in_state(body.state)
        .and_then(|place| theirs.modes().get(place as usize));
    body.in_own_states && body.spot.y < 0 && mode.is_some_and(|mode| mode.airborne)
}

/// How many ticks from now `hazard`, seen `delay` ticks ago, is still there, as long as what
/// flies under its name was watched to last ([`crate::WatchedMoves::lasts`]) and for as long as it
/// had been out when it was seen, the fight not frozen: less than 0 for one that is gone by now.
/// `None` where that isn't known: it isn't of `enemy`'s, it isn't followed, how long it lasts
/// wasn't watched to be the same each time, or this one is seen still there older than that.
/// What it was watched to last bounds only how far it is taken on past the tick it was seen:
/// seen, it is there.
fn ticks_left(hazard: &Hazard, enemy: Option<&EnemySight>, watched: &Watched, delay: i32) -> Option<i32> {
    if !enemy.is_some_and(|enemy| hazard.maker == enemy.identity) {
        return None;
    }
    let followed = watched.flying?.following(hazard.identity)?;
    let lasts = watched
        .moves
        .moves?
        .lasts(followed.key, watched.moves.sightings_needed.max(1))?;
    // Seen there older than what was watched, it lasts longer than that: nothing says how long.
    if followed.seen_for >= lasts.max(0) as u32 {
        return None;
    }
    // It was seen on its last tick when it had been seen for one tick less than it lasts.
    let after_seen = lasts as i32 - 1 - followed.seen_for.min(i32::MAX as u32) as i32;
    Some(after_seen - delay)
}

/// How many ticks from now `hazard`, seen `delay` ticks ago, meets `mine` if it goes on as it
/// was going and `mine` stays where it is. `None` when it never does: it goes another way, it
/// has gone by, it passes above or below, or it is over before it gets there, `left` being
/// how many ticks from now it is still there, where that is known ([`ticks_left`]).
///
/// A body that shows nothing to hit with threatens by coming at the player, as something
/// flying does, and is answered when it would arrive. One that is already where the player
/// is has nothing out: a helper that stands by its opponent through a whole attack, or
/// follows it about, would otherwise read as something arriving on every tick it is there.
/// It is heeded again when it shows what it hits with. What flew and is seen ending on what
/// it hit meets nobody.
fn meets_in(hazard: &Hazard, mine: Area, delay: i32, left: Option<i32>) -> Option<i32> {
    if hazard.is_a_harmless_ending() || left.is_some_and(|left| left < 0) {
        return None;
    }
    let now = hazard.area.after(hazard.motion, delay);
    let speed = hazard.motion.x as i32;
    let (gap, closing) = if now.right < mine.left {
        (mine.left as i32 - now.right as i32, speed)
    } else if mine.right < now.left {
        (now.left as i32 - mine.right as i32, -speed)
    } else {
        (0, 0)
    };
    let ticks = if gap == 0 && !hazard.hits {
        return None;
    } else if gap == 0 {
        0
    } else if closing > 0 {
        gap * MOTION_FRACTION / closing
    } else {
        return None;
    };
    if left.is_some_and(|left| ticks > left) {
        return None;
    }
    let then = now.after(hazard.motion, ticks);
    let level =
        then.top as i32 <= mine.bottom as i32 + HAZARD_MARGIN && mine.top as i32 <= then.bottom as i32 + HAZARD_MARGIN;
    level.then_some(ticks)
}

/// What a player's own body says of an attack having reached it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Touched {
    /// It is being hit.
    Hit,
    /// It is guarding.
    Guarding,
    /// Neither.
    No,
}

/// `threat`, or what flies at the player and arrives in `flying_in` ticks, when that is near
/// and comes before anything else seen coming. It counts for more than an opening: whoever
/// fired is open, and what it fired is still on its way.
fn sooner_of(threat: Threat, flying_in: Option<i32>) -> Threat {
    let Some(flying_in) = flying_in.filter(|ticks| *ticks <= FLYING_HEEDED_TICKS) else {
        return threat;
    };
    match threat {
        Threat::Incoming { ticks, .. } if ticks <= flying_in => threat,
        _ => Threat::Incoming {
            commitment: Commitment::Ranged,
            ticks: flying_in,
        },
    }
}

/// When what a body is seen in is over, in ticks from now, where something besides its move
/// says.
#[derive(Clone, Copy, Debug, Default)]
struct EndsIn {
    /// It lands, from the jump it is seen on.
    landing: Option<i32>,
    /// It is free of being held, being hit or down ([`held_left`]).
    held: Option<i32>,
}

/// How many ticks from now `body`, seen `delay` ticks ago held ([`is_held`]), is free: 0 or less
/// for one free by now. Seen on its feet being hit by the computer's own last hit, as long as
/// that hit's files say it holds whoever it hits, from when it landed: once that is known,
/// which it is when the sight is of a tick it had landed by, and while the sight is of a tick
/// it still held. Else as long as it was watched to stay held from entering the state it is seen
/// in, less what of that it had spent by the tick seen and the delay ([`HeldTimes::left_after`]).
/// `None` where neither says.
fn held_left(body: &BodySight, delay: i32, watched: &Watched) -> Option<i32> {
    if !is_held(body) {
        return None;
    }
    let hit_on_its_feet = body.move_type == MoveType::BeingHit
        && matches!(body.state_type, StateType::Standing | StateType::Crouching)
        && !is_guarding(body);
    // What its files say a hit holds for can be written to last for good: held past the tick
    // after the last it plans for is held past all it plans, and no more is added up from it.
    // What was watched is ticks of a round, which nothing adds up past what a number holds.
    let past_the_horizon = watched.horizon.saturating_add(1);
    let by_my_hit = watched
        .my_hit
        .filter(|hit| hit_on_its_feet && hit.landed_ago >= delay && hit.landed_ago - delay <= hit.holds_for)
        .map(|hit| (hit.holds_for - hit.landed_ago).min(past_the_horizon));
    by_my_hit.or_else(|| Some(watched.held?.left_after(body, watched.seen_at)? - delay))
}

/// What a body seen some ticks ago comes to now.
struct SeenDoing {
    threat: Threat,
    /// The attack it was seen making, while that still hits.
    attack: Option<SeenAttack>,
    /// How many ticks from now what it was seen doing leaves it free: 0 or less for
    /// something that is over, by as many ticks as it has been. `None` for a body seen
    /// standing free, of which only whoever watched it knows for how long it had been.
    free_in: Option<i32>,
    /// How surely, in 256ths, `threat` is so ([`Situation::threat_weight`]).
    weight: i32,
}

/// What a body seen `delay` ticks ago threatens or offers now, and the attack it was seen
/// making while that still hits. `reading` is the move its body is in, as it is read
/// ([`read_body_move`]), `seen_gap` how far the player's body was from its axis, and `touched`
/// what the player's own body says of having been reached.
///
/// A move read is under way from its first tick until it can hit, as the threat it is and not
/// as an opening; it is read as before while it can hit; and after that, until its player is
/// free, it leaves its player open. Only a catalog says for certain when that is: read off
/// what was watched, the opening is taken to be there as often as [`UNSURE_OPENING_WEIGHT`]
/// says, since its player was seen free by then and may have been sooner. A gap between two
/// showings of what it hits with is still the move: an opening is only what follows.
fn threat_of(
    body: &BodySight,
    delay: i32,
    theirs: &MoveCatalog,
    reading: Option<MoveReading>,
    seen_gap: i32,
    touched: Touched,
    ends: EndsIn,
) -> SeenDoing {
    let elapsed = body.state_time as i32 + delay;
    let doing = |threat: Threat, free_in: i32| SeenDoing {
        threat,
        attack: None,
        free_in: Some(free_in),
        weight: SURE,
    };
    if !body.in_own_states {
        return doing(Threat::None, 0);
    }
    if is_held(body) {
        // Held for as long as what is known of it says, and free once that is over.
        let left = ends.held.unwrap_or(HELPLESS_TICKS);
        let threat = match left {
            _ if left <= 0 => Threat::None,
            _ if body.state_type == StateType::LyingDown => Threat::Down { ticks: left },
            _ => Threat::Open { ticks: left },
        };
        return doing(threat, left);
    }
    if body.move_type == MoveType::Attack {
        let unknown_ticks = UNKNOWN_ATTACK_TICKS + UNKNOWN_RECOVERY_TICKS;
        let Some(move_read) = reading else {
            return match elapsed {
                // What is under way is itself: an attack nothing is known of, not the
                // heaviest of a kind.
                _ if elapsed < UNKNOWN_ATTACK_TICKS => SeenDoing {
                    threat: Threat::Incoming {
                        commitment: unknown_attack(body),
                        ticks: 0,
                    },
                    attack: Some(SeenAttack {
                        threat: unknown_threat(),
                        short_by: 0,
                        hits_for: UNKNOWN_ATTACK_TICKS - elapsed,
                    }),
                    free_in: Some(unknown_ticks - elapsed),
                    weight: SURE,
                },
                _ if elapsed < unknown_ticks => doing(
                    Threat::Open {
                        ticks: unknown_ticks - elapsed,
                    },
                    unknown_ticks - elapsed,
                ),
                _ => doing(Threat::None, unknown_ticks - elapsed),
            };
        };
        // An attack only seen showing what it hits with is that attack as often as this says.
        let threat_weight = if move_read.possible {
            POSSIBLE_ATTACK_WEIGHT
        } else {
            SURE
        };
        let opening_weight = if move_read.recovery_certain {
            SURE
        } else {
            UNSURE_OPENING_WEIGHT
        };
        let free_in = move_read.duration - elapsed;
        if elapsed < move_read.active_until {
            let (threat, seen) = seen_attacking(&move_read, elapsed, seen_gap, touched);
            let weight = match threat {
                Threat::Open { .. } => threat_weight.min(opening_weight),
                _ => threat_weight,
            };
            return SeenDoing {
                threat,
                attack: seen,
                free_in: Some(free_in),
                weight,
            };
        }
        if !move_read.ends_on_landing || body.state_type != StateType::Air {
            let threat = if elapsed < move_read.duration {
                Threat::Open { ticks: free_in }
            } else {
                Threat::None
            };
            return SeenDoing {
                threat,
                attack: None,
                free_in: Some(free_in),
                weight: if elapsed < move_read.duration {
                    opening_weight
                } else {
                    SURE
                },
            };
        }
        // Over, from the air: it is a body coming down, as a jump is.
    }
    if body.state_type == StateType::Air {
        // It lands when its fall brings it down; where its character's jumps weren't
        // measured, when a jump begun as it entered the state it is in would be over.
        let left = ends.landing.unwrap_or_else(|| jump_ticks_of(body, theirs) - elapsed);
        let threat = if left > 0 {
            Threat::Incoming {
                commitment: Commitment::Jump,
                ticks: left,
            }
        } else {
            Threat::None
        };
        return doing(threat, left);
    }
    SeenDoing {
        threat: Threat::None,
        attack: None,
        free_in: None,
        weight: SURE,
    }
}

/// What an opponent seen in `attack`, `elapsed` ticks into it and while it still hits, comes
/// to for a player whose body is `seen_gap` from its axis: the attack is coming when the
/// farthest it hits gets to the player, and when it doesn't, it is under way, until it can
/// hit, and then its player is only open, for as long as the move holds it.
///
/// Seen late, most attacks have landed or missed by the time they are seen, and the player's
/// own body says which. One past the tick it can first hit on, with the player being hit, is
/// the one that hit it: what it took is taken, and it isn't coming a second time. One that
/// had the player in reach from that tick, with the player neither hit nor guarding, has
/// missed, and isn't coming either. A player that guards goes on being attacked.
fn seen_attacking(attack: &MoveReading, elapsed: i32, seen_gap: i32, touched: Touched) -> (Threat, Option<SeenAttack>) {
    let threat = attack.threat;
    let lands_in = (attack.startup - elapsed).max(0);
    // What goes forward gets there in the end; what stays reaches as far as it was measured
    // to, and no nearer than where it starts.
    let (short_by, travel_ticks) = match ticks_to_travel(seen_gap - attack.reach_front, threat.speed as i32) {
        Some(ticks) => (0, ticks),
        None => ((seen_gap - threat.reach).max(threat.nearest - seen_gap), 0),
    };
    let seen = SeenAttack {
        threat,
        short_by,
        hits_for: attack.active_until - elapsed,
    };
    let past_its_first_tick = elapsed > attack.startup && !attack.fires;
    let over = match touched {
        Touched::Hit => true,
        Touched::No => seen_gap <= attack.reach_front,
        Touched::Guarding => false,
    };
    if past_its_first_tick && over {
        return (Threat::None, None);
    }
    let commitment = attack.commitment;
    if short_by > SEEN_REACH_MARGIN {
        // Before it can hit, its player is in it and nothing else: it is under way.
        if elapsed < attack.startup {
            let under_way = Threat::UnderWay {
                commitment,
                ticks: lands_in + travel_ticks,
            };
            return (under_way, Some(seen));
        }
        let open = Threat::Open {
            ticks: (attack.duration - elapsed).max(1),
        };
        return (open, Some(seen));
    }
    let coming = Threat::Incoming {
        commitment,
        ticks: lands_in + travel_ticks,
    };
    (coming, Some(seen))
}

/// How long the longest of a character's jumps keeps it in the air, a second jump made at
/// its top counted in: as its rehearsal measured them, else as jumps are taken to last.
fn longest_jump_of(theirs: &MoveCatalog) -> i32 {
    let mobility = theirs.mobility();
    let jumps = [mobility.jump_up, mobility.jump_forward, mobility.jump_back];
    let longest = jumps.iter().flatten().map(|jump| jump.air_ticks).max();
    let again = mobility.air_jump.map_or(0, |jump| jump.air_ticks);
    longest.unwrap_or(JUMP_TICKS) + again
}

/// One of a character's jumps as its rehearsal measured it, for how the character falls:
/// its jumps fall alike.
pub(crate) fn fall_of(theirs: &MoveCatalog) -> Option<JumpArc> {
    let mobility = theirs.mobility();
    mobility.jump_up.or(mobility.jump_forward).or(mobility.jump_back)
}

/// How long the jump `body` is seen in keeps it in the air: as its character's rehearsal
/// measured the jump that goes the way it moves, else as jumps are taken to.
fn jump_ticks_of(body: &BodySight, theirs: &MoveCatalog) -> i32 {
    jump_of(body, theirs).map_or(JUMP_TICKS, |jump| jump.air_ticks)
}

/// The jump that goes the way `body` moves, as its character's rehearsal measured it.
fn jump_of(body: &BodySight, theirs: &MoveCatalog) -> Option<JumpArc> {
    let mobility = theirs.mobility();
    let goes_forward = (body.motion.x > 0) != body.facing_left;
    if body.motion.x == 0 {
        mobility.jump_up
    } else if goes_forward {
        mobility.jump_forward
    } else {
        mobility.jump_back
    }
}

fn unknown_attack(body: &BodySight) -> Commitment {
    if body.state_type == StateType::Air {
        Commitment::Jump
    } else {
        Commitment::Strike
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EnemyIdentity, HazardSource, Motion, Spot, HAZARDS_SEEN};

    /// The enemy the sights of these tests show.
    const THEM: EnemyIdentity = EnemyIdentity::new(1, 0);

    /// A hazard 12 units wide and tall around `x` and `y`, moving along the ground at `speed`.
    fn hazard_at(x: i16, y: i16, speed: i16) -> [Option<Hazard>; HAZARDS_SEEN] {
        let mut hazards = [None; HAZARDS_SEEN];
        hazards[0] = Some(Hazard {
            area: Area {
                left: x - 6,
                top: y - 6,
                right: x + 6,
                bottom: y + 6,
            },
            motion: Motion { x: speed, y: 0 },
            source: HazardSource::Projectile,
            hits: true,
            action: crate::NO_ACTION_SHOWN,
            maker: crate::EnemyIdentity::NOBODY,
            identity: crate::HazardIdentity::NONE,
        });
        hazards
    }

    fn far_opponent_with(hazards: [Option<Hazard>; HAZARDS_SEEN]) -> OpponentSight {
        OpponentSight {
            body: BodySight {
                spot: Spot { x: 200, y: 0 },
                ..BodySight::default()
            },
            hazards,
            ..OpponentSight::default()
        }
    }

    fn sight_with_me_at(x: i32) -> Sight {
        Sight {
            me: OwnSight {
                body: BodySight {
                    spot: Spot { x, y: 0 },
                    ..BodySight::default()
                },
                life_maximum: 1000,
                area: Area {
                    left: x as i16 - 15,
                    top: -100,
                    right: x as i16 + 15,
                    bottom: 0,
                },
                ..OwnSight::default()
            },
            enemies: [
                Some(EnemySight {
                    identity: THEM,
                    size: BodySize { front: 30, height: 120 },
                    life_maximum: 1000,
                    ..EnemySight::default()
                }),
                None,
            ],
            faced: THEM,
            left_edge: -300,
            right_edge: 300,
            ..Sight::default()
        }
    }

    fn opponent(body: BodySight) -> OpponentSight {
        OpponentSight {
            body,
            ..OpponentSight::default()
        }
    }

    #[test]
    fn an_opponent_seen_walking_is_taken_to_have_walked_on() {
        let sight = sight_with_me_at(-100);
        let walking = opponent(BodySight {
            spot: Spot { x: 100, y: 0 },
            motion: Motion { x: -48, y: 0 },
            ..BodySight::default()
        });
        let situation = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&walking),
            15,
            &MoveCatalog::empty(),
            &Watched::default(),
        );
        // Three units a tick, for the fifteen ticks since it was seen.
        assert_eq!(situation.gap, 155);
        assert_eq!(situation.closing, 48);
        assert!(situation.facing_opponent);
        assert_eq!(situation.body_gap(), 125);
    }

    #[test]
    fn an_opponent_seen_jumping_is_taken_to_drift_a_little_and_one_walking_in_to_stop_at_the_player() {
        let sight = sight_with_me_at(-100);
        let jumping = opponent(BodySight {
            spot: Spot { x: 100, y: -40 },
            motion: Motion { x: -48, y: 0 },
            state_type: StateType::Air,
            ..BodySight::default()
        });
        let situation = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&jumping),
            15,
            &MoveCatalog::empty(),
            &Watched::default(),
        );
        assert_eq!(situation.gap, 170, "ten ticks of it");
        assert_eq!(situation.closing, 0, "a jump isn't walked into");
        let close = opponent(BodySight {
            spot: Spot { x: -80, y: 0 },
            motion: Motion { x: -48, y: 0 },
            ..BodySight::default()
        });
        let situation = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&close),
            15,
            &MoveCatalog::empty(),
            &Watched::default(),
        );
        assert_eq!(situation.gap, 0, "not through to the other side");
        assert!(situation.facing_opponent);
        let leaving = opponent(BodySight {
            spot: Spot { x: 100, y: 0 },
            motion: Motion { x: 48, y: 0 },
            ..BodySight::default()
        });
        let situation = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&leaving),
            15,
            &MoveCatalog::empty(),
            &Watched::default(),
        );
        assert_eq!(situation.closing, 0);
    }

    #[test]
    fn an_attack_seen_long_ago_is_over_and_one_just_seen_is_coming() {
        let sight = sight_with_me_at(0);
        let attacking = |state_time: u16| {
            opponent(BodySight {
                spot: Spot { x: 80, y: 0 },
                state: 200,
                state_time,
                move_type: MoveType::Attack,
                ..BodySight::default()
            })
        };
        let catalog = MoveCatalog::empty();
        let coming = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&attacking(0)),
            4,
            &catalog,
            &Watched::default(),
        );
        assert!(matches!(
            coming.threat,
            Threat::Incoming {
                commitment: Commitment::Strike,
                ..
            }
        ));
        let open = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&attacking(0)),
            16,
            &catalog,
            &Watched::default(),
        );
        assert!(matches!(open.threat, Threat::Open { .. }));
        let over = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&attacking(20)),
            16,
            &catalog,
            &Watched::default(),
        );
        assert_eq!(over.threat, Threat::None);
    }

    #[test]
    fn something_seen_flying_at_the_player_is_coming_and_something_flying_away_is_not() {
        let sight = sight_with_me_at(0);
        let flying = |x: i16, speed: i16| far_opponent_with(hazard_at(x, -40, speed));
        let catalog = MoveCatalog::empty();
        // Its near edge was 99 units from the player's at 4 a tick, 15 ticks ago: 39 to go, 9
        // ticks.
        let coming = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&flying(120, -64)),
            15,
            &catalog,
            &Watched::default(),
        );
        assert_eq!(
            coming.threat,
            Threat::Incoming {
                commitment: Commitment::Ranged,
                ticks: 9
            }
        );
        let far = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&flying(280, -64)),
            15,
            &catalog,
            &Watched::default(),
        );
        assert_eq!(far.threat, Threat::None, "not yet");
        let leaving = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&flying(120, 64)),
            15,
            &catalog,
            &Watched::default(),
        );
        assert_eq!(leaving.threat, Threat::None);
        let gone_by = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&flying(20, -64)),
            15,
            &catalog,
            &Watched::default(),
        );
        assert_eq!(gone_by.threat, Threat::None, "it was here 15 ticks ago, and went on");
    }

    #[test]
    fn something_that_flies_over_the_players_head_is_not_coming() {
        let sight = sight_with_me_at(0);
        let catalog = MoveCatalog::empty();
        let overhead = far_opponent_with(hazard_at(120, -160, -64));
        assert_eq!(
            Situation::read(
                &sight,
                sight.faced_enemy(),
                Some(&overhead),
                15,
                &catalog,
                &Watched::default()
            )
            .threat,
            Threat::None
        );
        let at_its_head = far_opponent_with(hazard_at(120, -98, -64));
        assert!(matches!(
            Situation::read(
                &sight,
                sight.faced_enemy(),
                Some(&at_its_head),
                15,
                &catalog,
                &Watched::default()
            )
            .threat,
            Threat::Incoming { .. }
        ));
    }

    #[test]
    fn something_that_stays_where_it_is_threatens_only_where_it_is() {
        let sight = sight_with_me_at(0);
        let still = |x: i16| far_opponent_with(hazard_at(x, -6, 0));
        let catalog = MoveCatalog::empty();
        let here = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&still(20)),
            15,
            &catalog,
            &Watched::default(),
        );
        assert_eq!(
            here.threat,
            Threat::Incoming {
                commitment: Commitment::Ranged,
                ticks: 0
            }
        );
        let there = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&still(150)),
            15,
            &catalog,
            &Watched::default(),
        );
        assert_eq!(there.threat, Threat::None);
    }

    #[test]
    fn a_body_with_nothing_out_threatens_by_coming_and_not_by_being_there() {
        let sight = sight_with_me_at(0);
        let catalog = MoveCatalog::empty();
        let body = |x: i16, speed: i16| {
            let mut hazards = hazard_at(x, -40, speed);
            if let Some(hazard) = &mut hazards[0] {
                hazard.hits = false;
                hazard.source = HazardSource::Helper;
            }
            far_opponent_with(hazards)
        };
        let read = |seen: OpponentSight| {
            Situation::read(
                &sight,
                sight.faced_enemy(),
                Some(&seen),
                15,
                &catalog,
                &Watched::default(),
            )
        };
        assert_eq!(read(body(10, 0)).threat, Threat::None, "standing where the player is");
        assert!(
            matches!(read(body(120, -64)).threat, Threat::Incoming { ticks: 9, .. }),
            "coming"
        );
        assert_eq!(read(body(20, -64)).threat, Threat::None, "upon the player by now");
    }

    #[test]
    fn an_opponent_that_stays_up_is_aloft_and_no_landing_is_waited_for() {
        let sight = sight_with_me_at(0);
        let catalog = MoveCatalog::empty();
        // Seen 15 ticks ago, 5 ticks into the state it is in the air in.
        let in_the_air = opponent(BodySight {
            spot: Spot { x: 120, y: -90 },
            state: 50,
            state_time: 5,
            state_type: StateType::Air,
            ..BodySight::default()
        });
        let watched = |airborne_for: i32| Watched {
            airborne_for,
            ..Watched::default()
        };
        let jumping = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&in_the_air),
            15,
            &catalog,
            &watched(5),
        );
        assert!(!jumping.they_are_aloft);
        assert!(matches!(
            jumping.threat,
            Threat::Incoming {
                commitment: Commitment::Jump,
                ..
            }
        ));
        // Up for 60 ticks when seen, in one state after another: longer than a jump lasts.
        let staying = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&in_the_air),
            15,
            &catalog,
            &watched(60),
        );
        assert!(staying.they_are_aloft);
        assert_eq!(staying.threat, Threat::None);
        assert_eq!(staying.their_free_in, 0);
    }

    #[test]
    fn someone_on_a_jump_is_where_its_arc_has_it() {
        // Its character's jumps go 100 up in 20 ticks: they leave the floor at 10 a tick.
        let fall = Some(JumpArc {
            rise_ticks: 20,
            air_ticks: 40,
            peak_height: 100,
            ..JumpArc::default()
        });
        // Seen 10 ticks ago leaving the floor, coming nearer at 3 a tick.
        let jump = SeenJump::seen(0, 160, fall, 10, 48).expect("its jumps were measured");
        assert_eq!(jump.lands_in(), 30);
        assert_eq!(jump.height_in(0), 75, "a quarter of the way: three quarters of the top");
        assert_eq!(jump.height_in(10), 100, "halfway");
        assert_eq!(jump.height_in(30), 0, "landed");
        assert_eq!(jump.height_in(60), 0);
        assert_eq!(jump.nearer_in(10), 30, "three units a tick");
        assert_eq!(jump.nearer_in(60), 90, "and no farther once it has landed");
        // Seen at the top of a second jump made in the air, 150 up: it has that far to fall,
        // which takes longer than from the top of one jump.
        let again = SeenJump::seen(150, 0, fall, 10, 0).expect("its jumps were measured");
        assert_eq!(again.lands_in(), 15, "25 ticks from the top, of which 10 are gone");
        assert_eq!(again.height_in(0), 125);
        // Nothing measured of how it falls: nothing is said of where it will be.
        assert_eq!(SeenJump::seen(150, 0, None, 10, 0), None);
    }

    #[test]
    fn nobody_seen_is_nobody_to_fear() {
        let situation = Situation::read(
            &sight_with_me_at(0),
            None,
            None,
            15,
            &MoveCatalog::empty(),
            &Watched::default(),
        );
        assert!(!situation.opponent_seen);
        assert_eq!(situation.threat, Threat::None);
    }

    #[test]
    fn a_player_by_the_edge_behind_it_is_cornered() {
        let sight = sight_with_me_at(-280);
        let standing = opponent(BodySight {
            spot: Spot { x: -100, y: 0 },
            ..BodySight::default()
        });
        let situation = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&standing),
            15,
            &MoveCatalog::empty(),
            &Watched::default(),
        );
        assert!(situation.cornered);
        assert!(!situation.they_are_cornered);
    }

    /// A strike that can first hit 20 ticks in, for 4, reaches 80 forward and holds its
    /// player 50.
    fn slow_strike() -> MoveReading {
        crate::move_reading::catalog_reading(&slow_strike_profile(), &BodySight::default(), &MoveCatalog::empty())
    }

    /// The catalog's profile of [`slow_strike`].
    fn slow_strike_profile() -> mugen_characters::AttackProfile {
        mugen_characters::AttackProfile {
            state: 200,
            kind: mugen_characters::AttackKind::Strike,
            level: mugen_characters::AttackLevel::Normal,
            startup: 20,
            active: 4,
            duration: 50,
            reach: mugen_characters::Extent {
                back: 0,
                front: 80,
                top: -60,
                bottom: -40,
            },
            farthest_front: 80,
            ends_forward: 0,
            projectile_speed: 0,
            damage: 70,
            guard_damage: 5,
            guarded_by: Default::default(),
            hits: Default::default(),
            knocks_down: false,
            known: mugen_characters::Known {
                startup: true,
                reach: true,
                duration: true,
                damage: true,
                guard: true,
            },
            length_varies: false,
        }
    }

    #[test]
    fn an_attack_seen_that_does_not_reach_is_an_opening_and_one_that_does_is_coming() {
        let attack = slow_strike();
        // Seen 16 ticks into it, with the player's body 60 from its axis: it lands in 4.
        let (threat, seen) = seen_attacking(&attack, 16, 60, Touched::No);
        assert_eq!(
            threat,
            Threat::Incoming {
                commitment: Commitment::Strike,
                ticks: 4
            }
        );
        let seen = seen.expect("the move it was seen making");
        assert_eq!((seen.threat.damage, seen.short_by, seen.hits_for), (70, -20, 8));
        // From 120 away it reaches nobody, and is under way until it can hit, in 4: its
        // player isn't open while it is.
        let (threat, seen) = seen_attacking(&attack, 16, 120, Touched::No);
        assert_eq!(
            threat,
            Threat::UnderWay {
                commitment: Commitment::Strike,
                ticks: 4
            }
        );
        assert_eq!(seen.map(|seen| seen.short_by), Some(40));
        // Once it can hit and still reaches nobody, its player is held by it for 28 more
        // ticks, and what it hits with is still there to walk into.
        let (threat, seen) = seen_attacking(&attack, 22, 120, Touched::No);
        assert_eq!(threat, Threat::Open { ticks: 28 });
        assert_eq!(seen.map(|seen| seen.short_by), Some(40));
    }

    /// An attack its catalog has, made in the air, is over when its player lands: once what it
    /// hits with is put away, it is a body coming down, and never a recovery held for as long as
    /// the catalog says the move lasted from one height. On the ground it leaves its player open
    /// for as long as the catalog says.
    #[test]
    fn an_attack_its_catalog_has_made_in_the_air_is_read_as_ending_when_it_lands() {
        const DELAY: i32 = 4;
        const SEEN_FAR: i32 = 120;
        // Seen 30 ticks into it, 34 by now: past what it hits with (24), short of its 50.
        let in_the_air = BodySight {
            state: 200,
            state_type: StateType::Air,
            move_type: MoveType::Attack,
            in_own_states: true,
            state_time: 30,
            ..BodySight::default()
        };
        let read = |body: &BodySight, landing: Option<i32>| {
            let reading = crate::move_reading::catalog_reading(&slow_strike_profile(), body, &MoveCatalog::empty());
            let doing = threat_of(
                body,
                DELAY,
                &MoveCatalog::empty(),
                Some(reading),
                SEEN_FAR,
                Touched::No,
                EndsIn { landing, held: None },
            );
            (reading.ends_on_landing, doing.threat)
        };
        let lands_in = 6;
        assert_eq!(
            read(&in_the_air, Some(lands_in)),
            (
                true,
                Threat::Incoming {
                    commitment: Commitment::Jump,
                    ticks: lands_in
                }
            )
        );
        assert_eq!(read(&in_the_air, Some(-2)), (true, Threat::None), "landed by now");
        let on_the_ground = BodySight {
            state_type: StateType::Standing,
            ..in_the_air
        };
        assert_eq!(read(&on_the_ground, None), (false, Threat::Open { ticks: 50 - 34 }));
    }

    /// Someone seen held is held for as long as what is known of it says: the computer's own
    /// hit that holds it on its feet, from when it landed; else how long it was watched held from
    /// entering the state it is seen in; else the stand-in. Once that is over, it is free.
    /// A hold its files write to last for good is held past the tick after the last its level
    /// plans for, and no further: what follows it is added to it, and nothing it plans can tell
    /// the difference. What was watched is ticks of a round, and stands as it is.
    #[test]
    fn a_hold_as_long_as_any_is_held_one_tick_past_the_horizon() {
        const DELAY: i32 = 4;
        const HORIZON: i32 = 21;
        let being_hit = BodySight {
            state: 5001,
            state_type: StateType::Standing,
            move_type: MoveType::BeingHit,
            in_own_states: true,
            state_time: 3,
            ..BodySight::default()
        };
        let for_good = OwnHit {
            landed_ago: 10,
            holds_for: i32::MAX,
        };
        let watched = Watched {
            my_hit: Some(for_good),
            seen_at: 1000,
            horizon: HORIZON,
            ..Watched::default()
        };
        let left = held_left(&being_hit, DELAY, &watched);
        assert_eq!(left, Some(HORIZON + 1));
        let ends = EndsIn {
            landing: None,
            held: left,
        };
        let doing = threat_of(&being_hit, DELAY, &MoveCatalog::empty(), None, 0, Touched::No, ends);
        assert_eq!(doing.threat, Threat::Open { ticks: HORIZON + 1 });
        assert_eq!(doing.free_in, Some(HORIZON + 1));
        // A short one is as long as it is.
        let short = Watched {
            my_hit: Some(OwnHit {
                landed_ago: 10,
                holds_for: 20,
            }),
            ..watched
        };
        assert_eq!(held_left(&being_hit, DELAY, &short), Some(10));
        // Watched lying down for longer than the horizon: as long as it was watched.
        const LIES_FOR: i32 = 60;
        let lying = BodySight {
            state: 5110,
            state_type: StateType::LyingDown,
            move_type: MoveType::Idle,
            state_time: 0,
            ..being_hit
        };
        let mut held = HeldTimes::default();
        held.take_in(Some(&lying), 100);
        held.take_in(Some(&BodySight::default()), 100 + LIES_FOR as u32);
        let watched_lying = Watched {
            held: Some(&held),
            my_hit: None,
            seen_at: 1000,
            ..watched
        };
        assert_eq!(held_left(&lying, DELAY, &watched_lying), Some(LIES_FOR - DELAY));
    }

    #[test]
    fn someone_seen_held_is_held_as_long_as_its_own_hit_or_what_was_watched_says() {
        const DELAY: i32 = 4;
        let being_hit = BodySight {
            state: 5001,
            state_type: StateType::Standing,
            move_type: MoveType::BeingHit,
            in_own_states: true,
            state_time: 3,
            ..BodySight::default()
        };
        let lying = BodySight {
            state: 5110,
            state_type: StateType::LyingDown,
            move_type: MoveType::Idle,
            state_time: 20,
            ..being_hit
        };
        let mut held = HeldTimes::default();
        // Watched once lying down for 60 ticks from entering the state.
        held.take_in(Some(&lying), 100);
        held.take_in(
            Some(&BodySight {
                state: 0,
                state_type: StateType::Standing,
                move_type: MoveType::Idle,
                ..lying
            }),
            140,
        );
        let read = |body: &BodySight, my_hit: Option<OwnHit>| {
            let watched = Watched {
                held: Some(&held),
                my_hit,
                seen_at: 1000,
                ..Watched::default()
            };
            let ends = EndsIn {
                landing: None,
                held: held_left(body, DELAY, &watched),
            };
            threat_of(body, DELAY, &MoveCatalog::empty(), None, 0, Touched::No, ends).threat
        };
        // Its own hit landed 10 ticks ago and holds for 20: 10 more.
        let hit = OwnHit {
            landed_ago: 10,
            holds_for: 20,
        };
        assert_eq!(read(&being_hit, Some(hit)), Threat::Open { ticks: 10 });
        // Over by now: free.
        let over = OwnHit { landed_ago: 22, ..hit };
        assert_eq!(read(&being_hit, Some(over)), Threat::None);
        // Landed after the tick seen, or long before the hold seen: not the hit seen holding it.
        let unseen = OwnHit { landed_ago: 2, ..hit };
        assert_eq!(read(&being_hit, Some(unseen)), Threat::Open { ticks: HELPLESS_TICKS });
        // Down: 60 from entering, 20 of it seen spent and 4 since.
        assert_eq!(read(&lying, None), Threat::Down { ticks: 36 });
        assert_eq!(
            read(&lying, Some(hit)),
            Threat::Down { ticks: 36 },
            "no hit holds it down"
        );
    }

    #[test]
    fn an_attack_past_its_first_tick_has_landed_or_missed_unless_it_is_being_guarded() {
        let attack = slow_strike();
        let past = attack.startup + 2;
        let hit = seen_attacking(&attack, past, 60, Touched::Hit);
        assert_eq!(hit, (Threat::None, None), "it is the one that hit");
        let missed = seen_attacking(&attack, past, 60, Touched::No);
        assert_eq!(missed, (Threat::None, None), "in reach, and nobody was touched");
        let guarded = seen_attacking(&attack, past, 60, Touched::Guarding);
        assert!(matches!(guarded.0, Threat::Incoming { ticks: 0, .. }), "it goes on");
    }

    #[test]
    fn someone_lying_down_is_down_and_someone_being_hit_is_open() {
        let sight = sight_with_me_at(0);
        let catalog = MoveCatalog::empty();
        let lying = opponent(BodySight {
            spot: Spot { x: 80, y: 0 },
            state_type: StateType::LyingDown,
            ..BodySight::default()
        });
        let situation = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&lying),
            15,
            &catalog,
            &Watched::default(),
        );
        assert!(matches!(situation.threat, Threat::Down { .. }));
        let hit = opponent(BodySight {
            spot: Spot { x: 80, y: 0 },
            move_type: MoveType::BeingHit,
            ..BodySight::default()
        });
        let situation = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&hit),
            15,
            &catalog,
            &Watched::default(),
        );
        assert!(matches!(situation.threat, Threat::Open { .. }));
        assert!(situation.they_are_being_hit);
    }

    #[test]
    fn a_body_is_as_near_and_as_tall_as_the_screen_shows_it() {
        let sight = sight_with_me_at(0);
        let crouching = OpponentSight {
            body: BodySight {
                spot: Spot { x: 100, y: 0 },
                state_type: StateType::Crouching,
                ..BodySight::default()
            },
            area: Area {
                left: 88,
                top: -45,
                right: 110,
                bottom: 0,
            },
            ..OpponentSight::default()
        };
        let situation = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&crouching),
            0,
            &MoveCatalog::empty(),
            &Watched::default(),
        );
        assert_eq!(situation.their_near_edge, 12, "not the 30 its constants give it");
        assert_eq!(situation.body_gap(), 88);
        assert_eq!((situation.their_top_up, situation.their_bottom_up), (45, 0));
        assert_eq!(situation.my_near_edge, 15, "the player's own, as shown");
        assert_eq!(situation.my_body_gap(), 85);
        // One that shows nothing is as big as its constants say.
        let unshown = opponent(crouching.body);
        let situation = Situation::read(
            &sight,
            sight.faced_enemy(),
            Some(&unshown),
            0,
            &MoveCatalog::empty(),
            &Watched::default(),
        );
        assert_eq!(situation.their_near_edge, 30);
        assert_eq!(situation.their_top_up, 120);
    }

    /// What a side of players with these bars, in thousandths, comes to.
    fn side(bars: &[i32]) -> SideLife {
        let mut players = [None; 4];
        for (player, bar) in players.iter_mut().zip(bars) {
            *player = Some(*bar);
        }
        SideLife::of(players)
    }

    /// Of two sides, the one their ratings give a round the clock ends to: `None` for a draw.
    fn rated_winner(first: SideLife, second: SideLife) -> Option<usize> {
        match first.rating.cmp(&second.rating) {
            std::cmp::Ordering::Greater => Some(0),
            std::cmp::Ordering::Less => Some(1),
            std::cmp::Ordering::Equal => None,
        }
    }

    /// The side the time-over rule gives the round to on these bars, written from the rule itself: each
    /// side's share of a bar, averaged over its players and rounded to the thousandth, halves
    /// up; the larger share wins, and of two alike, the side whose players all have their whole
    /// bar when the other's don't. `None` for a draw.
    fn time_over_winner(first: &[i32], second: &[i32]) -> Option<usize> {
        let share = |bars: &[i32]| (bars.iter().sum::<i32>() as f64 / bars.len() as f64).round() as i32;
        let whole = |bars: &[i32]| bars.iter().all(|bar| *bar >= WHOLE_LIFE);
        let shares = [share(first), share(second)];
        if shares[0] != shares[1] {
            return Some(if shares[0] > shares[1] { 0 } else { 1 });
        }
        let wholes = [whole(first), whole(second)];
        if wholes[0] != wholes[1] {
            return Some(if wholes[0] { 0 } else { 1 });
        }
        None
    }

    #[test]
    fn a_side_with_the_larger_share_of_its_life_left_is_rated_higher() {
        assert!(side(&[600]).rating > side(&[550]).rating);
        // Its players' shares are averaged: two at 600 and 500 come to 550.
        assert!(side(&[600, 500]).rating > side(&[540]).rating);
        assert!(side(&[600, 500]).rating < side(&[560]).rating);
        // Not added up: two players with 400 each have less left than one with 500.
        assert!(side(&[400, 400]).rating < side(&[500]).rating);
        assert_eq!(side(&[600, 500]).life, 550);
    }

    #[test]
    fn sides_with_equal_shares_are_rated_alike_and_neither_is_ahead() {
        assert_eq!(side(&[600, 400]).rating, side(&[500]).rating);
        assert_eq!(side(&[1000, 999]).rating, side(&[999, 1000]).rating);
        // A share of 998.5 thousandths rounds up to 999.
        assert_eq!(side(&[998, 999]).rating, side(&[999]).rating);
        assert_eq!(rated_winner(side(&[700]), side(&[700])), None);
        // But a side with all its life beats one whose share only rounds to a whole bar.
        assert!(side(&[1000]).rating > side(&[1000, 999]).rating);
        assert_eq!(side(&[1000, 1000]).rating, side(&[1000]).rating);
        // Nobody seen is no side with all its life.
        assert_eq!(SideLife::of([None::<i32>; 2]), SideLife::default());
    }

    #[test]
    fn a_player_ahead_of_its_enemy_is_behind_beside_a_partner_far_down() {
        let mut sight = sight_with_me_at(-100);
        sight.me.body.life = 800;
        let enemy = opponent(BodySight {
            spot: Spot { x: 100, y: 0 },
            life: 700,
            ..BodySight::default()
        });
        let read = |sight: &Sight| {
            Situation::read(
                sight,
                sight.faced_enemy(),
                Some(&enemy),
                0,
                &MoveCatalog::empty(),
                &Watched::default(),
            )
        };
        let alone = read(&sight);
        assert!(alone.my_side_rating > alone.their_side_rating);
        // Both bars count: 800 and 200 come to 500, against the enemy's 700.
        sight.partner_life = Some(200);
        let partnered = read(&sight);
        assert_eq!(partnered.my_side_life, 500);
        assert!(partnered.my_side_rating < partnered.their_side_rating);
        // And a partner with all its life puts a player behind its enemy ahead.
        sight.me.body.life = 650;
        sight.partner_life = Some(1000);
        let carried = read(&sight);
        assert!(carried.my_side_rating > carried.their_side_rating);
    }

    #[test]
    fn the_rating_gives_the_round_to_whom_the_time_over_rule_does() {
        let bars = [0, 1, 2, 333, 499, 500, 501, 997, 998, 999, 1000];
        let mut sides: Vec<Vec<i32>> = bars.iter().map(|bar| vec![*bar]).collect();
        for first in bars {
            for second in bars {
                sides.push(vec![first, second]);
            }
        }
        for first in &sides {
            for second in &sides {
                assert_eq!(
                    rated_winner(side(first), side(second)),
                    time_over_winner(first, second),
                    "{first:?} against {second:?}"
                );
            }
        }
    }
}
