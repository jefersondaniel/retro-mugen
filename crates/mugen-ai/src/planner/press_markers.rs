//! The fair-play check of a way's presses: a way isn't laid when a press it makes leaves one of the
//! character's own press markers that a resting move's entry reads, at a tick that entry can pass.
//!
//! The catalog keeps, for each entry its files feed from a press marker, the button, the move, how
//! long the marker is read (the tick it is made on through its remove time after, longer when made
//! in a hit pause) and the entry's ways in. A decision reads the way's laid buttons once for the
//! ticks a feed's button is newly pressed, and for each such press of a resting move's feed asks
//! one thing: is there a tick on which the marker is still read and one of the entry's ways can
//! pass? Each of those is an interval, worked out from where the player is ([`Course`]):
//!
//! - in the move under way, at its time, while it lasts: a way that follows a move from it, from
//!   its least time, with the contact it asks for;
//! - free once the move under way is over: its end settled (its duration known, nothing more can
//!   touch), at the earliest (a contact's pause may hold it longer), or not known;
//! - in the move laid for, after its last press, as it came out: a way that follows that move.
//!
//! On the ticks the press's own command is true, an entry that reads it as well as its marker is
//! made by the press itself, as the order of the character's entries decides; that is the rest
//! rule's other checks' to read. The marker matters where it is read after that.
//!
//! Possible where that is settled: refused. Possible only if the move under way ends as soon as
//! it can: refused and counted apart. Uncertain (the end not known, another marker the entry asks
//! not out, something not read, a contact that may come, a landing): counted, not refused. Nothing
//! is simulated tick by tick and nothing allocates.
//!
//! A double motion's tail is checked the same way ([`judge_tail`]): where a way's laid buttons by
//! themselves make a resting move's commands true on ticks after the first, the entries' order no
//! longer chooses the move laid for there, and the resting move could be entered instead. A slip's
//! buttons may make one true only after their press, as letting go of down held through the
//! motion does; those ticks are all judged, the first too ([`judge_after_the_press`]). And down
//! held through a slip's motion, before its press, may make one true while its player stands or
//! crouches free, or anywhere the hold may keep it ([`judge_hold`]).

use mugen_characters::{MoveCatalog, MoveProfile, MoveWay, PressMarkerFeed, Stance};
use mugen_expressions::StateType;
use mugen_input::{ButtonSet, PlayerButton};

use super::Planner;
use crate::recent_starts::{AttackStart, LaidButtons};
use crate::{Action, MarkersOut, Preparation};

/// The state the common states put a player in standing free, and crouching, and those of
/// getting down to a crouch and up from one.
const STANDING_STATE: i32 = 0;
const CROUCHING_STATE: i32 = 11;
const STAND_TO_CROUCH_STATE: i32 = 10;
const CROUCH_TO_STAND_STATE: i32 = 12;
/// A tick past any marker's reading.
const NEVER: u32 = u32::MAX;

/// What a way's press markers came to.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Verdict {
    /// No resting move fed by its presses can be entered while their markers are read.
    RuledOut = 0,
    /// Something it depends on isn't read: not refused.
    Uncertain = 1,
    /// Possible only if the move under way ends as soon as it can: refused.
    EarliestEnd = 2,
    /// Possible where its player is as far as that is settled: refused.
    Possible = 3,
}

/// Why a verdict is uncertain.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unknown {
    /// The end of the move under way isn't known.
    End = 0,
    /// Another marker the entry asks for isn't out to be read.
    OtherMarker = 1,
    /// The entry asks something not read.
    Unread = 2,
    /// A contact may still come, or may not.
    Contact = 3,
    /// Its player is in the air, and may land.
    Air = 4,
}

/// When control is back from the move under way, as a laid tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ends {
    /// From this tick on, settled: its duration is known and nothing can pause it any more.
    Settled(u32),
    /// From this tick on at the earliest: a contact's pause may hold it longer.
    Earliest(u32),
    /// Not known.
    Unknown,
}

