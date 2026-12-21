//! The TrueType faces this program ships (`fonts/README.md`), each read once: reading one costs
//! a low-end CPU, and every screen that writes with it shares one copy.
//!
//! Native builds compile both in, read in place from the program's own data. The web build
//! compiles in only Liberation Sans: the Japanese face would more than double its download, so
//! it is fetched from `app://` when a screen first needs it (`japanese_face_delivery.rs`).

use std::sync::OnceLock;

use engine::prelude::*;

/// Liberation Sans. SIL Open Font License; see `fonts/LiberationSans-LICENSE.txt`.
const LIBERATION_SANS: &[u8] = include_bytes!("../../fonts/LiberationSans-Regular.ttf");

/// BIZ UDGothic. SIL Open Font License; see `fonts/BIZUDGothic-LICENSE.txt`.
#[cfg(not(target_arch = "wasm32"))]
const BIZ_UD_GOTHIC: &[u8] = include_bytes!("../../fonts/BIZUDGothic-Regular-1.050.ttf");

/// Where the web build fetches BIZ UDGothic: `pkg/fonts/` beside the program, where
/// `web/build.sh` copies it. Its name carries its version, as the file in `fonts/` does.
pub(crate) const JAPANESE_FACE_PATH: &str = "app://fonts/BIZUDGothic-Regular-1.050.ttf";

/// Liberation Sans, read on first use.
pub(crate) fn latin_face() -> &'static TtfFontData {
    static FACE: OnceLock<TtfFontData> = OnceLock::new();
    FACE.get_or_init(|| TtfFontData::from_static(LIBERATION_SANS).expect("Liberation Sans is a TrueType font"))
}

/// BIZ UDGothic, read on first use.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn japanese_face() -> &'static TtfFontData {
    static FACE: OnceLock<TtfFontData> = OnceLock::new();
    FACE.get_or_init(|| TtfFontData::from_static(BIZ_UD_GOTHIC).expect("BIZ UDGothic is a TrueType font"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_fetched_face_is_the_compiled_in_one() {
        let file_name = super::JAPANESE_FACE_PATH.rsplit('/').next().unwrap();
        let bundled = concat!(env!("CARGO_MANIFEST_DIR"), "/fonts/");
        assert!(
            std::path::Path::new(bundled).join(file_name).is_file(),
            "{file_name} is in fonts/"
        );
    }
}
