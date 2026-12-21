//! [`MenuView`]: the title menu's items.
//!
//! Every item is laid out once, in both its fonts: a change of selection shows and hides
//! items' text, scrolling moves its layer, and the information box being out hides every item
//! where it is. None lays any text out again.
//!
//! Every item is drawn on the menu's one layer, the others in their normal font, then the selected
//! one over them in its active font, as a large letter may reach its neighbours. The box cursor, on
//! a layer of its own made after it, draws over all of them. Follows Ikemen-GO.

use engine::prelude::*;
use engine::Renderer;
use mugen_geometry::{CoordinateSpace, Rectangle};
use mugen_screens::{MenuItem, MenuLook, MenuWindow, TitleScreenDefinition};

use crate::images::{layer_clip, ScreenImages};
use crate::views::draw_layer::DrawLayer;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::text::{screen_pixel_shift, MotifFonts, TextMaker, WrittenText};
use crate::views::view_layers::ViewLayers;

/// What the menu is made from: the title's definition, where the motif is drawn and its fonts.
#[derive(Clone, Copy)]
pub(crate) struct MenuSource<'a> {
    pub(crate) title: &'a TitleScreenDefinition,
    pub(crate) space: &'a CoordinateSpace,
    pub(crate) fonts: &'a MotifFonts,
}

/// Where the menu may be drawn, in output pixels.
pub(crate) fn menu_clip(window: MenuWindow, space: &CoordinateSpace) -> Rectangle {
    let (top, bottom) = window_rows_in_output(window, space.scale);
    Rectangle::new(0.0, top, space.size().x, bottom).translated(space.offset)
}

/// The top and bottom of the menu's `window`, from motif pixels to whole output pixels at
/// `scale` output pixels to a motif pixel.
///
/// Follows Ikemen-GO, which keeps a window as its top and its height: the top is cut down to a
/// whole pixel, and the height, rounded to the nearest whole pixel, is measured from there, so
/// the bottom moves with the top and isn't rounded on its own.
fn window_rows_in_output(window: MenuWindow, scale: f32) -> (f32, f32) {
    let top = (window.top * scale).trunc();
    let height = ((window.bottom - window.top) * scale).round();
    (top, top + height)
}

/// The text of one item, in the font for when it isn't selected and the font for when it is.
struct MenuItemView {
    normal: WrittenText,
    active: WrittenText,
}

/// Which of its fonts an item shows in: the active one when it is selected, the normal one
/// otherwise, and neither while the menu is hidden.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ItemShown {
    Normal,
    Active,
    Hidden,
}

impl ItemShown {
    fn of(index: usize, look: MenuLook) -> Self {
        if look.hidden {
            Self::Hidden
        } else if index == look.selected {
            Self::Active
        } else {
            Self::Normal
        }
    }
}

pub(crate) struct MenuView {
    /// The layer every item is drawn on.
    layer: LayerId,
    items: Vec<MenuItemView>,
    scale: f32,
    applied: Option<MenuLook>,
}

/// A layer clipped to the menu's window, `None` when the window is empty.
fn menu_layer(
    renderer: &mut Renderer,
    view_layers: &mut ViewLayers,
    priorities: &mut LayerPriorities,
    source: MenuSource,
) -> anyhow::Result<Option<(LayerId, DrawLayer)>> {
    let Some(clip) = layer_clip(menu_clip(source.title.menu.window(), source.space))? else {
        return Ok(None);
    };
    let layer = view_layers.create_layer(renderer, priorities)?;
    renderer.set_layer_clip(layer, clip)?;
    Ok(Some((layer, DrawLayer::from_layer(layer))))
}

