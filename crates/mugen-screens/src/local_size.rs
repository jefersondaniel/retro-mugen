//! The coordinates a motif or storyboard was made for (`[Info]
//! localcoord`).

use mugen_geometry::{IVec2, Size};
use mugen_text::{TextFile, ValueSource};

/// The local size when `localcoord` is missing.
pub const DEFAULT_LOCAL_SIZE: Size = Size::new(320, 240);

/// `[Info] localcoord = width, height`, or `[<language>.Info]`'s when that section exists. A
/// missing part keeps its default, and sizes under one pixel count as one.
pub(crate) fn read_local_size(text: &TextFile, language: &str) -> Size {
    let default = IVec2::new(DEFAULT_LOCAL_SIZE.width as i32, DEFAULT_LOCAL_SIZE.height as i32);
    let size = text
        .localized_section_or_empty("Info", language)
        .get_or("localcoord", default);
    Size::new(size.x.max(1) as u32, size.y.max(1) as u32)
}
