//! [`FightScreenName`]: one player's part of `[Name]`, `[Simul Name]` or `[Turns Name]`, its
//! character's name over a background.

use mugen_animations::AnimationFile;
use mugen_elements::{ElementDefinition, ElementState};
use mugen_geometry::{IVec2, Vec2};
use mugen_text::{TextSection, ValueSource};

/// Where a player's name shows. The text is its character's `displayname`.
#[derive(Clone, PartialEq, Debug)]
pub struct FightScreenName {
    /// `pos`, in motif pixels.
    pub position: IVec2,
    pub background: ElementDefinition,
    /// `name`: the font, offset and scale the name is written with. A text only: an `anim` or
    /// `spr` given for it is left out. Follows Ikemen-GO.
    pub name: ElementDefinition,
}

/// What changes in a name: its background's picture and its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct NameState {
    pub background: ElementState,
    pub name: ElementState,
}

impl FightScreenName {
    pub(crate) fn from_section(section: &TextSection, player: &str) -> Self {
        Self {
            position: section.get_or(&format!("{player}.pos"), IVec2::ZERO),
            background: ElementDefinition::from_section(section, &format!("{player}.bg")),
            name: ElementDefinition::text_from_section(section, &format!("{player}.name")),
        }
    }

    /// Where its elements are drawn from, in motif pixels.
    pub fn anchor(&self) -> Vec2 {
        self.position.as_vec2()
    }
}

impl NameState {
    /// One tick. Follows Ikemen-GO: the pictures move on every tick the fight screen steps,
    /// whether or not `NoBarDisplay` hides it.
    pub(crate) fn step(&mut self, name: &FightScreenName, animations: &AnimationFile) {
        name.background.step_animation(animations, &mut self.background);
        name.name.step_animation(animations, &mut self.name);
    }
}

crate::digest_fields!(NameState { background, name });

#[cfg(test)]
mod tests {
    use mugen_elements::ElementType;
    use mugen_text::TextFile;

    use super::*;

    #[test]
    fn reads_a_name_with_its_font_and_background() {
        let text = TextFile::parse("[Name]\np2.pos = 300,20\np2.bg.spr = 5,1\np2.name.font = 3,0,-1\n");
        let name = FightScreenName::from_section(text.section("Name").unwrap(), "p2");
        assert_eq!(name.position, IVec2::new(300, 20));
        assert!(name.background.draws_something());
        let ElementType::Text { font, .. } = name.name.element_type else {
            panic!("a font")
        };
        assert_eq!(font.font, 3);
        let text = TextFile::parse("[Name]\np1.name.spr = 5,1\np2.name.anim = 7\np2.name.font = 3,0,-1\n");
        let section = text.section("Name").unwrap();
        let sprite = FightScreenName::from_section(section, "p1");
        assert!(!sprite.name.draws_something(), "a name given as a sprite draws nothing");
        let both = FightScreenName::from_section(section, "p2");
        assert!(
            matches!(both.name.element_type, ElementType::Text { .. }),
            "a name with an animation beside its font is written"
        );
    }
}