impl MenuView {
    /// `None` when the menu's window is empty, so it can never show.
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        source: MenuSource,
    ) -> anyhow::Result<Option<Self>> {
        let Some((layer, mut draw_layer)) = menu_layer(renderer, view_layers, priorities, source)? else {
            return Ok(None);
        };
        let mut writer = TextMaker {
            layer: &mut draw_layer,
            fonts: source.fonts,
            scale: Vec2::splat(source.space.scale),
            right_aligned_shift: screen_pixel_shift(source.space),
        };
        let menu = &source.title.menu;
        // Every normal text is made before any active one, so whichever item is selected lies over
        // the others.
        let mut write_all = |font| -> anyhow::Result<Vec<WrittenText>> {
            let write = |(index, item): (usize, &MenuItem)| {
                let position = source.space.to_output(menu.item_position(index));
                writer.make(renderer, images, font, &item.name, position)
            };
            menu.items.iter().enumerate().map(write).collect()
        };
        let normal = write_all(menu.item_font)?;
        let active = write_all(menu.active_item_font)?;
        let items = normal
            .into_iter()
            .zip(active)
            .map(|(normal, active)| MenuItemView { normal, active })
            .collect();
        Ok(Some(Self {
            layer,
            items,
            scale: source.space.scale,
            applied: None,
        }))
    }

    /// Shows item `index` as `shown` says.
    fn show_item(&self, renderer: &mut Renderer, index: usize, shown: ItemShown) -> anyhow::Result<()> {
        let Some(item) = self.items.get(index) else {
            return Ok(());
        };
        item.active.set_visible(renderer, shown == ItemShown::Active)?;
        item.normal.set_visible(renderer, shown == ItemShown::Normal)?;
        Ok(())
    }

    pub(crate) fn update(&mut self, renderer: &mut Renderer, look: MenuLook) -> anyhow::Result<()> {
        if self.applied == Some(look) {
            return Ok(());
        }
        let before = self.applied.replace(look);
        match before {
            Some(before) if before.hidden == look.hidden && before.selected == look.selected => {}
            // Only the items from one selection to the other change how they show.
            Some(before) if before.hidden == look.hidden => {
                for index in before.selected.min(look.selected)..=before.selected.max(look.selected) {
                    self.show_item(renderer, index, ItemShown::of(index, look))?;
                }
            }
            // Every item hides, or shows again, alike: only its visibility changes, where it is.
            _ => {
                for index in 0..self.items.len() {
                    self.show_item(renderer, index, ItemShown::of(index, look))?;
                }
            }
        }
        if before.map(|before| before.scroll) != Some(look.scroll) {
            let offset = Vec2::new(0.0, -look.scroll as f32 * self.scale);
            renderer.set_layer_transform(self.layer, Transform2D::translation(offset))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_keeps_its_top_cut_down_and_its_height_rounded() {
        let window = |top: f32, bottom: f32, scale: f32| window_rows_in_output(MenuWindow { top, bottom }, scale);
        assert_eq!(window(0.0, 240.0, 1.0), (0.0, 240.0));
        assert_eq!(window(45.0, 135.0, 2.0), (90.0, 270.0));
        assert_eq!(
            window(10.5, 40.25, 1.5),
            (15.0, 60.0),
            "15.75 cut to 15, 44.625 tall rounded to 45"
        );
        assert_eq!(
            window(1.6, 3.0, 1.0),
            (1.0, 2.0),
            "1.4 tall rounds to 1 from the top cut to 1, though the bottom is at 3"
        );
        assert_eq!(window(20.0, 20.0, 3.0), (60.0, 60.0), "an empty window stays empty");
    }

    #[test]
    fn only_the_selected_item_shows_in_its_active_font() {
        let look = MenuLook {
            selected: 1,
            scroll: 0,
            hidden: false,
        };
        assert!(ItemShown::of(1, look) == ItemShown::Active);
        for index in [0, 2] {
            assert!(ItemShown::of(index, look) == ItemShown::Normal, "item {index}");
        }
    }

    #[test]
    fn a_hidden_menu_shows_no_item_whichever_is_selected() {
        let look = MenuLook {
            selected: 1,
            scroll: 0,
            hidden: true,
        };
        for index in 0..3 {
            assert!(ItemShown::of(index, look) == ItemShown::Hidden, "item {index}");
        }
    }
}
