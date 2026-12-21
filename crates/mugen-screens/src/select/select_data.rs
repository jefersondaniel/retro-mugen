//! [`SelectData`]: the grid and the stage list, once every `.def` has answered.

use mugen_file_system::normalize;
use mugen_random::Random;

use crate::{CellPosition, CharacterLine, SelectCharacter, SelectFile, SelectFileEntry, SelectStage, StageBag};

/// A character, by its place in [`SelectData::characters`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CharacterReference(pub usize);

/// A stage, by its place in [`SelectData::stages`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct StageReference(pub usize);

/// What a cell of the grid holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SelectCell {
    Empty,
    Character(CharacterReference),
    RandomSelect,
}

/// The grid and the stage list. It is fixed before the select screen's first
/// tick, so where a cursor can go never depends on when files arrive.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SelectData {
    pub rows: usize,
    pub columns: usize,
    /// Row after row. Shorter than `rows × columns` when there are few entries.
    cells: Vec<SelectCell>,
    /// Every character that could be read, in the file's order: those of the grid's cells,
    /// then those of the lines past them, which have no cell but which arcade mode and random
    /// picks may choose.
    pub characters: Vec<SelectCharacter>,
    /// The stages offered, then those only arcade mode fights on, then the one to use when
    /// none is offered.
    pub stages: Vec<SelectStage>,
    offered_stages: usize,
    /// What each character's line says for arcade mode, by [`CharacterReference`].
    pub arcade: Vec<ArcadeLine>,
    /// `[Options] arcade.maxmatches`: how many opponents of each order arcade mode fights,
    /// from order 1.
    pub arcade_max_matches: Vec<i32>,
    /// `[Options] team.maxmatches`: the same, for teams of two or more.
    pub team_max_matches: Vec<i32>,
}

/// What a character's line of `select.def` says for arcade mode.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ArcadeLine {
    /// The group the character is fought in. 0 or less: never.
    pub order: i32,
    /// The stage the character is fought on, when its line names one that could be read.
    pub stage: Option<StageReference>,
    /// What plays in place of the stage's music.
    pub music: Option<String>,
}

impl SelectData {
    /// Puts the file's entries into a grid. `characters` has a place for each
    /// entry, empty when its `.def` couldn't be used, which leaves an empty
    /// cell. The characters of entries past the end of the grid are kept without a cell, with
    /// their arcade lines, and a random cell past it is dropped, as Ikemen-GO does. `stages` are
    /// the offered ones that could be read, and `arcade_only_stages` the others arcade mode
    /// fights on; `start_stage` is used when none is offered.
    pub fn new(
        rows: usize,
        columns: usize,
        file: &SelectFile,
        mut characters: Vec<Option<SelectCharacter>>,
        mut stages: Vec<SelectStage>,
        arcade_only_stages: Vec<SelectStage>,
        start_stage: SelectStage,
    ) -> Self {
        let offered_stages = stages.len();
        stages.extend(arcade_only_stages);
        stages.push(start_stage);
        let cell_count = rows.saturating_mul(columns);
        let mut cells = Vec::new();
        let mut kept = Vec::new();
        let mut arcade = Vec::new();
        for (index, entry) in file.entries.iter().enumerate() {
            let cell = match entry {
                SelectFileEntry::RandomSelect => SelectCell::RandomSelect,
                SelectFileEntry::Character(line) => match characters.get_mut(index).and_then(Option::take) {
                    Some(character) => {
                        kept.push(character);
                        arcade.push(arcade_line(line, &stages[..stages.len() - 1]));
                        SelectCell::Character(CharacterReference(kept.len() - 1))
                    }
                    None => SelectCell::Empty,
                },
            };
            if index < cell_count {
                cells.push(cell);
            }
        }
        Self {
            rows,
            columns,
            cells,
            characters: kept,
            stages,
            offered_stages,
            arcade,
            arcade_max_matches: file.arcade_max_matches.clone(),
            team_max_matches: file.team_max_matches.clone(),
        }
    }

