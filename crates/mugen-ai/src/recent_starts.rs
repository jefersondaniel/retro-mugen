//! [`RecentStarts`]: the attacks a computer player started lately, and [`RestRule`]: how many
//! starts of one it is allowed before that attack rests.
//!
//! A computer player picks what scores best, and what scored best a moment ago scores best
//! again. Left to that it carries a match with one move started over and over, and where that
//! move is something fired, it keeps a person a screen away behind one projectile after
//! another. That isn't fair play, whatever it wins. So an attack started twice within five
//! seconds rests: it is no candidate until the first of those starts is five seconds old. What
//! is fired also rests as a kind, after three starts of anything fired, so that taking turns
//! between two projectiles is no way round.
//!
//! The rule is the same at every level, and it reads nothing but what the player itself did:
//! it doesn't know who is ahead, so it is no difficulty that changes by itself. It has no
//! exception, not for an answer to something seen coming, not for an opening and not for a
//! cancel: an exception is a way for whoever plays against it to bring the move back. A start
//! is counted when its state is seen entered, whether the buttons that led there were meant
//! for that attack or for another. It decides
//! what is eligible and adds nothing to what an action is expected to come to, so nothing the
//! player learns is moved by it.
//!
//! Only attacks rest. A dash, a hop back, a move that enters or leaves a mode are how a player
//! gets about, and are never counted.

use mugen_characters::{AttackKind, MoveCatalog, MoveProfile, MoveWay, Stance};
use mugen_commands::RecipeFrame;
use mugen_expressions::StateType;
use mugen_input::{ButtonSet, PlayerButton};

use crate::{Action, HeldChanges, HeldDirections};

mod finished_commands;
#[cfg(test)]
mod finished_commands_tests;

use finished_commands::ReadAhead;
pub use finished_commands::{Finished, LaidButtons, MOST_LAID, MOST_READ_AHEAD};

const DIRECTIONS: ButtonSet = ButtonSet::EMPTY
    .with(PlayerButton::Up)
    .with(PlayerButton::Down)
    .with(PlayerButton::Left)
    .with(PlayerButton::Right);

/// Whether the move `profile` of `catalog` can be made where buttons go in `in_the_air` or on
/// the ground: in the stance the catalog gives it, or by a way that asks for no particular
/// state of its player and lets one there make it, as a special made standing or in the air
/// alike. A way from particular states, a cancel, is left to the stance.
pub(crate) fn made_where_pressed(catalog: &MoveCatalog, profile: &MoveProfile, in_the_air: bool) -> bool {
    if (profile.stance == Stance::Air) == in_the_air {
        return true;
    }
    let there = |way: &MoveWay| {
        if in_the_air {
            way.state_types.contains(StateType::Air)
        } else {
            way.state_types.contains(StateType::Standing) || way.state_types.contains(StateType::Crouching)
        }
    };
    catalog
        .ways_of(profile)
        .iter()
        .any(|way| way.allowed_count == 0 && there(way))
}

/// What `frames` end in pressing, less the directions.
pub(crate) fn pressed_at_the_end_of(frames: &[RecipeFrame]) -> ButtonSet {
    let last = frames.last().map(|frame| frame.held).unwrap_or(ButtonSet::EMPTY);
    pressed_of(last)
}

/// What holding `held` presses, less the directions.
pub(crate) fn pressed_of(held: ButtonSet) -> ButtonSet {
    held.difference(DIRECTIONS)
}

/// The most sets of directions of one motion that are looked for: as many as are kept of
/// what the hands held.
const MOST_DIRECTIONS_READ: usize = crate::DIRECTIONS_KEPT;

/// The sets of directions a motion's frames hold besides its press, in order, each once for
/// as long as it is held: what its commands read before the press.
pub(crate) struct MotionDirections {
    sets: [ButtonSet; MOST_DIRECTIONS_READ],
    count: usize,
}

impl MotionDirections {
    /// Those of `frames`, whose press is `press`.
    pub fn of(frames: &[RecipeFrame], press: ButtonSet) -> Self {
        let mut directions = Self {
            sets: [ButtonSet::EMPTY; MOST_DIRECTIONS_READ],
            count: 0,
        };
        for frame in frames {
            let held = frame.held.difference(press);
            let count = directions.count;
            let repeated = count > 0 && directions.sets[count - 1] == held;
            if held.is_empty() || repeated || count == MOST_DIRECTIONS_READ {
                continue;
            }
            directions.sets[count] = held;
            directions.count += 1;
        }
        directions
    }

    pub fn sets(&self) -> &[ButtonSet] {
        &self.sets[..self.count]
    }

    /// Whether `frames` hold them, in order, whatever else they hold: pressing `frames` is
    /// pressing the motion too.
    pub fn made_by(&self, frames: &[RecipeFrame]) -> bool {
        HeldDirections::NONE.lead_to(self.sets(), 0, frames.iter().map(|frame| frame.held))
    }
}

/// How many different sets of buttons that fire by themselves are told apart: more than the
/// attack buttons a player has, pressed one at a time or two together in the usual ways.
const FIRED_PRESSES_KEPT: usize = 16;

/// Two starts one after the other: what one set of presses that finishes its command twice
/// makes, which [`Rested::has_room_for_two_starts`] asks room for.
const TWO_STARTS: usize = 2;

/// How many starts are remembered. A start is forgotten only when it is too old to count, so
/// a player that fills this within the ticks a start counts for starts no attack until the
/// oldest is that old: the rule is never got round by starting more.
pub const STARTS_REMEMBERED: usize = 32;

/// An attack as it is counted when started: the state its buttons lead to, which is what
/// tells one attack from another whichever buttons entered it, and whether it is fired.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct AttackStart {
    pub state: i32,
    /// It reaches by something fired: a projectile, or a helper that hits.
    pub ranged: bool,
}

