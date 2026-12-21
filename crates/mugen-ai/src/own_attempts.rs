//! What became of the attacks its own player began, as far as touching goes: [`OwnAttempts`]
//! follows each one begun with a [`ContactGuess`] until it touched the opponent, hit or
//! guarded, or its chance to was over without, or it was cut short. Its own body and what it
//! fired are its own to know on the tick ([`OwnThing`]): nothing here waits for a delay.
//!
//! An attack of its body has had its chance once it no longer hits: its state's time past its
//! last active tick, with the tick a hit is taken in allowed for, or that state left. Something
//! fired has had its chance once it ended, or is gone, without touching, whatever became of
//! its player meanwhile. Being hit before either, or never having fired anything, is cutting
//! it short, which says nothing of touching: an attack that fires is cut short by a hit only
//! while nothing has come out of it. What an attack fired is what came out once its move was
//! entered, on the very tick it was entered too.

use crate::contact::{ContactCell, ContactGuess};
use crate::{EnemyIdentity, HazardIdentity, OwnAttack, OwnSight, OwnThing, Sight, OWN_THINGS_SEEN};

/// How many attempts are followed at once: one of its body, and one still flying from before.
pub const ATTEMPTS_FOLLOWED: usize = 2;
/// The ticks after its box first reaches someone that a hit is taken in.
const DAMAGE_DELAY_TICKS: u16 = 1;

/// How far an attempt has come.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Stage {
    /// No attempt.
    #[default]
    None,
    /// An attack of its body, under way.
    Body,
    /// Something to be fired, not seen yet: `thing` names what came out since that can't hit
    /// yet, when anything did.
    Firing,
    /// Fired: `thing` names it.
    Flying,
    /// What it fired touched as it came out, before following it began.
    TouchedAsItCameOut,
    /// What it fired ended as it came out, before following it began, without touching.
    EndedAsItCameOut,
}

impl Stage {
    /// How far an attack that fires has come, begun with `thing` come out of its move: none
    /// yet, something that may come to hit, what it fired, or what it fired over already.
    fn fired_with(thing: &OwnThing) -> Self {
        if thing.touched {
            Self::TouchedAsItCameOut
        } else if thing.ended {
            Self::EndedAsItCameOut
        } else if thing.hits {
            Self::Flying
        } else {
            Self::Firing
        }
    }
}

/// What an attack is, as far as following it goes: the move's place in its catalog, the
/// state its player enters and the one it attacks in, the state time after which that hits
/// no more, and whether it hits by what it fires.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct AttemptedAttack {
    pub index: u16,
    pub entered_state: i32,
    pub attack_state: i32,
    pub active_until: u16,
    pub fired: bool,
}

/// One attack followed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Attempt {
    attack: AttemptedAttack,
    /// The enemy it was begun against.
    against: EnemyIdentity,
    promised: u16,
    cell: ContactCell,
    stage: Stage,
    reached_attack_state: bool,
    /// Its body's latest attack as it was begun: one that reaches someone after is its.
    attack_before: OwnAttack,
    thing: HazardIdentity,
    /// It is the one the action whose outcome is being summed up set about.
    judged: bool,
}

/// What an attempt came to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AttemptEnd {
    Touched,
    Missed,
    /// It was hit before its chance was over, never fired anything, or couldn't be followed.
    CutShort,
}

/// An attempt that came to an end: which move, where, what its reach promised, and how.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AttemptOutcome {
    pub index: u16,
    pub cell: ContactCell,
    pub promised: i32,
    pub end: AttemptEnd,
    /// It is the one the action being summed up set about.
    pub judged: bool,
    pub against: EnemyIdentity,
    /// It hits by what it fires.
    pub fired: bool,
}

/// The attacks being followed, the oldest first, and what its player had fired by the last
/// tick, for telling what came out since.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct OwnAttempts {
    attempts: [Attempt; ATTEMPTS_FOLLOWED],
    known: [HazardIdentity; OWN_THINGS_SEEN],
    /// The newest of what came out on the last tick that no attempt took, as it was shown,
    /// and the state its player was in then. A move may fire on the very tick it is entered,
    /// and following it begins only once that tick has been taken in: what came out then is
    /// its, and may have touched or ended by then.
    came_out: OwnThing,
    state_now: i32,
    /// Its body's latest attack as of the last tick.
    attack_now: OwnAttack,
}

