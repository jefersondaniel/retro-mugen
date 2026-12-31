//! [`OptionsView`]: everything the options screen shows.
//!
//! The screen is the program's own, whatever the motif, in the screen's pixels: a panel, its rows
//! in the program's own font, a bar behind the row under each cursor, a box for what Load and
//! Save say, and the key config over the input page. Only the background, the title and the
//! font's size come from elsewhere. Everything is made once; a frame changes visibility, a
//! layer's colour, and a value's or binding's text when it changes.

mod key_config_view;

use std::fmt::Write;
use std::sync::Arc;

use engine::prelude::*;
use engine::Renderer;
use mugen_backgrounds::BackgroundLayer;
use mugen_config::GameSettings;
use mugen_elements::{ElementDefinition, ElementType};
use mugen_fonts::{Font as MugenFont, FontSelection, TextAlignment, Tint, FULL_INTENSITY};
use mugen_geometry::Rectangle;
use mugen_screens::{
    fit_menu_font, ColumnPlace, DialogLayout, KeyConfigState, MeasureText, MenuMetrics, MenuSpacing, OfferedRows,
    OptionRow, OptionSetting, OptionValue, OptionsMenu, OptionsMessage, OptionsPage, OptionsScreenState, OptionsTitle,
    PageLayout, PageRows, ScreenFade, TrueTypeLineMetrics, CAPTURING_CURSOR_GLOW, FIXED_JOYSTICK, UNFADED_LEVEL,
};
use mugen_sprites::{Blending, Color as SpriteColor};
use retro_mugen_game::{output_size, MotifResources};

use crate::images::{blend_mode, engine_color, ScreenFont, ScreenImages, MAXIMUM_CHANNEL_VALUE};
use crate::views::background_view::{prepare_background, viewport, BackgroundSource, BackgroundView};
use crate::views::draw_layer::DrawLayer;
use crate::views::element_view::{ElementSource, ElementView, MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::layer_priorities::LayerPriorities;
use crate::views::screen_clear::ScreenClear;
use crate::views::text::{screen_pixel_shift, MotifFonts, TextLine, TextMaker, WrittenText, OUTPUT_PIXEL_SHIFT};
use crate::views::view_layers::ViewLayers;

use key_config_view::{KeyConfigLayers, KeyConfigLook, KeyConfigTitle, KeyConfigView};

/// How many cursor bars glow at once: one for each player's cursor on the input page.
const CURSOR_BARS: usize = 2;
/// The bar behind the button the key config asks for.
const CAPTURE_BARS: usize = 1;

// Our own design for the screen's colours and words, as the motif can't change them: a panel
// that darkens the background inside a frame, an opaque dialog with an outline, grey rows, the row
// under the cursor bright, and a colour for each player.

/// How opaque the panel behind the rows is, in the dialog's own [`DIALOG_COLOR`]. Our own design:
/// one dark colour for both, opaque enough here for the rows to read on any motif's background.
const PANEL_OPACITY: f32 = 0.8;
const PANEL_BLENDING: BlendMode = BlendMode::Alpha;
/// The frame around the panel: a solid grey, a step dimmer than the dialog's outline.
const BORDER_COLOR: SpriteColor = SpriteColor::new(0xA0, 0xA0, 0xA0);
const BORDER_BLENDING: Blending = Blending::None;
/// The dialog box's inside, opaque, and its outline.
const DIALOG_COLOR: SpriteColor = SpriteColor::new(0x10, 0x10, 0x30);
const DIALOG_OUTLINE_COLOR: SpriteColor = SpriteColor::new(0xC0, 0xC0, 0xC0);
const DIALOG_BLENDING: Blending = Blending::None;

/// A tint of every channel at `level`, out of [`FULL_INTENSITY`].
const fn grey(level: u16) -> Tint {
    Tint {
        red: level,
        green: level,
        blue: level,
    }
}

/// The text's colours: rows, the row under the cursor, the keys a row names, titles and the
/// dialog's words, and dimmed rows.
const NORMAL_TEXT: Tint = grey(FULL_INTENSITY * 3 / 4);
const HIGHLIGHTED_TEXT: Tint = Tint {
    red: FULL_INTENSITY,
    green: FULL_INTENSITY,
    blue: FULL_INTENSITY / 2,
};
const HINT_TEXT: Tint = Tint {
    red: FULL_INTENSITY * 9 / 16,
    green: FULL_INTENSITY * 5 / 8,
    blue: FULL_INTENSITY * 3 / 4,
};
const WHITE_TEXT: Tint = Tint::NONE;
/// The rows a host that remaps controls itself won't let change: the Joystick rows it fixes on,
/// and Joystick Config.
const DIMMED_TEXT: Tint = grey(FULL_INTENSITY * 3 / 8);
/// Each player's header over their column, in their colour: cyan for player 1 and red for
/// player 2. The colours are our own: Ikemen-GO's are near white and red.
const PLAYER_NAMES: [(&str, Tint); 2] = [
    (
        "Player 1",
        Tint {
            red: FULL_INTENSITY / 4,
            green: FULL_INTENSITY * 7 / 8,
            blue: FULL_INTENSITY,
        },
    ),
    (
        "Player 2",
        Tint {
            red: FULL_INTENSITY,
            green: FULL_INTENSITY / 4,
            blue: FULL_INTENSITY / 4,
        },
    ),
];
/// Room for a value's text, so writing one allocates nothing.
const VALUE_TEXT_CAPACITY: usize = 32;

/// A rectangle drawn as one white sprite tinted `color`, hidden.
pub(super) fn create_rectangle(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    layer: &mut DrawLayer,
    rectangle: Rectangle,
    color: Color,
    blend: BlendMode,
) -> anyhow::Result<ItemId> {
    let white = images.white(renderer)?;
    let init = layer
        .next_sprite()
        .position(rectangle.position())
        .scale(rectangle.size())
        .color_mod(color)
        .blend(blend)
        .visible(false);
    renderer.create_sprite(white.sprite(), init)
}

pub(super) fn set_items_visible(renderer: &mut Renderer, items: &[ItemId], visible: bool) -> anyhow::Result<()> {
    for item in items {
        renderer.update_sprite(*item, SpriteMutation::new().visible(visible))?;
    }
    Ok(())
}

/// Where the screen's pixels, in which the screen is laid out, sit on the output.
#[derive(Clone, Copy)]
pub(super) struct ScreenPlace {
    offset: Vec2,
}

impl ScreenPlace {
    pub(super) fn point(&self, x: i32, y: i32) -> Vec2 {
        Vec2::new(x as f32, y as f32) + self.offset
    }

    pub(super) fn rectangle(&self, rectangle: Rectangle) -> Rectangle {
        rectangle.translated(self.offset)
    }
}

/// A layer of its own for the bars behind highlighted rows: white sprites added to what is behind
/// them, the layer's colour their brightness. The layer leaves the fade alone, and its colour
/// carries it instead, so a faded screen dims the light the bars add. Our own design.
pub(super) struct GlowLayer {
    layer: LayerId,
    bars: Vec<ItemId>,
    applied: Option<Color>,
}

impl GlowLayer {
    fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        bars: usize,
    ) -> anyhow::Result<Self> {
        let layer = view_layers.create_unfaded_layer(renderer, priorities)?;
        let mut draw_layer = DrawLayer::from_layer(layer);
        let white = images.white(renderer)?;
        let bars = (0..bars)
            .map(|_| {
                let init = draw_layer.next_sprite().blend(blend_mode(Blending::ADD)).visible(false);
                renderer.create_sprite(white.sprite(), init)
            })
            .collect::<anyhow::Result<_>>()?;
        Ok(Self {
            layer,
            bars,
            applied: None,
        })
    }

    /// Puts bar `bar` over `rectangle`, in output pixels, or hides it.
    pub(super) fn place(
        &self,
        renderer: &mut Renderer,
        bar: usize,
        rectangle: Option<Rectangle>,
    ) -> anyhow::Result<()> {
        let Some(&item) = self.bars.get(bar) else {
            return Ok(());
        };
        let mutation = match rectangle {
            Some(rectangle) => SpriteMutation::new()
                .position(rectangle.position())
                .scale(rectangle.size())
                .visible(true),
            None => SpriteMutation::new().visible(false),
        };
        renderer.update_sprite(item, mutation)?;
        Ok(())
    }

    /// Shows the bars at a brightness of `glow`, under `fade`.
    fn set_glow(&mut self, renderer: &mut Renderer, glow: u8, fade: ScreenFade) -> anyhow::Result<()> {
        self.set_color(renderer, SpriteColor::new(glow, glow, glow), fade)
    }

    /// Shows the bars in `color`, under `fade`: as much of it as the fade leaves of the screen.
    fn set_color(&mut self, renderer: &mut Renderer, color: SpriteColor, fade: ScreenFade) -> anyhow::Result<()> {
        let strength = f32::from(fade.level.min(UNFADED_LEVEL)) / f32::from(UNFADED_LEVEL);
        let channel = |value: u8| f32::from(value) / MAXIMUM_CHANNEL_VALUE * strength;
        let color = Color::rgb(channel(color.red), channel(color.green), channel(color.blue));
        if self.applied == Some(color) {
            return Ok(());
        }
        self.applied = Some(color);
        renderer.set_layer_color(self.layer, LayerColor::tint(color))?;
        Ok(())
    }
}

