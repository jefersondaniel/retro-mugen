//! [`TrainingMenu`]: the menu training shows in place of the paused box.
//!
//! It is followed with the keys of the person who chose training: up and down move between its
//! rows, left and right change the row's value, both wrapping around, and any other button
//! closes it, which unpauses, as the 1.1 readme says. M, or a pad's Select, minimizes it, the
//! paused box showing instead, and brings it back.
//!
//! It shows every row, whoever plays the dummy: the AI level counts only while the computer
//! does. Follows Ikemen-GO, in its order.

use mugen_input::{PlayerButton, PlayerInput};

use super::{ButtonJam, DummyControl, DummyDistance, DummySettings, DummyStance, GuardMode};
use crate::{HIGHEST_AI_LEVEL, LOWEST_AI_LEVEL};

/// The buttons that close it: any attack button, as the 1.1 readme says, and Start.
const CLOSING_BUTTONS: [PlayerButton; 7] = [
    PlayerButton::A,
    PlayerButton::B,
    PlayerButton::C,
    PlayerButton::X,
    PlayerButton::Y,
    PlayerButton::Z,
    PlayerButton::Start,
];

/// The names of the menu's AI levels, from 1 to 8.
const LEVEL_NAMES: [&str; HIGHEST_AI_LEVEL as usize] = ["1", "2", "3", "4", "5", "6", "7", "8"];

/// A row of the menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrainingMenuItem {
    DummyControl,
    GuardMode,
    /// The dummy's stance.
    DummyMode,
    Distance,
    ButtonJam,
    AiLevel,
}

/// The rows the menu shows, in its order.
const ITEMS: [TrainingMenuItem; 6] = [
    TrainingMenuItem::DummyControl,
    TrainingMenuItem::AiLevel,
    TrainingMenuItem::DummyMode,
    TrainingMenuItem::GuardMode,
    TrainingMenuItem::Distance,
    TrainingMenuItem::ButtonJam,
];

impl TrainingMenuItem {
    /// What the menu writes on its left.
    pub fn label(self) -> &'static str {
        match self {
            TrainingMenuItem::DummyControl => "Dummy control",
            TrainingMenuItem::GuardMode => "Guard mode",
            TrainingMenuItem::DummyMode => "Dummy mode",
            TrainingMenuItem::Distance => "Distance",
            TrainingMenuItem::ButtonJam => "Button jam",
            TrainingMenuItem::AiLevel => "AI Level",
        }
    }

    fn value_count(self) -> usize {
        match self {
            TrainingMenuItem::DummyControl => DummyControl::ALL.len(),
            TrainingMenuItem::GuardMode => GuardMode::ALL.len(),
            TrainingMenuItem::DummyMode => DummyStance::ALL.len(),
            TrainingMenuItem::Distance => DummyDistance::ALL.len(),
            TrainingMenuItem::ButtonJam => ButtonJam::ALL.len(),
            TrainingMenuItem::AiLevel => LEVEL_NAMES.len(),
        }
    }

    /// The index of its value in `settings`.
    fn value_index(self, settings: &DummySettings) -> usize {
        match self {
            TrainingMenuItem::DummyControl => index_of(&DummyControl::ALL, settings.control),
            TrainingMenuItem::GuardMode => index_of(&GuardMode::ALL, settings.guard),
            TrainingMenuItem::DummyMode => index_of(&DummyStance::ALL, settings.stance),
            TrainingMenuItem::Distance => index_of(&DummyDistance::ALL, settings.distance),
            TrainingMenuItem::ButtonJam => index_of(&ButtonJam::ALL, settings.jam),
            TrainingMenuItem::AiLevel => (settings.ai_level - LOWEST_AI_LEVEL) as usize,
        }
    }

    /// What the menu writes on its right for `settings`.
    pub fn value_name(self, settings: &DummySettings) -> &'static str {
        let index = self.value_index(settings);
        match self {
            TrainingMenuItem::DummyControl => DummyControl::ALL[index].name(),
            TrainingMenuItem::GuardMode => GuardMode::ALL[index].name(),
            TrainingMenuItem::DummyMode => DummyStance::ALL[index].name(),
            TrainingMenuItem::Distance => DummyDistance::ALL[index].name(),
            TrainingMenuItem::ButtonJam => ButtonJam::ALL[index].name(),
            TrainingMenuItem::AiLevel => LEVEL_NAMES[index],
        }
    }

    /// The value at `index` written into `settings`.
    fn set_value(self, index: usize, settings: &mut DummySettings) {
        match self {
            TrainingMenuItem::DummyControl => settings.control = DummyControl::ALL[index],
            TrainingMenuItem::GuardMode => settings.guard = GuardMode::ALL[index],
            TrainingMenuItem::DummyMode => settings.stance = DummyStance::ALL[index],
            TrainingMenuItem::Distance => settings.distance = DummyDistance::ALL[index],
            TrainingMenuItem::ButtonJam => settings.jam = ButtonJam::ALL[index],
            TrainingMenuItem::AiLevel => settings.ai_level = LOWEST_AI_LEVEL + index as i32,
        }
    }
}