/// Where the laid buttons go in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Base {
    /// With control on the ground, standing or crouching.
    Free { state_type: StateType },
    /// In the state of a move under way: its time on laid tick 0, its contact (`None`: one may
    /// still come), and when it ends.
    InState {
        state: i32,
        state_type: StateType,
        time_at_zero: i32,
        contact: Option<bool>,
        ends: Ends,
    },
    /// In the air.
    Air,
}

/// What a way's laid buttons go through, besides the buttons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Course {
    pub base: Base,
    /// The laid tick of the move's last press, from which it is in its state if it came out.
    pub last_press: u32,
    /// The move laid for: its state and state type, and the first laid tick its own contact can
    /// come on (`None`: not known).
    pub intended_state: i32,
    pub intended_type: StateType,
    pub intended_contact_from: Option<u32>,
    pub power: i32,
    /// Ticks of hit pause its player has left at the decision: no entry runs in them.
    pub hit_pause: u32,
    /// Only presses from this laid tick on are the way's own.
    pub from: u32,
}

/// What a way's presses came to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Judgement {
    pub verdict: Verdict,
    pub unknown: Option<Unknown>,
    pub fed_move: u16,
    pub press_at: u32,
    pub entered_at: u32,
    /// A feed's marker of a resting move was out already at the decision.
    pub already_out: bool,
}

impl Judgement {
    const RULED_OUT: Self = Self {
        verdict: Verdict::RuledOut,
        unknown: None,
        fed_move: 0,
        press_at: 0,
        entered_at: 0,
        already_out: false,
    };

    fn keep_worse(&mut self, other: Judgement) {
        let already_out = self.already_out || other.already_out;
        if other.verdict > self.verdict {
            *self = other;
        }
        self.already_out = already_out;
    }
}

/// The verdict on `laid`, held after `held_before`, going through `course`, for the feeds of
/// `catalog` whose move rests by `resting`, with the player's own markers `live`. Where the
/// buttons of the feeds whose move rests are known (`resting_buttons`), a press of none of them
/// is passed over: no feed it presses rests.
pub fn judge_press_markers(
    catalog: &MoveCatalog,
    course: &Course,
    laid: &LaidButtons,
    held_before: ButtonSet,
    resting: impl Fn(u16) -> bool,
    resting_buttons: Option<ButtonSet>,
    live: &MarkersOut,
) -> Judgement {
    let mut judged = Judgement::RULED_OUT;
    let feeds = catalog.press_marker_feeds();
    if feeds.is_empty() {
        return judged;
    }
    let mut before = held_before;
    for (held, at) in laid.each_set_from() {
        let pressed = held.difference(before);
        before = held;
        if pressed.is_empty() || at < course.from {
            continue;
        }
        if resting_buttons.is_some_and(|buttons| pressed.intersection(buttons).is_empty()) {
            continue;
        }
        for feed in feeds.iter().filter(|feed| pressed.contains_all(feed.button)) {
            if !resting(feed.move_index) {
                continue;
            }
            judged.keep_worse(judge_feed(catalog, feed, course, at, pressed, live));
        }
    }
    judged
}

