//! The title menu and its box cursor on the engine's real renderer, without a GPU: the order
//! they are drawn in, read back from what the engine would draw.

use std::sync::Arc;

use engine::prelude::*;
use engine::{RenderPrimitive, RenderQuad, Renderer};
use mugen_fonts::{Font, FontFile, FontVersion2Definition};
use mugen_geometry::{CoordinateSpace, Size};
use mugen_screens::{BoxCursorLook, MainMenuOption, MenuLook, TitleScreenDefinition};
use mugen_sprites::{Color, SpriteId};
use mugen_text::TextFile;

use crate::images::{ScreenImages, SharedFonts};
use crate::views::box_cursor_view::BoxCursorView;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::menu_view::{MenuSource, MenuView};
use crate::views::tests::sprite_file_of;
use crate::views::text::MotifFonts;
use crate::views::view_layers::ViewLayers;

const SCREEN: Size = Size::new(320, 240);
/// Rows 20 pixels apart, from 50 down.
const FIRST_ROW: f32 = 50.0;
const ROW_SPACING: f32 = 20.0;
/// How big each letter is drawn, far smaller than the cursor.
const LETTER_SIZE: u16 = 3;

/// The items the fixture shows, each named `A`.
const SHOWN: [MainMenuOption; 3] = [
    MainMenuOption::Arcade,
    MainMenuOption::Versus,
    MainMenuOption::TeamArcade,
];

/// Three items, with the box cursor `box_cursor` writes. Every other item is written empty, which
/// hides it: an item whose key is missing shows under its default name.
fn title(box_cursor: &str) -> TitleScreenDefinition {
    let item_names: String = MainMenuOption::ALL
        .iter()
        .map(|item| {
            let name = if SHOWN.contains(item) { "A" } else { "" };
            format!("menu.itemname.{} = {name}\n", item.key())
        })
        .collect();
    let text = format!(
        "[Title Info]\nmenu.pos = 100,{FIRST_ROW}\nmenu.item.font = 1,0,0\nmenu.item.active.font = 1,0,0\n\
         menu.item.spacing = 0,{ROW_SPACING}\n{item_names}{box_cursor}"
    );
    TitleScreenDefinition::from_text(&TextFile::parse(&text), "en")
}

fn fonts() -> MotifFonts {
    let sprites = sprite_file_of(&[(SpriteId::new(0, 'A' as i32), LETTER_SIZE)], |_| 0);
    let definition =
        FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 3,3\nSpacing = 1,0\nFile = font.sff\n").unwrap();
    let mut fonts: MotifFonts = Default::default();
    fonts[1] = Some(Arc::new(Font::Bitmap(
        FontFile::from_version2(&definition, &sprites).unwrap(),
    )));
    fonts
}

/// What the engine draws, in order: `Letter(row)` for a letter of the item on `row`, `Cursor`
/// for the box cursor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Drawn {
    Letter(usize),
    Cursor,
}

/// The title's menu and its box cursor, made as the title view makes them, on a renderer of
/// their own.
struct Made {
    renderer: Renderer,
    /// Kept while the menu shows, as the title view keeps its images.
    _images: ScreenImages,
    menu: MenuView,
    box_cursor: Option<BoxCursorView>,
}

impl Made {
    fn new(title: &TitleScreenDefinition) -> Self {
        let mut renderer: Renderer = engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(engine::RendererConfig::default())
            .unwrap();
        renderer
            .set_logical_viewport(ViewportConfig {
                size: uvec2(SCREEN.width, SCREEN.height),
                projection: Projection::Letterbox,
            })
            .unwrap();
        let mut images = ScreenImages::new(&mut renderer, &SharedFonts::default()).unwrap();
        let mut view_layers = ViewLayers::new();
        view_layers.set_visible(&mut renderer, true).unwrap();
        let mut priorities = LayerPriorities::default();
        let space = CoordinateSpace::fit_width(SCREEN, SCREEN.width);
        let fonts = fonts();
        let source = MenuSource {
            title,
            space: &space,
            fonts: &fonts,
        };
        let menu = MenuView::create(&mut renderer, &mut images, &mut view_layers, &mut priorities, source)
            .unwrap()
            .unwrap();
        let box_cursor =
            BoxCursorView::create(&mut renderer, &mut images, &mut view_layers, &mut priorities, source).unwrap();
        Self {
            renderer,
            _images: images,
            menu,
            box_cursor,
        }
    }

    /// Shows item `selected` selected with the cursor on it, or, `hidden`, neither the items nor
    /// the cursor, as the title state's looks say while the information box shows.
    fn show(&mut self, title: &TitleScreenDefinition, selected: usize, hidden: bool) {
        let look = MenuLook {
            selected,
            scroll: 0,
            hidden,
        };
        self.menu.update(&mut self.renderer, look).unwrap();
        if let Some(box_cursor) = &mut self.box_cursor {
            let look = BoxCursorLook {
                anchor: title.menu.item_position(selected),
                color: Color::new(20, 40, 40),
            };
            box_cursor
                .update(&mut self.renderer, (!hidden).then_some(look))
                .unwrap();
        }
    }

