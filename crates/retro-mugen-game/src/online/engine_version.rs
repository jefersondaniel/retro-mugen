//! [`engine_version`]: the build people are matched on, and the [`MatchKey`] made with it.

use netplay_protocol::{GameDataDigest, MatchKey};

/// What `build.rs` worked out: empty when it couldn't tell the commit.
const BUILT_VERSION: &str = env!("RETRO_MUGEN_ENGINE_VERSION");

/// The engine version two people must share to be matched: the workspace's release
/// and the commit built, such as `"0.1.0+3cd1ecb2"`, released or not, so two builds meet only
/// when they are of the same commit, however their source was had.
///
/// `None` when the build doesn't know its commit: neither git nor a `git archive` told it. Such
/// a build can't say who it is, so it isn't offered online play; everything else works.
pub fn engine_version() -> Option<&'static str> {
    (!BUILT_VERSION.is_empty()).then_some(BUILT_VERSION)
}

/// The key this build is matched on, with the version of `netplay`'s wire, which its caller
/// knows, and the digest of the game's manifest. `None` for a build whose
/// [`engine_version`] is unknown.
pub fn match_key(protocol_version: u16, game_data_digest: GameDataDigest) -> Option<MatchKey> {
    Some(MatchKey {
        protocol_version,
        engine_version: engine_version()?.to_string(),
        game_data_digest,
    })
}
