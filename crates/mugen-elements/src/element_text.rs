//! [`element_text`]: an element's text as it shows, from its value as written.

use mugen_text::{read_escapes, read_written_line_breaks};

/// An element's text from its value as written, without its quotes when `quoted`. A quoted text
/// has its escapes read. An unquoted one is taken as written, but for a written `\n`, which breaks
/// the line there too: follows Ikemen-GO, which breaks a text's lines at a written `\n` whether it
/// is quoted or not.
pub(crate) fn element_text(value: &str, quoted: bool) -> String {
    if quoted {
        read_escapes(value).into_owned()
    } else {
        read_written_line_breaks(value).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_written_line_break_is_read_in_an_unquoted_text() {
        assert_eq!(element_text("A\\nB\\tC", false), "A\nB\\tC");
        assert_eq!(element_text("A\\nB\\tC", true), "A\nB\tC");
    }
}
