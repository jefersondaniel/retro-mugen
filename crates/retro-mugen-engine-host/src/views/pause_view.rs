//! [`PauseView`]: what a paused fight shows over it, the word PAUSE or training's menu.
//!
//! Both are the program's own, whatever the motif, written with the bundled font.

use engine::prelude::*;
use engine::Renderer;
use mugen_fight::{DummySettings, TrainingMenu, TrainingMenuItem};
use mugen_fonts::{TextAlignment, Tint, FULL_INTENSITY};
use mugen_geometry::{CoordinateSpace, Rectangle};
use retro_mugen_game::{CombatScreenState, MotifResources};

use crate::images::ScreenImages;
use crate::views::built_in_text::{built_in_fonts, built_in_text, BUILT_IN_WIDTH};
use crate::views::draw_layer::DrawLayer;
use crate::views::element_view::{ElementSource, ElementView};
use crate::views::layer_priorities::LayerPriorities;
use crate::views::text::MotifFonts;
use crate::views::view_layers::ViewLayers;

// Sizes and places are in pixels of the built-in drawing, `BUILT_IN_WIDTH` wide, scaled with the
// motif.

/// How wide the border line is: the corners of a box are inclusive, so this is also the one pixel
/// a box's far edges add.
const BORDER_WIDTH: f32 = 1.0;
const CHANNEL_MAXIMUM: f32 = 255.0;
/// The middle of the drawing across, where the menu's title is centred.
const MIDDLE: f32 = BUILT_IN_WIDTH as f32 / 2.0;

/// What a pause writes, and where it is centred and its baseline sits. Follows Ikemen-GO, whose
/// pause menu has this title there. Our own rules: without that menu's dark overlay, so a paused
/// fight can be looked at, and over a shadow, so it reads on a light stage.
const PAUSE_TEXT: &str = "PAUSE";
const PAUSE_PLACE: Vec2 = Vec2::new(159.0, 19.0);

/// The training menu's panel, our own design as the menu's sizes are: a see-through dark inside and
/// one light grey border, as the information box's frame. The documentation gives its rows
/// (`readme.txt`).
const INSIDE: ([u8; 3], f32) = ([0, 0, 0], 0.625);
const BORDER: ([u8; 3], f32) = ([192, 192, 192], 1.0);

/// The training menu's box: its edges, the baseline of its title and of its first row, how far
/// each row is below the one before, and how far its texts stay inside the box.
const MENU_TITLE: &str = "Training Menu";
const MENU_LEFT: f32 = 64.0;
const MENU_RIGHT: f32 = 256.0;
const MENU_TOP: f32 = 48.0;
const MENU_TITLE_BASELINE: f32 = 62.0;
const MENU_FIRST_ROW_BASELINE: f32 = 80.0;
const MENU_ROW_HEIGHT: f32 = 12.0;
const MENU_PADDING: f32 = 8.0;
/// The most rows the menu has, one for each kind of row: its box is sized for them.
const MENU_MOST_ROWS: usize = 6;
/// How far a text's dark shadow is drawn right and down of it.
const SHADOW_OFFSET: f32 = 1.0;
/// The texts' tints: the shadow, a row the cursor isn't on, and the title and the row it is on.
const SHADOW_TINT: Tint = Tint {
    red: 0,
    green: 0,
    blue: 0,
};
const ROW_TINT: Tint = Tint {
    red: FULL_INTENSITY * 3 / 4,
    green: FULL_INTENSITY * 3 / 4,
    blue: FULL_INTENSITY * 3 / 4,
};
const CHOSEN_TINT: Tint = Tint::NONE;
/// A rectangle given by its corners, inclusive.
#[derive(Clone, Copy)]
struct Corners {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Corners {
    fn filled(self) -> Rectangle {
        Rectangle::from_position_and_size(
            Vec2::new(self.left, self.top),
            Vec2::new(
                self.right - self.left + BORDER_WIDTH,
                self.bottom - self.top + BORDER_WIDTH,
            ),
        )
    }

