//! [`FightLoader`]: what a fight needs, read when the versus screen starts.

use std::sync::Arc;

use mugen_ai::CharacterBriefs;
use mugen_characters::CharacterData;
use mugen_fight::{
    Controller, EndlessTeam, FightCharacters, FightData, FightScreenDefinition, RootPlayer, TeamMember, Teams,
    ENDLESS_SEATS,
};
use mugen_file_system::{parent_folder, ContentPath, FileCache};
use mugen_fonts::Font;
use mugen_geometry::{CoordinateSpace, Vec2};
use mugen_screens::{
    CharacterReference, GameParameters, PlayedBy, SelectData, SelectedCharacter, SelectedMember, TeamMode, FONT_COUNT,
};
use mugen_sounds::{MusicDefinition, SoundFile};
use mugen_sprites::SpriteFile;
use mugen_stages::{Camera, PlayerSpace, StageDefinition};

use super::fight_sprite_allowance::check_largest_sprites_fit;
use super::output::output_size;
use super::LoadedSeat;
use super::{
    ActionsFormat, CharacterLoader, CharacterShown, CharacterSprites, FightScreenFormat, FileNeed, FileStep, FontNeed,
    FontStep, LoadError, MotifResources, MoveCatalogDesk, MoveCatalogStep, Progress, Slot, SoundFormat, SpriteFormat,
    StageFormat, WhenMissing,
};
use crate::SurvivalRun;

/// What `MatchNo` answers outside arcade mode.
const FIRST_MATCH: i32 = 1;

/// What a fight reads, from when it has loaded until the fight is over.
#[derive(Clone, Debug)]
pub struct FightResources {
    pub stage: StageDefinition,
    pub stage_sprites: Arc<SpriteFile>,
    /// Where the stage is drawn on the output.
    pub stage_space: CoordinateSpace,
    /// Where game units land on the output, on this stage.
    pub player_space: PlayerSpace,
    /// `GameHeight`, as the fight reads it before the camera zooms: the output's height. That is
    /// the game width in the motif's shape, as everything is scaled to the game width and the
    /// screen keeps the shape of the motif laid out on it: a 4:3 motif fights in a 4:3 game
    /// whatever `[Config] GameHeight` says, which only shapes the window. Our own rule where the
    /// two disagree; Ikemen-GO shapes its fight differently, after the stage.
    pub game_height: u32,
    /// Who fights: each root player's side, character, palette, and who plays it.
    pub teams: Teams,
    /// The side `IsHomeTeam` answers 1 for.
    pub home_side: usize,
    /// What `MatchNo` answers.
    pub match_number: i32,
    /// The fight's characters, by the index its players know them by. The same character twice
    /// is read once.
    pub characters: Vec<Arc<CharacterData>>,
    /// The brief of each of them, by the same index: prepared once its catalog is final, its
    /// rehearsal's measurements in, and lent to the fight's computer players with the
    /// characters on each tick.
    pub briefs: CharacterBriefs,
    pub fight_screen: FightScreenDefinition,
    pub fight_sprites: Arc<SpriteFile>,
    /// `fightfx.sff`: the sprites of the sparks hits show, whose actions are the fight screen's
    /// `effects`. A fight goes on without them, showing none.
    pub effects_sprites: Option<Arc<SpriteFile>>,
    /// What `fight.def` names as `snd`, the fight screen's own sounds.
    pub fight_sounds: Option<Arc<SoundFile>>,
    /// What `fight.def` names as `common.snd`: the sounds states name with an `F`, and hits'.
    pub common_sounds: Option<Arc<SoundFile>>,
    /// Each of the fight's characters' own, by its index. The same character twice is the same
    /// file.
    pub character_sounds: Vec<Option<Arc<SoundFile>>>,
    /// The fonts the fight screen uses, by their `fontN` number.
    pub fonts: [Option<Arc<Font>>; FONT_COUNT],
    /// The files this was read from, to let go of with it, but for those of survival's seats.
    pub file_paths: Vec<String>,
    /// Survival's computer team: the number of the member each of its seats holds, `None` for a
    /// seat no member has been read into yet.
    pub seated: [Option<u32>; ENDLESS_SEATS],
    /// The files each seat's member was read from, to let go of when another takes its place.
    pub seat_files: [Vec<String>; ENDLESS_SEATS],
}

