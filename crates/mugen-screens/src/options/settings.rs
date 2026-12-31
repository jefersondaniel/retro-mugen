//! [`OptionSetting`]: a setting of the game the options screen changes. Each is read from and
//! written to the game's settings themselves, as Ikemen-GO's items do with its configuration.

use mugen_config::GameSettings;

use crate::options::state::OptionsScreenEvent;

/// A setting left and right change.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OptionSetting {
    Difficulty,
    Life,
    TimeLimit,
    GameSpeed,
    MasterVolume,
    /// The sound effects' volume.
    SoundVolume,
    /// The music's volume.
    MusicVolume,
    /// Whether an online fight shows the connection's numbers along the bottom of the screen.
    /// This engine's own.
    OnlineStatistics,
    /// Whether a corner of every screen shows the frames drawn in the last second. This engine's
    /// own.
    ShowFps,
    /// Whether a fight's rumbles reach the players' pads. This engine's own; Ikemen-GO has one for
    /// each pad.
    GamepadVibration,
    /// Whether sounds pan to where they come from: `StereoEffects`.
    StereoSound,
    /// A lone player's life against a Simul pair.
    SingleAgainstSimulLife,
    /// Whether a side loses when its person is knocked out, or their computer partner fights on.
    KnockedOutPlayer,
    /// Whether a player's pad drives them.
    Joystick,
}

/// Which way left or right steps a value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StepDirection {
    /// Left.
    Down,
    /// Right.
    Up,
}

/// The numbers a setting steps through, both ends counted.
#[derive(Clone, Copy)]
struct NumberRange {
    least: i32,
    most: i32,
    step: i32,
}

impl NumberRange {
    const fn new(least: i32, most: i32, step: i32) -> Self {
        Self { least, most, step }
    }

    /// Moves `number` one step, and says whether it moved. The end is checked before the step, so
    /// a number past an end, as a file may write, steps back toward the range but not further out,
    /// and one off the steps' grid keeps its offset.
    fn step(self, number: &mut i32, direction: StepDirection) -> bool {
        match direction {
            StepDirection::Up if *number < self.most => *number += self.step,
            StepDirection::Down if *number > self.least => *number -= self.step,
            StepDirection::Up | StepDirection::Down => return false,
        }
        true
    }
}

/// The computer's level, from 1 to 8.
const DIFFICULTIES: NumberRange = NumberRange::new(1, 8, 1);
/// From a tenth of a character's life to three times it, a tenth at a time. Follows Ikemen-GO.
const LIVES: NumberRange = NumberRange::new(10, 300, 10);
/// No limit, then from 0 to 1000 counts of the round timer. Follows Ikemen-GO.
const TIME_LIMITS: NumberRange = NumberRange::new(NO_TIME_LIMIT, 1000, 1);
/// From 9 steps slower to 9 faster.
const GAME_SPEEDS: NumberRange = NumberRange::new(-9, 9, 1);
/// The loudest volume, as loud as the sound was recorded, in the percents `mugen.cfg` writes. One
/// step is a percent. Follows Ikemen-GO for the music and the effects; for the master volume it is
/// our own rule, as Ikemen-GO lets it go to 200.
const FULL_VOLUME: u8 = 100;

/// The time limit that is none.
pub(crate) const NO_TIME_LIMIT: i32 = -1;

/// Moves `volume` a percent, and says whether it moved.
fn step_volume(volume: &mut u8, direction: StepDirection) -> bool {
    let stepped = match direction {
        StepDirection::Up => volume.saturating_add(1).min(FULL_VOLUME),
        StepDirection::Down => volume.saturating_sub(1),
    };
    std::mem::replace(volume, stepped) != stepped
}

/// Puts `switch` off with left and on with right, and says whether it changed.
fn step_switch(switch: &mut bool, direction: StepDirection) -> bool {
    let on = direction == StepDirection::Up;
    std::mem::replace(switch, on) != on
}

