//! [`ElementLayers`]: where a motif screen draws an element, by its `layerno`.

use engine::Renderer;
use mugen_elements::ElementDefinition;

use crate::views::draw_layer::DrawLayer;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::view_layers::ViewLayers;

/// The `layerno` drawn with a motif screen's back background, and the one drawn over its front
/// background. Follows Ikemen-GO.
const BACK_LAYER: i32 = 0;
const FRONT_LAYER: i32 = 1;

/// How many layers of its own a motif screen may make between its backgrounds: more than any
/// makes. Our own number; priorities are only an order, so the room costs nothing.
pub(crate) const SCREEN_LAYER_ROOM: i32 = 256;

/// How many depths a part of a screen set aside in a band may use ([`ElementSlot`]): more than
/// any part makes, a select grid of every cell included. Our own number; depths are only an
/// order, so the room costs nothing.
const SLOT_DEPTH_ROOM: i32 = 1 << 24;
/// How many depths an element on a layer of its own beside a band may use: more than any element
/// makes, so what the band is given next draws over all of it. Our own number.
const OWN_LAYER_DEPTH_ROOM: i32 = 1 << 16;

/// Which band an element is drawn in, by its `layerno`; `None` for layer 0, the screen's own
/// layers.
#[derive(Clone, Copy)]
enum Band {
    Under,
    OverFront,
    OverEverything,
}

fn band_of(element: &ElementDefinition) -> Option<Band> {
    match element.layer {
        layer if layer < BACK_LAYER => Some(Band::Under),
        BACK_LAYER => None,
        FRONT_LAYER => Some(Band::OverFront),
        _ => Some(Band::OverEverything),
    }
}

/// One of the layers a motif screen draws elements on beside its own, and its priority, which a
/// moving element's own layer in it shares.
pub(crate) struct ElementBand {
    layer: DrawLayer,
    priority: i32,
}

impl ElementBand {
    fn create(
        renderer: &mut Renderer,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
    ) -> anyhow::Result<Self> {
        let layer = DrawLayer::create(renderer, view_layers, priorities)?;
        Ok(Self {
            layer,
            priority: priorities.last(),
        })
    }
}

/// Where a motif screen draws the elements whose `layerno` isn't 0: under everything for one
/// below 0, over its front background for 1, and over everything else for 2 or more, each band
/// keeping the order its elements are made in. Layer 0's go on the screen's own layers, over its
/// back background and under its front one. Follows Ikemen-GO, which draws a screen in passes:
/// the layers below 0, then layer 0's elements over the back background, layer 1's over the front
/// background, then layer 2's, a higher layer drawn as 2.
///
/// A screen makes the band under everything before its back background, sets aside
/// [`SCREEN_LAYER_ROOM`] priorities for its own layers, makes its front background, then the two
/// bands over it.
pub(crate) struct ElementLayers {
    under: ElementBand,
    over_front: ElementBand,
    over_everything: ElementBand,
}

impl ElementLayers {
    /// The band under everything, made before the screen's back background.
    pub(crate) fn create_under(
        renderer: &mut Renderer,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
    ) -> anyhow::Result<ElementBand> {
        ElementBand::create(renderer, view_layers, priorities)
    }

    /// The bands, with `under`, the two over the screen's front background made now, right after
    /// it.
    pub(crate) fn create(
        renderer: &mut Renderer,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        under: ElementBand,
    ) -> anyhow::Result<Self> {
        let over_front = ElementBand::create(renderer, view_layers, priorities)?;
        let over_everything = ElementBand::create(renderer, view_layers, priorities)?;
        Ok(Self {
            under,
            over_front,
            over_everything,
        })
    }

    /// The band `element` is drawn in; `None` for layer 0, the screen's own layers.
    fn band_for(&mut self, element: &ElementDefinition) -> Option<&mut ElementBand> {
        band_of(element).map(|band| match band {
            Band::Under => &mut self.under,
            Band::OverFront => &mut self.over_front,
            Band::OverEverything => &mut self.over_everything,
        })
    }

    /// Depths set aside in each band, over what the band holds so far, for a part of the screen
    /// whose elements are made later or made again.
    pub(crate) fn set_aside(&mut self) -> ElementSlot {
        let slot = |band: &mut ElementBand| {
            let first = band.layer.set_aside(SLOT_DEPTH_ROOM);
            (DrawLayer::at_depth(band.layer.id, first), first)
        };
        ElementSlot {
            under: slot(&mut self.under),
            over_front: slot(&mut self.over_front),
            over_everything: slot(&mut self.over_everything),
        }
    }

    /// The layer `element` is drawn on: `own`, the screen's layer for it, when its `layerno` is 0,
    /// and otherwise its band's.
    pub(crate) fn layer_for<'a>(
        &'a mut self,
        element: &ElementDefinition,
        own: &'a mut DrawLayer,
    ) -> &'a mut DrawLayer {
        match self.band_for(element) {
            Some(band) => &mut band.layer,
            None => own,
        }
    }

    /// A layer of its own for `element`, one that moves without what is around it: made from
    /// `priorities`, the screen's own, for `layerno` 0, and otherwise beside its band, over what
    /// the band holds so far.
    pub(crate) fn own_layer_for(
        &mut self,
        renderer: &mut Renderer,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        element: &ElementDefinition,
    ) -> anyhow::Result<DrawLayer> {
        match self.band_for(element) {
            Some(band) => {
                let layer = view_layers.create_layer_at(renderer, band.priority)?;
                Ok(DrawLayer::at_depth(layer, band.layer.set_aside(OWN_LAYER_DEPTH_ROOM)))
            }
            None => DrawLayer::create(renderer, view_layers, priorities),
        }
    }
}

/// Depths set aside in each band for a part of a screen whose elements are made after the parts
/// over it, or made again, such as a select screen's grid, made for each session: whenever they
/// are made, they draw where the screen's order puts that part, over the parts made before it
/// and under those made after. Follows Ikemen-GO, which draws each `layerno` in the screen's
/// order every frame.
pub(crate) struct ElementSlot {
    /// Each band's layer from the slot's first depth on, and that depth.
    under: (DrawLayer, i32),
    over_front: (DrawLayer, i32),
    over_everything: (DrawLayer, i32),
}

impl ElementSlot {
    /// The layer `element` is drawn on: `own`, the screen's layer for it, when its `layerno` is 0,
    /// and otherwise its band's, within the slot.
    pub(crate) fn layer_for<'a>(
        &'a mut self,
        element: &ElementDefinition,
        own: &'a mut DrawLayer,
    ) -> &'a mut DrawLayer {
        match band_of(element) {
            Some(Band::Under) => &mut self.under.0,
            Some(Band::OverFront) => &mut self.over_front.0,
            Some(Band::OverEverything) => &mut self.over_everything.0,
            None => own,
        }
    }

    /// Starts again from the slot's first depths, once what was made in it is gone.
    pub(crate) fn restart(&mut self) {
        for (layer, first) in [&mut self.under, &mut self.over_front, &mut self.over_everything] {
            *layer = DrawLayer::at_depth(layer.id, *first);
        }
    }
}

#[cfg(test)]
#[path = "element_layers_tests.rs"]
mod tests;