    /// What the cell holds. Cells past the file's entries are empty.
    pub fn cell(&self, position: CellPosition) -> SelectCell {
        if position.column >= self.columns || position.row >= self.rows {
            return SelectCell::Empty;
        }
        self.cells
            .get(position.row * self.columns + position.column)
            .copied()
            .unwrap_or(SelectCell::Empty)
    }

    /// Every cell of the grid, with its position.
    pub fn cells(&self) -> impl Iterator<Item = (CellPosition, SelectCell)> + '_ {
        (0..self.rows).flat_map(move |row| {
            (0..self.columns).map(move |column| {
                let position = CellPosition { row, column };
                (position, self.cell(position))
            })
        })
    }

    /// The cell holding a character: none for one past the grid.
    pub fn cell_of(&self, character: CharacterReference) -> Option<CellPosition> {
        self.cells()
            .find(|(_, cell)| *cell == SelectCell::Character(character))
            .map(|(position, _)| position)
    }

    /// How many stages the stage cursor goes through.
    pub fn offered_stage_count(&self) -> usize {
        self.offered_stages
    }

    /// The stage to use when none is offered.
    pub fn start_stage(&self) -> StageReference {
        StageReference(self.stages.len() - 1)
    }

    /// A stage drawn at random among the offered ones from `bag`, so that each comes up before any
    /// comes up again, or the start stage when none is offered. Follows Ikemen-GO.
    pub fn random_stage(&self, bag: &mut StageBag, random: &mut Random) -> StageReference {
        if self.offered_stages == 0 {
            return self.start_stage();
        }
        bag.draw(self.offered_stages, random)
    }
}

/// A line's arcade parameters, its stage found among those read.
fn arcade_line(line: &CharacterLine, stages: &[SelectStage]) -> ArcadeLine {
    let stage = line.stage.as_ref().and_then(|written| {
        let path = normalize(written);
        stages
            .iter()
            .position(|stage| stage.definition_path == path)
            .map(StageReference)
    });
    ArcadeLine {
        order: line.order,
        stage,
        music: line.music.clone(),
    }
}

#[cfg(test)]
mod tests {
    use mugen_text::SourceLocation;

    use super::super::random_pick::RandomPick;
    use super::*;
    use crate::ArcadeRoster;

    /// A grid of one row of two cells, for four lines: the second line's random cell is in it,
    /// the third line's character and the fourth line's random cell are past it.
    const ROWS: usize = 1;
    const COLUMNS: usize = 2;
    const IN_THE_GRID: CharacterReference = CharacterReference(0);
    const PAST_THE_GRID: CharacterReference = CharacterReference(1);
    /// The arcade order of the character past the grid; the one in it is never fought.
    const PAST_THE_GRID_ORDER: i32 = 2;
    const NEVER_FOUGHT: i32 = 0;
    /// The width the characters' portraits were made for.
    const LOCAL_WIDTH: u32 = 320;

    fn character_line(name: &str, order: i32, line: u32) -> SelectFileEntry {
        SelectFileEntry::Character(CharacterLine {
            definition_path: format!("chars/{name}/{name}.def"),
            written_as_folder: false,
            stage: Some(format!("stages/{name}.def")),
            includes_stage: true,
            music: None,
            order,
            location: SourceLocation { line },
        })
    }

    fn character(name: &str) -> SelectCharacter {
        SelectCharacter {
            definition_path: format!("chars/{name}/{name}.def"),
            sprite_file: format!("{name}.sff"),
            name: name.to_string(),
            local_width: LOCAL_WIDTH,
            palette_keymap: Default::default(),
            palettes: 1,
            default_palettes: vec![0],
            intro_storyboard: None,
            ending_storyboard: None,
        }
    }

    fn stage(name: &str) -> SelectStage {
        SelectStage {
            definition_path: format!("stages/{name}.def"),
            name: name.to_string(),
        }
    }

