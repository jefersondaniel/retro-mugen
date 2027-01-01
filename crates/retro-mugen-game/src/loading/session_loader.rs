//! [`SessionLoader`]: `select.def` and the `.def` files it names, all whole, all
//! before the select screen starts: where a cursor can go is fixed from its first
//! tick. Nothing here stops the game: what can't be read leaves an empty cell.
//!
//! A motif's select cache, when it names one, is fetched beside `select.def`. While it matches
//! `select.def` and the language, each character it holds is read from it, and its `.def` isn't
//! fetched. Its stages are read as without it.
//!
//! A character read from its own `.def` has the start of its sprite file read too, for the
//! palettes the file lists ([`ListedPalettesRead`]): the select cache holds them already.

use std::sync::Arc;

use mugen_config::Config;
use mugen_file_system::{FileCache, FileLookup, FirstFound};
use mugen_screens::{
    MotifFile, SelectCache, SelectCacheError, SelectCharacter, SelectData, SelectFile, SelectFileEntry, SelectFileHash,
    SelectStage,
};
use mugen_sprites::SpriteId;
use mugen_text::TextFile;

use super::listed_palettes_read::ListedPalettesRead;
use super::select_outcomes::SelectOutcomes;
use super::{LoadError, LoadStep, NamedAs, Progress, SelectCacheOutcome, SelectOutcome, SelectProblem};

/// What `select.def` is called in messages when no place has it.
const SELECT_FILE_NAME: &str = "select.def";

/// What versus mode reads when it starts, and keeps until it goes back to the title.
#[derive(Clone, PartialEq, Debug)]
pub struct VersusSession {
    pub data: SelectData,
}

/// A `.def` file on its way.
struct DefinitionRead<T> {
    /// Empty when no file is read for this place, such as a random cell.
    path: String,
    read: Option<Option<T>>,
    /// Why it couldn't be used, once it has ended without it.
    problem: Option<SelectProblem>,
    /// Whether what it holds comes from its own file, not from what was known already.
    from_its_file: bool,
}

impl<T> DefinitionRead<T> {
    fn new(path: String) -> Self {
        Self {
            path,
            read: None,
            problem: None,
            from_its_file: true,
        }
    }

    /// A place whose file needn't be read: what it holds is known already.
    fn known(path: String, known: T) -> Self {
        Self {
            path,
            read: Some(Some(known)),
            problem: None,
            from_its_file: false,
        }
    }

    /// A place with nothing to read.
    fn nothing() -> Self {
        Self {
            path: String::new(),
            read: Some(None),
            problem: None,
            from_its_file: false,
        }
    }

    /// Moves the read on, and says whether it has ended.
    fn poll(&mut self, files: &mut FileCache, parse: impl FnOnce(&str, &TextFile) -> Option<T>) -> bool {
        if self.read.is_some() {
            return true;
        }
        // The session's outcomes say what is missing, once each: the host needn't.
        match files.optional_file(&self.path) {
            FileLookup::Pending => return false,
            FileLookup::Missing => self.end_without(SelectProblem::Missing),
            FileLookup::Failed(reason) => self.end_without(SelectProblem::FetchFailed(reason)),
            FileLookup::Ready(bytes) => {
                let parsed = parse(&self.path, &TextFile::from_bytes(&bytes));
                if parsed.is_none() {
                    self.problem = Some(SelectProblem::Unusable);
                }
                self.read = Some(parsed);
                files.release(&self.path);
            }
        }
        true
    }

    fn end_without(&mut self, problem: SelectProblem) {
        self.problem = Some(problem);
        self.read = Some(None);
    }

    fn take(&mut self) -> Option<T> {
        self.read.take().flatten()
    }
}