/// -1 when `input` presses `back` alone, 1 when it presses `on` alone, else 0.
fn step_of(input: &PlayerInput, back: PlayerButton, on: PlayerButton) -> isize {
    input.was_pressed(on) as isize - input.was_pressed(back) as isize
}

/// Where `value` is among `all`, its values in the menu's order.
fn index_of<Value: PartialEq>(all: &[Value], value: Value) -> usize {
    all.iter().position(|each| *each == value).unwrap_or_default()
}

/// What a tick's input did to the menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrainingMenuMove {
    Stayed,
    /// The cursor went to another row.
    Moved,
    /// A value changed.
    Changed,
    /// It was minimized or brought back.
    Toggled,
    /// A button closed it: the fight goes on.
    Closed,
}

/// Where the menu is: its row, and whether it shows. What it sets is the dummy's
/// [`DummySettings`]. Each fight
/// starts it showing, on its first row. Each pause after that opens it on its first row again,
/// as Ikemen-GO's menu does ([`reopen`](Self::reopen)).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TrainingMenu {
    pub shown: bool,
    /// The row the cursor is on.
    pub cursor: usize,
}

impl Default for TrainingMenu {
    fn default() -> Self {
        Self { shown: true, cursor: 0 }
    }
}

impl TrainingMenu {
    /// The rows it shows.
    pub fn items(&self) -> &'static [TrainingMenuItem] {
        &ITEMS
    }

    /// Opens it on a new pause of the fight: on its first row again, as Ikemen-GO's menu opens.
    /// What it set stays, and so does whether it is minimized: it stays so until M is pressed
    /// again, as the 1.1 readme says. Ikemen-GO's menu can't be minimized.
    pub fn reopen(&mut self) {
        self.cursor = 0;
    }

    /// Follows `input`, the chooser's, while the fight is paused: `settings` is the dummy's, and
    /// comes back changed when a value did. `minimizes` is whether M was pressed. One tick's
    /// presses act in this order:
    ///
    /// 1. M minimizes it or brings it back, and the tick does nothing else.
    /// 2. Minimized, it does nothing else: the paused box shows, and the fight's own pause rules
    ///    follow the keys.
    /// 3. Up or down moves the cursor, then a closing button closes it, and the tick does nothing
    ///    else; otherwise left or right changes the value of the row the cursor is then on.
    ///    Follows Ikemen-GO's menus, which move the cursor, then cancel, then change the value.
    ///
    /// Up and down together move nothing, and left and right together change nothing. What it did
    /// is the last step that did something.
    pub fn follow_input(
        &mut self,
        input: &PlayerInput,
        minimizes: bool,
        settings: &mut DummySettings,
    ) -> TrainingMenuMove {
        if minimizes {
            self.shown = !self.shown;
            return TrainingMenuMove::Toggled;
        }
        if !self.shown {
            return TrainingMenuMove::Stayed;
        }
        let mut done = TrainingMenuMove::Stayed;
        let rows = step_of(input, PlayerButton::Up, PlayerButton::Down);
        if rows != 0 {
            self.move_cursor(rows);
            done = TrainingMenuMove::Moved;
        }
        if Self::closes(input) {
            return TrainingMenuMove::Closed;
        }
        let values = step_of(input, PlayerButton::Left, PlayerButton::Right);
        if values != 0 {
            self.change_value(values, settings);
            done = TrainingMenuMove::Changed;
        }
        done
    }

    /// The value of the cursor's row `step` on, -1 or 1, wrapping around.
    fn change_value(&mut self, step: isize, settings: &mut DummySettings) {
        let item = self.items()[self.cursor];
        let count = item.value_count() as isize;
        let index = (item.value_index(settings) as isize + step).rem_euclid(count);
        item.set_value(index as usize, settings);
    }

    /// The cursor `step` rows on, -1 up or 1 down, wrapping around.
    fn move_cursor(&mut self, step: isize) {
        let rows = self.items().len() as isize;
        self.cursor = (self.cursor as isize + step).rem_euclid(rows) as usize;
    }

    /// Whether `input` presses one of the buttons that close it.
    fn closes(input: &PlayerInput) -> bool {
        CLOSING_BUTTONS.iter().any(|button| input.was_pressed(*button))
    }
}

