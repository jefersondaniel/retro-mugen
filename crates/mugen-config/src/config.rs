//! [`Config`]: the parts of `mugen.cfg` the engine uses.

use mugen_file_system::normalize;
use mugen_geometry::Size;
use mugen_text::{TextFile, TextSection, ValueSource};

use crate::{AiRamp, GameSettings, PlayerControls, Stereo, Volumes, WindowScaleMode};

/// Where the configuration file is, from the content folder.
pub const CONFIG_PATH: &str = "data/mugen.cfg";

/// The game resolution when `[Config]` gives none: the default the docs name, and the stock
/// `mugen.cfg`'s. `GameWidth` and `GameHeight` each fall back to it on their own.
pub const DEFAULT_GAME_SIZE: Size = Size::new(1280, 720);
/// The fewest pixels a side of the game can have: one under it counts as one.
const SMALLEST_GAME_SIDE: i32 = 1;

/// `[Sound] SampleRate` when the file gives none, in samples per second. Stock content and the
/// games it was made for ship their music at this rate.
pub const DEFAULT_SAMPLE_RATE: u32 = 44_100;

/// The language when `[Config]` gives none.
pub const DEFAULT_LANGUAGE: &str = "en";

/// `[Config] HelperMax` when it isn't written: the stock `mugen.cfg`'s. A written value is kept as
/// written; the fight keeps the helpers it makes room for within its own range. Follows
/// Ikemen-GO.
pub const DEFAULT_HELPER_MAXIMUM: usize = 56;
/// Each room of `[Config]` when it isn't written: the stock `mugen.cfg`'s. Follows Ikemen-GO.
const DEFAULT_EXPLODS: usize = 256;
const DEFAULT_PROJECTILES: usize = 32;
const DEFAULT_AFTER_IMAGES: usize = 16;
const DEFAULT_LAYERED_SPRITES: usize = 256;
/// The fewest of each a room keeps. `ExplodMax`, `PlayerProjectileMax` and `AfterImageMax` take a
/// small written value as written, as Ikemen-GO does. Ikemen-GO has no `LayeredSpriteMax`;
/// our own rule raises it to the minimum the stock `mugen.cfg` names, so a fight still draws its
/// players.
const NO_FEWEST: usize = 0;
const FEWEST_LAYERED_SPRITES: usize = 32;
/// The most of each a fight reserves room for. These keep a mistyped value
/// from reserving more memory than a low-end device has, far over the stock 256, 32, 16 and
/// 256. Projectiles are kept lower, four times the stock 32: a tick reserves room
/// for every two of them that can touch, which grows as the square of their room.
pub const MOST_EXPLODS: usize = 4096;
pub const MOST_PROJECTILES: usize = 128;
pub const MOST_AFTER_IMAGES: usize = 1024;
pub const MOST_LAYERED_SPRITES: usize = 16384;
/// `[Rules] Super.TargetDefenceMul` when it isn't written: the stock `mugen.cfg`'s, and
/// Ikemen-GO's, so a combo into a super does less damage as the stock file has it.
const DEFAULT_SUPER_TARGET_DEFENCE_MULTIPLIER: f32 = 1.5;
/// `[Config] GameSpeed` when it isn't given: fights tick 60 times a second.
const DEFAULT_TICKS_PER_SECOND: i32 = 60;
/// The fewest ticks a second a fight runs at: `[Config] GameSpeed` under it, or a slower
/// `[Options] GameSpeed` step that would take a fight under it, runs at this. Follows Ikemen-GO,
/// whose only floor is one tick a second; the stock `mugen.cfg` only advises against a
/// `GameSpeed` under 10.
pub const MINIMUM_TICKS_PER_SECOND: u32 = 1;
/// `[Input] AnyKeyUnpauses` when it isn't given, and the value with which only Pause unpauses.
const ONLY_PAUSE_UNPAUSES: i32 = 0;
/// `[Debug] Debug`, which starts in debug mode and so allows it, and `AllowDebugMode`, each with
/// its value when it isn't given: `Debug` off, and `AllowDebugMode` on, as the stock `mugen.cfg`
/// writes it and Ikemen-GO's default configuration has it. Ikemen-GO has no `Debug` key: one
/// that isn't written starts nothing.
const DEBUG_KEYS: [DebugKey; 2] = [
    DebugKey {
        name: "Debug",
        unwritten: DEBUG_OFF,
    },
    DebugKey {
        name: "AllowDebugMode",
        unwritten: DEBUG_ALLOWED,
    },
];
/// The value that leaves debug mode off, or doesn't allow it.
const DEBUG_OFF: i32 = 0;
/// The value that allows debug mode.
const DEBUG_ALLOWED: i32 = 1;
/// `[Arcade] AI.RandomColor`'s value with which the computer's characters take their first
/// palette, and the one it has when it isn't given. Any other value gives them a random one.
const COMPUTER_FIRST_PALETTE: i32 = 0;
/// `[Misc] ForceStageZoomout` at or under this forces nothing, as when it isn't written: the
/// stock `mugen.cfg` says "nonzero" forces.
const NO_FORCED_ZOOM_OUT: f32 = 0.0;
/// `[Video] KeepScreenOn`'s value that lets the device sleep on every screen, and the one it
/// has when it isn't given.
const SCREEN_MAY_SLEEP: i32 = 0;
const KEEP_SCREEN_ON: i32 = 1;

