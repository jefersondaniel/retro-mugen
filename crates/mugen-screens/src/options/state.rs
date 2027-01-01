//! [`OptionsScreenState`]: the running options screen, and the logic that moves it from tick to
//! tick.

use mugen_animations::AnimationFile;
use mugen_backgrounds::{BackgroundDefinition, BackgroundState};
use mugen_config::GameSettings;
use mugen_elements::{ElementState, ElementType};
use mugen_input::{FunctionKey, PlayerButton, PlayerInput, TickInput};
use mugen_sounds::SoundId;
use mugen_sprites::Color;

use crate::choose_buttons::{choosing_player, is_choosing};
use crate::options::key_config::{KeyConfigDevice, KeyConfigOutcome, KeyConfigState};
use crate::options::menu_sound::MenuSound;
use crate::options::rows::{OfferedRows, OptionRow, OptionsPage, PageRows};
use crate::options::settings::{
    reset_advanced_page, reset_input_page, reset_main_page, reset_team_page, FileAction, OptionSetting, OptionValue,
    StepDirection,
};
use crate::{Fade, OptionScreenDefinition, PadsGoingBack, ScreenFade};

/// The cursor bar's glow: it rises from its dimmest to its brightest and falls back over a cycle
/// of a second at 60 ticks, from the tick the screen opens. Our own rule; the bar never goes
/// dark.
const GLOW_CYCLE_TICKS: u32 = 60;
const DIMMEST_GLOW: u8 = 96;
const BRIGHTEST_GLOW: u8 = u8::MAX;
/// How long what Load or Save did shows at most, in ticks from the one that knows it: two seconds
/// at 60 ticks a second. Our own rule; Ikemen-GO saves and loads from a row with no message.
pub(crate) const MESSAGE_TICKS: u32 = 120;

/// What a Joystick row shows on a host that remaps controls itself, whose pads are always on.
pub const FIXED_JOYSTICK: OptionValue = OptionValue::EnabledOrDisabled(true);

/// Something the options screen asks the host to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OptionsScreenEvent {
    PlaySound(SoundId),
    /// The settings' volumes changed: the host applies them at once.
    VolumesChanged,
    /// The settings' controls may have changed: the host binds them again at once.
    ControlsChanged,
    /// Gamepad Vibration was turned on or off: off, the host stops what rumbles at once.
    VibrationChanged,
    /// Load the saved settings, which the rows then show.
    Load,
    /// Save the settings as they are now. The host says how it went through
    /// [`OptionsScreenState::save_status`].
    Save,
    /// The fade-out has ended: back to the title.
    Finished,
}

/// How a Save went, as the host's storage tells it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SaveStatus {
    /// Not known yet: the settings are on their way to storage.
    Saving,
    /// Storage has kept them: the game starts with them from now on.
    Saved,
    /// Storage refused them or failed to write them. It may still try again, and say Saved
    /// once it has.
    NotSaved,
}

/// What Load or Save did: Load is done at once; Save says it is saving until the host knows
/// whether the settings were kept.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OptionsMessage {
    Loaded,
    Save(SaveStatus),
}

impl OptionsMessage {
    /// Every message, for views that prepare each one.
    pub const ALL: [OptionsMessage; 4] = [
        OptionsMessage::Loaded,
        OptionsMessage::Save(SaveStatus::Saving),
        OptionsMessage::Save(SaveStatus::Saved),
        OptionsMessage::Save(SaveStatus::NotSaved),
    ];

    /// What the box says. Our own short messages, one for each outcome; a failure names the
    /// file the settings go to.
    pub fn text(self) -> &'static str {
        match self {
            OptionsMessage::Loaded => "Options loaded",
            OptionsMessage::Save(SaveStatus::Saving) => "Saving options...",
            OptionsMessage::Save(SaveStatus::Saved) => "Options saved",
            OptionsMessage::Save(SaveStatus::NotSaved) => "Could not save mugen.cfg",
        }
    }
}