impl DefinitionRead<SelectCharacter> {
    /// Moves on the read of the palettes the character's sprite file lists, `listing`, once its
    /// `.def` is read, and says whether it has ended. A character the select cache holds came
    /// with them.
    fn poll_listed_palettes(&mut self, listing: &mut Option<ListedPalettesRead>, files: &mut FileCache) -> bool {
        let Some(Some(character)) = self.read.as_mut() else {
            return true;
        };
        if !self.from_its_file {
            return true;
        }
        listing
            .get_or_insert_with(|| ListedPalettesRead::new(character))
            .poll(files, character)
    }
}

/// Everything `select.def` names, being read.
struct DefinitionReads {
    file: SelectFile,
    characters: Vec<DefinitionRead<SelectCharacter>>,
    /// The palettes each character's sprite file lists, on their way once its `.def` is read.
    listed_palettes: Vec<Option<ListedPalettesRead>>,
    stages: Vec<DefinitionRead<SelectStage>>,
    /// The stages only arcade mode fights on.
    arcade_only_stages: Vec<DefinitionRead<SelectStage>>,
}

impl DefinitionReads {
    /// The reads `file` needs: those of the characters `cache` holds are known already.
    fn new(file: SelectFile, cache: Option<&SelectCache>) -> Self {
        let characters = file
            .entries
            .iter()
            .map(|entry| match entry {
                // A character written as a folder names no file: its cell is empty.
                SelectFileEntry::Character(line) if line.written_as_folder => DefinitionRead::nothing(),
                SelectFileEntry::Character(line) => {
                    let path = line.definition_path.clone();
                    match cache.and_then(|cache| cache.character(&path)) {
                        Some(cached) => DefinitionRead::known(path, cached.character.clone()),
                        None => DefinitionRead::new(path),
                    }
                }
                SelectFileEntry::RandomSelect => DefinitionRead::nothing(),
            })
            .collect();
        let listed_palettes = std::iter::repeat_with(|| None).take(file.entries.len()).collect();
        let stages = file.stage_paths().into_iter().map(DefinitionRead::new).collect();
        let arcade_only_stages = file
            .arcade_only_stage_paths()
            .into_iter()
            .map(DefinitionRead::new)
            .collect();
        Self {
            file,
            characters,
            listed_palettes,
            stages,
            arcade_only_stages,
        }
    }

    /// How many characters, once every read has ended, came from their own `.def` files. A row
    /// whose file isn't there, such as `blank` that games write for an empty cell, is no
    /// character, and random and folder rows read nothing.
    fn characters_read_directly(&self) -> usize {
        self.characters
            .iter()
            .filter(|read| read.from_its_file && matches!(read.read, Some(Some(_))))
            .count()
    }
}

/// The select cache, as far as it has come.
enum SelectCacheRead {
    /// The motif names none.
    NotNamed,
    /// Its file has been read, at `path`.
    Read {
        path: String,
        read: Result<Box<SelectCache>, SelectCacheError>,
    },
    /// It can't be used, before it is read.
    Ignored { path: String, reason: String },
}

/// Reads what a [`VersusSession`] holds, a little more each frame.
pub struct SessionLoader {
    rows: usize,
    columns: usize,
    start_stage: String,
    /// `mugen.cfg`'s language, which picks the sections `select.def` and the files it names are
    /// read from.
    language: String,
    select_candidates: Vec<String>,
    /// Where the motif's select cache may be: none when it names none.
    select_cache_candidates: Vec<String>,
    /// The sprites the motif's portraits show, which its select cache has to be made from.
    portraits: Vec<SpriteId>,
    /// `select.def`, once read, until the select cache is too.
    select_file: Option<SelectFile>,
    /// The hash of `select.def`'s bytes, when a select cache is named and they were read.
    select_file_hash: Option<SelectFileHash>,
    select_cache_read: Option<SelectCacheRead>,
    select_cache: Option<SelectCacheOutcome>,
    reads: Option<DefinitionReads>,
    outcomes: SelectOutcomes,
}

