//! Reads the lines of one `[Begin Action N]` section into an
//! [`Animation`]. Lines are read in order: box, `Loopstart` and
//! `Interpolate` lines describe the element line that follows them.
//!
//! A box list is read up to its count, and stops at the first line that isn't a box line,
//! which is then read as what it is.

use std::iter::Peekable;
use std::slice;

use mugen_geometry::Vec2;
use mugen_sprites::{Blending, SpriteId};
use mugen_text::value::parse_integer;
use mugen_text::{starts_with_ignore_case, strip_prefix_ignore_case, FromValue, TextLine, TextSection, ValueList};

use crate::{
    ActionProblem, Animation, AnimationElement, BoxListProblem, CollisionBox, ElementDuration, Flip, Interpolation,
};

/// The fields of an element line, in file order:
/// `group, image, x, y, time [, flip [, blend [, xscale, yscale [, angle]]]]`.
const GROUP_FIELD: usize = 0;
const IMAGE_FIELD: usize = 1;
const OFFSET_X_FIELD: usize = 2;
const OFFSET_Y_FIELD: usize = 3;
const TIME_FIELD: usize = 4;
const FLIP_FIELD: usize = 5;
const BLENDING_FIELD: usize = 6;
const SCALE_X_FIELD: usize = 7;
const SCALE_Y_FIELD: usize = 8;
const ANGLE_FIELD: usize = 9;
/// A line with fewer fields (up to the time) is not an element.
const MINIMUM_ELEMENT_FIELDS: usize = TIME_FIELD + 1;

/// What every box header and box line starts with, in any case.
const BOX_LINE_START: &str = "clsn";

/// The lines of a section, with a look at the next one, so a box list can stop before a line
/// that isn't one of its boxes.
type ActionLines<'a> = Peekable<slice::Iter<'a, TextLine>>;

/// The action being read: the elements so far, and what the next element
/// gets from the lines before it.
#[derive(Default)]
pub(crate) struct ActionReader {
    number: i32,
    elements: Vec<AnimationElement>,
    loop_start: Option<usize>,
    /// The loop start in effect when the last element so far was read, which the action keeps
    /// when its last `Loopstart` has no element after it.
    loop_start_at_last_element: Option<usize>,
    /// The elements' written times so far, summed for the action's length.
    total_time: i32,
    /// Where the next element starts: the written times so far added, each below 0 counting
    /// as 0.
    next_start_time: i32,
    next_interpolation: Interpolation,
    next_attack_boxes: NextBoxes,
    next_hurt_boxes: NextBoxes,
    /// The problems of the box lists since the last element. They are told once an element
    /// follows them: what comes after an action's last element is never read.
    pending_problems: Vec<ActionProblem>,
    problems: Vec<ActionProblem>,
}

impl ActionReader {
    /// The action of a section, with the problems of its box lists added to `problems`.
    /// Absent, and telling of none, when it has no elements.
    pub(crate) fn read(number: i32, section: &TextSection, problems: &mut Vec<ActionProblem>) -> Option<Animation> {
        let mut reader = Self {
            number,
            ..Self::default()
        };
        let mut lines = section.lines().iter().peekable();
        while let Some(line) = lines.next() {
            match ActionLine::of(&line.text) {
                ActionLine::Element(text) => reader.read_element(text),
                ActionLine::LoopStart => reader.loop_start = Some(reader.elements.len()),
                ActionLine::Interpolate(property) => reader.next_interpolation.include(property),
                ActionLine::BoxHeader(header) => reader.read_boxes(line, header, &mut lines),
                ActionLine::BoxLine => reader.note(line, BoxListProblem::BoxOutsideList),
                ActionLine::Other => {}
            }
        }
        reader.finish(problems)
    }

