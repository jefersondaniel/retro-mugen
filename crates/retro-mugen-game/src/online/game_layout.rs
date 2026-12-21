//! [`GameLayout`]: where a game keeps the files its manifest hashes, and the rules it fights by,
//! as `mugen.cfg` and its motif say.

use mugen_config::{Config, GameSettings};
use mugen_screens::MotifFile;

use super::entry_hasher::EntryHasher;
use super::{EntryContents, EntryKind, ManifestEntry, RULES_ENTRY_NAME};
use crate::loading::{motif_space, output_size, MotifResources};

/// What the manifest's entries are worked out from: what `mugen.cfg` and the motif it names say.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GameLayout {
    /// The motif's folder, one of the places a character's `stcommon` may be looked for.
    pub motif_folder: String,
    /// Where `select.def` may be, in the order the select screen tries.
    pub select_candidates: Vec<String>,
    /// Where `fight.def` may be, in the order a fight tries.
    pub fight_screen_candidates: Vec<String>,
    /// `mugen.cfg`'s language, which picks the sections a `.def` names its files in.
    pub language: String,
    /// `[Debug] StartStage`: the stage fought on when `select.def` offers none.
    pub start_stage: String,
    /// The rules' values in the fixed text form their entry hashes.
    pub rules_text: String,
}

impl GameLayout {
    /// The layout of the game `config` and `motif` are of. `config` is `mugen.cfg` as the game
    /// ships it, never with a player's saved settings over it.
    pub fn new(config: &Config, motif: &MotifFile) -> Self {
        let candidates = |written: &Option<String>| {
            written
                .as_deref()
                .map(|written| motif.file_candidates(written))
                .unwrap_or_default()
        };
        Self {
            motif_folder: motif.folder().to_string(),
            select_candidates: candidates(&motif.files.select),
            fight_screen_candidates: candidates(&motif.files.fight),
            language: config.language.clone(),
            start_stage: config.start_stage.clone(),
            rules_text: rules_text(config, motif),
        }
    }

    /// The layout of the game whose motif is loaded.
    pub fn of(resources: &MotifResources) -> Self {
        Self::new(&resources.config, &resources.motif)
    }

    /// The rules' entry: the hash of [`GameLayout::rules_text`].
    pub fn rules_entry(&self) -> ManifestEntry {
        let mut hasher = EntryHasher::new(EntryKind::Rules);
        hasher.add_file("values", Some(self.rules_text.as_bytes()));
        ManifestEntry::new(
            EntryKind::Rules,
            RULES_ENTRY_NAME,
            EntryContents::Present(hasher.finish()),
        )
    }
}

/// The settings a fight reads, as `config` gives them and in a fixed text form, one `name =
/// value` a line in a fixed order: what the rules' entry hashes. They are what reaches
/// [`FightRules`](mugen_fight::FightRules), [`FightData`](mugen_fight::FightData) and the reading
/// of the game's files:
///
/// - the language, which picks the sections every `.def` is read from;
/// - the game's size as the fight sees it, and the motif's own width, which `fight.def` is
///   written in;
/// - the start stage;
/// - the round's time, both game speeds and the ticks a second a fight runs at with them;
/// - life, the team options and the difficulty;
/// - `Super.TargetDefenceMul`, and the most helpers, explods, projectiles, after-images and
///   layered sprites;
/// - whether the debug display is allowed, which keeps players' clipboards.
///
/// Sounds, controls, the window, the arcade ramps and the computer's random palettes are not
/// in it: an online match is two people in versus.
pub fn rules_text(config: &Config, motif: &MotifFile) -> String {
    let output = output_size(&motif_space(motif.local_size, config.game_size));
    let settings = GameSettings::from_config(config);
    let values = [
        ("language", config.language.clone()),
        ("game width", output.width.to_string()),
        ("game height", output.height.to_string()),
        ("motif width", motif.local_size.width.to_string()),
        ("start stage", config.start_stage.clone()),
        ("round time", settings.round_time.to_string()),
        ("game speed", settings.game_speed.to_string()),
        ("configured ticks per second", config.ticks_per_second.to_string()),
        (
            "fight ticks per second",
            settings.fight_ticks_per_second(config).to_string(),
        ),
        ("life percent", settings.life_percent.to_string()),
        (
            "single against simul life",
            settings.single_against_simul_life.to_string(),
        ),
        (
            "computer partner keeps fighting",
            settings.ai_partner_keeps_fighting.to_string(),
        ),
        ("difficulty", settings.difficulty.to_string()),
        // Rust writes a float as the shortest text that reads back to it, on every host.
        (
            "super target defence multiplier",
            config.super_target_defence_multiplier.to_string(),
        ),
        ("helper maximum", config.helper_maximum.to_string()),
        ("explod maximum", config.explod_maximum.to_string()),
        ("projectile maximum", config.projectile_maximum.to_string()),
        ("after image maximum", config.after_image_maximum.to_string()),
        ("layered sprite maximum", config.layered_sprite_maximum.to_string()),
        ("keeps clipboards", config.allows_debug_display.to_string()),
    ];
    let mut text = String::new();
    for (name, value) in values {
        text.push_str(name);
        text.push_str(" = ");
        text.push_str(&value);
        text.push('\n');
    }
    text
}
