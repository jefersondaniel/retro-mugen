use mugen_config::{GameSettings, PlayerControls, DEFAULT_KEYS, DEFAULT_PAD_LAYOUT};
use mugen_input::{
    ButtonBindings, ButtonSet, FrameInput, FunctionKey, FunctionKeySet, InputSource, KeyCode, PadInput, PlayerButton,
    TickInput,
};
use mugen_sprites::Color;

use super::state_tests::{every_row, held, Screen, CANCEL, DONE, INPUT_CONFIG, MOVE};
use super::*;
use crate::options::key_config::KeyConfigOutcome;
use crate::options::menu_sound::MenuSound;

/// The rows of the input page, by name, as indexes.
const JOYSTICK: usize = 1;
const JOYSTICK_CONFIG: usize = 2;
const INPUT_DEFAULTS: usize = 3;
const RETURN: usize = 4;

/// The keys player 1's Config all is given, Up to Start, and what their buttons then say.
const NEW_KEYS: [KeyCode; 11] = [
    KeyCode::KeyI,
    KeyCode::KeyK,
    KeyCode::KeyJ,
    KeyCode::KeyL,
    KeyCode::KeyZ,
    KeyCode::KeyX,
    KeyCode::KeyC,
    KeyCode::KeyA,
    KeyCode::KeyS,
    KeyCode::KeyD,
    KeyCode::Enter,
];
const NEW_KEY_LABELS: [&str; 11] = ["I", "K", "J", "L", "Z", "X", "C", "A", "S", "D", "Enter"];

/// The settings with both players' stock keys, as the stock `mugen.cfg` gives them.
fn stock_settings() -> GameSettings {
    let mut settings = GameSettings::default();
    for (controls, keys) in settings.controls.iter_mut().zip(DEFAULT_KEYS) {
        controls.keys = keys;
    }
    settings
}

/// Player 2's tap of `button`.
fn held_by_second(button: PlayerButton) -> FrameInput {
    FrameInput {
        held: [ButtonSet::EMPTY, ButtonSet::EMPTY.with(button)],
        ..FrameInput::NONE
    }
}

/// A frame in which `source` is newly pressed, and nothing else is held.
fn pressing(source: InputSource) -> FrameInput {
    FrameInput {
        first_pressed: Some(source),
        ..FrameInput::NONE
    }
}

fn key(key: KeyCode) -> FrameInput {
    pressing(InputSource::Key(key))
}

/// Esc as the stock keyboard sends it: the host's back button, and the key pressed.
fn escape_key() -> FrameInput {
    FrameInput {
        exit_held: true,
        ..key(KeyCode::Escape)
    }
}

impl Screen {
    /// The screen on the input page, both cursors on its first row.
    fn on_input_page(settings: GameSettings) -> Self {
        Screen::on_input_page_of_host(settings, false)
    }

    /// The screen on the input page of a host that remaps controls itself, or one that doesn't.
    fn on_input_page_of_host(settings: GameSettings, host_remaps_controls: bool) -> Self {
        let mut screen = Screen::on_host(settings, host_remaps_controls);
        screen.go_to(INPUT_CONFIG);
        screen.press(PlayerButton::A);
        assert_eq!(screen.state.page(), OptionsPage::Input);
        screen
    }

    /// The screen in KEY CONFIG, opened from the input page with F1.
    fn in_key_config() -> Self {
        let mut screen = Screen::on_input_page(stock_settings());
        screen.function_key(FunctionKey::F1);
        screen
    }

    fn key_config(&self) -> &KeyConfigState {
        self.state.key_config().expect("the key config shows")
    }

