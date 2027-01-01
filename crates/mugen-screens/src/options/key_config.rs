//! [`KeyConfigState`]: the key and joystick configuration screens, which the input page opens
//! over the options screen to bind both players' keys or pads.
//!
//! The bindings are the settings' own, changed as the player binds them; they are saved with
//! Main → Save. How the screen is worked follows Ikemen-GO: Config all asks for every button of a
//! column in turn, and a button's own row asks for that one alone. The configured device's next
//! input binds the button asked for and leaves any other button of the column bound to it unused,
//! Space leaves the button unused, and Esc ends the asking. The cursor then is where it was when the
//! asking started. Esc puts the column back as it was when the asking began, which is our own rule:
//! Ikemen-GO puts it back as it was when the screen opened. A pad's East ends the asking for a key
//! as Esc does, so that a person without a keyboard isn't left waiting; the asking for a pad's
//! button takes it as one to bind. This is our own rule too.

use mugen_config::{PlayerControls, DEFAULT_KEYS, DEFAULT_PAD_LAYOUT};
use mugen_input::{ButtonBindings, FunctionKey, InputSource, KeyCode, PlayerButton, TickInput};
use mugen_sprites::Color;

use crate::choose_buttons::choosing_player;
use crate::options::menu_sound::MenuSound;
use crate::options::rows::{GROUP_GAP_SLOTS, SLOTS_PER_ROW};
use crate::options::state::wrapped;

/// The slots of the box's rows, from the top: the players' names, Config all, the buttons,
/// Default and, apart from them, Exit. Our own layout.
const CONFIG_ALL_SLOT: i32 = SLOTS_PER_ROW;
const FIRST_BUTTON_SLOT: i32 = CONFIG_ALL_SLOT + SLOTS_PER_ROW;
const DEFAULT_SLOT: i32 = FIRST_BUTTON_SLOT + PlayerButton::COUNT as i32 * SLOTS_PER_ROW;
const EXIT_SLOT: i32 = DEFAULT_SLOT + SLOTS_PER_ROW + GROUP_GAP_SLOTS;

/// How many slots tall the box is.
pub const KEY_CONFIG_ROW_SLOTS: i32 = EXIT_SLOT + SLOTS_PER_ROW;

/// The slot [`CAPTURE_PROMPT`] is written on: Exit's, which hides while the screen asks.
pub const CAPTURE_HELP_SLOT: i32 = EXIT_SLOT;

/// What the screen says while it asks for an input, the same for every button and every tick.
/// Follows Ikemen-GO's `menu.valuename.presskey`; a pad's button binds as a key does.
pub const CAPTURE_PROMPT: &str = "Press a key";

/// What an unbound button says.
pub const NOT_USED: &str = "Not used";

/// The cursor's bar glow while the screen asks: its brightest, so the bar stops pulsing. Our own
/// rule.
pub const CAPTURING_CURSOR_GLOW: u8 = u8::MAX;

/// The function keys that start player 1's and player 2's Config all. Follows Ikemen-GO.
const CONFIG_ALL_KEYS: [FunctionKey; 2] = [FunctionKey::F1, FunctionKey::F2];
/// The hints of those keys, as Ikemen-GO writes a key in place of a value.
const CONFIG_ALL_HINTS: [&str; 2] = ["(F1)", "(F2)"];
const EXIT_HINT: &str = "(Esc)";
/// The key that leaves a button unused while the screen asks for it. Follows Ikemen-GO.
const UNBIND_KEY: InputSource = InputSource::Key(KeyCode::Space);
/// How many players' columns there are.
pub const KEY_CONFIG_COLUMNS: usize = 2;
/// The column Exit is in: the first.
const EXIT_COLUMN: usize = 0;

/// Which bindings the screen changes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum KeyConfigDevice {
    /// The keyboard's keys.
    Keyboard,
    /// The pads' buttons and stick directions.
    Joystick,
}

