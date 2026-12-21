//! [`FightScreenFace`]: one player's part of `[Face]`, `[Simul Face]` or `[Turns Face]`.

use mugen_animations::AnimationFile;
use mugen_elements::{ElementDefinition, ElementState, ElementType};
use mugen_geometry::{IVec2, Vec2};
use mugen_text::{TextSection, ValueSource};

use super::player_keys;
use crate::FightCharacters;

/// How many elements can go behind a face or a row of teammates: the older `bg`, then `bg0`,
/// `bg1` and `bg2`. One more than behind a bar, which has no `bg`.
pub const FACE_BACKGROUND_ELEMENT_COUNT: usize = 4;

/// What a face's backgrounds are read from, in the order they are drawn.
const BACKGROUND_KEYS: [&str; FACE_BACKGROUND_ELEMENT_COUNT] = ["bg", "bg0", "bg1", "bg2"];

/// A player's portrait and what goes behind it.
#[derive(Clone, PartialEq, Debug)]
pub struct FightScreenFace {
    /// `pos`, in motif pixels.
    pub position: IVec2,
    /// What goes behind the portrait: see [`read_backgrounds`].
    pub backgrounds: [ElementDefinition; FACE_BACKGROUND_ELEMENT_COUNT],
    /// `face`: the portrait, a sprite of the player's character. One written as an `anim` plays
    /// that action of the character's own animations, not the fight screen's. Ikemen-GO reads only
    /// `face.spr`; that motifs animate it so is what their authors tell each other:
    /// - <https://mugenguild.com/forum/topics/different-portrait-standards--34256.msg324323.html#msg324323>
    /// - <https://mugenguild.com/forum/topics/need-help-livebarsanimated-portraits-68716.msg569314.html#msg569314>
    pub portrait: ElementDefinition,
}

/// What changes in a face.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FaceState {
    pub backgrounds: [ElementState; FACE_BACKGROUND_ELEMENT_COUNT],
    /// The portrait's picture.
    pub portrait: ElementState,
}

impl FightScreenFace {
    /// Reads the keys of the player numbered `player_number`, from 1: `p1.pos` and the rest.
    pub(crate) fn from_section(section: &TextSection, player_number: usize) -> Self {
        let player = player_keys(player_number);
        Self {
            position: section.get_or(&format!("{player}.pos"), IVec2::ZERO),
            backgrounds: read_backgrounds(section, &player),
            portrait: ElementDefinition::from_section(section, &format!("{player}.face")),
        }
    }

    /// Where its elements are drawn from, in motif pixels.
    pub fn anchor(&self) -> Vec2 {
        self.position.as_vec2()
    }
}

/// What goes behind a face or a place of teammates, of the keys that start with `prefix`: the
/// older `bg`, then `bg0`, `bg1` and `bg2`, each an element of its own keys, in the order they
/// are drawn. Follows Ikemen-GO, which reads and draws all four, `bg` under the others.
pub(crate) fn read_backgrounds(
    section: &TextSection,
    prefix: &str,
) -> [ElementDefinition; FACE_BACKGROUND_ELEMENT_COUNT] {
    BACKGROUND_KEYS.map(|key| ElementDefinition::from_section(section, &format!("{prefix}.{key}")))
}

impl FaceState {
    /// One tick of the backgrounds, whose actions are the fight screen's `animations`, and of the
    /// portrait, for the player now at `character`. Follows Ikemen-GO: they move on every tick
    /// the fight screen steps, whether or not `NoBarDisplay` hides it.
    pub(crate) fn step(
        &mut self,
        face: &FightScreenFace,
        animations: &AnimationFile,
        characters: &FightCharacters,
        character: usize,
    ) {
        for (background, state) in face.backgrounds.iter().zip(&mut self.backgrounds) {
            background.step_animation(animations, state);
        }
        if let ElementType::Animation(_) = face.portrait.element_type {
            // A character the fight doesn't hold has no actions to play.
            if let Some(character) = characters.iter().nth(character) {
                face.portrait.step_animation(&character.animations, &mut self.portrait);
            }
        }
    }
}