/// The parts of `mugen.cfg` the engine uses.
#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    /// The motif's `system.def`, from the content folder.
    pub motif: String,
    pub game_size: Size,
    pub volumes: Volumes,
    /// `[Sound]`'s `StereoEffects`, `PanningWidth` and `ReverseStereo`, which the options
    /// screen doesn't change.
    pub stereo: Stereo,
    /// `[P1 Keys]`, `[P1 Joystick]` and `[Input] P1.UseKeyboard` for the first player, then the
    /// second's. Both pads are on: `Pn.Joystick.type` isn't read.
    pub controls: [PlayerControls; 2],
    /// `[Config] Language`, such as `en` or `ja`.
    pub language: String,
    /// `[Debug] StartStage`: the stage to fight on when `select.def` offers none.
    pub start_stage: String,
    /// `[Options] Time`: how long a round lasts, in counts of its timer. -1 is
    /// no limit.
    pub round_time: i32,
    /// `[Options] GameSpeed`: how much slower or faster than [`Config::ticks_per_second`] fights
    /// run, from -9 (slowest) to 9 (fastest). 0 is that speed.
    pub game_speed: i32,
    /// `[Config] GameSpeed`: how many ticks a second fights run at when `[Options] GameSpeed` is 0,
    /// at least [`MINIMUM_TICKS_PER_SECOND`].
    pub ticks_per_second: i32,
    /// `[Rules] Super.TargetDefenceMul`.
    pub super_target_defence_multiplier: f32,
    /// `[Config] HelperMax`: how many helpers a whole fight can have at once, as written; a fight
    /// keeps it within the range it has room for, 4 to 56.
    pub helper_maximum: usize,
    /// `[Config] ExplodMax`: how many explods a whole fight can show at once, of every player and
    /// helper together. The effects the fight makes for them count too: hit and guard sparks,
    /// dust, super pauses' charges, and what `GameMakeAnim` shows. Past it, none is made. Follows
    /// Ikemen-GO.
    pub explod_maximum: usize,
    /// `[Config] PlayerProjectileMax`: how many projectiles each player can have at once, those
    /// its helpers fire counting towards its own. Past it, a `Projectile` fires nothing.
    pub projectile_maximum: usize,
    /// `[Config] AfterImageMax`: how many after-images the whole fight runs at once, players',
    /// helpers' and projectiles' together. Past it, one that would start doesn't.
    pub after_image_maximum: usize,
    /// `[Config] LayeredSpriteMax`: how many of the sprites sorted by priority a fight's frame
    /// draws, the first asked for first, whatever drew them. It changes only what shows, nothing
    /// in the fight.
    pub layered_sprite_maximum: usize,
    /// `[Video] WindowScaleMode`: how the game's image is scaled to the window.
    pub window_scale_mode: WindowScaleMode,
    /// `[Video] KeepScreenOn` other than 0, as it is when not written: the device's screen stays
    /// on through fights and the screens the player watches, which a match played on a pad
    /// doesn't keep awake on many devices. With 0 the device's idle timeout decides on every
    /// screen. Not a key of 1.1's.
    pub keeps_screen_on: bool,
    /// `[Options] Difficulty`: the level the computer plays at, from 1 to 8.
    pub difficulty: i32,
    /// `[Arcade] AI.RandomColor`: whether the computer's characters take a random palette
    /// rather than the first.
    pub computer_random_palette: bool,
    /// `[Misc] ForceStageZoomout` above 0: how far the camera zooms out on a fight's stage whose
    /// `zoomin` and `zoomout` are both 1 (see `StageCamera::force_zoom_out` in `mugen-stages`).
    /// `None` when it is 0 or less, or not written, as in the stock file, where it is left as a
    /// comment.
    pub forced_stage_zoom_out: Option<f32>,
    /// `[Arcade] arcade.AIramp`: how the level rises through arcade mode, and through team
    /// arcade and team co-op against the computer's characters alone.
    pub arcade_ai_ramp: AiRamp,
    /// `[Arcade] team.AIramp`: how it rises through team arcade and team co-op against the
    /// computer's teams of two or more.
    pub team_ai_ramp: AiRamp,
    /// `[Arcade] survival.AIramp`: how it rises through survival and survival co-op, from the
    /// difficulty, by the opponents beaten before (see [`Config::survival_level`]).
    pub survival_ai_ramp: AiRamp,
    /// `[Options] Life`: each player's life, in percent of its character's.
    pub life_percent: i32,
    /// `[Options] Team.1VS2Life`: a lone player's life when it faces a team, in Simul or in
    /// turns, in percent of its own: 150 gives it half its life again. The team's members keep
    /// their own lives. Follows Ikemen-GO.
    pub single_against_simul_life: i32,
    /// `[Options] Team.LoseOnKO` of 0: a computer partner of a person fights on when the person
    /// is knocked out, its side losing once both are down. Any other value, or none written,
    /// makes the side lose as soon as its person falls. Follows Ikemen-GO's `LoseOnKO`.
    pub ai_partner_keeps_fighting: bool,
    /// `[Input] AnyKeyUnpauses` other than 0: any button unpauses a paused fight, unless the
    /// training menu shows. With 0, only Pause does.
    pub any_key_unpauses: bool,
    /// `[Debug] AllowDebugMode` or `Debug` other than 0: Ctrl+D shows the debug display in a
    /// fight. `AllowDebugMode` is 1 when it isn't written, so a file that writes neither
    /// allows it; only `AllowDebugMode = 0` with no `Debug` other than 0 keeps it away.
    pub allows_debug_display: bool,
    /// `[Online] Service`: the address of the service online play finds opponents through,
    /// such as `wss://…`. Not a key of 1.1's; without it, online play isn't offered.
    pub online_service: Option<String>,
}