impl AttackStart {
    /// Numbers for what a plan starts, an attack or nothing, for telling two computer
    /// players apart.
    pub fn fold(start: Option<Self>, mut fold: impl FnMut(u32)) {
        fold(start.map_or(0, |start| 1 | (start.ranged as u32) << 1));
        fold(start.map_or(0, |start| start.state as u32));
    }

    /// What starting `action` counts as, by what `catalog` says of the move outside any mode.
    /// `None` for what isn't an attack. A decision knows more, which mode its player is in,
    /// and says what it starts itself: this is for whoever starts a candidate in its place.
    pub fn of_catalog(action: Action, catalog: &MoveCatalog) -> Option<Self> {
        let Action::Move(index) = action else {
            return None;
        };
        let profile = catalog.moves().get(index as usize)?;
        let attack = catalog.attack_of(profile)?;
        profile.role.attacks().then_some(Self {
            state: profile.state,
            ranged: attack.kind == AttackKind::Projectile,
        })
    }

    /// What going into `state` counts as, when it is the state of an attack buttons lead to.
    /// `None` for any other state: what a move runs through after its first, a hit, a jump.
    /// This is for a start nobody decided on, seen on the screen: buttons meant for one move
    /// that led to another.
    pub fn of_state(state: i32, catalog: &MoveCatalog) -> Option<Self> {
        let attacks = |profile: &&MoveProfile| profile.state == state && profile.role.attacks();
        let profile = catalog.moves().iter().find(attacks)?;
        let attack = catalog.attack_of(profile)?;
        Some(Self {
            state,
            ranged: attack.kind == AttackKind::Projectile,
        })
    }
}

/// How many starts an attack is allowed, and for how long a start counts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RestRule {
    /// The most starts of one attack that count at once. One more is refused.
    pub most_starts: u8,
    /// The most starts of anything fired that count at once.
    pub most_ranged_starts: u8,
    /// For how many of its player's ticks a start counts.
    pub rested_for: u16,
}

impl RestRule {
    /// The rule every game plays by: two starts of one attack and three of anything fired,
    /// each counting for five seconds.
    pub const FAIR: Self = Self {
        most_starts: 2,
        most_ranged_starts: 3,
        rested_for: 300,
    };

    /// No rule: for whoever measures what the rule costs and what it mends. No game plays
    /// by it.
    pub const NONE: Self = Self {
        most_starts: u8::MAX,
        most_ranged_starts: u8::MAX,
        rested_for: 0,
    };
}

impl RestRule {
    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.most_starts as u32);
        fold(self.most_ranged_starts as u32);
        fold(self.rested_for as u32);
    }
}

impl Default for RestRule {
    fn default() -> Self {
        Self::FAIR
    }
}

/// One start remembered.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Start {
    state: i32,
    /// Its player's tick when the state was entered.
    tick: u32,
    ranged: bool,
    /// Whether this place holds a start at all.
    held: bool,
}

impl Start {
    fn counts(&self, now: u32, rule: &RestRule) -> bool {
        self.held && now.wrapping_sub(self.tick) < rule.rested_for as u32
    }
}

/// The attacks a computer player started lately: every one whose state was entered, by any
/// of its decisions.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RecentStarts {
    starts: [Start; STARTS_REMEMBERED],
    /// Where the next start goes: the place of the oldest.
    next: u8,
}

impl Default for RecentStarts {
    fn default() -> Self {
        Self {
            starts: [Start::default(); STARTS_REMEMBERED],
            next: 0,
        }
    }
}

impl RecentStarts {
    /// The state of `start` was entered on its player's tick `tick`.
    pub fn note(&mut self, start: AttackStart, tick: u32) {
        self.starts[self.next as usize] = Start {
            state: start.state,
            tick,
            ranged: start.ranged,
            held: true,
        };
        self.next = (self.next + 1) % STARTS_REMEMBERED as u8;
    }

    /// What rests on its player's tick `now` by `rule`. Worked out once a decision.
    pub fn rested(&self, now: u32, rule: &RestRule) -> Rested {
        let mut rested = Rested::nothing();
        self.count_into(now, rule, &mut rested);
        rested
    }

    /// [`rested`](Self::rested), counted into `rested`, which holds nothing yet
    /// ([`Rested::NOTHING`]): a decision counts where it keeps what rests, rather than copying
    /// its thousands of bytes there.
    pub fn count_into(&self, now: u32, rule: &RestRule, rested: &mut Rested) {
        rested.most_starts = rule.most_starts;
        rested.most_ranged_starts = rule.most_ranged_starts;
        let mut counted = 0;
        let mut ranged = 0;
        for (place, start) in self.starts.iter().enumerate() {
            if !start.counts(now, rule) {
                continue;
            }
            counted += 1;
            ranged += start.ranged as usize;
            // A state is taken the once: as one start short of resting at the start that brings
            // it to one fewer than the most allowed, and as resting, and no longer short, at the
            // start that brings it to the most.
            let of_this_state = |other: &&Start| other.counts(now, rule) && other.state == start.state;
            let so_far = self.starts[..=place].iter().filter(of_this_state).count();
            if so_far + 1 == rule.most_starts as usize {
                rested.one_short[rested.one_short_count as usize] = start.state;
                rested.one_short_count += 1;
            }
            if so_far == rule.most_starts as usize {
                rested.states[rested.count as usize] = start.state;
                rested.count += 1;
                rested.no_longer_short(start.state);
            }
        }
        rested.counted = counted as u8;
        rested.ranged_counted = ranged as u8;
        rested.ranged = ranged >= rule.most_ranged_starts as usize;
        rested.everything = counted == STARTS_REMEMBERED;
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.next as u32);
        for start in self.starts.iter().filter(|start| start.held) {
            fold(start.state as u32);
            fold(start.tick);
            fold(start.ranged as u32);
        }
    }
}

