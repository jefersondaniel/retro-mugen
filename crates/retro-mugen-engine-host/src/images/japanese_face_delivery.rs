//! [`JapaneseFaceDelivery`]: the bundled Japanese face, got once a screen first needs it.
//!
//! A screen needs it for a font whose substitute it is (`font_substitutes.rs`), or for a text
//! written with a TrueType font that lacks some of its letters when the face may have them
//! (`japanese_coverage.rs`). Native builds read the compiled-in face there and then. The web
//! build fetches it from `app://`: until it arrives, such a text isn't written and the program
//! holds the game, showing the frame before, so the text's first layout is its final one. A
//! fetch that fails is reported, once, as an error; texts are then written without the face,
//! its letters drawn as the font's missing glyph.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use engine::prelude::*;

use crate::images::bundled_faces;
use crate::images::font_substitutes::BundledFace;

/// How this build gets the face.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Delivery {
    /// From the program's own data, at once.
    #[cfg(not(target_arch = "wasm32"))]
    CompiledIn,
    /// Fetched from `app://` (the web build).
    Fetched,
}

impl Delivery {
    fn of_this_build() -> Self {
        #[cfg(target_arch = "wasm32")]
        return Self::Fetched;
        #[cfg(not(target_arch = "wasm32"))]
        return Self::CompiledIn;
    }
}

enum DeliveryState {
    /// No screen has needed it.
    Unrequested,
    /// A screen needs it; the fetch starts at the next update.
    Requested,
    /// Being fetched.
    Fetching(BinaryAsset),
    Ready(TtfFontData),
    /// It couldn't be got, and isn't tried again this run.
    Failed,
}

/// What a screen can draw with now.
#[derive(Clone)]
pub(crate) enum JapaneseFace {
    Ready(TtfFontData),
    /// It is on its way: texts that need it wait.
    Waiting,
    /// It couldn't be got: texts are written without it.
    Unavailable,
}

/// The Japanese face of one run, shared by every screen.
#[derive(Clone)]
pub(crate) struct JapaneseFaceDelivery {
    delivery: Delivery,
    state: Rc<RefCell<DeliveryState>>,
    /// How many times a text, or a font, has waited for it: a screen made while this grows
    /// is made again once the face is ready.
    waits: Rc<Cell<u64>>,
    /// Whether what asks for it now only looks: a screen made ahead, which mustn't start a fetch
    /// the program would hold the game for.
    only_looking: Rc<Cell<bool>>,
}

/// While it lives, asking for the face doesn't fetch it ([`JapaneseFaceDelivery::not_asking`]).
pub(crate) struct NotAsking {
    only_looking: Rc<Cell<bool>>,
}

impl Drop for NotAsking {
    fn drop(&mut self) {
        self.only_looking.set(false);
    }
}

impl Default for JapaneseFaceDelivery {
    fn default() -> Self {
        Self::with_delivery(Delivery::of_this_build())
    }
}

impl JapaneseFaceDelivery {
    fn with_delivery(delivery: Delivery) -> Self {
        Self {
            delivery,
            state: Rc::new(RefCell::new(DeliveryState::Unrequested)),
            waits: Rc::default(),
            only_looking: Rc::default(),
        }
    }

    /// Until the guard goes, a request for a face this build fetches and no screen has asked for
    /// doesn't start its fetch: the text waits, and counts as waiting, as if it had.
    pub(crate) fn not_asking(&self) -> NotAsking {
        self.only_looking.set(true);
        NotAsking {
            only_looking: Rc::clone(&self.only_looking),
        }
    }

    /// One that fetches the face, as the web build does, for tests of waiting on native.
    #[cfg(test)]
    pub(crate) fn fetched() -> Self {
        Self::with_delivery(Delivery::Fetched)
    }

