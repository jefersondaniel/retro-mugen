//! [`FightScreenTeammates`]: a side's row of teammates in `[Turns Face]`, the small faces of the
//! members not fighting now.

use mugen_animations::AnimationFile;
use mugen_elements::{ElementDefinition, ElementState};
use mugen_geometry::{IVec2, Vec2};
use mugen_text::{TextSection, ValueSource};

use super::face::{read_backgrounds, FACE_BACKGROUND_ELEMENT_COUNT};
use crate::TeamProgress;

/// The row of a side that fights in turns: places from `teammate.pos`, each `teammate.spacing`
/// on from the one before.
#[derive(Clone, PartialEq, Debug)]
pub struct FightScreenTeammates {
    /// `teammate.pos`, in motif pixels: where the first place is.
    pub position: IVec2,
    /// `teammate.spacing`, in motif pixels: how far each place is from the one before.
    pub spacing: IVec2,
    /// The old `teammate.bg`, then `teammate.bg0` to `teammate.bg2`: what goes behind each
    /// place, in the order they are drawn.
    pub backgrounds: [ElementDefinition; FACE_BACKGROUND_ELEMENT_COUNT],
    /// `teammate.face`: the member's portrait, a sprite of its character. Follows Ikemen-GO,
    /// which reads only `teammate.face.spr`: one written another way shows nothing.
    pub face: ElementDefinition,
    /// `teammate.ko`: drawn over the face of a member knocked out.
    pub knocked_out: ElementDefinition,
}

/// One place of a row of teammates.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TeammatePlace {
    /// The member whose face is there, by its index in the order its team was picked.
    pub member: usize,
    /// Where the place is drawn from, in motif pixels.
    pub anchor: Vec2,
    /// Whether the member has been knocked out, so `teammate.ko` goes over it.
    pub knocked_out: bool,
}

/// What changes in a row of teammates: its elements' animations, which every place shares.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct TeammatesState {
    pub backgrounds: [ElementState; FACE_BACKGROUND_ELEMENT_COUNT],
    pub knocked_out: ElementState,
}

impl FightScreenTeammates {
    /// Reads the `teammate` keys of `player`, such as `p1`.
    pub(crate) fn from_section(section: &TextSection, player: &str) -> Self {
        let prefix = format!("{player}.teammate");
        Self {
            position: section.get_or(&format!("{prefix}.pos"), IVec2::ZERO),
            spacing: section.get_or(&format!("{prefix}.spacing"), IVec2::ZERO),
            backgrounds: read_backgrounds(section, &prefix),
            face: ElementDefinition::from_section(section, &format!("{prefix}.face")),
            knocked_out: ElementDefinition::from_section(section, &format!("{prefix}.ko")),
        }
    }

    /// Where the place at `index` is drawn from, in motif pixels.
    pub fn anchor(&self, index: usize) -> Vec2 {
        (self.position + self.spacing * index as i32).as_vec2()
    }

    /// The places of a team that has got as far as `progress`: one per member but the one
    /// fighting. Follows Ikemen-GO: from the first place, those still to fight in their order,
    /// then those knocked out in the order they fought, with `teammate.ko` over them.
    pub fn places<'a>(&'a self, progress: &'a TeamProgress) -> impl Iterator<Item = TeammatePlace> + 'a {
        let waiting = progress.waiting().iter().map(|&member| (member, false));
        let knocked_out = progress.knocked_out().iter().map(|&member| (member, true));
        waiting
            .chain(knocked_out)
            .enumerate()
            .map(|(index, (member, knocked_out))| TeammatePlace {
                member,
                anchor: self.anchor(index),
                knocked_out,
            })
    }
}

impl TeammatesState {
    /// One tick of the row's backgrounds and its knockout mark. Follows Ikemen-GO: they move on
    /// every tick the fight screen steps, whether or not `NoBarDisplay` hides it and whether or
    /// not a member has been knocked out.
    pub(crate) fn step(&mut self, teammates: &FightScreenTeammates, animations: &AnimationFile) {
        for (background, state) in teammates.backgrounds.iter().zip(&mut self.backgrounds) {
            background.step_animation(animations, state);
        }
        teammates.knocked_out.step_animation(animations, &mut self.knocked_out);
    }
}

