//! [`BackgroundController`]: one `[BGCtrl]` section, which changes elements of its background on
//! the ticks its `time` says, with the defaults of the `[BGCtrlDef]` before it.

use mugen_text::{TextSection, ValueList, ValueSource};

use crate::{BackgroundElement, Sine};

/// `looptime` that never starts the time again, as the documentation writes it, and what a
/// missing `looptime` reads as. Any loop time below 0 never loops either, and a loop time of 0
/// keeps a controller from ever acting. Follows Ikemen-GO.
pub const NEVER_LOOPS: i32 = -1;
/// The first tick of a controller's time: a controller whose `start` is before it never acts.
/// Follows Ikemen-GO.
pub const FIRST_TICK: i32 = 0;
/// A `ctrlID` that is this id alone targets every element. Among other ids it names no element,
/// as any id below 0 does. Follows Ikemen-GO.
const EVERY_ELEMENT_ID: i32 = -1;
/// The lowest id a `ctrlID` can name an element by.
const LOWEST_TARGET_ID: i32 = 0;

/// What a controller does to the elements it targets.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum BackgroundControllerKind {
    /// `Null`: does nothing when it acts, though its time runs like any controller's.
    Null,
    /// Shows or hides them, and their time goes on either way.
    Visible(bool),
    /// Turns them on or off: one off isn't drawn, and its animation and sine stand still.
    Enable(bool),
    /// `VelSet` and `VelAdd`: change the velocity the element moves at, which starts as its
    /// `velocity` key.
    VelocitySet(Axes),
    VelocityAdd(Axes),
    /// `PosSet` and `PosAdd`: change how far the element's motion has taken it from its
    /// `start`, velocity included, so `PosSet` puts it that far from its `start`.
    PositionSet(Axes),
    PositionAdd(Axes),
    /// `Anim`: plays an action from its start, again on every tick it acts.
    Animation(i32),
    /// `SinX` and `SinY`: a sine in place of the axis's, started again from its offset on every
    /// tick it acts.
    SineX(Sine),
    SineY(Sine),
}

/// `x` and `y` of a controller; an axis left out is left alone.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Axes {
    pub x: Option<f32>,
    pub y: Option<f32>,
}

/// One `[BGCtrl]`.
#[derive(Clone, PartialEq, Debug)]
pub struct BackgroundController {
    pub kind: BackgroundControllerKind,
    /// The ticks of its own time it acts on, from `start` to `end`. A `start` before
    /// [`FIRST_TICK`] never acts.
    pub start: i32,
    pub end: i32,
    /// When its time starts again, or [`NEVER_LOOPS`]: only a loop time above 0 loops.
    pub loop_time: i32,
    /// Where the elements it changes are among the background's, found when it loads.
    pub targets: Vec<usize>,
}

/// What a `[BGCtrlDef]` gives the controllers after it.
#[derive(Clone, Debug)]
pub(crate) struct ControllerDefaults {
    loop_time: i32,
    /// `None` targets every element.
    ids: Option<Vec<i32>>,
}

impl Default for ControllerDefaults {
    /// Before any `[BGCtrlDef]`: no element and no loop, so a controller written there changes
    /// only the elements its own `ctrlID` names, and loops only by its own `time`. Follows
    /// Ikemen-GO, whose controllers start from an empty definition; the documentation asks for
    /// every controller to be under one.
    fn default() -> Self {
        Self {
            loop_time: NEVER_LOOPS,
            ids: Some(Vec::new()),
        }
    }
}

impl ControllerDefaults {
    pub(crate) fn from_section(section: &TextSection) -> Self {
        Self {
            loop_time: section.get_or("looptime", NEVER_LOOPS),
            ids: match read_ids(section) {
                None | Some(WrittenIds::Every) => None,
                Some(WrittenIds::Listed(ids)) => Some(ids),
            },
        }
    }
}

impl BackgroundController {
    /// Reads one controller, with `defaults` from its `[BGCtrlDef]`, aimed at `elements`. Absent
    /// for a `type` it doesn't know.
    pub(crate) fn from_section(
        section: &TextSection,
        defaults: &ControllerDefaults,
        elements: &[BackgroundElement],
    ) -> Option<Self> {
        let kind = read_kind(section)?;
        let time = section.text("time").map(ValueList::new);
        let time_value = |index: usize| time.as_ref().and_then(|time| time.integer(index));
        let start = time_value(0).unwrap_or(0);
        let end = time_value(1).unwrap_or(start);
        let loop_time = time_value(2).unwrap_or(defaults.loop_time);
        // Its own `ctrlID` wins; without one it takes its definition's.
        let ids = match read_ids(section) {
            None => defaults.ids.clone(),
            Some(WrittenIds::Every) => None,
            Some(WrittenIds::Listed(ids)) => Some(ids),
        };
        let targets = elements
            .iter()
            .enumerate()
            .filter(|(_, element)| ids.as_ref().is_none_or(|ids| ids.contains(&element.id)))
            .map(|(index, _)| index)
            .collect();
        Some(Self {
            kind,
            start,
            end,
            loop_time,
            targets,
        })
    }

    /// Whether it acts when its time is `time` and the background's is `background_tick`.
    ///
    /// A controller whose `start` is before [`FIRST_TICK`] never acts, nor does one that loops
    /// before it starts: a loop time of 0, or one no later than its `start`. Without a loop it
    /// acts from `start` to `end`. With one, it acts from `start`, once the background has got
    /// there, for `end - start` ticks more of each loop, `end` being no later than the loop
    /// time, so an `end` at the loop time also takes the first tick of every later loop. Follows
    /// Ikemen-GO.
    pub fn acts_at(&self, time: i32, background_tick: u32) -> bool {
        if self.start < FIRST_TICK || (self.loop_time >= 0 && self.start >= self.loop_time) {
            return false;
        }
        if self.loop_time <= 0 {
            return (self.start..=self.end).contains(&time);
        }
        let start = i64::from(self.start);
        let end = i64::from(self.end.min(self.loop_time));
        let since_start = (i64::from(time) - start).rem_euclid(i64::from(self.loop_time));
        let started = i64::from(background_tick) >= start;
        started && since_start <= end - start
    }