/// The sprites a fight shows, for the host to make its images from, once per
/// character.
#[derive(Clone, PartialEq, Debug)]
pub struct FightSprites {
    pub characters: Vec<CharacterSprites>,
    /// Those of survival's computer team's members, each of which goes when another takes its
    /// seat.
    pub seats: Vec<CharacterSprites>,
}

/// What a fight's loading ends with.
#[derive(Clone, Debug)]
pub struct LoadedFight {
    pub resources: FightResources,
    pub sprites: FightSprites,
    /// What its characters were read with otherwise than as written, to tell of.
    pub warnings: Vec<String>,
}

impl FightResources {
    /// Which character's bank a sound of the character at `character` is in: the same file plays
    /// from one bank, the first character's that has it.
    pub fn character_sound_bank(&self, character: usize) -> usize {
        let Some(sounds) = &self.character_sounds[character] else {
            return character;
        };
        self.character_sounds
            .iter()
            .position(|other| other.as_ref().is_some_and(|other| Arc::ptr_eq(other, sounds)))
            .unwrap_or(character)
    }

    /// The display name of the fight's character at `character`.
    pub fn display_name(&self, character: usize) -> &str {
        &self.characters[character].display_name
    }

    /// Whether survival's seat `seat` holds the member numbered `number`.
    pub fn seat_holds(&self, seat: usize, number: u32) -> bool {
        self.seated[seat] == Some(number)
    }

    /// Puts the member `loaded` read into its seat, in place of the one before, and hands back
    /// the sprites to show it with. Says which files the one before was read from that no other
    /// of the fight's characters was.
    pub fn seat_member(&mut self, loaded: LoadedSeat) -> (Vec<CharacterSprites>, Vec<String>) {
        for character in loaded.characters {
            self.characters[character.character] = character.data;
            self.briefs.put(character.character, character.brief);
            self.character_sounds[character.character] = character.sounds;
        }
        let mut sprites = loaded.sprites;
        for character in &mut sprites {
            if let Some(&index) = character.characters.first() {
                character.portraits = self.fight_screen.portrait_sprites(&self.characters[index].animations);
            }
        }
        self.seated[loaded.seat] = Some(loaded.number);
        let before = std::mem::replace(&mut self.seat_files[loaded.seat], loaded.file_paths);
        let released = before
            .into_iter()
            .filter(|path| !self.all_file_paths().any(|other| other == path))
            .collect();
        (sprites, released)
    }

    /// Every file this was read from, those of survival's seats too.
    pub fn all_file_paths(&self) -> impl Iterator<Item = &String> {
        self.file_paths.iter().chain(self.seat_files.iter().flatten())
    }

    /// What `side`'s round win writes, by its member fighting then: in Simul its leader's name and
    /// its partner's, for survival's computer team by seat, else the name of the one who won.
    pub fn win_names(&self, side: usize) -> Vec<Vec<String>> {
        let slots: Vec<usize> = (0..self.teams.roots().len())
            .filter(|slot| self.teams.roots()[*slot].side == side)
            .collect();
        let by_member: Vec<Vec<usize>> = slots
            .iter()
            .map(|slot| self.teams.characters_of(*slot).collect())
            .collect();
        let members = by_member[0].len();
        (0..members)
            .map(|member| {
                by_member
                    .iter()
                    .map(|characters| self.display_name(characters[member]).to_string())
                    .collect()
            })
            .collect()
    }

    /// Where the camera looks when a fight starts, in the coordinates of the stage's background.
    pub fn background_camera_at_start(&self) -> Vec2 {
        let game_width = self.player_space.game_width;
        let start = Camera::new(&self.stage.camera, self.stage.local_scale_in(game_width), game_width);
        self.stage.background_camera(start.position(), game_width)
    }

