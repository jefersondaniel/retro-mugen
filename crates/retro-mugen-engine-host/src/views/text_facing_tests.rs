//! Text that faces the other way, on the engine's real renderer without a GPU: the fight
//! screen's texts read from a `fight.def`, a motif element's text, each written with a font read
//! from its `.def` and sprite files, and which output pixels each glyph's pixels land on.
//!
//! On the fight screen an element's `facing = -1` or `vfacing = -1` moves the line a unit of the
//! screen along each flipped axis (Ikemen-GO's phantom pixel). A text facing the other way is
//! written as Ikemen-GO writes one whose scale is signed: aligned as it is unflipped, the pen
//! moving left to right, the font's offset, its glyphs' hang and the room between its lines taken
//! the other way along each flipped axis, and each glyph moved back from the pen by its axis and
//! mirrored about the corner it has there.

use std::sync::Arc;

use engine::prelude::*;
use engine::{PalettePageTexture, RenderQuad, RenderTexture, PALETTE_PAGE_SIZE};
use mugen_animations::{AnimationFile, Flip};
use mugen_config::DEFAULT_LANGUAGE;
use mugen_elements::{ElementDefinition, ElementType};
use mugen_fight::{
    AnnouncementKind, Announcements, ComboState, FightScreenCombo, FightScreenDefinition, FightScreenLayout,
};
use mugen_fonts::{Font, FontFile, FontVersion2Definition, TrueTypeFile, TrueTypeFont};
use mugen_geometry::{CoordinateSpace, IVec2, Size};
use mugen_screens::{match_text, VersusScreenDefinition, VictoryScreenDefinition};
use mugen_sprites::{SpriteFile, SpriteId};
use mugen_text::TextFile;

use super::combo_tests::NoPictures;
use super::{ComboView, CounterView, ElementMaker, FightScreenLayers, FIGHT_SCREEN_LAYER_COUNT};
use crate::views::announcements_view::AnnouncementsView;
use crate::views::draw_layer::DrawLayer;
use crate::views::element_view::{
    element_text_line, fight_flip_pixel, ElementSource, ElementView, FIGHT_FRAME_ANGLE_FOLLOWS_FACING,
    MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING,
};
use crate::views::tests::{sprite_file_written, WrittenSprite};
use crate::views::text::{screen_pixel_shift, FIGHT_SCREEN_SHIFT};
use crate::views::text_tests::Page;

/// The screen a text is written on, which decides whether its flip moves it.
#[derive(Clone, Copy, Debug)]
enum TextScreen {
    /// The fight screen: a text its facing flips moves one unit of the screen along each flipped
    /// axis, and a right-aligned one doesn't move. Follows Ikemen-GO's phantom pixel.
    Fight,
    /// The title, select, versus and victory screens, whose flipped texts don't move, and whose
    /// right-aligned ones move a unit of the screen right. Follows Ikemen-GO.
    Other,
}

impl TextScreen {
    /// How far a text flipped on an axis moves along it, in output pixels, at one output pixel to
    /// a unit of the screen.
    fn flip_shift(self) -> f32 {
        match self {
            Self::Fight => 1.0,
            Self::Other => 0.0,
        }
    }

    /// How far a right-aligned text moves right, in output pixels, at one output pixel to a unit
    /// of the screen.
    fn right_aligned_shift(self) -> f32 {
        match self {
            Self::Fight => 0.0,
            Self::Other => 1.0,
        }
    }
}

/// The font: a space is 4 wide and a line 6 tall, 1 pixel after each glyph and 2 between lines,
/// and every glyph moved 1 right and 2 up.
const DEFINITION: &[u8] =
    b"[FNT v2]\n[Def]\nType = bitmap\nSize = 4,6\nSpacing = 1,2\nOffset = 1,-2\nFile = glyphs.sff\n";
pub(super) const LINE_HEIGHT: u16 = 6;
pub(super) const SPACING: f32 = 1.0;
pub(super) const LINE_SPACING: f32 = 2.0;
pub(super) const FONT_OFFSET: Vec2 = Vec2::new(1.0, -2.0);

/// A colour every glyph draws with; 0 is transparent.
const INK: u8 = 1;

/// A glyph of the font: how wide it is, where its axis is from its top-left, and the pixels it
/// draws, each a column and a row.
pub(super) struct Glyph {
    pub(super) character: char,
    pub(super) width: u16,
    pub(super) axis: IVec2,
    inked: &'static [(u16, u16)],
}

/// "1": 3 wide, its axis 1 right and 1 up of its top-left; a top row and a left column, which
/// read differently mirrored either way.
const ONE: Glyph = Glyph {
    character: '1',
    width: 3,
    axis: IVec2::new(1, -1),
    inked: &[(0, 0), (1, 0), (2, 0), (0, 1), (0, 2), (0, 3), (0, 4), (0, 5)],
};
/// "2": 5 wide, its axis 2 left and 2 down of its top-left; a corner that leaves columns and rows
/// transparent on every side, so the font keeps a part of it that starts inside its corner, and
/// that part is trimmed before it is packed.
const TWO: Glyph = Glyph {
    character: '2',
    width: 5,
    axis: IVec2::new(-2, 2),
    inked: &[(2, 2), (3, 2), (3, 4)],
};
const GLYPHS: [&Glyph; 2] = [&ONE, &TWO];
/// A space with a sprite of its own, fully inked: it still only moves the pen.
const INKED_SPACE: Glyph = Glyph {
    character: ' ',
    width: 2,
    axis: IVec2::ZERO,
    inked: &[(0, 0), (1, 0), (0, 1), (1, 1)],
};