impl OwnAttempts {
    /// Begins following `attack`, its player having just entered its state against the enemy
    /// `against`, guessed as `guess` says, `judged` when it is what the action being summed up
    /// set about. With no room, the oldest is let go of, cut short.
    pub fn begin(
        &mut self,
        attack: AttemptedAttack,
        guess: &ContactGuess,
        against: EnemyIdentity,
        judged: bool,
    ) -> Option<AttemptOutcome> {
        let let_go = if self.attempts.iter().all(|attempt| attempt.stage != Stage::None) {
            let oldest = self.attempts[0];
            self.attempts.copy_within(1.., 0);
            self.attempts[ATTEMPTS_FOLLOWED - 1] = Attempt::default();
            Some(oldest.ended(AttemptEnd::CutShort))
        } else {
            None
        };
        // Its player is in the move it entered on the last tick: what came out on that tick is
        // what the move fired.
        let in_the_move = self.state_now == attack.entered_state || self.state_now == attack.attack_state;
        let came_out = if attack.fired && in_the_move {
            self.came_out
        } else {
            OwnThing::default()
        };
        let free = self.attempts.iter_mut().find(|attempt| attempt.stage == Stage::None)?;
        *free = Attempt {
            attack,
            against,
            promised: guess.promised,
            cell: guess.cell,
            stage: if attack.fired {
                Stage::fired_with(&came_out)
            } else {
                Stage::Body
            },
            reached_attack_state: attack.entered_state == attack.attack_state,
            attack_before: self.attack_now,
            thing: came_out.identity,
            judged,
        };
        self.came_out = OwnThing::default();
        let_go
    }

    /// The action being summed up is: no attempt is its any longer.
    pub fn forget_judged(&mut self) {
        for attempt in &mut self.attempts {
            attempt.judged = false;
        }
    }

    /// Whether the attempt the action being summed up set about is still being followed.
    pub fn judged_is_open(&self) -> bool {
        self.attempts
            .iter()
            .any(|attempt| attempt.judged && attempt.stage != Stage::None)
    }

    /// Takes in one tick of its own player, as `sight` shows it: its body, its latest attack,
    /// what it has fired or placed, and whether it was struck. Says what came to an end
    /// through `ended`.
    pub fn follow(&mut self, sight: &Sight, mut ended: impl FnMut(AttemptOutcome)) {
        let (me, things) = (&sight.me, &sight.own_things);
        let hit = sight.struck || me.is_helpless();
        let mut place = 0;
        while place < ATTEMPTS_FOLLOWED {
            let attempt = &mut self.attempts[place];
            let end = match attempt.stage {
                Stage::None => None,
                Stage::Body => attempt.follow_body(me, sight.own_attack, hit),
                Stage::Firing => attempt.follow_firing(me, things, &self.known, hit),
                Stage::Flying => attempt.follow_flying(things, &self.known),
                Stage::TouchedAsItCameOut => Some(AttemptEnd::Touched),
                Stage::EndedAsItCameOut => Some(AttemptEnd::Missed),
            };
            if let Some(end) = end {
                ended(attempt.ended(end));
                self.attempts.copy_within(place + 1.., place);
                self.attempts[ATTEMPTS_FOLLOWED - 1] = Attempt::default();
                continue;
            }
            place += 1;
        }
        self.note_what_came_out(things);
        self.known = things.map(|thing| thing.identity);
        self.state_now = me.body.state;
        self.attack_now = sight.own_attack;
    }

    /// Keeps the newest of what came out on this tick that no attempt took, for an attempt
    /// that begins on it.
    fn note_what_came_out(&mut self, things: &[OwnThing; OWN_THINGS_SEEN]) {
        let (known, attempts) = (&self.known, &self.attempts);
        let taken = |identity: HazardIdentity| {
            attempts
                .iter()
                .any(|attempt| attempt.stage != Stage::None && attempt.thing.is_the_same_as(identity))
        };
        self.came_out = things
            .iter()
            .find(|thing| {
                let identity = thing.identity;
                identity.is_known() && !known.iter().any(|before| before.is_the_same_as(identity)) && !taken(identity)
            })
            .copied()
            .unwrap_or_default();
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        for attempt in &self.attempts {
            fold(attempt.attack.index as u32 | (attempt.promised as u32) << 16);
            fold(attempt.stage as u32 | (attempt.cell.index() as u32) << 4 | (attempt.judged as u32) << 8);
            fold(attempt.reached_attack_state as u32);
            attempt.thing.fold(&mut fold);
            attempt.against.fold(&mut fold);
            fold(attempt.attack_before.serial);
            fold(attempt.attack_before.landed as u32);
        }
        fold(self.attack_now.serial);
        fold(self.attack_now.landed as u32);
        for known in &self.known {
            known.fold(&mut fold);
        }
        self.came_out.identity.fold(&mut fold);
        fold(self.came_out.hits as u32 | (self.came_out.touched as u32) << 1 | (self.came_out.ended as u32) << 2);
        fold(self.state_now as u32);
    }
}

