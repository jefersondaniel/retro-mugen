//! [`KeyConfigView`]: KEY CONFIG and JOYSTICK CONFIG, drawn over the options screen's
//! background in place of the input page.
//!
//! Everything is made once; a binding is written again only when it changes.
//!
//! One box, as wide as what its columns write needs ([`PageLayout::key_config`]), with each
//! device's title above it, written as the pages' titles are (see [`KeyConfigTitle`]), and each
//! player's header over their column: Config all, a row for each button, then Default, and
//! Exit in the column that has it. While the screen asks for an input, Default and Exit hide
//! and [`CAPTURE_PROMPT`] takes Exit's row, in the column asked for.

use engine::prelude::*;
use engine::Renderer;
use mugen_config::PlayerControls;
use mugen_elements::ElementType;
use mugen_fonts::TextAlignment;
use mugen_geometry::Rectangle;
use mugen_input::InputSource;
use mugen_screens::{
    binding_text, ColumnPlace, KeyConfigDevice, KeyConfigItem, KeyConfigState, OptionsTitle, PageLayout,
    CAPTURE_HELP_SLOT, CAPTURE_PROMPT, KEY_CONFIG_COLUMNS,
};

use crate::images::ScreenImages;
use crate::views::draw_layer::DrawLayer;
use crate::views::element_view::ElementSource;
use crate::views::text::{MotifFonts, TextMaker, WrittenText, OUTPUT_PIXEL_SHIFT};

use super::{
    create_panel, make_hint, make_label, make_player_names, motif_text_title, selection, set_items_visible, show_label,
    text_scale, ChangingText, Label, PageTitle, ScreenPlace, NORMAL_TEXT, WHITE_TEXT,
};

/// The devices, in the order their titles are made.
const DEVICES: [KeyConfigDevice; 2] = [KeyConfigDevice::Keyboard, KeyConfigDevice::Joystick];
/// The font selection and output position the screen's own title of a device is written with:
/// white, centred above the box, as a page's own title is.
fn device_title(layout: &PageLayout, place: ScreenPlace) -> (mugen_fonts::FontSelection, Vec2) {
    let anchor = layout.title_anchor();
    (
        selection(TextAlignment::Center, WHITE_TEXT),
        place.point(anchor.x, anchor.y),
    )
}

/// The layers the key config is made on: its box, its texts, and its titles over them, the
/// layer of the pages' titles.
pub(super) struct KeyConfigLayers<'a> {
    pub(super) panel: &'a mut DrawLayer,
    pub(super) text: &'a mut DrawLayer,
    pub(super) title: &'a mut DrawLayer,
}

/// What writes the devices' titles, as it writes the pages' titles: the motif's text title, with
/// its font and placement, which the device's title is written with in place of its own text,
/// or else the screen's own, centred above the box. Follows Ikemen-GO, whose key config writes
/// its title with the motif's title, as its pages do.
///
/// Our own rule for the rest: a motif title that is a sprite or an animation, which the pages
/// share, doesn't show over the key config, whose own title writes the device's name in its
/// place.
#[derive(Clone, Copy)]
pub(super) struct KeyConfigTitle<'a> {
    pub(super) title: OptionsTitle<'a>,
    /// What the motif's title is drawn from.
    pub(super) source: ElementSource<'a>,
}

/// The title of `device`, `None` when nothing writes it: see [`KeyConfigTitle`].
#[allow(clippy::too_many_arguments)]
fn create_title(
    maker: &mut TextMaker,
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    title_layer: &mut DrawLayer,
    title: KeyConfigTitle,
    layout: &PageLayout,
    place: ScreenPlace,
    device: KeyConfigDevice,
) -> anyhow::Result<Option<PageTitle>> {
    match title.title {
        OptionsTitle::Motif(element) if matches!(element.element_type, ElementType::Text { .. }) => Ok(
            motif_text_title(renderer, images, title_layer, title.source, element, device.title())?
                .map(PageTitle::Motif),
        ),
        OptionsTitle::Motif(_) | OptionsTitle::BuiltIn => {
            let (selection, position) = device_title(layout, place);
            let written = maker.make(renderer, images, selection, device.title(), position)?;
            Ok(Some(PageTitle::BuiltIn(written)))
        }
    }
}

