//! [`GameSettings`]: what the options screen changes, while the game runs.

use mugen_text::{TextFile, ValueSource};

use crate::ai_ramp::{DEFAULT_DIFFICULTY, EASIEST_LEVEL, HARDEST_LEVEL};
use crate::{Config, PlayerControls, Stereo, Volumes, MINIMUM_TICKS_PER_SECOND};

/// `[Options] Life` when it isn't given: a character's own life.
const DEFAULT_LIFE_PERCENT: i32 = 100;
/// `[Options] Time` when it isn't given.
const DEFAULT_ROUND_TIME: i32 = 99;
/// `[Options] GameSpeed` when it isn't given: fights run at the configured ticks per second.
const DEFAULT_GAME_SPEED: i32 = 0;
/// What `[Options] GameSpeed` is kept between: the slowest and fastest the options screen offers.
/// A value outside them is brought back in.
const SLOWEST_GAME_SPEED: i32 = -9;
const FASTEST_GAME_SPEED: i32 = 9;
/// How many more ticks a second a fight runs at for each step of `[Options] GameSpeed` above 0,
/// and fewer for each below. Follows Ikemen-GO.
const TICKS_PER_SECOND_PER_GAME_SPEED_STEP: i32 = 5;
/// `[Options] Team.1VS2Life` when it isn't given: the stock `mugen.cfg`'s.
const DEFAULT_SINGLE_AGAINST_SIMUL_LIFE: i32 = 150;
/// `[Options] Team.LoseOnKO`'s value with which a computer partner fights on once its person is
/// knocked out, the side losing only when every member is down. Any other value makes the side
/// lose as soon as its person falls. Follows Ikemen-GO's `LoseOnKO`.
const PARTNER_FIGHTS_ON: i32 = 0;
/// Whether a computer partner fights on when `Team.LoseOnKO` isn't written: it doesn't, the side
/// loses with its person, as Ikemen-GO's `LoseOnKO` is on unless it is switched off.
const PARTNER_FIGHTS_ON_WHEN_UNWRITTEN: bool = false;
/// `[Online] NoticeAccepted`'s value for a notice not yet accepted. Any other is accepted.
const NOTICE_NOT_ACCEPTED: i32 = 0;
/// The value of this engine's own switches that is off: `[Online] ShowStatistics`,
/// `[Video] ShowFPS` and `[Input] GamepadVibration`. Any other is on.
const SWITCHED_OFF: i32 = 0;

/// What the options screen changes: how the computer plays, how long and with how much life
/// rounds are fought, how fast fights run, how loud the game is, what each player plays with, and
/// what is shown, felt and heard beside the fight. It starts from `mugen.cfg`'s values
/// ([`GameSettings::from_config`]); the game holds it and reads it in place of the configuration,
/// which stays as the file was.
#[derive(Clone, PartialEq, Debug)]
pub struct GameSettings {
    /// `[Options] Difficulty`: the level the computer plays at, from 1 to 8.
    pub difficulty: i32,
    /// `[Options] Life`: each player's life, in percent of its character's.
    pub life_percent: i32,
    /// `[Options] Time`: how long a round lasts, in counts of its timer. -1 is no limit.
    pub round_time: i32,
    /// `[Options] GameSpeed`: how much slower or faster than `[Config] GameSpeed` fights run,
    /// from -9 to 9. 0 is the configured speed.
    pub game_speed: i32,
    /// `[Sound]`'s volumes.
    pub volumes: Volumes,
    /// `[Options] Team.1VS2Life`: what a lone player's life is worth against a side of two, in
    /// percent.
    pub single_against_simul_life: i32,
    /// `[Options] Team.LoseOnKO`: whether a computer partner of a person keeps its side in the
    /// round when the person falls. It does with 0; with any other value, or none written, the
    /// side loses with its person.
    pub ai_partner_keeps_fighting: bool,
    /// Each player's keys and pad inputs, and whether their keyboard and pad are on.
    pub controls: [PlayerControls; 2],
    /// `[Online] NoticeAccepted` other than 0: the player was told, once, that an opponent online
    /// can see their public address, and went on. Not a key of 1.1's.
    pub online_notice_accepted: bool,
    /// `[Online] ShowStatistics` other than 0: an online fight shows the connection's and
    /// rollback's numbers along the bottom of the screen. Off unless the player turns it on in
    /// the options. Not a key of 1.1's.
    pub online_statistics_shown: bool,
    /// `[Video] ShowFPS` other than 0: a corner of every screen shows how many frames were drawn
    /// in the last second. Off unless the player turns it on in the options. Not a key of 1.1's.
    pub frame_rate_shown: bool,
    /// `[Input] GamepadVibration` other than 0: a fight's rumbles reach the players' pads. On
    /// unless the player turns it off in the options. Not a key of 1.1's.
    pub gamepad_vibration: bool,
    /// `[Sound] StereoEffects`: sounds pan to where they come from. With 0 every sound plays in
    /// the middle.
    pub stereo_effects: bool,
}

