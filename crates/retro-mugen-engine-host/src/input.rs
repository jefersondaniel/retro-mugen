//! Connects the game's buttons to the engine's input, which works the same on every host.
//!
//! - **Keys** go through the engine's keyboard bindings: [`InputReader::bind`] gives it each
//!   player's keys once, when the configuration loads or the controls change. Each player's keys
//!   are read on their own, as Ikemen-GO reads them: a key both players bind drives both, and a
//!   key bound to several buttons of a player drives them all. A key's [`KeyCode`] and the engine's
//!   [`KeyboardKey`] share their W3C names, so one is found from the other by name.
//! - **Pads** are mapped by the game. Every slot is taken off the engine's default mapping, and
//!   each frame [`InputReader::read`] reads the pads' own buttons and left stick, each through
//!   its player's [`PadInput`](mugen_input::PadInput) bindings. A player keeps the pad that
//!   drives them while it stays connected; a player without one takes the lowest connected slot
//!   that drives nobody, the first player first. So a lone pad is player 1's wherever it sits,
//!   and unplugging player 1's pad leaves player 2 on theirs. On a host whose frontend remaps
//!   controls (libretro), the frontend owns the layout: each port drives its own player on the
//!   default layout, and the pad switches are ignored, as the pad is the only input there.
//! - **Menus and fights** read a pad apart, as consoles and Godot's default `ui_accept` and
//!   `ui_cancel` do: in menus South confirms, East goes back ([`FrameInput::menu_back_held`])
//!   and the other buttons do nothing but move; picking a character, every button but East
//!   picks with its own palette; in a fight every button drives what it's bound to, and Start
//!   pauses. The three readings come in the one [`FrameInput`], as how menus and picks differ
//!   from the fight's.
//! - **The menu fallback**: whatever the controls say, each player's pad on the default layout,
//!   read as menus read it, and their stock keys also reach [`FrameInput::menu_fallback_held`],
//!   which only the title and the options screen read, so nobody can lock themselves out.
//!
//! F1 to F4 are read from the keyboard as they are, whatever the controls say, as Esc is: the
//! options screens answer to them. A browser keeps them for itself too, as it does every function
//! key no binding names: F1 opens its help there.
//!
//! Scroll Lock steps a paused screen on by one tick, and Ctrl+D shows the debug display, both
//! read from the keyboard as they are, as M.U.G.E.N reads them. Hosts without a keyboard have
//! neither.
//!
//! Pause is the keyboard's Pause key, as in M.U.G.E.N, which the engine reports as its menu
//! button, as it does a remote's or a phone's Menu key and the RetroPad's R3. A pad has no
//! Pause: any connected pad's Start pauses, as on consoles, and the default layout puts
//! M.U.G.E.N's Start on the pad's Select. A button bound to the pad's Start drives
//! nothing, as Start pauses. Any connected pad's East goes back in menus, as the host's back
//! button does. The frame also says which player's pad held its Start and its East
//! ([`FrameInput::pad_pause_held`], [`FrameInput::pad_back_held`]): a fight a pad's Start
//! paused is left with that pad's East, and where two people play one side only the
//! player who leads it, player 1, goes back from its select screen or answers its continue
//! screen with East.

mod pads;

use engine::prelude::*;
use engine::{ControllerSlot, InputBindings, InputConfig, KeyboardBinding, SampledInputs, MAX_CONTROLLERS};
use mugen_config::{PlayerControls, DEFAULT_KEYS, DEFAULT_PAD_LAYOUT};
use mugen_input::{
    ButtonBindings, ButtonSet, FrameInput, FunctionKey, FunctionKeySet, HeldDifference, InputSource, KeyCode,
    PlayerButton as MugenButton,
};

use pads::Pad;

/// How many players M.U.G.E.N has: the length of [`FrameInput::held`].
const PLAYER_COUNT: usize = 2;

/// The keys that work before `mugen.cfg` has loaded. Esc and Pause aren't
/// configurable in `mugen.cfg`, so [`InputReader::bind`] keeps them too.
static STARTUP_KEYS: [KeyboardBinding; 2] = [
    KeyboardBinding::system(KeyboardKey::Escape, SystemButton::Back),
    KeyboardBinding::system(KeyboardKey::Pause, SystemButton::Menu),
];

/// Either Ctrl, which with [`DEBUG_KEY`] shows the debug display, as in M.U.G.E.N.
const DEBUG_CONTROL_KEYS: [KeyboardKey; 2] = [KeyboardKey::ControlLeft, KeyboardKey::ControlRight];
const DEBUG_KEY: KeyboardKey = KeyboardKey::KeyD;
/// The key that minimizes training's menu, as the 1.1 readme says.
const MINIMIZE_KEY: KeyboardKey = KeyboardKey::KeyM;

/// The input the program declares to the engine in its `GameConfig`.
pub fn input_config() -> InputConfig {
    InputConfig::default()
        .with_player_count(PLAYER_COUNT)
        .with_keyboard(&STARTUP_KEYS)
}

/// Reads each frame's input from the engine, mapping pads itself.
pub struct InputReader {
    /// Each player's controls, as last bound.
    controls: [PlayerControls; PLAYER_COUNT],
    /// The engine keys of each player's stock keys, for the menu fallback.
    fallback_keys: [ButtonBindings<KeyboardKey>; PLAYER_COUNT],
    /// Where each slot's left stick pointed on the previous frame, to tell when it reaches a
    /// direction.
    previous_sticks: [ButtonSet; MAX_CONTROLLERS],
    /// The pad each player was given on the last frame read, if any, kept while it stays
    /// connected.
    player_pads: [Option<ControllerSlot>; PLAYER_COUNT],
    /// Whether the last frame read came from a host whose frontend remaps controls, where a
    /// player's pad drives them whatever their pad switch says.
    host_remaps_controls: bool,
}

impl InputReader {
    /// A reader with no keys bound and both players on the default pad layout. It takes every
    /// pad slot off the engine's default mapping, connected or not, so pads that connect later
    /// stay the game's too.
    pub fn new(engine_bindings: &mut InputBindings) -> anyhow::Result<Self> {
        take_pads_off_default_mapping(engine_bindings)?;
        Ok(Self {
            controls: [PlayerControls::default(); PLAYER_COUNT],
            fallback_keys: DEFAULT_KEYS
                .map(|keys| ButtonBindings::from_fn(|button| keys.input(button).and_then(engine_key))),
            previous_sticks: [ButtonSet::EMPTY; MAX_CONTROLLERS],
            player_pads: [None; PLAYER_COUNT],
            host_remaps_controls: false,
        })
    }