pub(super) fn glyph(character: char) -> &'static Glyph {
    GLYPHS
        .iter()
        .find(|glyph| glyph.character == character)
        .expect("the font has it")
}

fn written_sprite(glyph: &Glyph) -> WrittenSprite {
    let mut indices = vec![0; glyph.width as usize * LINE_HEIGHT as usize];
    for (column, row) in glyph.inked {
        indices[*row as usize * glyph.width as usize + *column as usize] = INK;
    }
    WrittenSprite {
        id: SpriteId::new(0, glyph.character as i32),
        width: glyph.width,
        height: LINE_HEIGHT,
        axis: glyph.axis,
        indices,
    }
}

pub(super) fn glyph_sprites() -> Arc<SpriteFile> {
    sprite_file_written(&GLYPHS.map(written_sprite))
}

/// [`glyph_sprites`] and a sprite for the space ([`INKED_SPACE`]).
pub(super) fn glyph_sprites_with_an_inked_space() -> Arc<SpriteFile> {
    sprite_file_written(&[&ONE, &TWO, &INKED_SPACE].map(written_sprite))
}

pub(super) fn bitmap_font(sprites: &SpriteFile) -> Font {
    let definition = FontVersion2Definition::from_bytes(DEFINITION).unwrap();
    Font::Bitmap(FontFile::from_version2(&definition, sprites).unwrap())
}

/// The four ways a text can face, as `facing` and `vfacing` write them.
pub(super) const FLIPS: [Flip; 4] = [
    Flip {
        horizontal: false,
        vertical: false,
    },
    Flip {
        horizontal: true,
        vertical: false,
    },
    Flip {
        horizontal: false,
        vertical: true,
    },
    Flip {
        horizontal: true,
        vertical: true,
    },
];

/// The keys of an element facing as `flip` says, prefixed `prefix.`: an unflipped one writes 1,
/// which is what leaving them out means.
pub(super) fn facing_keys(prefix: &str, flip: Flip) -> String {
    let value = |flipped: bool| if flipped { -1 } else { 1 };
    format!(
        "{prefix}.facing = {}\n{prefix}.vfacing = {}\n",
        value(flip.horizontal),
        value(flip.vertical)
    )
}

/// `1`, `0` and `-1`: left, centred and right.
pub(super) const ALIGNMENTS: [i32; 3] = [1, 0, -1];
pub(super) const SCALES: [f32; 2] = [1.0, 2.0];

/// How written, once the element's own keys are read.
#[derive(Clone, Copy, Debug)]
pub(super) struct Look {
    pub(super) alignment: i32,
    pub(super) scale: f32,
    pub(super) flip: Flip,
}

impl Look {
    /// The keys of an element prefixed `prefix.` written this way with font 1 at `offset`.
    pub(super) fn keys(&self, prefix: &str, offset: Vec2) -> String {
        format!(
            "{prefix}.font = 1,0,{}\n{prefix}.offset = {},{}\n{prefix}.scale = {},{}\n{}",
            self.alignment,
            offset.x,
            offset.y,
            self.scale,
            self.scale,
            facing_keys(prefix, self.flip)
        )
    }
}

pub(super) fn every_look() -> impl Iterator<Item = Look> {
    FLIPS.into_iter().flat_map(|flip| {
        ALIGNMENTS
            .into_iter()
            .flat_map(move |alignment| SCALES.into_iter().map(move |scale| Look { alignment, scale, flip }))
    })
}

/// How wide `text` measures at `scale`, in output pixels: its glyphs' widths and the spacing
/// between them, whichever way it faces.
pub(super) fn expected_width(text: &str, scale: f32) -> f32 {
    let widths: f32 = text.chars().map(|character| f32::from(glyph(character).width)).sum();
    (widths + SPACING * (text.chars().count() as f32 - 1.0)) * scale
}

/// Where the pixels of `text` written as `look` says at `at` are expected, in output pixels at 1
/// output pixel per game pixel: the line starts from its measured width, the pen moves left to
/// right past each glyph's width and the spacing, and each glyph's pixels go back from the pen by
/// its axis, mirrored about the corner there along each flipped axis, then the flip shift of
/// `screen` along a flipped axis. Each pixel is its centre. Follows Ikemen-GO, which writes such a
/// text at its signed scale.
fn expected_pixels(text: &str, look: Look, at: Vec2, screen: TextScreen) -> Vec<Vec2> {
    // Each line on its own, the next a line's height and the font's spacing down, or up upside
    // down.
    let down = if look.flip.vertical { -1.0 } else { 1.0 };
    let line_step = (f32::from(LINE_HEIGHT) + LINE_SPACING) * look.scale * down;
    sorted(
        text.split('\n')
            .enumerate()
            .flat_map(|(index, line)| {
                expected_line_pixels(line, look, at + Vec2::new(0.0, index as f32 * line_step), screen)
            })
            .collect(),
    )
}

