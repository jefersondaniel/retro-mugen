//! [`RoomCodeEntry`]: six digits, each changed with up and down, moved between with left and
//! right.

use mugen_input::{PlayerButton, PlayerInput};
use netplay_protocol::RoomCode;

use super::online_view::{CodeEntryView, ROOM_CODE_DIGITS};

/// A decimal digit goes from 0 to 9.
const DIGIT_VALUES: u8 = 10;
const DECIMAL_RADIX: u32 = 10;

/// The code being entered.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RoomCodeEntry {
    view: CodeEntryView,
}

impl RoomCodeEntry {
    /// Follows the directions pressed, and says whether anything changed. Up and down wrap from
    /// 9 to 0 and back; left and right stop at the ends.
    pub fn follow_input(&mut self, input: &PlayerInput) -> bool {
        let before = self.view;
        let active = self.view.active_digit;
        let digit = &mut self.view.digits[active];
        if input.was_pressed(PlayerButton::Up) {
            *digit = (*digit + 1) % DIGIT_VALUES;
        }
        if input.was_pressed(PlayerButton::Down) {
            *digit = (*digit + DIGIT_VALUES - 1) % DIGIT_VALUES;
        }
        if input.was_pressed(PlayerButton::Left) {
            self.view.active_digit = active.saturating_sub(1);
        }
        if input.was_pressed(PlayerButton::Right) {
            self.view.active_digit = (active + 1).min(ROOM_CODE_DIGITS - 1);
        }
        self.view != before
    }

    pub fn view(&self) -> CodeEntryView {
        self.view
    }

    /// The code the digits make.
    pub fn code(&self) -> RoomCode {
        let number = self
            .view
            .digits
            .iter()
            .fold(0, |number, digit| number * DECIMAL_RADIX + u32::from(*digit));
        RoomCode::from_number(number).expect("six decimal digits make a room code")
    }
}

#[cfg(test)]
mod tests {
    use mugen_input::ButtonSet;

    use super::*;

    fn press(entry: &mut RoomCodeEntry, button: PlayerButton) {
        let input = PlayerInput::default().next(ButtonSet::EMPTY.with(button));
        entry.follow_input(&input);
    }

    #[test]
    fn digits_wrap_and_the_cursor_stops_at_the_ends() {
        let mut entry = RoomCodeEntry::default();
        press(&mut entry, PlayerButton::Down);
        press(&mut entry, PlayerButton::Left);
        press(&mut entry, PlayerButton::Right);
        press(&mut entry, PlayerButton::Up);
        press(&mut entry, PlayerButton::Up);
        for _ in 0..ROOM_CODE_DIGITS {
            press(&mut entry, PlayerButton::Right);
        }
        press(&mut entry, PlayerButton::Up);
        assert_eq!(entry.code().to_string(), "920001");
    }
}
