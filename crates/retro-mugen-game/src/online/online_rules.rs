//! [`OnlineRules`]: every setting an online fight reads, as seat 0 sends them and both peers
//! build the fight from.

use mugen_config::{
    Config, GameSettings, MINIMUM_TICKS_PER_SECOND, MOST_AFTER_IMAGES, MOST_EXPLODS, MOST_LAYERED_SPRITES,
    MOST_PROJECTILES,
};
use mugen_fight::{FightRules, FEWEST_HELPERS, MOST_HELPERS};
use netplay::MatchRules;

/// The version of the encoded form, its first byte: 2 added the forced stage zoom-out.
const RULES_FORMAT_VERSION: u8 = 2;
/// The encoded form: the version, six numbers of four bytes, the multiplier's four bytes, five
/// rooms of four bytes, two switches of one and the forced zoom-out's four bytes.
const ENCODED_LENGTH: usize = 1 + 6 * 4 + 4 + 5 * 4 + 2 + 4;
/// The most life a fight is started with, in percent: far over the options screen's 300, and low
/// enough that no character's life overflows.
const MOST_LIFE_PERCENT: i32 = 10_000;
/// A round time of -1 has no limit; the longest is far over the options screen's.
const NO_ROUND_TIME_LIMIT: i32 = -1;
const LONGEST_ROUND_TIME: i32 = 10_000;
/// What a lone player's life against two may be worth, in percent.
const MOST_SINGLE_AGAINST_SIMUL_LIFE: i32 = 10_000;
/// The fastest a fight runs: `[Config] GameSpeed` far over any written, and `[Options] GameSpeed`
/// at its fastest.
const MOST_TICKS_PER_SECOND: u32 = 1_000;
/// The fewest explods, projectiles, after-images and layered sprites a fight is given room for,
/// as `mugen.cfg` is read.
const FEWEST_EXPLODS: usize = 8;
const FEWEST_PROJECTILES: usize = 5;
const FEWEST_AFTER_IMAGES: usize = 1;
const FEWEST_LAYERED_SPRITES: usize = 32;
/// How a switch is encoded.
const SWITCH_OFF: u8 = 0;
const SWITCH_ON: u8 = 1;
/// How a forced stage zoom-out of none is encoded, as `mugen.cfg` writes it.
const NO_FORCED_ZOOM_OUT: f32 = 0.0;

/// The settings of a match's fights. Things of one machine alone, volumes, controls, video and
/// the debug display, are not in it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct OnlineRules {
    /// `[Options] Life`.
    pub life_percent: i32,
    /// `[Options] Time`; -1 is no limit.
    pub round_time: i32,
    /// `[Options] Team.1VS2Life`.
    pub single_against_simul_life: i32,
    /// `[Options] Team.LoseOnKO` of 0: a computer partner fights on when its person falls.
    pub ai_partner_keeps_fighting: bool,
    /// The ticks a second fights run at: `[Config] GameSpeed` with `[Options] GameSpeed`.
    pub fight_ticks_per_second: u32,
    /// `[Options] Difficulty`, which a fight of two people doesn't read but a computer partner
    /// would.
    pub difficulty: i32,
    /// `[Rules] Super.TargetDefenceMul`.
    pub super_target_defence_multiplier: f32,
    pub helper_maximum: usize,
    pub explod_maximum: usize,
    pub projectile_maximum: usize,
    pub after_image_maximum: usize,
    pub layered_sprite_maximum: usize,
    /// Whether the fight keeps players' clipboards, which `[Debug]` allows.
    pub keeps_clipboards: bool,
    /// `[Misc] ForceStageZoomout`, as `Config::forced_stage_zoom_out` reads it: it changes the
    /// stage's camera, which moves the stage's edges and so the fight. Follows Ikemen-GO, which
    /// takes this key from the host for both peers.
    pub forced_stage_zoom_out: Option<f32>,
}

impl OnlineRules {
    /// The rules of `config` with `settings` over its own: a room's, from seat 0's settings.
    pub fn from_settings(config: &Config, settings: &GameSettings) -> Self {
        Self {
            life_percent: settings.life_percent,
            round_time: settings.round_time,
            single_against_simul_life: settings.single_against_simul_life,
            ai_partner_keeps_fighting: settings.ai_partner_keeps_fighting,
            fight_ticks_per_second: settings.fight_ticks_per_second(config),
            difficulty: settings.difficulty,
            super_target_defence_multiplier: config.super_target_defence_multiplier,
            // Kept within the ranges `decode` takes, so the other peer accepts what `mugen.cfg`
            // wrote however small or large.
            helper_maximum: config.helper_maximum.clamp(FEWEST_HELPERS, MOST_HELPERS),
            explod_maximum: config.explod_maximum.clamp(FEWEST_EXPLODS, MOST_EXPLODS),
            projectile_maximum: config.projectile_maximum.clamp(FEWEST_PROJECTILES, MOST_PROJECTILES),
            after_image_maximum: config.after_image_maximum.clamp(FEWEST_AFTER_IMAGES, MOST_AFTER_IMAGES),
            layered_sprite_maximum: config
                .layered_sprite_maximum
                .clamp(FEWEST_LAYERED_SPRITES, MOST_LAYERED_SPRITES),
            keeps_clipboards: config.allows_debug_display,
            forced_stage_zoom_out: config.forced_stage_zoom_out,
        }
    }