    /// What a fight's ticks read.
    pub fn data(&self) -> FightData<'_> {
        FightData {
            stage: &self.stage,
            fight_screen: &self.fight_screen,
            characters: FightCharacters::new(self.characters.iter().map(|character| &**character)),
            game_width: self.player_space.game_width,
            game_height: self.game_height,
            player_space: self.player_space,
            teams: self.teams,
            home_side: self.home_side,
            match_number: self.match_number,
        }
    }
}

/// The fight's characters, in the order its players know them by: every character the first
/// side's team picked, in the order picked, then the second side's. One against one, that is
/// each side's own, by side.
pub fn fight_members(parameters: &GameParameters) -> impl Iterator<Item = SelectedMember> + '_ {
    parameters.teams.iter().flat_map(|team| team.members().iter().copied())
}

/// What reads one of the fight's characters: a loader of the teams' characters, shared by the
/// same character twice, or one of a survival seat's own, whose files go when another member
/// takes the seat.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ReadBy {
    Teams,
    Seat(usize),
}

/// One of the fight's characters, as its loader is to read it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TableCharacter {
    pub character: SelectedCharacter,
    pub read_by: ReadBy,
    /// Whether it shows. A seat no member has been drawn for holds the first seat's characters
    /// until one is, and shows nothing.
    pub shown: bool,
}

/// Every one of the fight's characters, in the order its players know them by: the first side's
/// team, then the second's, as [`fight_members`] gives them; survival's computer team as its
/// [`ENDLESS_SEATS`] seats, each its member's characters.
pub(crate) fn fight_table(parameters: &GameParameters, survival: Option<&SurvivalRun>) -> Vec<TableCharacter> {
    let mut table = Vec::new();
    for (side, team) in parameters.teams.iter().enumerate() {
        let endless = survival.filter(|run| run.side != side);
        let Some(run) = endless else {
            table.extend(team.members().iter().map(|member| TableCharacter {
                character: member.character,
                read_by: ReadBy::Teams,
                shown: true,
            }));
            continue;
        };
        let first: Vec<SelectedCharacter> = team.members().iter().map(|member| member.character).collect();
        for seat in 0..ENDLESS_SEATS {
            match run.seats[seat] {
                Some(seated) => table.extend(seated.member.characters().iter().map(|character| TableCharacter {
                    character: *character,
                    read_by: ReadBy::Seat(seat),
                    shown: true,
                })),
                None => table.extend(first.iter().map(|character| TableCharacter {
                    character: *character,
                    read_by: ReadBy::Seat(EndlessTeam::seat_of(0)),
                    shown: false,
                })),
            }
        }
    }
    table
}

/// One loader per character a group of `table` reads, and which one each of the fight's
/// characters is. The same character twice in one group is read once.
pub(crate) fn character_loaders(
    data: &SelectData,
    table: &[TableCharacter],
    motif_folder: &str,
    game_width: u32,
    language: &str,
) -> (Vec<(ReadBy, Slot<CharacterLoader>)>, Vec<usize>) {
    let mut read: Vec<(ReadBy, CharacterReference)> = Vec::new();
    let mut loader_of_character = vec![0; table.len()];
    for (character, entry) in table.iter().enumerate() {
        let key = (entry.read_by, entry.character.reference);
        loader_of_character[character] = read.iter().position(|known| *known == key).unwrap_or_else(|| {
            read.push(key);
            read.len() - 1
        });
    }
    let loaders = read
        .iter()
        .enumerate()
        .map(|(loader, (read_by, reference))| {
            let shown = table
                .iter()
                .enumerate()
                .filter(|(character, entry)| entry.shown && loader_of_character[*character] == loader)
                .map(|(character, entry)| CharacterShown {
                    character,
                    palette: entry.character.palette as usize,
                })
                .collect();
            let reader = CharacterLoader::new(
                &data.characters[reference.0].definition_path,
                shown,
                motif_folder,
                game_width,
                language,
            );
            (*read_by, Slot::Loading(reader))
        })
        .collect();
    (loaders, loader_of_character)
}

