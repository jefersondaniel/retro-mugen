//! What the GPU is asked to keep, raised by the pictures whose pixels only it holds.
//!
//! The engine lets go of the textures drawn longest ago when they take more than its budget. Most
//! can go at little cost, as the program still holds their pixels. A picture read again from its
//! file costs a decode in the frame that draws it, so an animation of large ones that passed the
//! budget would decode one every frame. Each such picture therefore raises the budget by what it
//! takes, which the program no longer holds, and lowers it when it goes.

use engine::prelude::*;
use engine::Renderer;

/// Creates `data` with a texture of its own, its pixels to be read again, and raises the budget by
/// the `bytes` the texture takes.
pub(crate) fn create_kept_by_the_gpu(renderer: &mut Renderer, data: ImageData, bytes: u64) -> anyhow::Result<Image> {
    let image = renderer.create_image(data)?;
    change_budget(renderer, |resident| resident + bytes);
    Ok(image)
}

/// Lowers the budget by the `bytes` of pictures that went.
pub(crate) fn no_longer_kept(renderer: &mut Renderer, bytes: u64) {
    change_budget(renderer, |resident| resident - bytes);
}

fn change_budget(renderer: &mut Renderer, change: impl FnOnce(u64) -> u64) {
    let budget = renderer.texture_budget();
    let resident_bytes = change(budget.resident_bytes);
    renderer.set_texture_budget(TextureBudget {
        resident_bytes,
        ..budget
    });
}
