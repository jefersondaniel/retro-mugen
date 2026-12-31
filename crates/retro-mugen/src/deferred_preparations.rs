//! Screens made again once the face their texts wait for is here.
//!
//! On the web, a screen whose text needs the bundled Japanese face, while the face is still
//! being fetched, isn't kept: the presentation lets it go ([`Prepared::WaitsForFonts`]) and the
//! program holds the game, showing the frame before. Once the face has arrived, or its fetch
//! has failed, the screen is made again, with fonts that draw its texts as they will stay.
//! Native builds have the face compiled in, so nothing is made twice there.

use engine::prelude::*;
use retro_mugen_engine_host::views::Prepared;

use crate::RetroMugen;

/// A screen to make again.
pub(crate) enum DeferredPreparation {
    /// The motif's screens (`GameEvent::Loaded`).
    Motif,
    /// The storyboard between screens (`GameEvent::StoryboardLoaded`).
    Storyboard,
}

impl RetroMugen {
    /// Keeps `prepared`'s screen to make again, when it waits for fonts.
    pub(crate) fn defer_if_waiting(&mut self, prepared: Prepared, deferred: DeferredPreparation) {
        if let Prepared::WaitsForFonts = prepared {
            self.deferred.push(deferred);
        }
    }

    /// Makes all that is left of an online match's fight. The match may start as soon as the
    /// other side hears that this one has loaded, which it is told after the frame's events:
    /// made later, the fight would leave the other side waiting without a word.
    pub(crate) fn finish_online_fight(&mut self, renderer: &mut engine::Renderer) -> anyhow::Result<()> {
        match (
            self.game.state().online.is_some(),
            self.game.resources(),
            self.game.fight(),
        ) {
            (true, Some(resources), Some(fight)) => self.presentation.finish_fight(renderer, resources, fight),
            _ => Ok(()),
        }
    }

    /// Makes again the screens that waited, once nothing waits for a face, and what is left of a
    /// fight that has to be whole.
    pub(crate) fn prepare_deferred(&mut self, context: &mut FrameContext<'_>) -> anyhow::Result<()> {
        if self.presentation.fonts_waiting() {
            return Ok(());
        }
        for deferred in std::mem::take(&mut self.deferred) {
            let Some(resources) = self.game.resources() else {
                continue;
            };
            // The face has arrived or failed, so these don't wait again.
            match deferred {
                DeferredPreparation::Motif => {
                    let prepared = self.presentation.prepare(context.renderer, resources)?;
                    self.defer_if_waiting(prepared, DeferredPreparation::Motif);
                }
                DeferredPreparation::Storyboard => {
                    if let Some(storyboard) = self.game.storyboard() {
                        let prepared = self
                            .presentation
                            .prepare_storyboard(context.renderer, resources, storyboard)?;
                        self.defer_if_waiting(prepared, DeferredPreparation::Storyboard);
                    }
                }
            }
        }
        self.finish_online_fight(context.renderer)
    }
}
