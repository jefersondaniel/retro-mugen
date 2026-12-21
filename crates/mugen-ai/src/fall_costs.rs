//! [`FallCosts`]: what trying to get out of its falls has cost a computer player, against
//! what choosing to stay down has.
//!
//! Recovering from a fall puts a player back on its feet at once, where whatever knocked it
//! down may be arriving again; staying down keeps it on the floor, where little reaches it,
//! and costs it the time. Which is worse depends on who it fights, and a player that goes on
//! recovering into the same thing makes the same mistake over and over. A player that
//! learns keeps running costs of its falls: the life its own player lost in a fixed stretch
//! after the fall began. Nothing else is counted, and nothing of the opponent is read.
//!
//! What is compared is the choice, not how it turned out. A fall it pressed to recover in is
//! an attempt, whether or not the recovery came: one that didn't come is no evidence for
//! staying down. A fall it chose not to press in is a fall declined. And only falls its own
//! player could have recovered from are in either: one the hit forbade is in neither, as is
//! one it meant to press in and that was over before it did. Attempts near the ground and in
//! the air keep costs of their own, since an opponent that punishes one may not reach the
//! other. How many attempts succeeded is counted beside them, and decides nothing.
//!
//! From the costs it says in how many falls of a hundred to press
//! ([`FallCosts::tries_percent`]) and, for a character with both ways, how many of those
//! wait for the ground ([`FallCosts::ground_percent`]). Its level's share is the most it
//! ever presses in. While every way it has tried has cost measurably more than declining,
//! over enough falls of each, the share is a floor that still tries some, so that the costs
//! go on being measured; it is the level's again once that is no longer so. Declined falls
//! are rare at a level that nearly always recovers, so when trying alone has been costing,
//! the player declines half its falls for a while, to see what that costs.
//!
//! The costs are of the fight its player is in: against whoever stands on the other side,
//! whichever of them it is shown. They are forgotten only when its own character changes.

/// For how many ticks after a fall began the life its player loses is counted as the cost
/// of the fall: three seconds. A fall left to reach the floor takes the stock character
/// about two seconds to be up from, and a recovered one half a second, so the stretch
/// covers what either meets on its feet without running far into the rest of the round.
const COST_TICKS: u16 = 180;
/// How many falls a running cost weighs at most: the ninth and later count for an eighth
/// each, so that a cost follows what the last falls came to and forgets an opponent's
/// earlier habits within a round or two.
const FALLS_WEIGHED: i32 = 8;
/// How many falls of a kind have to be counted before their cost is gone by: fewer say
/// more of chance than of the opponent.
const ENOUGH_FALLS: u8 = 3;
/// By how much one cost has to be above another, in thousandths of a life bar, to count as
/// worse: about what one light attack takes, so that less than a hit's difference never
/// moves anything.
const COST_MARGIN: i32 = 30;
/// In how many falls of a hundred it presses to recover while every way it has is the
/// worse: a quarter, which keeps the cost of trying measured while it mostly stays down.
/// And, of the falls it presses in with two ways to choose from, the share of the way that
/// costs measurably more than the other.
const FLOOR_PERCENT: u8 = 25;
/// In how many falls of a hundred it presses while trying has been costing and too few
/// falls were declined to compare: half, so that both are seen soon. And the share of each
/// way, of two, while neither is known to cost more.
const HALF_PERCENT: u8 = 50;
/// What a cost is kept in: sixteenths of a thousandth of a life bar, so that an eighth of
/// a small difference isn't lost to rounding.
const COST_FRACTION: i32 = 16;

/// The ways out of a fall its character has.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Ways {
    pub ground: bool,
    pub air: bool,
}

impl Ways {
    /// Both ways.
    pub const BOTH: Self = Self {
        ground: true,
        air: true,
    };
}

/// What was chosen for a fall, as far as the costs go.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FallChoice {
    /// Nothing that is compared: it meant to press and the fall was over first.
    #[default]
    Neither,
    /// It chose not to press.
    Declined,
    /// It pressed, waiting for the ground.
    TriedForTheGround,
    /// It pressed as soon as it might, for the air.
    TriedInTheAir,
}

/// A running cost of falls of one kind: how many were counted, and what they cost on
/// average, the later ones weighing more.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct RunningCost {
    falls: u8,
    /// In [`COST_FRACTION`]ths of a thousandth of a life bar.
    mean: u16,
}

impl RunningCost {
    /// Counts a fall that cost `lost` thousandths of a life bar.
    fn count(&mut self, lost: u16) {
        self.falls = self.falls.saturating_add(1);
        let weighed = (self.falls as i32).min(FALLS_WEIGHED);
        let mean = self.mean as i32;
        let lost = (lost as i32 * COST_FRACTION).min(u16::MAX as i32);
        self.mean = (mean + (lost - mean) / weighed) as u16;
    }