/// A text in its colour off the cursor and on it, written again when what it shows changes.
pub(super) struct ChangingText<T> {
    lines: [TextLine; 2],
    shown: Option<T>,
}

impl<T: PartialEq + Copy> ChangingText<T> {
    /// Right-aligned at `right_end`, in output pixels, drawn at `scale`, written later.
    pub(super) fn new(right_end: Vec2, scale: Vec2) -> Self {
        Self {
            lines: [NORMAL_TEXT, HIGHLIGHTED_TEXT].map(|tint| {
                TextLine::new(
                    selection(TextAlignment::Right, tint),
                    right_end,
                    scale,
                    OUTPUT_PIXEL_SHIFT,
                )
            }),
            shown: None,
        }
    }

    /// Whether `shown` differs from what was written last, which it then is, or what was written
    /// waits for a face, so that it is written once the face is here.
    pub(super) fn changes_to(&mut self, shown: T) -> bool {
        let changed = self.shown != Some(shown) || self.lines.iter().any(TextLine::waiting);
        self.shown = Some(shown);
        changed
    }

    /// Writes `text` in both colours.
    pub(super) fn write(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        fonts: &MotifFonts,
        text: &str,
    ) -> anyhow::Result<()> {
        for line in &mut self.lines {
            line.set_text(renderer, images, layer, fonts, text)?;
        }
        Ok(())
    }

    /// Shows the colour on the cursor or off it, or hides both.
    pub(super) fn show(&mut self, renderer: &mut Renderer, shown: bool, highlighted: bool) -> anyhow::Result<()> {
        self.lines[0].set_visible(renderer, shown && !highlighted)?;
        self.lines[1].set_visible(renderer, shown && highlighted)
    }
}

