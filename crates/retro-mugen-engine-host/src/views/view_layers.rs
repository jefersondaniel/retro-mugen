//! [`ViewLayers`]: the engine layers a view owns.

use engine::prelude::*;
use engine::Renderer;
use mugen_screens::ScreenFade;

use crate::views::fade_colors::FadeColors;
use crate::views::item_colors::LayerEffect;
use crate::views::layer_priorities::LayerPriorities;

/// The engine layers of a view, which show or hide together, and most of which
/// fade together. Some of those can be darkened too. Starts hidden.
pub(crate) struct ViewLayers {
    faded: Vec<LayerId>,
    unfaded: Vec<LayerId>,
    /// Faded layers that [`set_darkening`](Self::set_darkening) darkens.
    darkened: Vec<LayerId>,
    visible: bool,
    color: LayerColor,
    /// What darkened layers are multiplied by, under the fade.
    darkening: Color,
    /// Faded layers that [`set_effects`](Self::set_effects) gives the stage's effect.
    stage: Vec<LayerId>,
    /// What every faded layer shows under its darkening and the fade, and what the stage's do.
    effects: LayerEffects,
    grey: GrayscaleWeights,
}

/// The palette effects on a view's layers: one on all of them, and the stage's.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct LayerEffects {
    pub(crate) all: LayerEffect,
    /// The stage's own, with `all` already in it.
    pub(crate) stage: LayerEffect,
}

impl LayerEffects {
    pub(crate) const NONE: Self = Self {
        all: LayerEffect::NONE,
        stage: LayerEffect::NONE,
    };
}

impl ViewLayers {
    pub(crate) fn new() -> Self {
        Self {
            faded: Vec::new(),
            unfaded: Vec::new(),
            darkened: Vec::new(),
            visible: false,
            color: LayerColor::identity(),
            darkening: Color::WHITE,
            stage: Vec::new(),
            effects: LayerEffects::NONE,
            grey: crate::views::item_colors::grey_weights().unwrap_or(GrayscaleWeights::REC_601),
        }
    }

    /// How many layers that fade it has made. The layers made from then on are
    /// [`faded_since`](Self::faded_since) that count.
    pub(crate) fn faded_count(&self) -> usize {
        self.faded.len()
    }

    /// The layers that fade made since there were `count`.
    pub(crate) fn faded_since(&self, count: usize) -> &[LayerId] {
        &self.faded[count..]
    }

    /// A new layer that follows the view's fade, drawn over every layer made
    /// before it.
    pub(crate) fn create_layer(
        &mut self,
        renderer: &mut Renderer,
        priorities: &mut LayerPriorities,
    ) -> anyhow::Result<LayerId> {
        let layer = self.make_layer(renderer, priorities)?;
        renderer.set_layer_color(layer, self.color_of(layer))?;
        self.faded.push(layer);
        Ok(layer)
    }

    /// A new layer that a fade leaves alone, drawn over every layer made before it.
    pub(crate) fn create_unfaded_layer(
        &mut self,
        renderer: &mut Renderer,
        priorities: &mut LayerPriorities,
    ) -> anyhow::Result<LayerId> {
        let layer = self.make_layer(renderer, priorities)?;
        self.unfaded.push(layer);
        Ok(layer)
    }

    /// A new layer that a fade leaves alone, drawn at `priority` whenever it is made: for a view
    /// made late that draws over the views made before and after it.
    pub(crate) fn create_unfaded_layer_at(
        &mut self,
        renderer: &mut Renderer,
        priority: i32,
    ) -> anyhow::Result<LayerId> {
        let layer = self.make_layer_at(renderer, priority)?;
        self.unfaded.push(layer);
        Ok(layer)
    }

    /// A new layer that follows the view's fade, drawn at `priority`: its items sort by `z` among
    /// those of the layers made at it before.
    pub(crate) fn create_layer_at(&mut self, renderer: &mut Renderer, priority: i32) -> anyhow::Result<LayerId> {
        let layer = self.make_layer_at(renderer, priority)?;
        renderer.set_layer_color(layer, self.color_of(layer))?;
        self.faded.push(layer);
        Ok(layer)
    }