    /// The game's own rules, as `mugen.cfg` writes them, whatever a player saved: a quick
    /// match's.
    pub fn game_defaults(config: &Config) -> Self {
        Self::from_settings(config, &GameSettings::from_config(config))
    }

    /// What a versus fight between two people is started with.
    pub fn fight_rules(&self) -> FightRules {
        FightRules {
            super_target_defence_multiplier: self.super_target_defence_multiplier,
            helper_maximum: self.helper_maximum,
            explod_maximum: self.explod_maximum,
            projectile_maximum: self.projectile_maximum,
            after_image_maximum: self.after_image_maximum,
            layered_sprite_maximum: self.layered_sprite_maximum,
            demo: false,
            life_percent: self.life_percent,
            single_against_simul_life: self.single_against_simul_life,
            ai_partner_keeps_fighting: self.ai_partner_keeps_fighting,
            training: None,
            ticks_per_second: self.fight_ticks_per_second,
            keeps_clipboards: self.keeps_clipboards,
        }
    }

    /// The rules as the match flow carries them: a hand-written little-endian layout, the same
    /// on every host.
    pub fn encode(&self) -> MatchRules {
        let mut bytes = Vec::with_capacity(ENCODED_LENGTH);
        bytes.push(RULES_FORMAT_VERSION);
        for number in [
            self.life_percent,
            self.round_time,
            self.single_against_simul_life,
            self.difficulty,
        ] {
            bytes.extend_from_slice(&number.to_le_bytes());
        }
        bytes.extend_from_slice(&self.fight_ticks_per_second.to_le_bytes());
        bytes.extend_from_slice(&self.super_target_defence_multiplier.to_bits().to_le_bytes());
        for room in [
            self.helper_maximum,
            self.explod_maximum,
            self.projectile_maximum,
            self.after_image_maximum,
            self.layered_sprite_maximum,
        ] {
            // Every room is kept far below `u32::MAX` when it is read.
            bytes.extend_from_slice(&(room as u32).to_le_bytes());
        }
        bytes.push(switch(self.ai_partner_keeps_fighting));
        bytes.push(switch(self.keeps_clipboards));
        let forced_zoom_out = self.forced_stage_zoom_out.unwrap_or(NO_FORCED_ZOOM_OUT);
        bytes.extend_from_slice(&forced_zoom_out.to_bits().to_le_bytes());
        MatchRules::new(bytes).expect("the rules are a few dozen bytes")
    }

    /// The rules `rules` hold, or nothing when they aren't rules of this version, or a value is
    /// out of the range a fight takes: they come from the other peer, and a fight made from them
    /// mustn't reserve more than a game's own settings could.
    pub fn decode(rules: &MatchRules) -> Option<Self> {
        let mut reader = Reader { bytes: rules.bytes() };
        if reader.byte()? != RULES_FORMAT_VERSION {
            return None;
        }
        let life_percent = reader.signed()?;
        let round_time = reader.signed()?;
        let single_against_simul_life = reader.signed()?;
        let difficulty = reader.signed()?;
        let fight_ticks_per_second = reader.unsigned()?;
        let super_target_defence_multiplier = f32::from_bits(reader.unsigned()?);
        let mut room = |fewest: usize, most: usize| {
            let room = reader.unsigned()? as usize;
            (fewest..=most).contains(&room).then_some(room)
        };
        let helper_maximum = room(FEWEST_HELPERS, MOST_HELPERS)?;
        let explod_maximum = room(FEWEST_EXPLODS, MOST_EXPLODS)?;
        let projectile_maximum = room(FEWEST_PROJECTILES, MOST_PROJECTILES)?;
        let after_image_maximum = room(FEWEST_AFTER_IMAGES, MOST_AFTER_IMAGES)?;
        let layered_sprite_maximum = room(FEWEST_LAYERED_SPRITES, MOST_LAYERED_SPRITES)?;
        let ai_partner_keeps_fighting = reader.switch()?;
        let keeps_clipboards = reader.switch()?;
        let forced_zoom_out = f32::from_bits(reader.unsigned()?);
        let in_range = reader.bytes.is_empty()
            && (1..=MOST_LIFE_PERCENT).contains(&life_percent)
            && (round_time == NO_ROUND_TIME_LIMIT || (1..=LONGEST_ROUND_TIME).contains(&round_time))
            && (1..=MOST_SINGLE_AGAINST_SIMUL_LIFE).contains(&single_against_simul_life)
            && (MINIMUM_TICKS_PER_SECOND..=MOST_TICKS_PER_SECOND).contains(&fight_ticks_per_second)
            && super_target_defence_multiplier.is_finite()
            && forced_zoom_out.is_finite()
            && forced_zoom_out >= NO_FORCED_ZOOM_OUT;
        in_range.then_some(Self {
            life_percent,
            round_time,
            single_against_simul_life,
            ai_partner_keeps_fighting,
            fight_ticks_per_second,
            difficulty,
            super_target_defence_multiplier,
            helper_maximum,
            explod_maximum,
            projectile_maximum,
            after_image_maximum,
            layered_sprite_maximum,
            keeps_clipboards,
            forced_stage_zoom_out: (forced_zoom_out > NO_FORCED_ZOOM_OUT).then_some(forced_zoom_out),
        })
    }
}