/// What the key config shows, to change only what differs from the last frame.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct KeyConfigLook {
    device: KeyConfigDevice,
    cursor: KeyConfigItem,
    /// The button an input is asked for. What the screen says then never changes
    /// ([`CAPTURE_PROMPT`]).
    asked: Option<KeyConfigItem>,
}

impl KeyConfigLook {
    pub(super) fn of(state: &KeyConfigState) -> Self {
        Self {
            device: state.device,
            cursor: state.cursor(),
            asked: state.asked(),
        }
    }

    /// Whether `item` shows: Default and Exit hide while an input is asked for, when neither can
    /// be chosen.
    fn shows(self, item: KeyConfigItem) -> bool {
        self.asked.is_none() || !matches!(item, KeyConfigItem::Default { .. } | KeyConfigItem::Exit)
    }

    /// Whether `item` is lit: the one under the cursor, and the button asked for.
    fn lights(self, item: KeyConfigItem) -> bool {
        item == self.cursor || Some(item) == self.asked
    }
}

/// Where the key config's bars go, in screen pixels.
#[derive(Default)]
pub(super) struct KeyConfigBars {
    /// Behind the cursor's row, but where the other bar is.
    pub(super) cursor: Option<Rectangle>,
    /// Behind the button an input is asked for.
    pub(super) capture: Option<Rectangle>,
}

/// One row: its label, and on its right what a button is bound to or the key that does it.
struct RowView {
    item: KeyConfigItem,
    label: Label,
    right: RightText,
}

enum RightText {
    Binding(Box<ChangingText<Option<InputSource>>>),
    Hint(WrittenText),
    Nothing,
}

pub(super) struct KeyConfigView {
    layout: PageLayout,
    columns: [ColumnPlace; KEY_CONFIG_COLUMNS],
    panel: Vec<ItemId>,
    /// Each device's title, in [`DEVICES`]' order: `None` when nothing writes it.
    titles: Vec<Option<PageTitle>>,
    player_names: Vec<WrittenText>,
    /// Every item of both columns.
    rows: Vec<RowView>,
    /// [`CAPTURE_PROMPT`] in each player's column, on the row [`CAPTURE_HELP_SLOT`] says.
    prompts: Vec<WrittenText>,
}