    /// What player `player`'s buttons say.
    fn bindings(&self, player: usize) -> Vec<&'static str> {
        let device = self.key_config().device;
        PlayerButton::ALL
            .iter()
            .map(|&button| binding_text(device.binding(&self.settings.controls[player], button)))
            .collect()
    }

    /// Both players' cursors.
    fn cursors(&self) -> [usize; 2] {
        [0, 1].map(|player| self.state.cursor(player))
    }

    /// What player `player`'s Joystick row shows.
    fn joystick(&self, player: usize) -> Option<OptionValue> {
        let row = OptionRow::Setting(OptionSetting::Joystick);
        self.state.value(&self.settings, player, row)
    }

    /// Moves player `player`'s input page cursor down to `row`.
    fn go_to_input_row(&mut self, player: usize, row: usize) {
        let down = |player: usize| match player {
            0 => held(PlayerButton::Down),
            _ => held_by_second(PlayerButton::Down),
        };
        while self.state.cursor(player) != row {
            self.tap(down(player));
        }
    }
}

#[test]
fn the_input_page_has_its_rows_in_order() {
    assert_eq!(
        every_row(OptionsPage::Input),
        [
            OptionRow::KeyConfig,
            OptionRow::Setting(OptionSetting::Joystick),
            OptionRow::JoystickConfig,
            OptionRow::InputDefaults,
            OptionRow::ReturnToMain,
        ]
    );
    assert_eq!(every_row(OptionsPage::Input)[RETURN], OptionRow::ReturnToMain);
}

#[test]
fn each_player_moves_their_own_cursor_with_the_move_sound() {
    let mut screen = Screen::on_input_page(stock_settings());
    assert_eq!(
        screen.tap(held_by_second(PlayerButton::Down)),
        [OptionsScreenEvent::PlaySound(MOVE)]
    );
    assert_eq!(screen.cursors(), [0, 1]);
    screen.press(PlayerButton::Up);
    assert_eq!(screen.cursors(), [RETURN, 1], "it wraps");
}

#[test]
fn joystick_switches_each_players_own_pad() {
    let mut screen = Screen::on_input_page(stock_settings());
    screen.go_to_input_row(1, JOYSTICK);
    assert_eq!(
        screen.tap(held_by_second(PlayerButton::Left)),
        [OptionsScreenEvent::PlaySound(MOVE), OptionsScreenEvent::ControlsChanged]
    );
    assert!(screen.settings.controls[0].pad_enabled && !screen.settings.controls[1].pad_enabled);
    assert_eq!(
        [0, 1].map(|player| screen.joystick(player).unwrap().to_string()),
        ["Enabled", "Disabled"]
    );
    assert_eq!(screen.tap(held_by_second(PlayerButton::Left)), [], "already off");
    assert_eq!(
        screen.tap(held_by_second(PlayerButton::A)),
        [],
        "choosing it does nothing"
    );
    assert_eq!(
        screen.tap(held_by_second(PlayerButton::Right)),
        [OptionsScreenEvent::PlaySound(MOVE), OptionsScreenEvent::ControlsChanged]
    );
    assert!(screen.settings.controls[1].pad_enabled);
}

/// Follows Ikemen-GO: Joystick Config opens, from its row or F2, whether the pads are on or off.
#[test]
fn joystick_config_opens_whether_the_pads_are_on_or_off() {
    let mut settings = stock_settings();
    for controls in &mut settings.controls {
        controls.pad_enabled = false;
    }
    let mut screen = Screen::on_input_page(settings);
    assert!(screen.state.joystick_config_available());
    screen.go_to_input_row(1, JOYSTICK_CONFIG);
    assert_eq!(
        screen.tap(held_by_second(PlayerButton::A)),
        [OptionsScreenEvent::PlaySound(DONE)]
    );
    assert_eq!(screen.key_config().device, KeyConfigDevice::Joystick);

    let mut screen = Screen::on_input_page(stock_settings());
    assert_eq!(
        screen.function_key(FunctionKey::F2),
        [OptionsScreenEvent::PlaySound(DONE)]
    );
    assert_eq!(screen.cursors(), [JOYSTICK_CONFIG; 2], "both cursors on it");
    assert_eq!(screen.key_config().device, KeyConfigDevice::Joystick);
}

