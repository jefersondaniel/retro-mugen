//! [`ClipboardParameters`]: what `DisplayToClipboard` and `AppendToClipboard` say.

use mugen_expressions::ExpressionId;

use crate::{ClipboardText, MOST_CLIPBOARD_VALUES};

/// `DisplayToClipboard` and `AppendToClipboard`: the text, and the expression of each of its
/// values. A conversion `params` doesn't give a value for writes 0, as an empty expression
/// is 0; when `params` is written, it gives one for each.
#[derive(Clone, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ClipboardParameters {
    pub text: ClipboardText,
    pub values: [Option<ExpressionId>; MOST_CLIPBOARD_VALUES],
}