/// The verdict on one press, at laid tick `at`, of `feed`'s button.
fn judge_feed(
    catalog: &MoveCatalog,
    feed: &PressMarkerFeed,
    course: &Course,
    at: u32,
    pressed: ButtonSet,
    live: &MarkersOut,
) -> Judgement {
    let press_true_for = feed.press_true_for.max(1) as u32;
    // Made on each tick the press is heard, it is read through its life after the last of them;
    // made in a hit pause, through what is left of that pause besides.
    let lengthening = if feed.lengthened && course.hit_pause > at {
        course.hit_pause - at - 1
    } else {
        0
    };
    let read_until = at + press_true_for - 1 + feed.life as u32 + lengthening;
    // The ticks the press's own command makes the entry by itself.
    let command_until = feed.with_command.then_some(at + press_true_for - 1);
    let entries_from = course.hit_pause;
    let already_out = live.last_read_of(feed.marker).is_some_and(|last| last >= 0);
    let mut judged = Judgement {
        fed_move: feed.move_index,
        press_at: at,
        already_out,
        ..Judgement::RULED_OUT
    };
    let window = Window {
        press_at: at,
        command_until,
        read_until,
        entries_from,
        slip_after_its_press: false,
    };
    for way in catalog.ways_of_feed(feed) {
        if way.least_power > course.power {
            continue;
        }
        let found = judge_way(catalog, way, course, &window, Ranges::Feed);
        judged.keep_worse(Judgement {
            fed_move: feed.move_index,
            press_at: at,
            ..found
        });
    }
    if judged.verdict >= Verdict::EarliestEnd {
        if feed.unread {
            judged.verdict = Verdict::Uncertain;
            judged.unknown = Some(Unknown::Unread);
        } else if !others_out(feed, live, judged.entered_at, pressed) {
            judged.verdict = Verdict::Uncertain;
            judged.unknown = Some(Unknown::OtherMarker);
        }
    }
    judged
}

/// The verdict on a resting move's commands, made true by a way's laid
/// buttons by themselves on laid tick `first_true` and true through `last_true`, the way going
/// through `course`: whether `profile` can be entered on one of those ticks after the first,
/// where it couldn't on the first. On the first the character's order of entries chooses between it
/// and the move laid for; on the others it doesn't.
pub fn judge_tail(
    catalog: &MoveCatalog,
    profile: &MoveProfile,
    course: &Course,
    first_true: u32,
    last_true: u32,
) -> Judgement {
    let window = Window {
        press_at: first_true,
        command_until: Some(first_true),
        read_until: last_true,
        entries_from: course.hit_pause,
        slip_after_its_press: false,
    };
    judge_ticks_true(catalog, profile, course, &window)
}

/// The same for a resting move's commands made true by a way's laid buttons by themselves only
/// after its last press, on laid tick `first_true`, later than the course's last press, and
/// true through `last_true`, as a release after the press makes some: the move laid for came out
/// on that press, and the order of entries doesn't choose it on any of those ticks, so all of
/// them are judged, the first too.
pub fn judge_after_the_press(
    catalog: &MoveCatalog,
    profile: &MoveProfile,
    course: &Course,
    first_true: u32,
    last_true: u32,
) -> Judgement {
    // Read as if the press's own command were over on the tick before the first.
    let over_on = first_true.saturating_sub(1).max(course.last_press);
    let window = Window {
        press_at: over_on,
        command_until: Some(over_on),
        read_until: last_true,
        entries_from: course.hit_pause,
        slip_after_its_press: true,
    };
    judge_ticks_true(catalog, profile, course, &window)
}

/// What a slip's hands holding down, and letting go of it, can make of their player, as the
/// ways of a resting move read a player: from what it is in now, for as long as the hold lasts.
/// Where the hold can't tell what a way asks, the way may pass: doubt holds nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HoldReach {
    /// The state its player is in now, of the type it has now, kept while the hold lasts as a
    /// crouch is kept by down held, and the latest time it reaches there: its time now on.
    pub state_now: i32,
    pub type_now: StateType,
    pub time_now_until: i32,
    /// The latest time a state the hold enters anew reaches: from zero, the hold's ticks.
    pub entered_until: i32,
    /// Its player's power, which a hold neither gains nor spends.
    pub power: i32,
}

/// The common states down held and let go of from the ground sends a player through, by the
/// numbers the engine sends it to: standing, getting down, crouching, getting up.
const HELD_DOWN_STATES: [i32; 4] = [
    STANDING_STATE,
    STAND_TO_CROUCH_STATE,
    CROUCHING_STATE,
    CROUCH_TO_STAND_STATE,
];