/// Our own rule: on a host that remaps controls itself, the game can't change the pads'
/// bindings, so Joystick Config doesn't open, from its row or F2, and plays nothing.
#[test]
fn joystick_config_stays_shut_on_a_host_that_remaps_controls() {
    let mut screen = Screen::on_input_page_of_host(stock_settings(), true);
    assert!(!screen.state.joystick_config_available());
    screen.go_to_input_row(0, JOYSTICK_CONFIG);
    assert_eq!(screen.press(PlayerButton::A), []);
    assert_eq!(screen.state.key_config(), None);
    assert_eq!(screen.function_key(FunctionKey::F2), []);
    assert_eq!(screen.state.key_config(), None);
    assert_eq!(
        screen.function_key(FunctionKey::F1),
        [OptionsScreenEvent::PlaySound(DONE)]
    );
    assert_eq!(
        screen.key_config().device,
        KeyConfigDevice::Keyboard,
        "the keys still open"
    );
}

#[test]
fn a_fixed_host_keeps_the_pads_on() {
    let mut settings = stock_settings();
    settings.controls[1].pad_enabled = false;
    let mut screen = Screen::on_input_page_of_host(settings, true);
    assert!(screen.state.joystick_fixed());
    screen.go_to_input_row(0, JOYSTICK);
    assert_eq!(screen.press(PlayerButton::Left), []);
    assert!(screen.settings.controls[0].pad_enabled);
    assert_eq!([0, 1].map(|player| screen.joystick(player)), [Some(FIXED_JOYSTICK); 2]);
    assert_eq!(FIXED_JOYSTICK.to_string(), "Enabled");
    screen.go_to_input_row(1, INPUT_DEFAULTS);
    assert_eq!(
        screen.tap(held_by_second(PlayerButton::A)),
        [OptionsScreenEvent::PlaySound(DONE)]
    );
    assert!(
        !screen.settings.controls[1].pad_enabled,
        "what the settings say of it is kept"
    );
}

#[test]
fn input_defaults_put_the_players_pad_back_to_its_default() {
    let mut settings = stock_settings();
    settings.controls[1].pad_enabled = false;
    let mut screen = Screen::on_input_page(settings);
    screen.go_to_input_row(1, INPUT_DEFAULTS);
    assert_eq!(
        screen.tap(held_by_second(PlayerButton::A)),
        [OptionsScreenEvent::PlaySound(DONE), OptionsScreenEvent::ControlsChanged]
    );
    let unwritten = GameSettings::UNWRITTEN.controls[1].pad_enabled;
    assert_eq!(screen.settings.controls[1].pad_enabled, unwritten);
    assert_eq!(
        screen.tap(held_by_second(PlayerButton::A)),
        [OptionsScreenEvent::PlaySound(DONE)]
    );
}

#[test]
fn esc_on_the_input_page_goes_back_and_it_opens_on_its_first_rows_again() {
    let mut screen = Screen::on_input_page(stock_settings());
    screen.go_to_input_row(1, JOYSTICK);
    assert_eq!(screen.tap(escape_key()), [OptionsScreenEvent::PlaySound(CANCEL)]);
    assert_eq!(
        (screen.state.page(), screen.state.cursor(0)),
        (OptionsPage::Main, INPUT_CONFIG)
    );
    screen.press(PlayerButton::A);
    assert_eq!(screen.cursors(), [0, 0]);
}

#[test]
fn key_config_opens_from_its_row_and_leaves_with_esc() {
    let mut screen = Screen::on_input_page(stock_settings());
    assert_eq!(screen.press(PlayerButton::A), [OptionsScreenEvent::PlaySound(DONE)]);
    let key_config = screen.key_config();
    assert_eq!(
        (key_config.device, key_config.cursor()),
        (KeyConfigDevice::Keyboard, KeyConfigItem::ConfigAll { player: 0 })
    );
    assert_eq!(key_config.device.title(), "KEY CONFIG");
    assert_eq!(screen.bindings(1)[0], "W");
    let controls = screen.settings.controls;
    assert_eq!(
        screen.tap(escape_key()),
        [
            OptionsScreenEvent::PlaySound(CANCEL),
            OptionsScreenEvent::ControlsChanged
        ]
    );
    assert_eq!(screen.settings.controls, controls);
    assert!(screen.state.key_config().is_none());
    assert_eq!(screen.state.page(), OptionsPage::Input);
}

