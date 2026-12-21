//! What can meet a take-off's landing, priced once at the take-off.
//!
//! A candidate that leaves the ground, a plain jump or a jump-in with its air move planned at take-off,
//! touches down `T` ticks from now, where the planner already reckons its jump to end. From then the
//! engine leaves its player open for a while, as the character's own landing rehearsal measured it: an
//! attack that has to be guarded crouching meets it until it could first crouch to guard, `[T, T + C)`;
//! a throw until it could first act, `[T, T + A)`. An attack it could guard standing is not charged here:
//! after an air move that is one tick, after a plain jump none, and this version leaves it out.
//!
//! Of the opponent's starts of such a kind, those whose active ticks meet that span and that reach where
//! the jump ends are counted, past the exchange's window too: those are what a landing is exposed to. The
//! kind is taken to begin once, with its share in this situation, placed at the window's density of one
//! start a tick in the exchange's window: the chance one of them meets the landing is the share times the starts
//! that do over the window's ticks (no more than all of them). Summed over the kinds, no more than sure,
//! that is a probability, and what a hit of the kind's expected moves takes, as the valuation charges any
//! hit, is the loss it brings. A reading of our own: nothing measured says a landing is met so.
//!
//! A jump-in whose air move touches holds the opponent, so it is charged only as often as its move doesn't
//! touch: as the contact record for that move against this opponent bore it out, where it has attempts of
//! its own; where it hasn't, by what the planner's reach promises, but never more than even odds.
//!
//! The candidate's own landing term, what the valuation already charged for those very starts, is left
//! out of it while it is weighed, and the price is charged in its place: one charge for one event.
//!
//! The price starts from half of that probability ([`prior_of`]), the prior mean, and what is learned
//! of how often this opponent meets the computer's landings ([`crate::landing_rates`]) is added to it
//! unchanged: `(s·½·p0 + k) / (s + n)`.

use std::ops::Range;

use mugen_characters::landing_facts::{LandingSource, LANDING_TICKS_PRIOR};
use mugen_expressions::StateType;

use super::{Against, Opposition, PlainMotion, Planner, Prospect, SURE, TAKEN_WEIGHT};
use crate::contact::{chance_with, ContactCell};
use crate::landing_rates::{self, TakeOff};
use crate::quotient::quotient;
use crate::situation::Threat;
use crate::{Action, Commitment, Preparation, MOTION_FRACTION, WHOLE_KIND};

/// A probability, in parts of this many.
pub(crate) const PROBABILITY_ONE: i64 = 1 << 16;
/// Where the character's rehearsal holds no landing: the stock landing's four updates from touchdown to
/// control, after which it can crouch to guard; and after an air move, act.
const STOCK_CROUCH_GUARD_TICKS: i32 = LANDING_TICKS_PRIOR;
const STOCK_ACT_AFTER_AIR_MOVE: i32 = LANDING_TICKS_PRIOR;
/// After a plain jump the stock character keeps control in the air: it can act on the tick it lands.
const STOCK_ACT_AFTER_PLAIN_JUMP: i32 = 0;
/// The most a jump-in's move with no attempt of its own against this opponent is taken to touch, for its
/// landing: even odds, the edge of what the contact record counts as within a move's reach. Its reach is
/// where its boxes are, not whether they meet the opponent: jump-ins priced sure were seen never to touch.
const UNPROVEN_TOUCH_MOST: i32 = SURE / 2;
/// The kinds a landing is charged for: what has to be guarded crouching, and throws.
const CHARGED: [Commitment; 2] = [Commitment::Low, Commitment::Throw];

/// How much of its own probability a landing is priced from before anything is seen of this opponent:
/// half. A choice made from development runs, not a measured constant: the whole probability overstated
/// the risk against opponents who don't punish landings, and a quarter or none of it was harmful at the
/// hardest level. What is learned of this opponent is added to it as it is.
const PRIOR_SHARE_NUMERATOR: i64 = 1;
const PRIOR_SHARE_DENOMINATOR: i64 = 2;

/// The prior mean for a landing whose probability of being met is `probability`: the share of it the
/// two constants above make.
fn prior_of(probability: i64) -> i64 {
    probability * PRIOR_SHARE_NUMERATOR / PRIOR_SHARE_DENOMINATOR
}

/// Where a landing's numbers come from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum SpanSource {
    /// The character's landing rehearsal saw control come back.
    #[default]
    Measured,
    /// It saw none within its probe: the probe's whole length.
    NoControlSeen,
    /// It holds nothing for this landing: the stock numbers.
    Stock,
}

