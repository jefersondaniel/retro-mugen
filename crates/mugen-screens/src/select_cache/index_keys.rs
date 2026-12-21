//! The names the select cache's text is written and read with, kept in one place.

/// What ends the text: the sprite file starts after it.
pub(super) const END_OF_TEXT: u8 = 0;

pub(super) const HEADER_SECTION: &str = "Select Cache";
pub(super) const VERSION: &str = "version";
pub(super) const SELECT_HASH: &str = "select.sha256";
pub(super) const LANGUAGE: &str = "language";

pub(super) const CHARACTER_SECTION: &str = "Character";
pub(super) const DEFINITION: &str = "definition";
pub(super) const SPRITE_FILE: &str = "sprite";
pub(super) const NAME: &str = "name";
pub(super) const LOCAL_WIDTH: &str = "local.width";
pub(super) const PALETTE_KEYMAP: &str = "palette.keymap";
pub(super) const PALETTES: &str = "palettes";
pub(super) const DEFAULT_PALETTES: &str = "palette.defaults";
pub(super) const INTRO_STORYBOARD: &str = "intro.storyboard";
pub(super) const ENDING_STORYBOARD: &str = "ending.storyboard";
pub(super) const PORTRAITS: &str = "portraits";
