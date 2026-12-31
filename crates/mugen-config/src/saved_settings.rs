//! The saved settings: [`GameSettings`] as text a person can read, in `mugen.cfg`'s sections and
//! keys, read back over `mugen.cfg`'s.

use std::fmt::{self, Display, Write};

use mugen_input::{ButtonBindings, PlayerButton};
use mugen_text::{TextFile, ValueSource};

use crate::player_controls::PLAYER_KEYS;
use crate::stereo::EFFECTS_KEY;
use crate::GameSettings;

/// The version of the format [`GameSettings::saved_text`] writes. Text with a version this game
/// doesn't know, or none, isn't read, so a later format can change what the keys mean.
pub const SAVED_SETTINGS_VERSION: i32 = 3;
/// The second version, written while `mugen.cfg`'s `Pn.Joystick.type` was read: unless the
/// player changed it, its pad switch is the file's, and a game that ships 0 saved its pads off.
/// Its pad switches are left out when read, so the pads are on; everything else it saves is read
/// as in version 3.
const FILE_PAD_SWITCH_VERSION: i32 = 2;
/// The first version, whose pad bindings were saved with an earlier default layout (C on the
/// right trigger, Z on the right shoulder, Start on Start). Its pad bindings are left out when
/// read, so the pads take the current default, and so are its pad switches, as in version 2.
const FIRST_LAYOUT_VERSION: i32 = 1;

/// The first line of the saved text.
const HEADER: &str = "; Settings saved by the game. Edit with care.";
/// Where the version is written.
const VERSION_SECTION: &str = "Settings";
const VERSION_KEY: &str = "Version";

/// How a switch is written: `mugen.cfg`'s 1 for on, 0 for off.
const ON: i32 = 1;
const OFF: i32 = 0;

/// Why saved text wasn't read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SavedSettingsError {
    /// It has no `[Settings] Version`.
    NoVersion,
    /// It was written in a format this game doesn't know.
    UnknownVersion(i32),
}

impl Display for SavedSettingsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SavedSettingsError::NoVersion => write!(formatter, "the saved settings give no version"),
            SavedSettingsError::UnknownVersion(version) => write!(
                formatter,
                "the saved settings are in version {version}, not {SAVED_SETTINGS_VERSION}"
            ),
        }
    }
}

impl std::error::Error for SavedSettingsError {}

impl GameSettings {
    /// These settings as text, every one of them written but `[Sound] Sound`, which the options
    /// screen doesn't change:
    /// - `[Settings] Version`, then `[Options]`, `[Sound]` and `[Input]` with `mugen.cfg`'s keys
    ///   and numbers, and this engine's own `[Input] GamepadVibration`;
    /// - `[P1 Keys]`, `[P2 Keys]`, `[P1 Joystick]` and `[P2 Joystick]`, each button under its
    ///   `mugen.cfg` name with the name of its key or pad input, or nothing when it is unbound;
    /// - `[Video] ShowFPS`, and `[Online] NoticeAccepted` and `ShowStatistics`, this engine's own.
    pub fn saved_text(&self) -> String {
        let mut text = SavedText::default();
        text.line(HEADER);
        text.section(VERSION_SECTION);
        text.entry(VERSION_KEY, SAVED_SETTINGS_VERSION);
        text.section("Options");
        text.entry("Difficulty", self.difficulty);
        text.entry("Life", self.life_percent);
        text.entry("Time", self.round_time);
        text.entry("GameSpeed", self.game_speed);
        text.entry("Team.1VS2Life", self.single_against_simul_life);
        // On when the side loses with its person, as `mugen.cfg` reads it.
        text.entry("Team.LoseOnKO", switch(!self.ai_partner_keeps_fighting));
        text.section("Sound");
        text.entry("MasterVolume", self.volumes.master);
        text.entry("WavVolume", self.volumes.sound);
        text.entry("BGMVolume", self.volumes.music);
        text.entry(EFFECTS_KEY, switch(self.stereo_effects));
        text.section("Input");
        for (names, controls) in PLAYER_KEYS.iter().zip(&self.controls) {
            text.entry(names.use_keyboard, switch(controls.keyboard_enabled));
        }
        for (names, controls) in PLAYER_KEYS.iter().zip(&self.controls) {
            text.entry(names.pad_type, switch(controls.pad_enabled));
        }
        text.entry("GamepadVibration", switch(self.gamepad_vibration));
        for (names, controls) in PLAYER_KEYS.iter().zip(&self.controls) {
            text.bindings(names.keys_section, &controls.keys, |key| key.name());
        }
        for (names, controls) in PLAYER_KEYS.iter().zip(&self.controls) {
            text.bindings(names.pad_section, &controls.pad, |input| input.name());
        }
        text.section("Video");
        text.entry("ShowFPS", switch(self.frame_rate_shown));
        text.section("Online");
        text.entry("NoticeAccepted", switch(self.online_notice_accepted));
        text.entry("ShowStatistics", switch(self.online_statistics_shown));
        text.0
    }