    /// The face, asking for it when no screen has yet. A screen that gets [`JapaneseFace::Waiting`]
    /// counts as waiting.
    pub(crate) fn request(&self) -> JapaneseFace {
        let mut state = self.state.borrow_mut();
        let only_looking = self.only_looking.get() && self.delivery == Delivery::Fetched;
        if matches!(*state, DeliveryState::Unrequested) && !only_looking {
            *state = match self.delivery {
                #[cfg(not(target_arch = "wasm32"))]
                Delivery::CompiledIn => DeliveryState::Ready(bundled_faces::japanese_face().clone()),
                Delivery::Fetched => {
                    engine::log::info!("fetching {} for Japanese text", BundledFace::BizUdGothic.name());
                    DeliveryState::Requested
                }
            };
        }
        let face = Self::face_in(&state);
        if matches!(face, JapaneseFace::Waiting) {
            self.waits.set(self.waits.get() + 1);
        }
        face
    }

    /// The face as it is, without asking for it.
    pub(crate) fn current(&self) -> Option<TtfFontData> {
        match &*self.state.borrow() {
            DeliveryState::Ready(face) => Some(face.clone()),
            _ => None,
        }
    }

    fn face_in(state: &DeliveryState) -> JapaneseFace {
        match state {
            DeliveryState::Ready(face) => JapaneseFace::Ready(face.clone()),
            DeliveryState::Failed => JapaneseFace::Unavailable,
            DeliveryState::Unrequested | DeliveryState::Requested | DeliveryState::Fetching(_) => JapaneseFace::Waiting,
        }
    }

    /// Whether a screen waits for it.
    pub(crate) fn waiting(&self) -> bool {
        matches!(
            *self.state.borrow(),
            DeliveryState::Requested | DeliveryState::Fetching(_)
        )
    }

    /// Whether a screen made now may have to wait for it.
    pub(crate) fn may_wait(&self) -> bool {
        self.delivery == Delivery::Fetched
            && matches!(
                *self.state.borrow(),
                DeliveryState::Unrequested | DeliveryState::Requested | DeliveryState::Fetching(_)
            )
    }

    /// How many times something has waited for it, so far.
    pub(crate) fn waits(&self) -> u64 {
        self.waits.get()
    }

    /// Starts a requested fetch and takes the face once it arrives: once a frame. Gives what
    /// to report as an error when the fetch has just failed.
    pub(crate) fn update(&self, assets: &mut Assets) -> anyhow::Result<Option<String>> {
        let mut state = self.state.borrow_mut();
        match &*state {
            DeliveryState::Requested => {
                *state = DeliveryState::Fetching(assets.load_binary(bundled_faces::JAPANESE_FACE_PATH));
                Ok(None)
            }
            DeliveryState::Fetching(asset) => {
                let asset = *asset;
                let arrived = match assets.binary_status(asset)? {
                    ResourceStatus::Loading | ResourceStatus::Installing => return Ok(None),
                    ResourceStatus::Ready => assets.take_binary(asset).and_then(TtfFontData::from_bytes),
                    _ => Err(match assets.binary_error(asset)? {
                        Some(error) => anyhow::anyhow!("{error:#}"),
                        None => anyhow::anyhow!("its load failed"),
                    }),
                };
                // Ignore errors: the handle may already be gone.
                let _ = assets.unload_binary(asset);
                let (next, failure) = Self::arrival(arrived);
                *state = next;
                Ok(failure)
            }
            DeliveryState::Unrequested | DeliveryState::Ready(_) | DeliveryState::Failed => Ok(None),
        }
    }

    /// What a fetch that has ended leaves, and what to report of it.
    fn arrival(arrived: anyhow::Result<TtfFontData>) -> (DeliveryState, Option<String>) {
        match arrived {
            Ok(face) => (DeliveryState::Ready(face), None),
            Err(error) => {
                let message = format!(
                    "{} can't be got from {}: {error:#}; Japanese letters are drawn as missing glyphs",
                    BundledFace::BizUdGothic.name(),
                    bundled_faces::JAPANESE_FACE_PATH
                );
                engine::log::warn!("{message}");
                (DeliveryState::Failed, Some(message))
            }
        }
    }

    /// Ends a fetch as the web build's would, for tests.
    #[cfg(test)]
    pub(crate) fn arrive(&self, arrived: anyhow::Result<TtfFontData>) -> Option<String> {
        let (next, failure) = Self::arrival(arrived);
        *self.state.borrow_mut() = next;
        failure
    }
}