    /// Plays with `controls` from the next frame: the engine gets the keys of each player
    /// whose keyboard is on, and pads read through their player's bindings. A key the engine
    /// doesn't have is logged and left unbound.
    ///
    /// Every binding is given as it is, so a key drives each button bound to it, of either player:
    /// one both players bind drives both. Follows Ikemen-GO, which reads each player's keys on
    /// their own from the one keyboard.
    ///
    /// A key already held when this runs drives nothing until it's released.
    pub fn bind(
        &mut self,
        engine_bindings: &mut InputBindings,
        controls: &[PlayerControls; PLAYER_COUNT],
    ) -> anyhow::Result<()> {
        self.controls = *controls;
        let mut keys = STARTUP_KEYS.to_vec();
        for (index, player_controls) in controls.iter().enumerate() {
            if !player_controls.keyboard_enabled {
                continue;
            }
            let player = PlayerId::from_index(index);
            for (button, key) in player_controls.keys.bound() {
                match engine_key(key) {
                    Some(engine_key) => keys.push(KeyboardBinding::player(engine_key, player, engine_button(button))),
                    None => engine::log::warn!(
                        "player {} {button:?}: the key {} has no engine key and stays unbound",
                        index + 1,
                        key.name()
                    ),
                }
            }
        }
        engine_bindings.set_keyboard(&keys)?;
        take_pads_off_default_mapping(engine_bindings)
    }

    /// The buttons held this frame, from whichever device moved them, as a fight and as menus
    /// read them. A button pressed and released within the frame counts as held, so short taps
    /// are not lost.
    pub fn read(&mut self, input: &SampledInputs) -> FrameInput {
        let host_remaps_controls = input.capabilities().host_remaps_controls();
        let keyboard = input.keyboard();
        let mut held = [ButtonSet::EMPTY; PLAYER_COUNT];
        for (player, buttons) in input.players().iter() {
            for button in MugenButton::ALL {
                if counts_as_held(buttons.button(engine_button(button))) {
                    held[player.index()].insert(button);
                }
            }
        }
        // Keys hold the same in menus and picks.
        let mut menu_held = held;
        let mut picking_held = held;
        let mut menu_fallback_held = [ButtonSet::EMPTY; PLAYER_COUNT];
        for (fallback, keys) in menu_fallback_held.iter_mut().zip(&self.fallback_keys) {
            for (button, key) in keys.bound() {
                if counts_as_held(keyboard.key(key)) {
                    fallback.insert(button);
                }
            }
        }

        let mut pause_held = counts_as_held(input.system().menu());
        let mut menu_back_held = false;
        let mut minimize_held = counts_as_held(keyboard.key(MINIMIZE_KEY));
        // Whose pad held its Start and its East, for where it matters who paused or went back.
        let mut pad_pause_held = [false; PLAYER_COUNT];
        let mut pad_back_held = [false; PLAYER_COUNT];
        let mut first_pad_press = None;
        self.host_remaps_controls = host_remaps_controls;
        self.assign_player_pads(input);
        for index in 0..MAX_CONTROLLERS {
            let slot = ControllerSlot::from_index(index);
            let controller = input.controllers().slot(slot);
            if !controller.is_connected() {
                self.previous_sticks[index] = ButtonSet::EMPTY;
                continue;
            }
            let pad = Pad::new(controller);
            let previous_stick = std::mem::replace(&mut self.previous_sticks[index], pad.stick());
            pause_held |= pad.pause_held();
            menu_back_held |= pad.menu_back_held();
            minimize_held |= pad.minimize_held();
            first_pad_press = first_pad_press.or_else(|| pad.first_pressed(previous_stick));
            let Some(player) = self.player_pads.iter().position(|pad| *pad == Some(slot)) else {
                continue;
            };
            // A pad switched off still pauses and goes back, so it still says whose it is.
            pad_pause_held[player] = pad.pause_held();
            pad_back_held[player] = pad.menu_back_held();
            menu_fallback_held[player] = menu_fallback_held[player].union(pad.held_in_menus(&DEFAULT_PAD_LAYOUT));
            let controls = &self.controls[player];
            let bindings = match (host_remaps_controls, controls.pad_enabled) {
                (true, _) => &DEFAULT_PAD_LAYOUT,
                (false, true) => &controls.pad,
                (false, false) => continue,
            };
            held[player] = held[player].union(pad.held_in_fights(bindings));
            menu_held[player] = menu_held[player].union(pad.held_in_menus(bindings));
            picking_held[player] = picking_held[player].union(pad.held_when_picking(bindings));
        }

        let mut function_keys_held = FunctionKeySet::EMPTY;
        for key in FunctionKey::ALL {
            if counts_as_held(keyboard.key(engine_function_key(key))) {
                function_keys_held.insert(key);
            }
        }

        // Read from the keyboard as they are, whatever the controls say, as M.U.G.E.N reads them.
        let step_held = counts_as_held(keyboard.key(KeyboardKey::ScrollLock));
        let control_held = DEBUG_CONTROL_KEYS.iter().any(|key| counts_as_held(keyboard.key(*key)));
        let debug_held = control_held && counts_as_held(keyboard.key(DEBUG_KEY));

        let first_key_press = keyboard.pressed_keys().find_map(|key| KeyCode::from_name(key.code()));
        FrameInput {
            held,
            menu_difference: std::array::from_fn(|player| HeldDifference::between(held[player], menu_held[player])),
            picking_difference: std::array::from_fn(|player| {
                HeldDifference::between(held[player], picking_held[player])
            }),
            exit_held: counts_as_held(input.system().back()),
            menu_back_held,
            pad_back_held,
            pause_held,
            pad_pause_held,
            step_held,
            minimize_held,
            debug_held,
            function_keys_held,
            menu_fallback_held,
            first_pressed: first_key_press
                .map(InputSource::Key)
                .or(first_pad_press.map(InputSource::Pad)),
        }
    }

    /// The pad that drives `player`, if one did on the last frame read: the one that rumbles
    /// for them. A pad switched off drives nobody, so it doesn't rumble either.
    pub fn player_pad(&self, player: usize) -> Option<ControllerSlot> {
        let slot = self.player_pads.get(player).copied().flatten()?;
        (self.host_remaps_controls || self.controls[player].pad_enabled).then_some(slot)
    }

