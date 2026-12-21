//! The font the options screen writes with. It is the program's own, `font/options.def`, and
//! not one of the motif's, so a motif can't change it.
//!
//! It opens at a height that follows the screen's: as a TrueType font, its letters stay as tall
//! for the screen at any resolution.
//!
//! When it can't be read, the options screen writes with a stand-in drawn by the host, as tall
//! as the stock font would be ([`options_font_stand_in`]). If even that can't be drawn,
//! [`OPTIONS_FALLBACK_FONT_PATH`] is used, the program's last fallback.

use mugen_fonts::{BankType, FontVersion2Definition, FontVersion2Kind, TrueTypeFont};
use mugen_geometry::{IVec2, Size};

/// Where the options screen's font is, from the content folder.
pub const OPTIONS_FONT_PATH: &str = "font/options.def";
/// The font it writes with when neither its own font nor the stand-in can be used.
pub const OPTIONS_FALLBACK_FONT_PATH: &str = "font/f-6x9.def";

/// The screen height the stock height is written for, in pixels: a 320×240 screen's. Other
/// screens scale it in proportion.
const STOCK_SCREEN_HEIGHT: u32 = 240;

/// What the stock `font/options.def` says: a TrueType font 6 wide for 11 tall, whose width
/// is scaled with the height it opens at, one pixel between letters and none between lines.
const STOCK_SIZE: Size = Size::new(6, 11);
const STOCK_SPACING: IVec2 = IVec2::new(1, 0);
/// The stock definition's `Blend = 1`: smooth edges.
const STOCK_SMOOTH: bool = true;

/// The height the options font opens at on a screen `screen_height` pixels tall, in screen
/// pixels: the share of the screen's height that the stock definition's is of 240 lines, rounded
/// to the nearest pixel, and 1 at least. The 1.1 documentation says a TrueType font's size adapts
/// to the game's resolution; the proportion is our own rule.
pub fn options_font_height(screen_height: u32) -> u32 {
    let scaled = u64::from(STOCK_SIZE.height) * u64::from(screen_height);
    let half_screen = u64::from(STOCK_SCREEN_HEIGHT / 2);
    // A height a whole screen tall at most, which fits a u32.
    (((scaled + half_screen) / u64::from(STOCK_SCREEN_HEIGHT)) as u32).max(1)
}

/// The width of the stand-in's letters when it opens `height` pixels tall: the stock width
/// scaled by the same factor as the height, rounded to the nearest pixel, so the letters keep
/// the stock font's proportions on any screen. Our own rule, as the options screen is our own.
fn stand_in_width(height: u32) -> u32 {
    let scaled = u64::from(STOCK_SIZE.width) * u64::from(height);
    let half_stock_height = u64::from(STOCK_SIZE.height / 2);
    // Never wider than the stock width times a height that fits a u32, divided again by the
    // stock height: it fits a u32.
    ((scaled + half_stock_height) / u64::from(STOCK_SIZE.height)) as u32
}

/// The font the options screen writes with when `font/options.def` can't be read: the stock
/// definition, opened at [`options_font_height`] with its width scaled alike, and drawn with a
/// font of the host's own as a TrueType font whose file the content lacks is.
pub fn options_font_stand_in(screen_height: u32) -> TrueTypeFont {
    let height = options_font_height(screen_height);
    let definition = FontVersion2Definition {
        size: Size::new(stand_in_width(height), height),
        spacing: STOCK_SPACING,
        offset: IVec2::ZERO,
        bank_type: BankType::Palette,
        kind: FontVersion2Kind::TrueType {
            font_file: OPTIONS_FONT_PATH.to_string(),
            smooth: STOCK_SMOOTH,
        },
    };
    TrueTypeFont::new(&definition, None).expect("a TrueType definition gives a TrueType font")
}
