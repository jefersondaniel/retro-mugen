//! [`SharedFonts`]: what every screen of one run of the content shares about its fonts.

use engine::prelude::*;

use crate::images::font_reports::FontReports;
use crate::images::japanese_face_delivery::JapaneseFaceDelivery;

/// What every screen the presentation makes in one run shares about fonts: what has been told
/// of them, and the bundled Japanese face, got once a screen needs it. A new run has its own,
/// so it tells of its fonts again, even in the same process.
#[derive(Clone, Default)]
pub struct SharedFonts {
    pub(crate) reports: FontReports,
    pub(crate) japanese_face: JapaneseFaceDelivery,
}

impl SharedFonts {
    /// Fetches what a screen asked for, once a frame. Gives what to report as an error when a
    /// fetch has just failed.
    pub fn update(&self, assets: &mut Assets) -> anyhow::Result<Option<String>> {
        self.japanese_face.update(assets)
    }

    /// Whether a screen waits for a face being fetched: the program then holds the game.
    pub fn waiting(&self) -> bool {
        self.japanese_face.waiting()
    }
}