    fn read_element(&mut self, text: &str) {
        let Some(fields) = ElementFields::of(text) else {
            return;
        };
        self.problems.append(&mut self.pending_problems);
        self.loop_start_at_last_element = self.loop_start;
        let start_time = self.next_start_time;
        let written_time = fields.written_time();
        // A time below 0 starts the next element where this one starts. Follows Ikemen-GO.
        self.next_start_time = start_time.saturating_add(written_time.max(0));
        self.total_time = Animation::summed_with(self.total_time, written_time);
        self.elements.push(AnimationElement {
            sprite: fields.sprite(),
            offset: fields.offset(),
            duration: fields.duration(),
            flip: fields.flip(),
            blending: fields.blending(),
            scale: fields.scale(),
            angle: fields.angle(),
            attack_boxes: self.next_attack_boxes.take(),
            hurt_boxes: self.next_hurt_boxes.take(),
            interpolation: std::mem::take(&mut self.next_interpolation),
            written_time,
            start_time,
        });
    }

    /// Reads the box lines after a header, up to its count. The list stops before a line that
    /// isn't a box line, which is read next as what it is. A box line whose numbers can't be
    /// read is one of the list's lines, left out. The boxes are put in order by the index each
    /// line writes (see [`placed_boxes`]).
    fn read_boxes(&mut self, header_line: &TextLine, header: BoxHeader, lines: &mut ActionLines<'_>) {
        if header.count.is_none() {
            self.note(header_line, BoxListProblem::UnreadableCount);
        }
        let mut boxes = Vec::new();
        let mut read = 0;
        while header.count.is_none_or(|count| read < count) {
            let Some(line) = lines.next_if(|line| matches!(ActionLine::of(&line.text), ActionLine::BoxLine)) else {
                break;
            };
            read += 1;
            match box_of_line(&line.text) {
                Some(collision_box) => boxes.push(WrittenBox {
                    index: written_index(&line.text),
                    collision_box,
                }),
                None => self.note(line, BoxListProblem::MalformedBox),
            }
        }
        if let Some(counted) = header.count.filter(|&counted| read < counted) {
            self.note(header_line, BoxListProblem::ShortList { counted, read });
        }
        let boxes = placed_boxes(boxes, header.count.unwrap_or(read));
        let next_boxes = match header.kind {
            Some(BoxKind::Attack) => &mut self.next_attack_boxes,
            Some(BoxKind::Hurt) => &mut self.next_hurt_boxes,
            None => return,
        };
        next_boxes.list(boxes, header.is_default);
    }

    fn note(&mut self, line: &TextLine, problem: BoxListProblem) {
        self.pending_problems.push(ActionProblem {
            action: self.number,
            line: line.location.line,
            problem,
        });
    }

    fn finish(mut self, problems: &mut Vec<ActionProblem>) -> Option<Animation> {
        if self.elements.is_empty() {
            return None;
        }
        // A short list is found at its end, after its lines: told at its header, in file order.
        self.problems.sort_by_key(|problem| problem.line);
        problems.extend(self.problems);
        // A `Loopstart` with no element after it gives way to the one in effect at the last
        // element: the first element when there was none. Follows Ikemen-GO.
        let loop_start = match self.loop_start {
            Some(index) if index >= self.elements.len() => self.loop_start_at_last_element,
            written => written,
        };
        Some(Animation::new(self.number, self.elements, loop_start, self.total_time))
    }
}