/// The attacks that rest at one decision.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rested {
    /// The states that rest: the first `count` places.
    states: [i32; STARTS_REMEMBERED],
    count: u8,
    /// The states one start short of resting, in the first `one_short_count` places; how many
    /// starts count in all, and of things fired; and the most of each the rule allows: what
    /// rests once a few more attacks are started.
    one_short: [i32; STARTS_REMEMBERED],
    one_short_count: u8,
    counted: u8,
    ranged_counted: u8,
    most_starts: u8,
    most_ranged_starts: u8,
    /// The plain attacks among them, one press with no motion before: what is pressed for
    /// each and where from, in the first `plain_count` places.
    plain: [PlainPress; STARTS_REMEMBERED],
    plain_count: u8,
    /// The moves of the catalog that lead to attacks that rest, those that fire among them
    /// while everything fired rests, by their places in it, in the first `moves_count` places.
    moves: [u16; STARTS_REMEMBERED],
    moves_count: u8,
    /// There were more of those than places, or every attack rests: the catalog itself is
    /// looked through.
    more_moves: bool,
    /// The directions its hands held lately, and its player's tick now: what a press made
    /// now follows.
    held: HeldDirections,
    now: u32,
    /// Every change of what its hands held lately, buttons and directions: what a press made
    /// now is read after by the commands of the moves that rest.
    changes: HeldChanges,
    /// The commands of the first resting moves read over those changes, once a decision, in
    /// the first `read_ahead_count` places.
    read_ahead: [ReadAhead; MOST_READ_AHEAD],
    read_ahead_count: u8,
    /// Those are every resting move with commands.
    read_ahead_whole: bool,
    /// While everything fired rests: what is pressed for each plain attack that fires, from
    /// wherever it is made, in the first `fired_count` places.
    fired: [ButtonSet; FIRED_PRESSES_KEPT],
    fired_count: u8,
    /// There were more of those than places: any attack button counts as one.
    any_press_fires: bool,
    /// Everything fired rests.
    ranged: bool,
    /// Every attack rests: as many starts count as are remembered.
    everything: bool,
    /// The buttons of the catalog's press marker feeds whose move's attack rests, once the
    /// catalog is known (`None` before): a press of none of them leaves no marker a resting
    /// move's entry reads.
    resting_feed_buttons: Option<ButtonSet>,
}

/// What is pressed for a plain attack, and where it is made from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct PlainPress {
    pressed: ButtonSet,
    stance: Stance,
}

impl PlainPress {
    const NONE: Self = Self {
        pressed: ButtonSet::EMPTY,
        stance: Stance::Standing,
    };
}

impl Rested {
    pub const NOTHING: Self = Self {
        states: [0; STARTS_REMEMBERED],
        count: 0,
        one_short: [0; STARTS_REMEMBERED],
        one_short_count: 0,
        counted: 0,
        ranged_counted: 0,
        most_starts: RestRule::NONE.most_starts,
        most_ranged_starts: RestRule::NONE.most_ranged_starts,
        plain: [PlainPress::NONE; STARTS_REMEMBERED],
        plain_count: 0,
        moves: [0; STARTS_REMEMBERED],
        moves_count: 0,
        more_moves: false,
        held: HeldDirections::NONE,
        now: 0,
        changes: HeldChanges::NONE,
        read_ahead: [ReadAhead::NONE; MOST_READ_AHEAD],
        read_ahead_count: 0,
        read_ahead_whole: false,
        fired: [ButtonSet::EMPTY; FIRED_PRESSES_KEPT],
        fired_count: 0,
        any_press_fires: false,
        ranged: false,
        everything: false,
        resting_feed_buttons: None,
    };

    /// [`NOTHING`](Self::NOTHING), made on the spot: the commands read ahead hold nothing, and
    /// so only whether each holds a reading is written of them, not the thousands of bytes a
    /// copy of the constant moves.
    pub fn nothing() -> Self {
        Self {
            states: [0; STARTS_REMEMBERED],
            count: 0,
            one_short: [0; STARTS_REMEMBERED],
            one_short_count: 0,
            counted: 0,
            ranged_counted: 0,
            most_starts: RestRule::NONE.most_starts,
            most_ranged_starts: RestRule::NONE.most_ranged_starts,
            plain: [PlainPress::NONE; STARTS_REMEMBERED],
            plain_count: 0,
            moves: [0; STARTS_REMEMBERED],
            moves_count: 0,
            more_moves: false,
            held: HeldDirections::NONE,
            now: 0,
            changes: HeldChanges::NONE,
            read_ahead: std::array::from_fn(|_| ReadAhead::none()),
            read_ahead_count: 0,
            read_ahead_whole: false,
            fired: [ButtonSet::EMPTY; FIRED_PRESSES_KEPT],
            fired_count: 0,
            any_press_fires: false,
            ranged: false,
            everything: false,
            resting_feed_buttons: None,
        }
    }

    /// Whether `start` is refused.
    pub fn holds(&self, start: AttackStart) -> bool {
        self.everything || start.ranged && self.ranged || self.states[..self.count as usize].contains(&start.state)
    }

    /// `state` reached the most starts allowed: it rests, and is no longer one short.
    fn no_longer_short(&mut self, state: i32) {
        let count = self.one_short_count as usize;
        if let Some(place) = self.one_short[..count].iter().position(|short| *short == state) {
            self.one_short[place] = self.one_short[count - 1];
            self.one_short_count -= 1;
        }
    }

    /// Whether `state` is one start short of resting.
    fn is_one_short(&self, state: i32) -> bool {
        self.one_short[..self.one_short_count as usize].contains(&state)
    }

    /// Whether `start` is refused once the attacks `started` have been started too, on top of
    /// the starts that count now: what a move set about after those, as a string's follow-up
    /// is after the string's own moves before it, starts. Started once among them, it rests
    /// when it was one start short; started as often as the rule allows, it rests whatever
    /// counted before. (A string starts each of its moves once.)
    pub fn holds_once_started(&self, start: AttackStart, started: &[AttackStart]) -> bool {
        if self.holds(start) {
            return true;
        }
        let again = started.iter().filter(|other| other.state == start.state).count();
        let fired_again = started.iter().filter(|other| other.ranged).count();
        again >= self.most_starts as usize
            || again > 0 && self.is_one_short(start.state)
            || start.ranged && self.ranged_counted as usize + fired_again >= self.most_ranged_starts as usize
            || self.counted as usize + started.len() >= STARTS_REMEMBERED
    }