#[test]
fn config_all_binds_a_column_in_order_and_the_host_binds_it_once_on_leaving() {
    let mut screen = Screen::in_key_config();
    assert_eq!(
        screen.function_key(FunctionKey::F1),
        [OptionsScreenEvent::PlaySound(DONE)]
    );
    for new_key in NEW_KEYS {
        assert_eq!(screen.tap(key(new_key)), [OptionsScreenEvent::PlaySound(DONE)]);
    }
    assert_eq!(screen.bindings(0), NEW_KEY_LABELS);
    let key_config = screen.key_config();
    assert_eq!(key_config.asked(), None);
    assert_eq!(key_config.cursor(), KeyConfigItem::ConfigAll { player: 0 });
    assert_eq!(
        screen.settings.controls[0].keys.input(PlayerButton::Up),
        Some(KeyCode::KeyI)
    );
    assert_eq!(screen.settings.controls[1].keys, DEFAULT_KEYS[1]);
    assert_eq!(
        screen.tap(escape_key()),
        [
            OptionsScreenEvent::PlaySound(CANCEL),
            OptionsScreenEvent::ControlsChanged
        ]
    );
}

#[test]
fn joystick_config_takes_only_pad_inputs() {
    let mut screen = Screen::on_input_page(stock_settings());
    screen.function_key(FunctionKey::F2);
    assert_eq!(screen.key_config().device, KeyConfigDevice::Joystick);
    assert_eq!(screen.key_config().device.title(), "JOYSTICK CONFIG");
    screen.function_key(FunctionKey::F1);
    assert_eq!(screen.tap(key(KeyCode::KeyI)), []);
    assert_eq!(
        screen.tap(pressing(InputSource::Pad(PadInput::North))),
        [OptionsScreenEvent::PlaySound(DONE)]
    );
    assert_eq!(screen.bindings(0)[0], InputSource::Pad(PadInput::North).label());
}

/// A key config, and both players' controls it binds.
struct Binding {
    key_config: KeyConfigState,
    controls: [PlayerControls; 2],
}

impl Binding {
    /// On `device`, over both players' stock controls.
    fn on(device: KeyConfigDevice) -> Self {
        Self::over(
            device,
            DEFAULT_KEYS.map(|keys| PlayerControls {
                keys,
                ..PlayerControls::UNWRITTEN
            }),
        )
    }

    fn over(device: KeyConfigDevice, controls: [PlayerControls; 2]) -> Self {
        Self {
            key_config: KeyConfigState::new(device),
            controls,
        }
    }

    /// One tick with `frame` held, after a tick that held nothing.
    fn run(&mut self, frame: FrameInput) -> KeyConfigOutcome {
        self.key_config
            .tick(&TickInput::default().next_frame(frame), &mut self.controls)
    }

    /// Presses `button` `times` times.
    fn press(&mut self, button: PlayerButton, times: usize) {
        for _ in 0..times {
            self.run(held(button));
        }
    }

    fn cursor(&self) -> KeyConfigItem {
        self.key_config.cursor()
    }

    fn asked(&self) -> Option<KeyConfigItem> {
        self.key_config.asked()
    }

    /// What drives player `player`'s `button` on this screen's device.
    fn bound(&self, player: usize, button: PlayerButton) -> Option<InputSource> {
        self.key_config.device.binding(&self.controls[player], button)
    }
}

const DONE_SOUND: KeyConfigOutcome = KeyConfigOutcome::Stays(Some(MenuSound::Done));
const MOVE_SOUND: KeyConfigOutcome = KeyConfigOutcome::Stays(Some(MenuSound::Move));
const CANCEL_SOUND: KeyConfigOutcome = KeyConfigOutcome::Stays(Some(MenuSound::Cancel));
const NOTHING: KeyConfigOutcome = KeyConfigOutcome::Stays(None);

