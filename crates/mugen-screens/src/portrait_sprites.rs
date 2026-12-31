//! [`PortraitSprites`]: which of a character's sprites each portrait of the motif shows.
//!
//! A motif names the sprite of the character each portrait shows: `[Select Info] portrait.spr`
//! the grid's, `pN.face.spr` each player's large one, and `[VS Screen] pN.spr` each side's on the
//! versus screen. Those are read of every character, and a portrait shows nothing of one that
//! lacks the sprite named. Follows Ikemen-GO.
//!
//! The victory screen's portrait, `[Victory Screen] p1.spr`, `9000,2` unless it says, is read on
//! its own when the screen comes.

use mugen_elements::{ElementDefinition, ElementType};
use mugen_sprites::SpriteId;

use crate::{
    LargePortraitPlace, LargePortraitPlaces, SelectScreenDefinition, VersusScreenDefinition, VictoryScreenDefinition,
    LARGE_PORTRAIT, SMALL_PORTRAIT,
};

/// Which character sprite each portrait shows. `None`: the portrait shows nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PortraitSprites {
    /// The grid's small portraits.
    pub grid: Option<SpriteId>,
    /// Each player's large portrait on the select screen.
    pub faces: [Option<SpriteId>; 2],
    /// Each side's portrait on the versus screen.
    pub versus: [Option<SpriteId>; 2],
    /// The victory screen's. `None` when the screen is off or shows no portrait.
    pub victory: Option<SpriteId>,
}

impl Default for PortraitSprites {
    /// What a motif that names no sprites shows.
    fn default() -> Self {
        Self {
            grid: Some(SMALL_PORTRAIT),
            faces: [Some(LARGE_PORTRAIT); 2],
            versus: [Some(LARGE_PORTRAIT); 2],
            victory: None,
        }
    }
}

impl PortraitSprites {
    /// The sprites the motif's portrait elements name.
    pub fn from_screens(
        select: &SelectScreenDefinition,
        versus: &VersusScreenDefinition,
        victory: &VictoryScreenDefinition,
    ) -> Self {
        Self {
            grid: shown_sprite(&select.portrait, SMALL_PORTRAIT),
            faces: select
                .players
                .each_ref()
                .map(|player| shown_sprite(&player.face, LARGE_PORTRAIT)),
            versus: versus
                .players
                .each_ref()
                .map(|player| shown_sprite(&player.portrait, LARGE_PORTRAIT)),
            // Follows Ikemen-GO: whatever sprite it names, the victory screen reads on its own, and
            // shows `FALLBACK_VICTORY_PORTRAIT` for a character without it.
            victory: victory.enabled.then(|| victory.portrait_sprite()).flatten(),
        }
    }

    /// The sprite the large portrait in `place` shows.
    pub fn large_in(&self, place: LargePortraitPlace) -> Option<SpriteId> {
        match place {
            LargePortraitPlace::Face(player) => self.faces[player],
            LargePortraitPlace::Versus(side) => self.versus[side],
        }
    }

    /// The places whose large portrait shows `sprite`.
    pub fn places_showing(&self, sprite: SpriteId) -> LargePortraitPlaces {
        LargePortraitPlace::ALL
            .into_iter()
            .filter(|&place| self.large_in(place) == Some(sprite))
            .collect()
    }

    /// The sprites of the large portraits, the select screen's faces and the versus screen's,
    /// each once: what is read of a character a cursor is on.
    pub fn large(&self) -> Vec<SpriteId> {
        let mut sprites = Vec::new();
        for &sprite in self.faces.iter().chain(&self.versus).flatten() {
            if !sprites.contains(&sprite) {
                sprites.push(sprite);
            }
        }
        sprites
    }

    /// Every sprite the select and versus screens may read of a character, each once, in the
    /// order they read them: the grid's, then the large portraits'. The victory screen's isn't
    /// one, as it is read on its own.
    pub fn read_before_a_fight(&self) -> Vec<SpriteId> {
        let mut sprites = self.large();
        if let Some(grid) = self.grid {
            sprites.retain(|&sprite| sprite != grid);
            sprites.insert(0, grid);
        }
        sprites
    }
}