/// Whether `thing` hits now, or is over already: it touched someone, or ended. Something that
/// touched on the tick it came out, or ended as it did, is first shown so, never hitting.
fn attacks_or_is_over(thing: &OwnThing) -> bool {
    thing.hits || thing.touched || thing.ended
}

impl Attempt {
    fn ended(self, end: AttemptEnd) -> AttemptOutcome {
        AttemptOutcome {
            index: self.attack.index,
            cell: self.cell,
            promised: self.promised as i32,
            end,
            judged: self.judged,
            against: self.against,
            fired: self.attack.fired,
        }
    }

    fn follow_body(&mut self, me: &OwnSight, latest: OwnAttack, hit: bool) -> Option<AttemptEnd> {
        let body = &me.body;
        let attack = &self.attack;
        let in_attack = body.state == attack.attack_state;
        self.reached_attack_state |= in_attack;
        // An attack started since it was begun reached someone: a throw that took its player
        // into another state as it caught is seen so, as well as a strike.
        let before = self.attack_before;
        let its_attack_landed = latest.landed && (latest.serial != before.serial || !before.landed);
        if in_attack && me.move_contact || its_attack_landed {
            return Some(AttemptEnd::Touched);
        }
        if hit {
            return Some(AttemptEnd::CutShort);
        }
        if self.reached_attack_state {
            let over = !in_attack || body.state_time > attack.active_until + DAMAGE_DELAY_TICKS;
            return over.then_some(AttemptEnd::Missed);
        }
        // Gone somewhere else before it attacked: landed, or led into another move.
        let left = body.state != attack.entered_state;
        left.then_some(AttemptEnd::CutShort)
    }

    fn follow_firing(
        &mut self,
        me: &OwnSight,
        things: &[OwnThing; OWN_THINGS_SEEN],
        known: &[HazardIdentity; OWN_THINGS_SEEN],
        hit: bool,
    ) -> Option<AttemptEnd> {
        let is_new = |thing: &&OwnThing| {
            thing.identity.is_known() && !known.iter().any(|before| before.is_the_same_as(thing.identity))
        };
        // What came out since, the newest first: one that hits, or is over already, is what
        // was fired; one that doesn't hit yet may come to.
        for thing in things.iter().filter(is_new) {
            if attacks_or_is_over(thing) {
                self.thing = thing.identity;
                self.stage = Stage::Flying;
                return self.follow_flying(things, known);
            }
            if !self.thing.is_known() {
                self.thing = thing.identity;
            }
        }
        let waited_for = things.iter().find(|thing| thing.identity.is_the_same_as(self.thing));
        if let Some(thing) = waited_for.filter(|thing| attacks_or_is_over(thing)) {
            self.thing = thing.identity;
            self.stage = Stage::Flying;
            return self.follow_flying(things, known);
        }
        // Hit with nothing come out of it: what it would have fired never will be. What has
        // come out goes on without its player.
        if hit && waited_for.is_none() {
            return Some(AttemptEnd::CutShort);
        }
        let body = &me.body;
        let attack = &self.attack;
        let in_the_move = body.state == attack.entered_state || body.state == attack.attack_state;
        // Out of its move with nothing fired, and nothing come out that may still attack.
        (!in_the_move && waited_for.is_none()).then_some(AttemptEnd::CutShort)
    }