impl OptionSetting {
    /// What the setting is in `settings`: player `player`'s own for one each player has.
    pub fn value(self, settings: &GameSettings, player: usize) -> OptionValue {
        let volumes = &settings.volumes;
        match self {
            OptionSetting::Difficulty => OptionValue::Number(settings.difficulty),
            OptionSetting::Life => OptionValue::Percent(settings.life_percent),
            OptionSetting::TimeLimit => OptionValue::TimeLimit(settings.round_time),
            OptionSetting::GameSpeed => OptionValue::Speed(settings.game_speed),
            OptionSetting::MasterVolume => OptionValue::Percent(volumes.master.into()),
            OptionSetting::SoundVolume => OptionValue::Percent(volumes.sound.into()),
            OptionSetting::MusicVolume => OptionValue::Percent(volumes.music.into()),
            OptionSetting::OnlineStatistics => OptionValue::OnOrOff(settings.online_statistics_shown),
            OptionSetting::ShowFps => OptionValue::OnOrOff(settings.frame_rate_shown),
            OptionSetting::GamepadVibration => OptionValue::OnOrOff(settings.gamepad_vibration),
            OptionSetting::StereoSound => OptionValue::OnOrOff(settings.stereo_effects),
            OptionSetting::SingleAgainstSimulLife => OptionValue::Percent(settings.single_against_simul_life),
            OptionSetting::KnockedOutPlayer => OptionValue::YesOrNo(!settings.ai_partner_keeps_fighting),
            OptionSetting::Joystick => OptionValue::EnabledOrDisabled(settings.controls[player].pad_enabled),
        }
    }

    /// Changes the setting in `settings` by a step, and says whether it changed: one at its end
    /// stays.
    pub(crate) fn step(self, settings: &mut GameSettings, player: usize, direction: StepDirection) -> bool {
        match self {
            OptionSetting::Difficulty => DIFFICULTIES.step(&mut settings.difficulty, direction),
            OptionSetting::Life => LIVES.step(&mut settings.life_percent, direction),
            OptionSetting::TimeLimit => TIME_LIMITS.step(&mut settings.round_time, direction),
            OptionSetting::GameSpeed => GAME_SPEEDS.step(&mut settings.game_speed, direction),
            OptionSetting::MasterVolume => step_volume(&mut settings.volumes.master, direction),
            OptionSetting::SoundVolume => step_volume(&mut settings.volumes.sound, direction),
            OptionSetting::MusicVolume => step_volume(&mut settings.volumes.music, direction),
            OptionSetting::OnlineStatistics => step_switch(&mut settings.online_statistics_shown, direction),
            OptionSetting::ShowFps => step_switch(&mut settings.frame_rate_shown, direction),
            OptionSetting::GamepadVibration => step_switch(&mut settings.gamepad_vibration, direction),
            OptionSetting::StereoSound => step_switch(&mut settings.stereo_effects, direction),
            OptionSetting::SingleAgainstSimulLife => LIVES.step(&mut settings.single_against_simul_life, direction),
            OptionSetting::KnockedOutPlayer => step_switch(&mut settings.ai_partner_keeps_fighting, direction),
            OptionSetting::Joystick => step_switch(&mut settings.controls[player].pad_enabled, direction),
        }
    }

    /// Every value it steps through, from the lowest up.
    pub(crate) fn every_value(self) -> Vec<OptionValue> {
        const ANY_PLAYER: usize = 0;
        let mut settings = GameSettings::UNWRITTEN;
        while self.step(&mut settings, ANY_PLAYER, StepDirection::Down) {}
        let mut values = vec![self.value(&settings, ANY_PLAYER)];
        while self.step(&mut settings, ANY_PLAYER, StepDirection::Up) {
            values.push(self.value(&settings, ANY_PLAYER));
        }
        values
    }

    /// What the host must hear of at once when the setting changes.
    pub(crate) fn changed_event(self) -> Option<OptionsScreenEvent> {
        match self {
            OptionSetting::MasterVolume | OptionSetting::SoundVolume | OptionSetting::MusicVolume => {
                Some(OptionsScreenEvent::VolumesChanged)
            }
            OptionSetting::Joystick => Some(OptionsScreenEvent::ControlsChanged),
            OptionSetting::GamepadVibration => Some(OptionsScreenEvent::VibrationChanged),
            // The game reads these where it needs them: each frame, or as a sound starts or pans.
            OptionSetting::Difficulty
            | OptionSetting::Life
            | OptionSetting::TimeLimit
            | OptionSetting::GameSpeed
            | OptionSetting::OnlineStatistics
            | OptionSetting::ShowFps
            | OptionSetting::StereoSound
            | OptionSetting::SingleAgainstSimulLife
            | OptionSetting::KnockedOutPlayer => None,
        }
    }

    /// What its row says on its left: Ikemen-GO's words where it has the row, our own otherwise.
    pub(crate) fn label(self) -> &'static str {
        match self {
            OptionSetting::Difficulty => "Difficulty Level",
            OptionSetting::Life => "Life",
            OptionSetting::TimeLimit => "Time Limit",
            OptionSetting::GameSpeed => "Game Speed",
            OptionSetting::MasterVolume => "Master Volume",
            OptionSetting::SoundVolume => "SFX Volume",
            OptionSetting::MusicVolume => "BGM Volume",
            OptionSetting::OnlineStatistics => "Online Statistics",
            OptionSetting::ShowFps => "Show FPS",
            OptionSetting::GamepadVibration => "Gamepad Vibration",
            OptionSetting::StereoSound => "Stereo Sound",
            OptionSetting::SingleAgainstSimulLife => "Single VS Team Life",
            OptionSetting::KnockedOutPlayer => "Player KOed Lose",
            OptionSetting::Joystick => "Joystick",
        }
    }
}