/// What shows over the main page and takes the input until it goes.
#[derive(Clone, PartialEq, Debug)]
enum OverMainPage {
    /// A box saying what Load or Save did. It goes once its ticks have run, or on a press. A save
    /// still going on keeps it.
    Message {
        message: OptionsMessage,
        ticks_left: u32,
    },
    /// A page with one column that both players work together, the team or the advanced one, and
    /// its cursor.
    SharedPage {
        page: OptionsPage,
        cursor: usize,
    },
    InputPage(InputPage),
}

/// The input page: a column for each player, worked by that player alone.
#[derive(Clone, PartialEq, Debug, Default)]
struct InputPage {
    /// Each player's cursor.
    cursors: [usize; 2],
    /// The key or joystick configuration, while it shows over the page.
    key_config: Option<KeyConfigState>,
}

/// Everything about the options screen that changes over time, but for the settings, which the
/// game holds.
#[derive(Clone, PartialEq, Debug)]
pub struct OptionsScreenState {
    /// Ticks since the screen opened.
    pub tick: u32,
    /// The main page's cursor.
    main_cursor: usize,
    over_main_page: Option<OverMainPage>,
    file_action: FileAction,
    pub fade: Fade,
    /// The fade as the frame of this tick shows it.
    shown_fade: Fade,
    pub background: BackgroundState,
    /// The motif's `title`, when it is an animation.
    pub title_animation: ElementState,
    /// Whether the host remaps controls itself, as a frontend does: its pads always drive their
    /// players with its own layout, so the Joystick rows can't change. A fact of the host, the
    /// same for the whole run.
    host_remaps_controls: bool,
    /// Which of the rows only some games have the pages have.
    offered: OfferedRows,
}

impl OptionsScreenState {
    /// The screen as it opens: the main page, its first row, fading in. On a host that remaps
    /// controls itself, the input page's Joystick rows can't change.
    pub fn new(
        definition: &OptionScreenDefinition,
        background: &BackgroundDefinition,
        host_remaps_controls: bool,
    ) -> Self {
        Self {
            tick: 0,
            main_cursor: 0,
            over_main_page: None,
            file_action: FileAction::default(),
            fade: Fade::fade_in(definition.fade_in_time),
            shown_fade: Fade::fade_in(definition.fade_in_time),
            background: BackgroundState::new(background),
            title_animation: ElementState::default(),
            host_remaps_controls,
            offered: OfferedRows::default(),
        }
    }

    /// The same screen, before its first tick, for a game that has the rows `offered` says.
    pub fn with_offered_rows(mut self, offered: OfferedRows) -> Self {
        self.offered = offered;
        self
    }

    /// Whether the screen is fading out to the title.
    pub fn is_leaving(&self) -> bool {
        self.fade.is_fading_out()
    }

    /// Whether the key config is asking for an input to bind, which takes every key and pad input
    /// but those that end the asking.
    pub fn is_capturing(&self) -> bool {
        self.key_config().is_some_and(|key_config| key_config.asked().is_some())
    }

    /// How the last Save went: the box Save opened says so while it shows. Once closed, or
    /// showing what Load did, it is left alone.
    pub fn save_status(&mut self, status: SaveStatus) {
        if let Some(OverMainPage::Message {
            message: OptionsMessage::Save(shown),
            ..
        }) = &mut self.over_main_page
        {
            *shown = status;
        }
    }

    /// The page shown, the main page under a message.
    pub fn page(&self) -> OptionsPage {
        match &self.over_main_page {
            Some(OverMainPage::SharedPage { page, .. }) => *page,
            Some(OverMainPage::InputPage(_)) => OptionsPage::Input,
            Some(OverMainPage::Message { .. }) | None => OptionsPage::Main,
        }
    }

    /// The rows of the page shown.
    pub fn rows(&self) -> PageRows {
        self.page().rows(self.offered)
    }

    /// The row under the cursor of the page shown in `column`.
    pub fn row(&self, column: usize) -> OptionRow {
        self.rows().row(self.cursor(column))
    }

