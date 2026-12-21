//! [`Clipboard`] and [`Clipboards`]: what `DisplayToClipboard` and `AppendToClipboard` wrote for
//! each player, which only the debug display shows.
//!
//! Each player, a helper as much as a root player, keeps the lines written to it.
//! `DisplayToClipboard` empties the clipboard before it writes, and `AppendToClipboard` goes on
//! from where the last text ended, on the same line; `ClearClipboard` empties it. Nothing else
//! empties a player's clipboard: a root player keeps it from round to round and into a stage
//! scene, and a helper starts with an empty one, whatever the last helper in its slot wrote.
//! Follows Ikemen-GO.
//!
//! A line break starts a new line, and a clipboard keeps its last [`CLIPBOARD_LINES`] lines, the
//! oldest going first. A line break at the end leaves an empty line, which shows as a blank one
//! and counts as a line kept. Follows Ikemen-GO.
//!
//! Our own rule: a line holds at most [`CLIPBOARD_LINE_ROOM`] bytes, where Ikemen-GO's have no
//! end. Text that doesn't fit in the line goes on in a new one, as if a line break were written
//! there, so nothing is cut: a letter of several bytes is never split. A tab moves on to the next
//! column that is a multiple of [`TAB_WIDTH`], written as spaces, and goes to a new line whole
//! when it doesn't fit.
//!
//! Nothing in a fight reads a clipboard, so it isn't part of what peers compare. It is part of
//! what a rollback saves, so the debug display shows what the restored ticks wrote. The fight
//! keeps clipboards only when `mugen.cfg` allows the debug display; otherwise the controllers
//! still read their values, as those can change the fight (`Random`), and keep nothing.

use std::ops::Range;

/// The most bytes of one line of a player's clipboard. Our own rule: the width of a classic text
/// terminal, which the debug display shows across a 320-wide screen in its font.
pub const CLIPBOARD_LINE_ROOM: usize = 80;
/// The most lines a player's clipboard holds: Ikemen-GO's default `ClipboardRows`.
pub const CLIPBOARD_LINES: usize = 2;
/// How many columns a tab stop is from the next: a tab is as wide as 4 letters.
const TAB_WIDTH: usize = 4;

const LINE_BREAK: u8 = b'\n';
const TAB: u8 = b'\t';
const SPACE: u8 = b' ';
/// The bits that mark a byte that goes on a letter of UTF-8 already started.
const CONTINUATION_MASK: u8 = 0b1100_0000;
const CONTINUATION_BITS: u8 = 0b1000_0000;
/// The fewest and the most bytes a UTF-8 letter of more than one byte takes.
const FEWEST_LETTER_BYTES: u32 = 2;
const MOST_LETTER_BYTES: u32 = 4;

/// One player's clipboard: a ring of [`CLIPBOARD_LINES`] lines, the newest the one being written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Clipboard {
    lines: [[u8; CLIPBOARD_LINE_ROOM]; CLIPBOARD_LINES],
    lengths: [u8; CLIPBOARD_LINES],
    /// Where in the ring the oldest line kept is.
    oldest: u8,
    /// How many lines it holds; none once emptied.
    line_count: u8,
}

impl Clipboard {
    pub const EMPTY: Self = Self {
        lines: [[0; CLIPBOARD_LINE_ROOM]; CLIPBOARD_LINES],
        lengths: [0; CLIPBOARD_LINES],
        oldest: 0,
        line_count: 0,
    };

    /// Empties it, back to how it was made.
    pub fn clear(&mut self) {
        *self = Self::EMPTY;
    }

    /// Writes `byte` where the last one ended: a line break starts a new line, a tab moves on to
    /// the next tab stop, and what doesn't fit in the line goes on in a new one.
    pub fn push(&mut self, byte: u8) {
        if self.line_count == 0 {
            self.start_line();
        }
        match byte {
            LINE_BREAK => self.start_line(),
            TAB => {
                let mut spaces = TAB_WIDTH - self.current_columns() % TAB_WIDTH;
                if !self.fits(spaces) {
                    self.start_line();
                    spaces = TAB_WIDTH;
                }
                for _ in 0..spaces {
                    self.write(SPACE);
                }
            }
            _ => {
                if !self.fits(letter_length(byte)) {
                    self.start_line();
                }
                self.write(byte);
            }
        }
    }

    /// The lines it shows, oldest first, an empty one being written among them.
    pub fn lines(&self) -> impl Iterator<Item = &[u8]> {
        (0..self.line_count as usize).map(move |offset| {
            let index = (self.oldest as usize + offset) % CLIPBOARD_LINES;
            &self.lines[index][..self.lengths[index] as usize]
        })
    }