    /// Whether the rule has room for two starts of `start` one after the other, each allowed
    /// as it comes: no more of its state's starts count than the most allowed less two, nor of
    /// things fired when it fires, nor of all that is remembered. A state that neither rests
    /// nor is one start short has no more than that.
    pub fn has_room_for_two_starts(&self, start: AttackStart) -> bool {
        let fired_room = !start.ranged || self.ranged_counted as usize + TWO_STARTS <= self.most_ranged_starts as usize;
        self.most_starts as usize >= TWO_STARTS
            && !self.holds(start)
            && !self.is_one_short(start.state)
            && fired_room
            && self.counted as usize + TWO_STARTS <= STARTS_REMEMBERED
    }

    /// Whether anything rests once the attacks `started` have been started too, each once.
    pub fn is_anything_once_started(&self, started: &[AttackStart]) -> bool {
        self.note().is_anything() || started.iter().any(|start| self.holds_once_started(*start, started))
    }

    /// The same, knowing which moves of `catalog` lead to the attacks that rest, and which of
    /// those are plain attacks. Worked out once a decision, over the few states that rest.
    pub fn knowing(mut self, catalog: &MoveCatalog) -> Self {
        self.know_catalog(catalog);
        self
    }

    /// [`knowing`](Self::knowing), in place: a decision builds its rested attacks where they are
    /// kept rather than copying their thousands of bytes from one step to the next.
    pub fn know_catalog(&mut self, catalog: &MoveCatalog) {
        // With every attack resting, the catalog itself is the list.
        self.more_moves = self.everything;
        for place in 0..self.count as usize {
            let state = self.states[place];
            for (index, profile) in catalog.moves().iter().enumerate() {
                if profile.state == state && profile.role.attacks() {
                    self.note_move(index as u16);
                }
            }
            let plain =
                |profile: &&MoveProfile| profile.state == state && profile.frame_count == 1 && profile.role.attacks();
            let Some(profile) = catalog.moves().iter().find(plain) else {
                continue;
            };
            let pressed = pressed_at_the_end_of(catalog.frames_of(profile));
            if pressed.is_empty() {
                continue;
            }
            self.note_plain(pressed, profile.stance);
        }
        if self.ranged {
            for (index, profile) in catalog.moves().iter().enumerate() {
                let attack = catalog.attack_of(profile);
                if profile.role.attacks() && attack.is_some_and(|attack| attack.kind == AttackKind::Projectile) {
                    self.note_move(index as u16);
                }
            }
            let fires = |profile: &&MoveProfile| {
                let attack = catalog.attack_of(profile);
                profile.frame_count == 1 && attack.is_some_and(|attack| attack.kind == AttackKind::Projectile)
            };
            for profile in catalog.moves().iter().filter(fires) {
                self.note_fired(pressed_at_the_end_of(catalog.frames_of(profile)));
            }
        }
        self.resting_feed_buttons = self.feed_buttons_resting(catalog);
    }

    /// The buttons of `catalog`'s press marker feeds whose move's attack rests: `None` where a
    /// feed that rests has no button of its own, and every press may read it.
    fn feed_buttons_resting(&self, catalog: &MoveCatalog) -> Option<ButtonSet> {
        let mut buttons = ButtonSet::EMPTY;
        for feed in catalog.press_marker_feeds() {
            let start = AttackStart::of_catalog(Action::Move(feed.move_index), catalog);
            if !start.is_some_and(|start| self.holds(start)) {
                continue;
            }
            if feed.button.is_empty() {
                return None;
            }
            buttons = buttons.union(feed.button);
        }
        Some(buttons)
    }

    /// The buttons of the press marker feeds whose move's attack rests, where the catalog was
    /// known ([`knowing`](Self::knowing)).
    pub(crate) fn resting_feed_buttons(&self) -> Option<ButtonSet> {
        self.resting_feed_buttons
    }

    /// Pressing `pressed` and nothing before is an attack that fires, and everything fired
    /// rests.
    fn note_fired(&mut self, pressed: ButtonSet) {
        let known = &self.fired[..self.fired_count as usize];
        if pressed.is_empty() || known.contains(&pressed) {
            return;
        }
        if (self.fired_count as usize) < FIRED_PRESSES_KEPT {
            self.fired[self.fired_count as usize] = pressed;
            self.fired_count += 1;
        } else {
            self.any_press_fires = true;
        }
    }

    /// The same, knowing that its hands held `held` lately, as of its player's tick `now`.
    pub fn after(mut self, held: &HeldDirections, now: u32) -> Self {
        self.know_held(held, now);
        self
    }

    /// [`after`](Self::after), in place.
    pub fn know_held(&mut self, held: &HeldDirections, now: u32) {
        self.held = *held;
        self.now = now;
    }

