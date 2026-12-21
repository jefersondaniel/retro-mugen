//! [`MatchLoading`]: the match both peers agreed on, read from its description alone, as the
//! game's loaders read it, and what was read, to compare with the other peer before tick 0.

use mugen_screens::GameParameters;
use netplay::{LoadedDigests, MatchDescription, MatchSeat};
use retro_mugen_game::loading::Progress;
use retro_mugen_game::online::{
    character_of, loaded_digests, match_parameters, match_paths, GameLayout, MatchEntries, MatchEntriesLoader,
    OnlineRules,
};
use retro_mugen_game::{FightLoader, FightResources, FIGHT_SPRITE_BYTES};

use crate::bot_fight::BotFight;
use crate::bot_hands::BotHands;
use crate::delayed_datagrams::DelayedDatagrams;
use crate::game_host::GameHost;
use crate::prepared_game::PreparedGame;

/// One match on its way: its fight and the entries of the files it is read from, side by side.
pub struct MatchLoading {
    description: MatchDescription,
    parameters: GameParameters,
    rules: OnlineRules,
    character_paths: [String; 2],
    stage_path: String,
    fight_loader: FightLoader,
    fight: Option<FightResources>,
    entries_loader: MatchEntriesLoader,
    entries: Option<MatchEntries>,
}

/// A match read: its fight at tick 0, and what is told the other peer of it.
pub struct LoadedMatch {
    pub fight: BotFight,
    pub digests: LoadedDigests,
    pub rules: OnlineRules,
}

impl MatchLoading {
    /// Starts reading the match `description` describes, in `game`.
    pub fn new(description: MatchDescription, game: &PreparedGame) -> Result<Self, String> {
        let data = &game.data;
        let [Some(first), Some(second)] = description.picks.map(|pick| character_of(&pick, data, &game.manifest))
        else {
            return Err("a character of the match isn't in this game".into());
        };
        let rules = OnlineRules::decode(&description.rules).ok_or("the match's rules can't be read")?;
        let parameters =
            match_parameters(&description, [first, second], data).ok_or("the match's stage isn't in this game")?;
        let (character_paths, stage_path) = match_paths(&parameters, data);
        let fight_loader = FightLoader::new(
            &game.resources,
            data,
            &parameters,
            None,
            FIGHT_SPRITE_BYTES,
            rules.forced_stage_zoom_out,
        );
        let entries_loader = MatchEntriesLoader::new(
            &GameLayout::of(&game.resources),
            &[&character_paths[0], &character_paths[1]],
            &stage_path,
        );
        Ok(Self {
            description,
            parameters,
            rules,
            character_paths,
            stage_path,
            fight_loader,
            fight: None,
            entries_loader,
            entries: None,
        })
    }

    pub fn parameters(&self) -> &GameParameters {
        &self.parameters
    }

    /// Moves the reading on with what `host` has. Once both the fight and its entries are read,
    /// the fight is started as both peers start it, with the bot on `seat` played by the hands
    /// `make_hands` gives, each of its datagrams held back `extra_latency_milliseconds`.
    pub fn poll(
        &mut self,
        host: &mut GameHost,
        seat: MatchSeat,
        make_hands: impl FnOnce() -> BotHands,
        extra_latency_milliseconds: u64,
    ) -> Result<Option<LoadedMatch>, String> {
        if self.fight.is_none() {
            match self.fight_loader.poll(&mut host.files, &mut host.move_catalogs) {
                Ok(Progress::Waiting) => {}
                Ok(Progress::Done(loaded)) => self.fight = Some(loaded.resources),
                Err(error) => return Err(format!("the fight can't be read: {error}")),
            }
        }
        if self.entries.is_none() {
            match host.poll(&mut self.entries_loader) {
                Ok(Progress::Waiting) => {}
                Ok(Progress::Done(entries)) => self.entries = Some(entries),
                Err(error) => return Err(format!("the match's files can't be read: {error}")),
            }
        }
        let (Some(entries), true) = (&self.entries, self.fight.is_some()) else {
            return Ok(None);
        };
        let paths = [self.character_paths[0].as_str(), self.character_paths[1].as_str()];
        let seat_ordered = entries
            .seat_ordered(paths, &self.stage_path)
            .ok_or("the match's files aren't those of its entries")?;
        let resources = self.fight.take().expect("read");
        let (fight, starting) = BotFight::start(
            resources,
            self.parameters,
            &self.description,
            &self.rules,
            seat,
            make_hands(),
            DelayedDatagrams::new(extra_latency_milliseconds),
        )
        .map_err(|error| format!("the fight's session can't start: {error:?}"))?;
        Ok(Some(LoadedMatch {
            fight,
            digests: loaded_digests(seat_ordered, starting),
            rules: self.rules,
        }))
    }
}