impl Config {
    /// The motif used when `mugen.cfg` names none.
    pub const DEFAULT_MOTIF: &'static str = "data/mugen1/system.def";
    /// The motif used when the configured one is missing.
    pub const FALLBACK_MOTIF: &'static str = "data/system.def";
    /// The stage used when `mugen.cfg` names none: the stock file's `StartStage`, which
    /// Ikemen-GO's default configuration names too.
    pub const DEFAULT_START_STAGE: &'static str = "stages/stage0-720.def";

    /// Reads the parts of `mugen.cfg` the engine uses. Every number and switch read here is its
    /// default when its key is missing, written blank (`GameSpeed =`) or written with no number
    /// in it (`GameSpeed = fast`), before any lowest or highest value applies to it: Ikemen-GO's
    /// configuration keeps its value for an empty or unreadable one. A number followed by other
    /// letters reads as that number (`70fps` is 70). Two keys differ: `Pn.UseKeyboard` and a part
    /// of an `AIramp` key written with no number in them read as 0.
    pub fn from_text(file: &TextFile) -> Self {
        let options = file.section_or_empty("Options");
        let config = file.section_or_empty("Config");
        let video = file.section_or_empty("Video");
        let debug = file.section_or_empty("Debug");
        let arcade = file.section_or_empty("Arcade");
        // What the options screen changes reads the way saved settings do.
        let settings = GameSettings::UNWRITTEN.read_over(file);
        let game_size = read_game_size(config);
        Self {
            // Paths as the content folder names them: `data\mugen1\system.def` is read on Windows.
            motif: normalize(options.text("motif").unwrap_or(Self::DEFAULT_MOTIF)),
            game_size,
            volumes: settings.volumes,
            stereo: Stereo::from_section(file.section_or_empty("Sound")),
            controls: PlayerControls::from_text(file),
            language: config.text("Language").unwrap_or(DEFAULT_LANGUAGE).to_string(),
            start_stage: normalize(debug.text("StartStage").unwrap_or(Self::DEFAULT_START_STAGE)),
            round_time: settings.round_time,
            game_speed: settings.game_speed,
            ticks_per_second: config
                .integer("GameSpeed")
                .unwrap_or(DEFAULT_TICKS_PER_SECOND)
                .max(MINIMUM_TICKS_PER_SECOND as i32),
            super_target_defence_multiplier: file
                .section_or_empty("Rules")
                .float("Super.TargetDefenceMul")
                .unwrap_or(DEFAULT_SUPER_TARGET_DEFENCE_MULTIPLIER),
            helper_maximum: config
                .integer("HelperMax")
                .map_or(DEFAULT_HELPER_MAXIMUM, |written| written.max(0) as usize),
            explod_maximum: read_room(config, "ExplodMax", Room::new(DEFAULT_EXPLODS, NO_FEWEST, MOST_EXPLODS)),
            projectile_maximum: read_room(
                config,
                "PlayerProjectileMax",
                Room::new(DEFAULT_PROJECTILES, NO_FEWEST, MOST_PROJECTILES),
            ),
            after_image_maximum: read_room(
                config,
                "AfterImageMax",
                Room::new(DEFAULT_AFTER_IMAGES, NO_FEWEST, MOST_AFTER_IMAGES),
            ),
            layered_sprite_maximum: read_room(
                config,
                "LayeredSpriteMax",
                Room::new(DEFAULT_LAYERED_SPRITES, FEWEST_LAYERED_SPRITES, MOST_LAYERED_SPRITES),
            ),
            difficulty: settings.difficulty,
            computer_random_palette: arcade.integer("AI.RandomColor").unwrap_or(COMPUTER_FIRST_PALETTE)
                != COMPUTER_FIRST_PALETTE,
            forced_stage_zoom_out: file
                .section_or_empty("Misc")
                .float("ForceStageZoomout")
                .filter(|zoom| *zoom > NO_FORCED_ZOOM_OUT),
            arcade_ai_ramp: AiRamp::from_section(arcade, "arcade", AiRamp::STOCK_ARCADE),
            team_ai_ramp: AiRamp::from_section(arcade, "team", AiRamp::STOCK_TEAM),
            survival_ai_ramp: AiRamp::from_section(arcade, "survival", AiRamp::STOCK_SURVIVAL),
            life_percent: settings.life_percent,
            single_against_simul_life: settings.single_against_simul_life,
            ai_partner_keeps_fighting: settings.ai_partner_keeps_fighting,
            any_key_unpauses: file
                .section_or_empty("Input")
                .integer("AnyKeyUnpauses")
                .unwrap_or(ONLY_PAUSE_UNPAUSES)
                != ONLY_PAUSE_UNPAUSES,
            window_scale_mode: WindowScaleMode::from_value(
                video
                    .integer("WindowScaleMode")
                    .unwrap_or(WindowScaleMode::default_value()),
            ),
            keeps_screen_on: video.integer("KeepScreenOn").unwrap_or(KEEP_SCREEN_ON) != SCREEN_MAY_SLEEP,
            allows_debug_display: DEBUG_KEYS
                .iter()
                .any(|key| debug.integer(key.name).unwrap_or(key.unwritten) != DEBUG_OFF),
            online_service: file
                .section_or_empty("Online")
                .text("Service")
                .map(str::trim)
                .filter(|service| !service.is_empty())
                .map(str::to_string),
        }
    }

