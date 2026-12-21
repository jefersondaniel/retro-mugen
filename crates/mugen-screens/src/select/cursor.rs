//! [`CharacterCursor`]: a player's cursor on the grid.

use mugen_geometry::Vec2;
use mugen_input::{PlayerButton, PlayerInput};
use mugen_text::{FromValue, ValueList};

use crate::{SelectCell, SelectData};

/// A moving cursor covers this share of the way to its cell each tick: Ikemen-GO's default for its
/// cursor tween.
const CURSOR_EASING: f32 = 0.5;

/// A cell of the grid.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct CellPosition {
    pub row: usize,
    pub column: usize,
}

/// `row, column`.
impl FromValue for CellPosition {
    fn from_value(value: &str) -> Option<Self> {
        let list = ValueList::new(value);
        let part = |index: usize| list.integer(index).map_or(0, |part| part.max(0) as usize);
        Some(Self {
            row: part(0),
            column: part(1),
        })
    }
}

/// The directions a cursor follows, in the order that decides which counts when several are
/// pressed on one tick.
const DIRECTIONS: [PlayerButton; 4] = [
    PlayerButton::Up,
    PlayerButton::Down,
    PlayerButton::Left,
    PlayerButton::Right,
];

/// A direction along one axis of the grid.
#[derive(Clone, Copy)]
enum Step {
    Back,
    Forward,
}

/// A player's cursor: the cell it is on, and where it is drawn on its way there.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CharacterCursor {
    pub current_cell: CellPosition,
    /// In motif pixels. `None` until its first tick, when it starts on its cell.
    position: Option<Vec2>,
}

impl CharacterCursor {
    pub fn new(current_cell: CellPosition) -> Self {
        Self {
            current_cell,
            position: None,
        }
    }

    /// Where it is drawn, on its cell before its first tick.
    pub fn position_or(&self, cell_position: Vec2) -> Vec2 {
        self.position.unwrap_or(cell_position)
    }

    /// Moves the drawn position toward the cell at `target`. There is no distance at which it
    /// snaps there: the way left shrinks by the same share each tick until it is too small to
    /// see, as Ikemen-GO's cursor tween does.
    pub(crate) fn ease_to(&mut self, target: Vec2) {
        let position = self.position.unwrap_or(target);
        let eased = position + (target - position) * CURSOR_EASING;
        self.position = Some(eased);
    }

    /// Follows the directions pressed, and says whether the cell changed. One direction counts a
    /// tick, the first pressed of up, down, left and right, as in Ikemen-GO.
    pub(crate) fn follow_input(
        &mut self,
        input: &PlayerInput,
        data: &SelectData,
        wrapping: bool,
        move_over_empty: bool,
    ) -> bool {
        let Some(direction) = DIRECTIONS.into_iter().find(|&button| input.was_pressed(button)) else {
            return false;
        };
        let before = self.current_cell;
        let CellPosition { row, column } = before;
        let is_empty = |cell: CellPosition| data.cell(cell) == SelectCell::Empty;
        let along_column = |step: Step| {
            walk(row, data.rows, step, wrapping, move_over_empty, |row| {
                is_empty(CellPosition { row, column })
            })
        };
        let along_row = |step: Step| {
            walk(column, data.columns, step, wrapping, move_over_empty, |column| {
                is_empty(CellPosition { row, column })
            })
        };
        self.current_cell = match direction {
            PlayerButton::Up => CellPosition {
                row: along_column(Step::Back),
                column,
            },
            PlayerButton::Down => CellPosition {
                row: along_column(Step::Forward),
                column,
            },
            PlayerButton::Left => CellPosition {
                row,
                column: along_row(Step::Back),
            },
            _ => CellPosition {
                row,
                column: along_row(Step::Forward),
            },
        };
        self.current_cell != before
    }
}