impl KeyConfigView {
    /// Makes every item, hidden.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layers: KeyConfigLayers,
        fonts: &MotifFonts,
        title: KeyConfigTitle,
        place: ScreenPlace,
        layout: PageLayout,
    ) -> anyhow::Result<Self> {
        let columns: [ColumnPlace; KEY_CONFIG_COLUMNS] = std::array::from_fn(|column| {
            layout
                .columns()
                .nth(column)
                .expect("the key config has a column for each player")
        });
        let panel = create_panel(renderer, images, layers.panel, place, &layout)?;
        let mut maker = TextMaker {
            layer: layers.text,
            fonts,
            scale: text_scale(&layout),
            right_aligned_shift: OUTPUT_PIXEL_SHIFT,
        };
        let mut titles = Vec::with_capacity(DEVICES.len());
        for device in DEVICES {
            titles.push(create_title(
                &mut maker,
                renderer,
                images,
                layers.title,
                title,
                &layout,
                place,
                device,
            )?);
        }
        let player_names = make_player_names(&mut maker, renderer, images, place, &layout)?;
        let mut rows = Vec::new();
        for item in (0..KEY_CONFIG_COLUMNS).flat_map(KeyConfigItem::column) {
            rows.push(RowView::create(
                &mut maker,
                renderer,
                images,
                place,
                &layout,
                columns[item.player()],
                item,
            )?);
        }
        let mut prompts = Vec::with_capacity(KEY_CONFIG_COLUMNS);
        for &column in &columns {
            // The words are Ikemen-GO's, which shows them as the value of the row being set. Our
            // own rule: the prompt starts where the column's labels do, so it reads under the
            // column it asks for, inside the box.
            let prompt_place = layout.row_place(CAPTURE_HELP_SLOT, column);
            prompts.push(maker.make(
                renderer,
                images,
                selection(TextAlignment::Left, NORMAL_TEXT),
                CAPTURE_PROMPT,
                place.point(prompt_place.label.x, prompt_place.label.y),
            )?);
        }
        Ok(Self {
            layout,
            columns,
            panel,
            titles,
            player_names,
            rows,
            prompts,
        })
    }

    /// Writes every binding of `controls` that changed since it was last written.
    pub(super) fn show_bindings(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        fonts: &MotifFonts,
        state: &KeyConfigState,
        controls: &[PlayerControls; KEY_CONFIG_COLUMNS],
    ) -> anyhow::Result<()> {
        for row in &mut self.rows {
            let (KeyConfigItem::Button { player, button }, RightText::Binding(text)) = (row.item, &mut row.right)
            else {
                continue;
            };
            let binding = state.device.binding(&controls[player], button);
            if text.changes_to(binding) {
                text.write(renderer, images, layer, fonts, binding_text(binding))?;
            }
        }
        Ok(())
    }

    /// Shows what `look` says, or hides everything, and gives where the bars go.
    pub(super) fn show(
        &mut self,
        renderer: &mut Renderer,
        look: Option<KeyConfigLook>,
    ) -> anyhow::Result<KeyConfigBars> {
        let shown = look.is_some();
        set_items_visible(renderer, &self.panel, shown)?;
        for (device, title) in DEVICES.into_iter().zip(&mut self.titles) {
            if let Some(title) = title {
                title.set_visible(renderer, look.is_some_and(|look| look.device == device))?;
            }
        }
        for name in &self.player_names {
            name.set_visible(renderer, shown)?;
        }
        for row in &mut self.rows {
            let shown = look.is_some_and(|look| look.shows(row.item));
            let lit = look.is_some_and(|look| look.lights(row.item));
            row.show(renderer, shown, lit)?;
        }
        let asked = look.and_then(|look| look.asked);
        for (player, prompt) in self.prompts.iter().enumerate() {
            prompt.set_visible(renderer, asked.is_some_and(|asked| asked.player() == player))?;
        }
        let bar = |item: KeyConfigItem| self.layout.column_bar(item.slot(), self.columns[item.player()]);
        Ok(KeyConfigBars {
            // Our own rule: one bar a row, so a button asked for alone has the red one.
            cursor: look
                .map(|look| look.cursor)
                .filter(|&item| Some(item) != asked)
                .map(bar),
            capture: asked.map(bar),
        })
    }
}

impl RowView {
    /// Makes `item`'s row in `column`, hidden.
    fn create(
        maker: &mut TextMaker,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        place: ScreenPlace,
        layout: &PageLayout,
        column: ColumnPlace,
        item: KeyConfigItem,
    ) -> anyhow::Result<Self> {
        let row_place = layout.row_place(item.slot(), column);
        let label_at = place.point(row_place.label.x, row_place.label.y);
        let right_at = place.point(row_place.value.x, row_place.value.y);
        let label = make_label(maker, renderer, images, item.label(), label_at)?;
        let right = match (item, item.hint()) {
            (KeyConfigItem::Button { .. }, _) => {
                RightText::Binding(Box::new(ChangingText::new(right_at, text_scale(layout))))
            }
            (_, Some(hint)) => RightText::Hint(make_hint(maker, renderer, images, hint, right_at)?),
            (_, None) => RightText::Nothing,
        };
        Ok(Self { item, label, right })
    }