#[cfg(test)]
mod tests {
    use mugen_input::ButtonSet;

    use super::*;

    fn press(button: PlayerButton) -> PlayerInput {
        PlayerInput::default().next(ButtonSet::EMPTY.with(button))
    }

    fn names(menu: &TrainingMenu, settings: &DummySettings) -> Vec<(&'static str, &'static str)> {
        menu.items()
            .iter()
            .map(|item| (item.label(), item.value_name(settings)))
            .collect()
    }

    /// Where the cursor is when it is on `item`.
    fn row_of(menu: &TrainingMenu, item: TrainingMenuItem) -> usize {
        menu.items().iter().position(|each| *each == item).unwrap()
    }

    #[test]
    fn the_dummy_starts_on_its_script_and_the_menu_on_every_row() {
        let menu = TrainingMenu::default();
        let at_start = DummySettings::at_start(4);
        assert_eq!(at_start.control, DummyControl::Cooperative);
        assert_eq!(at_start.computer_level(), crate::PERSON_AI_LEVEL);
        assert_eq!(
            names(&menu, &at_start),
            [
                ("Dummy control", "Cooperative"),
                ("AI Level", "4"),
                ("Dummy mode", "Stand"),
                ("Guard mode", "None"),
                ("Distance", "Any"),
                ("Button jam", "None"),
            ]
        );
    }

    #[test]
    fn up_and_down_move_and_left_and_right_change_both_wrapping() {
        let mut menu = TrainingMenu::default();
        let mut settings = DummySettings::at_start(4);
        let last = menu.items().len() - 1;
        assert_eq!(
            menu.follow_input(&press(PlayerButton::Up), false, &mut settings),
            TrainingMenuMove::Moved
        );
        assert_eq!(menu.cursor, last, "up from the first row goes to the last");
        assert_eq!(menu.items()[last], TrainingMenuItem::ButtonJam);
        menu.follow_input(&press(PlayerButton::Down), false, &mut settings);
        assert_eq!(menu.cursor, 0, "and down from the last to the first");

        assert_eq!(
            menu.follow_input(&press(PlayerButton::Left), false, &mut settings),
            TrainingMenuMove::Changed
        );
        assert_eq!(
            settings.control,
            DummyControl::Manual,
            "left from the first value goes to the last"
        );
        menu.follow_input(&press(PlayerButton::Right), false, &mut settings);
        assert_eq!(settings.control, DummyControl::Cooperative);

        menu.cursor = row_of(&menu, TrainingMenuItem::ButtonJam);
        menu.follow_input(&press(PlayerButton::Left), false, &mut settings);
        assert_eq!(settings.jam, ButtonJam::Button(PlayerButton::Start));
        menu.follow_input(&press(PlayerButton::Right), false, &mut settings);
        assert_eq!(settings.jam, ButtonJam::None);

        menu.cursor = row_of(&menu, TrainingMenuItem::AiLevel);
        menu.follow_input(&press(PlayerButton::Left), false, &mut settings);
        menu.follow_input(&press(PlayerButton::Left), false, &mut settings);
        menu.follow_input(&press(PlayerButton::Left), false, &mut settings);
        assert_eq!(settings.ai_level, LOWEST_AI_LEVEL);
        menu.follow_input(&press(PlayerButton::Left), false, &mut settings);
        assert_eq!(settings.ai_level, HIGHEST_AI_LEVEL);
    }

    #[test]
    fn the_first_row_picks_who_plays_the_dummy_and_every_row_stays() {
        let mut menu = TrainingMenu::default();
        let mut settings = DummySettings::at_start(4);
        let rows = menu.items();
        menu.follow_input(&press(PlayerButton::Right), false, &mut settings);
        assert_eq!(settings.control, DummyControl::Computer);
        assert_eq!(menu.items(), rows, "the same rows");
        assert_eq!(settings.computer_level(), 4);

        menu.cursor = row_of(&menu, TrainingMenuItem::AiLevel);
        menu.follow_input(&press(PlayerButton::Right), false, &mut settings);
        assert_eq!(settings.computer_level(), 5, "the AI level is the computer's");

        menu.cursor = 0;
        menu.follow_input(&press(PlayerButton::Right), false, &mut settings);
        assert_eq!(settings.control, DummyControl::Manual);
        assert_eq!(settings.computer_level(), crate::PERSON_AI_LEVEL, "a person plays it");
        assert_eq!(settings.ai_level, 5, "the level stays for the computer's next turn");
        assert_eq!(menu.items(), rows);

        menu.cursor = row_of(&menu, TrainingMenuItem::GuardMode);
        menu.follow_input(&press(PlayerButton::Right), false, &mut settings);
        assert_eq!(
            settings.guard,
            GuardMode::Auto,
            "the script's rows change whoever plays it"
        );
    }