    /// What became of the thing it fired, by what is shown now and what was `known` on the
    /// last tick, the newest first.
    fn follow_flying(
        &mut self,
        things: &[OwnThing; OWN_THINGS_SEEN],
        known: &[HazardIdentity; OWN_THINGS_SEEN],
    ) -> Option<AttemptEnd> {
        match things.iter().find(|thing| thing.identity.is_the_same_as(self.thing)) {
            Some(thing) if thing.touched => Some(AttemptEnd::Touched),
            Some(thing) if thing.ended => Some(AttemptEnd::Missed),
            Some(_) => None,
            // Gone without touching, unless newer things may have pushed it off a full list.
            // A full list leaves out its oldest first: while something shown after it on the
            // last tick, older than it, is still shown, it wasn't left out, and is over.
            None => {
                let full = things.iter().all(|thing| thing.identity.is_known());
                let shown =
                    |identity: &HazardIdentity| things.iter().any(|thing| thing.identity.is_the_same_as(*identity));
                let place = known.iter().position(|before| before.is_the_same_as(self.thing));
                let older_still_shown = place.is_some_and(|place| known[place + 1..].iter().any(shown));
                Some(if full && !older_still_shown {
                    AttemptEnd::CutShort
                } else {
                    AttemptEnd::Missed
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use mugen_expressions::MoveType;

    use super::*;
    use crate::contact::ContactCell;
    use crate::planner::SURE;
    use crate::BodySight;

    const ENTERED: i32 = 200;
    const ATTACKS: i32 = 201;
    const ACTIVE_UNTIL: u16 = 9;
    const ENEMY: EnemyIdentity = EnemyIdentity::new(1, 0);

    fn guess() -> ContactGuess {
        ContactGuess {
            promised: SURE as u16,
            cell: ContactCell::of(false, SURE),
            ..ContactGuess::default()
        }
    }

    fn attack(fired: bool) -> AttemptedAttack {
        AttemptedAttack {
            index: 3,
            entered_state: ENTERED,
            attack_state: ATTACKS,
            active_until: ACTIVE_UNTIL,
            fired,
        }
    }

    fn in_state(state: i32, state_time: u16) -> OwnSight {
        OwnSight {
            body: BodySight {
                state,
                state_time,
                move_type: MoveType::Attack,
                in_own_states: true,
                ..BodySight::default()
            },
            ..OwnSight::default()
        }
    }

    fn shot(number: u32) -> OwnThing {
        OwnThing {
            identity: HazardIdentity::new(number),
            hits: true,
            ..OwnThing::default()
        }
    }

    fn things(shown: &[OwnThing]) -> [OwnThing; OWN_THINGS_SEEN] {
        let mut things = [OwnThing::default(); OWN_THINGS_SEEN];
        things[..shown.len()].copy_from_slice(shown);
        things
    }

    /// Follows one tick and says what came to an end.
    fn tick(attempts: &mut OwnAttempts, me: &OwnSight, shown: &[OwnThing], struck: bool) -> Option<AttemptEnd> {
        let sight = Sight {
            me: *me,
            own_things: things(shown),
            struck,
            ..Sight::default()
        };
        let mut end = None;
        attempts.follow(&sight, |outcome| end = Some(outcome.end));
        end
    }

    fn begun(fired: bool) -> OwnAttempts {
        let mut attempts = OwnAttempts::default();
        assert_eq!(attempts.begin(attack(fired), &guess(), ENEMY, true), None);
        attempts
    }

    #[test]
    fn an_attack_of_its_body_touches_or_misses_once_it_no_longer_hits() {
        let mut attempts = begun(false);
        assert_eq!(tick(&mut attempts, &in_state(ENTERED, 1), &[], false), None);
        assert_eq!(tick(&mut attempts, &in_state(ATTACKS, ACTIVE_UNTIL), &[], false), None);
        let over = in_state(ATTACKS, ACTIVE_UNTIL + DAMAGE_DELAY_TICKS + 1);
        assert_eq!(tick(&mut attempts, &over, &[], false), Some(AttemptEnd::Missed));
        assert!(!attempts.judged_is_open());

        let mut attempts = begun(false);
        let touching = OwnSight {
            move_contact: true,
            ..in_state(ATTACKS, 4)
        };
        assert_eq!(tick(&mut attempts, &touching, &[], false), Some(AttemptEnd::Touched));
    }

    #[test]
    fn an_attack_that_reached_someone_since_it_was_begun_touched_wherever_it_took_its_player() {
        let mut attempts = OwnAttempts::default();
        let landed_before = OwnAttack {
            serial: 4,
            landed: true,
        };
        let earlier = Sight {
            own_attack: landed_before,
            ..Sight::default()
        };
        attempts.follow(&earlier, |_| {});
        attempts.begin(attack(false), &guess(), ENEMY, true);
        let mut end = None;
        let seen = |state: i32, serial: u32, landed: bool| Sight {
            me: in_state(state, 1),
            own_attack: OwnAttack { serial, landed },
            ..Sight::default()
        };
        // The last attack's landing is no touch of this one, and its own not landing yet isn't.
        attempts.follow(&seen(ATTACKS, 4, true), |outcome| end = Some(outcome.end));
        assert_eq!(end, None);
        attempts.follow(&seen(ATTACKS, 5, false), |outcome| end = Some(outcome.end));
        assert_eq!(end, None);
        // It caught, and took its player into the state that holds.
        attempts.follow(&seen(ATTACKS + 50, 5, true), |outcome| end = Some(outcome.end));
        assert_eq!(end, Some(AttemptEnd::Touched));
    }

    #[test]
    fn an_attack_hit_before_its_chance_was_over_is_cut_short() {
        let mut attempts = begun(false);
        assert_eq!(
            tick(&mut attempts, &in_state(ATTACKS, 3), &[], true),
            Some(AttemptEnd::CutShort)
        );
    }

    #[test]
    fn a_shot_still_in_flight_is_no_miss() {
        let mut attempts = begun(true);
        let fired = shot(7);
        assert_eq!(tick(&mut attempts, &in_state(ATTACKS, 5), &[fired], false), None);
        // Its player is back to standing, hit even: the shot goes on.
        assert_eq!(tick(&mut attempts, &in_state(0, 1), &[fired], true), None);
        assert!(attempts.judged_is_open());
        let burst = OwnThing { ended: true, ..fired };
        assert_eq!(
            tick(&mut attempts, &in_state(0, 2), &[burst], false),
            Some(AttemptEnd::Missed)
        );
    }

    #[test]
    fn a_shot_that_touched_is_a_touch_and_one_gone_is_a_miss() {
        let mut attempts = begun(true);
        let fired = shot(7);
        tick(&mut attempts, &in_state(ATTACKS, 5), &[fired], false);
        let touching = OwnThing { touched: true, ..fired };
        assert_eq!(
            tick(&mut attempts, &in_state(0, 1), &[touching], false),
            Some(AttemptEnd::Touched)
        );

        let mut attempts = begun(true);
        tick(&mut attempts, &in_state(ATTACKS, 5), &[fired], false);
        assert_eq!(
            tick(&mut attempts, &in_state(0, 1), &[], false),
            Some(AttemptEnd::Missed)
        );
    }

    #[test]
    fn what_was_out_before_is_not_what_it_fired_and_firing_nothing_is_cut_short() {
        let mut attempts = OwnAttempts::default();
        let before = shot(4);
        tick(&mut attempts, &in_state(0, 1), &[before], false);
        attempts.begin(attack(true), &guess(), ENEMY, true);
        assert_eq!(tick(&mut attempts, &in_state(ATTACKS, 5), &[before], false), None);
        let touching = OwnThing {
            touched: true,
            ..before
        };
        assert_eq!(tick(&mut attempts, &in_state(ATTACKS, 6), &[touching], false), None);
        assert_eq!(
            tick(&mut attempts, &in_state(0, 1), &[touching], false),
            Some(AttemptEnd::CutShort)
        );
    }

    /// Follows one tick and says what came to an end, by the move's place in its catalog.
    fn ends_of(attempts: &mut OwnAttempts, me: &OwnSight, shown: &[OwnThing]) -> Vec<(u16, AttemptEnd)> {
        let sight = Sight {
            me: *me,
            own_things: things(shown),
            ..Sight::default()
        };
        let mut ended = Vec::new();
        attempts.follow(&sight, |outcome| ended.push((outcome.index, outcome.end)));
        ended
    }

    #[test]
    fn a_shot_fired_on_the_tick_its_move_is_entered_is_followed_past_the_move_to_its_touch() {
        // The shot comes out on the tick the move is entered, which is taken in before
        // following it begins.
        let mut attempts = OwnAttempts::default();
        let fired = shot(7);
        tick(&mut attempts, &in_state(ENTERED, 1), &[fired], false);
        attempts.begin(attack(true), &guess(), ENEMY, true);
        assert_eq!(tick(&mut attempts, &in_state(ATTACKS, 2), &[fired], false), None);
        // Its player is back to standing long before the shot arrives.
        assert_eq!(tick(&mut attempts, &in_state(0, 1), &[fired], false), None);
        assert!(attempts.judged_is_open());
        let touching = OwnThing { touched: true, ..fired };
        assert_eq!(
            tick(&mut attempts, &in_state(0, 30), &[touching], false),
            Some(AttemptEnd::Touched)
        );
    }

    #[test]
    fn a_shot_fired_on_the_tick_its_move_is_entered_that_ends_untouched_is_a_miss() {
        let mut attempts = OwnAttempts::default();
        let fired = shot(7);
        tick(&mut attempts, &in_state(ENTERED, 1), &[fired], false);
        attempts.begin(attack(true), &guess(), ENEMY, true);
        assert_eq!(tick(&mut attempts, &in_state(0, 1), &[fired], false), None);
        let burst = OwnThing { ended: true, ..fired };
        assert_eq!(
            tick(&mut attempts, &in_state(0, 20), &[burst], false),
            Some(AttemptEnd::Missed)
        );
    }

    #[test]
    fn two_shots_each_fired_as_its_move_is_entered_end_each_its_own_attempt() {
        let second_attack = AttemptedAttack {
            index: 4,
            ..attack(true)
        };
        let mut attempts = OwnAttempts::default();
        let first = shot(7);
        let second = shot(8);
        tick(&mut attempts, &in_state(ENTERED, 1), &[first], false);
        attempts.begin(attack(true), &guess(), ENEMY, false);
        tick(&mut attempts, &in_state(0, 1), &[first], false);
        // The move again, while the first shot flies: the newest comes first.
        tick(&mut attempts, &in_state(ENTERED, 1), &[second, first], false);
        attempts.begin(second_attack, &guess(), ENEMY, true);
        let touching = OwnThing {
            touched: true,
            ..second
        };
        assert_eq!(
            ends_of(&mut attempts, &in_state(0, 1), &[touching, first]),
            [(second_attack.index, AttemptEnd::Touched)]
        );
        let burst = OwnThing { ended: true, ..first };
        assert_eq!(
            ends_of(&mut attempts, &in_state(0, 2), &[burst]),
            [(attack(true).index, AttemptEnd::Missed)]
        );
    }

    #[test]
    fn what_came_out_before_its_move_was_entered_is_not_what_it_fired() {
        // The shot came out while its player stood: a move entered later didn't fire it.
        let mut attempts = OwnAttempts::default();
        let before = shot(4);
        tick(&mut attempts, &in_state(0, 1), &[before], false);
        tick(&mut attempts, &in_state(ENTERED, 1), &[before], false);
        attempts.begin(attack(true), &guess(), ENEMY, true);
        let touching = OwnThing {
            touched: true,
            ..before
        };
        assert_eq!(tick(&mut attempts, &in_state(ATTACKS, 2), &[touching], false), None);
        assert_eq!(
            tick(&mut attempts, &in_state(0, 1), &[touching], false),
            Some(AttemptEnd::CutShort)
        );
    }

    #[test]
    fn a_shot_first_shown_having_touched_already_is_a_touch() {
        // It touched on the tick it came out: it is never shown hitting.
        let mut attempts = begun(true);
        assert_eq!(tick(&mut attempts, &in_state(ENTERED, 2), &[], false), None);
        let touched_at_once = OwnThing {
            hits: false,
            touched: true,
            ended: true,
            ..shot(7)
        };
        assert_eq!(
            tick(&mut attempts, &in_state(ATTACKS, 5), &[touched_at_once], false),
            Some(AttemptEnd::Touched)
        );
    }

    #[test]
    fn a_shot_first_shown_ending_without_a_touch_is_a_miss() {
        let mut attempts = begun(true);
        let ended_at_once = OwnThing {
            hits: false,
            ended: true,
            ..shot(7)
        };
        assert_eq!(
            tick(&mut attempts, &in_state(ATTACKS, 5), &[ended_at_once], false),
            Some(AttemptEnd::Missed)
        );
    }

    #[test]
    fn a_shot_that_touched_as_its_move_was_entered_and_is_gone_the_next_tick_is_a_touch() {
        // Fired on the one standing there, it touched on the tick it came out, and shows no
        // burst: it is gone by the first tick of following.
        let mut attempts = OwnAttempts::default();
        let touched_at_once = OwnThing {
            hits: false,
            touched: true,
            ended: true,
            ..shot(7)
        };
        tick(&mut attempts, &in_state(ENTERED, 1), &[touched_at_once], false);
        attempts.begin(attack(true), &guess(), ENEMY, true);
        assert_eq!(
            tick(&mut attempts, &in_state(ENTERED, 2), &[], false),
            Some(AttemptEnd::Touched)
        );
        // The same, ending without a touch.
        let mut attempts = OwnAttempts::default();
        let ended_at_once = OwnThing {
            touched: false,
            ..touched_at_once
        };
        tick(&mut attempts, &in_state(ENTERED, 1), &[ended_at_once], false);
        attempts.begin(attack(true), &guess(), ENEMY, true);
        assert_eq!(
            tick(&mut attempts, &in_state(ENTERED, 2), &[], false),
            Some(AttemptEnd::Missed)
        );
    }

    #[test]
    fn something_waited_for_that_touches_before_it_is_seen_hitting_is_a_touch() {
        // Out, not hitting yet; next seen having touched, its player out of the move by then.
        let mut attempts = begun(true);
        let placed = OwnThing { hits: false, ..shot(7) };
        assert_eq!(tick(&mut attempts, &in_state(ATTACKS, 5), &[placed], false), None);
        assert_eq!(tick(&mut attempts, &in_state(0, 1), &[placed], false), None);
        let touched = OwnThing {
            touched: true,
            ..placed
        };
        assert_eq!(
            tick(&mut attempts, &in_state(0, 2), &[touched], false),
            Some(AttemptEnd::Touched)
        );
    }

    #[test]
    fn something_out_before_its_player_is_hit_is_followed_on_to_what_it_comes_to() {
        // Out, not hitting yet, when its player is hit: it goes on, and touches.
        let mut attempts = begun(true);
        let placed = OwnThing { hits: false, ..shot(7) };
        assert_eq!(tick(&mut attempts, &in_state(ATTACKS, 5), &[placed], false), None);
        assert_eq!(tick(&mut attempts, &in_state(5000, 0), &[placed], true), None);
        let attacking = OwnThing { hits: true, ..placed };
        assert_eq!(tick(&mut attempts, &in_state(5000, 1), &[attacking], false), None);
        let touched = OwnThing {
            touched: true,
            ..attacking
        };
        assert_eq!(
            tick(&mut attempts, &in_state(5000, 2), &[touched], false),
            Some(AttemptEnd::Touched)
        );
        // Hit with nothing out of it yet: cut short.
        let mut attempts = begun(true);
        assert_eq!(
            tick(&mut attempts, &in_state(ATTACKS, 2), &[], true),
            Some(AttemptEnd::CutShort)
        );
    }

    #[test]
    fn a_shot_gone_from_a_full_list_is_over_unless_newer_things_may_have_pushed_it_off() {
        // The shot is the newest of four things shown; it goes, and something older that was
        // left out comes back into the room: the older ones are still shown, so it is over.
        let mut attempts = begun(true);
        let fired = shot(7);
        let older = [shot(4), shot(3), shot(2)];
        let full = [fired, older[0], older[1], older[2]];
        assert_eq!(tick(&mut attempts, &in_state(ATTACKS, 5), &full, false), None);
        let back_in = [older[0], older[1], older[2], shot(1)];
        assert_eq!(
            tick(&mut attempts, &in_state(0, 1), &back_in, false),
            Some(AttemptEnd::Missed)
        );
        // The shot is the oldest of the four; it goes as a newer thing comes: it may have been
        // pushed off, and says nothing.
        let mut attempts = begun(true);
        assert_eq!(tick(&mut attempts, &in_state(ATTACKS, 5), &[fired], false), None);
        let newer = [shot(10), shot(9), shot(8)];
        let full = [newer[0], newer[1], newer[2], fired];
        assert_eq!(tick(&mut attempts, &in_state(0, 1), &full, false), None);
        let pushed = [shot(11), newer[0], newer[1], newer[2]];
        assert_eq!(
            tick(&mut attempts, &in_state(0, 2), &pushed, false),
            Some(AttemptEnd::CutShort)
        );
    }

    #[test]
    fn with_no_room_the_oldest_is_let_go_of_cut_short() {
        let mut attempts = begun(true);
        attempts.begin(attack(true), &guess(), ENEMY, false);
        let let_go = attempts.begin(attack(false), &guess(), ENEMY, false);
        assert_eq!(
            let_go.map(|outcome| (outcome.end, outcome.judged)),
            Some((AttemptEnd::CutShort, true))
        );
    }
}