    /// What Load or Save did, while its box shows.
    pub fn message(&self) -> Option<OptionsMessage> {
        match self.over_main_page {
            Some(OverMainPage::Message { message, .. }) => Some(message),
            _ => None,
        }
    }

    /// The key or joystick configuration, while it shows in place of the input page.
    pub fn key_config(&self) -> Option<&KeyConfigState> {
        match &self.over_main_page {
            Some(OverMainPage::InputPage(page)) => page.key_config.as_ref(),
            _ => None,
        }
    }

    /// The row under the cursor of the page shown in `column`, by its index among the page's
    /// rows: each player's own on the input page, the page's one cursor elsewhere.
    pub fn cursor(&self, column: usize) -> usize {
        match &self.over_main_page {
            Some(OverMainPage::SharedPage { cursor, .. }) => *cursor,
            Some(OverMainPage::InputPage(page)) => page.cursors[column],
            Some(OverMainPage::Message { .. }) | None => self.main_cursor,
        }
    }

    /// Whether the input page's Joystick Config opens: always, but on a host that remaps controls
    /// itself, where the game can't change the pads' bindings. There the row shows dimmed and
    /// choosing it does nothing, as the Joystick rows it fixes on. Whether a pad is plugged in, or
    /// switched on, doesn't matter: the bindings are the settings', kept for when one is.
    ///
    /// Follows Ikemen-GO, whose Joystick Config is always a row to choose; our own rule for a
    /// remapping host, which Ikemen-GO doesn't have.
    pub fn joystick_config_available(&self) -> bool {
        !self.host_remaps_controls
    }

    /// Whether each player's Joystick row is fixed: the host remaps controls itself, so the pads
    /// are always on. The row reads Enabled, dimmed, and left and right do nothing. What the
    /// settings say of the pads is kept as it is.
    pub fn joystick_fixed(&self) -> bool {
        self.host_remaps_controls
    }

    /// What `row` shows in `column`, when it has a value: the player's own setting on the input
    /// page, the game's elsewhere; Enabled for a fixed Joystick row.
    pub fn value(&self, settings: &GameSettings, column: usize, row: OptionRow) -> Option<OptionValue> {
        match row {
            OptionRow::Setting(OptionSetting::Joystick) if self.joystick_fixed() => Some(FIXED_JOYSTICK),
            OptionRow::Setting(setting) => Some(setting.value(settings, column)),
            OptionRow::OptionsFile => Some(OptionValue::File(self.file_action)),
            _ => None,
        }
    }

    /// Runs one tick, which changes `settings` as the player does.
    ///
    /// The input is the menus': both players' controls, and their fallback. While the
    /// screen fades, in or out, it takes none but what goes back, which only ends the fade
    /// ([`Fade::end_on_back`]). Once the fade-out is over, the tick reports
    /// [`OptionsScreenEvent::Finished`] and does nothing else.
    pub fn tick(
        &mut self,
        definition: &OptionScreenDefinition,
        background: &BackgroundDefinition,
        animations: &AnimationFile,
        input: &TickInput,
        settings: &mut GameSettings,
    ) -> Vec<OptionsScreenEvent> {
        let mut events = Vec::new();
        let is_fading = self.fade.is_fading();
        self.fade.end_on_back(input);
        if self.fade.is_finished() {
            events.push(OptionsScreenEvent::Finished);
            return events;
        }
        if !is_fading {
            Tick {
                state: self,
                definition,
                settings,
                events: &mut events,
            }
            .follow_input(input);
        }
        self.background.step(background, animations);
        if matches!(definition.title.element_type, ElementType::Animation(_)) {
            definition.title.step_animation(animations, &mut self.title_animation);
        }
        self.shown_fade = self.fade;
        self.fade.step();
        self.tick = self.tick.saturating_add(1);
        events
    }