/// A landing, in ticks from now: touchdown, and the ticks after it until a crouching guard is possible and
/// until its player can act.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct LandingSpan {
    pub touchdown: i32,
    pub crouch_guard: i32,
    pub act: i32,
    pub source: SpanSource,
}

impl LandingSpan {
    /// The ticks after touchdown a kind meets the landing for: until it could crouch to guard, for what has
    /// to be guarded crouching; until it could act, for a throw; none for anything else.
    pub(crate) fn ticks_for(&self, commitment: Commitment) -> i32 {
        match commitment {
            Commitment::Low => self.crouch_guard,
            Commitment::Throw => self.act,
            _ => 0,
        }
    }

    /// The ticks from now on which a move of `commitment` that can first hit `lands_after` ticks after it
    /// begins and stays active `active` ticks may begin and be active while the landing is open to it:
    /// `b ≥ 0`, `b + lands_after < touchdown + ticks` and `b + lands_after + active > touchdown`.
    pub(crate) fn meeting_starts(&self, commitment: Commitment, lands_after: i32, active: i32) -> Range<i32> {
        let ticks = self.ticks_for(commitment);
        if ticks <= 0 {
            return 0..0;
        }
        let first = (self.touchdown - lands_after - active.max(1) + 1).max(0);
        let last = self.touchdown + ticks - lands_after;
        first..last.max(first)
    }
}

/// What can meet one landing, and what it is priced at.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Exposure {
    /// Its probability (p0), in [`PROBABILITY_ONE`]ths: the chance one start of the kinds charged meets the
    /// landing, times the chance the jump-in's move doesn't touch; and the one priced: the estimate from
    /// this opponent's counts where the decision weighs with them, the prior mean otherwise, each from the
    /// prior mean ([`prior_of`]).
    pub probability: i64,
    pub priced: i64,
    /// The part of the probability left had the opponent stood where he is (no start reaching only because
    /// he walks in), on the same terms: the rest of it needs him to walk in.
    pub standing: i64,
    /// What a hit then takes, in thousandths of the player's life (D).
    pub loss: i32,
    /// The starts that meet it and reach, by kind (lows, throws), over the moves that stand for each.
    pub starts: [i32; 2],
    /// Of those, the starts that reach only because the opponent walks in before it begins them.
    pub walked_in: i32,
    /// Some start of a kind charged meets the landing and reaches there: an opportunity to count
    /// ([`crate::landing_rates`]).
    pub eligible: bool,
    /// For a jump-in, the chance its move touches, in 256ths, and whether that came from the move's own
    /// attempts against this opponent (else from its reach, capped).
    pub touch: i32,
    pub touch_from_record: bool,
    pub source: SpanSource,
    /// Its cell among the counts: kind of take-off, and whether the opponent was seen reeling, guard-stunned
    /// or down.
    pub cell: u8,
    /// For how many ticks from touchdown the landing is open to what is charged: the later of a crouching
    /// guard and acting.
    pub open_for: u8,
}

impl Exposure {
    /// What is charged, in thousandths of the player's life: the probability priced times the loss.
    #[cfg(test)]
    pub(crate) fn cost(&self) -> i32 {
        (self.priced * self.loss as i64 / PROBABILITY_ONE) as i32
    }

    /// The same in points of score, as a hit is charged: rounded once, at the end.
    pub(crate) fn points(&self) -> i32 {
        (TAKEN_WEIGHT as i64 * self.priced * self.loss as i64 / PROBABILITY_ONE) as i32
    }
}