impl KeyConfigDevice {
    /// The title written over the screen, in capitals so a title font with only those can
    /// write it.
    pub fn title(self) -> &'static str {
        match self {
            KeyConfigDevice::Keyboard => "KEY CONFIG",
            KeyConfigDevice::Joystick => "JOYSTICK CONFIG",
        }
    }

    /// What drives `button` for these controls, from this device.
    pub fn binding(self, controls: &PlayerControls, button: PlayerButton) -> Option<InputSource> {
        match self {
            KeyConfigDevice::Keyboard => controls.keys.input(button).map(InputSource::Key),
            KeyConfigDevice::Joystick => controls.pad.input(button).map(InputSource::Pad),
        }
    }

    /// Binds `button` to `source`, and leaves any other button of these controls bound to it
    /// unused. Says whether it did: not for a source from the other device.
    fn bind(self, controls: &mut PlayerControls, button: PlayerButton, source: InputSource) -> bool {
        match (self, source) {
            (KeyConfigDevice::Keyboard, InputSource::Key(key)) => bind_alone(&mut controls.keys, button, key),
            (KeyConfigDevice::Joystick, InputSource::Pad(input)) => bind_alone(&mut controls.pad, button, input),
            (KeyConfigDevice::Keyboard, InputSource::Pad(_)) | (KeyConfigDevice::Joystick, InputSource::Key(_)) => {
                return false
            }
        }
        true
    }

    /// Leaves `button` unused.
    fn unbind(self, controls: &mut PlayerControls, button: PlayerButton) {
        match self {
            KeyConfigDevice::Keyboard => controls.keys.bind(button, None),
            KeyConfigDevice::Joystick => controls.pad.bind(button, None),
        }
    }

    /// "Default": player `player`'s stock keys, or the default pad layout, which both players
    /// share.
    fn reset(self, player: usize, controls: &mut PlayerControls) {
        match self {
            KeyConfigDevice::Keyboard => controls.keys = DEFAULT_KEYS[player],
            KeyConfigDevice::Joystick => controls.pad = DEFAULT_PAD_LAYOUT,
        }
    }
}

/// Binds `button` to `input`, which no other button keeps.
fn bind_alone<Input: Copy + PartialEq>(bindings: &mut ButtonBindings<Input>, button: PlayerButton, input: Input) {
    for other in PlayerButton::ALL {
        if bindings.input(other) == Some(input) {
            bindings.bind(other, None);
        }
    }
    bindings.bind(button, Some(input));
}

/// A place the cursor stops at. Each player's column has Config all, their buttons and Default;
/// Exit is in the first column alone.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum KeyConfigItem {
    /// Asks for every button of the player's column, from the top.
    ConfigAll { player: usize },
    /// What a button is bound to. Choosing it asks for that button alone.
    Button { player: usize, button: PlayerButton },
    /// The player's bindings as they ship.
    Default { player: usize },
    /// Back to the input page.
    Exit,
}

impl KeyConfigItem {
    /// The items of player `player`'s column, from the top.
    pub fn column(player: usize) -> impl Iterator<Item = KeyConfigItem> {
        let buttons = PlayerButton::ALL.into_iter();
        std::iter::once(KeyConfigItem::ConfigAll { player })
            .chain(buttons.map(move |button| KeyConfigItem::Button { player, button }))
            .chain(std::iter::once(KeyConfigItem::Default { player }))
            .chain((player == EXIT_COLUMN).then_some(KeyConfigItem::Exit))
    }

    /// The column it is in.
    pub fn player(self) -> usize {
        match self {
            KeyConfigItem::ConfigAll { player }
            | KeyConfigItem::Button { player, .. }
            | KeyConfigItem::Default { player } => player,
            KeyConfigItem::Exit => EXIT_COLUMN,
        }
    }

    /// How many slots down it is drawn: the buttons one after the other between Config all and
    /// Default, in [`PlayerButton::ALL`]'s order, and Exit apart from them.
    pub fn slot(self) -> i32 {
        match self {
            KeyConfigItem::ConfigAll { .. } => CONFIG_ALL_SLOT,
            KeyConfigItem::Button { button, .. } => FIRST_BUTTON_SLOT + button.index() as i32 * SLOTS_PER_ROW,
            KeyConfigItem::Default { .. } => DEFAULT_SLOT,
            KeyConfigItem::Exit => EXIT_SLOT,
        }
    }