    /// The cost, in thousandths of a life bar.
    fn cost(self) -> i32 {
        self.mean as i32 / COST_FRACTION
    }

    fn is_known(self) -> bool {
        self.falls >= ENOUGH_FALLS
    }

    /// Whether it is known and measurably above `other`, which is known too.
    fn is_worse_than(self, other: Self) -> bool {
        self.is_known() && other.is_known() && self.cost() > other.cost() + COST_MARGIN
    }

    fn fold(self) -> u32 {
        (self.falls as u32) << 16 | self.mean as u32
    }
}

/// The costs as they stand, for whoever keeps a record: for the falls declined, and for
/// those tried for the ground and in the air, how many were counted and what they cost on
/// average, in thousandths of a life bar; of the tries, how many came to a recovery; how
/// many stretches a round's end closed; and the shares the player goes by now.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FallCostsNote {
    pub declined_falls: u8,
    pub declined_cost: u16,
    pub ground_tries: u8,
    pub ground_cost: u16,
    pub ground_recoveries: u8,
    pub air_tries: u8,
    pub air_cost: u16,
    pub air_recoveries: u8,
    pub ended_by_a_round: u8,
    pub tries_percent: u8,
    pub ground_percent: u8,
}

/// What a computer player keeps of what its falls cost it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FallCosts {
    declined: RunningCost,
    ground: RunningCost,
    air: RunningCost,
    /// Of the tries counted, those that came to a recovery.
    ground_recoveries: u8,
    air_recoveries: u8,
    /// The stretches a round's end closed before their time.
    ended_by_a_round: u8,
    /// How many ticks are left of the stretch a fall is being counted for: none, when no
    /// fall is.
    ticks_left: u16,
    /// What its player lost in the stretch so far, in thousandths of a life bar.
    lost: u16,
    /// The fall counted is still the one its player is in.
    in_the_fall: bool,
    /// What was chosen for it, whether its player could have recovered from it, and
    /// whether it did.
    choice: FallChoice,
    allowed: bool,
    recovered: bool,
}

impl FallCosts {
    /// A fall began. It is counted, unless another is being: what a player meets within
    /// the stretch of one fall, a second fall among it, is that fall's cost.
    pub fn fall_began(&mut self) {
        if self.ticks_left > 0 {
            self.in_the_fall = false;
            return;
        }
        self.ticks_left = COST_TICKS;
        self.lost = 0;
        self.in_the_fall = true;
        self.choice = FallChoice::Neither;
        self.allowed = false;
        self.recovered = false;
    }

    /// One tick of the fall its player is in: `can_recover` is whether its own player
    /// could recover on this tick, as its own state says, and `choice` what the reflex has
    /// made of the fall so far. Its player was seen out of it by a recovery, when
    /// `recovered`.
    pub fn in_a_fall(&mut self, can_recover: bool, choice: FallChoice, recovered: bool) {
        if self.ticks_left == 0 || !self.in_the_fall {
            return;
        }
        self.allowed |= can_recover || recovered;
        if choice != FallChoice::Neither {
            self.choice = choice;
        }
        self.recovered |= recovered;
    }

    /// One tick went by on which its player lost `lost` thousandths of a life bar.
    pub fn tick(&mut self, lost: i32) {
        if self.ticks_left == 0 {
            return;
        }
        self.lost = (self.lost as i32 + lost.max(0)).min(u16::MAX as i32) as u16;
        self.ticks_left -= 1;
        if self.ticks_left == 0 {
            self.count();
        }
    }

    /// The round is over. A stretch it cuts short is counted with what was lost until
    /// then: the end of a round is what the fall led to, not an observation gone missing.
    /// A round lost inside the stretch weighs what it took and no more: a knock-out is all
    /// the life its player had left when the fall began, which is the most a stretch can
    /// cost, and nothing is added for the round itself, nor scaled for the stretch having
    /// been short. That a tried recovery ended in defeat is so kept, and never dropped.
    pub fn round_ended(&mut self) {
        if self.ticks_left == 0 {
            return;
        }
        self.ticks_left = 0;
        self.ended_by_a_round = self.ended_by_a_round.saturating_add(1);
        self.count();
    }

    /// Drops the stretch under way uncounted: its player left the fight, and what the fall
    /// came to was never seen.
    pub fn interrupted(&mut self) {
        self.ticks_left = 0;
        self.in_the_fall = false;
    }

