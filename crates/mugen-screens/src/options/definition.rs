//! [`OptionScreenDefinition`]: the `[Option Info]` section of a motif.

use mugen_elements::ElementDefinition;
use mugen_sounds::SoundId;
use mugen_text::{TextFile, ValueSource};

use crate::options::spacing::{MenuSpacing, OptionsMenu};
use crate::select::read_sound;

/// How long the options screen fades in and out when the motif doesn't say, in ticks.
pub const DEFAULT_OPTION_FADE_TIME: u32 = 10;

/// What titles the options screen's pages.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum OptionsTitle<'a> {
    /// The motif's `title`. A text one writes each page's own title (OPTIONS, KEY CONFIG, ...)
    /// with its font and placement, whatever its `title.text` says.
    Motif(&'a ElementDefinition),
    /// The screen's own, in its own font: the motif's title draws nothing.
    BuiltIn,
}

/// `[Option Info]`. Besides these, what the options screen shows (its box, its rows and their
/// colours) is the screen's own, whatever the motif.
#[derive(Clone, PartialEq, Debug)]
pub struct OptionScreenDefinition {
    pub fade_in_time: u32,
    pub fade_out_time: u32,
    /// Moving from one row to another, and from one page to another.
    pub cursor_move_sound: Option<SoundId>,
    /// Choosing a row.
    pub cursor_done_sound: Option<SoundId>,
    /// Leaving a page, or the screen.
    pub cancel_sound: Option<SoundId>,
    /// `title`: drawn on the pages, in motif coordinates. [`Self::page_title`] says what is
    /// drawn. It goes over a page's texts whatever its `title.layerno`: our own rule, where
    /// Ikemen-GO draws it on that layer.
    pub title: ElementDefinition,
    /// How the pages are spaced: the `menu.` keys.
    pub pages_spacing: MenuSpacing,
    /// How the key config is spaced: the `keymenu.` keys.
    pub key_config_spacing: MenuSpacing,
}

impl Default for OptionScreenDefinition {
    /// What a motif without `[Option Info]` gets: the default fades, no sounds, and the
    /// screen's own title.
    fn default() -> Self {
        Self {
            fade_in_time: DEFAULT_OPTION_FADE_TIME,
            fade_out_time: DEFAULT_OPTION_FADE_TIME,
            cursor_move_sound: None,
            cursor_done_sound: None,
            cancel_sound: None,
            title: ElementDefinition::default(),
            pages_spacing: MenuSpacing::default_for(OptionsMenu::Pages),
            key_config_spacing: MenuSpacing::default_for(OptionsMenu::KeyConfig),
        }
    }
}

impl OptionScreenDefinition {
    /// Reads `[Option Info]`, or `[<language>.Option Info]` when it exists.
    ///
    /// A missing section reads as an empty one, which gives the defaults. Follows Ikemen-GO.
    pub fn from_text(text: &TextFile, language: &str) -> Self {
        let section = text.localized_section_or_empty("Option Info", language);
        Self {
            // Unlike the title's, a fade of 0 ticks stays one: none.
            fade_in_time: section.get_or("fadein.time", DEFAULT_OPTION_FADE_TIME),
            fade_out_time: section.get_or("fadeout.time", DEFAULT_OPTION_FADE_TIME),
            cursor_move_sound: read_sound(section, "cursor.move.snd"),
            cursor_done_sound: read_sound(section, "cursor.done.snd"),
            cancel_sound: read_sound(section, "cancel.snd"),
            title: ElementDefinition::from_section(section, "title"),
            pages_spacing: MenuSpacing::from_section(section, OptionsMenu::Pages),
            key_config_spacing: MenuSpacing::from_section(section, OptionsMenu::KeyConfig),
        }
    }

    /// How `menu` is spaced.
    pub fn spacing(&self, menu: OptionsMenu) -> &MenuSpacing {
        match menu {
            OptionsMenu::Pages => &self.pages_spacing,
            OptionsMenu::KeyConfig => &self.key_config_spacing,
        }
    }

    /// What titles the pages: the motif's title when it draws something, else the screen's own.
    pub fn page_title(&self) -> OptionsTitle<'_> {
        if self.title.draws_something() {
            OptionsTitle::Motif(&self.title)
        } else {
            OptionsTitle::BuiltIn
        }
    }
}