/// A line of an action, by what it says.
enum ActionLine<'a> {
    /// A sprite shown for some ticks: it starts with a number.
    Element(&'a str),
    /// `Loopstart`: the next element is where the action loops from.
    LoopStart,
    /// `Interpolate Offset`…: the property, for the next element.
    Interpolate(&'a str),
    /// `Clsn1: 2`, `Clsn2Default: 1`…, followed by that many box lines.
    BoxHeader(BoxHeader),
    /// `Clsn2[0] = x1, y1, x2, y2`, whether its numbers can be read or not.
    BoxLine,
    Other,
}

impl<'a> ActionLine<'a> {
    fn of(text: &'a str) -> Self {
        if text.starts_with(|character: char| character.is_ascii_digit() || character == '-') {
            ActionLine::Element(text)
        } else if starts_with_ignore_case(text, "loopstart") {
            ActionLine::LoopStart
        } else if let Some(property) = strip_prefix_ignore_case(text, "interpolate") {
            ActionLine::Interpolate(property.trim())
        } else if starts_with_ignore_case(text, BOX_LINE_START) {
            Self::of_box_text(text)
        } else {
            ActionLine::Other
        }
    }

    /// A header names its list before a `:` that no `[` or `=` comes before; a box line has
    /// one of them. Anything else starting with `Clsn` says nothing.
    fn of_box_text(text: &'a str) -> Self {
        let box_mark = text.find(['[', '=']);
        match text.split_once(':') {
            Some((name, count)) if box_mark.is_none_or(|mark| name.len() < mark) => {
                ActionLine::BoxHeader(BoxHeader::of(name, count))
            }
            _ if box_mark.is_some() => ActionLine::BoxLine,
            _ => ActionLine::Other,
        }
    }
}

/// The fields of an element line, read leniently: a field without a
/// number reads as 0.
struct ElementFields<'a> {
    fields: ValueList<'a>,
}

impl<'a> ElementFields<'a> {
    fn of(text: &'a str) -> Option<Self> {
        let fields = ValueList::new(text);
        (fields.len() >= MINIMUM_ELEMENT_FIELDS).then_some(Self { fields })
    }

    fn sprite(&self) -> SpriteId {
        SpriteId::new(self.integer(GROUP_FIELD), self.integer(IMAGE_FIELD))
    }

    /// Whole numbers: a written fraction is cut, so `1.7, -2.5` is `1, -2`. Follows Ikemen-GO.
    fn offset(&self) -> Vec2 {
        Vec2::new(self.integer(OFFSET_X_FIELD) as f32, self.integer(OFFSET_Y_FIELD) as f32)
    }

    fn duration(&self) -> ElementDuration {
        ElementDuration::from_ticks(self.written_time())
    }

    /// The time as written, any negative one included.
    fn written_time(&self) -> i32 {
        self.integer(TIME_FIELD)
    }

    fn flip(&self) -> Flip {
        self.text(FLIP_FIELD).and_then(Flip::from_value).unwrap_or_default()
    }

    fn blending(&self) -> Blending {
        Blending::from_animation_code(self.text(BLENDING_FIELD).unwrap_or_default())
    }

    fn scale(&self) -> Vec2 {
        Vec2::new(
            self.optional_number(SCALE_X_FIELD, 1.0),
            self.optional_number(SCALE_Y_FIELD, 1.0),
        )
    }

    /// Degrees.
    fn angle(&self) -> f32 {
        self.optional_number(ANGLE_FIELD, 0.0)
    }

    fn integer(&self, field: usize) -> i32 {
        self.fields.integer(field).unwrap_or(0)
    }

    fn text(&self, field: usize) -> Option<&'a str> {
        self.fields.text(field)
    }

    /// A field the line may leave out. Left out, left blank or without a number, it keeps
    /// `default`. Follows Ikemen-GO.
    fn optional_number(&self, field: usize, default: f32) -> f32 {
        self.fields.float(field).unwrap_or(default)
    }
}

/// Which boxes a box header lists.
enum BoxKind {
    /// `Clsn1`.
    Attack,
    /// `Clsn2`.
    Hurt,
}

/// `Clsn1: 2` or `Clsn2Default: 1`: the boxes the following lines list.
struct BoxHeader {
    /// Absent for an unknown kind, whose lines are still read and left out.
    kind: Option<BoxKind>,
    /// Whether the boxes are also kept for every later element that lists
    /// none of its own.
    is_default: bool,
    /// How many lines the list has. Absent when that isn't a number of lines (`-3`), and the
    /// list then takes every box line that follows it: our own rule, so that a wrong count loses
    /// none of the boxes written.
    count: Option<usize>,
}