/// The verdict on `profile`, a resting move whose commands a slip's hold makes true while it
/// lasts, its player held where `reach` says: possible where one of its ways may pass there.
pub fn judge_hold(catalog: &MoveCatalog, profile: &MoveProfile, reach: &HoldReach) -> Judgement {
    let passes = catalog
        .ways_of(profile)
        .iter()
        .any(|way| hold_admits(catalog, way, reach));
    if !passes {
        return Judgement::RULED_OUT;
    }
    Judgement {
        verdict: Verdict::Possible,
        ..Judgement::RULED_OUT
    }
}

/// Whether `way` may pass on some tick of a hold `reach` tells of. Each thing a way asks:
///
/// - Power: exactly what the player has, which the hold doesn't change; unread, it may pass.
/// - The state and its type: the state the player is in now, of its type now, which the hold
///   may keep; or one of the common states down held and let go of enters anew, of either type
///   on the ground, since its character's own files give it its type.
/// - The state time: a range, from the time now in the state kept, from zero in one entered
///   anew. A way asks for a least time only, so it passes if the latest time reached meets it.
/// - Control: either. Free once the change is over, without it while the hands wait for it,
///   and a character's own common states may take it away: not read.
/// - The contact of the move under way: either: not read.
/// - What a way's triggers ask that isn't kept with it (the opponent's distance and state, the
///   player's variables, life, position or facing, anything unread): it may pass.
fn hold_admits(catalog: &MoveCatalog, way: &MoveWay, reach: &HoldReach) -> bool {
    if !way.power_unread && reach.power < way.least_power {
        return false;
    }
    let kept = catalog.way_allows_state(way, reach.state_now)
        && way.state_types.contains(reach.type_now)
        && way.least_time <= reach.time_now_until;
    let on_the_ground = way.state_types.contains(StateType::Standing) || way.state_types.contains(StateType::Crouching);
    let entered = on_the_ground
        && way.least_time <= reach.entered_until
        && HELD_DOWN_STATES
            .iter()
            .any(|state| catalog.way_allows_state(way, *state));
    kept || entered
}

/// The verdict on `profile`, a resting move whose commands are true over `window`, its ways
/// judged going through `course`.
fn judge_ticks_true(catalog: &MoveCatalog, profile: &MoveProfile, course: &Course, window: &Window) -> Judgement {
    let mut judged = Judgement::RULED_OUT;
    for way in catalog.ways_of(profile) {
        if way.least_power > course.power {
            continue;
        }
        judged.keep_worse(judge_way(catalog, way, course, window, Ranges::Move));
    }
    judged
}

/// The other markers `feed`'s way asks for, out and still read on laid tick `on`, or press markers
/// whose buttons are pressed with this press (`pressed`), made on the same tick and read as long.
fn others_out(feed: &PressMarkerFeed, live: &MarkersOut, on: u32, pressed: ButtonSet) -> bool {
    (0..feed.other_count as usize).all(|place| {
        let button = feed.other_buttons[place];
        let pressed_with_it = !button.is_empty() && pressed.contains_all(button);
        pressed_with_it
            || live
                .last_read_of(feed.others[place])
                .is_some_and(|last| last as i64 >= on as i64)
    })
}

/// The ticks a press's marker is read on, and those its own command is true on.
#[derive(Clone, Copy, Debug)]
struct Window {
    press_at: u32,
    command_until: Option<u32>,
    read_until: u32,
    entries_from: u32,
    /// A slip's buttons after its press: the move laid for is judged at the latest state time
    /// the window reaches, as well as at its first, since an entry asking for a later time is met
    /// on a later tick of the window; and with control or without, which its character's own
    /// state may give back or not.
    slip_after_its_press: bool,
}

impl Window {
    /// The first tick the marker matters on: after the press's own command is over.
    fn marker_from(&self) -> u32 {
        self.command_until
            .map_or(self.press_at, |until| until + 1)
            .max(self.entries_from)
    }

    /// Whether the press's own command is true on some tick of `from..until` (the end left out).
    fn command_covers(&self, from: u32, until: u32) -> bool {
        let Some(command_until) = self.command_until else {
            return false;
        };
        let first = from.max(self.press_at).max(self.entries_from);
        first < until && first <= command_until
    }
}