/// A label off the cursor and on it.
pub(super) type Label = [WrittenText; 2];

/// Writes `text` in both colours from `left_end`.
pub(super) fn make_label(
    maker: &mut TextMaker,
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    text: &str,
    left_end: Vec2,
) -> anyhow::Result<Label> {
    Ok([
        maker.make(
            renderer,
            images,
            selection(TextAlignment::Left, NORMAL_TEXT),
            text,
            left_end,
        )?,
        maker.make(
            renderer,
            images,
            selection(TextAlignment::Left, HIGHLIGHTED_TEXT),
            text,
            left_end,
        )?,
    ])
}

/// Writes a key's name, such as `(F1)`, ending at `right_end`.
pub(super) fn make_hint(
    maker: &mut TextMaker,
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    hint: &str,
    right_end: Vec2,
) -> anyhow::Result<WrittenText> {
    maker.make(
        renderer,
        images,
        selection(TextAlignment::Right, HINT_TEXT),
        hint,
        right_end,
    )
}

/// Shows the colour on the cursor or off it, or hides both.
pub(super) fn show_label(renderer: &mut Renderer, label: &Label, shown: bool, highlighted: bool) -> anyhow::Result<()> {
    label[0].set_visible(renderer, shown && !highlighted)?;
    label[1].set_visible(renderer, shown && highlighted)
}

/// Writes each player's name, centred over their column.
pub(super) fn make_player_names(
    maker: &mut TextMaker,
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    place: ScreenPlace,
    layout: &PageLayout,
) -> anyhow::Result<Vec<WrittenText>> {
    let mut names = Vec::with_capacity(PLAYER_NAMES.len());
    for (player, (name, tint)) in PLAYER_NAMES.into_iter().enumerate() {
        let anchor = layout.player_name_anchor(player);
        let at = place.point(anchor.x, anchor.y);
        names.push(maker.make(renderer, images, selection(TextAlignment::Center, tint), name, at)?);
    }
    Ok(names)
}

/// A row's texts in one column: its label and its value or hint, each off the cursor and on it.
struct RowText {
    labels: Label,
    /// The label while the row can't change: Joystick and Joystick Config on a host that remaps
    /// controls itself.
    dimmed: Option<WrittenText>,
    value: Option<ChangingText<OptionValue>>,
    /// The value while the row can't change: Joystick's Enabled, on a host that fixes the pads
    /// on.
    dimmed_value: Option<WrittenText>,
    hint: Option<WrittenText>,
}

/// Which rows of the input page show dimmed.
#[derive(Clone, Copy, PartialEq, Eq)]
struct DimmedRows {
    /// Each player's Joystick: the host fixes the pads on.
    joystick: bool,
    /// Joystick Config, which doesn't open: the host remaps controls itself. Its key's hint
    /// hides with it, as the key does nothing either. Our own rule, as the Joystick rows'.
    joystick_config: bool,
}

impl DimmedRows {
    fn contains(self, row: OptionRow) -> bool {
        match row {
            OptionRow::Setting(OptionSetting::Joystick) => self.joystick,
            OptionRow::JoystickConfig => self.joystick_config,
            _ => false,
        }
    }
}

/// A page's own title: the motif's text title, writing the page's name, or the screen's own,
/// centred above the panel when the motif gives none. A motif title that is a sprite or an
/// animation is the same on every page, so the pages share it instead.
enum PageTitle {
    Motif(ElementView),
    BuiltIn(WrittenText),
}

impl PageTitle {
    fn set_visible(&mut self, renderer: &mut Renderer, visible: bool) -> anyhow::Result<()> {
        match self {
            Self::Motif(title) => title.set_visible(renderer, visible),
            Self::BuiltIn(title) => title.set_visible(renderer, visible),
        }
    }
}

/// The motif's text `title` writing `text` in place of its own `title.text`, with its font and
/// placement, on `layer`. `None` when `title` isn't written with a font. Follows Ikemen-GO, whose
/// options screen writes each page's title, and the key config's, with the motif's title.
fn motif_text_title(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    layer: &mut DrawLayer,
    source: ElementSource,
    title: &ElementDefinition,
    text: &str,
) -> anyhow::Result<Option<ElementView>> {
    let ElementType::Text { font, .. } = &title.element_type else {
        return Ok(None);
    };
    let element = ElementDefinition {
        element_type: ElementType::Text {
            font: *font,
            text: text.to_string(),
        },
        ..title.clone()
    };
    ElementView::create_on_layer(renderer, images, layer, source, &element, Vec2::ZERO).map(Some)
}

/// One page's panel, title and rows.
struct PageView {
    /// The rows it was made with, which say its page too.
    page_rows: PageRows,
    layout: PageLayout,
    /// Where each column of rows is.
    columns: Vec<ColumnPlace>,
    panel: Vec<ItemId>,
    /// `None` when the pages share the motif's title.
    title: Option<PageTitle>,
    /// The players' names over their columns, when the page has a column for each.
    player_names: Vec<WrittenText>,
    /// Each column's rows.
    rows: Vec<Vec<RowText>>,
}

/// The dialog box and what it says.
struct DialogView {
    box_items: Vec<ItemId>,
    /// What Load and Save say, in the order of [`OptionsMessage::ALL`].
    messages: [WrittenText; OptionsMessage::ALL.len()],
}

