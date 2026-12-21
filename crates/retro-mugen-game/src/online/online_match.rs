//! What two peers build a match from, without any screen: the picks as the wire carries them,
//! the [`MatchDescription`] seat 0 resolves, the [`GameParameters`] and the fight both peers make
//! from it alone, and what they compare before tick 0. A program without screens, such as a bot,
//! calls these as the game does.

use mugen_fight::FightData;
use mugen_random::Random;
use mugen_screens::{
    CharacterReference, GameParameters, PaletteReservations, PlayedBy, SelectData, SelectedCharacter, SelectedMember,
    SelectedTeam, StageBag, StageReference, SELECTABLE_PALETTES,
};
use netplay::rollback::{DEFAULT_INPUT_DELAY, DEFAULT_PREDICTION_WINDOW};
use netplay::{
    ComponentDigest, LoadedComponent, LoadedDigests, MatchDescription, MatchSeat, Pick, Winner, ENTRY_DIGEST_LENGTH,
    MATCH_SEATS,
};

use super::fight_simulation::{state_digest, MatchEnd};
use super::{EntryContents, EntryDigest, EntryKind, GameManifest, OnlineRules, SEAT_ORDERED_ENTRIES};
use crate::CombatScreenState;

/// What stands for the digest of a component whose main file is nowhere.
const MISSING_DIGEST: [u8; ENTRY_DIGEST_LENGTH] = [0; ENTRY_DIGEST_LENGTH];

/// The pick the wire carries for `character` of `data`: its place in the roster, the digest of
/// its manifest entry, and its palette. `None` when the manifest has no entry of it present.
pub fn pick_of(character: SelectedCharacter, data: &SelectData, manifest: &GameManifest) -> Option<Pick> {
    let path = &data.characters.get(character.reference.0)?.definition_path;
    let EntryContents::Present(digest) = manifest.entry(EntryKind::Character, path)?.contents else {
        return None;
    };
    Some(Pick {
        roster_index: character.reference.0 as u32,
        entry_digest: *digest.bytes(),
        palette: u32::from(character.palette),
    })
}

/// The character of `data` a pick from the other peer is of: the one whose manifest entry has its
/// digest, at its roster index when that one has it, else the first that does. The index alone
/// is never trusted: two rosters in another order point at other characters with it. `None` too
/// for an index past the roster, which no peer with this roster sends.
pub fn character_of(pick: &Pick, data: &SelectData, manifest: &GameManifest) -> Option<CharacterReference> {
    let has_digest = |index: usize| {
        data.characters.get(index).is_some_and(|character| {
            manifest
                .entry(EntryKind::Character, &character.definition_path)
                .is_some_and(|entry| {
                    entry.contents == EntryContents::Present(EntryDigest::from_bytes(pick.entry_digest))
                })
        })
    };
    let given = usize::try_from(pick.roster_index).ok()?;
    if given >= data.characters.len() {
        return None;
    }
    if has_digest(given) {
        return Some(CharacterReference(given));
    }
    (0..data.characters.len())
        .find(|&index| has_digest(index))
        .map(CharacterReference)
}

/// The palette a pick shows, as the select screen keeps it: `None` when it is not one a character
/// can be picked with, which no well-behaved peer sends.
pub fn palette_of(pick: &Pick) -> Option<u8> {
    u8::try_from(pick.palette)
        .ok()
        .filter(|&palette| palette < SELECTABLE_PALETTES)
}

/// Both picks with their palettes resolved as the select screen reserves them: seat 0 keeps a
/// palette both want of one character, and seat 1 gets the next free one. A palette
/// [`palette_of`] refuses is asked for as the first.
pub fn resolve_palettes(
    picks: [Pick; MATCH_SEATS],
    characters: [CharacterReference; MATCH_SEATS],
    data: &SelectData,
) -> [Pick; MATCH_SEATS] {
    let mut reservations = PaletteReservations::default();
    let mut resolved = picks;
    for (pick, character) in resolved.iter_mut().zip(characters) {
        let palettes = data.characters[character.0].palettes;
        let wanted = palette_of(pick).unwrap_or_default();
        pick.palette = u32::from(reservations.reserve(character, palettes, wanted));
    }
    resolved
}

/// The stage a quick match is fought on, drawn from its seed among the stages offered. Both peers
/// work it out from the seed alone, so each quick match draws from a bag of its own: unlike a
/// room's matches, a quick match's stage can come again before every stage has come.
pub fn quick_match_stage(seed: u64, data: &SelectData) -> StageReference {
    data.random_stage(&mut StageBag::default(), &mut Random::new(fight_seed(seed)))
}