    fn quads(&mut self) -> Vec<RenderQuad> {
        let mut primitives = Vec::new();
        self.renderer.render_primitives_into(&mut primitives);
        primitives
            .into_iter()
            .filter_map(|primitive| match primitive {
                RenderPrimitive::Quad(quad) => Some(quad),
                RenderPrimitive::Mesh(_) => None,
            })
            .collect()
    }
}

/// What the engine draws of the title's menu, made as the title view makes it, with item
/// `selected` selected and the cursor on it.
fn drawn_quads(title: &TitleScreenDefinition, selected: usize) -> Vec<RenderQuad> {
    let mut made = Made::new(title);
    // Shown once on another item first, so the selection changes as it does while playing.
    for selected in [2 - selected, selected] {
        made.show(title, selected, false);
    }
    made.quads()
}

/// Whether `quad` is the box cursor's, wider than any letter.
fn is_cursor(quad: &RenderQuad) -> bool {
    quad.positions[1].x - quad.positions[0].x > f32::from(LETTER_SIZE)
}

/// The title's menu, made as the title view makes it, with item `selected` selected and the
/// cursor on it.
fn drawn(title: &TitleScreenDefinition, selected: usize) -> Vec<Drawn> {
    drawn_quads(title, selected)
        .iter()
        .map(|quad| {
            if is_cursor(quad) {
                return Drawn::Cursor;
            }
            let row = ((quad.positions[0].y + f32::from(LETTER_SIZE) - FIRST_ROW) / ROW_SPACING).round();
            Drawn::Letter(row as usize)
        })
        .collect()
}

#[test]
fn the_selected_item_is_drawn_over_the_others_and_the_box_cursor_over_every_item() {
    // Reaching 30 pixels up, over the item above.
    let title = title("menu.boxcursor.coords = -20,-30,20,2\n");
    use Drawn::*;
    for (selected, others) in [(0, [1, 2]), (1, [0, 2]), (2, [0, 1])] {
        assert_eq!(
            drawn(&title, selected),
            [Letter(others[0]), Letter(others[1]), Letter(selected), Cursor],
            "item {selected} selected"
        );
    }
}

#[test]
fn without_a_box_cursor_the_menu_is_its_items_alone() {
    let title = title("menu.boxcursor.visible = 0\n");
    use Drawn::*;
    assert_eq!(drawn(&title, 1), [Letter(0), Letter(2), Letter(1)]);
}

/// Follows Ikemen-GO: the menu's window clips its items, but the box cursor keeps to its own box
/// alone, so a cursor reaching out of the window is drawn whole.
#[test]
fn the_box_cursor_reaches_out_of_the_menus_window_where_the_items_are_clipped() {
    let title =
        title("menu.boxcursor.coords = -20,-30,20,2\nmenu.window.margins.y = 5,5\nmenu.window.visibleitems = 3\n");
    let quads = drawn_quads(&title, 0);
    let (cursors, letters): (Vec<_>, Vec<_>) = quads.iter().partition(|quad| is_cursor(quad));
    assert_eq!(cursors.len(), 1);
    assert_eq!(cursors[0].state.clip, None, "the cursor isn't clipped");
    assert_eq!(
        cursors[0].positions[0].y,
        FIRST_ROW - 30.0,
        "above the window's top at 45"
    );
    assert_eq!(letters.len(), SHOWN.len());
    for letter in letters {
        let clip = letter.state.clip.expect("the items keep to the window");
        assert_eq!((clip.y, clip.height), (45, 50), "from 50 - 5 to 50 + 2 * 20 + 5");
    }
}

/// Each quad's item and corners: what a quad shows and where.
fn placed(quads: &[RenderQuad]) -> Vec<(ItemId, [Vec2; 4])> {
    quads.iter().map(|quad| (quad.item, quad.positions)).collect()
}

/// Follows Ikemen-GO, whose information box draws no menu: every item and the cursor hide while
/// it shows, and show again as they were, the same items in the same places, nothing written
/// again.
#[test]
fn the_items_and_the_cursor_hide_while_the_information_box_shows_and_come_back_as_they_were() {
    let title = title("menu.boxcursor.coords = -20,-30,20,2\n");
    let mut made = Made::new(&title);
    made.show(&title, 1, false);
    let before = placed(&made.quads());
    assert_eq!(before.len(), SHOWN.len() + 1, "every item and the cursor");
    made.show(&title, 1, true);
    assert!(made.quads().is_empty(), "nothing of the menu while the box shows");
    made.show(&title, 1, false);
    assert_eq!(placed(&made.quads()), before);
}