/// What multiplies a distance along each axis `flip` flips: -1, and 1 along the others.
pub(super) fn flip_signs(flip: Flip) -> Vec2 {
    let sign = |flipped: bool| if flipped { -1.0 } else { 1.0 };
    Vec2::new(sign(flip.horizontal), sign(flip.vertical))
}

/// How far below a line's place its pen starts at `scale`, in output pixels: the glyphs hang from
/// the line's bottom row, the font's offset less its height and one row above it, scaled as a
/// whole (Ikemen-GO).
pub(super) fn rows_above_the_pen(scale: f32) -> f32 {
    (FONT_OFFSET.y - f32::from(LINE_HEIGHT) + 1.0) * scale
}

/// [`expected_pixels`] for a single line.
fn expected_line_pixels(text: &str, look: Look, at: Vec2, screen: TextScreen) -> Vec<Vec2> {
    let scale = look.scale;
    let glyphs: Vec<&Glyph> = text.chars().map(glyph).collect();
    let width = expected_width(text, scale);
    let start = match look.alignment {
        1 => at.x,
        // Exactly half the width.
        0 => at.x - width / 2.0,
        // Its whole width left, moved as `screen` moves a right-aligned text.
        _ => at.x - width + screen.right_aligned_shift(),
    };
    let signs = flip_signs(look.flip);
    let moved = |flipped: bool| if flipped { screen.flip_shift() } else { 0.0 };
    let flip_shift = Vec2::new(moved(look.flip.horizontal), moved(look.flip.vertical));
    // The font's offset across and the glyphs' hang down, each taken the other way when flipped.
    let mut pen = Vec2::new(
        start + FONT_OFFSET.x * scale * signs.x,
        at.y + rows_above_the_pen(scale) * signs.y,
    ) + flip_shift;
    let mut points = Vec::new();
    for glyph in glyphs {
        for &(column, row) in glyph.inked {
            let centre = Vec2::new(f32::from(column), f32::from(row)) + Vec2::splat(0.5);
            points.push(pen + (centre * signs - glyph.axis.as_vec2()) * scale);
        }
        pen.x += (f32::from(glyph.width) + SPACING) * scale;
    }
    sorted(points)
}

/// The centre of every texel `quads` draw that isn't transparent, where it lands: each quad's
/// corners say where its source rectangle's corners go, whichever way round.
pub(super) fn drawn_pixels(quads: &[RenderQuad]) -> Vec<Vec2> {
    let mut points = Vec::new();
    for quad in quads {
        let RenderTexture::Indexed { indices, .. } = &quad.texture else {
            panic!("a bitmap glyph is drawn through its palette: {:?}", quad.texture);
        };
        let rect = quad.source_rect;
        let [top_left, top_right, bottom_left, _] = quad.positions;
        for row in 0..rect.height {
            for column in 0..rect.width {
                let texel = (rect.y + row) * indices.width + rect.x + column;
                if indices.indices.read()[texel as usize] == 0 {
                    continue;
                }
                let across = (column as f32 + 0.5) / rect.width as f32;
                let down = (row as f32 + 0.5) / rect.height as f32;
                points.push(top_left + (top_right - top_left) * across + (bottom_left - top_left) * down);
            }
        }
    }
    sorted(points)
}

pub(super) fn sorted(mut points: Vec<Vec2>) -> Vec<Vec2> {
    points.sort_by(|left, right| left.x.total_cmp(&right.x).then(left.y.total_cmp(&right.y)));
    points
}

/// How far apart two positions can be and still be the same: what `f32` arithmetic rounds away.
const SAME_POSITION: f32 = 1e-3;

pub(super) fn assert_same_pixels(actual: &[Vec2], expected: &[Vec2], case: &str) {
    assert_eq!(
        actual.len(),
        expected.len(),
        "{case}: {actual:?}, expected {expected:?}"
    );
    // Each has one of its own: pixels in one column can sort either way, by what rounding left.
    let mut unmatched = actual.to_vec();
    for expected_one in expected {
        let found = unmatched
            .iter()
            .position(|one| (*one - *expected_one).abs().max_element() < SAME_POSITION);
        let Some(found) = found else {
            panic!("{case}: {actual:?}, expected {expected:?}");
        };
        unmatched.swap_remove(found);
    }
}

pub(super) const SCREEN: Size = Size::new(320, 240);

pub(super) fn space() -> CoordinateSpace {
    CoordinateSpace::fit_width(SCREEN, SCREEN.width)
}

pub(super) fn layers(page: &mut Page) -> FightScreenLayers {
    let mut layer = || DrawLayer::from_layer(page.renderer.create_layer(LayerConfig { priority: 0 }).unwrap());
    FightScreenLayers {
        under_players: layer(),
        over_players: layer(),
        over_stage: layer(),
        combos: [layer(), layer(), layer()],
    }
}