impl SessionLoader {
    pub fn new(config: &Config, motif: &MotifFile) -> Self {
        let select = &motif.select;
        let select_candidates = motif
            .files
            .select
            .as_ref()
            .map(|written| motif.file_candidates(written))
            .unwrap_or_default();
        let select_cache_candidates = motif
            .files
            .select_cache
            .as_ref()
            .map(|written| motif.file_candidates(written))
            .unwrap_or_default();
        Self {
            rows: select.rows,
            columns: select.columns,
            start_stage: config.start_stage.clone(),
            language: config.language.clone(),
            select_candidates,
            select_cache_candidates,
            portraits: motif.portrait_sprites.read_before_a_fight(),
            select_file: None,
            select_file_hash: None,
            select_cache_read: None,
            select_cache: None,
            reads: None,
            outcomes: SelectOutcomes::default(),
        }
    }

    /// What came of the motif's select cache, once the session has loaded: the cache itself when
    /// it is used, to draw the portraits it holds.
    pub fn take_select_cache(&mut self) -> Option<SelectCacheOutcome> {
        self.select_cache.take()
    }

    /// The motif's select cache, read once found.
    fn read_select_cache(&mut self, files: &mut FileCache) -> Option<SelectCacheRead> {
        if self.select_cache_candidates.is_empty() {
            return Some(SelectCacheRead::NotNamed);
        }
        // Kept, as its portraits are decoded from it as they show: where the host maps it, the
        // session holds none of it in memory.
        match files.first_found_kept(&self.select_cache_candidates) {
            FirstFound::Pending => None,
            FirstFound::Missing => Some(SelectCacheRead::Ignored {
                path: self.select_cache_candidates[0].clone(),
                reason: format!("it is at none of {}", self.select_cache_candidates.join(", ")),
            }),
            FirstFound::Failed { path, reason } => Some(SelectCacheRead::Ignored {
                path: path.to_string(),
                reason: format!("fetching it failed: {reason}"),
            }),
            FirstFound::Ready { path, bytes } => {
                let path = path.to_string();
                let read = SelectCache::from_bytes(bytes).map(Box::new);
                files.release(&path);
                Some(SelectCacheRead::Read { path, read })
            }
        }
    }

    /// Whether the select cache read is used: only while it matches `select.def`, the language
    /// and the sprites the motif's portraits show.
    fn settle_select_cache(&self, read: SelectCacheRead) -> SelectCacheOutcome {
        let (path, read) = match read {
            SelectCacheRead::NotNamed => return SelectCacheOutcome::NotNamed,
            SelectCacheRead::Ignored { path, reason } => return SelectCacheOutcome::Ignored { path, reason },
            SelectCacheRead::Read { path, read } => (path, read),
        };
        let Some(hash) = self.select_file_hash else {
            return SelectCacheOutcome::Ignored {
                path,
                reason: "select.def couldn't be read to match it with".to_string(),
            };
        };
        match read.and_then(|cache| cache.check(hash, &self.language, &self.portraits).map(|()| cache)) {
            Ok(cache) => SelectCacheOutcome::Used {
                path,
                cache: Arc::from(cache),
                characters_read_directly: 0,
            },
            Err(error) => SelectCacheOutcome::Ignored {
                path,
                reason: error.to_string(),
            },
        }
    }

    /// What couldn't be used, once the session has loaded: one outcome a file, whatever the
    /// number of lines naming it.
    pub fn take_outcomes(&mut self) -> Vec<SelectOutcome> {
        std::mem::take(&mut self.outcomes).into_outcomes()
    }

