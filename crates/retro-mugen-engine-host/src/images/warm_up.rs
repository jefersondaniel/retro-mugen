//! [`WarmUp`]: gets prepared images onto the GPU before the frames that
//! show them.
//!
//! Making an image (decoding the sprite, copying it into the screen's
//! atlas) happens when a screen is prepared. Uploading it to the GPU
//! happens at a render, under the host's per-frame upload budget. A
//! warm-up asks the renderer to upload every prepared image, frame after
//! frame, until it reports nothing pending; meanwhile the program keeps
//! the screen it shows and the game waits.

use engine::prelude::*;
use engine::Renderer;

use crate::images::sprite_texture::ItemSource;

/// How many frames a warm-up may last. The renderer normally catches up
/// in one or two; this only keeps a host that never reports its renders
/// from holding the game forever. Images not uploaded by then show when
/// they arrive. Two seconds at 60 frames per second.
const MAXIMUM_WARM_UP_FRAMES: u32 = 120;

/// The prepared images not known to be on the GPU yet.
#[derive(Default)]
pub(crate) struct WarmUp {
    sources: Vec<ItemSource>,
    /// Images a mesh may sample wrapping some way, which can be a copy of the image made for
    /// that wrap.
    meshes: Vec<(ItemSource, MeshWrap)>,
    frames: u32,
    /// Images asked for after a warm-up has finished were made by then, or
    /// are made while the screen shows and upload when they arrive.
    finished: bool,
}

impl WarmUp {
    pub(crate) fn add(&mut self, source: ItemSource) {
        if !self.finished && !self.sources.contains(&source) {
            self.sources.push(source);
        }
    }

    /// Like [`add`](Self::add), for an image just made, which nobody has added: a character
    /// has too many to search through for each.
    pub(crate) fn add_new(&mut self, source: ItemSource) {
        if !self.finished {
            self.sources.push(source);
        }
    }

    /// Like [`add`](Self::add), for what a mesh of `source` that wraps as `wrap` samples: a mesh
    /// that changes its wrap while the screen shows then finds it made and uploaded.
    pub(crate) fn add_mesh(&mut self, source: ItemSource, wrap: MeshWrap) {
        if !self.finished && !self.meshes.contains(&(source, wrap)) {
            self.meshes.push((source, wrap));
        }
    }

    /// Stops following `source`, whose image has gone.
    pub(crate) fn forget(&mut self, source: ItemSource) {
        self.sources.retain(|followed| *followed != source);
        self.meshes.retain(|(followed, _)| *followed != source);
    }

    /// Stops following images: those asked for from now on upload when they arrive, as after a
    /// warm-up that has finished. For images made when a screen has nothing to wait for.
    pub(crate) fn finish(&mut self) {
        self.sources.clear();
        self.meshes.clear();
        self.frames = 0;
        self.finished = true;
    }

    /// Asks this frame's render to upload the images prepared so far, of a screen still being
    /// made: nothing waits for them, and those made later are followed too.
    pub(crate) fn send(&mut self, renderer: &mut Renderer) {
        if self.finished {
            return;
        }
        self.prewarm(renderer);
        if !renderer.has_pending_work() {
            self.sources.clear();
            self.meshes.clear();
        }
    }

    fn prewarm(&self, renderer: &mut Renderer) {
        for source in &self.sources {
            renderer.prewarm(&source.sprite());
        }
        for &(source, wrap) in &self.meshes {
            renderer.prewarm_mesh(source.mesh(), wrap);
        }
    }

    /// Asks this frame's render to upload every prepared image. True while
    /// the renderer has not caught up; once it has, the lists are emptied.
    pub(crate) fn advance(&mut self, renderer: &mut Renderer) -> bool {
        if self.sources.is_empty() && self.meshes.is_empty() {
            return false;
        }
        self.prewarm(renderer);
        self.frames += 1;
        if renderer.has_pending_work() && self.frames < MAXIMUM_WARM_UP_FRAMES {
            return true;
        }
        self.finish();
        false
    }
}