    /// Counts the stretch that is over, when its fall was one its player could have
    /// recovered from and something was chosen for it.
    fn count(&mut self) {
        self.in_the_fall = false;
        if !self.allowed {
            return;
        }
        let (cost, recoveries) = match self.choice {
            FallChoice::Neither => return,
            FallChoice::Declined => {
                self.declined.count(self.lost);
                return;
            }
            FallChoice::TriedForTheGround => (&mut self.ground, &mut self.ground_recoveries),
            FallChoice::TriedInTheAir => (&mut self.air, &mut self.air_recoveries),
        };
        cost.count(self.lost);
        *recoveries = recoveries.saturating_add(self.recovered as u8);
    }

    /// In how many falls of a hundred to press for a recovery, `ceiling` being its level's
    /// share: never more than that.
    pub fn tries_percent(&self, ceiling: u8, ways: Ways) -> u8 {
        // Only a way its character has can be tried, or be the worse.
        let tried = [(ways.ground, self.ground), (ways.air, self.air)];
        let tried = tried.iter().filter(|(has, _)| *has).map(|(_, cost)| *cost);
        if !tried.clone().any(|way| way.is_known()) {
            return ceiling;
        }
        if !self.declined.is_known() {
            // Against nothing to compare with, trying that costs whichever way it was
            // tried is worth a look at the other choice.
            let costs = tried.clone().all(|way| !way.is_known() || way.cost() > COST_MARGIN);
            return if costs { ceiling.min(HALF_PERCENT) } else { ceiling };
        }
        // A way not tried enough yet may still be the good one.
        let every_way_is_worse = tried.clone().all(|way| way.is_worse_than(self.declined));
        let mut known = tried.filter(|way| way.is_known());
        let the_known_ways_are_worse = known.all(|way| way.is_worse_than(self.declined));
        if every_way_is_worse {
            ceiling.min(FLOOR_PERCENT)
        } else if the_known_ways_are_worse {
            ceiling.min(HALF_PERCENT)
        } else {
            ceiling
        }
    }

    /// Of a hundred falls it presses in with both ways to choose from, in how many to wait
    /// for the ground: half, until one way is known to cost measurably more than the
    /// other, which then keeps a quarter.
    pub fn ground_percent(&self) -> u8 {
        if self.ground.is_worse_than(self.air) {
            FLOOR_PERCENT
        } else if self.air.is_worse_than(self.ground) {
            100 - FLOOR_PERCENT
        } else {
            HALF_PERCENT
        }
    }