    fn press_all(buttons: &[PlayerButton]) -> PlayerInput {
        let held = buttons.iter().fold(ButtonSet::EMPTY, |set, button| set.with(*button));
        PlayerInput::default().next(held)
    }

    #[test]
    fn m_minimizes_it_and_brings_it_back_and_minimized_it_follows_no_other_key() {
        let mut menu = TrainingMenu::default();
        let mut settings = DummySettings::at_start(4);
        assert_eq!(
            menu.follow_input(&PlayerInput::default(), true, &mut settings),
            TrainingMenuMove::Toggled
        );
        assert!(!menu.shown);
        let as_hidden = (menu, settings);
        for button in CLOSING_BUTTONS.into_iter().chain([
            PlayerButton::Up,
            PlayerButton::Down,
            PlayerButton::Left,
            PlayerButton::Right,
        ]) {
            assert_eq!(
                menu.follow_input(&press(button), false, &mut settings),
                TrainingMenuMove::Stayed,
                "{button:?}"
            );
            assert_eq!((menu, settings), as_hidden, "{button:?} changes nothing");
        }
        assert_eq!(
            menu.follow_input(&press(PlayerButton::A), true, &mut settings),
            TrainingMenuMove::Toggled,
            "M alone acts on its tick"
        );
        assert!(menu.shown);
        for button in CLOSING_BUTTONS {
            assert_eq!(
                menu.follow_input(&press(button), false, &mut settings),
                TrainingMenuMove::Closed,
                "{button:?} closes it"
            );
        }
    }

    #[test]
    fn one_tick_moves_the_cursor_then_closes_or_changes_the_new_rows_value() {
        let mut menu = TrainingMenu::default();
        let mut settings = DummySettings::at_start(4);
        // Down and right: the cursor goes to the AI level, which goes up.
        assert_eq!(
            menu.follow_input(
                &press_all(&[PlayerButton::Down, PlayerButton::Right]),
                false,
                &mut settings
            ),
            TrainingMenuMove::Changed
        );
        assert_eq!(menu.items()[menu.cursor], TrainingMenuItem::AiLevel);
        assert_eq!(settings.ai_level, 5);
        assert_eq!(settings.control, DummyControl::Cooperative, "the first row stays");
        // Left with an attack key: it closes, and the value stays.
        assert_eq!(
            menu.follow_input(&press_all(&[PlayerButton::Left, PlayerButton::A]), false, &mut settings),
            TrainingMenuMove::Closed
        );
        assert_eq!(settings.ai_level, 5);
        // Up and down together, and left and right together, do nothing.
        assert_eq!(
            menu.follow_input(
                &press_all(&[
                    PlayerButton::Up,
                    PlayerButton::Down,
                    PlayerButton::Left,
                    PlayerButton::Right
                ]),
                false,
                &mut settings
            ),
            TrainingMenuMove::Stayed
        );
        assert_eq!(menu.items()[menu.cursor], TrainingMenuItem::AiLevel);
        assert_eq!(settings.ai_level, 5);
    }

    #[test]
    fn a_new_pause_opens_it_on_its_first_row_minimized_or_not_as_it_was() {
        let mut menu = TrainingMenu::default();
        let mut settings = DummySettings::at_start(4);
        for _ in 0..2 {
            menu.follow_input(&press(PlayerButton::Down), false, &mut settings);
        }
        menu.follow_input(&press(PlayerButton::Right), false, &mut settings);
        let set = settings;
        menu.reopen();
        assert_eq!(menu.cursor, 0, "back on its first row");
        assert!(menu.shown);
        assert_eq!(settings, set, "what it set stays");
        menu.follow_input(&PlayerInput::default(), true, &mut settings);
        menu.reopen();
        assert!(!menu.shown, "minimized until M brings it back");
    }
}