fn function_key(key: FunctionKey) -> FrameInput {
    FrameInput {
        function_keys_held: FunctionKeySet::EMPTY.with(key),
        ..FrameInput::NONE
    }
}

fn button(player: usize, button: PlayerButton) -> KeyConfigItem {
    KeyConfigItem::Button { player, button }
}

#[test]
fn each_column_has_config_all_its_buttons_and_default_and_the_first_has_exit() {
    let rows = |player: usize| -> Vec<(&'static str, Option<&'static str>, i32)> {
        KeyConfigItem::column(player)
            .map(|item| {
                assert_eq!(item.player(), player);
                (item.label(), item.hint(), item.slot())
            })
            .collect()
    };
    let first = rows(0);
    // Slots are half a row.
    assert_eq!(first[0], ("Config all", Some("(F1)"), 2));
    let buttons = ["Up", "Down", "Left", "Right", "A", "B", "C", "X", "Y", "Z", "Start"];
    for (label, (row, slot)) in buttons.into_iter().zip(first[1..].iter().zip((4..).step_by(2))) {
        assert_eq!(*row, (label, None, slot));
    }
    assert_eq!(first[12..], [("Default", None, 26), ("Exit", Some("(Esc)"), 29)]);
    let second = rows(1);
    assert_eq!(second[0], ("Config all", Some("(F2)"), 2));
    assert_eq!(second[1..], first[1..13], "the rest as the first's, but Exit");
    assert_eq!(
        (KEY_CONFIG_ROW_SLOTS, CAPTURE_HELP_SLOT),
        (31, KeyConfigItem::Exit.slot())
    );
}

/// Follows Ikemen-GO, whose cursor stops at every row of the column it is in.
#[test]
fn the_cursor_visits_every_row_of_its_column_and_moves_between_the_columns() {
    for (player, up) in [(0, false), (0, true), (1, false), (1, true)] {
        let mut binding = Binding::on(KeyConfigDevice::Keyboard);
        binding.press(PlayerButton::Right, player);
        let mut column: Vec<_> = KeyConfigItem::column(player).collect();
        if up {
            column[1..].reverse();
        }
        for &item in column.iter().chain([&column[0]]) {
            assert_eq!(binding.cursor(), item, "player {player}, up {up}");
            let way = if up { PlayerButton::Up } else { PlayerButton::Down };
            assert_eq!(binding.run(held(way)), MOVE_SOUND);
        }
    }

    let mut binding = Binding::on(KeyConfigDevice::Keyboard);
    assert_eq!(binding.run(held(PlayerButton::Left)), NOTHING, "no column further left");
    binding.press(PlayerButton::Down, 5);
    assert_eq!(binding.cursor(), button(0, PlayerButton::A));
    assert_eq!(binding.run(held(PlayerButton::Right)), MOVE_SOUND);
    assert_eq!(binding.cursor(), button(1, PlayerButton::A), "the same row beside it");
    assert_eq!(binding.run(held(PlayerButton::Right)), NOTHING, "nor further right");
    assert_eq!(binding.run(held(PlayerButton::Left)), MOVE_SOUND);
    assert_eq!(binding.cursor(), button(0, PlayerButton::A));
    binding.press(PlayerButton::Up, 6);
    assert_eq!(binding.cursor(), KeyConfigItem::Exit);
    assert_eq!(
        binding.run(held(PlayerButton::Right)),
        NOTHING,
        "the second column has no Exit"
    );
    assert_eq!(binding.cursor(), KeyConfigItem::Exit);
}

#[test]
fn exit_and_esc_leave() {
    let mut binding = Binding::on(KeyConfigDevice::Keyboard);
    assert_eq!(binding.run(escape_key()), KeyConfigOutcome::Leaves);
    binding.press(PlayerButton::Up, 1);
    assert_eq!(binding.cursor(), KeyConfigItem::Exit);
    assert_eq!(binding.run(held(PlayerButton::A)), KeyConfigOutcome::Leaves);
}