    /// The fade this tick's frame shows. The screen fades in from black and out to black,
    /// whatever the motif's other screens fade through.
    pub fn fade(&self) -> ScreenFade {
        ScreenFade {
            level: self.shown_fade.level(),
            color: Color::BLACK,
        }
    }

    /// How bright the cursor bar is this frame, out of 255: rising evenly from its dimmest to
    /// its brightest over half of a cycle, and falling back over the other half.
    pub fn cursor_glow(&self) -> u8 {
        let half_cycle = GLOW_CYCLE_TICKS / 2;
        let phase = self.tick % GLOW_CYCLE_TICKS;
        let risen = if phase <= half_cycle {
            phase
        } else {
            GLOW_CYCLE_TICKS - phase
        };
        let range = u32::from(BRIGHTEST_GLOW - DIMMEST_GLOW);
        // At most the brightest glow, which a u8 holds.
        (u32::from(DIMMEST_GLOW) + range * risen / half_cycle) as u8
    }
}

/// Whether the input goes back: Esc, the host's back button or any pad's.
fn goes_back(input: &TickInput) -> bool {
    PadsGoingBack::Any.goes_back(input)
}

/// The index `count` rows hold of the row one up from `index`, or one down, wrapping.
pub(crate) fn wrapped(index: usize, count: usize, up: bool) -> usize {
    if up {
        (index + count - 1) % count
    } else {
        (index + 1) % count
    }
}

/// One tick's input being followed: the state, what it reads and what it changes.
struct Tick<'a> {
    state: &'a mut OptionsScreenState,
    definition: &'a OptionScreenDefinition,
    settings: &'a mut GameSettings,
    events: &'a mut Vec<OptionsScreenEvent>,
}

