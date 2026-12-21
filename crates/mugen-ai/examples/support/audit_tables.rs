//! The tables an audit of the planner fills: candidates by what sort they are, with what they
//! were expected to be worth against what they came to.

use std::collections::BTreeMap;

use mugen_ai::{
    Action, Commitment, OutcomeParts, Preparation, TacticalContext, Threat, WeighedCandidate, WeighedDecision,
    WHOLE_LIFE,
};
use mugen_characters::MoveRole;

/// What the plain actions are called, in the order of their kinds.
const PLAIN_KINDS: [&str; 7] = [
    "wait",
    "guard-back",
    "guard-low",
    "walk-forward",
    "jump-forward",
    "jump-back",
    "jump-up",
];
/// What a move of each role is called.
const MOVE_KINDS: [(MoveRole, &str); MoveRole::COUNT] = [
    (MoveRole::Poke, "poke"),
    (MoveRole::Heavy, "heavy"),
    (MoveRole::Low, "low"),
    (MoveRole::Overhead, "overhead"),
    (MoveRole::AirAttack, "air-attack"),
    (MoveRole::Throw, "throw"),
    (MoveRole::Projectile, "projectile"),
    (MoveRole::Special, "special"),
    (MoveRole::Super, "super"),
    (MoveRole::Dash, "dash"),
    (MoveRole::BackDash, "back-dash"),
    (MoveRole::Utility, "utility"),
];

/// How many ways a move is set about, how many sorts of candidate that makes with the kinds of
/// action, and how many things can be seen of an opponent: what the sorts of two tables put
/// together are numbered with.
const PREPARATIONS: usize = 6;
const SORTS_OF_CANDIDATE: usize = Action::KINDS * PREPARATIONS;
const THREATS_BEFORE_COMING: usize = 3;
const THREATS: usize = THREATS_BEFORE_COMING + 2 * Commitment::COUNT;
/// Where "something seen coming" comes among what a decision most expects of its opponent:
/// after "no one thing" and each commitment.
const SEEN_COMING: usize = 1 + Commitment::COUNT;

/// The most a stretch of a fight can be worth either way: a whole life bar lost. An
/// expectation beyond it is of something that can't happen.
pub fn most_possible_worth() -> i64 {
    let whole_bar_lost = OutcomeParts {
        taken: WHOLE_LIFE,
        ..OutcomeParts::default()
    };
    whole_bar_lost.worth().abs() as i64
}

/// Candidates of one sort: how many, and the sums of what they were expected to be worth, of
/// what they came to, and of how far apart the two were.
#[derive(Clone, Copy, Default)]
pub struct Row {
    pub count: u64,
    pub expected: i64,
    pub real: i64,
    pub off: i64,
    /// How many were expected to be worth more than anything can be, and how far off the
    /// others were: one such expectation would otherwise be all a mean shows.
    pub beyond: u64,
    pub off_of_the_rest: i64,
}

impl Row {
    pub fn add(&mut self, expected: i32, real: i32) {
        let off = (expected as i64 - real as i64).abs();
        self.count += 1;
        self.expected += expected as i64;
        self.real += real as i64;
        self.off += off;
        if (expected as i64).abs() > most_possible_worth() {
            self.beyond += 1;
        } else {
            self.off_of_the_rest += off;
        }
    }

    pub fn rest(&self) -> u64 {
        self.count - self.beyond
    }
}

/// Picked candidates of decisions made in one sort of place: how many, what they were expected
/// to be worth, what they came to, and the regret.
#[derive(Clone, Copy, Default)]
pub struct RegretRow {
    pub count: u64,
    pub expected: i64,
    pub real: i64,
    pub regret: i64,
}

/// A sort of candidate or of decision: where it comes among the sorts, and what it is called.
pub type Sort = (usize, String);

pub fn kind_of(candidate: &WeighedCandidate) -> Sort {
    let kind = candidate.kind as usize;
    let name = match PLAIN_KINDS.get(kind) {
        Some(name) => name.to_string(),
        None => MOVE_KINDS
            .iter()
            .find(|(role, _)| PLAIN_KINDS.len() + role.index() == kind)
            .map_or("move".to_string(), |(_, name)| format!("move:{name}")),
    };
    (kind, name)
}