/// The verdict on one way of a feed.
fn judge_way(catalog: &MoveCatalog, way: &MoveWay, course: &Course, window: &Window, ranges: Ranges) -> Judgement {
    let mut judged = Judgement::RULED_OUT;
    let marker_from = window.marker_from();
    let read_until = window.read_until;
    let possible = |verdict: Verdict, unknown: Option<Unknown>, at: u32| Judgement {
        verdict,
        unknown,
        entered_at: at,
        ..Judgement::RULED_OUT
    };
    match course.base {
        Base::Free { state_type } => {
            let free = free_standpoint(state_type, course.power);
            if admits(catalog, way, &free, ranges) {
                // Free from the decision on: what its command makes then is its own to make.
                if !window.command_covers(0, NEVER) && marker_from <= read_until {
                    judged.keep_worse(possible(Verdict::Possible, None, marker_from));
                }
            }
        }
        Base::InState {
            state,
            state_type,
            time_at_zero,
            contact,
            ends,
        } => {
            let end = match ends {
                Ends::Settled(back) => back,
                Ends::Earliest(_) | Ends::Unknown => NEVER,
            };
            // In it: from its least time, with the contact it asks.
            let in_it = |contact: bool| Standpoint {
                state,
                state_type,
                time: 0,
                control: false,
                contact,
                power: course.power,
            };
            let contacts: &[(bool, bool)] = match contact {
                Some(true) => &[(true, true)],
                Some(false) => &[(false, true)],
                None => &[(false, true), (true, false)],
            };
            let mut in_state_from = None;
            for &(touched, settled) in contacts {
                let standpoint = in_it(touched);
                if !admits_ignoring_time(catalog, way, &standpoint, ranges) {
                    continue;
                }
                let least = (way.least_time - time_at_zero).max(0) as u32;
                let from = least.max(window.entries_from);
                if from < end {
                    in_state_from = Some(match in_state_from {
                        Some((known, known_settled)) if known <= from => (known, known_settled || settled),
                        _ => (from, settled),
                    });
                }
            }
            // Free once it is over: as it stood or crouched.
            let free = free_standpoint(free_type_after(state_type), course.power);
            let free_admitted = admits(catalog, way, &free, ranges);
            let in_state_covered =
                in_state_from.is_some_and(|(from, settled)| settled && window.command_covers(from, end));
            let free_covered =
                free_admitted && matches!(ends, Ends::Settled(back) if window.command_covers(back, NEVER));
            if !(in_state_covered || free_covered) {
                if let Some((from, settled)) = in_state_from {
                    let at = from.max(marker_from);
                    if at <= read_until && at < end {
                        let (verdict, unknown) = if settled {
                            (Verdict::Possible, None)
                        } else {
                            (Verdict::Uncertain, Some(Unknown::Contact))
                        };
                        judged.keep_worse(possible(verdict, unknown, at));
                    }
                }
                if free_admitted {
                    match ends {
                        Ends::Settled(back) => {
                            let at = back.max(marker_from);
                            if at <= read_until {
                                judged.keep_worse(possible(Verdict::Possible, None, at));
                            }
                        }
                        Ends::Earliest(back) => {
                            // The end is that tick or later: the marker matters if the end can come
                            // while it is read, after the press's own command.
                            let at = back.max(marker_from);
                            if at <= read_until {
                                judged.keep_worse(possible(Verdict::EarliestEnd, None, at));
                            }
                        }
                        Ends::Unknown => {
                            if marker_from <= read_until {
                                judged.keep_worse(possible(Verdict::Uncertain, Some(Unknown::End), marker_from));
                            }
                        }
                    }
                }
            }
        }
        Base::Air => {
            let landed = free_standpoint(StateType::Standing, course.power);
            if marker_from <= read_until && admits(catalog, way, &landed, ranges) {
                judged.keep_worse(possible(Verdict::Uncertain, Some(Unknown::Air), marker_from));
            }
        }
    }
    // In the move laid for, once it came out, after its last press.
    let after = (course.last_press + 1).max(marker_from).max(window.press_at);
    if after <= read_until && course.intended_state != STANDING_STATE {
        // A way asks for a least time only: the latest tick of the window is the likeliest.
        let judged_until = if window.slip_after_its_press { read_until } else { after };
        let controls: &[bool] = if window.slip_after_its_press {
            &[false, true]
        } else {
            &[false]
        };
        let laid_for = |contact: bool| {
            controls.iter().any(|control| {
                let standpoint = Standpoint {
                    state: course.intended_state,
                    state_type: course.intended_type,
                    time: (judged_until - course.last_press) as i32,
                    control: *control,
                    contact,
                    power: course.power,
                };
                admits(catalog, way, &standpoint, ranges)
            })
        };
        let follows = way.allowed_count > 0;
        if follows && laid_for(false) {
            judged.keep_worse(possible(Verdict::Possible, None, after));
        } else if follows && laid_for(true) {
            match course.intended_contact_from {
                Some(from) if from > read_until => {}
                Some(from) => judged.keep_worse(possible(Verdict::Possible, None, from.max(after))),
                None => judged.keep_worse(possible(Verdict::Uncertain, Some(Unknown::Contact), after)),
            }
        }
    }
    judged
}