    /// The settings `text` saves, with each one it doesn't write kept from these, read and kept
    /// in range as `mugen.cfg` is ([`GameSettings::read_over`]). Text without this format's
    /// version is not read.
    pub fn read_saved(&self, text: &str) -> Result<GameSettings, SavedSettingsError> {
        let file = TextFile::parse(text);
        match file.section_or_empty(VERSION_SECTION).integer(VERSION_KEY) {
            Some(SAVED_SETTINGS_VERSION) => Ok(self.read_over(&file)),
            Some(FILE_PAD_SWITCH_VERSION) => {
                let mut settings = self.read_over(&file);
                for (controls, base) in settings.controls.iter_mut().zip(&self.controls) {
                    controls.pad_enabled = base.pad_enabled;
                }
                Ok(settings)
            }
            Some(FIRST_LAYOUT_VERSION) => {
                let mut settings = self.read_over(&file);
                for (controls, base) in settings.controls.iter_mut().zip(&self.controls) {
                    controls.pad = base.pad;
                    controls.pad_enabled = base.pad_enabled;
                }
                Ok(settings)
            }
            Some(version) => Err(SavedSettingsError::UnknownVersion(version)),
            None => Err(SavedSettingsError::NoVersion),
        }
    }
}

/// How a switch is written.
fn switch(on: bool) -> i32 {
    if on {
        ON
    } else {
        OFF
    }
}

/// The saved text, as it is written.
#[derive(Default)]
struct SavedText(String);

impl SavedText {
    fn line(&mut self, line: &str) {
        self.0.push_str(line);
        self.0.push('\n');
    }

    /// Starts `[name]`, after a blank line.
    fn section(&mut self, name: &str) {
        let _ = write!(self.0, "\n[{name}]\n");
    }

    fn entry(&mut self, key: &str, value: impl Display) {
        let _ = writeln!(self.0, "{key} = {value}");
    }

