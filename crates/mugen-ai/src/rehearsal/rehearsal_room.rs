//! [`RehearsalRoom`]: where a rehearsal is held, which is nowhere a game has.
//!
//! A flat stage with nothing on it, wider than anything walks, and rounds that start at once.
//! It is the same for every character and every game, so that what a character measures
//! doesn't depend on the stage it is about to fight on.

use mugen_characters::CharacterData;
use mugen_geometry::Size;
use mugen_stages::StageDefinition;
use mugen_text::TextFile;

use mugen_fight::{FightData, FightScreenDefinition};

/// The stage: the two start five eighths of the screen apart, which leaves room behind each on
/// the screen and most attacks short of the other, and neither the camera nor the stage's
/// ends stop anyone before the screen's edges do.
const STAGE: &str = "\
[Info]
name = \"Rehearsal\"
[Camera]
boundleft = -2000
boundright = 2000
[PlayerInfo]
p1startx = -100
p1facing = 1
p2startx = 100
p2facing = -1
leftbound = -4000
rightbound = 4000
[BGdef]
";

/// Rounds that start at once.
const FIGHT_SCREEN: &str = "\
[Round]
start.waittime = 1
ctrl.time = 0
callfight.time = 0
";

/// The height of a game `width` wide: the room is four to three, as the stock screen is.
const fn height_of(width: u32) -> u32 {
    width * 3 / 4
}

/// The stage and the fight screen of a rehearsal.
pub(crate) struct RehearsalRoom {
    stage: StageDefinition,
    fight_screen: FightScreenDefinition,
    game_size: Size,
}

impl RehearsalRoom {
    /// The room, for a game `game_width` wide.
    pub fn new(game_width: u32) -> Self {
        Self {
            stage: StageDefinition::from_text("rehearsal.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE),
            fight_screen: FightScreenDefinition::from_text("rehearsal-fight.def", &TextFile::parse(FIGHT_SCREEN)),
            game_size: Size::new(game_width, height_of(game_width)),
        }
    }

    /// `character` against a copy of itself here, each side played by buttons.
    pub fn data<'a>(&'a self, character: &'a CharacterData) -> FightData<'a> {
        FightData::versus(&self.stage, &self.fight_screen, [character, character], self.game_size)
    }
}