/// What the frame shows, to change only what differs from the last.
#[derive(Clone, Copy, PartialEq)]
struct OptionsLook {
    page_rows: PageRows,
    /// Each column's cursor; a page with one column has only the first.
    cursors: [usize; 2],
    message: Option<OptionsMessage>,
    dimmed: DimmedRows,
    key_config: Option<KeyConfigLook>,
}

pub(crate) struct OptionsView {
    images: ScreenImages,
    view_layers: ViewLayers,
    back: BackgroundView,
    /// Where the pages' panels, texts and titles are made, kept for a page made later.
    panel_layer: DrawLayer,
    text_layer: DrawLayer,
    title_layer: DrawLayer,
    fonts: MotifFonts,
    /// The key config's fonts: the screen's font, written smaller than the pages' when the key
    /// config needs it to fit the screen.
    key_config_fonts: MotifFonts,
    place: ScreenPlace,
    /// The pages' measures, fitted to the screen.
    menu: MenuMetrics,
    screen_width: i32,
    /// Every page with the rows this game offers, made with the screen. A page with others is made
    /// only if a screen shows it.
    pages: Vec<PageView>,
    /// The motif's title when it is a sprite or an animation, which every page shares.
    shared_title: Option<ElementView>,
    cursor_bar: GlowLayer,
    capture_bar: GlowLayer,
    key_config: KeyConfigView,
    dialog: DialogView,
    front: BackgroundView,
    /// Where a value is written before it is drawn.
    value_text: String,
    applied: Option<OptionsLook>,
    /// `None` after hiding, so showing again sets the clear colour.
    applied_fade: Option<ScreenFade>,
    /// What each frame starts from, entering from black.
    screen_clear: ScreenClear,
}

/// The panel and its frame.
pub(super) fn create_panel(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    layer: &mut DrawLayer,
    place: ScreenPlace,
    layout: &PageLayout,
) -> anyhow::Result<Vec<ItemId>> {
    let borders = layout.borders();
    let mut items = Vec::with_capacity(1 + borders.len());
    let panel = place.rectangle(layout.panel());
    items.push(create_rectangle(
        renderer,
        images,
        layer,
        panel,
        Color {
            a: PANEL_OPACITY,
            ..engine_color(DIALOG_COLOR)
        },
        PANEL_BLENDING,
    )?);
    for border in borders {
        items.push(create_rectangle(
            renderer,
            images,
            layer,
            place.rectangle(border),
            engine_color(BORDER_COLOR),
            blend_mode(BORDER_BLENDING),
        )?);
    }
    Ok(items)
}

/// What the screen's titles are drawn from: the motif's sprites, actions and fonts, straight on.
fn title_source(resources: &MotifResources) -> ElementSource<'_> {
    ElementSource {
        sprites: &resources.motif_sprites,
        animations: &resources.motif.animations,
        fonts: &resources.fonts,
        space: resources.space,
        // The motif's screens see elements straight on. Follows Ikemen-GO.
        perspective: None,
        flip_pixel: MOTIF_FLIP_PIXEL,
        frame_angle_follows_facing: MOTIF_FRAME_ANGLE_FOLLOWS_FACING,
        right_aligned_shift: screen_pixel_shift(&resources.space),
    }
}

pub(super) fn background_source(resources: &MotifResources) -> BackgroundSource<'_> {
    BackgroundSource {
        definition: &resources.motif.options_background,
        sprites: &resources.options_sprites,
        animations: &resources.motif.animations,
        space: resources.space,
        viewport: viewport(&resources.space),
        camera: Vec2::ZERO,
        parallax_camera_height: 0.0,
        camera_motion: mugen_backgrounds::CameraMotion::STILL,
        zoom: mugen_backgrounds::BackgroundZoom::NONE,
    }
}

/// The font the screen writes with: its own, else the program's fallback when the renderer can't
/// make it and the content has one.
fn options_font(renderer: &mut Renderer, images: &mut ScreenImages, resources: &MotifResources) -> Arc<MugenFont> {
    let fonts = &resources.options_fonts;
    let usable = match images.fonts().font(renderer, &fonts.font) {
        Ok(font) => !matches!(font, ScreenFont::Unusable),
        Err(error) => {
            engine::log::warn!("the options screen's font can't be drawn: {error}");
            false
        }
    };
    match (&fonts.fallback, usable) {
        (Some(fallback), false) => fallback.clone(),
        _ => fonts.font.clone(),
    }
}

/// How wide `text` is written in the screen's font `font`, in screen pixels, as the text is
/// laid out when it is written: a bitmap font's at the scale `menu` draws it at. A TrueType font
/// that can't say yet, waiting for a face, takes
/// [`OptionsFontMetrics::estimated_width`](mugen_screens::OptionsFontMetrics::estimated_width).
fn text_width(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    font: &Arc<MugenFont>,
    menu: MenuMetrics,
    text: &str,
) -> i32 {
    let measured = match font.as_ref() {
        MugenFont::Bitmap(bitmap) => Some(mugen_fonts::measure_line(bitmap, text) * menu.text_scale),
        MugenFont::TrueType(truetype) => {
            // Written at the font's own size: the screen writes unscaled.
            let size = truetype.size.height.max(1);
            images
                .fonts()
                .truetype_writing(renderer, font, truetype, text)
                .ok()
                .flatten()
                .and_then(|engine_font| renderer.measure_text(engine_font, size, text).ok().flatten())
                .map(|measured| measured.x)
        }
    };
    measured.map_or_else(|| menu.font.estimated_width(text), |width| width.ceil() as i32)
}

