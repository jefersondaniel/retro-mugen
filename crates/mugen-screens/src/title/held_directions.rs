//! [`HeldDirections`]: how long the title menu's directions have been held, so that one held
//! down moves the selection again and again.

use mugen_input::{PlayerButton, TickInput};

/// The directions that move the selection to the next item…
const NEXT_BUTTONS: [PlayerButton; 2] = [PlayerButton::Down, PlayerButton::Right];
/// …and to the one before. Follows Ikemen-GO's default `menu.next.key` and
/// `menu.previous.key`.
const PREVIOUS_BUTTONS: [PlayerButton; 2] = [PlayerButton::Up, PlayerButton::Left];
/// The count of the tick a way is pressed on: it moves the selection, as the repeats do.
const PRESSED_TICK: u32 = 1;
/// A direction held this many ticks past the one it was pressed on starts repeating…
const REPEAT_DELAY: u32 = 30;
/// …once every this many ticks. Follows Ikemen-GO's default `UiRepeatDelay` and `UiRepeatRate`.
const REPEAT_RATE: u32 = 4;

/// A move of the selection.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MenuStep {
    Next,
    Previous,
}

/// How many ticks in a row each way has been held by anyone, counting the tick it was pressed
/// on as the first ([`PRESSED_TICK`]); 0 while it isn't held.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct HeldDirections {
    next: u32,
    previous: u32,
}

impl HeldDirections {
    /// Follows this tick's input, and says which way the selection moves on it, if any: a way
    /// moves it on the tick it is pressed, then, held on, every [`REPEAT_RATE`] ticks after
    /// [`REPEAT_DELAY`]. A way already held when the count starts, as the title's fade-in ends
    /// or after the information box, only repeats ([`held_ticks`]). Follows Ikemen-GO, whose menus
    /// move on a fresh press, repeat a held direction so, and move to the next item rather than
    /// the one before when both ways move.
    pub(crate) fn step(&mut self, input: &TickInput) -> Option<MenuStep> {
        self.next = held_ticks(self.next, input, &NEXT_BUTTONS);
        self.previous = held_ticks(self.previous, input, &PREVIOUS_BUTTONS);
        if moves(self.next) {
            Some(MenuStep::Next)
        } else if moves(self.previous) {
            Some(MenuStep::Previous)
        } else {
            None
        }
    }
}

/// How long one of `buttons` has been held, after this tick: [`PRESSED_TICK`] on a press, one
/// more each tick it is held on, 0 once none is.
///
/// A way found held with no count was pressed on a tick the count didn't see: before the title,
/// while it faded in, or while the information box was down. It counts as pressed on the tick
/// before, so that it doesn't move the selection now but repeats on the usual schedule.
fn held_ticks(before: u32, input: &TickInput, buttons: &[PlayerButton]) -> u32 {
    if buttons.iter().any(|&button| input.any_pressed(button)) {
        PRESSED_TICK
    } else if buttons.iter().any(|&button| input.any_held(button)) {
        before.max(PRESSED_TICK).saturating_add(1)
    } else {
        0
    }
}

/// Whether a way held for `ticks` moves the selection on this tick.
fn moves(ticks: u32) -> bool {
    let first_repeat = PRESSED_TICK + REPEAT_DELAY;
    ticks == PRESSED_TICK || (ticks >= first_repeat && (ticks - first_repeat).is_multiple_of(REPEAT_RATE))
}

#[cfg(test)]
mod tests {
    use mugen_input::ButtonSet;

    use super::*;

    /// The ticks, from 0, on which holding `held` moves the selection, over `ticks` ticks.
    fn moves_while_holding(held: &[PlayerButton], ticks: u32) -> Vec<(u32, MenuStep)> {
        let buttons = held.iter().fold(ButtonSet::EMPTY, |set, &button| set.with(button));
        let mut input = TickInput::default();
        let mut directions = HeldDirections::default();
        let mut moved = Vec::new();
        for tick in 0..ticks {
            input = input.next([ButtonSet::EMPTY, buttons], false);
            if let Some(step) = directions.step(&input) {
                moved.push((tick, step));
            }
        }
        moved
    }

    #[test]
    fn a_held_direction_repeats_after_a_delay() {
        let moved = moves_while_holding(&[PlayerButton::Down], 40);
        assert_eq!(
            moved,
            [
                (0, MenuStep::Next),
                (30, MenuStep::Next),
                (34, MenuStep::Next),
                (38, MenuStep::Next)
            ]
        );
        assert_eq!(moves_while_holding(&[PlayerButton::Left], 1), [(0, MenuStep::Previous)]);
    }

    #[test]
    fn next_wins_over_the_one_before() {
        assert_eq!(
            moves_while_holding(&[PlayerButton::Up, PlayerButton::Right], 1),
            [(0, MenuStep::Next)]
        );
    }

    #[test]
    fn a_direction_held_before_the_count_starts_only_repeats() {
        let down = [ButtonSet::EMPTY.with(PlayerButton::Down), ButtonSet::EMPTY];
        // Pressed on tick 0, which the count doesn't see.
        let mut input = TickInput::default().next(down, false);
        let mut directions = HeldDirections::default();
        let moved: Vec<u32> = (1..40)
            .filter(|_| {
                input = input.next(down, false);
                directions.step(&input).is_some()
            })
            .collect();
        assert_eq!(moved, [30, 34, 38], "as if the press had been seen");
    }

    #[test]
    fn a_press_again_moves_at_once() {
        let mut directions = HeldDirections::default();
        let down = [ButtonSet::EMPTY.with(PlayerButton::Down), ButtonSet::EMPTY];
        let pressed = TickInput::default().next(down, false);
        assert_eq!(directions.step(&pressed), Some(MenuStep::Next));
        let released = pressed.next([ButtonSet::EMPTY; 2], false);
        assert_eq!(directions.step(&released), None);
        assert_eq!(directions.step(&released.next(down, false)), Some(MenuStep::Next));
    }
}