impl GameSettings {
    /// The settings of a `mugen.cfg` that writes none.
    pub const UNWRITTEN: GameSettings = GameSettings {
        difficulty: DEFAULT_DIFFICULTY,
        life_percent: DEFAULT_LIFE_PERCENT,
        round_time: DEFAULT_ROUND_TIME,
        game_speed: DEFAULT_GAME_SPEED,
        volumes: Volumes::UNWRITTEN,
        single_against_simul_life: DEFAULT_SINGLE_AGAINST_SIMUL_LIFE,
        ai_partner_keeps_fighting: PARTNER_FIGHTS_ON_WHEN_UNWRITTEN,
        controls: PlayerControls::STOCK,
        online_notice_accepted: false,
        online_statistics_shown: false,
        frame_rate_shown: false,
        gamepad_vibration: true,
        stereo_effects: Stereo::UNWRITTEN.effects,
    };

    /// The settings `file` writes, in `mugen.cfg`'s sections and keys, with each one it doesn't
    /// write kept from these. `mugen.cfg` is read over [`GameSettings::UNWRITTEN`], saved
    /// settings over `mugen.cfg`'s; both are read and kept in range the same way:
    /// - `[Options]`: `Difficulty` from 1 to 8 and `GameSpeed` from -9 to 9; `Life`, `Time` and
    ///   `Team.1VS2Life` as written; `Team.LoseOnKO` decides whether a computer partner keeps
    ///   fighting;
    /// - `[Sound]`: the volumes, each held within 0 to 100, and `StereoEffects`;
    /// - `[Input]` and the players' key and pad sections: see [`PlayerControls::read_over`].
    ///
    /// A number written blank (`Life =`) or with no number in it (`Life = lots`) keeps the value
    /// from these, as an unwritten one does: Ikemen-GO's configuration keeps its value for an
    /// empty or unreadable one. A number followed by other letters reads as that number.
    pub fn read_over(&self, file: &TextFile) -> GameSettings {
        let options = file.section_or_empty("Options");
        let sound = file.section_or_empty("Sound");
        let online = file.section_or_empty("Online");
        let own_switch = |section: &str, key: &str, unwritten: bool| {
            let written = file.section_or_empty(section).integer(key);
            written.map_or(unwritten, |value| value != SWITCHED_OFF)
        };
        GameSettings {
            difficulty: options
                .integer("Difficulty")
                .unwrap_or(self.difficulty)
                .clamp(EASIEST_LEVEL, HARDEST_LEVEL),
            life_percent: options.integer("Life").unwrap_or(self.life_percent),
            round_time: options.integer("Time").unwrap_or(self.round_time),
            game_speed: options
                .integer("GameSpeed")
                .unwrap_or(self.game_speed)
                .clamp(SLOWEST_GAME_SPEED, FASTEST_GAME_SPEED),
            volumes: self.volumes.read_over(sound),
            single_against_simul_life: options
                .integer("Team.1VS2Life")
                .unwrap_or(self.single_against_simul_life),
            ai_partner_keeps_fighting: options
                .integer("Team.LoseOnKO")
                .map_or(self.ai_partner_keeps_fighting, |value| value == PARTNER_FIGHTS_ON),
            controls: PlayerControls::read_over(&self.controls, file),
            online_notice_accepted: online
                .integer("NoticeAccepted")
                .map_or(self.online_notice_accepted, |value| value != NOTICE_NOT_ACCEPTED),
            online_statistics_shown: own_switch("Online", "ShowStatistics", self.online_statistics_shown),
            frame_rate_shown: own_switch("Video", "ShowFPS", self.frame_rate_shown),
            gamepad_vibration: own_switch("Input", "GamepadVibration", self.gamepad_vibration),
            stereo_effects: Stereo::read_effects(sound, self.stereo_effects),
        }
    }

    /// How many ticks a second fights run at: `config`'s `[Config] GameSpeed`, 5 more for each
    /// step of game speed above 0 and 5 fewer for each below, and never fewer than
    /// [`MINIMUM_TICKS_PER_SECOND`]. Every other screen runs at 60.
    pub fn fight_ticks_per_second(&self, config: &Config) -> u32 {
        let ticks_per_second = config
            .ticks_per_second
            .saturating_add(TICKS_PER_SECOND_PER_GAME_SPEED_STEP.saturating_mul(self.game_speed));
        ticks_per_second.max(MINIMUM_TICKS_PER_SECOND as i32) as u32
    }

