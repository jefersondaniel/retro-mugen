//! Screens made again once the face their texts wait for is here.
//!
//! On the web, a screen whose text needs the bundled Japanese face, while the face is still
//! being fetched, isn't kept: the presentation lets it go ([`Prepared::WaitsForFonts`]) and the
//! program holds the game, showing the frame before. Once the face has arrived, or its fetch
//! has failed, the screen is made again, with fonts that draw its texts as they will stay.
//! Native builds have the face compiled in, so nothing is made twice there.

use engine::prelude::*;
use retro_mugen_engine_host::views::Prepared;
use retro_mugen_game::FightSprites;

use crate::RetroMugen;

/// A screen to make again, from what its event brought.
pub(crate) enum DeferredPreparation {
    /// The motif's screens (`GameEvent::Loaded`).
    Motif,
    /// The storyboard between screens (`GameEvent::StoryboardLoaded`).
    Storyboard,
    /// The fight's screen (`GameEvent::FightLoaded`).
    Fight(FightSprites),
}

impl RetroMugen {
    /// Keeps `prepared`'s screen to make again, when it waits for fonts.
    pub(crate) fn defer_if_waiting<Retry>(
        &mut self,
        prepared: Prepared<Retry>,
        deferred: impl FnOnce(Retry) -> DeferredPreparation,
    ) {
        if let Prepared::WaitsForFonts(retry) = prepared {
            self.deferred.push(deferred(retry));
        }
    }

    /// Makes again the screens that waited, once nothing waits for a face.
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
                    self.defer_if_waiting(prepared, |()| DeferredPreparation::Motif);
                }
                DeferredPreparation::Storyboard => {
                    if let Some(storyboard) = self.game.storyboard() {
                        let prepared = self
                            .presentation
                            .prepare_storyboard(context.renderer, resources, storyboard)?;
                        self.defer_if_waiting(prepared, |()| DeferredPreparation::Storyboard);
                    }
                }
                DeferredPreparation::Fight(sprites) => {
                    if let Some(fight) = self.game.fight() {
                        let prepared = self
                            .presentation
                            .prepare_fight(context.renderer, resources, fight, sprites)?;
                        self.defer_if_waiting(prepared, DeferredPreparation::Fight);
                    }
                }
            }
        }
        Ok(())
    }
}
