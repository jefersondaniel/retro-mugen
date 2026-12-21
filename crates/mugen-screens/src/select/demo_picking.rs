//! How a demo's select screen shows its match being picked (`[Demo Mode] select.enabled`).

use std::cmp::Ordering;

use crate::{CellPosition, SelectCell, SelectData, SelectScreenDefinition, SelectScreenEvent, SelectScreenState};

/// How many ticks apart a demo's cursor moves: about as fast as a person tapping their way to a
/// character.
const STEP_TICKS: u32 = 10;
/// The tick of every [`STEP_TICKS`] each side's cursor moves on: half of them apart, so that the
/// two don't move in step.
const STEP_MOMENTS: [u32; 2] = [STEP_TICKS - 1, STEP_TICKS / 2 - 1];
/// The tick of the screen before which each side doesn't pick: two seconds, then three, so that a
/// watcher sees the screen however near the characters are.
const EARLIEST_PICKS: [u32; 2] = [120, 180];

impl SelectScreenState {
    /// One tick of `side` picking in a demo. The match was drawn before the screen started, as
    /// Ikemen-GO draws a demo's, so there is nothing to choose: the side's cursor walks to its
    /// character's cell, a cell at a time as a person's does, and picks it there. A character
    /// past the grid has no cell, and is picked where the cursor is. Our own rule, as Ikemen-GO
    /// shows no select screen in a demo and the documentation doesn't say how 1.1's picks.
    pub(crate) fn update_demo_cursor(
        &mut self,
        side: usize,
        definition: &SelectScreenDefinition,
        data: &SelectData,
        events: &mut Vec<SelectScreenEvent>,
    ) {
        let Some(demo) = &self.demo else {
            return;
        };
        if self.tick % STEP_TICKS != STEP_MOMENTS[side] {
            return;
        }
        let character = demo.leader(side).character;
        let cursor = &mut self.players[side].cursor;
        let look = &definition.players[side];
        let sound = match data.cell_of(character.reference) {
            Some(cell) if cell != cursor.current_cell => {
                cursor.current_cell = one_cell_closer(data, cursor.current_cell, cell);
                look.cursor_move_sound
            }
            _ if self.tick < EARLIEST_PICKS[side] => None,
            _ => {
                let palette = character.palette;
                self.add_pick(side, character.reference, palette, palette, definition);
                look.cursor_done_sound
            }
        };
        events.extend(sound.map(SelectScreenEvent::PlaySound));
    }
}

/// The next cell with a character on the way from `from` to `to`, along the row first: cells
/// without one, which show nobody, are passed over.
fn one_cell_closer(data: &SelectData, from: CellPosition, to: CellPosition) -> CellPosition {
    let closer = |place: usize, target: usize| match place.cmp(&target) {
        Ordering::Less => place + 1,
        Ordering::Equal => place,
        Ordering::Greater => place - 1,
    };
    let mut cell = from;
    while cell != to {
        if cell.column != to.column {
            cell.column = closer(cell.column, to.column);
        } else {
            cell.row = closer(cell.row, to.row);
        }
        if matches!(data.cell(cell), SelectCell::Character(_)) {
            break;
        }
    }
    cell
}