/// A text of the fight screen the fight writes into, read from a `fight.def`.
#[derive(Clone, Copy, Debug)]
pub(super) enum Counter {
    /// `[Time] counter`.
    Time,
    /// `[Name] pN.name`, by side.
    Name(usize),
    /// `[Powerbar] pN.counter`, by side.
    Power(usize),
    /// `[WinIcon] pN.counter`, by side.
    WinIcons(usize),
}

pub(super) const COUNTERS: [Counter; 7] = [
    Counter::Time,
    Counter::Name(0),
    Counter::Name(1),
    Counter::Power(0),
    Counter::Power(1),
    Counter::WinIcons(0),
    Counter::WinIcons(1),
];

impl Counter {
    /// Where its section puts it, `pos`.
    pub(super) fn position(self) -> Vec2 {
        match self {
            Counter::Time => Vec2::new(160.0, 20.0),
            Counter::Name(side) => Vec2::new([40.0, 280.0][side], 30.0),
            Counter::Power(side) => Vec2::new([60.0, 260.0][side], 200.0),
            Counter::WinIcons(side) => Vec2::new([100.0, 220.0][side], 50.0),
        }
    }

    /// Its own offset from there.
    pub(super) fn offset(self) -> Vec2 {
        match self {
            Counter::Time => Vec2::new(4.0, 6.0),
            Counter::Name(side) | Counter::Power(side) | Counter::WinIcons(side) => {
                Vec2::new([3.0, -3.0][side], [5.0, 7.0][side])
            }
        }
    }

    /// A `fight.def` with this counter written as `look` says, and `extra` keys of its own.
    fn fight_definition(self, look: Look, extra: &str) -> FightScreenDefinition {
        let position = self.position();
        let (section, side_prefix, element) = match self {
            Counter::Time => ("Time", String::new(), "counter".to_string()),
            Counter::Name(side) => ("Name", format!("p{}.", side + 1), format!("p{}.name", side + 1)),
            Counter::Power(side) => ("Powerbar", format!("p{}.", side + 1), format!("p{}.counter", side + 1)),
            Counter::WinIcons(side) => ("WinIcon", format!("p{}.", side + 1), format!("p{}.counter", side + 1)),
        };
        let keys = look.keys(&element, self.offset());
        let extra = extra.replace("{element}", &element);
        let text = format!(
            "[Files]\nfont1 = glyphs.fnt\n[{section}]\n{side_prefix}pos = {},{}\n{keys}{extra}",
            position.x, position.y
        );
        FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(&text))
    }

    /// Its element, and where its section anchors it, as the fight screen reads them.
    fn element(self, definition: &FightScreenDefinition) -> (&ElementDefinition, Vec2) {
        match self {
            Counter::Time => (&definition.time.counter, definition.time.anchor()),
            Counter::Name(side) => {
                let name = &definition.layout(FightScreenLayout::Single).names[side];
                (&name.name, name.anchor())
            }
            Counter::Power(side) => {
                let bar = &definition.power_bars[side];
                (&bar.counter, bar.bar.anchor())
            }
            Counter::WinIcons(side) => {
                let icons = &definition.win_icons[side];
                (&icons.counter, icons.anchor())
            }
        }
    }
}

/// A fight screen's counter made as the fight screen makes it, and the page it is on.
pub(super) struct WrittenCounter {
    pub(super) page: Page,
    layers: FightScreenLayers,
    counter: CounterView,
}

impl WrittenCounter {
    pub(super) fn new(counter: Counter, look: Look, extra: &str, text: &str) -> Self {
        let sprites = glyph_sprites();
        let mut page = Page::new(bitmap_font(&sprites));
        let mut layers = layers(&mut page);
        let definition = counter.fight_definition(look, extra);
        let (element, anchor) = counter.element(&definition);
        let animations = AnimationFile::default();
        let mut maker = ElementMaker {
            renderer: &mut page.renderer,
            images: &mut page.images,
            layers: &mut layers,
            source: ElementSource {
                sprites: &sprites,
                animations: &animations,
                fonts: &page.fonts,
                space: space(),
                perspective: None,
                flip_pixel: fight_flip_pixel(&space()),
                frame_angle_follows_facing: FIGHT_FRAME_ANGLE_FOLLOWS_FACING,
                right_aligned_shift: FIGHT_SCREEN_SHIFT,
            },
        };
        let counter = maker
            .counter(element, anchor, text)
            .unwrap()
            .unwrap_or_else(|| panic!("{counter:?} writes text"));
        Self { page, layers, counter }
    }

    /// Writes `text` instead, as the fight does when its number changes.
    pub(super) fn rewrite(&mut self, text: &str) {
        self.counter
            .line
            .set_text(
                &mut self.page.renderer,
                &mut self.page.images,
                self.layers.get(self.counter.layer),
                &self.page.fonts,
                text,
            )
            .unwrap();
    }
}

/// Texts a counter shows one after another: one digit, two, and one again.
pub(super) const REWRITES: [&str; 3] = ["2", "12", "1"];