    /// A section with each button's binding, by name.
    fn bindings<T: Copy>(&mut self, section: &str, bindings: &ButtonBindings<T>, name: impl Fn(T) -> &'static str) {
        self.section(section);
        for button in PlayerButton::ALL {
            let value = bindings.input(button).map_or("", &name);
            self.entry(button.config_name(), value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, PlayerControls, Volumes, DEFAULT_KEYS};
    use mugen_input::{KeyCode, PadInput};

    /// The stock `mugen.cfg`'s options, sound and keys.
    const STOCK_CONFIG: &str = "[Options]\nDifficulty = 4\nLife = 100\nTime = 99\nGameSpeed = 0\n\
        Team.1VS2Life = 150\nTeam.LoseOnKO = 0\n[Sound]\nMasterVolume = 100\nWavVolume = 80\nBGMVolume = 75\n\
        [Input]\nP1.UseKeyboard = 1\nP2.UseKeyboard = 1\nP1.Joystick.type = 1\nP2.Joystick.type = 1\n\
        [P1 Keys]\nJump = 273\nCrouch = 274\nLeft = 276\nRight = 275\nA = 44\nB = 46\nC = 47\n\
        X = 108\nY = 59\nZ = 39\nStart = 13\n\
        [P2 Keys]\nJump = 119\nCrouch = 115\nLeft = 97\nRight = 100\nA = 102\nB = 103\nC = 104\n\
        X = 114\nY = 116\nZ = 121\nStart = 117\n";

    fn stock() -> GameSettings {
        GameSettings::from_config(&Config::from_text(&TextFile::parse(STOCK_CONFIG)))
    }

    /// Settings that differ from the stock file's in every way that can be saved.
    fn changed() -> GameSettings {
        let mut controls = [PlayerControls::UNWRITTEN; 2];
        controls[0].keys = DEFAULT_KEYS[1];
        controls[0].keys.bind(PlayerButton::Z, None);
        controls[0].pad.bind(PlayerButton::A, Some(PadInput::LeftStickDown));
        controls[0].pad.bind(PlayerButton::Start, None);
        controls[0].pad_enabled = false;
        controls[1].keys.bind(PlayerButton::Start, Some(KeyCode::Space));
        controls[1].keyboard_enabled = false;
        GameSettings {
            difficulty: 8,
            life_percent: 300,
            round_time: -1,
            game_speed: -9,
            volumes: Volumes {
                enabled: true,
                master: 0,
                sound: 55,
                music: 100,
            },
            single_against_simul_life: 200,
            ai_partner_keeps_fighting: true,
            controls,
            online_notice_accepted: true,
            online_statistics_shown: true,
            frame_rate_shown: true,
            gamepad_vibration: false,
            stereo_effects: false,
        }
    }

    #[test]
    fn writes_the_stock_settings_readably() {
        let text = stock().saved_text();
        assert_eq!(
            text,
            "; Settings saved by the game. Edit with care.

[Settings]
Version = 3

[Options]
Difficulty = 4
Life = 100
Time = 99
GameSpeed = 0
Team.1VS2Life = 150
Team.LoseOnKO = 0

[Sound]
MasterVolume = 100
WavVolume = 80
BGMVolume = 75
StereoEffects = 1

[Input]
P1.UseKeyboard = 1
P2.UseKeyboard = 1
P1.Joystick.type = 1
P2.Joystick.type = 1
GamepadVibration = 1

[P1 Keys]
Jump = ArrowUp
Crouch = ArrowDown
Left = ArrowLeft
Right = ArrowRight
A = Comma
B = Period
C = Slash
X = KeyL
Y = Semicolon
Z = Quote
Start = Enter

[P2 Keys]
Jump = KeyW
Crouch = KeyS
Left = KeyA
Right = KeyD
A = KeyF
B = KeyG
C = KeyH
X = KeyR
Y = KeyT
Z = KeyY
Start = KeyU

[P1 Joystick]
Jump = DpadUp
Crouch = DpadDown
Left = DpadLeft
Right = DpadRight
A = South
B = East
C = RightShoulder
X = West
Y = North
Z = LeftShoulder
Start = Select

[P2 Joystick]
Jump = DpadUp
Crouch = DpadDown
Left = DpadLeft
Right = DpadRight
A = South
B = East
C = RightShoulder
X = West
Y = North
Z = LeftShoulder
Start = Select

[Video]
ShowFPS = 0

[Online]
NoticeAccepted = 0
ShowStatistics = 0
"
        );
    }

    #[test]
    fn what_is_written_reads_back_the_same() {
        for settings in [stock(), changed(), GameSettings::UNWRITTEN] {
            let text = settings.saved_text();
            assert_eq!(stock().read_saved(&text), Ok(settings.clone()));
            assert_eq!(GameSettings::UNWRITTEN.read_saved(&text), Ok(settings.clone()));
            assert_eq!(changed().read_saved(&text), Ok(settings.clone()));
        }
    }

    #[test]
    fn unbound_buttons_are_written_blank_and_stay_unbound() {
        let text = changed().saved_text();
        assert!(text.contains("[P1 Keys]\nJump = KeyW\n"));
        assert!(text.contains("Z = \nStart = KeyU\n"), "{text}");
        let read = stock().read_saved(&text).unwrap();
        assert_eq!(read.controls[0].keys.input(PlayerButton::Z), None);
        assert_eq!(read.controls[0].pad.input(PlayerButton::Start), None);
        assert_eq!(
            read.controls[1].keys.input(PlayerButton::Up),
            None,
            "unbound in the saved text"
        );
    }

    #[test]
    fn what_a_partial_text_leaves_out_keeps_the_files_values() {
        let read = stock()
            .read_saved("[Settings]\nVersion = 3\n[Options]\nDifficulty = 6\n[Sound]\nWavVolume = 10\n[P2 Keys]\nStart = Space\n")
            .unwrap();
        let mut expected = stock();
        expected.difficulty = 6;
        expected.volumes.sound = 10;
        expected.controls[1]
            .keys
            .bind(PlayerButton::Start, Some(KeyCode::Space));
        assert_eq!(read, expected);
        assert_eq!(stock().read_saved("[Settings]\nVersion = 3\n"), Ok(stock()));
    }

    /// Settings an earlier release saved, in the version of now, without the switches added since:
    /// each takes its default, `StereoEffects` the file's.
    #[test]
    fn text_saved_before_a_switch_was_added_reads_with_its_default() {
        let without = |text: String| -> String {
            let added = ["StereoEffects", "GamepadVibration", "ShowFPS", "[Video]"];
            let kept = text
                .lines()
                .filter(|line| !added.iter().any(|key| line.starts_with(key)));
            kept.flat_map(|line| [line, "\n"]).collect()
        };
        let earlier = without(changed().saved_text());
        assert!(!earlier.contains("ShowFPS"), "{earlier}");
        let mut expected = changed();
        expected.frame_rate_shown = false;
        expected.gamepad_vibration = true;
        for effects in [true, false] {
            let mut file = stock();
            file.stereo_effects = effects;
            expected.stereo_effects = effects;
            assert_eq!(file.read_saved(&earlier), Ok(expected.clone()));
        }
    }

    #[test]
    fn the_first_version_keeps_everything_but_its_pad_bindings_and_switches() {
        let read = stock()
            .read_saved(
                "[Settings]\nVersion = 1\n[Options]\nLife = 120\n[Input]\nP2.Joystick.type = 0\n\
                 [P1 Keys]\nA = KeyZ\n[P1 Joystick]\nC = RightTrigger\nZ = RightShoulder\nStart = Start\n",
            )
            .unwrap();
        let mut expected = stock();
        expected.life_percent = 120;
        expected.controls[0].keys.bind(PlayerButton::A, Some(KeyCode::KeyZ));
        assert_eq!(read, expected, "the pads keep today's default layout, and stay on");
    }

    #[test]
    fn the_second_version_keeps_everything_but_its_pad_switches() {
        let read = stock()
            .read_saved(
                "[Settings]\nVersion = 2\n[Options]\nLife = 120\n[Input]\nP1.UseKeyboard = 0\n\
                 P1.Joystick.type = 0\nP2.Joystick.type = 0\n[P1 Joystick]\nA = North\n",
            )
            .unwrap();
        let mut expected = stock();
        expected.life_percent = 120;
        expected.controls[0].keyboard_enabled = false;
        expected.controls[0].pad.bind(PlayerButton::A, Some(PadInput::North));
        assert_eq!(
            read, expected,
            "the pads stay on, as the file's switch may be what was saved"
        );
    }

    #[test]
    fn a_pad_switched_off_on_the_options_screen_stays_off() {
        let mut settings = stock();
        settings.controls[1].pad_enabled = false;
        let read = stock().read_saved(&settings.saved_text()).unwrap();
        assert!(read.controls[0].pad_enabled);
        assert!(!read.controls[1].pad_enabled);
    }

    #[test]
    fn text_in_another_format_is_not_read() {
        assert_eq!(
            stock().read_saved("[Settings]\nVersion = 4\n[Options]\nDifficulty = 6\n"),
            Err(SavedSettingsError::UnknownVersion(4))
        );
        assert_eq!(
            stock().read_saved("[Options]\nDifficulty = 6\n"),
            Err(SavedSettingsError::NoVersion)
        );
        assert_eq!(stock().read_saved(""), Err(SavedSettingsError::NoVersion));
        assert_eq!(
            stock().read_saved("[Settings]\nVersion = new\n"),
            Err(SavedSettingsError::NoVersion)
        );
    }

    #[test]
    fn values_out_of_range_or_unreadable_read_as_in_mugen_cfg() {
        let odd = "[Options]\nDifficulty = 12\nLife = lots\nTime =\nGameSpeed = -20\nTeam.1VS2Life = 175%\n\
                   Team.LoseOnKO = 5\n[Sound]\nMasterVolume = 150\nWavVolume = -5\nBGMVolume = loud\n\
                   [Input]\nP1.UseKeyboard = 0\nP2.Joystick.type = 0\n[P1 Keys]\nA = NoSuchKey\nB = 0\n\
                   [P1 Joystick]\nA = NoSuchInput\nB = 0\n";
        let saved = stock()
            .read_saved(&format!("[Settings]\nVersion = {SAVED_SETTINGS_VERSION}\n{odd}"))
            .unwrap();
        assert_eq!(
            saved,
            stock().read_over(&TextFile::parse(odd)),
            "as mugen.cfg reads them"
        );
        let mut expected = stock();
        expected.difficulty = 8;
        expected.game_speed = -9;
        expected.single_against_simul_life = 175;
        expected.ai_partner_keeps_fighting = false;
        expected.volumes.master = 100;
        expected.volumes.sound = 0;
        expected.controls[0].keyboard_enabled = false;
        expected.controls[1].pad_enabled = false;
        expected.controls[0].keys.bind(PlayerButton::A, None);
        expected.controls[0].keys.bind(PlayerButton::B, None);
        expected.controls[0].pad.bind(PlayerButton::B, None);
        assert_eq!(
            saved, expected,
            "Life and Time with no number, BGMVolume too, keep the file's; an unknown pad input takes the default"
        );
        let lose_on_knock_out = |value: &str| {
            stock()
                .read_saved(&format!(
                    "[Settings]\nVersion = 3\n[Options]\nTeam.LoseOnKO = {value}\n"
                ))
                .unwrap()
                .ai_partner_keeps_fighting
        };
        assert!(lose_on_knock_out("0"));
        assert!(!lose_on_knock_out("1"));
        assert!(lose_on_knock_out(""), "blank keeps the file's 0");
        assert!(lose_on_knock_out("maybe"), "so does a value with no number");
    }

    #[test]
    fn errors_say_why() {
        assert_eq!(
            SavedSettingsError::UnknownVersion(4).to_string(),
            "the saved settings are in version 4, not 3"
        );
        assert_eq!(
            SavedSettingsError::NoVersion.to_string(),
            "the saved settings give no version"
        );
    }
}