/// The font `menu` is written in and its measures, fitted to a screen `screen_height` tall:
/// `font`, or the same font smaller when its pages need it ([`fit_menu_font`]). A TrueType
/// font's ascent and descent are the renderer's, at each height it is tried at, unscaled as
/// `text_width` measures it.
fn fitted_font(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    font: &Arc<MugenFont>,
    menu: OptionsMenu,
    spacing: &MenuSpacing,
    screen_height: i32,
) -> (Arc<MugenFont>, MenuMetrics) {
    let engine_font = match font.as_ref() {
        MugenFont::TrueType(truetype) => images
            .fonts()
            .truetype_writing(renderer, font, truetype, "")
            .ok()
            .flatten(),
        MugenFont::Bitmap(_) => None,
    };
    let mut ink_at = |height: u32| {
        let metrics = renderer.font_metrics(engine_font?, height.max(1)).ok().flatten()?;
        Some(TrueTypeLineMetrics {
            ascent: metrics.ascent,
            descent: metrics.descent,
        })
    };
    let (smaller, metrics) = fit_menu_font(font, menu, spacing, screen_height, &mut ink_at);
    (smaller.map_or_else(|| font.clone(), Arc::new), metrics)
}

/// What `lay_out` makes, given a measure of texts in the screen's font `font`.
pub(super) fn measuring<T>(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    font: &Arc<MugenFont>,
    menu: MenuMetrics,
    lay_out: impl FnOnce(&mut MeasureText) -> T,
) -> T {
    lay_out(&mut |text: &str| text_width(renderer, images, font, menu, text))
}

/// The scale a page's texts are drawn at: below 1 for a bitmap font drawn smaller to fit.
pub(super) fn text_scale(layout: &PageLayout) -> Vec2 {
    Vec2::splat(layout.menu.text_scale)
}

pub(super) fn selection(alignment: TextAlignment, tint: Tint) -> FontSelection {
    FontSelection {
        font: 0,
        bank: 0,
        alignment,
        tint,
    }
}

