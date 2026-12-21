//! The fight screen's counters and names: a text the fight writes, clipped to its window, or a
//! sprite or animation shown as it is.

use engine::prelude::*;
use mugen_animations::AnimationFile;
use mugen_elements::ElementDefinition;
use mugen_fight::FightScreenName;
use mugen_fonts::{Font, FontFile, FontVersion2Definition};
use mugen_geometry::{CoordinateSpace, IVec2, Rectangle, Size};
use mugen_sprites::SpriteId;
use mugen_text::TextFile;

use super::{name_line, CountText, ElementMaker, FightScreenLayers, PowerCounterView};
use crate::views::draw_layer::DrawLayer;
use crate::views::element_view::{fight_flip_pixel, ElementSource, FIGHT_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::tests::sprite_file_of;
use crate::views::text::FIGHT_SCREEN_SHIFT;
use crate::views::text_tests::Page;

/// How wide each digit of the font is.
const DIGIT_WIDTH: u16 = 3;
/// How wide sprite 5,0 is, so its quad tells it from the digits.
const PICTURE_WIDTH: u16 = 20;
/// Where a counter is written, so both its lines are inside the windows tested, at any scale:
/// a line wholly outside its clip isn't drawn.
const INSIDE: Vec2 = Vec2::new(10.0, 10.0);

fn font() -> Font {
    let digits: Vec<_> = ('0'..='9')
        .map(|digit| (SpriteId::new(0, digit as i32), DIGIT_WIDTH))
        .collect();
    let sprites = sprite_file_of(&digits, |_| 0);
    let definition =
        FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 2,4\nSpacing = 1,2\nFile = font.sff\n").unwrap();
    Font::Bitmap(FontFile::from_version2(&definition, &sprites).unwrap())
}

/// `[Time]`'s counter as `keys` write it.
fn counter(keys: &str) -> ElementDefinition {
    let text = TextFile::parse(&format!("[Time]\n{keys}"));
    ElementDefinition::from_section(text.section("Time").unwrap(), "counter")
}

fn layers(page: &mut Page) -> FightScreenLayers {
    let mut layer = || DrawLayer::from_layer(page.renderer.create_layer(LayerConfig { priority: 0 }).unwrap());
    FightScreenLayers {
        under_players: layer(),
        over_players: layer(),
        over_stage: layer(),
        combos: [layer(), layer(), layer()],
    }
}

/// Our own rule: the documentation says a number can't be drawn with a sprite, and nothing of
/// what one given so does; it shows that sprite where the number would be, and writes nothing.
#[test]
fn a_counter_that_is_a_sprite_shows_it_and_writes_nothing() {
    let mut page = Page::new(font());
    let mut layers = layers(&mut page);
    let sprites = sprite_file_of(&[(SpriteId::new(5, 0), PICTURE_WIDTH)], |_| 0);
    let animations = AnimationFile::default();
    let element = counter("counter.spr = 5,0\n");
    let space = CoordinateSpace::fit_width(Size::new(320, 240), 320);
    let mut maker = ElementMaker {
        renderer: &mut page.renderer,
        images: &mut page.images,
        layers: &mut layers,
        source: ElementSource {
            sprites: &sprites,
            animations: &animations,
            fonts: &page.fonts,
            space,
            perspective: None,
            flip_pixel: fight_flip_pixel(&space),
            frame_angle_follows_facing: FIGHT_FRAME_ANGLE_FOLLOWS_FACING,
            right_aligned_shift: FIGHT_SCREEN_SHIFT,
        },
    };
    assert!(maker.counter(&element, INSIDE, "1").unwrap().is_none(), "no number");
    let mut picture = maker.counter_picture(&element, INSIDE).unwrap();
    picture.set_visible(&mut page.renderer, true).unwrap();
    let widths: Vec<f32> = page
        .quads()
        .iter()
        .map(|quad| quad.positions[1].x - quad.positions[0].x)
        .collect();
    assert_eq!(widths, [f32::from(PICTURE_WIDTH)], "the sprite alone");
}

/// The widths of what a player's name draws when `[Name]` writes it as `keys` do, the name
/// being `KFM`, and whether it makes a line for it.
fn name_drawn(keys: &str) -> (bool, Vec<f32>) {
    let mut page = Page::new(font());
    let mut layers = layers(&mut page);
    let sprites = sprite_file_of(&[(SpriteId::new(5, 0), PICTURE_WIDTH)], |_| 0);
    let text = TextFile::parse(&format!("[Name]\n{keys}[Begin Action 7]\n5,0, 0,0, 1\n"));
    let animations = AnimationFile::from_text(&text);
    let section = text.section("Name").unwrap();
    // Read as the fight screen reads a name: a text only.
    let name = FightScreenName {
        position: IVec2::new(10, 10),
        background: ElementDefinition::from_section(section, "bg"),
        name: ElementDefinition::text_from_section(section, "name"),
    };
    let space = CoordinateSpace::fit_width(Size::new(320, 240), 320);
    let mut maker = ElementMaker {
        renderer: &mut page.renderer,
        images: &mut page.images,
        layers: &mut layers,
        source: ElementSource {
            sprites: &sprites,
            animations: &animations,
            fonts: &page.fonts,
            space,
            perspective: None,
            flip_pixel: fight_flip_pixel(&space),
            frame_angle_follows_facing: FIGHT_FRAME_ANGLE_FOLLOWS_FACING,
            right_aligned_shift: FIGHT_SCREEN_SHIFT,
        },
    };
    let mut line = name_line(&mut maker, &name, "KFM").unwrap();
    if let Some(line) = &mut line {
        line.line.set_visible(&mut page.renderer, true).unwrap();
    }
    let widths = page
        .quads()
        .iter()
        .map(|quad| quad.positions[1].x - quad.positions[0].x)
        .collect();
    (line.is_some(), widths)
}

/// Follows Ikemen-GO: a name is a text only. One given as a sprite or an animation draws
/// nothing, with or without a font beside it, which then writes it.
#[test]
fn a_name_given_as_a_sprite_or_an_animation_draws_nothing() {
    for keys in ["name.spr = 5,0\n", "name.anim = 7\n"] {
        assert_eq!(name_drawn(keys), (false, Vec::new()), "{keys:?}");
    }
    assert!(name_drawn("name.font = 1,0,0\n").0, "a name written with a font");
    assert!(
        name_drawn("name.spr = 5,0\nname.font = 1,0,0\n").0,
        "a font beside a sprite writes the name"
    );
}

/// Follows Ikemen-GO: a power counter writes its level in place of the first `%i` of its own
/// text, and the level alone when it has no text.
#[test]
fn a_power_counter_writes_its_level_into_its_own_text() {
    let written = |keys: &str, level: i32| {
        let mut written = String::new();
        CountText::of(&counter(&format!("counter.font = 1,0,0\n{keys}"))).write_into(level, &mut written);
        written
    };
    assert_eq!(written("", 3), "3", "the level alone");
    assert_eq!(written("counter.text = \"Lv %i\"\n", 3), "Lv 3");
    assert_eq!(written("counter.text = \"%i/%i\"\n", 2), "2/%i", "the first %i alone");
    assert_eq!(written("counter.text = \"MAX\"\n", 3), "MAX", "a text without one");
}

/// The quads a power counter written as `keys` write it draws for power `level`.
fn quads_of_power_counter(keys: &str, level: i32) -> usize {
    let mut page = Page::new(font());
    let mut layers = layers(&mut page);
    let sprites = sprite_file_of(&[], |_| 0);
    let animations = AnimationFile::default();
    let space = CoordinateSpace::fit_width(Size::new(320, 240), 320);
    let element = counter(&format!("counter.font = 1,0,0\n{keys}"));
    let fonts = &page.fonts;
    let mut maker = ElementMaker {
        renderer: &mut page.renderer,
        images: &mut page.images,
        layers: &mut layers,
        source: ElementSource {
            sprites: &sprites,
            animations: &animations,
            fonts,
            space,
            perspective: None,
            flip_pixel: fight_flip_pixel(&space),
            frame_angle_follows_facing: FIGHT_FRAME_ANGLE_FOLLOWS_FACING,
            right_aligned_shift: FIGHT_SCREEN_SHIFT,
        },
    };
    let mut power_counter = PowerCounterView::create(&mut maker, &element, INSIDE)
        .unwrap()
        .expect("a counter written with a font");
    power_counter
        .write(&mut page.renderer, &mut page.images, &mut layers, &page.fonts, level)
        .unwrap();
    page.quads().len()
}

#[test]
fn a_power_counter_draws_the_digits_its_text_writes() {
    assert_eq!(quads_of_power_counter("", 7), 1, "7");
    assert_eq!(quads_of_power_counter("counter.text = \"%i0\"\n", 7), 2, "70");
    assert_eq!(
        quads_of_power_counter("counter.text = \"1%i%i\"\n", 23),
        3,
        "123 and the %i, which the font has no glyphs for"
    );
}

/// Writes `[Time]`'s counter as `keys` write it, at `scale` output pixels per motif pixel,
/// then as two lines, and says each line's clip as x, y, width and height. `None` when the
/// counter writes nothing.
fn clips_of_counter(keys: &str, scale: f32) -> Option<Vec<Option<[i32; 4]>>> {
    let mut page = Page::new(font());
    let mut layers = layers(&mut page);
    let sprites = sprite_file_of(&[], |_| 0);
    let animations = AnimationFile::default();
    let space = CoordinateSpace::fit_width(Size::new(320, 240), (320.0 * scale) as u32);
    let element = counter(&format!("counter.font = 1,0,0\n{keys}"));
    let mut maker = ElementMaker {
        renderer: &mut page.renderer,
        images: &mut page.images,
        layers: &mut layers,
        source: ElementSource {
            sprites: &sprites,
            animations: &animations,
            fonts: &page.fonts,
            space,
            perspective: None,
            flip_pixel: fight_flip_pixel(&space),
            frame_angle_follows_facing: FIGHT_FRAME_ANGLE_FOLLOWS_FACING,
            right_aligned_shift: FIGHT_SCREEN_SHIFT,
        },
    };
    let mut written = maker.counter(&element, INSIDE, "1").unwrap()?;
    assert!(maker.counter_picture(&element, Vec2::ZERO).is_ok());
    // A second line makes a new item, which keeps to the window too.
    written
        .line
        .set_text(
            &mut page.renderer,
            &mut page.images,
            layers.get(written.layer),
            &page.fonts,
            "1\n2",
        )
        .unwrap();
    let clips = page
        .quads()
        .iter()
        .map(|quad| {
            quad.state
                .clip
                .map(|clip| [clip.x, clip.y, clip.width as i32, clip.height as i32])
        })
        .collect();
    Some(clips)
}

#[test]
fn a_counter_that_is_a_text_keeps_to_its_window_however_it_is_rewritten() {
    let window = Some([0, 0, 49, 49]);
    assert_eq!(
        clips_of_counter("counter.window = 0,0,49,49\n", 1.0),
        Some(vec![window, window])
    );
}

/// `window`, in output pixels, as the engine clips to it: rounded outward to whole pixels, as
/// x, y, width and height.
fn whole_pixels(window: Rectangle) -> [i32; 4] {
    let left = window.left.floor() as i32;
    let top = window.top.floor() as i32;
    let right = window.right.ceil() as i32;
    let bottom = window.bottom.ceil() as i32;
    [left, top, right - left, bottom - top]
}

/// How a counter written as `keys` write it is clipped at `scale` output pixels per motif pixel,
/// as its window is in output pixels: what [`clips_of_counter`] gives for it.
fn expected_clips(keys: &str, scale: f32) -> Option<Vec<Option<[i32; 4]>>> {
    let space = CoordinateSpace::fit_width(Size::new(320, 240), (320.0 * scale) as u32);
    let element = counter(&format!("counter.font = 1,0,0\n{keys}"));
    let Some(window) = element.window.and_then(|window| window.in_output(&space)) else {
        return Some(vec![None; 2]);
    };
    if window.width() <= 0.0 || window.height() <= 0.0 {
        return None;
    }
    Some(vec![Some(whole_pixels(window)); 2])
}

/// Our own rule: every line a counter writes keeps to its window as the window is in output
/// pixels at the output's scale; one that is no window there, as the element reads windows,
/// clips nothing, and one that is empty there writes nothing.
#[test]
fn a_counter_keeps_to_its_window_as_it_is_at_the_outputs_scale() {
    for keys in [
        "",
        "counter.window = 0,0,49,49\n",
        "counter.window = 5,6,40,30\n",
        "counter.window = -1,-1,-1,-1\n",
    ] {
        for scale in [1.0, 2.0, 0.5] {
            assert_eq!(
                clips_of_counter(keys, scale),
                expected_clips(keys, scale),
                "{keys:?} at {scale}×"
            );
        }
    }
}

/// A background written with a font of its own, numbered as `fight.def` names it, draws its text
/// with that font: what the fight loads for it.
#[test]
fn a_background_written_with_a_font_draws_its_text_with_it() {
    const FONT_NUMBER: usize = 7;
    let mut page = Page::new(font());
    page.fonts.swap(1, FONT_NUMBER);
    let mut layers = layers(&mut page);
    let sprites = sprite_file_of(&[], |_| 0);
    let animations = AnimationFile::default();
    let space = CoordinateSpace::fit_width(Size::new(320, 240), 320);
    let text = TextFile::parse("[Time]\nbg.font = 7,0,0\nbg.text = 2024\n");
    let background = ElementDefinition::from_section(text.section("Time").unwrap(), "bg");
    let mut maker = ElementMaker {
        renderer: &mut page.renderer,
        images: &mut page.images,
        layers: &mut layers,
        source: ElementSource {
            sprites: &sprites,
            animations: &animations,
            fonts: &page.fonts,
            space,
            perspective: None,
            flip_pixel: fight_flip_pixel(&space),
            frame_angle_follows_facing: FIGHT_FRAME_ANGLE_FOLLOWS_FACING,
            right_aligned_shift: FIGHT_SCREEN_SHIFT,
        },
    };
    let mut view = maker.element(&background, INSIDE).unwrap();
    view.set_visible(&mut page.renderer, true).unwrap();
    let widths: Vec<f32> = page
        .quads()
        .iter()
        .map(|quad| quad.positions[1].x - quad.positions[0].x)
        .collect();
    assert_eq!(
        widths,
        [f32::from(DIGIT_WIDTH); 4],
        "one digit of font 7 for each of 2024"
    );
}