/// Who plays a character a team picked, as the fight knows it.
fn controller(played_by: PlayedBy) -> Controller {
    match played_by {
        PlayedBy::Person { input } => Controller::Person { input },
        PlayedBy::Computer { level } => Controller::Computer { level },
    }
}

/// Who fights, from the teams `parameters` hold: each side's leader (P1, P2), a Simul side's
/// partner (P3, P4), and a Turns side's members, in the order of [`fight_table`]. Survival's
/// computer team, on the other side of the run's, is an endless team in its seats.
fn fight_teams(parameters: &GameParameters, survival: Option<&SurvivalRun>) -> Teams {
    let mut roots = Vec::new();
    let mut first_characters = [0; 2];
    let mut next_character = 0;
    let endless_side = survival.map(|run| 1 - run.side);
    for (side, team) in parameters.teams.iter().enumerate() {
        first_characters[side] = next_character;
        let palette_number = |member: SelectedMember| member.character.palette as i32 + 1;
        let leader = team.leader();
        roots.push(RootPlayer {
            character: next_character,
            palette_number: palette_number(leader),
            controller: controller(leader.played_by),
            ..RootPlayer::alone_on(side)
        });
        if team.mode == TeamMode::Simul {
            let partner = team.members()[1];
            roots.push(RootPlayer {
                palette_number: palette_number(partner),
                ..RootPlayer::partner_on(side, next_character + 1, controller(partner.played_by))
            });
        }
        next_character += if endless_side == Some(side) {
            ENDLESS_SEATS * team.members().len()
        } else {
            team.members().len()
        };
    }
    let mut teams = Teams::new(&roots);
    for (side, team) in parameters.teams.iter().enumerate() {
        if team.mode != TeamMode::Turns {
            continue;
        }
        let members: Vec<TeamMember> = team
            .members()
            .iter()
            .enumerate()
            .map(|(index, member)| TeamMember {
                character: first_characters[side] + index,
                palette_number: member.character.palette as i32 + 1,
                controller: controller(member.played_by),
            })
            .collect();
        teams = teams.with_turns(side, &members);
    }
    match endless_side {
        Some(side) => teams.with_endless_team(side),
        None => teams,
    }
}

/// Reads [`FightResources`], a little more each frame. Every file a step can go on
/// without is skipped, but a fight has no use without its stage or its bars' sprites,
/// so those end loading with an error.
pub struct FightLoader {
    /// What the fight's sprite images may take at once: its share of the game's budget.
    sprite_allowance: u64,
    stage: Slot<FileStep<StageFormat>>,
    fight_screen: Slot<FileStep<FightScreenFormat>>,
    stage_sprites: Slot<FileStep<SpriteFormat>>,
    fight_sprites: Slot<FileStep<SpriteFormat>>,
    effects_sprites: Slot<FileStep<SpriteFormat>>,
    effects_animations: Slot<FileStep<ActionsFormat>>,
    fight_sounds: Slot<FileStep<SoundFormat>>,
    common_sounds: Slot<FileStep<SoundFormat>>,
    fonts: Option<[Slot<FontStep>; FONT_COUNT]>,
    /// One per character chosen, with what reads it.
    characters: Vec<(ReadBy, Slot<CharacterLoader>)>,
    /// Their move catalogs, which the fight waits for.
    catalogs: MoveCatalogStep,
    /// Which of `characters` each of the fight's characters is, by its index.
    loader_of_character: Vec<usize>,
    /// Survival's seats as they are read: the number of each one's member.
    seated: [Option<u32>; ENDLESS_SEATS],
    teams: Teams,
    home_side: usize,
    match_number: i32,
    /// What plays in place of the stage's music: arcade mode's opponent's `music`.
    music: Option<MusicDefinition>,
    space: CoordinateSpace,
    /// The motif's `localcoord` width, which `fight.def` is written in.
    motif_width: u32,
    /// The motif's folder, where what `fight.def` names is looked for after its own folder.
    motif_folder: String,
    /// Which of the fight screen's fonts the motif's continue screen writes with, by number: it
    /// draws with the fight's fonts.
    continue_screen_fonts: [bool; FONT_COUNT],
    file_paths: Vec<String>,
}

