//! [`SeatLoader`]: the characters of one member of survival's computer team, read into its seat
//! of the fight's characters while the fight goes on.

use std::sync::Arc;

use mugen_ai::CharacterBrief;
use mugen_characters::CharacterData;
use mugen_file_system::FileCache;
use mugen_sounds::SoundFile;

use super::fight_loader::{character_loaders, ReadBy, TableCharacter};
use super::output::output_size;
use super::{
    CharacterLoader, CharacterSprites, FightResources, LoadError, MotifResources, MoveCatalogDesk, MoveCatalogStep,
    Progress, Slot,
};
use crate::SeatedMember;
use mugen_screens::SelectData;

/// One of the fight's characters a seat's member is, read.
#[derive(Clone, Debug)]
pub struct SeatCharacter {
    /// Its index among the fight's characters.
    pub character: usize,
    pub data: Arc<CharacterData>,
    /// Its brief, prepared once its catalog is final, to take its place among the fight's.
    pub brief: CharacterBrief,
    pub sounds: Option<Arc<SoundFile>>,
}

/// A member read into its seat.
#[derive(Clone, Debug)]
pub struct LoadedSeat {
    pub seat: usize,
    /// The member's number, from 0 for the first the computer's team fought with.
    pub number: u32,
    pub characters: Vec<SeatCharacter>,
    /// For the host to make their images from.
    pub sprites: Vec<CharacterSprites>,
    /// The whole files they were read from.
    pub file_paths: Vec<String>,
    /// What they were read with otherwise than as written, to tell of.
    pub warnings: Vec<String>,
}

/// Reads a member of survival's computer team into its seat: each of its characters once, as
/// the fight's characters at the seat's indexes.
pub struct SeatLoader {
    seat: usize,
    number: u32,
    /// The fight's characters it reads, by index.
    indexes: Vec<usize>,
    loaders: Vec<Slot<CharacterLoader>>,
    /// Their move catalogs, which the member waits for. They are worked out on the host's
    /// background workers, rehearsals and all, so the fight being played keeps its frames.
    catalogs: MoveCatalogStep,
    /// Which of `loaders` each of `indexes` is.
    loader_of_index: Vec<usize>,
}

impl SeatLoader {
    /// Starts reading `seated` into `seat` of `fight`'s computer team.
    pub fn new(
        resources: &MotifResources,
        data: &SelectData,
        fight: &FightResources,
        seat: usize,
        seated: SeatedMember,
    ) -> Self {
        let seats = fight.teams.endless().expect("a survival fight has seats");
        let count = fight.teams.count_on(seats.side);
        let indexes: Vec<usize> = (0..count).map(|index| seats.character(seat, index, count)).collect();
        // The table it reads from has the whole fight's room, so that the palettes of each
        // character fall at its own index, and only the seat's characters in it show.
        let characters = seated.member.characters();
        let mut table = vec![
            TableCharacter {
                character: characters[0],
                read_by: ReadBy::Teams,
                shown: false,
            };
            fight.characters.len()
        ];
        for (index, character) in indexes.iter().zip(characters) {
            table[*index] = TableCharacter {
                character: *character,
                read_by: ReadBy::Seat(seat),
                shown: true,
            };
        }
        let game_width = output_size(&resources.space).width;
        let (loaders, loader_of_character) = character_loaders(
            data,
            &table,
            resources.motif.folder(),
            game_width,
            &resources.config.language,
        );
        // Only the loaders of the seat's characters are kept, and polled.
        let mut kept = Vec::new();
        let mut kept_of_loader = vec![None; loaders.len()];
        for (loader, (read_by, reader)) in loaders.into_iter().enumerate() {
            if read_by == ReadBy::Seat(seat) {
                kept_of_loader[loader] = Some(kept.len());
                kept.push(reader);
            }
        }
        let loader_of_index = indexes
            .iter()
            .map(|index| kept_of_loader[loader_of_character[*index]].expect("a seat's character is read"))
            .collect();
        Self {
            seat,
            number: seated.number,
            indexes,
            loaders: kept,
            catalogs: MoveCatalogStep::default(),
            loader_of_index,
        }
    }

    pub fn seat(&self) -> usize {
        self.seat
    }

    pub fn number(&self) -> u32 {
        self.number
    }

    /// Every whole file it may have asked for so far.
    pub fn file_paths(&self) -> Vec<String> {
        let mut paths = Vec::new();
        for loader in &self.loaders {
            if let Slot::Loading(loader) = loader {
                paths.extend(loader.file_paths().iter().cloned());
            }
        }
        paths
    }
}

impl SeatLoader {
    /// Moves it on with the files that have arrived and the catalogs that are back. The member
    /// is read once each of its characters has its move catalog too.
    pub fn poll(
        &mut self,
        files: &mut FileCache,
        catalogs: &mut MoveCatalogDesk,
    ) -> Result<Progress<LoadedSeat>, LoadError> {
        let mut done = true;
        for loader in &mut self.loaders {
            done &= loader.poll(files)?.is_done();
        }
        if !done {
            return Ok(Progress::Waiting);
        }
        let read = self.loaders.iter_mut().filter_map(Slot::loaded_mut);
        if !self.catalogs.poll(read, catalogs)? {
            return Ok(Progress::Waiting);
        }
        let loaded: Vec<_> = self.loaders.iter_mut().map(Slot::take_loaded).collect();
        let characters = self
            .indexes
            .iter()
            .zip(&self.loader_of_index)
            .map(|(index, loader)| SeatCharacter {
                character: *index,
                data: loaded[*loader].data.clone(),
                brief: CharacterBrief::of(&loaded[*loader].data.moves),
                sounds: loaded[*loader].sounds.clone(),
            })
            .collect();
        let file_paths = loaded
            .iter()
            .flat_map(|character| character.file_paths.iter().cloned())
            .collect();
        let warnings = loaded
            .iter()
            .flat_map(|character| character.warnings.iter().cloned())
            .collect();
        Ok(Progress::Done(LoadedSeat {
            warnings,
            seat: self.seat,
            number: self.number,
            characters,
            sprites: loaded.into_iter().map(|character| character.sprites).collect(),
            file_paths,
        }))
    }
}