    /// What it says on its left. "Config all" and "Default" are Ikemen-GO's.
    pub fn label(self) -> &'static str {
        match self {
            KeyConfigItem::ConfigAll { .. } => "Config all",
            KeyConfigItem::Button { button, .. } => button_label(button),
            KeyConfigItem::Default { .. } => "Default",
            KeyConfigItem::Exit => "Exit",
        }
    }

    /// The key that does what choosing it does, if it has one: F1 and F2 start each player's
    /// Config all, and Esc leaves. The rest are reached by their row alone. Follows Ikemen-GO,
    /// whose defaults are a row with no key of its own, and which writes a key's hint only on a
    /// row that has one.
    pub fn hint(self) -> Option<&'static str> {
        match self {
            KeyConfigItem::ConfigAll { player } => CONFIG_ALL_HINTS.get(player).copied(),
            KeyConfigItem::Button { .. } | KeyConfigItem::Default { .. } => None,
            KeyConfigItem::Exit => Some(EXIT_HINT),
        }
    }

    /// The next item of its column, up or down, wrapping.
    fn next(self, up: bool) -> Self {
        let column = || Self::column(self.player());
        let index = column().position(|item| item == self).unwrap_or(0);
        column().nth(wrapped(index, column().count(), up)).unwrap_or(self)
    }

    /// The same row of the column to the right, or to the left, when there is one.
    fn beside(self, right: bool) -> Option<Self> {
        let player = if right {
            self.player() + 1
        } else {
            self.player().checked_sub(1)?
        };
        (player < KEY_CONFIG_COLUMNS).then_some(())?;
        Self::column(player).find(|item| item.slot() == self.slot())
    }
}

fn button_label(button: PlayerButton) -> &'static str {
    match button {
        PlayerButton::Up => "Up",
        PlayerButton::Down => "Down",
        PlayerButton::Left => "Left",
        PlayerButton::Right => "Right",
        PlayerButton::A => "A",
        PlayerButton::B => "B",
        PlayerButton::C => "C",
        PlayerButton::X => "X",
        PlayerButton::Y => "Y",
        PlayerButton::Z => "Z",
        PlayerButton::Start => "Start",
    }
}

/// What a binding says: the key's or pad input's short label (`Up`, `L`, `R2`), or "Not used".
/// Long W3C names such as `ArrowRight` would run into the button's own label in the column.
pub fn binding_text(binding: Option<InputSource>) -> &'static str {
    binding.map_or(NOT_USED, InputSource::label)
}

/// What a tick of the screen leads to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum KeyConfigOutcome {
    /// The screen stays, and plays the sound of what it did, if anything.
    Stays(Option<MenuSound>),
    /// Exit or Esc: back to the input page.
    Leaves,
}

/// What the screen waits for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Waiting {
    /// A choice, with the cursor on this item.
    Choice(KeyConfigItem),
    /// An input to bind to a button.
    Input(AskedInput),
}

/// The button the screen asks an input for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct AskedInput {
    /// Whose button it is.
    player: usize,
    button: PlayerButton,
    /// While Config all asks: the player's controls as they were when it started, which going
    /// back puts back. `None` for a button asked for alone.
    before_config_all: Option<PlayerControls>,
}

/// The running key or joystick configuration screen. The bindings it shows and changes are the
/// settings' controls, which each call is given.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeyConfigState {
    pub device: KeyConfigDevice,
    waiting: Waiting,
}

impl KeyConfigState {
    /// The screen as it opens, on player 1's Config all.
    pub fn new(device: KeyConfigDevice) -> Self {
        Self {
            device,
            waiting: Waiting::Choice(KeyConfigItem::ConfigAll { player: 0 }),
        }
    }

    /// The item the cursor is on: while the screen asks for an input, the one that asks.
    pub fn cursor(&self) -> KeyConfigItem {
        match self.waiting {
            Waiting::Choice(item) => item,
            Waiting::Input(AskedInput {
                player,
                before_config_all: Some(_),
                ..
            }) => KeyConfigItem::ConfigAll { player },
            Waiting::Input(AskedInput { player, button, .. }) => KeyConfigItem::Button { player, button },
        }
    }

    /// The button the screen asks an input for, while it asks.
    pub fn asked(&self) -> Option<KeyConfigItem> {
        match self.waiting {
            Waiting::Input(AskedInput { player, button, .. }) => Some(KeyConfigItem::Button { player, button }),
            Waiting::Choice(_) => None,
        }
    }

    /// The colour of the bar behind the button asked for, when the cursor glows at `glow`: a red
    /// as bright as the glow. Our own rule.
    pub fn capture_bar_color(glow: u8) -> Color {
        Color::new(glow, 0, 0)
    }

    /// Runs one tick, which changes `controls` as the players bind them.
    pub(crate) fn tick(&mut self, input: &TickInput, controls: &mut [PlayerControls; 2]) -> KeyConfigOutcome {
        match self.waiting {
            Waiting::Choice(cursor) => self.follow_cursor(input, cursor, controls),
            Waiting::Input(asked) => KeyConfigOutcome::Stays(self.follow_asked_input(input, asked, controls)),
        }
    }