    /// Its four edges.
    fn edges(self) -> [Rectangle; 4] {
        let width = self.right - self.left + BORDER_WIDTH;
        let height = self.bottom - self.top + BORDER_WIDTH;
        [
            Rectangle::from_position_and_size(Vec2::new(self.left, self.top), Vec2::new(width, BORDER_WIDTH)),
            Rectangle::from_position_and_size(Vec2::new(self.left, self.bottom), Vec2::new(width, BORDER_WIDTH)),
            Rectangle::from_position_and_size(Vec2::new(self.left, self.top), Vec2::new(BORDER_WIDTH, height)),
            Rectangle::from_position_and_size(Vec2::new(self.right, self.top), Vec2::new(BORDER_WIDTH, height)),
        ]
    }
}

fn color(channels: [u8; 3], alpha: f32) -> Color {
    let [red, green, blue] = channels.map(|channel| channel as f32 / CHANNEL_MAXIMUM);
    Color::rgba(red, green, blue, alpha)
}

/// What shows.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Shown {
    Nothing,
    Pause,
    Menu {
        menu: TrainingMenu,
        settings: DummySettings,
    },
}

/// Where the built-in drawing lands in the motif, and from there in the output.
#[derive(Clone, Copy)]
pub(crate) struct Placement {
    space: CoordinateSpace,
    /// Motif pixels per pixel of that drawing.
    scale: f32,
}

impl Placement {
    /// The built-in drawing in a motif drawn in `space`.
    pub(crate) fn in_motif(space: CoordinateSpace) -> Self {
        Self {
            space,
            scale: space.local.width.max(1) as f32 / BUILT_IN_WIDTH as f32,
        }
    }

    fn point(&self, x: f32, y: f32) -> Vec2 {
        Vec2::new(x, y) * self.scale
    }

    fn output(&self, rectangle: Rectangle) -> Rectangle {
        Rectangle::from_position_and_size(
            self.space.to_output(rectangle.position() * self.scale),
            rectangle.size() * self.scale * self.space.scale,
        )
    }
}

/// The menu's panel: its inside and its border, hidden.
struct BoxItems {
    items: Vec<ItemId>,
}

impl BoxItems {
    fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        placement: Placement,
        corners: Corners,
    ) -> anyhow::Result<Self> {
        let white = images.white(renderer)?;
        let mut items = Vec::new();
        let mut add = |renderer: &mut Renderer, rectangle: Rectangle, color: Color| -> anyhow::Result<()> {
            let output = placement.output(rectangle);
            let init = layer
                .next_sprite()
                .position(output.position())
                .scale(output.size())
                .color_mod(color)
                .visible(false);
            items.push(renderer.create_sprite(white.sprite(), init)?);
            Ok(())
        };
        let (inside_color, inside_alpha) = INSIDE;
        add(renderer, corners.filled(), color(inside_color, inside_alpha))?;
        let (border_color, border_alpha) = BORDER;
        for edge in corners.edges() {
            add(renderer, edge, color(border_color, border_alpha))?;
        }
        Ok(Self { items })
    }

    fn set_visible(&self, renderer: &mut Renderer, visible: bool) -> anyhow::Result<()> {
        for item in &self.items {
            renderer.update_sprite(*item, SpriteMutation::new().visible(visible))?;
        }
        Ok(())
    }
}

/// The word PAUSE, hidden until shown.
pub(crate) struct PauseWord {
    /// Its shadow and the word over it.
    texts: [ElementView; 2],
}

impl PauseWord {
    /// Makes it on `layer`, writing with the built-in font: `source` gives the rest.
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        placement: Placement,
        source: ElementSource,
    ) -> anyhow::Result<Self> {
        let fonts = built_in_fonts(placement.space.local.width);
        let word = ShadowedText {
            text: PAUSE_TEXT,
            alignment: TextAlignment::Center,
            tint: CHOSEN_TINT,
            at: PAUSE_PLACE,
        };
        let texts = word.create(
            renderer,
            images,
            layer,
            placement,
            ElementSource {
                fonts: &fonts,
                ..source
            },
        )?;
        Ok(Self { texts })
    }

    pub(crate) fn set_visible(&mut self, renderer: &mut Renderer, visible: bool) -> anyhow::Result<()> {
        for text in &mut self.texts {
            text.set_visible(renderer, visible)?;
        }
        Ok(())
    }
}

/// The word PAUSE and training's menu, on a layer over the whole fight.
pub(crate) struct PauseView {
    layer: DrawLayer,
    placement: Placement,
    fonts: MotifFonts,
    pause_word: PauseWord,
    menu_box: BoxItems,
    menu_title: [ElementView; 2],
    /// The menu's rows, made again when what they say changes.
    menu_rows: Vec<ElementView>,
    shown: Shown,
}