/// What of its player a feed's way goes by.
#[derive(Clone, Copy, Debug)]
struct Standpoint {
    state: i32,
    state_type: StateType,
    time: i32,
    control: bool,
    contact: bool,
    power: i32,
}

fn free_standpoint(state_type: StateType, power: i32) -> Standpoint {
    let state = if state_type == StateType::Crouching {
        CROUCHING_STATE
    } else {
        STANDING_STATE
    };
    Standpoint {
        state,
        state_type,
        time: 0,
        control: true,
        contact: false,
        power,
    }
}

/// Free out of a move of `state_type`: crouching out of a crouching one, else standing.
fn free_type_after(state_type: StateType) -> StateType {
    if state_type == StateType::Crouching {
        StateType::Crouching
    } else {
        StateType::Standing
    }
}

/// Whether `way` admits a player at `from`: its power, states, state type, control, contact and
/// time. A distance isn't known, and refuses nothing.
fn admits(catalog: &MoveCatalog, way: &MoveWay, from: &Standpoint, ranges: Ranges) -> bool {
    admits_ignoring_time(catalog, way, from, ranges) && from.time >= way.least_time
}

/// Which of the catalog's tables a way's states are kept in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ranges {
    /// A feed's way: the press markers' own.
    Feed,
    /// A move's own way.
    Move,
}

fn admits_ignoring_time(catalog: &MoveCatalog, way: &MoveWay, from: &Standpoint, ranges: Ranges) -> bool {
    let allows = match ranges {
        Ranges::Feed => catalog.feed_way_allows_state(way, from.state),
        Ranges::Move => catalog.way_allows_state(way, from.state),
    };
    if from.power < way.least_power || !allows {
        return false;
    }
    if !way.state_types.contains(from.state_type) {
        return false;
    }
    let follows_a_move = way.allowed_count > 0 || way.after_contact;
    if follows_a_move {
        return (!way.after_contact || from.contact)
            && (way.control != Some(true) || from.control)
            && (way.control != Some(false) || !from.control);
    }
    from.control && way.control != Some(false)
}

/// The attack buttons, which a press marker is made for.
const ATTACK_BUTTONS: ButtonSet = ButtonSet::EMPTY
    .with(PlayerButton::A)
    .with(PlayerButton::B)
    .with(PlayerButton::C)
    .with(PlayerButton::X)
    .with(PlayerButton::Y)
    .with(PlayerButton::Z);

