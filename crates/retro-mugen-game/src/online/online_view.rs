//! [`OnlineView`]: what an online screen or an overlay shows, plainly enough for one simple view
//! to draw every one of them.

/// A room code is six decimal digits.
pub const ROOM_CODE_DIGITS: usize = 6;

/// A heading, lines of text, a list of items with the one selected, and for code entry the six
/// digits with the one being changed. It is made when the screen changes, not each frame.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct OnlineView {
    pub heading: &'static str,
    pub lines: Vec<String>,
    pub items: Vec<&'static str>,
    /// The index in `items` of the selected one, when there are items.
    pub selected_item: Option<usize>,
    pub code_entry: Option<CodeEntryView>,
}

/// Six digits being entered, and the one being changed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CodeEntryView {
    pub digits: [u8; ROOM_CODE_DIGITS],
    /// From 0, the leftmost.
    pub active_digit: usize,
}

impl OnlineView {
    /// A view of `heading` and `lines`, without items.
    pub fn of_lines(heading: &'static str, lines: &[&str]) -> Self {
        Self {
            heading,
            lines: lines.iter().map(|line| line.to_string()).collect(),
            ..Self::default()
        }
    }

    /// The same view with `items`, the first selected.
    pub fn with_items(mut self, items: &[&'static str]) -> Self {
        self.items = items.to_vec();
        self.selected_item = (!items.is_empty()).then_some(0);
        self
    }

    /// The item selected, if any.
    pub fn selected(&self) -> Option<&'static str> {
        self.items.get(self.selected_item?).copied()
    }
}