#[test]
fn every_fight_screen_counter_lands_as_expected_whichever_way_it_faces_and_rewritten() {
    for counter in COUNTERS {
        let at = counter.position() + counter.offset();
        for look in every_look() {
            let mut written = WrittenCounter::new(counter, look, "", REWRITES[0]);
            for (index, text) in REWRITES.into_iter().enumerate() {
                if index > 0 {
                    written.rewrite(text);
                }
                assert_same_pixels(
                    &drawn_pixels(&written.page.quads()),
                    &expected_pixels(text, look, at, TextScreen::Fight),
                    &format!("{counter:?} {look:?} \"{text}\""),
                );
            }
        }
    }
}

/// A glyph of a text facing the other way is drawn as a sprite element of its glyph facing that
/// way, which is mirrored about its axis, with its axis twice its own axis back from the pen
/// along each flipped axis: the glyph moved back from the pen by its axis and mirrored about the
/// corner it has there. The pen is where the font's offset and the glyphs' hang, each taken the
/// other way along a flipped axis, put it. Follows Ikemen-GO.
#[test]
fn a_flipped_glyph_is_its_sprite_mirrored_about_its_corner_back_from_the_pen() {
    for look in every_look().filter(|look| look.alignment == 1) {
        for character in ['1', '2'] {
            let text_keys = format!("{}title.text = \"{character}\"\n", look.keys("title", ELEMENT_AT));
            let text = motif_element_quads(bitmap_font(&glyph_sprites()), &text_keys);
            let signs = flip_signs(look.flip);
            let pen = ELEMENT_AT + Vec2::new(FONT_OFFSET.x, rows_above_the_pen(1.0)) * look.scale * signs;
            let back = (Vec2::ONE - signs) * glyph(character).axis.as_vec2() * look.scale;
            let sprite_at = pen - back;
            let sprite_keys = format!(
                "title.spr = 0,{}\ntitle.offset = {},{}\ntitle.scale = {},{}\n{}",
                character as i32,
                sprite_at.x,
                sprite_at.y,
                look.scale,
                look.scale,
                facing_keys("title", look.flip)
            );
            let sprite = motif_element_quads(bitmap_font(&glyph_sprites()), &sprite_keys);
            assert_same_pixels(
                &drawn_pixels(&text),
                &drawn_pixels(&sprite),
                &format!("{look:?} '{character}'"),
            );
        }
    }
}

/// The colours of row `row` of a palette page.
fn palette_colors(page: &PalettePageTexture, row: u32) -> &[u8] {
    const BYTES_PER_COLOR: usize = 4;
    let row_bytes = PALETTE_PAGE_SIZE as usize * BYTES_PER_COLOR;
    let start = row as usize * row_bytes;
    &page.pixels[start..start + row_bytes]
}

#[test]
fn a_flipped_counter_keeps_its_window_palette_and_items() {
    let window = "{element}.window = 0,0,200,150\n";
    for counter in COUNTERS {
        let unflipped = Look {
            alignment: 0,
            scale: 1.0,
            flip: FLIPS[0],
        };
        let mut plain = WrittenCounter::new(counter, unflipped, window, "12");
        let plain_quads = plain.page.quads();
        for flip in &FLIPS[1..] {
            let look = Look {
                flip: *flip,
                ..unflipped
            };
            let mut written = WrittenCounter::new(counter, look, window, "12");
            let items = written.counter.line.items();
            let quads = written.page.quads();
            let case = format!("{counter:?} {flip:?}");
            assert_eq!(quads.len(), plain_quads.len(), "{case}");
            for (quad, plain_quad) in quads.iter().zip(&plain_quads) {
                assert_eq!(quad.state.clip, plain_quad.state.clip, "{case}: the window");
                assert!(quad.state.clip.is_some(), "{case}");
                let (
                    RenderTexture::Indexed {
                        palette, palette_row, ..
                    },
                    RenderTexture::Indexed {
                        palette: plain_palette,
                        palette_row: plain_row,
                        ..
                    },
                ) = (&quad.texture, &plain_quad.texture)
                else {
                    panic!("{case}: drawn through a palette");
                };
                // Each page has a renderer of its own, so the colours themselves are compared.
                assert_eq!(
                    palette_colors(palette, *palette_row),
                    palette_colors(plain_palette, *plain_row),
                    "{case}: the bank"
                );
            }
            for text in REWRITES {
                written.rewrite(text);
            }
            assert_eq!(
                written.counter.line.items(),
                items,
                "{case}: its rewrites make no items"
            );
            assert!(
                written.page.quads().iter().all(|quad| quad.state.clip.is_some()),
                "{case}"
            );
        }
    }
}

/// Where `[Round]` puts its announcements, and `fight`'s own offset from there.
const ROUND_POSITION: Vec2 = Vec2::new(160.0, 100.0);
const FIGHT_OFFSET: Vec2 = Vec2::new(2.0, -4.0);