/// The main page's "Default Values": the difficulty, life, time and speed of a `mugen.cfg` that
/// writes none, which are the stock file's too. The volumes stay as they are, and so do the other
/// pages' settings.
pub(crate) fn reset_main_page(settings: &mut GameSettings) {
    let unwritten = GameSettings::UNWRITTEN;
    settings.difficulty = unwritten.difficulty;
    settings.life_percent = unwritten.life_percent;
    settings.round_time = unwritten.round_time;
    settings.game_speed = unwritten.game_speed;
}

/// The advanced page's "Default Values": Online Statistics and Show FPS off, Gamepad Vibration on,
/// and `StereoEffects` of a `mugen.cfg` that writes none, on.
pub(crate) fn reset_advanced_page(settings: &mut GameSettings) {
    let unwritten = GameSettings::UNWRITTEN;
    settings.online_statistics_shown = unwritten.online_statistics_shown;
    settings.frame_rate_shown = unwritten.frame_rate_shown;
    settings.gamepad_vibration = unwritten.gamepad_vibration;
    settings.stereo_effects = unwritten.stereo_effects;
}

/// The team page's "Default Values": `Team.1VS2Life` and `Team.LoseOnKO` of a `mugen.cfg` that
/// writes none.
pub(crate) fn reset_team_page(settings: &mut GameSettings) {
    let unwritten = GameSettings::UNWRITTEN;
    settings.single_against_simul_life = unwritten.single_against_simul_life;
    settings.ai_partner_keeps_fighting = unwritten.ai_partner_keeps_fighting;
}

/// The input page's "Default Values" for player `player`: their pad as a `mugen.cfg` leaves it, on.
/// Says whether that changed it. The keys and the pads' buttons have a Default of their own, in the
/// key and joystick configuration.
pub(crate) fn reset_input_page(settings: &mut GameSettings, player: usize) -> bool {
    let unwritten = GameSettings::UNWRITTEN.controls[player].pad_enabled;
    std::mem::replace(&mut settings.controls[player].pad_enabled, unwritten) != unwritten
}

/// What choosing the main page's Options File does. Left shows Load there, and right Save.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum FileAction {
    #[default]
    Load,
    Save,
}

impl FileAction {
    pub(crate) const ALL: [FileAction; 2] = [FileAction::Load, FileAction::Save];

    /// Turns to the action left or right shows, and says whether it changed.
    pub(crate) fn step(&mut self, direction: StepDirection) -> bool {
        let shown = match direction {
            StepDirection::Down => FileAction::Load,
            StepDirection::Up => FileAction::Save,
        };
        std::mem::replace(self, shown) != shown
    }
}

/// What a row says on its right, written as it is shown, as Ikemen-GO writes it. Kept as a value so
/// that a view can tell when it changes without writing it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OptionValue {
    Number(i32),
    Percent(i32),
    /// Counts of the round timer, or -1 for no limit.
    TimeLimit(i32),
    /// Steps faster than the configured speed, or slower under 0.
    Speed(i32),
    YesOrNo(bool),
    OnOrOff(bool),
    EnabledOrDisabled(bool),
    File(FileAction),
}

impl std::fmt::Display for OptionValue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        match *self {
            OptionValue::TimeLimit(NO_TIME_LIMIT) => formatter.write_str("None"),
            OptionValue::Number(number) | OptionValue::TimeLimit(number) => write!(formatter, "{number}"),
            OptionValue::Percent(percent) => write!(formatter, "{percent}%"),
            OptionValue::Speed(0) => formatter.write_str("Normal"),
            OptionValue::Speed(slower @ ..0) => write!(formatter, "Slow {}", -slower),
            OptionValue::Speed(faster) => write!(formatter, "Fast {faster}"),
            OptionValue::YesOrNo(yes) => formatter.write_str(if yes { "Yes" } else { "No" }),
            OptionValue::OnOrOff(on) => formatter.write_str(if on { "On" } else { "Off" }),
            OptionValue::EnabledOrDisabled(enabled) => {
                formatter.write_str(if enabled { "Enabled" } else { "Disabled" })
            }
            OptionValue::File(FileAction::Load) => formatter.write_str("Load"),
            OptionValue::File(FileAction::Save) => formatter.write_str("Save"),
        }
    }
}