/// The sprite of the character a portrait element shows: the one it names, or none for one of a
/// negative group, which names no sprite. Follows Ikemen-GO.
///
/// Our own rule: an action, whose character's actions aren't read before the select screen, or a
/// text, shows the portrait's `default` sprite, so the portrait still shows the character.
fn shown_sprite(element: &ElementDefinition, default: SpriteId) -> Option<SpriteId> {
    match element.element_type {
        ElementType::Static(sprite) => (sprite.group >= 0).then_some(sprite),
        ElementType::Animation(_) | ElementType::Text { .. } | ElementType::None => Some(default),
    }
}

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;

    fn read(text: &str) -> PortraitSprites {
        let text = TextFile::parse(text);
        PortraitSprites::from_screens(
            &SelectScreenDefinition::from_text(&text, ""),
            &VersusScreenDefinition::from_text(&text, ""),
            &VictoryScreenDefinition::from_text(&text, ""),
        )
    }

    #[test]
    fn without_sprites_named_the_grid_shows_9000_0_and_the_others_9000_1() {
        assert_eq!(read(""), PortraitSprites::default());
        assert_eq!(read("").large(), vec![LARGE_PORTRAIT]);
    }

    const THIRD_PORTRAIT: SpriteId = SpriteId::new(9000, 2);

    #[test]
    fn each_portrait_shows_the_sprite_it_names() {
        let sprites = read(
            "[Select Info]\nportrait.spr = 9000,1\np1.face.spr = 9000,0\np2.face.spr = 9000,1\n\
             [VS Screen]\np1.spr = 9000,1\np2.spr = 9000,0\n",
        );
        assert_eq!(sprites.grid, Some(LARGE_PORTRAIT));
        assert_eq!(sprites.faces, [Some(SMALL_PORTRAIT), Some(LARGE_PORTRAIT)]);
        assert_eq!(sprites.versus, [Some(LARGE_PORTRAIT), Some(SMALL_PORTRAIT)]);
        assert_eq!(sprites.large(), vec![SMALL_PORTRAIT, LARGE_PORTRAIT]);
        assert_eq!(
            sprites.places_showing(SMALL_PORTRAIT),
            LargePortraitPlaces::from_iter([LargePortraitPlace::Face(0), LargePortraitPlace::Versus(1)])
        );
        assert_eq!(sprites.large_in(LargePortraitPlace::Face(1)), Some(LARGE_PORTRAIT));
    }

    #[test]
    fn a_portrait_may_name_any_sprite_and_a_negative_group_names_none() {
        let sprites = read("[Select Info]\nportrait.spr = 9000,7\np1.face.spr = 9000,2\n[VS Screen]\np2.spr = 10,0\n");
        assert_eq!(sprites.grid, Some(SpriteId::new(9000, 7)));
        assert_eq!(sprites.faces, [Some(THIRD_PORTRAIT), Some(LARGE_PORTRAIT)]);
        assert_eq!(sprites.versus, [Some(LARGE_PORTRAIT), Some(SpriteId::new(10, 0))]);
        let none = read("[Select Info]\nportrait.spr = -1,0\np1.face.spr = -1,0\n[VS Screen]\np2.spr = -1,0\n");
        assert_eq!((none.grid, none.faces[0], none.versus[1]), (None, None, None));
    }

    #[test]
    fn an_animated_portrait_keeps_its_default_sprite() {
        let sprites = read("[Select Info]\nportrait.anim = 30\n[VS Screen]\np1.anim = 31\n");
        assert_eq!(sprites.grid, Some(SMALL_PORTRAIT));
        assert_eq!(sprites.versus[0], Some(LARGE_PORTRAIT));
    }

    #[test]
    fn the_victory_portrait_is_the_sprite_it_names_when_the_screen_is_on() {
        let on = |keys: &str| read(&format!("[Victory Screen]\nenabled = 1\n{keys}\n")).victory;
        assert_eq!(on(""), Some(THIRD_PORTRAIT), "9000,2 by default");
        assert_eq!(on("p1.spr = 9000,1"), Some(LARGE_PORTRAIT));
        assert_eq!(
            on("p1.spr = 9000,7"),
            Some(SpriteId::new(9000, 7)),
            "any sprite: the screen reads its own"
        );
        assert_eq!(on("p1.spr = -1,0"), None, "a negative group names none");
        assert_eq!(
            read("[Victory Screen]\nenabled = 0\np1.spr = 9000,2\n").victory,
            None,
            "off"
        );
    }

    #[test]
    fn what_is_read_before_a_fight_is_each_sprite_named_once() {
        assert_eq!(
            PortraitSprites::default().read_before_a_fight(),
            [SMALL_PORTRAIT, LARGE_PORTRAIT]
        );
        let sprites = read("[Select Info]\nportrait.spr = 9000,1\np2.face.spr = 9000,2\n");
        assert_eq!(sprites.read_before_a_fight(), [LARGE_PORTRAIT, THIRD_PORTRAIT]);
        let no_grid = read("[Select Info]\nportrait.spr = -1,0\n");
        assert_eq!(no_grid.read_before_a_fight(), [LARGE_PORTRAIT]);
        let victory = read("[Victory Screen]\nenabled = 1\np1.spr = 9000,2\n");
        assert_eq!(
            victory.read_before_a_fight(),
            [SMALL_PORTRAIT, LARGE_PORTRAIT],
            "not the victory screen's"
        );
    }
}