#[test]
fn the_rounds_fight_announcement_lands_as_expected_whichever_way_it_faces() {
    for look in every_look() {
        let text = format!(
            "[Files]\nfont1 = glyphs.fnt\n[Round]\npos = {},{}\n{}fight.text = \"12\"\n",
            ROUND_POSITION.x,
            ROUND_POSITION.y,
            look.keys("fight", FIGHT_OFFSET)
        );
        let definition = FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(&text));
        let round = &definition.round;
        let sprites = glyph_sprites();
        let mut page = Page::new(bitmap_font(&sprites));
        let animations = AnimationFile::default();
        let fonts = page.fonts.clone();
        let source = ElementSource {
            sprites: &sprites,
            animations: &animations,
            fonts: &fonts,
            space: space(),
            perspective: None,
            flip_pixel: fight_flip_pixel(&space()),
            frame_angle_follows_facing: FIGHT_FRAME_ANGLE_FOLLOWS_FACING,
            right_aligned_shift: FIGHT_SCREEN_SHIFT,
        };
        // Every `layerno` draws on the page's one layer.
        let layers = [(); FIGHT_SCREEN_LAYER_COUNT].map(|_| DrawLayer::from_layer(page.layer.id));
        let mut view = AnnouncementsView::create(
            &mut page.renderer,
            &mut page.images,
            layers,
            source,
            round,
            [Vec::new(), Vec::new()],
        )
        .unwrap();
        let mut announcements = Announcements::default();
        announcements.show(AnnouncementKind::Fight, round, &animations);
        view.update(
            &mut page.renderer,
            &mut page.images,
            source,
            round,
            &announcements,
            [0, 0],
        )
        .unwrap();
        assert_same_pixels(
            &drawn_pixels(&page.quads()),
            &expected_pixels("12", look, ROUND_POSITION + FIGHT_OFFSET, TextScreen::Fight),
            &format!("{look:?}"),
        );
    }
}

/// Where a motif element is written.
const ELEMENT_AT: Vec2 = Vec2::new(150.0, 120.0);

/// What a motif element of `keys`, prefixed `title.`, draws with `font` in slot 1.
pub(super) fn motif_element_quads(font: Font, keys: &str) -> Vec<RenderQuad> {
    motif_element_quads_in(font, keys, space())
}

/// [`motif_element_quads`] on a motif screen drawn in `space`.
fn motif_element_quads_in(font: Font, keys: &str, space: CoordinateSpace) -> Vec<RenderQuad> {
    let sprites = glyph_sprites();
    let mut page = Page::new(font);
    let text = TextFile::parse(&format!("[Title Info]\n{keys}"));
    let element = ElementDefinition::from_section(text.section("Title Info").unwrap(), "title");
    let animations = AnimationFile::default();
    let source = ElementSource {
        sprites: &sprites,
        animations: &animations,
        fonts: &page.fonts,
        space,
        perspective: None,
        flip_pixel: MOTIF_FLIP_PIXEL,
        frame_angle_follows_facing: MOTIF_FRAME_ANGLE_FOLLOWS_FACING,
        right_aligned_shift: screen_pixel_shift(&space),
    };
    let mut view = ElementView::create_on_layer(
        &mut page.renderer,
        &mut page.images,
        &mut page.layer,
        source,
        &element,
        Vec2::ZERO,
    )
    .unwrap();
    view.set_visible(&mut page.renderer, true).unwrap();
    page.quads()
}

#[test]
fn a_motif_elements_text_lands_as_expected_whichever_way_it_faces() {
    for look in every_look() {
        for text in ["12", "21\n1"] {
            let keys = format!(
                "{}title.text = \"{}\"\n",
                look.keys("title", ELEMENT_AT),
                text.replace('\n', "\\n")
            );
            let quads = motif_element_quads(bitmap_font(&glyph_sprites()), &keys);
            assert_same_pixels(
                &drawn_pixels(&quads),
                &expected_pixels(text, look, ELEMENT_AT, TextScreen::Other),
                &format!("{look:?} \"{text}\""),
            );
        }
    }
}

/// A right-aligned motif text moves one of the motif's pixels right of where its width puts it,
/// whatever its own scale: here a motif pixel is an output pixel, so a text at scale 2 moves one
/// output pixel, not two. Follows Ikemen-GO.
#[test]
fn a_right_aligned_motif_text_moves_one_motif_pixel_whatever_its_scale() {
    let text = "12";
    for scale in [1.0, 2.0] {
        let look = |alignment| Look {
            alignment,
            scale,
            flip: Flip::default(),
        };
        let keys = |alignment, at: Vec2| format!("{}title.text = \"{text}\"\n", look(alignment).keys("title", at));
        let right = motif_element_quads(bitmap_font(&glyph_sprites()), &keys(-1, ELEMENT_AT));
        // The same text aligned left where the right-aligned one starts unmoved, then a pixel right.
        let start = ELEMENT_AT - Vec2::new(expected_width(text, scale), 0.0) + Vec2::new(1.0, 0.0);
        let left = motif_element_quads(bitmap_font(&glyph_sprites()), &keys(1, start));
        assert_same_pixels(&drawn_pixels(&right), &drawn_pixels(&left), &format!("scale {scale}"));
    }
}