    fn show(&mut self, renderer: &mut Renderer, shown: bool, lit: bool) -> anyhow::Result<()> {
        show_label(renderer, &self.label, shown, lit)?;
        match &mut self.right {
            RightText::Binding(text) => text.show(renderer, shown, lit),
            RightText::Hint(hint) => hint.set_visible(renderer, shown),
            RightText::Nothing => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use engine::RenderQuad;
    use mugen_animations::AnimationFile;
    use mugen_elements::ElementDefinition;
    use mugen_fonts::{Font, FontFile, FontVersion2Definition};
    use mugen_geometry::{CoordinateSpace, Size};
    use mugen_input::PlayerButton;
    use mugen_screens::{MenuMetrics, MenuSpacing, OptionsFontMetrics, OptionsMenu};
    use mugen_sprites::SpriteId;
    use mugen_text::TextFile;

    use super::*;
    use crate::views::element_view::{MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING};
    use crate::views::tests::sprite_file_of;
    use crate::views::text::screen_pixel_shift;
    use crate::views::text_tests::Page;

    /// How wide each capital letter is.
    const LETTER_WIDTH: u16 = 3;
    const SCREEN_WIDTH: i32 = 320;
    /// Where the motif's text title is written from.
    const MOTIF_TITLE_LEFT: f32 = 200.0;
    /// The letters of "KEY CONFIG", its space left out.
    const KEY_CONFIG_LETTERS: usize = 9;

    /// The key config's layout on a screen [`SCREEN_WIDTH`] wide, its texts measured in the
    /// bitmap font `font`.
    fn key_config_layout(font: &Font) -> PageLayout {
        let Font::Bitmap(bitmap) = font else {
            panic!("a bitmap font");
        };
        let mut measure = |text: &str| mugen_fonts::measure_line(bitmap, text).ceil() as i32;
        let spacing = MenuSpacing::default_for(OptionsMenu::KeyConfig);
        let menu = MenuMetrics::new(OptionsFontMetrics::of(font, None), &spacing);
        PageLayout::key_config(menu, SCREEN_WIDTH, &mut measure)
    }

    /// A bitmap font of capital letters.
    fn font() -> Font {
        let letters: Vec<_> = ('A'..='Z')
            .map(|letter| (SpriteId::new(0, letter as i32), LETTER_WIDTH))
            .collect();
        let sprites = sprite_file_of(&letters, |_| 0);
        let definition =
            FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 3,3\nSpacing = 1,0\nFile = font.sff\n")
                .unwrap();
        Font::Bitmap(FontFile::from_version2(&definition, &sprites).unwrap())
    }

    /// The left and right of each quad the keyboard's title draws when the motif's options title
    /// is `title`, written as `keys` write it.
    /// What titles the key config, given the motif's options title.
    type TitleOf = for<'a> fn(&'a ElementDefinition) -> OptionsTitle<'a>;

    fn keyboard_title_drawn(keys: &str, title: TitleOf) -> Vec<(f32, f32)> {
        let font = font();
        let layout = key_config_layout(&font);
        let mut page = Page::new(font);
        let mut own_fonts: MotifFonts = Default::default();
        own_fonts[0] = page.fonts[1].clone();
        let mut text_layer = DrawLayer::from_layer(page.renderer.create_layer(LayerConfig { priority: 1 }).unwrap());
        let text = TextFile::parse(&format!("[Option Info]\n{keys}"));
        let element = ElementDefinition::from_section(text.section("Option Info").unwrap(), "title");
        let sprites = sprite_file_of(&[(SpriteId::new(5, 0), 20)], |_| 0);
        let animations = AnimationFile::default();
        let space = CoordinateSpace::fit_width(Size::new(320, 240), 320);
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
        let mut maker = TextMaker {
            layer: &mut text_layer,
            fonts: &own_fonts,
            scale: Vec2::ONE,
            right_aligned_shift: OUTPUT_PIXEL_SHIFT,
        };
        let made = create_title(
            &mut maker,
            &mut page.renderer,
            &mut page.images,
            &mut page.layer,
            KeyConfigTitle {
                title: title(&element),
                source,
            },
            &layout,
            ScreenPlace { offset: Vec2::ZERO },
            KeyConfigDevice::Keyboard,
        )
        .unwrap();
        if let Some(mut made) = made {
            made.set_visible(&mut page.renderer, true).unwrap();
        }
        page.quads()
            .iter()
            .map(|quad| (quad.positions[0].x, quad.positions[1].x))
            .collect()
    }

    /// Where the middle of what `drawn` covers is, across.
    fn middle(drawn: &[(f32, f32)]) -> f32 {
        let left = drawn.iter().map(|&(left, _)| left).fold(f32::MAX, f32::min);
        let right = drawn.iter().map(|&(_, right)| right).fold(f32::MIN, f32::max);
        (left + right) / 2.0
    }

    /// Follows Ikemen-GO: the motif's text title writes the device's title, with its font and
    /// placement.
    #[test]
    fn a_motif_text_title_writes_the_devices_title_where_it_says() {
        let drawn = keyboard_title_drawn("title.font = 1,0,1\ntitle.offset = 200,30\n", |element| {
            OptionsTitle::Motif(element)
        });
        assert_eq!(drawn.len(), KEY_CONFIG_LETTERS);
        assert_eq!(drawn[0].0, MOTIF_TITLE_LEFT, "written from the title's offset");
    }

    /// The screen's own title, without a motif title, or in place of one that is a picture, which
    /// can't write the device's name.
    #[test]
    fn otherwise_the_screens_own_title_is_centred_above_the_box() {
        let middle_of_screen = (SCREEN_WIDTH / 2) as f32;
        let built_in: TitleOf = |_| OptionsTitle::BuiltIn;
        let motif: TitleOf = |element| OptionsTitle::Motif(element);
        for (keys, title) in [("", built_in), ("title.spr = 5,0\n", motif)] {
            let drawn = keyboard_title_drawn(keys, title);
            assert_eq!(drawn.len(), KEY_CONFIG_LETTERS, "{keys}");
            assert!(
                (middle(&drawn) - middle_of_screen).abs() <= f32::from(LETTER_WIDTH),
                "{keys}: {drawn:?}"
            );
        }
    }

    /// A bitmap font of every printable letter, each [`LETTER_WIDTH`] square.
    fn every_letter_font() -> Font {
        let letters: Vec<_> = ('!'..='~')
            .map(|letter| (SpriteId::new(0, letter as i32), LETTER_WIDTH))
            .collect();
        let sprites = sprite_file_of(&letters, |_| 0);
        let definition =
            FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 3,3\nSpacing = 1,0\nFile = font.sff\n")
                .unwrap();
        Font::Bitmap(FontFile::from_version2(&definition, &sprites).unwrap())
    }

    /// The key config made on a page of its own, written with [`every_letter_font`].
    struct Made {
        page: Page,
        view: KeyConfigView,
    }

    impl Made {
        fn new() -> Self {
            let font = every_letter_font();
            let layout = key_config_layout(&font);
            let mut page = Page::new(font);
            let mut own_fonts: MotifFonts = Default::default();
            own_fonts[0] = page.fonts[1].clone();
            let mut panel_layer =
                DrawLayer::from_layer(page.renderer.create_layer(LayerConfig { priority: 1 }).unwrap());
            let mut text_layer =
                DrawLayer::from_layer(page.renderer.create_layer(LayerConfig { priority: 2 }).unwrap());
            let sprites = sprite_file_of(&[(SpriteId::new(5, 0), 20)], |_| 0);
            let animations = AnimationFile::default();
            let space = CoordinateSpace::fit_width(Size::new(320, 240), 320);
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
            let view = KeyConfigView::create(
                &mut page.renderer,
                &mut page.images,
                KeyConfigLayers {
                    panel: &mut panel_layer,
                    text: &mut text_layer,
                    title: &mut page.layer,
                },
                &own_fonts,
                KeyConfigTitle {
                    title: OptionsTitle::BuiltIn,
                    source,
                },
                ScreenPlace { offset: Vec2::ZERO },
                layout,
            )
            .unwrap();
            Self { page, view }
        }

        /// What the key config draws on the keyboard's screen as `look` says.
        fn quads(&mut self, cursor: KeyConfigItem, asked: Option<KeyConfigItem>) -> Vec<RenderQuad> {
            let look = KeyConfigLook {
                device: KeyConfigDevice::Keyboard,
                cursor,
                asked,
            };
            self.view.show(&mut self.page.renderer, Some(look)).unwrap();
            self.page.quads()
        }

        /// Of `quads`, those of the prompt in `player`'s column.
        fn prompt<'a>(&self, quads: &'a [RenderQuad], player: usize) -> Vec<&'a RenderQuad> {
            let items = self.view.prompts[player].items();
            quads.iter().filter(|quad| items.contains(&quad.item)).collect()
        }
    }

    /// The first button of `player`'s column.
    fn up_of(player: usize) -> KeyConfigItem {
        KeyConfigItem::Button {
            player,
            button: PlayerButton::Up,
        }
    }

    /// Follows Ikemen-GO's "Press a key": written once, it shows only while a capture asks, and
    /// only in the column asked for, on the capture's row, inside the box.
    #[test]
    fn what_a_capture_asks_shows_in_its_column_on_the_capture_row_while_it_asks() {
        let mut made = Made::new();
        let letters = CAPTURE_PROMPT.chars().filter(|letter| !letter.is_whitespace()).count();
        let layout = made.view.layout;
        let baseline = layout.row_baseline(CAPTURE_HELP_SLOT) as f32;
        for player in 0..KEY_CONFIG_COLUMNS {
            let quads = made.quads(KeyConfigItem::ConfigAll { player }, Some(up_of(player)));
            let prompt = made.prompt(&quads, player);
            assert_eq!(prompt.len(), letters, "player {player}'s column asks");
            assert!(made.prompt(&quads, 1 - player).is_empty(), "the other column doesn't");
            let column = made.view.columns[player];
            for quad in prompt {
                let lowest = quad.positions.iter().copied().fold(Vec2::MAX, Vec2::min);
                let highest = quad.positions.iter().copied().fold(Vec2::MIN, Vec2::max);
                let (left, right, top, bottom) = (lowest.x, highest.x, lowest.y, highest.y);
                assert!(left >= column.label_left as f32 && right <= column.value_right as f32);
                assert!(left >= layout.box_left as f32 && right <= (layout.box_left + layout.box_width) as f32);
                assert!(
                    top < baseline && bottom >= baseline,
                    "on the capture row: {top} to {bottom}"
                );
                assert!(top >= layout.box_top as f32 && bottom <= (layout.box_top + layout.box_height) as f32);
            }
        }
        let quads = made.quads(KeyConfigItem::ConfigAll { player: 0 }, None);
        for player in 0..KEY_CONFIG_COLUMNS {
            assert!(made.prompt(&quads, player).is_empty(), "nothing asks without a capture");
        }
    }

    /// Our own rule: while Config all asks, its row keeps the cursor's bar and the button asked for
    /// has its own; a button asked for alone has only the latter.
    #[test]
    fn each_row_has_one_bar_at_most() {
        let mut made = Made::new();
        let mut bars = |cursor, asked| {
            let look = KeyConfigLook {
                device: KeyConfigDevice::Keyboard,
                cursor,
                asked,
            };
            let bars = made.view.show(&mut made.page.renderer, Some(look)).unwrap();
            (bars.cursor, bars.capture)
        };
        let config_all = KeyConfigItem::ConfigAll { player: 1 };
        let (cursor, none) = bars(config_all, None);
        assert!(cursor.is_some() && none.is_none());
        let (still, asked) = bars(config_all, Some(up_of(1)));
        assert_eq!(still, cursor);
        assert!(asked.is_some() && asked != cursor);
        assert_eq!(bars(up_of(1), None), (asked, None));
        assert_eq!(bars(up_of(1), Some(up_of(1))), (None, asked));
    }
}