    /// Whether it holds no line, as it is once emptied. A line break leaves a line, empty but
    /// shown.
    pub fn is_empty(&self) -> bool {
        self.line_count == 0
    }

    /// Where in the ring the line being written is.
    fn current(&self) -> usize {
        (self.oldest as usize + self.line_count as usize - 1) % CLIPBOARD_LINES
    }

    /// Starts a new, empty line, in place of the oldest when all are taken.
    fn start_line(&mut self) {
        if (self.line_count as usize) < CLIPBOARD_LINES {
            self.line_count += 1;
        } else {
            self.oldest = ((self.oldest as usize + 1) % CLIPBOARD_LINES) as u8;
        }
        let current = self.current();
        self.lengths[current] = 0;
    }

    /// Whether `bytes` more fit in the line being written.
    fn fits(&self, bytes: usize) -> bool {
        self.lengths[self.current()] as usize + bytes <= CLIPBOARD_LINE_ROOM
    }

    /// Adds `byte` to the line being written, which has room for it.
    fn write(&mut self, byte: u8) {
        let current = self.current();
        let length = self.lengths[current] as usize;
        self.lines[current][length] = byte;
        self.lengths[current] += 1;
    }

    /// How many letters the line being written holds: its bytes that start one.
    fn current_columns(&self) -> usize {
        let current = self.current();
        self.lines[current][..self.lengths[current] as usize]
            .iter()
            .filter(|byte| *byte & CONTINUATION_MASK != CONTINUATION_BITS)
            .count()
    }
}

/// How many bytes the letter that `first` starts takes in UTF-8, by its leading bits: one for a
/// byte that starts none, so that text that isn't UTF-8 still goes on byte by byte.
fn letter_length(first: u8) -> usize {
    // A letter of several bytes starts with as many leading ones as it has bytes.
    match first.leading_ones() {
        ones @ FEWEST_LETTER_BYTES..=MOST_LETTER_BYTES => ones as usize,
        _ => 1,
    }
}

impl Default for Clipboard {
    fn default() -> Self {
        Self::EMPTY
    }
}

/// The clipboards of a fight's players, by slot. It holds none until a player writes one, and
/// only room for those up to the last that did: a fight whose characters write none copies
/// nothing more when a tick is saved.
#[derive(PartialEq, Eq, Debug, Default)]
pub struct Clipboards {
    /// Whether clipboards are kept: only when the debug display can show them.
    kept: bool,
    slots: Vec<Clipboard>,
}

impl Clipboards {
    /// Clipboards kept when `kept` says, with room for `room` players made now, so that writing
    /// theirs during a tick allocates nothing.
    pub fn new(kept: bool, room: usize) -> Self {
        Self {
            kept,
            slots: if kept { Vec::with_capacity(room) } else { Vec::new() },
        }
    }

    pub fn are_kept(&self) -> bool {
        self.kept
    }

    /// How many players' clipboards it has room for without allocating.
    pub fn room(&self) -> usize {
        self.slots.capacity()
    }

    /// The clipboard of the player in `slot`, empty when it wrote none.
    pub fn of(&self, slot: usize) -> &Clipboard {
        self.slots.get(slot).unwrap_or(&Clipboard::EMPTY)
    }

    /// The clipboard of the player in `slot` to write in, when they are kept.
    pub fn writable(&mut self, slot: usize) -> Option<&mut Clipboard> {
        if !self.kept {
            return None;
        }
        if self.slots.len() <= slot {
            self.slots.resize(slot + 1, Clipboard::EMPTY);
        }
        Some(&mut self.slots[slot])
    }

    /// Empties the clipboard of the player in `slot`.
    pub fn clear(&mut self, slot: usize) {
        if let Some(clipboard) = self.slots.get_mut(slot) {
            clipboard.clear();
        }
    }

    /// Empties the clipboards of the players in `slots`.
    pub fn clear_range(&mut self, slots: Range<usize>) {
        for slot in slots {
            self.clear(slot);
        }
    }
}

impl Clone for Clipboards {
    /// With the room it has, so that saving over the copy allocates nothing.
    fn clone(&self) -> Self {
        let mut slots = Vec::with_capacity(self.slots.capacity());
        slots.extend_from_slice(&self.slots);
        Self { kept: self.kept, slots }
    }