/// The height of [`truetype_font`], which at one output pixel to a game pixel is also the size
/// it is opened at.
pub(super) const TRUETYPE_HEIGHT: u32 = 12;

/// A TrueType font, the bundled one, [`TRUETYPE_HEIGHT`] pixels tall, with no offset.
pub(super) fn truetype_font() -> Font {
    Font::TrueType(TrueTypeFont {
        size: Size::new(6, TRUETYPE_HEIGHT),
        spacing: IVec2::ZERO,
        offset: IVec2::ZERO,
        smooth: false,
        file: TrueTypeFile::HostFont,
    })
}

/// How far the engine can move a TrueType glyph down and left when it snaps the glyph's corner
/// to a whole pixel. Two glyphs' corners added up can each have been moved by nearly that much.
const SNAPPED: f32 = 1.0;

/// The left, top, right and bottom of each quad, by their left edges.
fn quad_bounds(quads: &[RenderQuad]) -> Vec<[f32; 4]> {
    let mut bounds: Vec<[f32; 4]> = quads
        .iter()
        .map(|quad| {
            let xs = quad.positions.map(|corner| corner.x);
            let ys = quad.positions.map(|corner| corner.y);
            let least = |values: [f32; 4]| values.into_iter().fold(f32::MAX, f32::min);
            let most = |values: [f32; 4]| values.into_iter().fold(f32::MIN, f32::max);
            [least(xs), least(ys), most(xs), most(ys)]
        })
        .collect();
    bounds.sort_by(|first, second| first[0].total_cmp(&second[0]));
    bounds
}

/// Follows Ikemen-GO: a TrueType text facing the other way is the text mirrored as a whole about
/// where it is written: across about its anchor, moved as a right-aligned text moves, and down
/// about the row it is written at, so its next line goes up. On an output four times the motif's
/// size a right-aligned motif text moves four output pixels, so mirroring it about its unmoved
/// anchor would put it eight pixels off, far past what snapping glyphs to whole pixels moves.
#[test]
fn a_mirrored_truetype_text_is_the_text_mirrored_about_where_it_is_written() {
    let anchor = Vec2::new(40.0, 40.0);
    for output_width in [SCREEN.width, 4 * SCREEN.width] {
        let space = CoordinateSpace::fit_width(SCREEN, output_width);
        for text in ["AB", "AB\\nA"] {
            for flip in &FLIPS[1..] {
                for alignment in ALIGNMENTS {
                    let keys = |flip: Flip| {
                        format!(
                            "title.font = 1,0,{alignment}\ntitle.text = \"{text}\"\ntitle.offset = {},{}\n{}",
                            anchor.x,
                            anchor.y,
                            facing_keys("title", flip)
                        )
                    };
                    let upright = motif_element_quads_in(truetype_font(), &keys(Flip::default()), space);
                    let mirrored = motif_element_quads_in(truetype_font(), &keys(*flip), space);
                    let shift = if alignment == -1 { space.scale } else { 0.0 };
                    let about = space.to_output(anchor) + Vec2::new(shift, 0.0);
                    let mirror = |flipped: bool, at: f32, about: f32| if flipped { 2.0 * about - at } else { at };
                    let expected: Vec<[f32; 4]> = quad_bounds(&upright)
                        .into_iter()
                        .map(|[left, top, right, bottom]| {
                            let (first_x, second_x) = (
                                mirror(flip.horizontal, left, about.x),
                                mirror(flip.horizontal, right, about.x),
                            );
                            let (first_y, second_y) = (
                                mirror(flip.vertical, top, about.y),
                                mirror(flip.vertical, bottom, about.y),
                            );
                            [
                                first_x.min(second_x),
                                first_y.min(second_y),
                                first_x.max(second_x),
                                first_y.max(second_y),
                            ]
                        })
                        .collect();
                    let actual = quad_bounds(&mirrored);
                    let case =
                        format!("{output_width} {text:?} {flip:?} {alignment}: {actual:?}, expected {expected:?}");
                    assert_eq!(actual.len(), expected.len(), "{case}");
                    assert!(!actual.is_empty(), "{case}");
                    // Each glyph where it is expected, whichever order snapping leaves them in.
                    let close = |one: &[f32; 4], other: &[f32; 4]| {
                        one.iter()
                            .zip(other)
                            .all(|(edge, expected_edge)| (edge - expected_edge).abs() < SNAPPED + SNAPPED)
                    };
                    for expected_one in &expected {
                        assert!(actual.iter().any(|one| close(one, expected_one)), "{case}");
                    }
                }
            }
        }
    }
}

/// Where `[Combo]`'s first side rests, and its second's.
const COMBO_POSITIONS: [Vec2; 2] = [Vec2::new(30.0, 100.0), Vec2::new(290.0, 100.0)];
const COMBO_COUNTER_OFFSET: Vec2 = Vec2::new(2.0, 3.0);
const COMBO_TEXT_OFFSET: Vec2 = Vec2::new(6.0, -2.0);
/// What the combo's text writes after (or, from the right, before) its number.
const COMBO_TEXT: &str = "21";