    /// The level a member of the computer's survival team plays at when it comes in, after
    /// `opponents_beaten` members before it, from 0 for the first: `survival.AIramp` added to
    /// `difficulty`, the one the game plays at now ([`GameSettings::difficulty`]), as every
    /// mode's ramp adds to it, with the members beaten as its matches won, so the first plays at
    /// the ramp's start. Follows Ikemen-GO, which counts each of survival's opponents as a match,
    /// as arcade counts its matches won.
    pub fn survival_level(&self, difficulty: i32, opponents_beaten: i32) -> i32 {
        self.survival_ai_ramp.level(difficulty, opponents_beaten)
    }
}

impl Default for Config {
    fn default() -> Self {
        Self::from_text(&TextFile::default())
    }
}

/// `GameWidth` and `GameHeight`, each [`DEFAULT_GAME_SIZE`]'s when it isn't written, and one
/// pixel when written under one.
fn read_game_size(config: &TextSection) -> Size {
    let side = |key: &str, default: u32| config.integer(key).unwrap_or(default as i32).max(SMALLEST_GAME_SIDE) as u32;
    Size::new(
        side("GameWidth", DEFAULT_GAME_SIZE.width),
        side("GameHeight", DEFAULT_GAME_SIZE.height),
    )
}

/// A key of `[Debug]` that allows the debug display, and its value when it isn't written.
struct DebugKey {
    name: &'static str,
    unwritten: i32,
}

/// How one of `[Config]`'s rooms reads.
#[derive(Clone, Copy)]
struct Room {
    /// What it reads as when it isn't written.
    unwritten: usize,
    /// What a smaller written value is raised to.
    fewest: usize,
    /// What a larger written value is cut to.
    most: usize,
}