    /// Whether the buttons `profile`'s last frame presses, after the directions its hands
    /// held lately and those of `profile`'s own frames, make a motion of `catalog` other than
    /// the one at `index` whose attack rests. The directions of a motion are read for as long
    /// as its commands read them back ([`MoveProfile::reads_back`]), whatever they were held
    /// for: one motion, another on the same directions, a guard and a crouch. A press within
    /// that time of them, of the motion's buttons or more, is the motion as much as the move
    /// it was pressed for.
    pub fn holds_a_press_after_held_directions(
        &self,
        catalog: &MoveCatalog,
        index: u16,
        profile: &MoveProfile,
    ) -> bool {
        if !self.note().is_anything() {
            return false;
        }
        let frames = catalog.frames_of(profile);
        let pressed = pressed_at_the_end_of(frames);
        if pressed.is_empty() {
            return false;
        }
        // Its buttons go in once its frames before the last are through, at the soonest.
        let press_at = self.now.wrapping_add(profile.ticks_to_enter.saturating_sub(1) as u32);
        let in_the_air = profile.stance == Stance::Air;
        let made_by_the_press = |other: usize| {
            let motion = &catalog.moves()[other];
            let its_frames = catalog.frames_of(motion);
            let its_press = pressed_at_the_end_of(its_frames);
            if other == index as usize || motion.frame_count < 2 || its_press.is_empty() {
                return false;
            }
            if !pressed.contains_all(its_press) || !made_where_pressed(catalog, motion, in_the_air) {
                return false;
            }
            // From its first direction to its press, as its commands read it.
            let reads_for = motion.ticks_to_enter.saturating_sub(1) as u32 + motion.reads_back as u32;
            let since = press_at.wrapping_sub(reads_for);
            let wanted = MotionDirections::of(its_frames, its_press);
            let own = || frames.iter().map(|frame| frame.held);
            // What its own frames make by themselves, a motion on the same directions with
            // fewer buttons, is the character's to choose between by the order of its files,
            // not something held before: that is left to the starts it is seen to make.
            let by_itself = HeldDirections::NONE.lead_to(wanted.sets(), since, own());
            !by_itself && self.held.lead_to(wanted.sets(), since, own())
        };
        if self.more_moves {
            // Of every move of the catalog, only the motions its press may make are asked whether
            // they rest, as the columns of the catalog's buttons tell them.
            let ends_holding = &catalog.button_columns().motion_ends_holding;
            let may_make = |other: &usize| {
                let its_press = ends_holding.get(*other).map_or(pressed, |held| pressed_of(*held));
                *other != index as usize && !its_press.is_empty() && pressed.contains_all(its_press)
            };
            return (0..catalog.moves().len())
                .filter(may_make)
                .filter(|other| self.move_rests(catalog, *other as u16))
                .any(made_by_the_press);
        }
        self.any_resting_move(catalog, made_by_the_press)
    }

    /// Whether `test` holds of any move of `catalog` that leads to an attack that rests.
    fn any_resting_move(&self, catalog: &MoveCatalog, mut test: impl FnMut(usize) -> bool) -> bool {
        if self.more_moves {
            let resting = |other: &usize| {
                AttackStart::of_catalog(Action::Move(*other as u16), catalog).is_some_and(|start| self.holds(start))
            };
            return (0..catalog.moves().len()).filter(resting).any(&mut test);
        }
        self.moves[..self.moves_count as usize]
            .iter()
            .any(|other| test(*other as usize))
    }

    /// The move at `index` of the catalog leads to a state that rests.
    fn note_move(&mut self, index: u16) {
        if (self.moves_count as usize) < STARTS_REMEMBERED {
            self.moves[self.moves_count as usize] = index;
            self.moves_count += 1;
        } else {
            self.more_moves = true;
        }
    }

    /// Whether another move of `catalog` than the one at `index`, made by the very buttons of
    /// `profile` from the same stance, leads to an attack that rests. What tells two such
    /// moves apart is the character's own, how near its opponent is or a variable its files
    /// keep, and no press says which of them comes out: setting about either is a way to the
    /// other.
    pub fn holds_the_buttons_of(&self, catalog: &MoveCatalog, index: u16, profile: &MoveProfile) -> bool {
        if !self.note().is_anything() {
            return false;
        }
        debug_assert_eq!(
            catalog.moves().get(index as usize),
            Some(profile),
            "the move at {index}"
        );
        // The moves made by its very frames from its stance are those the catalog's columns of
        // buttons keep beside it: most moves have none.
        let twins = catalog.button_columns().twins_of(index);
        twins.into_iter().any(|twin| self.move_rests(catalog, twin))
    }

    /// Whether the move at `other` of `catalog` leads to an attack that rests.
    fn move_rests(&self, catalog: &MoveCatalog, other: u16) -> bool {
        if self.more_moves {
            return AttackStart::of_catalog(Action::Move(other), catalog).is_some_and(|start| self.holds(start));
        }
        self.moves[..self.moves_count as usize].contains(&other)
    }

    /// A state that rests is the plain attack made from `stance` by pressing `pressed`.
    fn note_plain(&mut self, pressed: ButtonSet, stance: Stance) {
        self.plain[self.plain_count as usize] = PlainPress { pressed, stance };
        self.plain_count += 1;
    }

    /// Whether a plain attack rests that is made from `stance` by the buttons `frames` end
    /// in. A move that asks for more than its buttons, an opponent within reach of a throw,
    /// comes out as that attack when the more isn't so: setting about it is a way to the
    /// attack once more.
    pub fn holds_the_press_of(&self, frames: &[RecipeFrame], stance: Stance) -> bool {
        let pressed = pressed_at_the_end_of(frames);
        let same = |plain: &PlainPress| plain.pressed == pressed && plain.stance == stance;
        self.plain[..self.plain_count as usize].iter().any(same)
    }

    /// Whether everything fired rests and the buttons `frames` end in are, or hold, those
    /// of a plain attack that fires. On a character whose buttons fire, whatever else those
    /// buttons are pressed for, a dash, a change of mode, a motion that didn't come out,
    /// is one more thing fired when it fails: so none of it is set about while what is fired
    /// rests.
    pub fn holds_a_press_that_fires(&self, frames: &[RecipeFrame]) -> bool {
        let pressed = pressed_at_the_end_of(frames);
        if pressed.is_empty() {
            return false;
        }
        let fires = |fired: &ButtonSet| pressed.contains_all(*fired);
        self.any_press_fires || self.fired[..self.fired_count as usize].iter().any(fires)
    }

    /// The same in a few numbers, for whoever keeps a record of a decision.
    pub fn note(&self) -> RestedNote {
        RestedNote {
            attacks: self.count,
            ranged: self.ranged,
            everything: self.everything,
        }
    }
}