impl Planner<'_> {
    /// The check on a way set about now as `preparation`, at the shortlist or as a change of
    /// mode: `true` to refuse it. Those ask it through [`rest_refuses`](Self::rest_refuses),
    /// which lays the way's buttons once for this and for the commands they make.
    #[cfg(test)]
    pub(crate) fn press_marker_refuses(&self, index: u16, profile: &MoveProfile, preparation: Preparation) -> bool {
        if !self.rested.note().is_anything() {
            return false;
        }
        let laid = self.laid_for(profile, preparation);
        let course = self.course_now(profile, preparation, &laid);
        self.markers_refuse(index, &course, &laid)
    }

    /// The check on a string's follow-up `next`, the move at `index`, laid in `laid` from its
    /// laid tick `from` on, after `before` whose state it begins in on its tick `begins_at`.
    pub(crate) fn follow_up_press_marker_refuses(
        &self,
        laid: &LaidButtons,
        from: u32,
        index: u16,
        next: &MoveProfile,
        before: &MoveProfile,
        begins_at: u8,
    ) -> bool {
        if !self.rested.note().is_anything() {
            return false;
        }
        let time_at_zero = begins_at as i32 - from as i32;
        let ends = match self.mine.attack_of(before) {
            Some(attack) if attack.known.duration => {
                Ends::Earliest(((attack.duration - time_at_zero).max(0) + 1) as u32)
            }
            _ => Ends::Unknown,
        };
        let last_frame = self
            .mine
            .frames_of(next)
            .last()
            .map_or(1, |frame| frame.ticks.max(1) as u32);
        let last_press = laid.ticks().saturating_sub(last_frame);
        let course = Course {
            base: Base::InState {
                state: before.state,
                state_type: before.stance.state_type(),
                time_at_zero,
                contact: None,
                ends,
            },
            last_press,
            intended_state: next.state,
            intended_type: next.stance.state_type(),
            intended_contact_from: self.contact_from(next, last_press),
            power: self.situation.me.power,
            hit_pause: self.situation.me.markers_out.hit_pause.max(0) as u32,
            from,
        };
        self.markers_refuse(index, &course, laid)
    }

    /// Whether the presses of the way at `index`, laid in `laid` and going through `course`,
    /// leave a marker a resting move's entry can be passed on: refused where that is possible,
    /// or possible if the move under way ends as soon as it can.
    pub(super) fn markers_refuse(&self, index: u16, course: &Course, laid: &LaidButtons) -> bool {
        let resting = |fed: u16| {
            fed != index
                && AttackStart::of_catalog(Action::Move(fed), self.mine).is_some_and(|start| self.rested.holds(start))
        };
        // Nothing to read where no feed's button is pressed.
        let fed_buttons = self
            .mine
            .press_marker_feeds()
            .iter()
            .fold(ButtonSet::EMPTY, |buttons, feed| buttons.union(feed.button));
        if fed_buttons.intersection(ATTACK_BUTTONS).is_empty() {
            return false;
        }
        let markers = &self.situation.me.markers_out;
        let resting_buttons = self.rested.resting_feed_buttons();
        let judged = judge_press_markers(
            self.mine,
            course,
            laid,
            self.rested.held_now(),
            resting,
            resting_buttons,
            markers,
        );
        judged.verdict >= Verdict::EarliestEnd
    }

    /// Whether the resting move at `other`, whose commands the way at `index` makes true by its
    /// laid buttons alone on laid tick `first` and through `last`, going through `course`, is
    /// refused for it.
    pub(crate) fn tail_refuses(&self, other: u16, course: &Course, first: u32, last: u32) -> bool {
        let Some(resting) = self.mine.moves().get(other as usize) else {
            return false;
        };
        judge_tail(self.mine, resting, course, first, last).verdict >= Verdict::EarliestEnd
    }

    /// Whether the resting move at `other`, whose commands a slip's hold of `ticks` makes true,
    /// may be entered on some tick of it, its player held from where it is now
    /// ([`judge_hold`]).
    pub(crate) fn hold_refuses(&self, other: u16, ticks: u32) -> bool {
        let Some(resting) = self.mine.moves().get(other as usize) else {
            return false;
        };
        let me = &self.situation.me;
        let ticks = ticks.min(i32::MAX as u32) as i32;
        let reach = HoldReach {
            state_now: me.body.state,
            type_now: me.body.state_type,
            time_now_until: (me.body.state_time as i32).saturating_add(ticks),
            entered_until: ticks,
            power: me.power,
        };
        judge_hold(self.mine, resting, &reach).verdict >= Verdict::EarliestEnd
    }

    /// The same for the buttons of a slip, which may make a resting move's commands true by
    /// themselves only after their press, as a release of down held through the motion does:
    /// from the tick after the press on, judged on every tick they are true.
    /// On a tick before the press, the hold is what makes them true; after it, should the move
    /// taken for not come out, its player is still where the hold left it: either way it is
    /// judged as a hold too ([`hold_refuses`](Self::hold_refuses)).
    pub(crate) fn slip_tail_refuses(&self, other: u16, course: &Course, first: u32, last: u32) -> bool {
        let held_through = last.saturating_add(1);
        if first < course.last_press && self.hold_refuses(other, held_through) {
            return true;
        }
        if first <= course.last_press {
            return self.tail_refuses(other, course, first, last);
        }
        let Some(resting) = self.mine.moves().get(other as usize) else {
            return false;
        };
        judge_after_the_press(self.mine, resting, course, first, last).verdict >= Verdict::EarliestEnd
            || self.hold_refuses(other, held_through)
    }

    /// The first laid tick `profile`'s own contact can come on, its last press laid on
    /// `last_press`: `None` where its startup isn't known.
    fn contact_from(&self, profile: &MoveProfile, last_press: u32) -> Option<u32> {
        let attack = self.mine.attack_of(profile)?;
        attack.known.startup.then(|| last_press + attack.startup.max(1) as u32)
    }

    /// Where a way set about now with `preparation` goes in, as far as the catalog tells.
    pub(crate) fn course_now(&self, profile: &MoveProfile, preparation: Preparation, laid: &LaidButtons) -> Course {
        // The laid buttons end with one tick let go, after the last frame.
        let last_frame = self
            .mine
            .frames_of(profile)
            .last()
            .map_or(1, |frame| frame.ticks.max(1) as u32);
        let last_press = laid.ticks().saturating_sub(1 + last_frame);
        self.course_pressed_on(profile, preparation, last_press)
    }

    /// Where a way set about now with `preparation` into `profile` goes in, its last press laid
    /// on `last_press`.
    pub(crate) fn course_pressed_on(&self, profile: &MoveProfile, preparation: Preparation, last_press: u32) -> Course {
        let me = &self.situation.me;
        let body = &me.body;
        let in_the_air = body.state_type == StateType::Air;
        let base = match preparation {
            Preparation::Cancel => {
                let seen = body.state_time as i32;
                let (ends, over) = match self.mine.attack_in_state(body.state) {
                    Some(attack) if attack.known.duration => {
                        let back = ((attack.duration - seen).max(0) + 1) as u32;
                        // Past its active ticks with its startup known, no contact and no pause can come.
                        let over = attack.known.startup && seen >= attack.startup + attack.active;
                        (
                            if over {
                                Ends::Settled(back)
                            } else {
                                Ends::Earliest(back)
                            },
                            over,
                        )
                    }
                    _ => (Ends::Unknown, false),
                };
                let contact = if me.move_contact {
                    Some(true)
                } else if over {
                    Some(false)
                } else {
                    None
                };
                Base::InState {
                    state: body.state,
                    state_type: body.state_type,
                    time_at_zero: seen,
                    contact,
                    ends,
                }
            }
            Preparation::JumpIn | Preparation::TakeOff => Base::Air,
            _ if in_the_air || profile.stance == Stance::Air => Base::Air,
            _ => Base::Free {
                state_type: free_type_after(body.state_type),
            },
        };
        Course {
            base,
            last_press,
            intended_state: profile.state,
            intended_type: profile.stance.state_type(),
            intended_contact_from: self.contact_from(profile, last_press),
            power: me.power,
            hit_pause: me.markers_out.hit_pause.max(0) as u32,
            from: 0,
        }
    }
}