impl PauseView {
    /// Makes both, hidden. The menu's rows are made when it shows.
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        resources: &MotifResources,
        source: ElementSource,
    ) -> anyhow::Result<Self> {
        let mut layer = DrawLayer::from_layer(view_layers.create_unfaded_layer(renderer, priorities)?);
        let placement = Placement::in_motif(resources.space);
        let fonts = built_in_fonts(resources.space.local.width);
        let pause_word = PauseWord::create(renderer, images, &mut layer, placement, source)?;
        let corners = Corners {
            left: MENU_LEFT,
            top: MENU_TOP,
            right: MENU_RIGHT,
            bottom: MENU_FIRST_ROW_BASELINE + (MENU_MOST_ROWS - 1) as f32 * MENU_ROW_HEIGHT + MENU_PADDING,
        };
        let menu_box = BoxItems::create(renderer, images, &mut layer, placement, corners)?;
        let title = ShadowedText {
            text: MENU_TITLE,
            alignment: TextAlignment::Center,
            tint: CHOSEN_TINT,
            at: Vec2::new(MIDDLE, MENU_TITLE_BASELINE),
        };
        let menu_title = title.create(
            renderer,
            images,
            &mut layer,
            placement,
            ElementSource {
                fonts: &fonts,
                ..source
            },
        )?;
        Ok(Self {
            layer,
            placement,
            fonts,
            pause_word,
            menu_box,
            menu_title,
            menu_rows: Vec::new(),
            shown: Shown::Nothing,
        })
    }

    /// Shows the word PAUSE or the menu while the fight is paused, and changes the menu's rows
    /// when what they say does.
    pub(crate) fn update(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        source: ElementSource,
        state: &CombatScreenState,
    ) -> anyhow::Result<()> {
        let shown = match (state.paused, state.training_menu, state.fight.training_dummy()) {
            (false, ..) => Shown::Nothing,
            (true, Some(menu), Some(settings)) if menu.shown => Shown::Menu { menu, settings },
            (true, ..) => Shown::Pause,
        };
        if shown == self.shown {
            return Ok(());
        }
        self.shown = shown;
        self.pause_word.set_visible(renderer, shown == Shown::Pause)?;
        let menu = matches!(shown, Shown::Menu { .. });
        self.menu_box.set_visible(renderer, menu)?;
        for title in &mut self.menu_title {
            title.set_visible(renderer, menu)?;
        }
        for row in self.menu_rows.drain(..) {
            row.remove(renderer)?;
        }
        if let Shown::Menu { menu, settings } = shown {
            self.make_rows(renderer, images, source, &menu, &settings)?;
        }
        Ok(())
    }

    /// The menu's rows.
    fn make_rows(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        source: ElementSource,
        menu: &TrainingMenu,
        settings: &DummySettings,
    ) -> anyhow::Result<()> {
        let source = ElementSource {
            fonts: &self.fonts,
            ..source
        };
        let items: &[TrainingMenuItem] = menu.items();
        for (row, item) in items.iter().enumerate() {
            let baseline = MENU_FIRST_ROW_BASELINE + row as f32 * MENU_ROW_HEIGHT;
            let tint = if row == menu.cursor { CHOSEN_TINT } else { ROW_TINT };
            let texts = [
                (item.label(), TextAlignment::Left, MENU_LEFT + MENU_PADDING),
                (
                    item.value_name(settings),
                    TextAlignment::Right,
                    MENU_RIGHT - MENU_PADDING,
                ),
            ];
            for (text, alignment, x) in texts {
                let written = ShadowedText {
                    text,
                    alignment,
                    tint,
                    at: Vec2::new(x, baseline),
                };
                for mut view in written.create(renderer, images, &mut self.layer, self.placement, source)? {
                    view.set_visible(renderer, true)?;
                    self.menu_rows.push(view);
                }
            }
        }
        Ok(())
    }
}

/// A text the pause view writes in the built-in font, over its dark shadow.
struct ShadowedText<'a> {
    text: &'a str,
    alignment: TextAlignment,
    tint: Tint,
    /// Where it is written, in pixels of the built-in drawing.
    at: Vec2,
}

impl ShadowedText<'_> {
    /// Its shadow and the text over it, hidden.
    fn create(
        &self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        placement: Placement,
        source: ElementSource,
    ) -> anyhow::Result<[ElementView; 2]> {
        let mut write = |tint: Tint, at: Vec2| {
            let element = built_in_text(self.text, self.alignment, tint);
            ElementView::create_on_layer(renderer, images, layer, source, &element, placement.point(at.x, at.y))
        };
        let shadow = write(SHADOW_TINT, self.at + Vec2::splat(SHADOW_OFFSET))?;
        let text = write(self.tint, self.at)?;
        Ok([shadow, text])
    }
}