    /// A new layer that follows the view's fade, whose items sort by `z` among those of the
    /// layer made just before it.
    pub(crate) fn create_layer_beside_last(
        &mut self,
        renderer: &mut Renderer,
        priorities: &LayerPriorities,
    ) -> anyhow::Result<LayerId> {
        let layer = self.make_layer_at(renderer, priorities.last())?;
        renderer.set_layer_color(layer, self.color_of(layer))?;
        self.faded.push(layer);
        Ok(layer)
    }

    fn make_layer(&self, renderer: &mut Renderer, priorities: &mut LayerPriorities) -> anyhow::Result<LayerId> {
        self.make_layer_at(renderer, priorities.next())
    }

    fn make_layer_at(&self, renderer: &mut Renderer, priority: i32) -> anyhow::Result<LayerId> {
        let layer = renderer.create_layer(LayerConfig { priority })?;
        renderer.set_layer_visible(layer, self.visible)?;
        Ok(layer)
    }

    /// Makes `layers`, which fade, darken too when [`set_darkening`](Self::set_darkening) says.
    pub(crate) fn darken_with_the_rest(&mut self, layers: &[LayerId]) {
        self.darkened.extend_from_slice(layers);
    }

    /// Makes `layers`, which fade, show the stage's effect of [`set_effects`](Self::set_effects).
    pub(crate) fn show_stage_effects(&mut self, layers: &[LayerId]) {
        self.stage.extend_from_slice(layers);
    }

    /// Gives every faded layer `effects.all`, and the stage's `effects.stage`, under their
    /// darkening and the fade. Costs nothing per item, so it can change on any frame.
    pub(crate) fn set_effects(&mut self, renderer: &mut Renderer, effects: LayerEffects) -> anyhow::Result<()> {
        if self.effects == effects {
            return Ok(());
        }
        self.effects = effects;
        self.apply_colors(renderer)
    }

    /// What `layer`'s items are drawn with.
    fn color_of(&self, layer: LayerId) -> LayerColor {
        let effect = if self.stage.contains(&layer) {
            self.effects.stage
        } else {
            self.effects.all
        };
        let darkening = if self.darkened.contains(&layer) {
            self.darkening
        } else {
            Color::WHITE
        };
        effect.under(darkening, self.color, self.grey)
    }

    /// Sets every faded layer's colour from the fade, darkening and effects.
    fn apply_colors(&self, renderer: &mut Renderer) -> anyhow::Result<()> {
        for layer in &self.faded {
            renderer.set_layer_color(*layer, self.color_of(*layer))?;
        }
        Ok(())
    }

    /// Multiplies the colours of the darkened layers by `darkening`, under the fade: white
    /// leaves them as they are. Costs nothing per item, so it can change on any frame.
    pub(crate) fn set_darkening(&mut self, renderer: &mut Renderer, darkening: Color) -> anyhow::Result<()> {
        if self.darkening == darkening {
            return Ok(());
        }
        self.darkening = darkening;
        self.apply_colors(renderer)
    }

    /// Fades every layer that follows the fade, as [`FadeColors`] says. The GPU applies it to each
    /// item as it draws, so no layer is rebuilt and this can run every frame of a fade.
    pub(crate) fn set_fade(&mut self, renderer: &mut Renderer, fade: ScreenFade) -> anyhow::Result<()> {
        let color = FadeColors::new(fade).layer_color();
        if self.color == color {
            return Ok(());
        }
        self.color = color;
        self.apply_colors(renderer)
    }

    pub(crate) fn set_visible(&mut self, renderer: &mut Renderer, visible: bool) -> anyhow::Result<()> {
        if self.visible == visible {
            return Ok(());
        }
        self.visible = visible;
        for layer in self.faded.iter().chain(&self.unfaded) {
            renderer.set_layer_visible(*layer, visible)?;
        }
        Ok(())
    }

    /// Destroys every layer, with the items on them.
    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        for layer in self.faded.into_iter().chain(self.unfaded) {
            renderer.destroy_layer(layer)?;
        }
        Ok(())
    }
}