impl OptionsView {
    /// Frees its images and items.
    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.view_layers.destroy(renderer)?;
        self.images.destroy(renderer)
    }

    /// Makes every item of the screen, hidden, its pages with the rows `offered`, and what is left
    /// of its images: those [`MenuScreen::plan`](crate::views::menu_screen::MenuScreen::plan) lists
    /// are made in `images` already.
    pub(crate) fn create(
        renderer: &mut Renderer,
        mut images: ScreenImages,
        priorities: &mut LayerPriorities,
        resources: &MotifResources,
        offered: OfferedRows,
    ) -> anyhow::Result<Self> {
        let mut view_layers = ViewLayers::new();
        let source = background_source(resources);
        prepare_background(
            renderer,
            &mut images,
            source.definition,
            source.sprites,
            source.animations,
        )?;
        let back = BackgroundView::create(
            renderer,
            &mut images,
            &mut view_layers,
            priorities,
            &source,
            BackgroundLayer::Back,
        )?;

        let font = options_font(renderer, &mut images, resources);
        let screen = output_size(&resources.space);
        let (screen_width, screen_height) = (screen.width as i32, screen.height as i32);
        let options = &resources.motif.options;
        let (page_font, menu) = fitted_font(
            renderer,
            &mut images,
            &font,
            OptionsMenu::Pages,
            options.spacing(OptionsMenu::Pages),
            screen_height,
        );
        let (key_config_font, key_config_menu) = fitted_font(
            renderer,
            &mut images,
            &font,
            OptionsMenu::KeyConfig,
            options.spacing(OptionsMenu::KeyConfig),
            screen_height,
        );
        let key_config_layout = measuring(renderer, &mut images, &key_config_font, key_config_menu, |measure| {
            PageLayout::key_config(key_config_menu, screen_width, measure)
        });
        let dialog_layout = measuring(renderer, &mut images, &page_font, menu, |measure| {
            PageLayout::new(OptionsPage::Main.rows(offered), menu, screen_width, measure).dialog(measure)
        });
        let mut fonts: MotifFonts = Default::default();
        fonts[0] = Some(page_font);
        let mut key_config_fonts: MotifFonts = Default::default();
        key_config_fonts[0] = Some(key_config_font);
        let place = ScreenPlace {
            offset: resources.space.offset,
        };

        let mut panel_layer = DrawLayer::create(renderer, &mut view_layers, priorities)?;
        let cursor_bar = GlowLayer::create(renderer, &mut images, &mut view_layers, priorities, CURSOR_BARS)?;
        let capture_bar = GlowLayer::create(renderer, &mut images, &mut view_layers, priorities, CAPTURE_BARS)?;
        let mut text_layer = DrawLayer::create(renderer, &mut view_layers, priorities)?;
        let mut title_layer = DrawLayer::create(renderer, &mut view_layers, priorities)?;
        let shared_title = match resources.motif.options.page_title() {
            OptionsTitle::Motif(element) if !matches!(element.element_type, ElementType::Text { .. }) => {
                Some(ElementView::create_on_layer(
                    renderer,
                    &mut images,
                    &mut title_layer,
                    title_source(resources),
                    element,
                    Vec2::ZERO,
                )?)
            }
            _ => None,
        };
        let key_config = KeyConfigView::create(
            renderer,
            &mut images,
            KeyConfigLayers {
                panel: &mut panel_layer,
                text: &mut text_layer,
                title: &mut title_layer,
            },
            &key_config_fonts,
            KeyConfigTitle {
                title: resources.motif.options.page_title(),
                source: title_source(resources),
            },
            place,
            key_config_layout,
        )?;
        let mut dialog_box_layer = DrawLayer::create(renderer, &mut view_layers, priorities)?;
        let mut dialog_text_layer = DrawLayer::create(renderer, &mut view_layers, priorities)?;
        let dialog = Self::create_dialog(
            renderer,
            &mut images,
            &mut dialog_box_layer,
            &mut dialog_text_layer,
            &fonts,
            place,
            dialog_layout,
            Vec2::splat(menu.text_scale),
        )?;
        let front = BackgroundView::create(
            renderer,
            &mut images,
            &mut view_layers,
            priorities,
            &source,
            BackgroundLayer::Front,
        )?;
        let mut view = Self {
            images,
            view_layers,
            back,
            panel_layer,
            text_layer,
            title_layer,
            fonts,
            key_config_fonts,
            place,
            menu,
            screen_width,
            pages: Vec::with_capacity(OptionsPage::ALL.len()),
            shared_title,
            cursor_bar,
            capture_bar,
            key_config,
            dialog,
            front,
            value_text: String::with_capacity(VALUE_TEXT_CAPACITY),
            applied: None,
            applied_fade: None,
            screen_clear: ScreenClear::new(),
        };
        for page in OptionsPage::ALL {
            view.create_page(renderer, resources, page.rows(offered))?;
        }
        Ok(view)
    }

    /// Makes the panel, title and rows of the page with `page_rows`, hidden, unless they are made
    /// already.
    fn create_page(
        &mut self,
        renderer: &mut Renderer,
        resources: &MotifResources,
        page_rows: PageRows,
    ) -> anyhow::Result<()> {
        if self.pages.iter().any(|made| made.page_rows == page_rows) {
            return Ok(());
        }
        let page = page_rows.page();
        let (menu, screen_width, place) = (self.menu, self.screen_width, self.place);
        let font = self.fonts[0]
            .clone()
            .expect("the screen's font is made with the screen");
        let layout = measuring(renderer, &mut self.images, &font, menu, |measure| {
            PageLayout::new(page_rows, menu, screen_width, measure)
        });
        let fonts = &self.fonts;
        let images = &mut self.images;
        let panel_layer = &mut self.panel_layer;
        let text_layer = &mut self.text_layer;
        let title_layer = &mut self.title_layer;
        let page_title = resources.motif.options.page_title();
        let title_source = title_source(resources);
        let columns: Vec<ColumnPlace> = layout.columns().collect();
        let panel = create_panel(renderer, images, panel_layer, place, &layout)?;
        let rows = (0..columns.len())
            .map(|column| {
                Self::create_rows(
                    renderer, images, text_layer, fonts, place, page_rows, &layout, &columns, column,
                )
            })
            .collect::<anyhow::Result<_>>()?;
        let mut maker = TextMaker {
            layer: &mut *text_layer,
            fonts,
            scale: text_scale(&layout),
            right_aligned_shift: OUTPUT_PIXEL_SHIFT,
        };
        let player_names = match page.columns() {
            1 => Vec::new(),
            _ => make_player_names(&mut maker, renderer, images, place, &layout)?,
        };
        let title = match page_title {
            // With a font, the motif's title writes the page's own.
            OptionsTitle::Motif(
                title @ ElementDefinition {
                    element_type: ElementType::Text { .. },
                    ..
                },
            ) => motif_text_title(renderer, images, title_layer, title_source, title, page.title())?
                .map(PageTitle::Motif),
            // Without a motif title, the screen writes the page's own, centred above its panel.
            OptionsTitle::BuiltIn => {
                let anchor = layout.title_anchor();
                let mut maker = TextMaker {
                    layer: &mut *title_layer,
                    fonts,
                    scale: text_scale(&layout),
                    right_aligned_shift: OUTPUT_PIXEL_SHIFT,
                };
                Some(PageTitle::BuiltIn(maker.make(
                    renderer,
                    images,
                    selection(TextAlignment::Center, WHITE_TEXT),
                    page.title(),
                    place.point(anchor.x, anchor.y),
                )?))
            }
            // A sprite or an animation, which the pages share.
            OptionsTitle::Motif(_) => None,
        };
        self.pages.push(PageView {
            page_rows,
            layout,
            columns,
            panel,
            title,
            player_names,
            rows,
        });
        Ok(())
    }

    /// Each row of column `column`: its label left, in both colours and dimmed when it can
    /// be, and its value or hint right. A page with a column for each player writes the hints in
    /// the last column only.
    #[allow(clippy::too_many_arguments)]
    fn create_rows(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        fonts: &MotifFonts,
        place: ScreenPlace,
        page_rows: PageRows,
        layout: &PageLayout,
        columns: &[ColumnPlace],
        column: usize,
    ) -> anyhow::Result<Vec<RowText>> {
        let mut rows = Vec::with_capacity(page_rows.count());
        let column_place = columns[column];
        let writes_hints = column + 1 == columns.len();
        for (index, row) in page_rows.iter().enumerate() {
            let row_place = layout.row_place(page_rows.row_slot(index), column_place);
            let label_at = place.point(row_place.label.x, row_place.label.y);
            let value_at = place.point(row_place.value.x, row_place.value.y);
            let mut maker = TextMaker {
                layer: &mut *layer,
                fonts,
                scale: text_scale(layout),
                right_aligned_shift: OUTPUT_PIXEL_SHIFT,
            };
            let labels = make_label(&mut maker, renderer, images, row.label(), label_at)?;
            let dimmed = match row {
                OptionRow::Setting(OptionSetting::Joystick) | OptionRow::JoystickConfig => Some(maker.make(
                    renderer,
                    images,
                    selection(TextAlignment::Left, DIMMED_TEXT),
                    row.label(),
                    label_at,
                )?),
                _ => None,
            };
            let dimmed_value = match row {
                OptionRow::Setting(OptionSetting::Joystick) => Some(maker.make(
                    renderer,
                    images,
                    selection(TextAlignment::Right, DIMMED_TEXT),
                    &FIXED_JOYSTICK.to_string(),
                    value_at,
                )?),
                _ => None,
            };
            let hint = match row.hint().filter(|_| writes_hints) {
                Some(hint) => Some(make_hint(&mut maker, renderer, images, hint, value_at)?),
                None => None,
            };
            let value = row.has_value().then(|| ChangingText::new(value_at, text_scale(layout)));
            rows.push(RowText {
                labels,
                dimmed,
                value,
                dimmed_value,
                hint,
            });
        }
        Ok(rows)
    }

    #[allow(clippy::too_many_arguments)]
    fn create_dialog(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        box_layer: &mut DrawLayer,
        text_layer: &mut DrawLayer,
        fonts: &MotifFonts,
        place: ScreenPlace,
        layout: DialogLayout,
        scale: Vec2,
    ) -> anyhow::Result<DialogView> {
        let outline = layout.outline();
        let mut box_items = Vec::with_capacity(1 + outline.len());
        let shapes = std::iter::once((layout.fill(), DIALOG_COLOR))
            .chain(outline.into_iter().map(|line| (line, DIALOG_OUTLINE_COLOR)));
        for (rectangle, color) in shapes {
            box_items.push(create_rectangle(
                renderer,
                images,
                box_layer,
                place.rectangle(rectangle),
                engine_color(color),
                blend_mode(DIALOG_BLENDING),
            )?);
        }
        let mut maker = TextMaker {
            layer: text_layer,
            fonts,
            scale,
            right_aligned_shift: OUTPUT_PIXEL_SHIFT,
        };
        let middle = place.point(layout.middle(), layout.baseline());
        let mut messages = Vec::with_capacity(OptionsMessage::ALL.len());
        for message in OptionsMessage::ALL {
            messages.push(maker.make(
                renderer,
                images,
                selection(TextAlignment::Center, WHITE_TEXT),
                message.text(),
                middle,
            )?);
        }
        let messages = messages
            .try_into()
            .map_err(|_| anyhow::anyhow!("a text for every message"))?;
        Ok(DialogView { box_items, messages })
    }

    pub(crate) fn warm_up(&mut self, renderer: &mut Renderer) -> bool {
        self.images.warm_up(renderer)
    }

    /// What the engine holds for the screen's images and fonts.
    pub(crate) fn held_bytes(&self, renderer: &Renderer) -> u64 {
        self.images.held_bytes(renderer)
    }

    /// Lets go of images it doesn't draw while they take more than they may, once it has shown.
    pub(crate) fn fit_images(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.images.fit(renderer)
    }

    pub(crate) fn hide(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.applied_fade = None;
        self.screen_clear.leave();
        self.view_layers.set_visible(renderer, false)
    }

    /// Shows the screen, changing what differs from the last frame shown.
    pub(crate) fn show(
        &mut self,
        renderer: &mut Renderer,
        resources: &MotifResources,
        state: &OptionsScreenState,
        settings: &GameSettings,
    ) -> anyhow::Result<()> {
        self.view_layers.set_visible(renderer, true)?;
        let fade = state.fade();
        if self.applied_fade != Some(fade) {
            self.applied_fade = Some(fade);
            self.view_layers.set_fade(renderer, fade)?;
        }
        // A background without `bgclearcolor` clears every frame to its default, black, so no
        // frame draws over the one before. Follows Ikemen-GO.
        let clear = resources
            .motif
            .options_background
            .clear_color
            .unwrap_or(SpriteColor::BLACK);
        self.screen_clear.show(renderer, Some(clear), fade);
        let source = background_source(resources);
        self.back
            .update(renderer, &mut self.images, &source, &state.background)?;
        let page_rows = state.rows();
        if !self.pages.iter().any(|page| page.page_rows == page_rows) {
            // The page with other rows, once: online play came to be offered, or went, since the
            // screen was made.
            self.create_page(renderer, resources, page_rows)?;
            let _ = self.images.warm_up(renderer);
        }
        self.show_values(renderer, state, settings)?;
        if let Some(key_config) = state.key_config() {
            self.key_config.show_bindings(
                renderer,
                &mut self.images,
                &mut self.text_layer,
                &self.key_config_fonts,
                key_config,
                &settings.controls,
            )?;
        }
        let look = OptionsLook {
            page_rows,
            cursors: [state.cursor(0), state.cursor(1)],
            message: state.message(),
            dimmed: DimmedRows {
                joystick: state.joystick_fixed(),
                joystick_config: !state.joystick_config_available(),
            },
            key_config: state.key_config().map(KeyConfigLook::of),
        };
        if self.applied != Some(look) {
            self.apply_look(renderer, self.applied, look)?;
            self.applied = Some(look);
        }
        let glow = state.cursor_glow();
        if state.is_capturing() {
            // The cursor holds still while a key is asked for, and the button asked for glows in
            // its own colour.
            self.cursor_bar.set_glow(renderer, CAPTURING_CURSOR_GLOW, fade)?;
            self.capture_bar
                .set_color(renderer, KeyConfigState::capture_bar_color(glow), fade)?;
        } else {
            self.cursor_bar.set_glow(renderer, glow, fade)?;
        }
        if let Some(title) = &mut self.shared_title {
            let element = &resources.motif.options.title;
            let frame = element.animation_frame(&resources.motif.animations, &state.title_animation);
            title.show_frame(renderer, &mut self.images, &resources.motif_sprites, frame)?;
        }
        self.front
            .update(renderer, &mut self.images, &source, &state.background)
    }

    /// Writes every value of the page shown that changed since it was last written.
    fn show_values(
        &mut self,
        renderer: &mut Renderer,
        state: &OptionsScreenState,
        settings: &GameSettings,
    ) -> anyhow::Result<()> {
        let page_rows = state.rows();
        let Some(page) = self.pages.iter_mut().find(|page| page.page_rows == page_rows) else {
            return Ok(());
        };
        for (column, rows) in page.rows.iter_mut().enumerate() {
            for (row, text) in page_rows.iter().zip(rows) {
                let Some(value) = &mut text.value else {
                    continue;
                };
                let Some(shown) = state.value(settings, column, row) else {
                    continue;
                };
                if !value.changes_to(shown) {
                    continue;
                }
                self.value_text.clear();
                write!(self.value_text, "{shown}")?;
                value.write(
                    renderer,
                    &mut self.images,
                    &mut self.text_layer,
                    &self.fonts,
                    &self.value_text,
                )?;
            }
        }
        Ok(())
    }

    /// Shows the page, rows and message `look` says, hiding what `before` showed.
    fn apply_look(
        &mut self,
        renderer: &mut Renderer,
        before: Option<OptionsLook>,
        look: OptionsLook,
    ) -> anyhow::Result<()> {
        // The key config shows instead of the page, without the motif's title.
        let page_shown = look.key_config.is_none();
        for page in &mut self.pages {
            let shown = page_shown && page.page_rows == look.page_rows;
            let was_shown =
                before.is_some_and(|before| before.key_config.is_none() && before.page_rows == page.page_rows);
            if shown || was_shown || before.is_none() {
                page.show(renderer, shown, look.cursors, look.dimmed)?;
            }
        }
        if let Some(title) = &mut self.shared_title {
            title.set_visible(renderer, page_shown)?;
        }
        match look.key_config {
            Some(key_config) => {
                let bars = self.key_config.show(renderer, Some(key_config))?;
                self.cursor_bar
                    .place(renderer, 0, bars.cursor.map(|bar| self.place.rectangle(bar)))?;
                self.cursor_bar.place(renderer, 1, None)?;
                let capture = bars.capture.map(|bar| self.place.rectangle(bar));
                self.capture_bar.place(renderer, 0, capture)?;
            }
            None => {
                if before.is_none_or(|before| before.key_config.is_some()) {
                    self.key_config.show(renderer, None)?;
                }
                self.capture_bar.place(renderer, 0, None)?;
                let page = self
                    .pages
                    .iter()
                    .find(|page| page.page_rows == look.page_rows)
                    .expect("every page is made");
                for bar in 0..CURSOR_BARS {
                    let rectangle = page.columns.get(bar).map(|&column| {
                        let slot = page.page_rows.row_slot(look.cursors[bar]);
                        self.place.rectangle(page.layout.column_bar(slot, column))
                    });
                    self.cursor_bar.place(renderer, bar, rectangle)?;
                }
            }
        }
        self.dialog.show(renderer, look.message)
    }
}