    /// Its time after `time`, which starts again at [`FIRST_TICK`] when it reaches a loop time
    /// above 0.
    pub fn next_time(&self, time: i32) -> i32 {
        let next = time.saturating_add(1);
        if self.loop_time > 0 && next >= self.loop_time {
            FIRST_TICK
        } else {
            next
        }
    }
}

/// What a written `ctrlID` names.
#[derive(Clone, PartialEq, Debug)]
enum WrittenIds {
    /// Every element: [`EVERY_ELEMENT_ID`] alone.
    Every,
    /// The elements with these ids, which may be none.
    Listed(Vec<i32>),
}

/// `ctrlID`: every id it lists, `None` when it is missing or names nothing at all. A blank item is
/// skipped and an item without a number is id 0. Ids below 0 name no element, unless
/// [`EVERY_ELEMENT_ID`] is the only one. Follows Ikemen-GO, which reads every id in the list: the
/// documentation's ten ids tell authors how many to write, not where reading stops.
fn read_ids(section: &TextSection) -> Option<WrittenIds> {
    let list = section.list("ctrlid")?;
    let written: Vec<i32> = (0..list.len())
        .filter(|index| list.item(*index).is_some())
        .map(|index| list.integer(index).unwrap_or_default())
        .collect();
    match written.as_slice() {
        [] => None,
        [EVERY_ELEMENT_ID] => Some(WrittenIds::Every),
        _ => Some(WrittenIds::Listed(
            written.into_iter().filter(|id| *id >= LOWEST_TARGET_ID).collect(),
        )),
    }
}

/// `type`, read whole, ignoring case and the spaces around it: one of the documented `Null`,
/// `Visible`, `Enable`, `VelSet`, `VelAdd`, `PosSet`, `PosAdd`, `Anim`, `SinX` and `SinY`, with
/// the keys that go with it. Absent for a missing type or any other one. Follows Ikemen-GO.
fn read_kind(section: &TextSection) -> Option<BackgroundControllerKind> {
    let axes = || Axes {
        x: section.get("x"),
        y: section.get("y"),
    };
    let value = || section.get_or("value", 0);
    let sine = || read_controller_sine(section.text("value").unwrap_or(""));
    Some(match section.text("type")?.trim().to_ascii_lowercase().as_str() {
        "null" => BackgroundControllerKind::Null,
        "visible" => BackgroundControllerKind::Visible(value() != 0),
        // The docs call it `Enabled`, which Ikemen-GO doesn't know either, and an author found
        // refused: https://mugenguild.com/forum/topics/mugen-doesnt-recocnize-type-enabled-controllers-stages-153247.msg1822946.html#msg1822946
        "enable" => BackgroundControllerKind::Enable(value() != 0),
        "velset" => BackgroundControllerKind::VelocitySet(axes()),
        "veladd" => BackgroundControllerKind::VelocityAdd(axes()),
        "posset" => BackgroundControllerKind::PositionSet(axes()),
        "posadd" => BackgroundControllerKind::PositionAdd(axes()),
        "anim" => BackgroundControllerKind::Animation(value()),
        "sinx" => BackgroundControllerKind::SineX(sine()),
        "siny" => BackgroundControllerKind::SineY(sine()),
        // Any other type, `Dummy` among them (the documentation lists it for elements only), is
        // refused the same way, as Ikemen-GO refuses it, without its own controller types. The
        // controller is then left out and the rest of the background loads: our own rule, where
        // Ikemen-GO stops loading the stage, so one stray controller doesn't lose a whole stage.
        _ => return None,
    })
}

/// A `SinX` or `SinY` `value = amplitude, period, offset`: the amplitude a decimal, the period
/// whole ticks, and the offset a tick count that starts the sine that far into its period,
/// wrapped into it. An amplitude whose whole part is 0, or a period below 1, gives no motion.
/// Missing numbers read as 0. Follows Ikemen-GO.
fn read_controller_sine(value: &str) -> Sine {
    let numbers = ValueList::new(value);
    let whole = |index: usize| numbers.integer(index).unwrap_or(0);
    let period = if whole(0) == 0 { 0 } else { whole(1).max(0) };
    let phase = if period == 0 { 0 } else { whole(2).rem_euclid(period) };
    Sine {
        amplitude: numbers.float(0).unwrap_or(0.0),
        period: period as f32,
        phase: phase as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_controller_sine_reads_a_whole_period_and_wraps_its_offset() {
        let sine = |value: &str| {
            let sine = read_controller_sine(value);
            (sine.amplitude, sine.period, sine.phase)
        };
        assert_eq!(sine("4.5, 8.7, 3"), (4.5, 8.0, 3.0));
        assert_eq!(sine("4, 8, 11"), (4.0, 8.0, 3.0), "the offset wraps into the period");
        assert_eq!(sine("4, 8, -3"), (4.0, 8.0, 5.0), "and stays positive");
        assert_eq!(sine("0.5, 8, 3"), (0.5, 0.0, 0.0), "an amplitude below 1 stops it");
        assert_eq!(sine("4, -8, 3"), (4.0, 0.0, 0.0), "so does a negative period");
        assert_eq!(sine(""), (0.0, 0.0, 0.0));
    }
}