crate::digest_fields!(FaceState { backgrounds, portrait });

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;

    /// The backgrounds of `prefix` in `[Face]` of `keys`.
    fn backgrounds(keys: &str, prefix: &str) -> [ElementDefinition; FACE_BACKGROUND_ELEMENT_COUNT] {
        let file = TextFile::parse(&format!("[Face]\n{keys}"));
        read_backgrounds(file.section("Face").unwrap(), prefix)
    }

    /// The element `prefix` of `[Face]` of `keys`, read on its own.
    fn element(keys: &str, prefix: &str) -> ElementDefinition {
        let file = TextFile::parse(&format!("[Face]\n{keys}"));
        ElementDefinition::from_section(file.section("Face").unwrap(), prefix)
    }

    /// The elements of `keys` read on their own, one per key, in the order they are drawn.
    fn each_on_its_own(keys: &str, prefix: &str) -> [ElementDefinition; FACE_BACKGROUND_ELEMENT_COUNT] {
        BACKGROUND_KEYS.map(|key| element(keys, &format!("{prefix}.{key}")))
    }

    #[test]
    fn an_old_background_key_is_the_first_background() {
        let keys = "p1.bg.spr = 50,0\np1.bg.facing = -1\n";
        let read = backgrounds(keys, "p1");
        assert_eq!(read[0], element(keys, "p1.bg"));
        assert!(read[1..].iter().all(|background| !background.draws_something()));
    }

    #[test]
    fn an_old_background_goes_under_the_new_ones_each_with_its_own_keys() {
        let keys = "p1.bg.spr = 50,0\np1.bg.offset = 1,2\np1.bg0.spr = 60,0\np1.bg0.layerno = 1\n\
                    p1.bg1.anim = 51\n";
        let read = backgrounds(keys, "p1");
        assert_eq!(read, each_on_its_own(keys, "p1"));
        assert_eq!(read[0].layer, 0, "nothing of bg0's is taken");
        assert!(!read[3].draws_something(), "bg2 is not written");
    }

    #[test]
    fn an_old_background_with_only_a_font_is_an_element_as_the_new_ones_are() {
        let keys = "p1.bg.font = 7,0,0\np1.bg.text = \"READY\"\np1.bg0.spr = 60,0\n";
        let read = backgrounds(keys, "p1");
        assert_eq!(read[0], element(keys, "p1.bg"));
        assert_eq!(read[1], element(keys, "p1.bg0"));
    }

    #[test]
    fn an_element_writing_more_than_one_kind_is_read_as_it_is_on_its_own() {
        // Which kind wins is the element's own reading: the background takes it whole.
        let keys = "p1.bg.spr = 50,0\np1.bg.anim = 51\np1.bg.font = 1,0\np1.bg.text = \"A\"\n";
        assert_eq!(backgrounds(keys, "p1")[0], element(keys, "p1.bg"));
    }

    #[test]
    fn when_all_four_draw_all_four_are_kept_in_their_order() {
        let keys = "p1.bg.spr = 1,0\np1.bg0.spr = 2,0\np1.bg1.spr = 3,0\np1.bg2.spr = 4,0\n";
        let read = backgrounds(keys, "p1");
        assert_eq!(read, each_on_its_own(keys, "p1"));
        assert!(read.iter().all(ElementDefinition::draws_something));
    }

    #[test]
    fn a_background_left_unwritten_keeps_its_place() {
        // bg0 draws nothing: bg1 and bg2 stay where they are, not moved down into its place.
        let keys = "p1.bg.spr = 1,0\np1.bg1.spr = 3,0\np1.bg2.spr = 4,0\n";
        let read = backgrounds(keys, "p1");
        assert_eq!(read, each_on_its_own(keys, "p1"));
        assert!(!read[1].draws_something());
    }

    #[test]
    fn a_teammates_old_background_follows_the_same_rule() {
        let keys = "p1.teammate.bg.spr = 70,0\np1.teammate.bg2.spr = 72,0\n";
        let read = backgrounds(keys, "p1.teammate");
        assert_eq!(read, each_on_its_own(keys, "p1.teammate"));
        assert_eq!(read[0], element(keys, "p1.teammate.bg"));
        assert_eq!(read[3], element(keys, "p1.teammate.bg2"));
    }

    #[test]
    fn every_background_moves_on_each_tick() {
        let keys = "p1.bg.anim = 1\np1.bg0.anim = 2\np1.bg1.anim = 3\np1.bg2.anim = 4\n";
        let file = TextFile::parse(&format!("[Face]\n{keys}"));
        let face = FightScreenFace::from_section(file.section("Face").unwrap(), 1);
        let animations = AnimationFile::from_text(&TextFile::parse(
            "[Begin Action 1]\n1,0, 0,0, 1\n1,1, 0,0, 1\n\
             [Begin Action 2]\n2,0, 0,0, 1\n2,1, 0,0, 1\n\
             [Begin Action 3]\n3,0, 0,0, 1\n3,1, 0,0, 1\n\
             [Begin Action 4]\n4,0, 0,0, 1\n4,1, 0,0, 1\n",
        ));
        let mut state = FaceState::default();
        state.step(&face, &animations, &FightCharacters::new(std::iter::empty()), 0);
        for (index, background) in face.backgrounds.iter().enumerate() {
            let mut expected = ElementState::new();
            background.step_animation(&animations, &mut expected);
            assert_ne!(expected, ElementState::new(), "background {index} has a picture");
            assert_eq!(state.backgrounds[index], expected, "background {index} moved");
        }
    }
}