    /// Gives each player the pad that drives them this frame.
    ///
    /// A frontend's port is its player. Elsewhere a player keeps their pad while it stays
    /// connected, and a player without one, the first player first, takes the lowest connected
    /// slot that drives nobody. A player's pad switch doesn't free their pad: switched off, it
    /// still belongs to them.
    fn assign_player_pads(&mut self, input: &SampledInputs) {
        let is_connected = |slot: ControllerSlot| input.controllers().slot(slot).is_connected();
        if self.host_remaps_controls {
            for (index, player_pad) in self.player_pads.iter_mut().enumerate() {
                let slot = ControllerSlot::from_index(index);
                *player_pad = is_connected(slot).then_some(slot);
            }
            return;
        }
        for player_pad in &mut self.player_pads {
            *player_pad = player_pad.filter(|slot| is_connected(*slot));
        }
        for player in 0..PLAYER_COUNT {
            if self.player_pads[player].is_some() {
                continue;
            }
            self.player_pads[player] = (0..MAX_CONTROLLERS)
                .map(ControllerSlot::from_index)
                .find(|slot| is_connected(*slot) && !self.player_pads.contains(&Some(*slot)));
        }
    }
}

/// Takes every pad slot off the engine's default mapping, so that only the game's mapping
/// reads them. Slots already off are left alone.
fn take_pads_off_default_mapping(engine_bindings: &mut InputBindings) -> anyhow::Result<()> {
    for index in 0..MAX_CONTROLLERS {
        let slot = ControllerSlot::from_index(index);
        if engine_bindings.controller_player(slot).is_some() {
            engine_bindings.set_controller_player(slot, None)?;
        }
    }
    Ok(())
}

fn counts_as_held(state: ButtonState) -> bool {
    state.is_down() || state.pressed()
}

/// The engine's button for a M.U.G.E.N button. The engine's `Select` has no
/// M.U.G.E.N button.
fn engine_button(button: MugenButton) -> PlayerButton {
    match button {
        MugenButton::Up => PlayerButton::Up,
        MugenButton::Down => PlayerButton::Down,
        MugenButton::Left => PlayerButton::Left,
        MugenButton::Right => PlayerButton::Right,
        MugenButton::A => PlayerButton::A,
        MugenButton::B => PlayerButton::B,
        MugenButton::C => PlayerButton::C,
        MugenButton::X => PlayerButton::X,
        MugenButton::Y => PlayerButton::Y,
        MugenButton::Z => PlayerButton::Z,
        MugenButton::Start => PlayerButton::Start,
    }
}

/// The engine's key for a function key, read every frame, so found without a name.
fn engine_function_key(key: FunctionKey) -> KeyboardKey {
    match key {
        FunctionKey::F1 => KeyboardKey::F1,
        FunctionKey::F2 => KeyboardKey::F2,
        FunctionKey::F3 => KeyboardKey::F3,
        FunctionKey::F4 => KeyboardKey::F4,
    }
}

