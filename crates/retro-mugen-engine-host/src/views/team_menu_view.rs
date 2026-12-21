//! [`TeamMenuView`]: one layout side's team menu on the select screen.

use engine::Renderer;
use mugen_elements::ElementDefinition;
use mugen_geometry::Vec2;
use mugen_screens::{
    team_menu_item_name, team_menu_value_places, TeamItemFont, TeamMenuDefinition, TeamMenuLook, TeamMenuTitle,
    TEAM_MENU_ITEMS,
};
use retro_mugen_game::MotifResources;

use crate::images::ScreenImages;
use crate::views::draw_layer::DrawLayer;
use crate::views::element_layers::ElementLayers;
use crate::views::element_view::{ElementSource, ElementView};
use crate::views::text::TextLine;

/// One item: its name in each of the fonts it shows in, the cursor drawn while it is
/// highlighted, and its value's icons, filled and empty, by place.
struct TeamItemView {
    plain_name: TextLine,
    active_name: TextLine,
    active_second_name: TextLine,
    cursor: ElementView,
    filled_icons: Vec<ElementView>,
    empty_icons: Vec<ElementView>,
}

/// A team menu: made whole when the screen is, then shown and hidden piece by piece.
pub(crate) struct TeamMenuView {
    background: ElementView,
    own_title: ElementView,
    enemy_title: ElementView,
    items: Vec<TeamItemView>,
    applied: Option<Option<TeamMenuLook>>,
}

impl TeamMenuView {
    /// Makes the menu `definition` describes, hidden, on `layer`: from the bottom up, its
    /// background, its titles, every item's cursor, then each item's names and value icons, so
    /// the cursor draws under the names it highlights. Follows Ikemen-GO.
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        mut layer: DrawLayer,
        element_layers: &mut ElementLayers,
        resources: &MotifResources,
        source: ElementSource,
        definition: &TeamMenuDefinition,
    ) -> anyhow::Result<Self> {
        let at = definition.position;
        // Each element on the layer its `layerno` puts it on.
        let mut make = |renderer: &mut Renderer,
                        images: &mut ScreenImages,
                        layer: &mut DrawLayer,
                        element: &ElementDefinition,
                        anchor: Vec2| {
            let layer = element_layers.layer_for(element, layer);
            ElementView::create_on_layer(renderer, images, layer, source, element, anchor)
        };
        let background = make(renderer, images, &mut layer, &definition.background, at)?;
        let own_title = make(renderer, images, &mut layer, &definition.self_title, at)?;
        let enemy_title = make(renderer, images, &mut layer, &definition.enemy_title, at)?;
        let mut cursors = Vec::with_capacity(TEAM_MENU_ITEMS.len());
        for index in 0..TEAM_MENU_ITEMS.len() {
            let anchor = definition.item_position(index);
            cursors.push(make(renderer, images, &mut layer, &definition.item_cursor, anchor)?);
        }
        let space = source.space;
        let scale = Vec2::splat(space.scale);
        let mut items = Vec::with_capacity(TEAM_MENU_ITEMS.len());
        for ((index, mode), cursor) in TEAM_MENU_ITEMS.into_iter().enumerate().zip(cursors) {
            let anchor = definition.item_position(index);
            let mut name = |renderer: &mut Renderer, font| -> anyhow::Result<TextLine> {
                let mut line = TextLine::new(font, space.to_output(anchor), scale, source.right_aligned_shift);
                line.set_visible(renderer, false)?;
                line.set_text(
                    renderer,
                    images,
                    &mut layer,
                    &resources.fonts,
                    team_menu_item_name(mode),
                )?;
                Ok(line)
            };
            let plain_name = name(renderer, definition.item_font)?;
            let active_name = name(renderer, definition.item_active_font)?;
            let active_second_name = name(renderer, definition.item_active_second_font)?;
            let places = team_menu_value_places(mode);
            let mut filled_icons = Vec::with_capacity(places);
            let mut empty_icons = Vec::with_capacity(places);
            for place in 0..places {
                let icon_at = anchor + definition.value_icon_offset(place);
                filled_icons.push(make(renderer, images, &mut layer, &definition.value_icon, icon_at)?);
                empty_icons.push(make(
                    renderer,
                    images,
                    &mut layer,
                    &definition.value_empty_icon,
                    icon_at,
                )?);
            }
            items.push(TeamItemView {
                plain_name,
                active_name,
                active_second_name,
                cursor,
                filled_icons,
                empty_icons,
            });
        }
        Ok(Self {
            background,
            own_title,
            enemy_title,
            items,
            applied: None,
        })
    }

    /// Shows `look`, or hides the menu without one, changing what differs from the last frame.
    pub(crate) fn update(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        resources: &MotifResources,
        look: Option<TeamMenuLook>,
    ) -> anyhow::Result<()> {
        if self.applied == Some(look) {
            return Ok(());
        }
        self.applied = Some(look);
        let shown = look.is_some();
        self.background.set_visible(renderer, shown)?;
        let title = look.map(|look| look.title);
        self.own_title
            .set_visible(renderer, title == Some(TeamMenuTitle::OwnTeam))?;
        self.enemy_title
            .set_visible(renderer, title == Some(TeamMenuTitle::EnemyTeam))?;
        let sprites = &resources.motif_sprites;
        if let Some(frames) = look.map(|look| look.frames) {
            self.background
                .show_frame(renderer, images, sprites, frames.background)?;
            self.own_title
                .show_frame(renderer, images, sprites, frames.self_title)?;
            self.enemy_title
                .show_frame(renderer, images, sprites, frames.enemy_title)?;
        }
        for (mode, item) in TEAM_MENU_ITEMS.into_iter().zip(&mut self.items) {
            let highlighted = look.filter(|look| look.menu.mode == mode);
            let font = highlighted.map(|look| look.font);
            item.plain_name.set_visible(renderer, shown && highlighted.is_none())?;
            item.active_name
                .set_visible(renderer, font == Some(TeamItemFont::Active))?;
            item.active_second_name
                .set_visible(renderer, font == Some(TeamItemFont::ActiveSecond))?;
            item.cursor.set_visible(renderer, highlighted.is_some())?;
            if let Some(highlighted) = highlighted {
                item.cursor
                    .show_frame(renderer, images, sprites, highlighted.frames.item_cursor)?;
            }
            let value = look.map_or(0, |look| look.menu.value_of(mode));
            for (place, (filled, empty)) in item.filled_icons.iter_mut().zip(&mut item.empty_icons).enumerate() {
                filled.set_visible(renderer, shown && place < value)?;
                empty.set_visible(renderer, shown && place >= value)?;
                if let Some(frames) = look.map(|look| look.frames) {
                    filled.show_frame(renderer, images, sprites, frames.value_icon)?;
                    empty.show_frame(renderer, images, sprites, frames.value_empty_icon)?;
                }
            }
        }
        Ok(())
    }
}