    /// The costs as they stand, with the share `ceiling` comes to.
    pub fn note(&self, ceiling: u8, ways: Ways) -> FallCostsNote {
        FallCostsNote {
            declined_falls: self.declined.falls,
            declined_cost: self.declined.cost() as u16,
            ground_tries: self.ground.falls,
            ground_cost: self.ground.cost() as u16,
            ground_recoveries: self.ground_recoveries,
            air_tries: self.air.falls,
            air_cost: self.air.cost() as u16,
            air_recoveries: self.air_recoveries,
            ended_by_a_round: self.ended_by_a_round,
            tries_percent: self.tries_percent(ceiling, ways),
            ground_percent: self.ground_percent(),
        }
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.declined.fold());
        fold(self.ground.fold());
        fold(self.air.fold());
        fold((self.ticks_left as u32) << 16 | self.lost as u32);
        let flags = (self.in_the_fall as u32) << 2 | (self.allowed as u32) << 1 | self.recovered as u32;
        fold(flags << 8 | self.choice as u32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The share of a level that nearly always recovers, and of one that rarely does.
    const HIGH_CEILING: u8 = 98;
    const LOW_CEILING: u8 = 15;
    /// What a heavy hit takes, and a cost that is next to nothing, in thousandths.
    const A_HIT: i32 = 120;
    const A_SCRATCH: i32 = 5;
    const GROUND: FallChoice = FallChoice::TriedForTheGround;
    const AIR: FallChoice = FallChoice::TriedInTheAir;
    const DECLINED: FallChoice = FallChoice::Declined;
    const BOTH: Ways = Ways {
        ground: true,
        air: true,
    };
    const GROUND_ONLY: Ways = Ways {
        ground: true,
        air: false,
    };

    /// One fall its player could recover from, with `choice` made for it, in whose stretch
    /// `lost` is lost on its last tick.
    fn fall(costs: &mut FallCosts, choice: FallChoice, lost: i32) {
        costs.fall_began();
        costs.in_a_fall(true, choice, false);
        for _ in 0..COST_TICKS - 1 {
            costs.tick(0);
        }
        costs.tick(lost);
    }

    fn falls(costs: &mut FallCosts, count: u8, choice: FallChoice, lost: i32) {
        for _ in 0..count {
            fall(costs, choice, lost);
        }
    }

    #[test]
    fn with_nothing_counted_it_presses_as_often_as_its_level() {
        let mut costs = FallCosts::default();
        assert_eq!(costs.tries_percent(HIGH_CEILING, BOTH), HIGH_CEILING);
        assert_eq!(costs.ground_percent(), HALF_PERCENT);
        // Too few falls say nothing, however dear.
        falls(&mut costs, ENOUGH_FALLS - 1, GROUND, A_HIT);
        assert_eq!(costs.tries_percent(HIGH_CEILING, BOTH), HIGH_CEILING);
    }

    #[test]
    fn trying_that_costs_makes_it_decline_some() {
        let mut costs = FallCosts::default();
        falls(&mut costs, ENOUGH_FALLS, GROUND, A_HIT);
        assert_eq!(costs.tries_percent(HIGH_CEILING, BOTH), HALF_PERCENT);
        // A level that seldom recovers declines often enough as it is.
        assert_eq!(costs.tries_percent(LOW_CEILING, BOTH), LOW_CEILING);
        // Trying that costs next to nothing is gone on with.
        let mut costs = FallCosts::default();
        falls(&mut costs, 2 * ENOUGH_FALLS, AIR, A_SCRATCH);
        assert_eq!(costs.tries_percent(HIGH_CEILING, BOTH), HIGH_CEILING);
    }

    #[test]
    fn while_every_way_costs_more_than_declining_the_share_is_the_floor_and_then_it_returns() {
        let mut costs = FallCosts::default();
        falls(&mut costs, ENOUGH_FALLS, GROUND, A_HIT);
        falls(&mut costs, ENOUGH_FALLS, DECLINED, A_SCRATCH);
        // The air was not tried enough to be given up on: half, and not the floor.
        assert_eq!(costs.tries_percent(HIGH_CEILING, BOTH), HALF_PERCENT);
        falls(&mut costs, ENOUGH_FALLS, AIR, A_HIT);
        assert_eq!(costs.tries_percent(HIGH_CEILING, BOTH), FLOOR_PERCENT);
        assert_eq!(
            costs.tries_percent(LOW_CEILING, BOTH),
            LOW_CEILING,
            "never more than its level"
        );
        // The opponent stops meeting its recoveries: the falls it still presses in cost
        // little, and the share is its level's again.
        falls(&mut costs, 2 * FALLS_WEIGHED as u8, GROUND, A_SCRATCH);
        assert_eq!(costs.tries_percent(HIGH_CEILING, BOTH), HIGH_CEILING);
    }

    #[test]
    fn with_one_way_only_that_way_is_all_there_is_to_be_worse() {
        let mut costs = FallCosts::default();
        falls(&mut costs, ENOUGH_FALLS, GROUND, A_HIT);
        assert_eq!(costs.tries_percent(HIGH_CEILING, GROUND_ONLY), HALF_PERCENT);
        falls(&mut costs, ENOUGH_FALLS, DECLINED, A_SCRATCH);
        assert_eq!(costs.tries_percent(HIGH_CEILING, GROUND_ONLY), FLOOR_PERCENT);
    }

    #[test]
    fn a_punished_way_does_not_put_the_other_down() {
        let mut costs = FallCosts::default();
        falls(&mut costs, ENOUGH_FALLS, AIR, A_HIT);
        falls(&mut costs, ENOUGH_FALLS, GROUND, A_SCRATCH);
        falls(&mut costs, ENOUGH_FALLS, DECLINED, A_SCRATCH);
        // The ground is as good as declining: it goes on pressing, mostly for the ground.
        assert_eq!(costs.tries_percent(HIGH_CEILING, BOTH), HIGH_CEILING);
        assert_eq!(costs.ground_percent(), 100 - FLOOR_PERCENT);
        // And the other way round.
        let mut costs = FallCosts::default();
        falls(&mut costs, ENOUGH_FALLS, GROUND, A_HIT);
        falls(&mut costs, ENOUGH_FALLS, AIR, A_SCRATCH);
        assert_eq!(costs.ground_percent(), FLOOR_PERCENT);
    }

    #[test]
    fn declining_that_costs_as_much_changes_nothing() {
        let mut costs = FallCosts::default();
        falls(&mut costs, ENOUGH_FALLS, GROUND, A_HIT);
        falls(&mut costs, ENOUGH_FALLS, DECLINED, A_HIT - COST_MARGIN / 2);
        assert_eq!(
            costs.tries_percent(HIGH_CEILING, BOTH),
            HIGH_CEILING,
            "within a hit's difference"
        );
    }

    #[test]
    fn a_try_that_did_not_come_is_a_try_and_success_is_counted_beside_it() {
        let mut costs = FallCosts::default();
        // Pressed, and the recovery didn't come: an attempt all the same.
        fall(&mut costs, GROUND, A_HIT);
        // Pressed, and out of the fall by it.
        costs.fall_began();
        costs.in_a_fall(true, GROUND, false);
        costs.in_a_fall(false, GROUND, true);
        for _ in 0..COST_TICKS {
            costs.tick(0);
        }
        let note = costs.note(HIGH_CEILING, BOTH);
        assert_eq!((note.ground_tries, note.ground_recoveries), (2, 1));
        assert_eq!(note.declined_falls, 0, "neither is a fall it chose to stay down in");
    }

    #[test]
    fn a_fall_that_could_not_be_recovered_from_and_one_over_before_the_press_are_in_neither_cost() {
        let mut costs = FallCosts::default();
        // The hit forbade it, whatever was chosen.
        for choice in [GROUND, AIR, DECLINED] {
            costs.fall_began();
            costs.in_a_fall(false, choice, false);
            for _ in 0..COST_TICKS {
                costs.tick(A_HIT);
            }
        }
        // It meant to press, and the fall was over first.
        fall(&mut costs, FallChoice::Neither, A_HIT);
        let note = costs.note(HIGH_CEILING, BOTH);
        assert_eq!((note.declined_falls, note.ground_tries, note.air_tries), (0, 0, 0));
    }

    #[test]
    fn only_what_is_lost_in_the_stretch_after_a_fall_began_is_its_cost() {
        let mut costs = FallCosts::default();
        costs.tick(A_HIT);
        fall(&mut costs, DECLINED, A_HIT);
        costs.tick(A_HIT);
        let note = costs.note(HIGH_CEILING, BOTH);
        assert_eq!((note.declined_falls, note.declined_cost), (1, A_HIT as u16));
    }

    #[test]
    fn a_fall_within_the_stretch_of_another_is_that_ones_cost() {
        let mut costs = FallCosts::default();
        // Declined, got up, and was knocked down again before the stretch was over: what
        // is chosen for the second fall doesn't change what the first was.
        costs.fall_began();
        costs.in_a_fall(true, DECLINED, false);
        costs.tick(A_SCRATCH);
        costs.fall_began();
        costs.in_a_fall(true, GROUND, true);
        for _ in 0..COST_TICKS {
            costs.tick(1);
        }
        let note = costs.note(HIGH_CEILING, BOTH);
        assert_eq!(note.ground_tries, 0);
        assert_eq!(note.declined_falls, 1);
        assert_eq!(note.declined_cost as i32, A_SCRATCH + COST_TICKS as i32 - 1);
    }

    #[test]
    fn a_stretch_a_rounds_end_closes_is_counted_and_one_interrupted_is_not() {
        let mut costs = FallCosts::default();
        // Knocked out a moment after it got up: the try is counted with all it lost.
        costs.fall_began();
        costs.in_a_fall(true, GROUND, true);
        costs.tick(A_HIT);
        costs.round_ended();
        // The ticks between rounds change nothing, and neither does saying it again.
        costs.round_ended();
        for _ in 0..COST_TICKS {
            costs.tick(A_HIT);
        }
        let note = costs.note(HIGH_CEILING, BOTH);
        assert_eq!(
            (note.ground_tries, note.ground_cost, note.ended_by_a_round),
            (1, A_HIT as u16, 1)
        );
        // Taken out of the fight with a stretch under way: nothing was seen of its end.
        costs.fall_began();
        costs.in_a_fall(true, GROUND, false);
        costs.tick(A_HIT);
        costs.interrupted();
        for _ in 0..COST_TICKS {
            costs.tick(0);
        }
        assert_eq!(costs.note(HIGH_CEILING, BOTH).ground_tries, 1);
    }

    #[test]
    fn a_cost_follows_the_last_falls() {
        let mut cost = RunningCost::default();
        for _ in 0..FALLS_WEIGHED {
            cost.count(A_HIT as u16);
        }
        assert_eq!(cost.cost(), A_HIT);
        for _ in 0..4 * FALLS_WEIGHED {
            cost.count(0);
        }
        assert!(cost.cost() < A_SCRATCH, "{}", cost.cost());
        // However many falls and however dear, it stays a number that fits.
        for _ in 0..1000 {
            cost.count(u16::MAX);
        }
        assert!(cost.cost() <= u16::MAX as i32 / COST_FRACTION);
    }
}