pub fn preparation_of(candidate: &WeighedCandidate) -> Sort {
    let (order, name) = match (candidate.plan.action, candidate.plan.preparation) {
        (Action::Move(_), Preparation::None) => (1, "move from here"),
        (Action::Move(_), Preparation::Crouch) => (2, "move after a crouch"),
        (Action::Move(_), Preparation::JumpIn) => (3, "move after a jump in"),
        (Action::Move(_), Preparation::Cancel) => (4, "move as a cancel"),
        (Action::Move(_), Preparation::TakeOff) => (5, "move after leaving the ground"),
        (Action::Move(_), Preparation::FromMode) => (6, "move from a mode"),
        (Action::Move(_), Preparation::SteerTo { .. }) => (7, "move after steering in a mode"),
        _ => (0, "plain action"),
    };
    (order, name.to_string())
}

pub fn context_of(decision: &WeighedDecision) -> Sort {
    let context = decision.context;
    let mut name = String::new();
    for near in [false, true] {
        for after_their_move in [false, true] {
            for on_the_back_foot in [false, true] {
                if TacticalContext::new(near, after_their_move, on_the_back_foot) == context {
                    name = format!(
                        "{}{}{}",
                        if near { "near" } else { "far" },
                        if after_their_move { ", after their move" } else { "" },
                        if on_the_back_foot { ", on the back foot" } else { "" }
                    );
                }
            }
        }
    }
    (context.index(), name)
}

pub fn threat_of(decision: &WeighedDecision) -> Sort {
    match decision.threat {
        Threat::None => (0, "nothing seen".to_string()),
        Threat::Open { .. } => (1, "an opening".to_string()),
        Threat::Down { .. } => (2, "lying down".to_string()),
        Threat::Incoming { commitment, .. } => (
            THREATS_BEFORE_COMING + commitment.index(),
            format!("coming: {commitment:?}"),
        ),
        Threat::UnderWay { commitment, .. } => (
            THREATS_BEFORE_COMING + Commitment::COUNT + commitment.index(),
            format!("under way: {commitment:?}"),
        ),
    }
}

/// What the shares a decision weighed with say the opponent begins: the commitment that has
/// half of them or more, when one has. A decision that answers something seen coming weighs
/// with no shares, and is sorted apart.
pub fn expectation_of(decision: &WeighedDecision) -> Sort {
    if matches!(decision.threat, Threat::Incoming { .. } | Threat::UnderWay { .. }) {
        return (SEEN_COMING, "something seen coming".to_string());
    }
    let shares = &decision.their_shares;
    let total: u32 = shares.iter().map(|share| *share as u32).sum();
    let most = Commitment::ALL
        .into_iter()
        .max_by_key(|commitment| shares[commitment.index()])
        .filter(|commitment| 2 * shares[commitment.index()] as u32 >= total.max(1));
    match most {
        Some(commitment) => (1 + commitment.index(), format!("mostly {commitment:?}")),
        None => (0, "no one thing".to_string()),
    }
}

/// Whether a decision was made while its player could do something: one made while it was
/// being hit, lying down or thrown is made helpless, and nothing it starts changes anything
/// until control is back.
pub fn freedom_of(decision: &WeighedDecision) -> Sort {
    if decision.helpless {
        (1, "helpless".to_string())
    } else {
        (0, "free".to_string())
    }
}

/// A sort of candidate with whether its decision was made free or helpless.
fn kind_and_freedom_of(candidate: &WeighedCandidate, decision: &WeighedDecision) -> Sort {
    let (kind_order, kind) = kind_of(candidate);
    let (order, freedom) = freedom_of(decision);
    (order * Action::KINDS + kind_order, format!("{freedom}: {kind}"))
}

/// A sort of candidate with what its decision most expected of the opponent.
fn kind_and_expectation_of(candidate: &WeighedCandidate, decision: &WeighedDecision) -> Sort {
    let (kind_order, kind) = kind_of(candidate);
    let (order, expectation) = expectation_of(decision);
    (order * Action::KINDS + kind_order, format!("{expectation}: {kind}"))
}

/// Every candidate played out, by each way of sorting them, and regret by where the decision
/// was made.
#[derive(Default)]
pub struct AuditTables {
    pub by_kind: BTreeMap<Sort, Row>,
    pub by_preparation: BTreeMap<Sort, Row>,
    pub by_context: BTreeMap<Sort, Row>,
    pub by_threat: BTreeMap<Sort, Row>,
    pub by_expectation: BTreeMap<Sort, Row>,
    pub by_expectation_and_kind: BTreeMap<Sort, Row>,
    pub picked_by_expectation_and_kind: BTreeMap<Sort, Row>,
    pub by_freedom: BTreeMap<Sort, Row>,
    pub picked_by_freedom_and_kind: BTreeMap<Sort, Row>,
    pub regret_by_freedom: BTreeMap<Sort, RegretRow>,
    pub regret_by_expectation: BTreeMap<Sort, RegretRow>,
    pub regret_by_context: BTreeMap<Sort, RegretRow>,
    pub regret_by_threat: BTreeMap<Sort, RegretRow>,
    pub regret_by_picked: BTreeMap<Sort, RegretRow>,
    pub regret_by_picked_and_best: BTreeMap<Sort, RegretRow>,
    pub regret_by_place: BTreeMap<Sort, RegretRow>,
}