    /// `select.def`.
    fn read_select_file(&mut self, files: &mut FileCache) -> Option<SelectFile> {
        let file = match files.first_found(&self.select_candidates) {
            FirstFound::Pending => return None,
            FirstFound::Missing => {
                self.outcomes.add_select_file(
                    SELECT_FILE_NAME.to_string(),
                    SelectProblem::MissingFromEach(self.select_candidates.clone()),
                );
                SelectFile::default()
            }
            FirstFound::Failed { path, reason } => {
                self.outcomes
                    .add_select_file(path.to_string(), SelectProblem::FetchFailed(reason));
                SelectFile::default()
            }
            FirstFound::Ready { path, bytes } => {
                if !self.select_cache_candidates.is_empty() {
                    self.select_file_hash = Some(SelectFileHash::of(&bytes));
                }
                let file = SelectFile::from_text(&TextFile::from_bytes(&bytes), &self.language);
                let path = path.to_string();
                files.release(&path);
                file
            }
        };
        // Every line of `[Characters]` is kept, past the grid's rows times columns too, and so is
        // the stage each names: they are all read and told of, as Ikemen-GO reads them. A
        // character past the grid has no cell, but arcade mode and random picks may choose it.
        for stage in &file.folder_stages {
            self.outcomes
                .add_line(&stage.path, SelectProblem::WrittenAsFolder, NamedAs::Stage, stage.line);
        }
        for character in file.character_lines().filter(|line| line.written_as_folder) {
            self.outcomes.add_line(
                &character.definition_path,
                SelectProblem::WrittenAsFolder,
                NamedAs::Character,
                character.line(),
            );
        }
        Some(file)
    }

    /// Adds what each read that ended without its file left out.
    fn add_outcomes(outcomes: &mut SelectOutcomes, reads: &DefinitionReads) {
        let character_lines = reads.file.entries.iter().zip(&reads.characters);
        for (entry, read) in character_lines {
            if let (SelectFileEntry::Character(line), Some(problem)) = (entry, &read.problem) {
                outcomes.add_line(&read.path, problem.clone(), NamedAs::Character, line.line());
            }
        }
        for read in reads.stages.iter().chain(&reads.arcade_only_stages) {
            if let Some(problem) = &read.problem {
                outcomes.add_stage(&reads.file, &read.path, problem.clone());
            }
        }
    }
}

impl LoadStep for SessionLoader {
    type Output = VersusSession;

    fn poll(&mut self, files: &mut FileCache) -> Result<Progress<VersusSession>, LoadError> {
        if self.reads.is_none() {
            // select.def and the select cache are asked for on the same poll, so they travel at
            // once.
            if self.select_file.is_none() {
                self.select_file = self.read_select_file(files);
            }
            if self.select_cache_read.is_none() {
                self.select_cache_read = self.read_select_cache(files);
            }
            if self.select_file.is_none() || self.select_cache_read.is_none() {
                return Ok(Progress::Waiting);
            }
            let file = self.select_file.take().expect("just read");
            let read = self.select_cache_read.take().expect("just read");
            let outcome = self.settle_select_cache(read);
            let reads = DefinitionReads::new(file, outcome.cache().map(Arc::as_ref));
            self.select_cache = Some(outcome);
            self.reads = Some(reads);
        }
        let language = &self.language;
        let reads = self.reads.as_mut().expect("just made");
        // Every file is asked for on the first poll, so they all travel at once.
        let mut done = true;
        let character_reads = reads.characters.iter_mut().zip(&mut reads.listed_palettes);
        for (read, listing) in character_reads {
            done &= read.poll(files, |path, text| SelectCharacter::from_text(path, text, language))
                && read.poll_listed_palettes(listing, files);
        }
        for read in reads.stages.iter_mut().chain(&mut reads.arcade_only_stages) {
            done &= read.poll(files, |path, text| Some(SelectStage::from_text(path, text, language)));
        }
        if !done {
            return Ok(Progress::Waiting);
        }
        if let Some(SelectCacheOutcome::Used {
            characters_read_directly,
            ..
        }) = &mut self.select_cache
        {
            *characters_read_directly = reads.characters_read_directly();
        }
        Self::add_outcomes(&mut self.outcomes, reads);
        let characters = reads.characters.iter_mut().map(DefinitionRead::take).collect();
        let stages = reads.stages.iter_mut().filter_map(DefinitionRead::take).collect();
        let arcade_only_stages = reads
            .arcade_only_stages
            .iter_mut()
            .filter_map(DefinitionRead::take)
            .collect();
        let start_stage = SelectStage {
            definition_path: self.start_stage.clone(),
            name: self.start_stage.clone(),
        };
        Ok(Progress::Done(VersusSession {
            data: SelectData::new(
                self.rows,
                self.columns,
                &reads.file,
                characters,
                stages,
                arcade_only_stages,
                start_stage,
            ),
        }))
    }
}