/// The match seat 0 describes: `picks`, by seat, already resolved, on `stage`, from `seed`, with
/// `rules`, the session's default input delay and prediction window, and `match_sequence`, one
/// more than the last match agreed on this connection.
pub fn describe_match(
    picks: [Pick; MATCH_SEATS],
    stage: StageReference,
    seed: u64,
    rules: &OnlineRules,
    match_sequence: u32,
) -> MatchDescription {
    MatchDescription {
        picks,
        stage: stage.0 as u32,
        seed,
        rules: rules.encode(),
        input_delay: DEFAULT_INPUT_DELAY,
        prediction_window: DEFAULT_PREDICTION_WINDOW,
        match_sequence,
    }
}

/// What the match `description` describes, played by two people, seat 0 on the first side:
/// single fighters, in versus. `None` when a pick, its palette or the stage isn't one of
/// `data`'s, which the manifest's characters are resolved against first.
pub fn match_parameters(
    description: &MatchDescription,
    characters: [CharacterReference; MATCH_SEATS],
    data: &SelectData,
) -> Option<GameParameters> {
    let stage = description.stage as usize;
    if stage >= data.stages.len() || characters.iter().any(|character| character.0 >= data.characters.len()) {
        return None;
    }
    let team = |seat: MatchSeat| {
        Some(SelectedTeam::single(SelectedMember {
            character: SelectedCharacter {
                reference: characters[seat.index()],
                palette: palette_of(description.pick(seat))?,
            },
            played_by: PlayedBy::Person { input: seat.index() },
        }))
    };
    Some(GameParameters {
        teams: [team(MatchSeat::First)?, team(MatchSeat::Second)?],
        selected_stage: StageReference(stage),
        home_side: MatchSeat::First.index(),
        match_number: None,
        music_from: None,
    })
}

/// The `.def` paths of the match's two characters, in seat order, and of its stage.
pub fn match_paths(parameters: &GameParameters, data: &SelectData) -> ([String; MATCH_SEATS], String) {
    let character = |side: usize| {
        let reference = parameters.leader(side).character.reference;
        data.characters[reference.0].definition_path.clone()
    };
    (
        [character(0), character(1)],
        data.stages[parameters.selected_stage.0].definition_path.clone(),
    )
}

/// What the fight's random generator starts from: the low half of the seed, as a generator takes
/// 32 bits.
pub fn fight_seed(seed: u64) -> i32 {
    seed as u32 as i32
}

/// The fight as an online match starts it, the same on both peers: from `description`'s seed and
/// `rules`, with fresh computer seats that know nothing of anyone's habits.
pub fn starting_fight(
    data: FightData,
    parameters: GameParameters,
    description: &MatchDescription,
    rules: &OnlineRules,
) -> CombatScreenState {
    let random = Random::new(fight_seed(description.seed));
    CombatScreenState::new(data, parameters, random, rules.round_time, rules.fight_rules())
}

/// The digest of a fight as it starts, before tick 0.
pub fn starting_digest(fight: &CombatScreenState) -> u64 {
    state_digest(&fight.fight, &fight.computers)
}

/// What a peer tells the other it loaded: each component of `seat_ordered`, as
/// [`MatchEntries::seat_ordered`](super::MatchEntries::seat_ordered) gives them, and the digest
/// of the starting state.
pub fn loaded_digests(seat_ordered: [EntryContents; SEAT_ORDERED_ENTRIES], starting_state: u64) -> LoadedDigests {
    let components = LoadedComponent::ALL
        .into_iter()
        .zip(seat_ordered)
        .map(|(component, contents)| ComponentDigest {
            component,
            digest: match contents {
                EntryContents::Present(digest) => *digest.bytes(),
                EntryContents::Missing => MISSING_DIGEST,
            },
        })
        .collect();
    LoadedDigests {
        components,
        starting_state,
    }
}

/// How the match ended, as the match flow carries it.
pub fn match_result(end: MatchEnd) -> netplay::MatchResult {
    netplay::MatchResult {
        tick: end.tick,
        digest: end.digest,
        winner: match end.winner {
            Some(0) => Winner::FirstSide,
            Some(_) => Winner::SecondSide,
            None => Winner::Draw,
        },
    }
}

// The seat order of the components is the order `seat_ordered` gives its entries in.
const _: () = assert!(LoadedComponent::ALL.len() == SEAT_ORDERED_ENTRIES);

#[cfg(test)]
mod tests {
    use super::*;

    fn pick_with(palette: u32) -> Pick {
        Pick {
            roster_index: 0,
            entry_digest: MISSING_DIGEST,
            palette,
        }
    }

    #[test]
    fn a_palette_no_character_has_is_refused() {
        assert_eq!(palette_of(&pick_with(0)), Some(0));
        let last = u32::from(SELECTABLE_PALETTES) - 1;
        assert_eq!(palette_of(&pick_with(last)), Some(SELECTABLE_PALETTES - 1));
        for hostile in [last + 1, 31, 32, 255, 256, u32::MAX] {
            assert_eq!(palette_of(&pick_with(hostile)), None, "{hostile}");
        }
    }
}