impl Planner<'_> {
    /// The landing of a plain jump made as `action` from the ground now: the planner's touchdown, and the
    /// rehearsal's landing in that direction; the stock numbers where the rehearsal holds none. `None` for
    /// anything else, a jump begun in the air or in a mode, and one the rehearsal saw never come down.
    pub(crate) fn plain_jump_span(&self, action: Action) -> Option<LandingSpan> {
        let direction = jump_direction(action)?;
        if self.situation.me.body.state_type == StateType::Air || self.mode().is_some() || !self.situation.me.control {
            return None;
        }
        let jump = &self.my_brief.jump;
        let touchdown = jump.take_off_ticks + jump.air_ticks;
        let landing = self.mine.landing().jumps.get(direction)?;
        let (crouch_guard, act, source) = match landing.source {
            LandingSource::Measured | LandingSource::NoControlSeen => {
                let act = if landing.control_aloft {
                    0
                } else {
                    landing.landing_ticks
                };
                let source = if landing.source == LandingSource::Measured {
                    SpanSource::Measured
                } else {
                    SpanSource::NoControlSeen
                };
                (landing.landing_ticks, act, source)
            }
            LandingSource::Prior => (STOCK_CROUCH_GUARD_TICKS, STOCK_ACT_AFTER_PLAIN_JUMP, SpanSource::Stock),
            LandingSource::LeftOut => return None,
        };
        Some(LandingSpan {
            touchdown,
            crouch_guard,
            act,
            source,
        })
    }

    /// The landing of `prospect` when it is a jump-in from the ground: where its jump touches down, and the
    /// landing the rehearsal measured after its air move, where it saw that move ride the jump's arc; the
    /// stock numbers where it didn't. `None` for anything else.
    pub(super) fn jump_in_span(&self, prospect: &Prospect) -> Option<LandingSpan> {
        let jumps_in =
            prospect.preparation == Preparation::JumpIn && prospect.moving.is_none() && prospect.start.is_some();
        if !jumps_in || self.off_the_floor() || self.mode().is_some() {
            return None;
        }
        let touchdown = prospect.mine.touchdown?;
        let measured = self
            .mine
            .landing()
            .air_moves
            .iter()
            .find(|landing| landing.move_index == prospect.index && landing.rides_the_arc)
            .filter(|landing| matches!(landing.source, LandingSource::Measured | LandingSource::NoControlSeen));
        let (crouch_guard, act, source) = match measured {
            Some(landing) => {
                let source = if landing.source == LandingSource::Measured {
                    SpanSource::Measured
                } else {
                    SpanSource::NoControlSeen
                };
                (landing.landing_ticks, landing.landing_ticks, source)
            }
            None => (STOCK_CROUCH_GUARD_TICKS, STOCK_ACT_AFTER_AIR_MOVE, SpanSource::Stock),
        };
        Some(LandingSpan {
            touchdown,
            crouch_guard,
            act,
            source,
        })
    }

    /// How far the opponent can walk in before it begins something `begun` ticks from now, at the forward walk its
    /// catalog measured: a landing is that long away, and one standing out of reach needn't stay there (as the
    /// keep-out sweep doesn't). Nothing with no walk measured.
    fn walked_in(&self, begun: i32) -> i32 {
        self.their_brief.walk_forward * begun.max(0) / MOTION_FRACTION
    }

    /// How often a jump-in's move at `index`, guessed as `guess` and weighed to reach `reaches` times in 256,
    /// touches the opponent, for its landing: as its own attempts against this opponent in that cell bore it
    /// out (the calibration on what its reach promised, as often as its buttons lead to it), where it has
    /// any; else what it is weighed to reach, no more than [`UNPROVEN_TOUCH_MOST`]. And which of the two.
    pub(crate) fn touch_chance(&self, index: u16, cell: ContactCell, promised: i32, reaches: i32) -> (i32, bool) {
        match self.contact.own_calibration(index, cell) {
            Some(calibration) => {
                let acceptance = self.experiences.of(index).acceptance();
                (chance_with(calibration, promised) * acceptance / SURE, true)
            }
            None => (reaches.clamp(0, UNPROVEN_TOUCH_MOST), false),
        }
    }

    /// What can meet `span`: for each kind charged, each move that stands for it, the starts that meet the
    /// span and of which `reaches` says they reach (given the tick it begins, the tick it can first hit
    /// and the move), weighed by the kind's share in this situation and the move's part of its kind, at the
    /// window's density; and the loss given a hit. The part of the time something seen coming or under way
    /// is answered instead keeps its own valuation; a jump-in's move touching `touch` times in 256 holds the
    /// opponent that often.
    pub(super) fn exposure(
        &self,
        opposition: &Opposition,
        span: LandingSpan,
        reaches: impl Fn(i32, i32, &Against, i32) -> bool,
        touch: i32,
    ) -> Exposure {
        let shares = &self.their_shares.each;
        let total = shares.iter().map(|share| *share as i64).sum::<i64>().max(1);
        let (mut met, mut met_loss, mut met_standing) = (0i64, 0i64, 0i64);
        let mut exposure = Exposure {
            source: span.source,
            open_for: span.crouch_guard.max(span.act).clamp(0, u8::MAX as i32) as u8,
            touch,
            ..Exposure::default()
        };
        for (place, commitment) in CHARGED.iter().enumerate() {
            let share = quotient(shares[commitment.index()] as i64 * PROBABILITY_ONE, total);
            for (against, weight) in opposition.kinds[commitment.index()].weighed() {
                let theirs = &against.theirs;
                let mut walked_in = 0i64;
                let starts = span
                    .meeting_starts(*commitment, theirs.lands_after, theirs.active)
                    .filter(|begun| {
                        let walked = self.walked_in(*begun);
                        let reached = reaches(*begun, begun + theirs.lands_after, against, walked);
                        walked_in += (reached && !reaches(*begun, begun + theirs.lands_after, against, 0)) as i64;
                        reached
                    })
                    .count() as i64;
                exposure.walked_in += walked_in as i32;
                exposure.starts[place] += starts as i32;
                exposure.eligible |= starts > 0;
                // One start over its places: the window's ticks and the unseen ticks before now (each place
                // then weighs 1/(24 + unseen), as the valuation's do).
                let places = theirs.positions().max(1) as i64;
                let part = quotient(share * weight as i64 * starts.min(places), WHOLE_KIND as i64 * places);
                met += part;
                met_loss += part * against.damage as i64;
                // A walk can only add starts that reach: those that reach with him standing are the rest.
                met_standing += quotient(
                    share * weight as i64 * (starts - walked_in).min(places),
                    WHOLE_KIND as i64 * places,
                );
            }
        }
        if met == 0 {
            return exposure;
        }
        exposure.loss = quotient(met_loss, met) as i32;
        // What is seen coming or under way is answered as it is, as often as it surely is.
        let unseen = match self.situation.threat {
            Threat::Incoming { .. } | Threat::UnderWay { .. } => (SURE - self.situation.threat_weight).max(0),
            _ => SURE,
        };
        let missed = (SURE - touch).clamp(0, SURE) as i64;
        exposure.probability = met.min(PROBABILITY_ONE) * unseen as i64 / SURE as i64 * missed / SURE as i64;
        exposure.standing = met_standing.min(PROBABILITY_ONE) * unseen as i64 / SURE as i64 * missed / SURE as i64;
        exposure.priced = exposure.probability;
        exposure
    }

    /// Whether the opponent was seen reeling, guard-stunned or down at this decision: the other half of
    /// a landing's cell.
    fn seen_held(&self) -> bool {
        let situation = self.situation;
        situation.they_are_being_hit
            || matches!(situation.threat, Threat::Down { .. })
            || situation.they_are_guarding && situation.their_free_in > 0
    }

    /// `exposure` of a take-off of `take_off`, priced: by the estimate for its cell from this opponent's
    /// counts, where the decision weighs with them, by the prior mean otherwise ([`prior_of`]).
    fn priced(&self, mut exposure: Exposure, take_off: TakeOff) -> Exposure {
        exposure.cell = landing_rates::cell_of(take_off, self.seen_held()) as u8;
        let prior = prior_of(exposure.probability);
        exposure.priced = match self.landing_rates {
            Some(rates) => rates.estimate(exposure.cell as usize, prior),
            None => prior,
        };
        exposure
    }

    /// What can meet the landing of a plain jump made as `action` and moving its player as `motion`:
    /// whatever begins where it reaches the player as the jump has carried it by the tick it can first hit,
    /// or once its player has walked in. `None` where the jump has no landing to price.
    pub(super) fn plain_landing(&self, opposition: &Opposition, span: LandingSpan, motion: PlainMotion) -> Exposure {
        let reaches = |begun: i32, lands: i32, against: &Against, walked: i32| {
            against.theirs.short_by <= motion.moved_by(lands) + walked || begun >= against.theirs.reaches_from
        };
        self.priced(self.exposure(opposition, span, reaches, 0), TakeOff::Plain)
    }

    /// What can meet the landing of the jump-in `prospect`: whatever reaches where it ends as the planner
    /// reckons it (where its move leaves it), or begins once its player has walked in; as often as its move
    /// doesn't touch.
    pub(super) fn jump_in_landing(&self, opposition: &Opposition, span: LandingSpan, prospect: &Prospect) -> Exposure {
        let ends_nearer = prospect.mine.ends_nearer;
        let reaches = |begun: i32, _lands: i32, against: &Against, walked: i32| {
            against.theirs.short_by <= ends_nearer + walked || begun >= against.theirs.reaches_from
        };
        // A contact given for the move, as a string's or an answer's weighing gives it, is what it touches.
        let (touch, from_record) = match prospect.touch_given {
            Some(given) => (given.clamp(0, SURE), false),
            None => self.touch_chance(
                prospect.index,
                prospect.guess.cell,
                prospect.guess.promised as i32,
                prospect.reaches,
            ),
        };
        let mut exposure = self.exposure(opposition, span, reaches, touch);
        exposure.touch_from_record = from_record;
        self.priced(exposure, TakeOff::JumpIn)
    }
}

/// Which of the rehearsal's plain jumps `action` is (up, forward, back, as the landing facts keep
/// them); `None` for anything but a plain jump.
fn jump_direction(action: Action) -> Option<usize> {
    match action {
        Action::JumpUp => Some(0),
        Action::JumpForward => Some(1),
        Action::JumpBack => Some(2),
        _ => None,
    }
}