/// Follows Ikemen-GO: choosing a button's own row asks for that button alone, and the cursor is on
/// it again after.
#[test]
fn a_button_is_changed_alone_from_its_row() {
    let mut binding = Binding::on(KeyConfigDevice::Keyboard);
    binding.press(PlayerButton::Right, 1);
    binding.press(PlayerButton::Down, 5);
    let a = button(1, PlayerButton::A);
    let before = binding.controls;
    assert_eq!(binding.run(held(PlayerButton::A)), DONE_SOUND);
    assert_eq!((binding.cursor(), binding.asked()), (a, Some(a)));
    assert_eq!(binding.controls, before, "the press that starts it binds nothing");
    assert_eq!(binding.run(key(KeyCode::KeyM)), DONE_SOUND);
    assert_eq!((binding.cursor(), binding.asked()), (a, None), "one key ends it");
    let mut expected = before;
    expected[1].keys.bind(PlayerButton::A, Some(KeyCode::KeyM));
    assert_eq!(binding.controls, expected, "no other button of either player changes");

    // Esc leaves the button as it was, and Space leaves it unused.
    binding.run(held(PlayerButton::A));
    assert_eq!(binding.run(escape_key()), CANCEL_SOUND);
    assert_eq!((binding.cursor(), binding.asked()), (a, None));
    assert_eq!(binding.controls, expected);
    binding.run(held(PlayerButton::A));
    assert_eq!(binding.run(key(KeyCode::Space)), CANCEL_SOUND);
    assert_eq!((binding.cursor(), binding.asked()), (a, None));
    assert_eq!(binding.bound(1, PlayerButton::A), None);
}

#[test]
fn a_button_changed_alone_takes_its_key_from_the_button_that_had_it() {
    let mut binding = Binding::on(KeyConfigDevice::Keyboard);
    binding.press(PlayerButton::Down, 1);
    binding.run(held(PlayerButton::A));
    // L is the stock X.
    binding.run(key(KeyCode::KeyL));
    assert_eq!(
        binding.bound(0, PlayerButton::Up),
        Some(InputSource::Key(KeyCode::KeyL))
    );
    assert_eq!(binding.bound(0, PlayerButton::X), None);
}

#[test]
fn a_button_of_the_last_row_changed_alone_ends_on_its_row() {
    let mut binding = Binding::on(KeyConfigDevice::Joystick);
    binding.press(PlayerButton::Down, PlayerButton::COUNT);
    let start = button(0, PlayerButton::Start);
    assert_eq!(binding.cursor(), start);
    binding.run(held(PlayerButton::A));
    binding.run(pressing(InputSource::Pad(PadInput::Start)));
    assert_eq!((binding.cursor(), binding.asked()), (start, None));
    assert_eq!(
        binding.bound(0, PlayerButton::Start),
        Some(InputSource::Pad(PadInput::Start))
    );
}

#[test]
fn the_tick_config_all_starts_binds_nothing() {
    let mut binding = Binding::on(KeyConfigDevice::Keyboard);
    let before = binding.controls;
    let starting = FrameInput {
        first_pressed: Some(InputSource::Key(KeyCode::KeyZ)),
        ..function_key(FunctionKey::F2)
    };
    assert_eq!(binding.run(starting), DONE_SOUND);
    assert_eq!(binding.asked(), Some(button(1, PlayerButton::Up)));
    assert_eq!(binding.cursor(), KeyConfigItem::ConfigAll { player: 1 });
    assert_eq!(binding.controls, before);
}