fn switch(on: bool) -> u8 {
    if on {
        SWITCH_ON
    } else {
        SWITCH_OFF
    }
}

/// Reads the encoded form from the front.
struct Reader<'a> {
    bytes: &'a [u8],
}

impl Reader<'_> {
    fn take<const LENGTH: usize>(&mut self) -> Option<[u8; LENGTH]> {
        let (taken, rest) = self.bytes.split_first_chunk::<LENGTH>()?;
        self.bytes = rest;
        Some(*taken)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take::<1>().map(|[byte]| byte)
    }

    fn signed(&mut self) -> Option<i32> {
        self.take().map(i32::from_le_bytes)
    }

    fn unsigned(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }

    fn switch(&mut self) -> Option<bool> {
        match self.byte()? {
            SWITCH_OFF => Some(false),
            SWITCH_ON => Some(true),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;

    #[test]
    fn rules_read_back_as_written_and_out_of_range_ones_are_refused() {
        let config = Config::from_text(&TextFile::parse("[Options]\nLife = 60\nTime = -1\n"));
        let rules = OnlineRules::game_defaults(&config);
        assert_eq!(rules.life_percent, 60);
        assert_eq!(OnlineRules::decode(&rules.encode()), Some(rules));

        let mut bytes = rules.encode().bytes().to_vec();
        bytes.push(0);
        assert_eq!(OnlineRules::decode(&MatchRules::new(bytes).unwrap()), None, "too long");
        let too_much_life = OnlineRules {
            life_percent: MOST_LIFE_PERCENT + 1,
            ..rules
        };
        assert_eq!(OnlineRules::decode(&too_much_life.encode()), None);
        let too_many_helpers = OnlineRules {
            helper_maximum: MOST_HELPERS + 1,
            ..rules
        };
        assert_eq!(OnlineRules::decode(&too_many_helpers.encode()), None);
        let negative_zoom = OnlineRules {
            forced_stage_zoom_out: Some(-1.0),
            ..rules
        };
        assert_eq!(OnlineRules::decode(&negative_zoom.encode()), None);
        let endless_zoom = OnlineRules {
            forced_stage_zoom_out: Some(f32::INFINITY),
            ..rules
        };
        assert_eq!(OnlineRules::decode(&endless_zoom.encode()), None);
    }

    /// What a player sees, hears and feels alone never reaches the other peer.
    #[test]
    fn the_advanced_settings_are_no_part_of_the_rules() {
        let config = Config::default();
        let own = GameSettings::from_config(&config);
        let changed = GameSettings {
            online_statistics_shown: !own.online_statistics_shown,
            frame_rate_shown: !own.frame_rate_shown,
            gamepad_vibration: !own.gamepad_vibration,
            stereo_effects: !own.stereo_effects,
            ..own.clone()
        };
        let rules = |settings| OnlineRules::from_settings(&config, settings).encode();
        assert_eq!(rules(&changed), rules(&own));
    }

    #[test]
    fn the_hosts_forced_stage_zoom_out_is_carried_whatever_the_other_peer_wrote() {
        let forcing = Config::from_text(&TextFile::parse("[Misc]\nForceStageZoomout = .75\n"));
        let rules = OnlineRules::game_defaults(&forcing);
        assert_eq!(rules.forced_stage_zoom_out, Some(0.75));
        assert_eq!(OnlineRules::decode(&rules.encode()), Some(rules));
        let plain = OnlineRules::game_defaults(&Config::from_text(&TextFile::parse("")));
        assert_eq!(plain.forced_stage_zoom_out, None);
        assert_eq!(
            OnlineRules::decode(&plain.encode()),
            Some(plain),
            "none is carried as none"
        );
    }
}