/// Side `side`'s `[Combo]`, its number and its text written as `look` says, read from a
/// `fight.def`.
fn combo(side: usize, look: Look) -> FightScreenCombo {
    let team = format!("team{}", side + 1);
    let position = COMBO_POSITIONS[side];
    let text = format!(
        "[Combo]\n{team}.pos = {},{}\n{}{}{team}.text.text = \"{COMBO_TEXT}\"\n",
        position.x,
        position.y,
        look.keys(&format!("{team}.counter"), COMBO_COUNTER_OFFSET),
        look.keys(&format!("{team}.text"), COMBO_TEXT_OFFSET),
    );
    let [first, second] = FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(&text)).combos;
    [first, second].into_iter().nth(side).expect("two sides")
}

/// Where side `side`'s combo of `hits` is expected at rest: from the left, the number at the
/// side's place and the text the number's measured width on; from the right, the text at the
/// side's place and the number the text's measured width before it. Each part is then at its
/// own offset.
fn expected_combo_pixels(side: usize, look: Look, hits: i32) -> Vec<Vec2> {
    let number = hits.to_string();
    let position = COMBO_POSITIONS[side];
    let (number_x, text_x) = if side == 0 {
        (position.x, position.x + expected_width(&number, look.scale))
    } else {
        (position.x - expected_width(COMBO_TEXT, look.scale), position.x)
    };
    let mut points = expected_pixels(
        &number,
        look,
        Vec2::new(number_x, position.y) + COMBO_COUNTER_OFFSET,
        TextScreen::Fight,
    );
    points.extend(expected_pixels(
        COMBO_TEXT,
        look,
        Vec2::new(text_x, position.y) + COMBO_TEXT_OFFSET,
        TextScreen::Fight,
    ));
    sorted(points)
}

#[test]
fn a_combos_number_and_text_land_as_expected_whichever_way_they_face() {
    let hits = 12;
    for side in 0..2 {
        for look in every_look() {
            let combo = combo(side, look);
            let mut page = Page::new(bitmap_font(&glyph_sprites()));
            let pictures = NoPictures::new();
            let mut view = ComboView::create(
                &mut page.renderer,
                &mut page.images,
                &mut page.layer,
                pictures.source(&page.fonts, space()),
                &combo,
            )
            .unwrap();
            // At rest, its parts where the hits place them.
            let state: ComboState = super::combo_tests::state(&combo, hits);
            view.update(
                &mut page.renderer,
                &mut page.images,
                &mut page.layer,
                pictures.source(&page.fonts, space()),
                &combo,
                &state,
            )
            .unwrap();
            assert_same_pixels(
                &drawn_pixels(&page.quads()),
                &expected_combo_pixels(side, look, hits),
                &format!("side {side} {look:?}"),
            );
        }
    }
}

/// Where the victory screen's quote and the versus screen's match number are written.
const SCREEN_TEXT_AT: Vec2 = Vec2::new(60.0, 180.0);

/// Makes the line a screen writes `element`'s words on, then writes `texts` on it one after
/// another, as the screen does, each checked against where it is expected.
fn assert_rewrites_land_as_expected(element: &ElementDefinition, look: Look, texts: &[String], case: &str) {
    let sprites = glyph_sprites();
    let mut page = Page::new(bitmap_font(&sprites));
    let mut line = element_text_line(&mut page.renderer, &mut page.images, &page.fonts, element, &space())
        .unwrap()
        .expect("a text");
    for text in texts {
        line.set_text(&mut page.renderer, &mut page.images, &mut page.layer, &page.fonts, text)
            .unwrap();
        assert_same_pixels(
            &drawn_pixels(&page.quads()),
            &expected_pixels(text, look, SCREEN_TEXT_AT, TextScreen::Other),
            &format!("{case} {look:?} \"{text}\""),
        );
    }
}

#[test]
fn the_victory_quote_lands_as_expected_whichever_way_it_faces_as_quotes_change() {
    let quotes = ["12".to_string(), "21\n1".to_string(), "2".to_string()];
    for look in every_look() {
        let text = format!(
            "[Victory Screen]\n{}winquote.text = \"1\"\n",
            look.keys("winquote", SCREEN_TEXT_AT)
        );
        let definition = VictoryScreenDefinition::from_text(&TextFile::parse(&text), DEFAULT_LANGUAGE);
        assert_rewrites_land_as_expected(&definition.quote, look, &quotes, "the quote");
    }
}

#[test]
fn the_versus_match_number_lands_as_expected_whichever_way_it_faces_as_matches_go_by() {
    for look in every_look() {
        let text = format!(
            "[VS Screen]\n{}match.text = \"%i2\"\n",
            look.keys("match", SCREEN_TEXT_AT)
        );
        let definition = VersusScreenDefinition::from_text(&TextFile::parse(&text), DEFAULT_LANGUAGE);
        let element = &definition.match_number;
        let ElementType::Text { text: template, .. } = &element.element_type else {
            panic!("a text");
        };
        let numbers: Vec<String> = [1, 12, 2].map(|number| match_text(template, number)).to_vec();
        assert_rewrites_land_as_expected(element, look, &numbers, "the match number");
    }
}