/// The engine key for a key: the one with the same W3C name. Only used when bindings are made,
/// never per frame.
fn engine_key(key: KeyCode) -> Option<KeyboardKey> {
    KeyboardKey::from_code(key.name())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use engine::host::controller::{HostControllerFrame, LEFT_STICK_DEADZONE};
    use engine::host::input::HostInput;
    use engine::host::rumble::take_requests;
    use engine::{ControllerAxis, ControllerButton, InputCapabilities, PointerInputSnapshot};
    use mugen_input::PadInput;
    use retro_mugen_game::PadRumble;

    use super::*;
    use crate::rumble::rumble_pads;

    /// The engine's real input collector, as a host drives it.
    struct Host {
        collector: HostInput,
        bindings: InputBindings,
        sampled: SampledInputs,
        reader: InputReader,
        now: Duration,
    }

    impl Host {
        fn new() -> Self {
            let config = input_config().validate().unwrap();
            let mut bindings = InputBindings::for_host_config(&config);
            let reader = InputReader::new(&mut bindings).unwrap();
            Self {
                collector: HostInput::new(&config),
                bindings,
                sampled: SampledInputs::empty_for_host_config(&config),
                reader,
                now: Duration::ZERO,
            }
        }

        /// A host whose frontend remaps controls, as libretro's does.
        fn remapping() -> Self {
            let mut host = Host::new();
            host.collector.set_capabilities(
                InputCapabilities::new_for_host()
                    .without_keyboard()
                    .with_host_remapping(),
            );
            host
        }

        fn bind(&mut self, controls: &[PlayerControls; PLAYER_COUNT]) {
            self.reader.bind(&mut self.bindings, controls).unwrap();
        }

        /// Runs a frame on the host, and reads it as the game does.
        fn frame(&mut self) -> FrameInput {
            self.now += Duration::from_millis(16);
            self.collector.sample_into(
                self.now,
                PointerInputSnapshot::default(),
                &self.bindings,
                &mut self.sampled,
            );
            self.reader.read(&self.sampled)
        }

        fn key(&mut self, key: KeyboardKey, down: bool) {
            self.collector.key(key, down, self.now);
        }

        /// Connects the pad in `slot` if it isn't, holding only `button`.
        fn pad(&mut self, slot: usize, button: ControllerButton) {
            let mut frame = HostControllerFrame::new();
            frame.set_button(button, true);
            self.pad_frame(slot, frame);
        }

        /// Connects the pad in `slot` if it isn't, with its left stick at `x`, `y` and nothing held.
        fn stick(&mut self, slot: usize, x: f32, y: f32) {
            let mut frame = HostControllerFrame::new();
            frame.set_normalized_axis(ControllerAxis::LeftX, x);
            frame.set_normalized_axis(ControllerAxis::LeftY, y);
            self.pad_frame(slot, frame);
        }

        fn release_pad(&mut self, slot: usize) {
            self.pad_frame(slot, HostControllerFrame::new());
        }

        fn unplug_pad(&mut self, slot: usize) {
            self.collector
                .disconnect_controller(ControllerSlot::from_index(slot), self.now);
        }

        fn pad_frame(&mut self, slot: usize, frame: HostControllerFrame) {
            let slot = ControllerSlot::from_index(slot);
            self.collector.connect_controller(slot, "Pad", self.now);
            self.collector.controller(slot, frame, self.now);
        }
    }

    fn held(button: MugenButton) -> ButtonSet {
        ButtonSet::EMPTY.with(button)
    }

    /// Controls with a few of the stock keys and the default pad layout.
    fn stock_style_controls() -> [PlayerControls; PLAYER_COUNT] {
        let mut controls = [PlayerControls::default(); PLAYER_COUNT];
        controls[0].keys.bind(MugenButton::Down, Some(KeyCode::ArrowDown));
        controls[0].keys.bind(MugenButton::Start, Some(KeyCode::Enter));
        controls[1].keys.bind(MugenButton::Down, Some(KeyCode::KeyS));
        controls
    }

    #[test]
    fn every_key_but_four_has_an_engine_key() {
        let missing: Vec<KeyCode> = KeyCode::ALL
            .iter()
            .copied()
            .filter(|key| engine_key(*key).is_none())
            .collect();
        // The engine has no keypad `=` and no F13 to F15.
        assert_eq!(
            missing,
            [KeyCode::NumpadEqual, KeyCode::F13, KeyCode::F14, KeyCode::F15]
        );
        for key in KeyboardKey::ALL {
            if let Some(code) = KeyCode::from_name(key.code()) {
                assert_eq!(engine_key(code), Some(*key), "{code:?}");
            }
        }
    }

    #[test]
    fn a_key_without_an_engine_key_stays_unbound() {
        let mut host = Host::new();
        let mut controls = stock_style_controls();
        controls[0].keys.bind(MugenButton::A, Some(KeyCode::NumpadEqual));
        host.bind(&controls);
        // Esc, Pause, and the three keys that do exist.
        assert_eq!(host.bindings.keyboard().len(), 5);
    }

    #[test]
    fn keys_from_the_config_drive_their_player() {
        let mut host = Host::new();
        host.bind(&stock_style_controls());
        host.frame();

        host.key(KeyboardKey::ArrowDown, true);
        let input = host.frame();
        assert!(input.held[0].contains(MugenButton::Down));
        assert!(input.held[1].is_empty());

        host.key(KeyboardKey::ArrowDown, false);
        host.key(KeyboardKey::KeyS, true);
        let input = host.frame();
        assert!(input.held[0].is_empty());
        assert!(input.held[1].contains(MugenButton::Down));
    }

    #[test]
    fn a_key_both_players_bind_drives_both_and_every_button_it_is_bound_to() {
        let mut host = Host::new();
        let mut controls = stock_style_controls();
        // Enter is the first player's Start and A, and the second player's Start.
        controls[0].keys.bind(MugenButton::A, Some(KeyCode::Enter));
        controls[1].keys.bind(MugenButton::Start, Some(KeyCode::Enter));
        host.bind(&controls);
        host.frame();
        host.key(KeyboardKey::Enter, true);
        let input = host.frame();
        assert_eq!(
            input.held,
            [held(MugenButton::Start).with(MugenButton::A), held(MugenButton::Start)]
        );
        host.key(KeyboardKey::Enter, false);
        host.frame();

        // With the second player's keyboard off, it drives the first player's buttons alone.
        controls[1].keyboard_enabled = false;
        host.bind(&controls);
        host.frame();
        host.key(KeyboardKey::Enter, true);
        let input = host.frame();
        assert_eq!(
            input.held,
            [held(MugenButton::Start).with(MugenButton::A), ButtonSet::EMPTY]
        );
    }

    #[test]
    fn a_key_captured_from_the_first_press_drives_the_player_once_bound_again() {
        let mut host = Host::new();
        let mut controls = stock_style_controls();
        controls[0].keys.bind(MugenButton::Up, Some(KeyCode::ArrowUp));
        host.bind(&controls);
        host.frame();
        host.key(KeyboardKey::ArrowUp, true);
        assert!(host.frame().held[0].contains(MugenButton::Up));
        host.key(KeyboardKey::ArrowUp, false);
        host.frame();

        // The key config reads the press, and binds Up to it.
        host.key(KeyboardKey::KeyI, true);
        let pressed = host.frame().first_pressed;
        assert_eq!(pressed, Some(InputSource::Key(KeyCode::KeyI)));
        host.key(KeyboardKey::KeyI, false);
        host.frame();
        let Some(InputSource::Key(captured)) = pressed else {
            unreachable!()
        };
        controls[0].keys.bind(MugenButton::Up, Some(captured));
        host.bind(&controls);

        host.key(KeyboardKey::KeyI, true);
        assert!(host.frame().held[0].contains(MugenButton::Up));
        host.key(KeyboardKey::KeyI, false);
        host.key(KeyboardKey::ArrowUp, true);
        let input = host.frame();
        assert!(!input.held[0].contains(MugenButton::Up), "the old key is let go");
        assert!(
            input.menu_fallback_held[0].contains(MugenButton::Up),
            "menus still take it"
        );
    }

    #[test]
    fn a_keyboard_switched_off_reaches_only_the_menu_fallback() {
        let mut host = Host::new();
        let mut controls = stock_style_controls();
        controls[0].keyboard_enabled = false;
        host.bind(&controls);
        // Esc, Pause and the second player's key.
        assert_eq!(host.bindings.keyboard().len(), 3);
        host.frame();
        host.key(KeyboardKey::ArrowDown, true);
        let input = host.frame();
        assert!(input.held[0].is_empty());
        assert_eq!(input.menu_fallback_held, [held(MugenButton::Down), ButtonSet::EMPTY]);
    }

    /// Each player's stock keys reach the menu fallback whatever they are bound to.
    #[test]
    fn the_stock_keys_always_reach_the_menu_fallback() {
        let mut host = Host::new();
        host.bind(&[PlayerControls::default(); PLAYER_COUNT]);
        host.frame();
        host.key(KeyboardKey::Comma, true);
        host.key(KeyboardKey::KeyU, true);
        let input = host.frame();
        assert_eq!(input.held, [ButtonSet::EMPTY; PLAYER_COUNT], "no keys are bound");
        assert_eq!(
            input.menu_fallback_held,
            [held(MugenButton::A), held(MugenButton::Start)]
        );
    }

    #[test]
    fn a_tap_within_one_frame_counts_as_held() {
        let mut host = Host::new();
        host.bind(&stock_style_controls());
        host.frame();
        host.key(KeyboardKey::Enter, true);
        host.key(KeyboardKey::Enter, false);
        assert!(host.frame().held[0].contains(MugenButton::Start));
        assert!(host.frame().held[0].is_empty());
    }

    #[test]
    fn esc_works_before_and_after_the_config_loads() {
        let mut host = Host::new();
        host.frame();
        host.key(KeyboardKey::Escape, true);
        assert!(host.frame().exit_held);
        host.key(KeyboardKey::Escape, false);
        host.frame();

        host.bind(&stock_style_controls());
        host.frame();
        host.key(KeyboardKey::Escape, true);
        assert!(host.frame().exit_held);
    }

    #[test]
    fn scroll_lock_steps_and_either_ctrl_with_d_is_the_debug_key() {
        let mut host = Host::new();
        let mut controls = stock_style_controls();
        // D is a player's key too, as the stock second player's keys have it.
        controls[1].keys.bind(MugenButton::Right, Some(KeyCode::KeyD));
        host.bind(&controls);
        host.frame();
        host.key(KeyboardKey::ScrollLock, true);
        let input = host.frame();
        assert!(input.step_held && !input.debug_held);
        host.key(KeyboardKey::ScrollLock, false);

        host.key(KeyboardKey::KeyD, true);
        let input = host.frame();
        assert!(!input.debug_held, "D alone is the player's key");
        assert!(input.held[1].contains(MugenButton::Right));
        for control in [KeyboardKey::ControlLeft, KeyboardKey::ControlRight] {
            host.key(control, true);
            assert!(host.frame().debug_held, "{control:?}");
            host.key(control, false);
            assert!(!host.frame().debug_held);
        }
        host.key(KeyboardKey::KeyD, false);
        assert!(!host.frame().step_held);
    }

    #[test]
    fn function_keys_are_read_whatever_the_controls_say() {
        let mut host = Host::new();
        let mut controls = stock_style_controls();
        for player in &mut controls {
            player.keyboard_enabled = false;
        }
        host.bind(&controls);
        host.frame();
        host.key(KeyboardKey::F2, true);
        let held = host.frame().function_keys_held;
        assert!(held.contains(FunctionKey::F2));
        assert!(!held.contains(FunctionKey::F1));
        host.key(KeyboardKey::F2, false);
        assert!(host.frame().function_keys_held.is_empty());
    }

    /// Street Fighter II's six buttons on the Super NES: kicks on the bottom row and the right
    /// shoulder, punches on the top row and the left shoulder, and Start on Select.
    #[test]
    fn two_pads_drive_two_players_on_the_default_layout() {
        let mut host = Host::new();
        host.bind(&stock_style_controls());
        host.frame();
        let layout = [
            (ControllerButton::DpadUp, MugenButton::Up),
            (ControllerButton::DpadDown, MugenButton::Down),
            (ControllerButton::DpadLeft, MugenButton::Left),
            (ControllerButton::DpadRight, MugenButton::Right),
            (ControllerButton::South, MugenButton::A),
            (ControllerButton::East, MugenButton::B),
            (ControllerButton::RightShoulder, MugenButton::C),
            (ControllerButton::West, MugenButton::X),
            (ControllerButton::North, MugenButton::Y),
            (ControllerButton::LeftShoulder, MugenButton::Z),
            (ControllerButton::Select, MugenButton::Start),
        ];
        for (pad_button, button) in layout {
            host.pad(0, pad_button);
            host.pad(1, pad_button);
            let input = host.frame();
            assert_eq!(input.held, [held(button), held(button)], "{pad_button:?}");
        }
        for unused in [
            ControllerButton::LeftTrigger,
            ControllerButton::RightTrigger,
            ControllerButton::LeftStick,
            ControllerButton::Start,
        ] {
            host.pad(0, unused);
            assert!(host.frame().held[0].is_empty(), "{unused:?}");
        }
    }

    /// In menus a pad confirms with South and moves with its directions, as Godot's `ui_accept`
    /// has it; its other buttons do nothing there, the fallback's included.
    #[test]
    fn in_menus_a_pad_confirms_with_south_and_moves_with_its_directions() {
        let mut host = Host::new();
        host.bind(&stock_style_controls());
        host.frame();
        host.pad(0, ControllerButton::South);
        let input = host.frame();
        assert_eq!(input.menu_held(0), held(MugenButton::A));
        assert_eq!(input.menu_fallback_held[0], held(MugenButton::A));
        host.pad(0, ControllerButton::DpadDown);
        let input = host.frame();
        assert_eq!(input.menu_held(0), held(MugenButton::Down));
        assert_eq!(input.menu_fallback_held[0], held(MugenButton::Down));
        host.stick(0, -1.0, 0.0);
        assert_eq!(host.frame().menu_held(0), held(MugenButton::Left));
        for silent in [
            ControllerButton::West,
            ControllerButton::North,
            ControllerButton::LeftShoulder,
            ControllerButton::RightShoulder,
            ControllerButton::LeftTrigger,
            ControllerButton::RightTrigger,
            ControllerButton::Select,
            ControllerButton::Start,
            ControllerButton::East,
        ] {
            host.pad(0, silent);
            let input = host.frame();
            assert!(input.menu_held(0).is_empty(), "{silent:?}");
            assert!(input.menu_fallback_held[0].is_empty(), "{silent:?}");
        }
    }

    /// South confirms in menus whatever it is bound to, and a direction bound elsewhere still
    /// moves there.
    #[test]
    fn south_confirms_in_menus_whatever_its_binding() {
        let mut host = Host::new();
        let mut controls = stock_style_controls();
        controls[0].pad.bind(MugenButton::X, Some(PadInput::South));
        controls[0].pad.bind(MugenButton::A, None);
        controls[0].pad.bind(MugenButton::Up, Some(PadInput::North));
        host.bind(&controls);
        host.pad(0, ControllerButton::South);
        let input = host.frame();
        assert_eq!(input.held[0], held(MugenButton::X));
        assert_eq!(input.menu_held(0), held(MugenButton::A));
        assert_eq!(input.picking_held(0), held(MugenButton::X), "picks with its own button");
        host.pad(0, ControllerButton::North);
        assert_eq!(host.frame().menu_held(0), held(MugenButton::Up));
    }

    /// A pad's East goes back in menus and when picking, and holds nothing there; in a fight it
    /// is the button bound to it, and no back button.
    #[test]
    fn a_pads_east_goes_back_in_menus_and_is_b_in_a_fight() {
        let mut host = Host::new();
        host.bind(&stock_style_controls());
        host.frame();
        for slot in [0, 1, 4] {
            host.pad(slot, ControllerButton::East);
            let input = host.frame();
            assert!(input.menu_back_held, "slot {slot}");
            assert!(!input.exit_held, "the host's back button stays its own");
            host.release_pad(slot);
            assert!(!host.frame().menu_back_held);
        }
        host.pad(0, ControllerButton::East);
        let input = host.frame();
        assert_eq!(input.held[0], held(MugenButton::B));
        assert!(input.menu_held(0).is_empty());
        assert!(input.picking_held(0).is_empty());
        assert!(input.menu_fallback_held[0].is_empty());
        let menus = input.for_menus();
        assert!(menus.exit_held && menus.held[0].is_empty());
        assert!(input.for_picking().exit_held);
    }

    /// Picking a character, every button but East picks with its own palette, as keys do.
    #[test]
    fn picking_a_character_a_pads_buttons_are_its_bindings() {
        let mut host = Host::new();
        host.bind(&stock_style_controls());
        host.frame();
        for (pad_button, button) in [
            (ControllerButton::South, MugenButton::A),
            (ControllerButton::West, MugenButton::X),
            (ControllerButton::North, MugenButton::Y),
            (ControllerButton::RightShoulder, MugenButton::C),
            (ControllerButton::LeftShoulder, MugenButton::Z),
            (ControllerButton::Select, MugenButton::Start),
        ] {
            host.pad(0, pad_button);
            assert_eq!(host.frame().picking_held(0), held(button), "{pad_button:?}");
        }
        host.pad(0, ControllerButton::Start);
        assert!(host.frame().picking_held(0).is_empty(), "Start picks nothing");
    }

    /// A pad's Start pauses and drives nothing, even bound to a button; its Select holds
    /// M.U.G.E.N's Start in a fight and pauses nothing.
    #[test]
    fn a_pads_start_pauses_and_its_select_is_start() {
        let mut host = Host::new();
        let mut controls = stock_style_controls();
        controls[1].pad.bind(MugenButton::Y, Some(PadInput::Start));
        host.bind(&controls);
        host.frame();
        for slot in [0, 1] {
            host.pad(slot, ControllerButton::Start);
            let input = host.frame();
            assert!(input.pause_held, "slot {slot}");
            assert_eq!(
                input.held,
                [ButtonSet::EMPTY; PLAYER_COUNT],
                "a binding to Start drives nothing"
            );
            assert!(input.menu_held(slot).is_empty() && input.picking_held(slot).is_empty());
            host.release_pad(slot);
            assert!(!host.frame().pause_held);
        }
        host.pad(0, ControllerButton::Select);
        let input = host.frame();
        assert!(!input.pause_held);
        assert_eq!(input.held[0], held(MugenButton::Start));
        assert!(input.menu_held(0).is_empty(), "Select doesn't confirm");
    }

    /// A capture takes East and Start like any other pad input.
    #[test]
    fn east_and_start_are_first_presses_like_any_other() {
        let mut host = Host::new();
        host.bind(&stock_style_controls());
        host.frame();
        for (button, input) in [
            (ControllerButton::East, PadInput::East),
            (ControllerButton::Start, PadInput::Start),
        ] {
            host.pad(0, button);
            assert_eq!(host.frame().first_pressed, Some(InputSource::Pad(input)));
            host.release_pad(0);
            host.frame();
        }
    }

    /// A lone pad is the first player's wherever it sits; the next one is the second's.
    #[test]
    fn a_lone_pad_drives_the_first_player() {
        let mut host = Host::new();
        host.bind(&stock_style_controls());
        host.pad(1, ControllerButton::South);
        let input = host.frame();
        assert_eq!(input.held, [held(MugenButton::A), ButtonSet::EMPTY]);
        assert_eq!(host.reader.player_pad(0), Some(ControllerSlot::from_index(1)));
        host.pad(5, ControllerButton::South);
        let input = host.frame();
        assert_eq!(input.held, [held(MugenButton::A), held(MugenButton::A)]);
    }

    /// Players keep their pads: unplugging the first player's leaves the second player on
    /// theirs, and the first player without one.
    #[test]
    fn unplugging_the_first_players_pad_leaves_the_second_on_theirs() {
        let mut host = Host::new();
        host.bind(&stock_style_controls());
        host.pad(0, ControllerButton::South);
        host.pad(1, ControllerButton::DpadLeft);
        let input = host.frame();
        assert_eq!(input.held, [held(MugenButton::A), held(MugenButton::Left)]);

        host.unplug_pad(0);
        let input = host.frame();
        assert_eq!(input.held, [ButtonSet::EMPTY, held(MugenButton::Left)]);
        assert_eq!(input.menu_fallback_held, input.held);
        assert_eq!(host.reader.player_pad(0), None);
        assert_eq!(host.reader.player_pad(1), Some(ControllerSlot::from_index(1)));
    }

    /// A pad that connects goes to the first player without one, whichever slot it takes.
    #[test]
    fn a_pad_that_connects_afterwards_drives_the_free_player() {
        let mut host = Host::new();
        host.bind(&stock_style_controls());
        host.pad(0, ControllerButton::South);
        host.pad(1, ControllerButton::DpadLeft);
        host.frame();
        host.unplug_pad(0);
        host.frame();

        host.pad(3, ControllerButton::South);
        let input = host.frame();
        assert_eq!(input.held, [held(MugenButton::A), held(MugenButton::Left)]);
        assert_eq!(host.reader.player_pad(0), Some(ControllerSlot::from_index(3)));

        host.pad(0, ControllerButton::North);
        let input = host.frame();
        assert_eq!(
            input.held,
            [held(MugenButton::A), held(MugenButton::Left)],
            "a lower slot takes no player from its pad"
        );
    }

    /// A third pad drives nobody while both players have one, and takes the first player freed.
    #[test]
    fn a_third_pad_takes_over_only_once_a_player_is_free() {
        let mut host = Host::new();
        host.bind(&stock_style_controls());
        host.pad(2, ControllerButton::South);
        host.pad(4, ControllerButton::East);
        host.pad(6, ControllerButton::West);
        let input = host.frame();
        assert_eq!(
            input.held,
            [held(MugenButton::A), held(MugenButton::B)],
            "a third pad drives nobody"
        );

        host.unplug_pad(4);
        let input = host.frame();
        assert_eq!(input.held, [held(MugenButton::A), held(MugenButton::X)]);
        assert_eq!(host.reader.player_pad(1), Some(ControllerSlot::from_index(6)));
    }

    #[test]
    fn the_left_stick_moves_past_the_deadzone() {
        let mut host = Host::new();
        let mut controls = stock_style_controls();
        // Up bound elsewhere: the stick still moves up.
        controls[0].pad.bind(MugenButton::Up, Some(PadInput::North));
        host.bind(&controls);
        host.stick(0, -1.0, -1.0);
        assert_eq!(host.frame().held[0], held(MugenButton::Left).with(MugenButton::Up));
        host.stick(0, 0.5, 0.5);
        assert_eq!(host.frame().held[0], held(MugenButton::Right).with(MugenButton::Down));
        host.stick(0, LEFT_STICK_DEADZONE, -LEFT_STICK_DEADZONE);
        assert!(
            host.frame().held[0].is_empty(),
            "the deadzone's edge is still inside it"
        );
    }

    #[test]
    fn a_custom_pad_binding_works() {
        let mut host = Host::new();
        let mut controls = stock_style_controls();
        controls[0].pad.bind(MugenButton::A, Some(PadInput::LeftTrigger));
        controls[0].pad.bind(MugenButton::B, Some(PadInput::LeftStickDown));
        controls[0].pad.bind(MugenButton::C, None);
        host.bind(&controls);
        host.pad(0, ControllerButton::LeftTrigger);
        let input = host.frame();
        assert_eq!(input.held[0], held(MugenButton::A));
        assert!(
            input.menu_fallback_held[0].is_empty(),
            "the fallback keeps the default layout"
        );
        host.pad(0, ControllerButton::South);
        let input = host.frame();
        assert!(input.held[0].is_empty());
        assert_eq!(input.menu_fallback_held[0], held(MugenButton::A));
        host.pad(0, ControllerButton::RightShoulder);
        assert!(host.frame().held[0].is_empty(), "C is unbound");
        host.stick(0, 0.0, 1.0);
        assert_eq!(host.frame().held[0], held(MugenButton::Down).with(MugenButton::B));
    }

    /// Each player's pad bindings are their own: what the first player changes leaves the
    /// second on the default layout, with the same buttons.
    #[test]
    fn each_player_binds_their_own_pad() {
        let mut host = Host::new();
        let mut controls = stock_style_controls();
        controls[0].pad.bind(MugenButton::A, Some(PadInput::LeftTrigger));
        host.bind(&controls);
        host.pad(0, ControllerButton::LeftTrigger);
        host.pad(1, ControllerButton::LeftTrigger);
        assert_eq!(host.frame().held, [held(MugenButton::A), ButtonSet::EMPTY]);
        host.pad(0, ControllerButton::South);
        host.pad(1, ControllerButton::South);
        assert_eq!(host.frame().held, [ButtonSet::EMPTY, held(MugenButton::A)]);
    }

    /// A pad switched off drives nothing, though the engine would map it by default, and a pad
    /// that connects after the bindings were made is the game's too.
    #[test]
    fn a_pad_switched_off_reaches_only_the_menu_fallback() {
        let mut host = Host::new();
        let mut controls = stock_style_controls();
        controls[1].pad_enabled = false;
        host.bind(&controls);
        host.frame();
        host.pad(0, ControllerButton::South);
        host.pad(1, ControllerButton::South);
        let input = host.frame();
        assert_eq!(input.held, [held(MugenButton::A), ButtonSet::EMPTY]);
        assert_eq!(input.menu_fallback_held, [held(MugenButton::A), held(MugenButton::A)]);
        assert_eq!(host.reader.player_pad(1), None, "nothing rumbles");
    }

    /// libretro's frontend owns the layout and the RetroPad is the only input: pads stay on,
    /// and each port is its player.
    #[test]
    fn a_host_that_remaps_controls_ignores_the_pad_switch() {
        let mut host = Host::remapping();
        let mut controls = stock_style_controls();
        controls[0].pad_enabled = false;
        controls[1].pad_enabled = false;
        controls[1].pad.bind(MugenButton::A, Some(PadInput::North));
        host.bind(&controls);
        host.frame();
        host.pad(1, ControllerButton::South);
        let input = host.frame();
        assert_eq!(input.held, [ButtonSet::EMPTY, held(MugenButton::A)]);
        host.pad(0, ControllerButton::DpadDown);
        host.pad(1, ControllerButton::Select);
        let input = host.frame();
        assert_eq!(input.held, [held(MugenButton::Down), held(MugenButton::Start)]);
    }

    /// The RetroPad reads by position as any pad: its East (the RetroPad's A) goes back in
    /// menus and is B in a fight, its Start pauses, and its Select is Start.
    #[test]
    fn a_host_that_remaps_controls_reads_pads_by_the_same_rules() {
        let mut host = Host::remapping();
        let mut controls = stock_style_controls();
        controls[0].pad.bind(MugenButton::B, Some(PadInput::North));
        host.bind(&controls);
        host.frame();
        host.pad(0, ControllerButton::East);
        let input = host.frame();
        assert_eq!(
            input.held[0],
            held(MugenButton::B),
            "the default layout, not the binding"
        );
        assert!(input.menu_back_held && input.menu_held(0).is_empty());
        host.pad(0, ControllerButton::Start);
        let input = host.frame();
        assert!(input.pause_held && input.held[0].is_empty());
        host.pad(0, ControllerButton::Select);
        let input = host.frame();
        assert_eq!(input.held[0], held(MugenButton::Start));
        assert!(!input.pause_held);
        host.pad(0, ControllerButton::South);
        assert_eq!(host.frame().menu_held(0), held(MugenButton::A));
    }

    /// The keyboard's M and any pad's Select minimize training's menu.
    #[test]
    fn training_menu_is_minimized_with_m_or_a_pads_select() {
        let mut host = Host::new();
        host.bind(&stock_style_controls());
        assert!(!host.frame().minimize_held);
        host.key(KeyboardKey::KeyM, true);
        assert!(host.frame().minimize_held);
        host.key(KeyboardKey::KeyM, false);
        assert!(!host.frame().minimize_held);
        host.pad(0, ControllerButton::Select);
        assert!(host.frame().minimize_held);
    }

    /// The keyboard's Pause, a host's menu button and any pad's Start pause.
    #[test]
    fn pause_comes_from_the_pause_key_the_menu_button_or_a_pads_start() {
        let mut host = Host::new();
        let mut controls = stock_style_controls();
        controls[1].pad_enabled = false;
        host.bind(&controls);
        host.frame();
        host.key(KeyboardKey::Pause, true);
        let input = host.frame();
        assert!(input.pause_held);
        assert!(input.held[0].is_empty(), "no player button");
        host.key(KeyboardKey::Pause, false);
        assert!(!host.frame().pause_held);

        host.collector.system_button(SystemButton::Menu, true, host.now);
        assert!(host.frame().pause_held);
        host.collector.system_button(SystemButton::Menu, false, host.now);
        assert!(!host.frame().pause_held);

        for slot in [0, 1, 4] {
            host.pad(slot, ControllerButton::Start);
            let input = host.frame();
            assert!(input.pause_held, "slot {slot}");
            assert!(input.held[1].is_empty());
            host.release_pad(slot);
            assert!(!host.frame().pause_held);
        }
    }

    /// A pad's Start and East say whose pad held them: the player's it drives, switched off or
    /// not. A pad no player holds pauses and goes back as nobody's, as the keyboard's Pause
    /// and a host's menu button pause.
    #[test]
    fn a_pads_start_and_east_say_whose_pad_it_is() {
        let mut host = Host::new();
        let mut controls = stock_style_controls();
        controls[1].pad_enabled = false;
        host.bind(&controls);
        host.frame();
        for (slot, whose) in [(0, [true, false]), (1, [false, true]), (4, [false, false])] {
            host.pad(slot, ControllerButton::Start);
            let input = host.frame();
            assert!(input.pause_held, "slot {slot}");
            assert_eq!(input.pad_pause_held, whose, "slot {slot}");
            assert_eq!(input.pad_back_held, [false; PLAYER_COUNT]);
            host.pad(slot, ControllerButton::East);
            let input = host.frame();
            assert!(input.menu_back_held, "slot {slot}");
            assert_eq!(input.pad_back_held, whose, "slot {slot}");
            assert_eq!(input.pad_pause_held, [false; PLAYER_COUNT]);
            host.release_pad(slot);
            let input = host.frame();
            assert_eq!(input.pad_back_held, [false; PLAYER_COUNT]);
        }
        host.key(KeyboardKey::Pause, true);
        let input = host.frame();
        assert!(input.pause_held);
        assert_eq!(
            input.pad_pause_held, [false; PLAYER_COUNT],
            "the keyboard is nobody's pad"
        );
        host.key(KeyboardKey::Pause, false);
        host.collector.system_button(SystemButton::Menu, true, host.now);
        let input = host.frame();
        assert!(input.pause_held);
        assert_eq!(
            input.pad_pause_held, [false; PLAYER_COUNT],
            "nor is the host's menu button"
        );
    }

    /// Hosts report RetroPad L3 and Android Back as the system button.
    #[test]
    fn the_back_button_of_a_host_exits() {
        let mut host = Host::new();
        host.frame();
        host.collector.system_button(SystemButton::Back, true, host.now);
        assert!(host.frame().exit_held);
    }

    #[test]
    fn the_first_press_of_a_frame_is_reported_once() {
        let mut host = Host::new();
        host.bind(&stock_style_controls());
        host.frame();
        host.key(KeyboardKey::KeyL, true);
        host.pad(0, ControllerButton::RightTrigger);
        assert_eq!(
            host.frame().first_pressed,
            Some(InputSource::Key(KeyCode::KeyL)),
            "keys first"
        );
        assert_eq!(host.frame().first_pressed, None, "still held");
        host.key(KeyboardKey::KeyL, false);
        host.release_pad(0);
        host.frame();

        host.pad(1, ControllerButton::North);
        assert_eq!(host.frame().first_pressed, Some(InputSource::Pad(PadInput::North)));
        assert_eq!(host.frame().first_pressed, None);
        host.release_pad(1);
        host.frame();

        host.stick(1, 0.0, 0.2);
        assert_eq!(host.frame().first_pressed, None, "inside the deadzone");
        host.stick(1, 0.0, 0.9);
        assert_eq!(
            host.frame().first_pressed,
            Some(InputSource::Pad(PadInput::LeftStickDown))
        );
        host.stick(1, 0.0, 1.0);
        assert_eq!(host.frame().first_pressed, None, "already there");
        host.stick(1, -0.8, 1.0);
        assert_eq!(
            host.frame().first_pressed,
            Some(InputSource::Pad(PadInput::LeftStickLeft))
        );
    }

    #[test]
    fn rumble_reaches_the_pad_of_its_player() {
        let mut host = Host::new();
        host.bind(&stock_style_controls());
        for slot in [2, 6] {
            let controller = ControllerSlot::from_index(slot);
            host.collector.connect_controller(controller, "Pad", host.now);
            host.collector.set_controller_rumble(controller, true);
        }
        host.frame();
        let mut rumble = Rumble::default();
        let pad_rumble = PadRumble {
            pad: 1,
            strong: 1.0,
            weak: 0.5,
            duration: Duration::from_millis(100),
        };
        rumble_pads(&host.sampled, &host.reader, &mut rumble, &pad_rumble);
        let slots: Vec<usize> = take_requests(&mut rumble).map(|(slot, _)| slot.index()).collect();
        assert_eq!(slots, [6], "the second pad is the second player's");

        // The first player's pad unplugged: the second player's still rumbles, and nothing
        // rumbles for the first.
        host.unplug_pad(2);
        host.frame();
        rumble_pads(&host.sampled, &host.reader, &mut rumble, &pad_rumble);
        let slots: Vec<usize> = take_requests(&mut rumble).map(|(slot, _)| slot.index()).collect();
        assert_eq!(slots, [6]);
        let first_player_rumble = PadRumble { pad: 0, ..pad_rumble };
        rumble_pads(&host.sampled, &host.reader, &mut rumble, &first_player_rumble);
        assert_eq!(take_requests(&mut rumble).count(), 0);
    }

    #[test]
    fn every_button_reaches_the_engine_button_of_the_same_name() {
        for button in MugenButton::ALL {
            assert_eq!(format!("{button:?}"), format!("{:?}", engine_button(button)));
        }
    }
}
