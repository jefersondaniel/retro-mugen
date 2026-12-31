//! What the GPU is asked to keep, raised by the pictures whose pixels only it holds.
//!
//! The engine lets go of the textures drawn longest ago when they take more than its budget. Most
//! can go at little cost, as the program still holds their pixels. A picture read again from its
//! file costs a decode in the frame that draws it, so an animation of large ones that passed the
//! budget would decode one every frame. Each such picture therefore raises the budget by what it
//! takes, which the program no longer holds, and lowers it when it goes.

use engine::prelude::*;
use engine::{AtlasMemory, Renderer};

/// Creates `data` in `atlas`, its pixels to be read again, and raises the budget by what the
/// texture takes. Gives the image and that number of bytes: none for one packed on a page, whose
/// pixels stay with the page.
pub(crate) fn create_kept_by_the_gpu(
    renderer: &mut Renderer,
    atlas: Atlas,
    data: ImageData,
) -> anyhow::Result<(Image, u64)> {
    let before = own_textures(renderer, atlas);
    let image = renderer.create_image_in(atlas, data)?;
    let bytes = own_textures(renderer, atlas) - before;
    change_budget(renderer, |resident| resident + bytes);
    Ok((image, bytes))
}

/// Lowers the budget by the `bytes` of pictures that went.
pub(crate) fn no_longer_kept(renderer: &mut Renderer, bytes: u64) {
    change_budget(renderer, |resident| resident - bytes);
}

/// What the images of `atlas` too large for its pages take, each a texture of its own.
fn own_textures(renderer: &Renderer, atlas: Atlas) -> u64 {
    renderer
        .atlas_memory(atlas)
        .map_or(0, |AtlasMemory { standalone_bytes, .. }| standalone_bytes)
}

fn change_budget(renderer: &mut Renderer, change: impl FnOnce(u64) -> u64) {
    let budget = renderer.texture_budget();
    let resident_bytes = change(budget.resident_bytes);
    renderer.set_texture_budget(TextureBudget {
        resident_bytes,
        ..budget
    });
}
