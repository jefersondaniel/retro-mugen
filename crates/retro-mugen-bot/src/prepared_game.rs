//! [`PreparedGame`]: what the bot reads of its game before it looks for an opponent, as the game
//! reads it when online play is opened and versus mode starts.

use mugen_screens::SelectData;
use netplay::WIRE_PROTOCOL_VERSION;
use netplay_protocol::MatchKey;
use retro_mugen_game::loading::SessionLoader;
use retro_mugen_game::online::{match_key, GameManifest, GameManifestLoader};
use retro_mugen_game::{MotifLoader, MotifResources};

use crate::game_host::GameHost;

/// The game as the bot plays it online: its motif and configuration, its roster and stages, its
/// manifest and the key it is matched on.
pub struct PreparedGame {
    pub resources: MotifResources,
    pub data: SelectData,
    pub manifest: GameManifest,
    pub key: MatchKey,
}

impl PreparedGame {
    /// Reads it all from `host`'s folder.
    pub fn load(host: &mut GameHost) -> Result<Self, String> {
        let resources = host
            .load(&mut MotifLoader::new())
            .map_err(|error| format!("the game can't be read: {error}"))?;
        let session = host
            .load(&mut SessionLoader::new(&resources.config, &resources.motif))
            .map_err(|error| format!("the roster can't be read: {error}"))?;
        let manifest = host
            .load(&mut GameManifestLoader::new())
            .map_err(|error| format!("the game's manifest can't be worked out: {error}"))?;
        let key = match_key(WIRE_PROTOCOL_VERSION, manifest.digest())
            .ok_or("this build doesn't know its engine version, so it can't play online")?;
        Ok(Self {
            resources,
            data: session.data,
            manifest,
            key,
        })
    }
}