/// The two tests of a move's buttons against those of the moves that rest as they were, every
/// other move asked of frame by frame: what the tests hold the columns of a catalog's buttons
/// to.
#[cfg(test)]
impl Rested {
    pub(crate) fn holds_the_buttons_of_as_it_was(
        &self,
        catalog: &MoveCatalog,
        index: u16,
        profile: &MoveProfile,
    ) -> bool {
        if !self.note().is_anything() {
            return false;
        }
        let frames = catalog.frames_of(profile);
        let same_buttons = |other: usize| {
            let sister = &catalog.moves()[other];
            other != index as usize && sister.stance == profile.stance && catalog.frames_of(sister) == frames
        };
        self.any_resting_move(catalog, same_buttons)
    }

    pub(crate) fn holds_a_press_after_held_directions_as_it_was(
        &self,
        catalog: &MoveCatalog,
        index: u16,
        profile: &MoveProfile,
    ) -> bool {
        if !self.note().is_anything() {
            return false;
        }
        let frames = catalog.frames_of(profile);
        let pressed = pressed_at_the_end_of(frames);
        if pressed.is_empty() {
            return false;
        }
        // Its buttons go in once its frames before the last are through, at the soonest.
        let press_at = self.now.wrapping_add(profile.ticks_to_enter.saturating_sub(1) as u32);
        let in_the_air = profile.stance == Stance::Air;
        let made_by_the_press = |other: usize| {
            let motion = &catalog.moves()[other];
            let its_frames = catalog.frames_of(motion);
            let its_press = pressed_at_the_end_of(its_frames);
            if other == index as usize || motion.frame_count < 2 || its_press.is_empty() {
                return false;
            }
            if !pressed.contains_all(its_press) || !made_where_pressed(catalog, motion, in_the_air) {
                return false;
            }
            // From its first direction to its press, as its commands read it.
            let reads_for = motion.ticks_to_enter.saturating_sub(1) as u32 + motion.reads_back as u32;
            let since = press_at.wrapping_sub(reads_for);
            let wanted = MotionDirections::of(its_frames, its_press);
            let own = || frames.iter().map(|frame| frame.held);
            // What its own frames make by themselves, a motion on the same directions with
            // fewer buttons, is the character's to choose between by the order of its files,
            // not something held before: that is left to the starts it is seen to make.
            let by_itself = HeldDirections::NONE.lead_to(wanted.sets(), since, own());
            !by_itself && self.held.lead_to(wanted.sets(), since, own())
        };
        self.any_resting_move(catalog, made_by_the_press)
    }
}

/// What rested at a decision, for a record of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RestedNote {
    /// How many attacks rested for having been started as often as one may be.
    pub attacks: u8,
    /// Everything fired rested, for as many starts of things fired as there may be.
    pub ranged: bool,
    /// Every attack rested, because as many starts counted as are remembered.
    pub everything: bool,
}