impl BoxHeader {
    /// The header of `name: count`.
    fn of(name: &str, count: &str) -> Self {
        let name = name.trim();
        let kind = if starts_with_ignore_case(name, "clsn1") {
            Some(BoxKind::Attack)
        } else if starts_with_ignore_case(name, "clsn2") {
            Some(BoxKind::Hurt)
        } else {
            None
        };
        Self {
            kind,
            is_default: ends_with_ignore_case(name, "default"),
            count: parse_integer(count).and_then(|count| usize::try_from(count).ok()),
        }
    }
}

/// `Clsn2[0] = x1, y1, x2, y2`: the box's corners. Its index is [`written_index`].
fn box_of_line(text: &str) -> Option<CollisionBox> {
    let (_, corners) = text.split_once('=')?;
    CollisionBox::from_value(corners)
}

/// The `n` of `Clsn2[n] = …`: digits alone between the brackets before the `=`, spaces around
/// them allowed. Absent when the line writes none, or writes something else there (`[-1]`,
/// `[a]`, `[]`).
fn written_index(text: &str) -> Option<usize> {
    let (name, _) = text.split_once('=')?;
    let (_, after_bracket) = name.split_once('[')?;
    let (inside, _) = after_bracket.split_once(']')?;
    let digits = inside.trim();
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// A box of a list, with the index its line writes.
struct WrittenBox {
    index: Option<usize>,
    collision_box: CollisionBox,
}

/// A box of a list, with the place it was given.
struct PlacedBox {
    place: usize,
    collision_box: CollisionBox,
}

/// The boxes of a list in the order of their places. The list has a place for each box its
/// header counts (each box line read when its count isn't a number). A box goes to the place its
/// index names; one whose index is missing, past the last place or already taken goes to the
/// first free place. Follows Ikemen-GO. Our own rule: places left free take no room, so a list
/// shorter than its count holds only its boxes, where Ikemen-GO leaves boxes of no size at the axis.
///
/// Only the boxes read take room, never each place counted: a count is just what the file says
/// (`Clsn2: 2000000000`), while each box is a line that was there.
fn placed_boxes(boxes: Vec<WrittenBox>, place_count: usize) -> Vec<CollisionBox> {
    let mut placed: Vec<PlacedBox> = Vec::with_capacity(boxes.len());
    for written in boxes {
        let place = match written.index {
            Some(index) if index < place_count && is_free(&placed, index) => index,
            _ => first_free_place(&placed),
        };
        placed.push(PlacedBox {
            place,
            collision_box: written.collision_box,
        });
    }
    placed.sort_unstable_by_key(|placed_box| placed_box.place);
    placed.into_iter().map(|placed_box| placed_box.collision_box).collect()
}

fn is_free(placed: &[PlacedBox], place: usize) -> bool {
    placed.iter().all(|placed_box| placed_box.place != place)
}

/// The lowest place no box has taken. The boxes placed so far take as many places, so one of
/// the places up to their number is free, and it is inside the count: no more boxes are read than
/// counted.
fn first_free_place(placed: &[PlacedBox]) -> usize {
    (0..=placed.len())
        .find(|&place| is_free(placed, place))
        .unwrap_or(placed.len())
}

fn ends_with_ignore_case(text: &str, suffix: &str) -> bool {
    text.len()
        .checked_sub(suffix.len())
        .and_then(|start| text.get(start..))
        .is_some_and(|end| end.eq_ignore_ascii_case(suffix))
}

/// The boxes of one kind that the next element gets: the ones listed just
/// before it, else the action's default ones. A list is the boxes it holds, even fewer than it
/// counts: a `Default` list left with none leaves the action no default boxes, as
/// `Clsn2Default: 0` does.
#[derive(Default)]
struct NextBoxes {
    listed: Option<Vec<CollisionBox>>,
    default: Vec<CollisionBox>,
}

impl NextBoxes {
    fn list(&mut self, boxes: Vec<CollisionBox>, is_default: bool) {
        if is_default {
            self.default = boxes.clone();
        }
        self.listed = Some(boxes);
    }

    fn take(&mut self) -> Vec<CollisionBox> {
        self.listed.take().unwrap_or_else(|| self.default.clone())
    }
}