#[test]
fn space_leaves_a_button_unused_and_a_key_bound_again_leaves_its_old_button() {
    let mut binding = Binding::on(KeyConfigDevice::Keyboard);
    let l = Some(InputSource::Key(KeyCode::KeyL));
    binding.run(function_key(FunctionKey::F1));
    // L is the stock X: binding it to Up leaves X unused.
    assert_eq!(binding.run(key(KeyCode::KeyL)), DONE_SOUND);
    assert_eq!(binding.bound(0, PlayerButton::Up), l);
    assert_eq!(binding.bound(0, PlayerButton::X), None);
    assert_eq!(binding.run(key(KeyCode::Space)), CANCEL_SOUND);
    assert_eq!(binding.bound(0, PlayerButton::Down), None);
    binding.run(key(KeyCode::KeyL));
    assert_eq!(binding.bound(0, PlayerButton::Left), l);
    assert_eq!(binding.bound(0, PlayerButton::Up), None);
    assert_eq!(
        binding.bound(1, PlayerButton::Up),
        Some(InputSource::Key(KeyCode::KeyW)),
        "the other column is left alone"
    );
    assert_eq!(binding_text(binding.bound(0, PlayerButton::Up)), NOT_USED);
}

#[test]
fn esc_puts_back_the_column_and_ends_on_config_all() {
    let mut binding = Binding::on(KeyConfigDevice::Keyboard);
    let before = binding.controls;
    binding.run(function_key(FunctionKey::F2));
    binding.run(key(KeyCode::KeyI));
    binding.run(key(KeyCode::KeyK));
    assert_ne!(binding.controls, before);
    assert_eq!(
        binding.run(escape_key()),
        CANCEL_SOUND,
        "Esc while asking doesn't leave"
    );
    assert_eq!(binding.controls, before);
    assert_eq!(binding.asked(), None);
    assert_eq!(binding.cursor(), KeyConfigItem::ConfigAll { player: 1 });
}

/// A pad's East as the host gives it: what goes back in menus, and the input pressed.
fn east() -> FrameInput {
    FrameInput {
        menu_back_held: true,
        ..pressing(InputSource::Pad(PadInput::East))
    }
}

#[test]
fn a_pads_east_ends_the_asking_for_a_key_as_esc_does() {
    let mut binding = Binding::on(KeyConfigDevice::Keyboard);
    let before = binding.controls;
    binding.run(function_key(FunctionKey::F1));
    binding.run(key(KeyCode::KeyI));
    assert_ne!(binding.controls, before);
    assert_eq!(binding.run(east()), CANCEL_SOUND);
    assert_eq!(binding.controls, before, "what Config all changed is put back");
    assert_eq!(binding.asked(), None);
    assert_eq!(binding.cursor(), KeyConfigItem::ConfigAll { player: 0 });

    // A button asked for alone, from its row.
    binding.press(PlayerButton::Down, 1);
    binding.run(held(PlayerButton::A));
    assert_eq!(binding.asked(), Some(button(0, PlayerButton::Up)));
    assert_eq!(binding.run(east()), CANCEL_SOUND);
    assert_eq!(binding.controls, before);
    assert_eq!(binding.asked(), None);
    assert_eq!(binding.cursor(), button(0, PlayerButton::Up));
    assert_eq!(binding.run(east()), KeyConfigOutcome::Leaves, "the next one leaves");
}

#[test]
fn only_a_pads_east_ends_the_asking_for_a_key_and_no_other_pad_input_does() {
    let mut binding = Binding::on(KeyConfigDevice::Keyboard);
    binding.run(function_key(FunctionKey::F1));
    for input in [PadInput::South, PadInput::North, PadInput::LeftShoulder] {
        assert_eq!(binding.run(pressing(InputSource::Pad(input))), NOTHING, "{input:?}");
    }
    assert_eq!(binding.asked(), Some(button(0, PlayerButton::Up)));
    // A key already bound to B, the button a pad's East is, binds as any other.
    let period = FrameInput {
        first_pressed: Some(InputSource::Key(KeyCode::Period)),
        ..held(PlayerButton::B)
    };
    assert_eq!(binding.run(period), DONE_SOUND);
    assert_eq!(
        binding.bound(0, PlayerButton::Up),
        Some(InputSource::Key(KeyCode::Period))
    );
}