impl RestedNote {
    pub fn is_anything(&self) -> bool {
        self.attacks > 0 || self.ranged || self.everything
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PUNCH: AttackStart = AttackStart {
        state: 200,
        ranged: false,
    };
    const KICK: AttackStart = AttackStart {
        state: 230,
        ranged: false,
    };
    const FIREBALL: AttackStart = AttackStart {
        state: 1000,
        ranged: true,
    };
    const BEAM: AttackStart = AttackStart {
        state: 3000,
        ranged: true,
    };
    const FAIR: RestRule = RestRule::FAIR;
    const WINDOW: u32 = RestRule::FAIR.rested_for as u32;

    #[test]
    fn an_attack_started_twice_rests_until_its_first_start_is_too_old_to_count() {
        let mut starts = RecentStarts::default();
        starts.note(PUNCH, 10);
        assert!(!starts.rested(11, &FAIR).holds(PUNCH), "once is allowed again");
        starts.note(PUNCH, 50);
        assert!(starts.rested(51, &FAIR).holds(PUNCH));
        assert!(
            !starts.rested(51, &FAIR).holds(KICK),
            "another attack doesn't rest for it"
        );
        assert!(starts.rested(10 + WINDOW - 1, &FAIR).holds(PUNCH));
        assert!(
            !starts.rested(10 + WINDOW, &FAIR).holds(PUNCH),
            "the first start no longer counts"
        );
        assert_eq!(starts.rested(51, &FAIR).note().attacks, 1);
    }

    #[test]
    fn what_is_fired_rests_as_a_kind_after_three_starts_of_anything_fired() {
        let mut starts = RecentStarts::default();
        starts.note(FIREBALL, 10);
        starts.note(BEAM, 40);
        let rested = starts.rested(41, &FAIR);
        assert!(!rested.holds(FIREBALL) && !rested.holds(BEAM));
        starts.note(FIREBALL, 70);
        let rested = starts.rested(71, &FAIR);
        assert!(rested.holds(FIREBALL), "by itself and as something fired");
        assert!(
            rested.holds(BEAM),
            "started once, and still refused: three things were fired"
        );
        assert!(!rested.holds(PUNCH));
        assert!(rested.note().ranged);
        // The first is too old to count: two things were fired, and each of them once.
        let rested = starts.rested(10 + WINDOW, &FAIR);
        assert!(!rested.holds(FIREBALL) && !rested.holds(BEAM));
        assert!(!rested.note().is_anything());
    }

    #[test]
    fn other_attacks_started_in_between_dont_bring_a_rested_one_back() {
        let mut starts = RecentStarts::default();
        starts.note(PUNCH, 1);
        starts.note(PUNCH, 2);
        for other in 0..STARTS_REMEMBERED as u32 - 2 {
            let state = 1000 + other as i32;
            starts.note(AttackStart { state, ranged: false }, 3 + other);
        }
        let now = STARTS_REMEMBERED as u32 + 1;
        let rested = starts.rested(now, &FAIR);
        assert!(rested.holds(PUNCH));
        assert!(rested.note().everything, "as many count as are remembered");
        assert!(rested.holds(KICK), "so nothing is started that would push a start out");
        // Once the oldest no longer counts there is room again, and the punch has one start left.
        let rested = starts.rested(1 + WINDOW, &FAIR);
        assert!(!rested.note().everything && !rested.holds(KICK) && !rested.holds(PUNCH));
    }

    #[test]
    fn a_move_that_ends_in_the_buttons_of_a_plain_attack_that_rests_is_held_with_it() {
        let punch = ButtonSet::EMPTY.with(PlayerButton::Y);
        let mut rested = Rested::NOTHING;
        rested.note_plain(punch, Stance::Standing);
        let frame = |held: ButtonSet| RecipeFrame { held, ticks: 1 };
        // A throw: the same button with forward held.
        let throw = [frame(punch.with(PlayerButton::Right))];
        assert!(rested.holds_the_press_of(&throw, Stance::Standing));
        // The same button from a crouch is another attack, and another button another.
        assert!(!rested.holds_the_press_of(&throw, Stance::Crouching));
        let kick = [frame(ButtonSet::EMPTY.with(PlayerButton::B).with(PlayerButton::Right))];
        assert!(!rested.holds_the_press_of(&kick, Stance::Standing));
        assert!(!Rested::NOTHING.holds_the_press_of(&throw, Stance::Standing));
    }

    #[test]
    fn a_move_made_by_the_very_buttons_of_an_attack_that_rests_from_the_same_stance_rests_with_it() {
        use crate::test_character::{
            catalog_with_a_sister, move_to, CROUCHING_PUNCH_STATE, MOTION_STATE, PUNCH_STATE, SISTER_PUNCH_STATE,
        };
        let mine = catalog_with_a_sister();
        let [punch, sister, crouching, motion] =
            [PUNCH_STATE, SISTER_PUNCH_STATE, CROUCHING_PUNCH_STATE, MOTION_STATE].map(|state| move_to(&mine, state));
        let made_by =
            |rested: &Rested, index: u16| rested.holds_the_buttons_of(&mine, index, &mine.moves()[index as usize]);
        let mut starts = RecentStarts::default();
        let start = AttackStart::of_catalog(Action::Move(sister), &mine).unwrap();
        starts.note(start, 0);
        assert!(
            !made_by(&starts.rested(1, &FAIR).knowing(&mine), punch),
            "the sister doesn't rest yet"
        );
        starts.note(start, 1);
        let rested = starts.rested(2, &FAIR).knowing(&mine);
        assert!(made_by(&rested, punch), "the same button, standing");
        assert!(
            !made_by(&rested, crouching),
            "the same button from a crouch is other buttons"
        );
        assert!(!made_by(&rested, motion), "and so is a motion that ends in it");
        assert!(!made_by(&rested, sister), "the sister rests for its own starts");
        assert!(rested.holds(start));
    }

    #[test]
    fn a_press_soon_after_a_motions_directions_rests_while_the_motion_does() {
        use crate::test_character::{catalog, move_to, CROUCHING_PUNCH_STATE, MOTION_STATE, PUNCH_STATE};
        let mine = catalog();
        let [punch, crouching, motion] =
            [PUNCH_STATE, CROUCHING_PUNCH_STATE, MOTION_STATE].map(|state| move_to(&mine, state));
        let reads_back = mine.moves()[motion as usize].reads_back as u32;
        assert!(reads_back > 0, "the motion's directions wait for its button a while");
        let after = |rested: &Rested, index: u16| {
            rested.holds_a_press_after_held_directions(&mine, index, &mine.moves()[index as usize])
        };
        // The motion's directions were held, for a dash or a guard or anything, and nothing since.
        let down = ButtonSet::EMPTY.with(PlayerButton::Down);
        let forward = ButtonSet::EMPTY.with(PlayerButton::Right);
        let mut held = HeldDirections::NONE;
        for (tick, directions) in [down, down.union(forward), forward].into_iter().enumerate() {
            held.held(directions, tick as u32);
        }
        let mut starts = RecentStarts::default();
        let start = AttackStart::of_catalog(Action::Move(motion), &mine).unwrap();
        starts.note(start, 0);
        let soon = 3;
        let once = starts.rested(soon, &FAIR).knowing(&mine).after(&held, soon);
        assert!(!after(&once, punch), "the motion doesn't rest yet");
        starts.note(start, 1);
        let rested = starts.rested(soon, &FAIR).knowing(&mine).after(&held, soon);
        assert!(after(&rested, punch), "the punch's button makes the motion");
        assert!(after(&rested, crouching), "and so does it pressed crouching");
        assert!(!after(&rested, motion), "the motion rests for its own starts");
        // Down was let go on the second tick: the motion's commands read back no further than
        // its own frames and the ticks they wait.
        let late = mine.moves()[motion as usize].ticks_to_enter as u32 + reads_back + 2;
        let rested = starts.rested(late, &FAIR).knowing(&mine).after(&held, late);
        assert!(!after(&rested, punch), "the directions are too old to be read with it");
        let rested = starts
            .rested(soon, &FAIR)
            .knowing(&mine)
            .after(&HeldDirections::NONE, soon);
        assert!(!after(&rested, punch), "with nothing held before, a press is a press");
    }

    #[test]
    fn while_what_is_fired_rests_no_move_ends_in_buttons_that_fire_by_themselves() {
        let fires = ButtonSet::EMPTY.with(PlayerButton::X);
        let frame = |held: ButtonSet| RecipeFrame { held, ticks: 1 };
        let dash = [frame(fires.with(PlayerButton::Y))];
        let kick = [frame(ButtonSet::EMPTY.with(PlayerButton::B))];
        let walk = [frame(ButtonSet::EMPTY.with(PlayerButton::Right))];
        let mut rested = Rested::NOTHING;
        rested.note_fired(fires);
        assert!(rested.holds_a_press_that_fires(&dash));
        assert!(!rested.holds_a_press_that_fires(&kick));
        assert!(!rested.holds_a_press_that_fires(&walk));
        assert!(!Rested::NOTHING.holds_a_press_that_fires(&dash));
        // More kinds than there is room for: any attack button counts.
        for bits in 0..2 * FIRED_PRESSES_KEPT as u16 {
            rested.note_fired(ButtonSet::from_bits((bits + 1) << 4));
        }
        assert!(rested.holds_a_press_that_fires(&kick));
        assert!(!rested.holds_a_press_that_fires(&walk));
    }

    #[test]
    fn an_attack_started_once_rests_once_a_string_starts_it_again_and_what_is_fired_once_more() {
        let mut starts = RecentStarts::default();
        starts.note(PUNCH, 10);
        starts.note(FIREBALL, 20);
        starts.note(BEAM, 30);
        let rested = starts.rested(31, &FAIR);
        assert!(!rested.holds_once_started(PUNCH, &[]), "nothing started: as it is now");
        assert!(rested.holds_once_started(PUNCH, &[PUNCH]), "its second start rests it");
        assert!(
            rested.holds_once_started(PUNCH, &[KICK, PUNCH]),
            "wherever in the string"
        );
        assert!(
            !rested.holds_once_started(KICK, &[PUNCH]),
            "another attack doesn't rest for it"
        );
        assert!(!rested.holds_once_started(KICK, &[KICK]), "once is allowed again");
        assert!(
            rested.holds_once_started(FIREBALL, &[BEAM]),
            "a third thing fired rests what is fired"
        );
        assert!(!rested.is_anything_once_started(&[KICK]));
        assert!(rested.is_anything_once_started(&[PUNCH]));
    }

    #[test]
    fn with_no_rule_nothing_rests() {
        let mut starts = RecentStarts::default();
        for tick in 0..STARTS_REMEMBERED as u32 * 2 {
            starts.note(FIREBALL, tick);
        }
        let rested = starts.rested(STARTS_REMEMBERED as u32 * 2, &RestRule::NONE);
        assert!(!rested.holds(FIREBALL));
        assert!(!rested.note().is_anything());
    }

    #[test]
    fn ticks_that_wrap_round_count_as_the_ticks_that_passed() {
        let mut starts = RecentStarts::default();
        starts.note(PUNCH, u32::MAX - 5);
        starts.note(PUNCH, u32::MAX);
        assert!(starts.rested(4, &FAIR).holds(PUNCH));
        assert!(!starts.rested((u32::MAX - 5).wrapping_add(WINDOW), &FAIR).holds(PUNCH));
    }

    #[test]
    fn nothing_made_on_the_spot_is_the_constant() {
        assert_eq!(Rested::nothing(), Rested::NOTHING);
    }

    #[test]
    fn the_columns_of_the_buttons_tell_what_rests_as_every_move_asked_of_did() {
        use crate::test_character::{
            catalog, catalog_with_a_cancel, catalog_with_a_release_of_down, catalog_with_a_shot, catalog_with_a_sister,
            catalog_with_an_air_kick_and_motion, catalog_with_button_motions, catalog_with_button_motions_as_cancels,
            catalog_with_presses_together, catalog_with_twins,
        };
        let catalogs = [
            catalog(),
            catalog_with_a_sister(),
            catalog_with_a_cancel(),
            catalog_with_presses_together(),
            catalog_with_button_motions(),
            catalog_with_button_motions_as_cancels(),
            catalog_with_a_release_of_down(),
            catalog_with_an_air_kick_and_motion(),
            catalog_with_a_shot(),
            catalog_with_twins(),
        ];
        let [down, forward, back] = [PlayerButton::Down, PlayerButton::Right, PlayerButton::Left]
            .map(|direction| ButtonSet::EMPTY.with(direction));
        let motions = [
            vec![],
            vec![down, down.union(forward), forward],
            vec![down, down.union(back), back],
            vec![forward, down, down.union(forward)],
        ];
        let mut compared = 0;
        let mut everything = 0;
        for mine in &catalogs {
            let starts_of_the_catalog: Vec<AttackStart> = (0..mine.moves().len() as u16)
                .filter_map(|index| AttackStart::of_catalog(Action::Move(index), mine))
                .collect();
            // Each start of the catalog twice, all of them, and as many others as are remembered.
            let mut noted: Vec<Vec<AttackStart>> = vec![vec![]];
            noted.extend(starts_of_the_catalog.iter().map(|start| vec![*start, *start]));
            noted.push(
                starts_of_the_catalog
                    .iter()
                    .flat_map(|start| [*start, *start])
                    .collect(),
            );
            noted.push(
                (0..STARTS_REMEMBERED as i32)
                    .map(|other| AttackStart {
                        state: 5000 + other,
                        ranged: false,
                    })
                    .collect(),
            );
            for starts in &noted {
                let mut recent = RecentStarts::default();
                for (tick, start) in starts.iter().enumerate() {
                    recent.note(*start, tick as u32);
                }
                let now = starts.len() as u32;
                for motion in &motions {
                    let mut held = HeldDirections::NONE;
                    for (tick, directions) in motion.iter().enumerate() {
                        held.held(*directions, now + tick as u32);
                    }
                    for soon in [0, 2, 6] {
                        let at = now + motion.len() as u32 + soon;
                        let rested = recent.rested(at, &FAIR).knowing(mine).after(&held, at);
                        everything += rested.note().everything as usize;
                        for (index, profile) in mine.moves().iter().enumerate() {
                            let index = index as u16;
                            assert_eq!(
                                rested.holds_the_buttons_of(mine, index, profile),
                                rested.holds_the_buttons_of_as_it_was(mine, index, profile),
                                "move {index} after {starts:?}"
                            );
                            assert_eq!(
                                rested.holds_a_press_after_held_directions(mine, index, profile),
                                rested.holds_a_press_after_held_directions_as_it_was(mine, index, profile),
                                "move {index} after {starts:?} and {motion:?}"
                            );
                            compared += 1;
                        }
                    }
                }
            }
        }
        assert!(everything > 0, "every attack rests in some");
        assert!(compared > 1_000, "{compared} moves compared");
    }
}
