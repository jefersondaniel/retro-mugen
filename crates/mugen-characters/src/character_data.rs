//! [`CharacterData`]: what a fight reads of a character and never changes.

use mugen_animations::{Animation, AnimationFile, CollisionTable};
use mugen_commands::CommandList;
use mugen_geometry::{CharacterSpace, LocalScale, Size, Vec2};
use mugen_states::CharacterStates;

use crate::{CharacterSize, MoveCatalog, MoveCatalogInput, PlayerConstants, VictoryQuotes};

/// The action a character shows standing.
pub const IDLE_ACTION: i32 = 0;

/// The first `mugenversion` that plays by today's rules. A character older than this plays by
/// WinMUGEN's.
pub const FIRST_CURRENT_RULES_VERSION: f32 = 1.0;

/// What a fight reads of a character.
///
/// All of it is plain data it owns, and with the `serde` feature all of it crosses to a
/// background worker, as bytes where the worker has a memory of its own: a fight nobody
/// watches, such as a rehearsal, runs there on the character itself. Nothing is left out of
/// that form, and nothing may be: a field a tick reads that didn't cross would make such a
/// fight another fight.
#[derive(Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CharacterData {
    /// `localcoord`.
    pub local_size: Size,
    /// `name`, for what asks about it.
    pub name: String,
    /// `displayname`, for what shows it.
    pub display_name: String,
    pub author: String,
    /// `mugenversion`: [`FIRST_CURRENT_RULES_VERSION`] for one put together with
    /// [`new`](Self::new), until its definition says otherwise.
    pub version: f32,
    pub size: CharacterSize,
    pub constants: PlayerConstants,
    pub animations: AnimationFile,
    /// Every element's boxes, in the units of the game it was read for.
    pub collision: CollisionTable,
    /// Where in `animations` the one it starts a fight with is.
    pub idle_animation: usize,
    pub commands: CommandList,
    pub states: CharacterStates,
    /// What it says when it wins a match.
    pub quotes: VictoryQuotes,
    /// Every move buttons can enter, for the computer to plan with. Empty until someone works
    /// it out, with [`catalog_moves`](Self::catalog_moves) or away from the game: a character
    /// only people play needs none.
    pub moves: MoveCatalog,
}

impl CharacterData {
    /// The action a character stands with: action 0, else the lowest it has. `None`
    /// when it has no actions.
    pub fn idle_of(animations: &AnimationFile) -> Option<&Animation> {
        animations.get(IDLE_ACTION).or_else(|| animations.lowest())
    }

    /// Puts a character together, for a game `game_width` wide. `None` when it has no actions
    /// to show.
    pub fn new(
        local_size: Size,
        size: CharacterSize,
        constants: PlayerConstants,
        animations: AnimationFile,
        commands: CommandList,
        states: CharacterStates,
        game_width: u32,
    ) -> Option<Self> {
        let idle = Self::idle_of(&animations)?.number;
        let factors = collision_scale(&size, local_size, game_width);
        Some(Self {
            collision: CollisionTable::new(&animations, factors),
            local_size,
            name: String::new(),
            display_name: String::new(),
            author: String::new(),
            version: FIRST_CURRENT_RULES_VERSION,
            size,
            constants,
            idle_animation: animations.index_of(idle)?,
            animations,
            commands,
            states,
            quotes: VictoryQuotes::default(),
            moves: MoveCatalog::empty(),
        })
    }

    /// Works out its move catalog here and now, for a game `game_width` wide. A game never
    /// does: it hands the same work to a background worker. This is for tests and tools.
    pub fn catalog_moves(&mut self, game_width: u32) {
        self.moves = MoveCatalog::build(&MoveCatalogInput::of(self, game_width));
    }

    /// A character with no states or constants, which only shows `animations`, in a game
    /// `game_width` wide.
    pub fn standing(local_size: Size, size: CharacterSize, animations: AnimationFile, game_width: u32) -> Option<Self> {
        Self::new(
            local_size,
            size,
            PlayerConstants::none(),
            animations,
            CommandList::default(),
            CharacterStates::none(),
            game_width,
        )
    }

    /// Whether it plays by the rules for a character older than 1.0.
    pub fn plays_by_older_rules(&self) -> bool {
        self.version < FIRST_CURRENT_RULES_VERSION
    }

    /// What the character's coordinates are worth in a game `game_width` wide, whatever
    /// the stage's coordinates are.
    pub fn local_scale_in(&self, game_width: u32) -> LocalScale<CharacterSpace> {
        LocalScale::new(game_width, self.local_size.width)
    }
}

/// What a character's collision boxes are scaled by, in a game `game_width` wide: its `xscale`
/// and `yscale` times what its coordinates are worth in the game. Follows Ikemen-GO, which
/// works the product out in 32 bits, the precision the boxes are then scaled in.
fn collision_scale(size: &CharacterSize, local_size: Size, game_width: u32) -> Vec2 {
    size.scale * LocalScale::<CharacterSpace>::new(game_width, local_size.width).factor()
}

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;

    fn data(actions: &str) -> Option<CharacterData> {
        let animations = AnimationFile::from_text(&TextFile::parse(actions));
        CharacterData::standing(Size::new(320, 240), CharacterSize::default(), animations, 320)
    }

    #[test]
    fn it_stands_with_action_zero() {
        let data = data("[Begin Action 5]\n1,0, 0,0, 1\n[Begin Action 0]\n2,0, 0,0, 1\n").unwrap();
        assert_eq!(data.animations.at(data.idle_animation).number, 0);
    }

    #[test]
    fn without_it_it_stands_with_its_lowest_action() {
        let data = data("[Begin Action 7]\n1,0, 0,0, 1\n[Begin Action 5]\n2,0, 0,0, 1\n").unwrap();
        assert_eq!(data.animations.at(data.idle_animation).number, 5);
    }

    #[test]
    fn without_actions_it_cant_stand() {
        assert!(data("").is_none());
    }

    #[test]
    fn its_boxes_follow_its_scale_its_localcoord_and_the_game() {
        let size = CharacterSize {
            scale: Vec2::new(0.5, 2.0),
            ..CharacterSize::default()
        };
        assert_eq!(collision_scale(&size, Size::new(1280, 720), 320), Vec2::new(0.125, 0.5));
        assert_eq!(collision_scale(&size, Size::new(320, 240), 640), Vec2::new(1.0, 4.0));
        let thirds = collision_scale(&CharacterSize::default(), Size::new(960, 720), 320);
        assert_eq!(thirds, Vec2::splat((320.0_f64 / 960.0) as f32), "the ratio, in 32 bits");
    }

    #[test]
    fn its_size_follows_its_localcoord_and_the_output() {
        let data = data("[Begin Action 0]\n1,0, 0,0, 1\n").unwrap();
        assert_eq!(data.local_scale_in(1280).factor(), 4.0);
    }
}