impl PageView {
    /// Shows the page with the row at each column's cursor highlighted, or hides it. A
    /// dimmed row is dimmed under the cursor too, and so is its value.
    fn show(
        &mut self,
        renderer: &mut Renderer,
        shown: bool,
        cursors: [usize; 2],
        dimmed: DimmedRows,
    ) -> anyhow::Result<()> {
        set_items_visible(renderer, &self.panel, shown)?;
        if let Some(title) = &mut self.title {
            title.set_visible(renderer, shown)?;
        }
        for name in &self.player_names {
            name.set_visible(renderer, shown)?;
        }
        for (rows, cursor) in self.rows.iter_mut().zip(cursors) {
            for ((index, row), option_row) in rows.iter_mut().enumerate().zip(self.page_rows.iter()) {
                let highlighted = cursor == index;
                let dimmed_now = dimmed.contains(option_row) && row.dimmed.is_some();
                show_label(renderer, &row.labels, shown && !dimmed_now, highlighted)?;
                if let Some(label) = &row.dimmed {
                    label.set_visible(renderer, shown && dimmed_now)?;
                }
                if let Some(hint) = &row.hint {
                    hint.set_visible(renderer, shown && !dimmed_now)?;
                }
                let value_dimmed = dimmed_now && row.dimmed_value.is_some();
                if let Some(value) = &mut row.value {
                    value.show(renderer, shown && !value_dimmed, highlighted)?;
                }
                if let Some(value) = &row.dimmed_value {
                    value.set_visible(renderer, shown && value_dimmed)?;
                }
            }
        }
        Ok(())
    }
}

impl DialogView {
    /// Shows the box with `shown` in it, or nothing.
    fn show(&mut self, renderer: &mut Renderer, shown: Option<OptionsMessage>) -> anyhow::Result<()> {
        set_items_visible(renderer, &self.box_items, shown.is_some())?;
        for (message, text) in OptionsMessage::ALL.into_iter().zip(&self.messages) {
            text.set_visible(renderer, shown == Some(message))?;
        }
        Ok(())
    }
}