crate::digest_fields!(TeammatesState {
    backgrounds,
    knocked_out
});

#[cfg(test)]
mod tests {
    use mugen_elements::ElementType;
    use mugen_sprites::SpriteId;
    use mugen_text::TextFile;

    use super::*;

    const TURNS_FACE: &str = "\
[Turns Face]
p1.teammate.pos = 144,80
p1.teammate.spacing = 50,0
p1.teammate.bg.spr = 70,0
p1.teammate.bg1.anim = 71
p1.teammate.ko.anim = 72
p1.teammate.face.spr = 9000,0
p1.teammate.face.scale = 0.4,0.4
";

    fn teammates() -> FightScreenTeammates {
        let file = TextFile::parse(TURNS_FACE);
        FightScreenTeammates::from_section(file.section("Turns Face").unwrap(), "p1")
    }

    #[test]
    fn reads_the_row_and_its_old_background_key() {
        let row = teammates();
        assert_eq!((row.position, row.spacing), (IVec2::new(144, 80), IVec2::new(50, 0)));
        assert_eq!(
            row.backgrounds[0].element_type,
            ElementType::Static(SpriteId::new(70, 0))
        );
        assert!(!row.backgrounds[1].draws_something(), "bg0 is not written");
        assert_eq!(row.backgrounds[2].element_type, ElementType::Animation(71));
        assert!(!row.backgrounds[3].draws_something(), "bg2 is not written");
        assert_eq!(row.knocked_out.element_type, ElementType::Animation(72));
        assert_eq!(row.face.element_type, ElementType::Static(SpriteId::new(9000, 0)));
        assert_eq!(row.face.scale, Vec2::splat(0.4));
    }

    #[test]
    fn every_member_but_the_one_fighting_has_a_place() {
        let row = teammates();
        let progress = TeamProgress::new(3);
        let places: Vec<TeammatePlace> = row.places(&progress).collect();
        assert_eq!(
            places,
            [
                TeammatePlace {
                    member: 1,
                    anchor: Vec2::new(144.0, 80.0),
                    knocked_out: false,
                },
                TeammatePlace {
                    member: 2,
                    anchor: Vec2::new(194.0, 80.0),
                    knocked_out: false,
                },
            ]
        );
    }

    /// A row from 144 across, 50 apart, of no element.
    fn row() -> FightScreenTeammates {
        FightScreenTeammates {
            position: IVec2::new(144, 80),
            spacing: IVec2::new(50, 0),
            backgrounds: Default::default(),
            face: ElementDefinition::default(),
            knocked_out: ElementDefinition::default(),
        }
    }

    /// Each place's member and whether it is knocked out.
    fn members(progress: &TeamProgress) -> Vec<(usize, bool)> {
        row()
            .places(progress)
            .map(|place| (place.member, place.knocked_out))
            .collect()
    }

    #[test]
    fn those_still_to_fight_come_first_and_those_knocked_out_after_with_their_mark() {
        let mut progress = TeamProgress::new(4);
        progress.bring_in_next_member();
        assert_eq!(members(&progress), [(2, false), (3, false), (0, true)]);
        progress.bring_in_next_member();
        assert_eq!(members(&progress), [(3, false), (0, true), (1, true)]);
        progress.bring_in_next_member();
        assert_eq!(members(&progress), [(0, true), (1, true), (2, true)]);
        let anchors: Vec<Vec2> = row().places(&progress).map(|place| place.anchor).collect();
        assert_eq!(
            anchors,
            [Vec2::new(144.0, 80.0), Vec2::new(194.0, 80.0), Vec2::new(244.0, 80.0)]
        );
    }

    #[test]
    fn a_team_of_one_has_no_place() {
        assert!(members(&TeamProgress::new(1)).is_empty());
    }
}