    /// Built field by field, so that nothing but [`SelectData::new`] is under test.
    fn data() -> SelectData {
        let file = SelectFile {
            entries: vec![
                character_line("a", NEVER_FOUGHT, 2),
                SelectFileEntry::RandomSelect,
                character_line("b", PAST_THE_GRID_ORDER, 4),
                SelectFileEntry::RandomSelect,
            ],
            arcade_max_matches: vec![0, 1],
            ..SelectFile::default()
        };
        let characters = vec![Some(character("a")), None, Some(character("b")), None];
        let stages = vec![stage("a"), stage("b")];
        SelectData::new(ROWS, COLUMNS, &file, characters, stages, Vec::new(), stage("start"))
    }

    #[test]
    fn a_character_past_the_grid_is_kept_without_a_cell() {
        let data = data();
        let cells: Vec<SelectCell> = data.cells().map(|(_, cell)| cell).collect();
        assert_eq!(cells, [SelectCell::Character(IN_THE_GRID), SelectCell::RandomSelect]);
        assert_eq!(data.characters.len(), 2);
        assert_eq!(data.characters[PAST_THE_GRID.0].definition_path, "chars/b/b.def");
        assert_eq!(data.cell_of(PAST_THE_GRID), None);
        // Its line is kept for arcade mode, its stage found among those offered.
        let line = &data.arcade[PAST_THE_GRID.0];
        assert_eq!(line.order, PAST_THE_GRID_ORDER);
        let stage = line.stage.expect("its stage is offered");
        assert_eq!(data.stages[stage.0].definition_path, "stages/b.def");
    }

    #[test]
    fn a_character_past_the_grid_can_be_the_arcade_opponent() {
        let data = data();
        let mut random = Random::new(1);
        assert_eq!(ArcadeRoster::new(&data, &mut random).opponents, [PAST_THE_GRID]);
    }

    /// A grid of one row of two cells for four characters of order 1, each on its own line.
    fn four_characters_on_two_cells() -> SelectData {
        let names = ["a", "b", "c", "d"];
        let file = SelectFile {
            entries: names
                .iter()
                .zip(2..)
                .map(|(name, line)| character_line(name, crate::DEFAULT_ORDER, line))
                .collect(),
            arcade_max_matches: vec![names.len() as i32],
            ..SelectFile::default()
        };
        let characters = names.iter().map(|name| Some(character(name))).collect();
        let stages = names.iter().map(|name| stage(name)).collect();
        SelectData::new(ROWS, COLUMNS, &file, characters, stages, Vec::new(), stage("start"))
    }

    #[test]
    fn every_character_is_kept_and_only_the_grids_cells_are_limited() {
        let data = four_characters_on_two_cells();
        let names: Vec<&str> = data
            .characters
            .iter()
            .map(|character| character.name.as_str())
            .collect();
        assert_eq!(names, ["a", "b", "c", "d"]);
        let with_a_cell: Vec<usize> = (0..data.characters.len())
            .filter(|&index| data.cell_of(CharacterReference(index)).is_some())
            .collect();
        assert_eq!(with_a_cell, [0, 1], "rows × columns cells");
        let mut opponents = ArcadeRoster::new(&data, &mut Random::new(1)).opponents;
        opponents.sort_by_key(|character| character.0);
        assert_eq!(
            opponents,
            (0..4).map(CharacterReference).collect::<Vec<_>>(),
            "all four fought"
        );
        let mut pick = RandomPick::default();
        let mut random = Random::new(1);
        let drawn: Vec<CharacterReference> = (0..data.characters.len())
            .filter_map(|_| pick.draw(data.characters.len(), &mut random))
            .collect();
        assert!(
            drawn.contains(&CharacterReference(2)),
            "the third, past the grid: {drawn:?}"
        );
    }

    #[test]
    fn a_random_pick_may_choose_a_character_past_the_grid() {
        let data = data();
        let mut pick = RandomPick::default();
        let mut random = Random::new(1);
        // The bag holds every character once before any comes again.
        let drawn: Vec<CharacterReference> = (0..data.characters.len())
            .filter_map(|_| pick.draw(data.characters.len(), &mut random))
            .collect();
        assert!(drawn.contains(&PAST_THE_GRID), "{drawn:?}");
    }
}