impl Tick<'_> {
    /// Gives the tick's input to what takes it: what shows over the main page, or that page.
    fn follow_input(&mut self, input: &TickInput) {
        match &mut self.state.over_main_page {
            // The box stays while the settings are still being saved, however long that takes.
            // Then its ticks count, and a press closes it and does nothing else, as the box covers
            // the page the press would work. Our own rule, as Ikemen-GO has no such box: the
            // player sees whether the settings were kept, and isn't held up.
            Some(OverMainPage::Message {
                message: OptionsMessage::Save(SaveStatus::Saving),
                ..
            }) => {}
            Some(OverMainPage::Message { ticks_left, .. }) => {
                *ticks_left -= 1;
                if *ticks_left == 0 || input.any_key_pressed() {
                    self.state.over_main_page = None;
                }
            }
            Some(OverMainPage::InputPage(page)) => match &mut page.key_config {
                Some(key_config) => match key_config.tick(input, &mut self.settings.controls) {
                    KeyConfigOutcome::Stays(sound) => {
                        if let Some(sound) = sound {
                            self.sound(sound);
                        }
                    }
                    KeyConfigOutcome::Leaves => self.leave_key_config(),
                },
                None => self.follow_input_page(input),
            },
            Some(OverMainPage::SharedPage { .. }) | None => self.follow_page(input),
        }
    }

    /// The main, team and advanced pages' input: Esc goes back; on the main page F1 opens the
    /// input page; up and down move the cursor; left and right change the row under it; and a
    /// choosing button chooses it. Only one of them is followed on a tick, in that order. The team
    /// and advanced pages have no key of their own: they are reached by their rows, as Ikemen-GO's
    /// pages with no key are.
    fn follow_page(&mut self, input: &TickInput) {
        /// Both players work the page together.
        const BOTH_PLAYERS: usize = 0;
        let up = input.any_pressed(PlayerButton::Up);
        let cursor = self.state.cursor(BOTH_PLAYERS);
        let row = self.state.row(BOTH_PLAYERS);
        if goes_back(input) {
            self.go_back();
        } else if self.state.page() == OptionsPage::Main && input.function_key(FunctionKey::F1).pressed {
            self.choose(BOTH_PLAYERS, OptionRow::InputConfig);
        } else if up || input.any_pressed(PlayerButton::Down) {
            let moved = wrapped(cursor, self.state.rows().count(), up);
            match &mut self.state.over_main_page {
                Some(OverMainPage::SharedPage { cursor, .. }) => *cursor = moved,
                _ => self.state.main_cursor = moved,
            }
            self.sound(MenuSound::Move);
        } else if input.any_pressed(PlayerButton::Left) {
            self.step(BOTH_PLAYERS, row, StepDirection::Down);
        } else if input.any_pressed(PlayerButton::Right) {
            self.step(BOTH_PLAYERS, row, StepDirection::Up);
        } else if choosing_player(input).is_some() {
            self.choose(BOTH_PLAYERS, row);
        }
    }

    /// The input page's input. Esc goes back; F1 and F2 move both players' cursors to Key Config
    /// and Joystick Config and choose them, our own rule; otherwise each player moves their own
    /// cursor and works their own row, player 1 first, until one of them leaves the page.
    fn follow_input_page(&mut self, input: &TickInput) {
        if goes_back(input) {
            self.go_back();
            return;
        }
        for (key, row) in [
            (FunctionKey::F1, OptionRow::KeyConfig),
            (FunctionKey::F2, OptionRow::JoystickConfig),
        ] {
            if input.function_key(key).pressed {
                let index = self.state.rows().iter().position(|input_row| input_row == row);
                if let (Some(page), Some(index)) = (self.input_page(), index) {
                    page.cursors = [index; 2];
                }
                self.choose(0, row);
                return;
            }
        }
        for (player, buttons) in input.players.iter().enumerate() {
            self.follow_player_on_input_page(player, buttons);
        }
    }

    /// The input page, while it takes the input.
    fn input_page(&mut self) -> Option<&mut InputPage> {
        match &mut self.state.over_main_page {
            Some(OverMainPage::InputPage(page)) if page.key_config.is_none() => Some(page),
            _ => None,
        }
    }

    /// One player's input on the input page, if the other hasn't left it: up and down move their
    /// cursor, wrapping; left and right change their row; and a choosing button chooses it. One
    /// of them is followed on a tick, in that order.
    fn follow_player_on_input_page(&mut self, player: usize, buttons: &PlayerInput) {
        let rows = OptionsPage::Input.rows(self.state.offered);
        let Some(page) = self.input_page() else {
            return;
        };
        let cursor = &mut page.cursors[player];
        let row = rows.row(*cursor);
        let up = buttons.was_pressed(PlayerButton::Up);
        if up || buttons.was_pressed(PlayerButton::Down) {
            *cursor = wrapped(*cursor, rows.count(), up);
            self.sound(MenuSound::Move);
        } else if row.has_value() && buttons.was_pressed(PlayerButton::Left) {
            self.step(player, row, StepDirection::Down);
        } else if row.has_value() && buttons.was_pressed(PlayerButton::Right) {
            self.step(player, row, StepDirection::Up);
        } else if is_choosing(buttons) {
            self.choose(player, row);
        }
    }

    /// Left or right on `row`: player `player`'s setting a step along, or what Options File does.
    /// A row that changes plays `cursor.move.snd`, as Ikemen-GO's do; one at its end stays,
    /// silently, as does a fixed Joystick row.
    fn step(&mut self, player: usize, row: OptionRow, direction: StepDirection) {
        let (changed, event) = match row {
            OptionRow::Setting(setting) => (self.change(player, setting, direction), setting.changed_event()),
            OptionRow::OptionsFile => (self.state.file_action.step(direction), None),
            _ => (false, None),
        };
        if changed {
            self.sound(MenuSound::Move);
            self.events.extend(event);
        }
    }

    /// Steps player `player`'s `setting`, but for a fixed pad. Says whether it changed.
    fn change(&mut self, player: usize, setting: OptionSetting, direction: StepDirection) -> bool {
        let fixed = setting == OptionSetting::Joystick && self.state.joystick_fixed();
        !fixed && setting.step(self.settings, player, direction)
    }

    /// What player `player` choosing `row` does. A setting's row does nothing: left and right
    /// change it. The rest play `cursor.done.snd`, as Ikemen-GO's do, but for Return, which goes
    /// back. Each page's Default Values puts its settings back at once, without asking, as
    /// Ikemen-GO's does; the input page's, the choosing player's alone.
    fn choose(&mut self, player: usize, row: OptionRow) {
        match row {
            OptionRow::Setting(_) => {}
            OptionRow::ReturnToTitle | OptionRow::ReturnToMain => self.go_back(),
            OptionRow::InputConfig => {
                self.state.over_main_page = Some(OverMainPage::InputPage(InputPage::default()));
                self.sound(MenuSound::Done);
            }
            OptionRow::TeamConfig => self.open_shared_page(OptionsPage::Team),
            OptionRow::Advanced => self.open_shared_page(OptionsPage::Advanced),
            OptionRow::OptionsFile => {
                let (event, message) = match self.state.file_action {
                    FileAction::Load => (OptionsScreenEvent::Load, OptionsMessage::Loaded),
                    FileAction::Save => (OptionsScreenEvent::Save, OptionsMessage::Save(SaveStatus::Saving)),
                };
                self.events.push(event);
                self.state.over_main_page = Some(OverMainPage::Message {
                    message,
                    ticks_left: MESSAGE_TICKS,
                });
                self.sound(MenuSound::Done);
            }
            OptionRow::MainDefaults => {
                reset_main_page(self.settings);
                self.sound(MenuSound::Done);
            }
            OptionRow::TeamDefaults => {
                reset_team_page(self.settings);
                self.sound(MenuSound::Done);
            }
            OptionRow::AdvancedDefaults => {
                reset_advanced_page(self.settings);
                self.sound(MenuSound::Done);
            }
            OptionRow::InputDefaults => {
                self.sound(MenuSound::Done);
                if !self.state.joystick_fixed() && reset_input_page(self.settings, player) {
                    self.events.push(OptionsScreenEvent::ControlsChanged);
                }
            }
            OptionRow::KeyConfig => self.open_key_config(KeyConfigDevice::Keyboard),
            OptionRow::JoystickConfig => {
                if self.state.joystick_config_available() {
                    self.open_key_config(KeyConfigDevice::Joystick);
                }
            }
        }
    }

    /// Opens `page` at its first row, with `cursor.done.snd`.
    fn open_shared_page(&mut self, page: OptionsPage) {
        self.state.over_main_page = Some(OverMainPage::SharedPage { page, cursor: 0 });
        self.sound(MenuSound::Done);
    }

    /// Leaves the page with `cancel.snd`: to the main page or, from that one, fading out to the
    /// title. Changes not saved stay in the settings for the session.
    fn go_back(&mut self) {
        self.sound(MenuSound::Cancel);
        if self.state.over_main_page.take().is_none() {
            self.state.fade = Fade::fade_out(self.definition.fade_out_time);
        }
    }

    /// Opens the key config for `device` over the input page, with `cursor.done.snd`.
    fn open_key_config(&mut self, device: KeyConfigDevice) {
        if let Some(page) = self.input_page() {
            page.key_config = Some(KeyConfigState::new(device));
        }
        self.sound(MenuSound::Done);
    }

    /// Back to the input page, with `cancel.snd`. The host binds the controls now, as Ikemen-GO
    /// sets them when its key config is left. Our own rule: not also as each asking ends, as a pad
    /// input still held would then press the button it was just bound to.
    fn leave_key_config(&mut self) {
        if let Some(OverMainPage::InputPage(page)) = &mut self.state.over_main_page {
            page.key_config = None;
        }
        self.sound(MenuSound::Cancel);
        self.events.push(OptionsScreenEvent::ControlsChanged);
    }

    /// Plays the motif's sound for `sound`, when it has one.
    fn sound(&mut self, sound: MenuSound) {
        self.events
            .extend(sound.id(self.definition).map(OptionsScreenEvent::PlaySound));
    }
}