#[cfg(test)]
mod tests {
    use mugen_file_system::FileAnswer;

    use super::*;

    /// A loader of a grid of one cell, whose `select.def` is at `data/select.def`.
    fn loader_of_one_cell() -> SessionLoader {
        SessionLoader {
            rows: 1,
            columns: 1,
            start_stage: "stages/start.def".to_string(),
            language: "en".to_string(),
            select_candidates: vec!["data/select.def".to_string()],
            select_cache_candidates: Vec::new(),
            portraits: Vec::new(),
            select_file: None,
            select_file_hash: None,
            select_cache_read: None,
            select_cache: None,
            reads: None,
            outcomes: SelectOutcomes::default(),
        }
    }

    #[test]
    fn lines_past_the_grid_are_kept_and_told_of_with_the_stages_they_name() {
        let mut loader = loader_of_one_cell();
        let mut files = FileCache::new();
        assert!(loader.read_select_file(&mut files).is_none(), "on its way");
        let select = b"[Characters]\none, stages/a.def\ntwo, stages/\nthree/, stages/b.def\n";
        for request in files.take_requests() {
            files.complete(request, FileAnswer::Found(select.as_slice().into()));
        }
        let file = loader.read_select_file(&mut files).expect("read");
        let paths: Vec<&str> = file
            .character_lines()
            .map(|line| line.definition_path.as_str())
            .collect();
        assert_eq!(paths, ["chars/one/one.def", "chars/two/two.def", "three/"]);
        let told: Vec<(String, SelectProblem)> = loader
            .take_outcomes()
            .into_iter()
            .map(|outcome| (outcome.path, outcome.problem))
            .collect();
        assert_eq!(
            told,
            [
                ("stages/".to_string(), SelectProblem::WrittenAsFolder),
                ("three/".to_string(), SelectProblem::WrittenAsFolder),
            ],
            "the second and third lines are past the one cell"
        );
    }

    #[test]
    fn the_select_cache_is_asked_for_as_a_file_that_is_kept() {
        let mut loader = SessionLoader {
            select_cache_candidates: vec!["data/select.cache".to_string()],
            ..loader_of_one_cell()
        };
        let mut files = FileCache::new();
        assert!(matches!(loader.poll(&mut files), Ok(Progress::Waiting)));
        let asked = files.take_requests();
        let kept = |path: &str| {
            asked
                .iter()
                .find(|request| request.path == path)
                .map(|request| request.kept)
        };
        assert_eq!(kept("data/select.cache"), Some(true), "the host may map it");
        assert_eq!(kept("data/select.def"), Some(false));
    }

    #[test]
    fn only_characters_read_from_their_own_files_are_counted_outside_the_cache() {
        let select = TextFile::parse("[Characters]\nkfm\nblank\nrandomselect\nchars/\n");
        let mut reads = DefinitionReads::new(SelectFile::from_text(&select, "en"), None);
        let definition = TextFile::parse("[Files]\nsprite = kfm.sff\n");
        let kfm = SelectCharacter::from_text("chars/kfm/kfm.def", &definition, "en");
        assert!(kfm.is_some());
        reads.characters[0].read = Some(kfm);
        // `blank` names a file no game has: its read ends with nothing.
        reads.characters[1].read = Some(None);
        assert_eq!(reads.characters_read_directly(), 1);
    }
}