/// Where one press takes the cursor along an axis of `count` places (a row's columns or a
/// column's rows) from `start`: the nearest place in the step's direction that it may stop on,
/// or `start` itself when there is none. With `move_over_empty` it may stop on any place, so it
/// goes to the next one; without, empty places are passed over. Without `wrapping` the search
/// ends at the axis' end; with it, the search goes on from the other end, and ends when it comes
/// back to `start`, so it never goes round more than once. The cursor's own place may be empty:
/// the search starts from it all the same. This follows Ikemen-GO's cursor on the select grid.
fn walk(
    start: usize,
    count: usize,
    step: Step,
    wrapping: bool,
    move_over_empty: bool,
    is_empty: impl Fn(usize) -> bool,
) -> usize {
    // A grid with no rows or no columns has nowhere to go.
    if count == 0 {
        return start;
    }
    // How many places the search may look at, the nearest first: every other place of the axis
    // with wrapping, those up to the axis' end without; never more than the axis' other places,
    // even from a start past its end.
    let reach = match (wrapping, step) {
        (true, _) => count - 1,
        (false, Step::Forward) => count.saturating_sub(start + 1),
        (false, Step::Back) => start.min(count - 1),
    };
    // Distances from `start`, from the next place on.
    (1..=reach)
        .map(|distance| match step {
            Step::Forward => (start + distance) % count,
            Step::Back => (start + count - distance) % count,
        })
        .find(|&place| move_over_empty || !is_empty(place))
        .unwrap_or(start)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// Written as an axis: `x` is a place with something on it, `.` an empty one.
    const EMPTY_PLACE: u8 = b'.';

    /// Where one press takes the cursor from `start` along `axis`, written with `x` and `.`.
    fn walk_along(axis: &str, start: usize, step: Step, wrapping: bool, move_over_empty: bool) -> usize {
        let places = axis.as_bytes();
        walk(start, places.len(), step, wrapping, move_over_empty, |place| {
            places[place] == EMPTY_PLACE
        })
    }

    /// Both ways from `start`: back, then forward.
    fn both_ways(axis: &str, start: usize, wrapping: bool, move_over_empty: bool) -> [usize; 2] {
        [Step::Back, Step::Forward].map(|step| walk_along(axis, start, step, wrapping, move_over_empty))
    }

    #[test]
    fn moving_over_empty_boxes_stops_on_the_next_place_empty_or_not() {
        assert_eq!(both_ways("x.x.x", 2, false, true), [1, 3]);
        assert_eq!(both_ways("xxxxx", 2, false, true), [1, 3]);
        assert_eq!(both_ways(".x.", 1, true, true), [0, 2]);
    }

    #[test]
    fn otherwise_empty_places_are_passed_over_one_or_several() {
        assert_eq!(both_ways("x.x.x", 2, false, false), [0, 4]);
        assert_eq!(both_ways("x...x...x", 4, false, false), [0, 8]);
        assert_eq!(both_ways("xx.xx", 1, false, false), [0, 3]);
    }

    #[test]
    fn without_wrapping_the_cursor_stays_at_the_axis_ends() {
        assert_eq!(walk_along("xxx", 0, Step::Back, false, false), 0, "off the first place");
        assert_eq!(
            walk_along("xxx", 2, Step::Forward, false, false),
            2,
            "off the last place"
        );
        assert_eq!(
            walk_along("xxx", 2, Step::Forward, false, true),
            2,
            "empty boxes or not"
        );
        assert_eq!(
            both_ways("..xx..", 2, false, false),
            [2, 3],
            "toward an end over only empty places"
        );
        assert_eq!(both_ways("..xx..", 3, false, false), [2, 3]);
    }

    #[test]
    fn with_wrapping_the_search_goes_on_from_the_other_end() {
        assert_eq!(both_ways("xxx", 0, true, false), [2, 1]);
        assert_eq!(both_ways("xxx", 2, true, false), [1, 0]);
        assert_eq!(
            both_ways("..xx..", 2, true, false),
            [3, 3],
            "back past the first place comes to the nearest from the last"
        );
        assert_eq!(both_ways(".x.x.", 3, true, false), [1, 1]);
        assert_eq!(both_ways(".xx.", 2, true, true), [1, 3]);
        assert_eq!(both_ways(".xx.", 3, true, true), [2, 0]);
    }

    #[test]
    fn with_wrapping_an_axis_whose_other_places_are_empty_keeps_the_cursor() {
        assert_eq!(both_ways("..x..", 2, true, false), [2, 2]);
        assert_eq!(both_ways(".....", 1, true, false), [1, 1], "on an empty place too");
    }

    #[test]
    fn from_an_empty_place_the_same_rules_apply() {
        assert_eq!(both_ways("x.x", 1, false, false), [0, 2]);
        assert_eq!(both_ways("x...x", 2, false, false), [0, 4]);
        assert_eq!(both_ways(".x..", 2, false, false), [1, 2], "no place on to the end");
        assert_eq!(both_ways(".x..", 2, true, false), [1, 1]);
        assert_eq!(both_ways("x..", 1, false, true), [0, 2]);
    }

    #[test]
    fn a_one_place_axis_and_an_empty_one_keep_the_cursor() {
        for wrapping in [false, true] {
            for move_over_empty in [false, true] {
                assert_eq!(both_ways("x", 0, wrapping, move_over_empty), [0, 0]);
                assert_eq!(both_ways(".", 0, wrapping, move_over_empty), [0, 0]);
                assert_eq!(both_ways("", 0, wrapping, move_over_empty), [0, 0]);
            }
        }
    }

    #[test]
    fn the_search_never_goes_round_an_axis_more_than_once() {
        let looks = Cell::new(0);
        let count = 7;
        for step in [Step::Back, Step::Forward] {
            looks.set(0);
            let place = walk(3, count, step, true, false, |_| {
                looks.set(looks.get() + 1);
                true
            });
            assert_eq!(place, 3);
            assert_eq!(looks.get(), count - 1, "every other place, once");
        }
    }
}