impl FightLoader {
    /// Starts reading a fight between what `parameters` chose, in survival with the seats of its
    /// `survival` run, whose sprites are to fit in `sprite_allowance` bytes, its stage's camera
    /// zooming out as `forced_stage_zoom_out` forces: `mugen.cfg`'s, or in an online match the
    /// one both peers agreed on.
    pub fn new(
        resources: &MotifResources,
        data: &SelectData,
        parameters: &GameParameters,
        survival: Option<&SurvivalRun>,
        sprite_allowance: u64,
        forced_stage_zoom_out: Option<f32>,
    ) -> Self {
        let stage_path = data.stages[parameters.selected_stage.0].definition_path.as_str();
        let motif = &resources.motif;
        let stage_need = FileNeed::new("the stage", vec![stage_path.to_string()], WhenMissing::Fail);
        let fight_candidates = motif
            .files
            .fight
            .as_deref()
            .map(|written| motif.file_candidates(written))
            .unwrap_or_default();
        let fight_need = FileNeed::new("the fight screen", fight_candidates, WhenMissing::Fail);
        let mut file_paths = stage_need.candidates.clone();
        file_paths.extend(fight_need.candidates.iter().cloned());
        let game_width = output_size(&resources.space).width;
        let table = fight_table(parameters, survival);
        let (characters, loader_of_character) =
            character_loaders(data, &table, motif.folder(), game_width, &resources.config.language);
        let seated = std::array::from_fn(|seat| survival.and_then(|run| run.seats[seat]).map(|seated| seated.number));
        Self {
            sprite_allowance,
            stage: Slot::Loading(FileStep::new(
                Some(stage_need),
                StageFormat {
                    language: resources.config.language.clone(),
                    forced_zoom_out: forced_stage_zoom_out,
                },
            )),
            fight_screen: Slot::Loading(FileStep::new(
                Some(fight_need),
                FightScreenFormat {
                    language: resources.config.language.clone(),
                },
            )),
            stage_sprites: Slot::NotStarted,
            fight_sprites: Slot::NotStarted,
            effects_sprites: Slot::NotStarted,
            effects_animations: Slot::NotStarted,
            fight_sounds: Slot::NotStarted,
            common_sounds: Slot::NotStarted,
            fonts: None,
            characters,
            catalogs: MoveCatalogStep::default(),
            loader_of_character,
            seated,
            teams: fight_teams(parameters, survival),
            home_side: parameters.home_side,
            match_number: parameters.match_number.unwrap_or(FIRST_MATCH),
            music: parameters
                .music_from
                .and_then(|character| data.arcade[character.0].music.as_deref())
                .map(MusicDefinition::looping),
            space: resources.space,
            motif_width: motif.local_size.width,
            motif_folder: motif.folder().to_string(),
            continue_screen_fonts: std::array::from_fn(|number| motif.continue_screen.uses_font(number)),
            file_paths,
        }
    }

    /// Every file it may have asked for so far.
    pub fn file_paths(&self) -> Vec<String> {
        let mut paths = self.file_paths.clone();
        for font in self.fonts.iter().flatten() {
            if let Slot::Loading(step) = font {
                paths.extend(step.candidates().iter().cloned());
            }
        }
        for (_, character) in &self.characters {
            if let Slot::Loading(loader) = character {
                paths.extend(loader.file_paths().iter().cloned());
            }
        }
        paths
    }

    fn sprite_step(&mut self, what: &str, candidates: Vec<String>) -> FileStep<SpriteFormat> {
        self.file_paths.extend(candidates.iter().cloned());
        FileStep::new(Some(FileNeed::new(what, candidates, WhenMissing::Fail)), SpriteFormat)
    }