    /// A tick with the cursor at `cursor`. Esc leaves; F1 and F2 start a player's Config all; up
    /// and down move the cursor in its column, and left and right to the other column's same row;
    /// and a choosing button does what the item says. Only one of them is followed on a tick, in
    /// that order. Sounds follow Ikemen-GO: a move plays `cursor.move.snd`, a choice
    /// `cursor.done.snd`, and leaving `cancel.snd`.
    fn follow_cursor(
        &mut self,
        input: &TickInput,
        cursor: KeyConfigItem,
        controls: &mut [PlayerControls; 2],
    ) -> KeyConfigOutcome {
        if input.exit.pressed || input.menu_back.pressed {
            return KeyConfigOutcome::Leaves;
        }
        let config_all = CONFIG_ALL_KEYS.iter().position(|&key| input.function_key(key).pressed);
        if let Some(player) = config_all {
            return self.choose(KeyConfigItem::ConfigAll { player }, controls);
        }
        let up = input.any_pressed(PlayerButton::Up);
        let moved = if up || input.any_pressed(PlayerButton::Down) {
            Some(cursor.next(up))
        } else if input.any_pressed(PlayerButton::Left) {
            cursor.beside(false)
        } else if input.any_pressed(PlayerButton::Right) {
            cursor.beside(true)
        } else if choosing_player(input).is_some() {
            return self.choose(cursor, controls);
        } else {
            None
        };
        if let Some(item) = moved {
            self.waiting = Waiting::Choice(item);
        }
        KeyConfigOutcome::Stays(moved.map(|_| MenuSound::Move))
    }

    /// What choosing `item` does. The tick an input is first asked for on binds nothing.
    fn choose(&mut self, item: KeyConfigItem, controls: &mut [PlayerControls; 2]) -> KeyConfigOutcome {
        match item {
            KeyConfigItem::ConfigAll { player } => {
                self.waiting = Waiting::Input(AskedInput {
                    player,
                    button: PlayerButton::ALL[0],
                    before_config_all: Some(controls[player]),
                })
            }
            KeyConfigItem::Button { player, button } => {
                self.waiting = Waiting::Input(AskedInput {
                    player,
                    button,
                    before_config_all: None,
                })
            }
            KeyConfigItem::Default { player } => self.device.reset(player, &mut controls[player]),
            KeyConfigItem::Exit => return KeyConfigOutcome::Leaves,
        }
        KeyConfigOutcome::Stays(Some(MenuSound::Done))
    }

    /// A tick while the screen asks for an input. Esc, or a pad's East while a key is asked for,
    /// ends the asking and puts back what Config all changed since it began, our own rules, as the
    /// [module](self) says. Otherwise the tick's first
    /// input from the configured device binds the button asked for, and Space leaves it unused;
    /// either way Config all goes on to the next button, and ends after the last, as a button asked
    /// for alone does at once. Anything else waits.
    /// Gives the sound of what it did: `cursor.done.snd` for a binding, `cancel.snd` for a button
    /// left unused or the asking ended. The rest follows Ikemen-GO.
    fn follow_asked_input(
        &mut self,
        input: &TickInput,
        asked: AskedInput,
        controls: &mut [PlayerControls; 2],
    ) -> Option<MenuSound> {
        let controls = &mut controls[asked.player];
        let pad_goes_back = self.device == KeyConfigDevice::Keyboard && input.menu_back.pressed;
        if input.exit.pressed || pad_goes_back {
            if let Some(before) = asked.before_config_all {
                *controls = before;
            }
            self.waiting = Waiting::Choice(self.cursor());
            return Some(MenuSound::Cancel);
        }
        let source = input.first_pressed?;
        let sound = if source == UNBIND_KEY {
            self.device.unbind(controls, asked.button);
            MenuSound::Cancel
        } else if self.device.bind(controls, asked.button, source) {
            MenuSound::Done
        } else {
            return None;
        };
        let next_button = PlayerButton::ALL
            .get(asked.button.index() + 1)
            .filter(|_| asked.before_config_all.is_some());
        self.waiting = match next_button {
            Some(&button) => Waiting::Input(AskedInput { button, ..asked }),
            None => Waiting::Choice(self.cursor()),
        };
        Some(sound)
    }
}
