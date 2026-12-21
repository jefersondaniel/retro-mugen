//! [`OptionsFontStep`]: the fonts the options screen writes with, loading side by side, and
//! [`OptionsFonts`], what they give.

use std::sync::Arc;

use mugen_file_system::FileCache;
use mugen_fonts::Font;
use mugen_screens::options_font_stand_in;

use super::{FontStep, LoadError, LoadStep, OptionsFontNeeds, Progress, Slot};

/// What the options screen writes with, and the program's other stock fonts, which other
/// screens borrow (see [`OptionsFontNeeds`]). Loaded with the motif, so showing a screen loads
/// nothing.
#[derive(Clone, PartialEq, Debug)]
pub struct OptionsFonts {
    /// The options screen's font, `font/options.def`, or a stand-in when it can't be read.
    pub font: Arc<Font>,
    /// The stock bitmap font the options screen writes with when it can't with its own, which
    /// also writes the title's information box when the motif names no font for it, and the
    /// online screens. `None` when the content doesn't have it.
    pub fallback: Option<Arc<Font>>,
    /// The stock small font, which writes the line along the title's bottom. `None` when the
    /// content doesn't have it: a font of the host's writes the line then.
    pub small: Option<Arc<Font>>,
}

impl OptionsFonts {
    /// The fonts that loaded, with the stand-in in place of `font` when it didn't, for a
    /// screen `screen_height` pixels tall.
    pub fn new(
        font: Option<Arc<Font>>,
        fallback: Option<Arc<Font>>,
        small: Option<Arc<Font>>,
        screen_height: u32,
    ) -> Self {
        Self {
            font: font.unwrap_or_else(|| Arc::new(Font::TrueType(options_font_stand_in(screen_height)))),
            fallback,
            small,
        }
    }
}

/// Loads every font of [`OptionsFontNeeds`], each polled every frame, so their files travel
/// together. A font the content lacks is no warning: what writes with it has a stand-in.
pub struct OptionsFontStep {
    font: Slot<FontStep>,
    fallback: Slot<FontStep>,
    small: Slot<FontStep>,
    screen_height: u32,
}

impl OptionsFontStep {
    pub fn new(needs: OptionsFontNeeds) -> Self {
        Self {
            font: Slot::Loading(FontStep::new(Some(needs.font))),
            fallback: Slot::Loading(FontStep::new(Some(needs.fallback))),
            small: Slot::Loading(FontStep::new(Some(needs.small))),
            screen_height: needs.screen_height,
        }
    }
}

impl LoadStep for OptionsFontStep {
    type Output = OptionsFonts;

    fn poll(&mut self, files: &mut FileCache) -> Result<Progress<OptionsFonts>, LoadError> {
        // `&=` polls both each frame, even after one is found waiting.
        let mut done = self.font.poll(files)?.is_done();
        done &= self.fallback.poll(files)?.is_done();
        done &= self.small.poll(files)?.is_done();
        if !done {
            return Ok(Progress::Waiting);
        }
        Ok(Progress::Done(OptionsFonts::new(
            self.font.take_loaded(),
            self.fallback.take_loaded(),
            self.small.take_loaded(),
            self.screen_height,
        )))
    }
}