    /// Asks for what `stage` and `fight_screen` name, once both are read.
    fn start_files(&mut self, stage: &StageDefinition, fight_screen: &FightScreenDefinition) {
        let stage_sprites = self.sprite_step("the stage's sprites", stage.sprite_candidates());
        self.stage_sprites = Slot::Loading(stage_sprites);
        let fight_folder = parent_folder(&fight_screen.path);
        let motif_folder = self.motif_folder.clone();
        // Beside `fight.def`, then beside the motif, then at the root and in `data/`, where
        // Ikemen-GO looks, in that order.
        let beside = ContentPath::Beside {
            folder: fight_folder,
            motif_folder: &motif_folder,
        };
        let sprite_candidates = beside.candidates(&fight_screen.files.sprite_file);
        let fight_sprites = self.sprite_step("the fight screen's sprites", sprite_candidates);
        self.fight_sprites = Slot::Loading(fight_sprites);
        // What a fight can go without: its sounds, and its sparks.
        let mut optional = |what: &str, written: &Option<String>| {
            let need = written.as_deref().map(|written| {
                FileNeed::new(
                    format!("{}: {what}", fight_screen.path),
                    beside.candidates(written),
                    WhenMissing::Skip,
                )
            });
            if let Some(need) = &need {
                self.file_paths.extend(need.candidates.iter().cloned());
            }
            need
        };
        let files = &fight_screen.files;
        let sounds_need = optional("its sounds", &files.sound_file);
        let common_sounds_need = optional("its common sounds", &files.common_sound_file);
        let effects_sprites_need = optional("the sprites of its sparks", &files.effects_sprite_file);
        let effects_animations_need = optional("the actions of its sparks", &files.effects_animation_file);
        self.fight_sounds = Slot::Loading(FileStep::new(sounds_need, SoundFormat));
        self.common_sounds = Slot::Loading(FileStep::new(common_sounds_need, SoundFormat));
        self.effects_sprites = Slot::Loading(FileStep::new(effects_sprites_need, SpriteFormat));
        self.effects_animations = Slot::Loading(FileStep::new(effects_animations_need, ActionsFormat));
        // Every font something draws with, the fight screen or the continue screen, each once; the
        // rest aren't read.
        let continue_screen_fonts = self.continue_screen_fonts;
        self.fonts = Some(std::array::from_fn(|number| {
            let need = fight_screen.files.fonts[number]
                .as_ref()
                .filter(|_| fight_screen.uses_font(number) || continue_screen_fonts[number])
                .map(|written| FontNeed {
                    file: FileNeed::new(
                        format!("{}: the font {}", fight_screen.path, written.file),
                        ContentPath::FontBeside {
                            folder: fight_folder,
                            motif_folder: &motif_folder,
                        }
                        .candidates(&written.file),
                        WhenMissing::Skip,
                    ),
                    height: written.height,
                });
            Slot::Loading(FontStep::new(need))
        }));
    }
}