    /// How sounds are panned now: as `config` says, but for `StereoEffects`, which is the
    /// settings'.
    pub fn stereo(&self, config: &Config) -> Stereo {
        Stereo {
            effects: self.stereo_effects,
            ..config.stereo
        }
    }

    /// The settings `mugen.cfg` gives.
    pub fn from_config(config: &Config) -> Self {
        Self {
            difficulty: config.difficulty,
            life_percent: config.life_percent,
            round_time: config.round_time,
            game_speed: config.game_speed,
            volumes: config.volumes,
            single_against_simul_life: config.single_against_simul_life,
            ai_partner_keeps_fighting: config.ai_partner_keeps_fighting,
            controls: config.controls,
            online_notice_accepted: Self::UNWRITTEN.online_notice_accepted,
            online_statistics_shown: Self::UNWRITTEN.online_statistics_shown,
            frame_rate_shown: Self::UNWRITTEN.frame_rate_shown,
            gamepad_vibration: Self::UNWRITTEN.gamepad_vibration,
            stereo_effects: config.stereo.effects,
        }
    }
}

impl Default for GameSettings {
    /// [`GameSettings::UNWRITTEN`].
    fn default() -> Self {
        Self::UNWRITTEN
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mugen_input::{KeyCode, PadInput, PlayerButton};
    use mugen_text::TextFile;

    fn settings(text: &str) -> GameSettings {
        GameSettings::from_config(&Config::from_text(&TextFile::parse(text)))
    }

    #[test]
    fn takes_the_stock_options() {
        let stock = settings(
            "[Options]\nDifficulty = 4\nLife = 100\nTime = 99\nGameSpeed = 0\nTeam.1VS2Life = 150\n\
             Team.LoseOnKO = 0\n[Sound]\nSound = 1\nMasterVolume = 100\nWavVolume = 80\nBGMVolume = 75\n",
        );
        assert_eq!(
            stock,
            GameSettings {
                difficulty: 4,
                life_percent: 100,
                round_time: 99,
                game_speed: 0,
                volumes: Volumes {
                    enabled: true,
                    master: 100,
                    sound: 80,
                    music: 75,
                },
                single_against_simul_life: 150,
                ai_partner_keeps_fighting: true,
                controls: PlayerControls::STOCK,
                online_notice_accepted: false,
                online_statistics_shown: false,
                frame_rate_shown: false,
                gamepad_vibration: true,
                stereo_effects: true,
            }
        );
    }

    #[test]
    fn takes_changed_options() {
        let changed = settings(
            "[Options]\nDifficulty = 7\nLife = 60\nTime = -1\nGameSpeed = -3\nTeam.1VS2Life = 200\n\
             Team.LoseOnKO = 1\n[Sound]\nMasterVolume = 50\n",
        );
        assert_eq!(changed.difficulty, 7);
        assert_eq!(changed.life_percent, 60);
        assert_eq!(changed.round_time, -1);
        assert_eq!(changed.game_speed, -3);
        assert_eq!(changed.volumes.master, 50);
        assert_eq!(changed.single_against_simul_life, 200);
        assert!(
            !changed.ai_partner_keeps_fighting,
            "with Team.LoseOnKO = 1 the side loses with its person"
        );
        assert!(settings("[Options]\nTeam.LoseOnKO = 0\n").ai_partner_keeps_fighting);
        assert!(!settings("[Options]\nTeam.LoseOnKO = -2\n").ai_partner_keeps_fighting);
    }

    /// `StereoEffects` starts as `mugen.cfg` writes it, on when it doesn't, and is the only one of
    /// the stereo keys the settings change.
    #[test]
    fn the_stereo_is_the_files_but_for_the_settings_effects() {
        let config = |text: &str| Config::from_text(&TextFile::parse(text));
        assert!(GameSettings::from_config(&config("")).stereo_effects);
        let reversed = config("[Sound]\nStereoEffects = 0\nPanningWidth = 320\nReverseStereo = 1\n");
        let mut settings = GameSettings::from_config(&reversed);
        assert!(!settings.stereo_effects);
        assert_eq!(settings.stereo(&reversed), reversed.stereo);
        settings.stereo_effects = true;
        let expected = Stereo {
            effects: true,
            panning_width: 320,
            reversed: true,
        };
        assert_eq!(settings.stereo(&reversed), expected);
    }

    /// This engine's own switches aren't `mugen.cfg`'s: the saved settings alone write them.
    #[test]
    fn mugen_cfg_doesnt_set_the_engines_own_switches() {
        let written = settings("[Video]\nShowFPS = 1\n[Input]\nGamepadVibration = 0\n[Online]\nShowStatistics = 1\n");
        assert_eq!(written, GameSettings::UNWRITTEN);
    }

    #[test]
    fn blank_or_unreadable_options_keep_the_earlier_values() {
        let earlier = settings(
            "[Options]\nDifficulty = 7\nLife = 60\nTime = 40\nGameSpeed = 3\nTeam.1VS2Life = 200\nTeam.LoseOnKO = 0\n",
        );
        let blank = TextFile::parse(
            "[Options]\nDifficulty =\nLife =\nTime =\nGameSpeed =\nTeam.1VS2Life =\nTeam.LoseOnKO =\n\
             [Online]\nNoticeAccepted =\n",
        );
        assert_eq!(earlier.read_over(&blank), earlier);
        let unreadable = TextFile::parse("[Options]\nDifficulty = hard\nLife = lots\nTeam.LoseOnKO = yes\n");
        assert_eq!(earlier.read_over(&unreadable), earlier);
        let trailing = earlier.read_over(&TextFile::parse("[Options]\nLife = 80%\nTime = 30s\n"));
        assert_eq!(
            (trailing.life_percent, trailing.round_time),
            (80, 30),
            "the number a value starts with"
        );
        let unwritten = GameSettings::UNWRITTEN.read_over(&blank);
        assert_eq!(
            unwritten,
            GameSettings::UNWRITTEN,
            "a blank Difficulty is the default, not the easiest"
        );
    }

    #[test]
    fn missing_options_use_defaults() {
        let unwritten = GameSettings::default();
        assert_eq!(unwritten, settings(""));
        assert_eq!(unwritten, GameSettings::from_config(&Config::default()));
        assert_eq!(unwritten.difficulty, 4);
        assert_eq!(unwritten.life_percent, 100);
        assert_eq!(unwritten.round_time, 99);
        assert_eq!(unwritten.game_speed, 0);
        assert_eq!(unwritten.volumes, Config::default().volumes);
        assert_eq!(unwritten.single_against_simul_life, 150, "the stock mugen.cfg's");
        assert!(
            !unwritten.ai_partner_keeps_fighting,
            "the side loses with its person, as Ikemen-GO's default has it"
        );
        assert_eq!(unwritten.controls, PlayerControls::STOCK, "each player's stock keys");
    }

    #[test]
    fn takes_the_controls() {
        let changed = settings(
            "[P2 Keys]
Start = KeyU
[P1 Joystick]
A = LeftTrigger
[Input]
P2.Joystick.type = 0
",
        );
        assert_eq!(changed.controls[1].keys.input(PlayerButton::Start), Some(KeyCode::KeyU));
        assert_eq!(
            changed.controls[0].pad.input(PlayerButton::A),
            Some(PadInput::LeftTrigger)
        );
        assert!(changed.controls[0].pad_enabled);
        assert!(changed.controls[1].pad_enabled, "mugen.cfg doesn't switch a pad off");
    }

    #[test]
    fn fights_run_five_ticks_a_second_faster_or_slower_for_each_step_and_never_below_one() {
        let speed = |text: &str| {
            let config = Config::from_text(&TextFile::parse(text));
            GameSettings::from_config(&config).fight_ticks_per_second(&config)
        };
        let steps: Vec<u32> = (-9..=9)
            .map(|step| speed(&format!("[Options]\nGameSpeed = {step}\n")))
            .collect();
        let expected: Vec<u32> = (0..19).map(|index| 15 + 5 * index).collect();
        assert_eq!(steps, expected, "from 15 to 105 around the default 60");
        assert_eq!(speed("[Options]\nGameSpeed = 2\n[Config]\nGameSpeed = 70\n"), 80);
        assert_eq!(speed("[Options]\nGameSpeed = -9\n[Config]\nGameSpeed = 50\n"), 5);
        assert_eq!(
            speed("[Options]\nGameSpeed = -9\n[Config]\nGameSpeed = 30\n"),
            1,
            "at least one"
        );
        assert_eq!(speed("[Options]\nGameSpeed = -9\n[Config]\nGameSpeed = 10\n"), 1);
        assert_eq!(speed("[Options]\nGameSpeed = -1\n[Config]\nGameSpeed = 6\n"), 1);
    }

    #[test]
    fn game_speed_stays_in_the_options_range() {
        assert_eq!(settings("[Options]\nGameSpeed = 9\n").game_speed, 9);
        assert_eq!(settings("[Options]\nGameSpeed = 20\n").game_speed, 9, "at most 9");
        assert_eq!(settings("[Options]\nGameSpeed = -9\n").game_speed, -9);
        assert_eq!(settings("[Options]\nGameSpeed = -15\n").game_speed, -9, "at least -9");
    }
}