impl AuditTables {
    /// Takes in a candidate of `decision` that came to `real`.
    pub fn add_candidate(&mut self, candidate: &WeighedCandidate, decision: &WeighedDecision, real: i32) {
        let expected = candidate.plan.expected;
        for (table, sort) in [
            (&mut self.by_kind, kind_of(candidate)),
            (&mut self.by_preparation, preparation_of(candidate)),
            (&mut self.by_context, context_of(decision)),
            (&mut self.by_threat, threat_of(decision)),
            (&mut self.by_expectation, expectation_of(decision)),
            (
                &mut self.by_expectation_and_kind,
                kind_and_expectation_of(candidate, decision),
            ),
            (&mut self.by_freedom, freedom_of(decision)),
        ] {
            table.entry(sort).or_default().add(expected, real);
        }
    }

    /// Takes in what the picked candidate of `decision` came to, the regret, and `best`, the
    /// candidate that came to most of those played out.
    pub fn add_regret(&mut self, decision: &WeighedDecision, best: &WeighedCandidate, real: i32, regret: i32) {
        let set_about = |candidate: &WeighedCandidate| {
            let (kind_order, kind) = kind_of(candidate);
            let (order, preparation) = preparation_of(candidate);
            (kind_order * PREPARATIONS + order, kind, preparation)
        };
        let (picked_order, picked_kind, picked_preparation) = set_about(&decision.picked);
        let (best_order, best_kind, best_preparation) = set_about(best);
        let picked_sort = (picked_order, format!("{picked_kind}, {picked_preparation}"));
        let pair_sort = (
            picked_order * SORTS_OF_CANDIDATE + best_order,
            format!("{picked_kind} picked, best {best_kind}, {best_preparation}"),
        );
        let (context_order, context) = context_of(decision);
        let (threat_order, threat) = threat_of(decision);
        let place_sort = (context_order * THREATS + threat_order, format!("{context}; {threat}"));
        self.picked_by_expectation_and_kind
            .entry(kind_and_expectation_of(&decision.picked, decision))
            .or_default()
            .add(decision.picked.plan.expected, real);
        self.picked_by_freedom_and_kind
            .entry(kind_and_freedom_of(&decision.picked, decision))
            .or_default()
            .add(decision.picked.plan.expected, real);
        for (table, sort) in [
            (&mut self.regret_by_freedom, freedom_of(decision)),
            (&mut self.regret_by_expectation, expectation_of(decision)),
            (&mut self.regret_by_context, context_of(decision)),
            (&mut self.regret_by_threat, threat_of(decision)),
            (&mut self.regret_by_picked, picked_sort),
            (&mut self.regret_by_picked_and_best, pair_sort),
            (&mut self.regret_by_place, place_sort),
        ] {
            let row = table.entry(sort).or_default();
            row.count += 1;
            row.expected += decision.picked.plan.expected as i64;
            row.real += real as i64;
            row.regret += regret as i64;
        }
    }

    pub fn of_candidates(&self) -> [(&'static str, &BTreeMap<Sort, Row>); 9] {
        [
            ("kind of action", &self.by_kind),
            ("how it is set about", &self.by_preparation),
            ("situation", &self.by_context),
            ("what was seen", &self.by_threat),
            ("what was most expected", &self.by_expectation),
            ("what was most expected and kind", &self.by_expectation_and_kind),
            (
                "what was most expected and kind, picked only",
                &self.picked_by_expectation_and_kind,
            ),
            ("free or helpless", &self.by_freedom),
            (
                "free or helpless and kind, picked only",
                &self.picked_by_freedom_and_kind,
            ),
        ]
    }

    pub fn of_regret(&self) -> [(&'static str, &BTreeMap<Sort, RegretRow>); 7] {
        [
            ("free or helpless", &self.regret_by_freedom),
            ("what was most expected", &self.regret_by_expectation),
            ("situation", &self.regret_by_context),
            ("what was seen", &self.regret_by_threat),
            ("what was picked", &self.regret_by_picked),
            ("what was picked and what was best", &self.regret_by_picked_and_best),
            ("situation and what was seen", &self.regret_by_place),
        ]
    }
}