impl FightLoader {
    /// Moves it on with the files that have arrived and the catalogs that are back. The fight
    /// is loaded once each of its characters has its move catalog too, rehearsed. The error is
    /// also why that will never be: the host can't work in the background, or a worker failed.
    pub fn poll(
        &mut self,
        files: &mut FileCache,
        catalogs: &mut MoveCatalogDesk,
    ) -> Result<Progress<LoadedFight>, LoadError> {
        let stage_read = self.stage.poll(files)?.is_done();
        let fight_screen_read = self.fight_screen.poll(files)?.is_done();
        if !(stage_read && fight_screen_read) {
            return Ok(Progress::Waiting);
        }
        if self.fonts.is_none() {
            let stage = self.stage.take_loaded().expect("a missing stage fails loading");
            let fight_screen = self
                .fight_screen
                .take_loaded()
                .expect("a missing fight.def fails loading");
            self.start_files(&stage, &fight_screen);
            self.stage = Slot::Loaded(Some(stage));
            self.fight_screen = Slot::Loaded(Some(fight_screen));
        }
        // `&=` polls every file each frame, even after one is found waiting.
        let mut done = self.stage_sprites.poll(files)?.is_done();
        done &= self.fight_sprites.poll(files)?.is_done();
        done &= self.fight_sounds.poll(files)?.is_done();
        done &= self.common_sounds.poll(files)?.is_done();
        done &= self.effects_sprites.poll(files)?.is_done();
        done &= self.effects_animations.poll(files)?.is_done();
        let fonts = self.fonts.as_mut().expect("just started");
        for font in fonts.iter_mut() {
            done &= font.poll(files)?.is_done();
        }
        for (_, character) in &mut self.characters {
            done &= character.poll(files)?.is_done();
        }
        if !done {
            return Ok(Progress::Waiting);
        }
        let read = self
            .characters
            .iter_mut()
            .filter_map(|(_, character)| character.loaded_mut());
        if !self.catalogs.poll(read, catalogs)? {
            return Ok(Progress::Waiting);
        }
        let mut stage = self.stage.take_loaded().expect("a missing stage fails loading");
        if let Some(music) = self.music.take() {
            stage.music = Some(music);
        }
        let output = output_size(&self.space);
        let stage_space = stage.space(output);
        let player_space = stage.player_space(output);
        let fonts = fonts.each_mut().map(Slot::take_loaded);
        let read_by: Vec<ReadBy> = self.characters.iter().map(|(read_by, _)| *read_by).collect();
        let mut loaded: Vec<_> = self
            .characters
            .iter_mut()
            .map(|(_, character)| character.take_loaded())
            .collect();
        let mut file_paths = self.file_paths.clone();
        let mut seat_files: [Vec<String>; ENDLESS_SEATS] = Default::default();
        for (character, read_by) in loaded.iter().zip(&read_by) {
            match read_by {
                ReadBy::Teams => file_paths.extend(character.file_paths.iter().cloned()),
                ReadBy::Seat(seat) => seat_files[*seat].extend(character.file_paths.iter().cloned()),
            }
        }
        let characters: Vec<Arc<CharacterData>> = self
            .loader_of_character
            .iter()
            .map(|loader| loaded[*loader].data.clone())
            .collect();
        // Every catalog is final by now: what the rehearsals measured is in.
        let briefs = CharacterBriefs::of(characters.iter().map(|character| &character.moves));
        let character_sounds = self
            .loader_of_character
            .iter()
            .map(|loader| loaded[*loader].sounds.clone())
            .collect();
        let mut fight_screen = self
            .fight_screen
            .take_loaded()
            .expect("a missing fight.def fails loading");
        if let Some(effects) = self.effects_animations.take_loaded() {
            fight_screen.effects = effects;
        }
        // The fight screen is placed in the motif's coordinates alone, its combo counter too, as
        // Ikemen-GO places it: no drawing setting of `mugen.cfg` reaches it.
        fight_screen.local_width = self.motif_width;
        let mut warnings = Vec::new();
        for character in &mut loaded {
            character.sprites.portraits = fight_screen.portrait_sprites(&character.data.animations);
            warnings.append(&mut character.warnings);
        }
        Ok(Progress::Done(LoadedFight {
            warnings,
            resources: FightResources {
                stage,
                stage_sprites: self.stage_sprites.take_loaded().expect("its need fails loading"),
                stage_space,
                player_space,
                game_height: output.height,
                teams: self.teams,
                home_side: self.home_side,
                match_number: self.match_number,
                characters,
                briefs,
                fight_screen,
                fight_sprites: self.fight_sprites.take_loaded().expect("its need fails loading"),
                effects_sprites: self.effects_sprites.take_loaded(),
                fight_sounds: self.fight_sounds.take_loaded(),
                common_sounds: self.common_sounds.take_loaded(),
                character_sounds,
                fonts,
                file_paths,
                seated: self.seated,
                seat_files,
            },
            sprites: {
                let mut sprites = FightSprites {
                    characters: Vec::new(),
                    seats: Vec::new(),
                };
                for (character, read_by) in loaded.into_iter().zip(read_by) {
                    match read_by {
                        ReadBy::Teams => sprites.characters.push(character.sprites),
                        ReadBy::Seat(_) => sprites.seats.push(character.sprites),
                    }
                }
                check_largest_sprites_fit(&sprites, self.sprite_allowance)?;
                sprites
            },
        }))
    }
}