#[test]
fn a_pads_east_is_bound_while_a_pads_button_is_asked_for() {
    let mut binding = Binding::on(KeyConfigDevice::Joystick);
    binding.run(function_key(FunctionKey::F1));
    assert_eq!(binding.run(east()), DONE_SOUND);
    assert_eq!(
        binding.bound(0, PlayerButton::Up),
        Some(InputSource::Pad(PadInput::East))
    );
    assert_eq!(binding.asked(), Some(button(0, PlayerButton::Down)), "it goes on");
}

#[test]
fn joystick_config_takes_pad_inputs_and_space_and_leaves_the_keys_alone() {
    let mut binding = Binding::on(KeyConfigDevice::Joystick);
    binding.run(function_key(FunctionKey::F1));
    assert_eq!(binding.run(key(KeyCode::KeyI)), NOTHING);
    assert_eq!(binding.asked(), Some(button(0, PlayerButton::Up)));
    let shoulder = InputSource::Pad(PadInput::LeftShoulder);
    binding.run(pressing(shoulder));
    assert_eq!(binding.bound(0, PlayerButton::Up), Some(shoulder));
    binding.run(key(KeyCode::Space));
    assert_eq!(binding.bound(0, PlayerButton::Down), None);
    assert_eq!(binding.controls[0].keys, DEFAULT_KEYS[0]);
}

#[test]
fn config_all_asks_for_each_button_until_the_last() {
    let mut binding = Binding::on(KeyConfigDevice::Keyboard);
    assert_eq!(binding.asked(), None);
    binding.run(function_key(FunctionKey::F1));
    for each in PlayerButton::ALL {
        for _ in 0..3 {
            assert_eq!(binding.run(FrameInput::NONE), NOTHING);
        }
        assert_eq!(binding.asked(), Some(button(0, each)), "it waits");
        assert_eq!(binding.cursor(), KeyConfigItem::ConfigAll { player: 0 });
        binding.run(key(KeyCode::Space));
    }
    assert_eq!(binding.asked(), None, "the last button ends it");
}

#[test]
fn default_puts_its_column_back() {
    let down_to_default = PlayerButton::COUNT + 1;
    let mut binding = Binding::over(KeyConfigDevice::Keyboard, [PlayerControls::UNWRITTEN; 2]);
    binding.press(PlayerButton::Down, down_to_default);
    assert_eq!(binding.cursor(), KeyConfigItem::Default { player: 0 });
    assert_eq!(binding.run(held(PlayerButton::A)), DONE_SOUND);
    assert_eq!(binding.controls[0].keys, DEFAULT_KEYS[0]);

    let mut pads = PlayerControls::UNWRITTEN;
    pads.pad.bind(PlayerButton::A, None);
    let mut binding = Binding::over(KeyConfigDevice::Joystick, [pads; 2]);
    binding.press(PlayerButton::Down, down_to_default);
    binding.run(held(PlayerButton::A));
    assert_eq!(binding.controls[0].pad, DEFAULT_PAD_LAYOUT);
    assert_eq!(binding.controls[1].pad, pads.pad);
}

/// Follows Ikemen-GO: Default has no key of its own, so the function keys after Config all's
/// change nothing.
#[test]
fn no_key_but_its_row_puts_a_column_back() {
    let controls = [PlayerControls {
        keys: ButtonBindings::UNBOUND,
        ..PlayerControls::UNWRITTEN
    }; 2];
    let mut binding = Binding::over(KeyConfigDevice::Keyboard, controls);
    for key in [FunctionKey::F3, FunctionKey::F4] {
        assert_eq!(binding.run(function_key(key)), NOTHING, "{key:?}");
    }
    assert_eq!(binding.controls, controls);
    assert_eq!(binding.asked(), None);
}

#[test]
fn the_capture_bar_turns_red_at_the_cursors_glow() {
    assert_eq!(
        KeyConfigState::capture_bar_color(CAPTURING_CURSOR_GLOW),
        Color::new(u8::MAX, 0, 0)
    );
    assert_eq!(KeyConfigState::capture_bar_color(128), Color::new(128, 0, 0));
}
