//! The stock motif's `fight.def`, 1280 by 720: every team layout reads with the values the file
//! writes.
//!
//! Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "../examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;

use std::path::PathBuf;

use mugen_elements::ElementType;
use mugen_fight::{FightScreenDefinition, FightScreenLayout};
use mugen_geometry::{IVec2, Vec2};
use mugen_sprites::SpriteId;

use fight_files::read_text;

/// The stock fight.def's small faces' scale.
const SMALL_FACE: f32 = 0.4;
/// The stock Simul bars' height, out of the plain ones'.
const HALF_HEIGHT: f32 = 0.5;

fn stock_fight_screen() -> Option<FightScreenDefinition> {
    let Some(content) = std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from) else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return None;
    };
    let path = content.join("data").join("mugen1").join("fight.def");
    Some(FightScreenDefinition::from_text(
        "data/mugen1/fight.def",
        &read_text(&path).unwrap(),
    ))
}

#[test]
fn simul_bars_are_half_as_tall_with_the_partners_below() {
    let Some(fight) = stock_fight_screen() else {
        return;
    };
    let bars = &fight.simul.life_bars;
    let positions = bars.each_ref().map(|bar| bar.bar.position);
    assert_eq!(
        positions,
        [
            IVec2::new(590, 40),
            IVec2::new(690, 40),
            IVec2::new(590, 49),
            IVec2::new(690, 49)
        ]
    );
    for bar in bars {
        assert_eq!(bar.bar.front.scale, Vec2::new(1.0, HALF_HEIGHT));
        assert_eq!(bar.bar.range.y.abs(), 433);
    }
    assert!(
        !bars[2].bar.backgrounds[0].draws_something(),
        "partners have no background"
    );
}

#[test]
fn simul_partners_have_small_darkened_faces_and_narrow_names() {
    let Some(fight) = stock_fight_screen() else {
        return;
    };
    let faces = &fight.simul.faces;
    assert_eq!(faces[2].position, IVec2::new(144, 80));
    assert_eq!(faces[3].position, IVec2::new(1136, 80));
    for partner in &faces[2..] {
        assert_eq!(partner.portrait.scale, Vec2::splat(SMALL_FACE));
        // The old `bg` is not written: `bg0` and `bg1` come after its place.
        assert!(!partner.backgrounds[0].draws_something());
        assert_eq!(
            partner.backgrounds[1].element_type,
            ElementType::Static(SpriteId::new(70, 0))
        );
        assert_eq!(partner.backgrounds[2].element_type, ElementType::Animation(71));
    }
    let names = &fight.simul.names;
    assert_eq!(names[2].position, IVec2::new(200, 85));
    assert_eq!(names[3].position, IVec2::new(1080, 85));
    assert_eq!(names[3].name.scale, Vec2::new(HALF_HEIGHT, 1.0));
}

#[test]
fn turns_rows_of_teammates_go_inwards_with_a_knockout_overlay() {
    let Some(fight) = stock_fight_screen() else {
        return;
    };
    let [first, second] = &fight.teammates;
    assert_eq!(
        (first.position, first.spacing),
        (IVec2::new(144, 80), IVec2::new(50, 0))
    );
    assert_eq!(
        (second.position, second.spacing),
        (IVec2::new(1136, 80), IVec2::new(-50, 0))
    );
    for row in [first, second] {
        assert_eq!(row.face.element_type, ElementType::Static(SpriteId::new(9000, 0)));
        assert_eq!(row.face.scale, Vec2::splat(SMALL_FACE));
        assert_eq!(row.knocked_out.element_type, ElementType::Animation(72));
    }
    assert!(second.knocked_out.flip.horizontal);
}

#[test]
fn turns_bars_and_names_are_the_plain_ones() {
    let Some(fight) = stock_fight_screen() else {
        return;
    };
    for side in 0..2 {
        let plain = fight.layout(FightScreenLayout::Single);
        let turns = fight.layout(FightScreenLayout::Turns);
        assert_eq!(turns.life_bars[side].bar.position, plain.life_bars[side].bar.position);
        assert_eq!(turns.life_bars[side].bar.range, plain.life_bars[side].bar.range);
        assert_eq!(turns.names[side], plain.names[side]);
        assert_eq!(turns.faces[side].position, plain.faces[side].position);
    }
}