impl Room {
    const fn new(unwritten: usize, fewest: usize, most: usize) -> Self {
        Self {
            unwritten,
            fewest,
            most,
        }
    }
}

/// One of `[Config]`'s rooms.
fn read_room(config: &TextSection, key: &str, room: Room) -> usize {
    config
        .integer(key)
        .map_or(room.unwritten, |written| written.max(0) as usize)
        .clamp(room.fewest, room.most)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mugen_input::{KeyCode, PlayerButton};

    #[test]
    fn reads_how_many_helpers_a_fight_can_have() {
        let helpers = |text: &str| Config::from_text(&TextFile::parse(text)).helper_maximum;
        assert_eq!(helpers("[Config]\nHelperMax = 56\n"), 56);
        assert_eq!(helpers("[Config]\nHelperMax = 20\n"), 20);
        assert_eq!(helpers(""), DEFAULT_HELPER_MAXIMUM, "the stock value when unwritten");
        assert_eq!(helpers("[Config]\nHelperMax = 80\n"), 80, "kept as written");
        assert_eq!(helpers("[Config]\nHelperMax = 2\n"), 2);
        assert_eq!(helpers("[Config]\nHelperMax = -3\n"), 0);
    }

    #[test]
    fn reads_the_room_of_a_fights_effects() {
        let config = |text: &str| Config::from_text(&TextFile::parse(&format!("[Config]\n{text}")));
        let stock = config(
            "AfterImageMax = 16\nLayeredSpriteMax = 256\nExplodMax = 256\nSysExplodMax = 128\n\
             PlayerProjectileMax = 32\n",
        );
        assert_eq!(
            [
                stock.explod_maximum,
                stock.projectile_maximum,
                stock.after_image_maximum,
                stock.layered_sprite_maximum,
            ],
            [256, 32, 16, 256]
        );
        let unwritten = config("");
        assert_eq!(
            [
                unwritten.explod_maximum,
                unwritten.projectile_maximum,
                unwritten.after_image_maximum,
                unwritten.layered_sprite_maximum,
            ],
            [256, 32, 16, 256],
            "the stock values when unwritten"
        );
        let small = config(
            "AfterImageMax = 0\nLayeredSpriteMax = 2\nExplodMax = 3\nSysExplodMax = 2\n\
             PlayerProjectileMax = 1\n",
        );
        assert_eq!(
            [
                small.explod_maximum,
                small.projectile_maximum,
                small.after_image_maximum,
                small.layered_sprite_maximum,
            ],
            [3, 1, 0, 32],
            "layered sprites are raised to their minimum"
        );
        assert_eq!(
            config("ExplodMax = 1000000\n").explod_maximum,
            4096,
            "at most the ceiling"
        );
    }

    #[test]
    fn reads_how_the_computer_plays() {
        let config = |text: &str| Config::from_text(&TextFile::parse(text));
        assert_eq!(config("").difficulty, 4);
        assert_eq!(config("[Options]\nDifficulty = 7\n").difficulty, 7);
        assert_eq!(config("[Options]\nDifficulty = 12\n").difficulty, 8, "at most 8");
        assert_eq!(config("[Options]\nDifficulty = 0\n").difficulty, 1, "at least 1");
        assert!(!config("").computer_random_palette);
        assert!(config("[Arcade]\nAI.RandomColor = 1\n").computer_random_palette);
    }

    #[test]
    fn reads_the_game_speeds() {
        let config = |text: &str| Config::from_text(&TextFile::parse(text));
        let unwritten = config("");
        assert_eq!(unwritten.game_speed, 0);
        assert_eq!(unwritten.ticks_per_second, 60);
        let stock = config("[Options]\nGameSpeed = 0\n[Config]\nGameSpeed = 60\n");
        assert_eq!((stock.game_speed, stock.ticks_per_second), (0, 60));
        let changed = config("[Options]\nGameSpeed = 4\n[Config]\nGameSpeed = 70\n");
        assert_eq!((changed.game_speed, changed.ticks_per_second), (4, 70));
        assert_eq!(
            config("[Config]\nGameSpeed = 5\n").ticks_per_second,
            5,
            "a slow speed is kept"
        );
        assert_eq!(config("[Config]\nGameSpeed = 0\n").ticks_per_second, 1, "at least one");
        assert_eq!(config("[Config]\nGameSpeed = -30\n").ticks_per_second, 1);
        assert_eq!(
            config("[Config]\nGameSpeed =\n").ticks_per_second,
            60,
            "blank is the default"
        );
        assert_eq!(config("[Config]\nGameSpeed = fast\n").ticks_per_second, 60);
        assert_eq!(config("[Options]\nGameSpeed = 12\n").game_speed, 9, "at most 9");
        assert_eq!(config("[Options]\nGameSpeed = -10\n").game_speed, -9, "at least -9");
    }

    #[test]
    fn the_debug_display_is_allowed_by_either_debug_key() {
        let config = |text: &str| Config::from_text(&TextFile::parse(text));
        assert!(config("").allows_debug_display, "a file that writes neither allows it");
        assert!(
            config("[Debug]\nDebug = 0\n").allows_debug_display,
            "AllowDebugMode is 1 unwritten"
        );
        assert!(
            !config("[Debug]\nAllowDebugMode = 0\n").allows_debug_display,
            "Debug is 0 unwritten"
        );
        assert!(!config("[Debug]\nDebug = 0\nAllowDebugMode = 0\n").allows_debug_display);
        assert!(config("[Debug]\nAllowDebugMode = 1\n").allows_debug_display);
        assert!(config("[Debug]\nDebug = 1\nAllowDebugMode = 0\n").allows_debug_display);
    }

    #[test]
    fn reads_whether_any_key_unpauses() {
        let config = |text: &str| Config::from_text(&TextFile::parse(text));
        assert!(!config("").any_key_unpauses, "only Pause when not written");
        assert!(!config("[Input]\nAnyKeyUnpauses = 0\n").any_key_unpauses);
        assert!(config("[Input]\nAnyKeyUnpauses = 1\n").any_key_unpauses);
    }

    #[test]
    fn reads_life_and_team_options() {
        let config = |text: &str| Config::from_text(&TextFile::parse(text));
        let unwritten = config("");
        assert_eq!(unwritten.life_percent, 100);
        assert_eq!(unwritten.single_against_simul_life, 150);
        assert!(!unwritten.ai_partner_keeps_fighting, "the side loses with its person");
        let stock = config("[Options]\nLife = 100\nTeam.1VS2Life = 150\nTeam.LoseOnKO = 0\n");
        assert_eq!((stock.life_percent, stock.single_against_simul_life), (100, 150));
        assert!(stock.ai_partner_keeps_fighting, "0: the partner fights on");
        let changed = config("[Options]\nLife = 300\nTeam.1VS2Life = 100\nTeam.LoseOnKO = 1\n");
        assert_eq!((changed.life_percent, changed.single_against_simul_life), (300, 100));
        assert!(!changed.ai_partner_keeps_fighting, "1: the side loses with its person");
    }

    #[test]
    fn blank_or_unreadable_numbers_keep_their_defaults() {
        let config = Config::from_text(&TextFile::parse(
            "[Rules]\nSuper.TargetDefenceMul =\n[Config]\nGameWidth =\nGameHeight = tall\nHelperMax =\n\
             ExplodMax =\nSysExplodMax = many\n[Arcade]\nAI.RandomColor =\narcade.AIramp.start =\n\
             [Input]\nAnyKeyUnpauses =\n[Video]\nSafeMode =\nKeepScreenOn =\nWindowScaleMode =\n\
             [Debug]\nDebug =\nAllowDebugMode = on\n",
        ));
        let unwritten = Config::default();
        assert_eq!(config, unwritten);
        assert_eq!(config.super_target_defence_multiplier, 1.5);
        assert_eq!(config.game_size, DEFAULT_GAME_SIZE);
        assert!(config.keeps_screen_on);
        let trailing = Config::from_text(&TextFile::parse(
            "[Config]\nGameSpeed = 70fps\nHelperMax = 20 helpers\n",
        ));
        assert_eq!((trailing.ticks_per_second, trailing.helper_maximum), (70, 20));
    }

    #[test]
    fn reads_the_super_defence_and_the_start_stage() {
        let config = |text: &str| Config::from_text(&TextFile::parse(text));
        assert_eq!(
            config("").super_target_defence_multiplier,
            1.5,
            "the stock value when unwritten"
        );
        assert_eq!(
            config("[Rules]\nSuper.TargetDefenceMul = 1\n").super_target_defence_multiplier,
            1.0
        );
        assert_eq!(config("").start_stage, "stages/stage0-720.def");
        assert_eq!(config("").start_stage, Config::DEFAULT_START_STAGE);
        assert_eq!(
            config("[Debug]\nStartStage = stages/kfm.def\n").start_stage,
            "stages/kfm.def"
        );
        assert_eq!(
            config("[Debug]\nStartStage =\n").start_stage,
            Config::DEFAULT_START_STAGE
        );
    }

    #[test]
    fn survival_rises_by_opponents_beaten_from_the_difficulty() {
        let config = |text: &str| Config::from_text(&TextFile::parse(text));
        let stock = config("[Options]\nDifficulty = 4\n");
        // The first member, with no opponent beaten before it, plays at the ramp's start, and
        // the stock ramp (`survival.AIramp.end = 16, 4`) reaches its end at the member that
        // comes in after 16 beaten.
        let levels: Vec<i32> = (0..=17).map(|beaten| stock.survival_level(4, beaten)).collect();
        assert_eq!(levels, [1, 1, 1, 2, 2, 3, 3, 4, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8]);
        assert_eq!(
            stock.survival_level(4, 0),
            1,
            "the first member plays at the ramp's start"
        );
        assert_eq!(stock.survival_level(4, 15), 7, "one before the ramp's end");
        assert_eq!(
            stock.survival_level(4, 16),
            8,
            "the ramp's end, as the stock file writes it"
        );
        assert_eq!(
            stock.survival_ai_ramp,
            AiRamp::STOCK_SURVIVAL,
            "the stock ramp when unwritten"
        );
        assert_eq!(stock.survival_level(8, 0), 5, "the ramp adds to the difficulty given");
        assert_eq!(stock.survival_level(8, 1), 5);
        assert_eq!(stock.survival_level(8, 16), 8);
        // The difficulty the options set, not the file's, is the one the ramp adds to.
        let mut settings = GameSettings::from_config(&stock);
        settings.difficulty = 7;
        assert_eq!(stock.survival_level(settings.difficulty, 0), 4);
        assert_eq!(stock.survival_level(settings.difficulty, 16), 8);
        let flat = config("[Arcade]\nsurvival.AIramp.start = 0, 0\nsurvival.AIramp.end = 0, 0\n");
        assert!(
            (0..30).all(|beaten| flat.survival_level(2, beaten) == 2),
            "a flat ramp keeps the difficulty"
        );
    }

    #[test]
    fn reads_the_forced_stage_zoomout_from_misc() {
        let forced = |text: &str| Config::from_text(&TextFile::parse(text)).forced_stage_zoom_out;
        assert_eq!(forced("[Misc]\nForceStageZoomout = .75\n"), Some(0.75));
        assert_eq!(forced("[Misc]\nForceStageZoomout = 0\n"), None, "0 forces nothing");
        assert_eq!(forced("[Misc]\nForceStageZoomout = -1\n"), None);
        assert_eq!(
            forced("[Misc]\n;ForceStageZoomout = .75\n"),
            None,
            "as the stock file leaves it"
        );
        assert_eq!(forced(""), None);
        assert_eq!(forced("[Debug]\nForceStageZoomout = .75\n"), None, "only in [Misc]");
    }

    #[test]
    fn reads_the_window_scale_mode() {
        let mode = |text: &str| Config::from_text(&TextFile::parse(text)).window_scale_mode;
        assert_eq!(mode("[Video]\nWindowScaleMode = 0\n"), WindowScaleMode::Nearest);
        assert_eq!(mode("[Video]\nWindowScaleMode = 1\n"), WindowScaleMode::Linear);
    }

    #[test]
    fn keeps_the_screen_on_unless_told_not_to() {
        let keeps = |text: &str| Config::from_text(&TextFile::parse(text)).keeps_screen_on;
        assert!(keeps(""), "when the key is missing");
        assert!(keeps("[Video]\nKeepScreenOn = 1\n"));
        assert!(!keeps("[Video]\nKeepScreenOn = 0\n"));
    }

    /// Keys of 1.1's file that nothing here acts on load without a trace: Ikemen-GO has no room
    /// for system explods, and the host's own renderer draws whatever the video keys ask for.
    #[test]
    fn keys_nothing_acts_on_change_nothing() {
        for written in [
            "[Config]\nSysExplodMax = 128\n",
            "[Config]\nSysExplodMax = many\n",
            "[Video]\nRenderMode = OpenGL\nSafeMode = 0\n",
            "[Video]\nRenderMode = OpenGLScreen\nSafeMode = 1\n",
            "[Video]\nRenderMode = Vulkan\nSafeMode =\n",
        ] {
            assert_eq!(
                Config::from_text(&TextFile::parse(written)),
                Config::default(),
                "{written}"
            );
        }
    }

    #[test]
    fn reads_motif_resolution_volumes_and_keys() {
        let file = TextFile::parse(
            "[Options]\nmotif = data/test/system.def\n[Config]\nGameWidth = 320\nGameHeight = 240\nLanguage = \"ja\"\n\
             [Sound]\nWavVolume = 50\n[P1 Keys]\nStart = 13\n",
        );
        let config = Config::from_text(&file);
        assert_eq!(config.motif, "data/test/system.def");
        let windows =
            TextFile::parse("[Options]\nmotif = data\\test\\system.def\n[Debug]\nStartStage = stages\\.\\kfm.def\n");
        let windows = Config::from_text(&windows);
        assert_eq!(
            (windows.motif.as_str(), windows.start_stage.as_str()),
            ("data/test/system.def", "stages/kfm.def"),
            "paths written for Windows are read as the content folder names them"
        );
        assert_eq!(config.round_time, 99, "its default");
        assert_eq!(config.window_scale_mode, WindowScaleMode::Linear, "its default");
        assert_eq!(
            Config::from_text(&TextFile::parse("[Options]\nTime = 60\n")).round_time,
            60
        );
        assert_eq!(config.game_size, Size::new(320, 240));
        assert_eq!(config.volumes.sound_gain(), 0.5);
        assert_eq!(config.controls[0].keys.input(PlayerButton::Start), Some(KeyCode::Enter));
        assert_eq!(
            config.controls[0].keys.input(PlayerButton::A),
            Some(KeyCode::Comma),
            "the buttons it leaves out keep the first player's stock keys"
        );
        assert_eq!(config.controls[0].keys.input(PlayerButton::Up), Some(KeyCode::ArrowUp));
        assert_eq!(
            config.controls[1].keys,
            crate::DEFAULT_KEYS[1],
            "no [P2 Keys]: all stock"
        );
        assert_eq!(config.language, "ja");
    }

    #[test]
    fn missing_values_use_defaults() {
        let config = Config::default();
        assert_eq!(config.motif, Config::DEFAULT_MOTIF);
        assert_eq!(config.game_size, Size::new(1280, 720));
        let only_width = Config::from_text(&TextFile::parse("[Config]\nGameWidth = 640\n"));
        assert_eq!(only_width.game_size, Size::new(640, 720), "each falls back on its own");
        assert_eq!(config.language, "en");
    }

    #[test]
    fn volumes_are_clamped_percentages() {
        let outside = Config::from_text(&TextFile::parse(
            "[Sound]\nMasterVolume = 150\nWavVolume = -5\nBGMVolume = 101\n",
        ))
        .volumes;
        assert_eq!(
            (outside.master, outside.sound, outside.music),
            (100, 0, 100),
            "held within 0 to 100"
        );
        let file = TextFile::parse("[Sound]\nSound = 1\nMasterVolume = 100\nBGMVolume = 50\n");
        let volumes = Config::from_text(&file).volumes;
        assert_eq!((volumes.master, volumes.music), (100, 50));
        assert_eq!(volumes.music_gain(), 0.5);
        let muted = Config::from_text(&TextFile::parse("[Sound]\nSound = 0\n")).volumes;
        assert!(!muted.enabled);
        assert_eq!(muted.sound_gain(), 0.0);
    }

    #[test]
    fn missing_or_blank_volumes_are_the_stock_files() {
        let volumes = Config::default().volumes;
        assert!(volumes.enabled);
        let blank = Config::from_text(&TextFile::parse("[Sound]\nMasterVolume =\nWavVolume = loud\n")).volumes;
        assert_eq!(
            (blank.master, blank.sound),
            (volumes.master, volumes.sound),
            "kept as unwritten"
        );
        assert_eq!(
            (volumes.master, volumes.sound, volumes.music),
            (100, 80, 75),
            "the stock file's when unwritten"
        );
        let empty = Config::from_text(&TextFile::parse("[Sound]\n")).volumes;
        assert_eq!(empty, volumes, "an empty [Sound] too");
    }

    #[test]
    fn blank_and_tiny_values_fall_back() {
        let file = TextFile::parse("[Options]\nmotif =\n[Config]\nGameWidth = 0\nGameHeight = -4\nLanguage =\n");
        let config = Config::from_text(&file);
        assert_eq!(config.motif, Config::DEFAULT_MOTIF);
        assert_eq!(config.game_size, Size::new(1, 1), "one under a pixel counts as one");
        assert_eq!(config.language, "en");
    }

    #[test]
    fn reads_the_online_service_when_one_is_named() {
        let config = |text: &str| Config::from_text(&TextFile::parse(text));
        assert_eq!(config("").online_service, None);
        assert_eq!(config("[Online]\nService =\n").online_service, None);
        assert_eq!(
            config("[Online]\nService = wss://example.org\n")
                .online_service
                .as_deref(),
            Some("wss://example.org")
        );
    }
}