    fn clone_from(&mut self, source: &Self) {
        self.kept = source.kept;
        self.slots.clone_from(&source.slots);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(clipboard: &Clipboard) -> Vec<String> {
        clipboard
            .lines()
            .map(|line| String::from_utf8_lossy(line).into_owned())
            .collect()
    }

    fn write(clipboard: &mut Clipboard, text: &str) {
        text.bytes().for_each(|byte| clipboard.push(byte));
    }

    #[test]
    fn line_breaks_start_new_lines_and_the_oldest_goes() {
        let mut clipboard = Clipboard::EMPTY;
        write(&mut clipboard, "Life 1000");
        write(&mut clipboard, ", power 0");
        assert_eq!(lines(&clipboard), ["Life 1000, power 0"], "it goes on where it ended");
        write(&mut clipboard, "\nsecond");
        assert_eq!(lines(&clipboard), ["Life 1000, power 0", "second"]);
        write(&mut clipboard, "\nthird");
        assert_eq!(lines(&clipboard), ["second", "third"], "the oldest went");
        write(&mut clipboard, "\nfourth\nfifth");
        assert_eq!(lines(&clipboard), ["fourth", "fifth"]);
    }

    #[test]
    fn text_past_a_line_goes_on_in_a_new_line_and_a_letter_is_never_split() {
        let mut clipboard = Clipboard::EMPTY;
        let long = "x".repeat(CLIPBOARD_LINE_ROOM + 5);
        write(&mut clipboard, &long);
        assert_eq!(lines(&clipboard), [&long[..CLIPBOARD_LINE_ROOM], "xxxxx"]);

        clipboard.clear();
        let almost_full = "y".repeat(CLIPBOARD_LINE_ROOM - 1);
        write(&mut clipboard, &almost_full);
        write(&mut clipboard, "é!");
        assert_eq!(
            lines(&clipboard),
            [almost_full.as_str(), "é!"],
            "two bytes don't fit in one"
        );

        clipboard.clear();
        let three_lines = "z".repeat(2 * CLIPBOARD_LINE_ROOM + 1);
        write(&mut clipboard, &three_lines);
        assert_eq!(
            lines(&clipboard),
            [&three_lines[..CLIPBOARD_LINE_ROOM], "z"],
            "a wrapped line counts as a line kept"
        );
    }

    #[test]
    fn a_tab_moves_on_to_the_next_stop_and_wraps_whole() {
        let mut clipboard = Clipboard::EMPTY;
        write(&mut clipboard, "ab\tc\td");
        assert_eq!(lines(&clipboard), ["ab  c   d"]);
        clipboard.clear();
        write(&mut clipboard, "é\tx");
        assert_eq!(lines(&clipboard), ["é   x"], "a letter is a column, whatever its bytes");
        clipboard.clear();
        let almost_full = "w".repeat(CLIPBOARD_LINE_ROOM - 2);
        write(&mut clipboard, &almost_full);
        write(&mut clipboard, "é\tv");
        assert_eq!(
            lines(&clipboard),
            [format!("{almost_full}é"), "    v".to_owned()],
            "the tab's spaces don't fit after the letter's two bytes"
        );
    }

    #[test]
    fn an_ending_line_break_leaves_an_empty_line_that_shows_and_counts() {
        let mut clipboard = Clipboard::EMPTY;
        assert!(clipboard.is_empty());
        write(&mut clipboard, "first\n");
        assert_eq!(lines(&clipboard), ["first", ""]);
        assert!(!clipboard.is_empty());
        write(&mut clipboard, "second");
        assert_eq!(lines(&clipboard), ["first", "second"]);
        write(&mut clipboard, "\n\n");
        assert_eq!(lines(&clipboard), ["", ""], "two empty lines push out the rest");

        clipboard.clear();
        write(&mut clipboard, "\n");
        assert_eq!(
            lines(&clipboard),
            ["", ""],
            "a line break on an empty clipboard leaves two lines"
        );

        clipboard.clear();
        assert!(clipboard.is_empty());
        assert!(lines(&clipboard).is_empty());
        assert_eq!(clipboard, Clipboard::EMPTY, "as it was made");
    }

    #[test]
    fn clipboards_are_kept_only_when_allowed_and_saved_without_allocating() {
        let mut not_kept = Clipboards::new(false, 4);
        assert!(not_kept.writable(1).is_none());
        let mut kept = Clipboards::new(true, 4);
        kept.writable(2).unwrap().push(b'x');
        assert_eq!(kept.of(2).lines().next(), Some(&b"x"[..]));
        assert!(kept.of(0).is_empty() && kept.of(3).is_empty());
        let mut saved = kept.clone();
        kept.writable(3).unwrap().push(b'y');
        let room = saved.slots.as_ptr();
        saved.clone_from(&kept);
        assert_eq!(saved, kept);
        assert_eq!(saved.slots.as_ptr(), room, "saved over its own room");
        kept.clear_range(0..4);
        assert!(kept.of(2).is_empty() && kept.of(3).is_empty());
    }
}
