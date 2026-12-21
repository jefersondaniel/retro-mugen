//! [`ActionProblem`]: a box list of an action that isn't written as its header says, and
//! what was read of it instead.

use std::fmt;

/// What is wrong with a box list, or with one of its lines.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BoxListProblem {
    /// The list ended before its count: the next line isn't a box line, and is read as what
    /// it is. The element after it gets the boxes the list has.
    ShortList { counted: usize, read: usize },
    /// The header's count isn't a number of boxes (`Clsn2: -3`): the list takes every box line
    /// that follows it.
    UnreadableCount,
    /// A box line whose numbers aren't four integers after `=`. It is left out, and counts as
    /// one of its list's lines.
    MalformedBox,
    /// A box line past its list's count, or with no list. It is left out.
    BoxOutsideList,
}

/// A problem in an action's box lists, at the line of the file where it is: the header's for
/// a list, the box line's for a line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ActionProblem {
    /// The action's number.
    pub action: i32,
    /// 1-based line number in the file.
    pub line: u32,
    pub problem: BoxListProblem,
}

impl fmt::Display for ActionProblem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "action {}, line {}: ", self.action, self.line)?;
        match self.problem {
            BoxListProblem::ShortList { counted, read } => {
                write!(formatter, "a box list counts {counted} lines and ends after {read}")
            }
            BoxListProblem::UnreadableCount => {
                write!(formatter, "a box count isn't a number; the box lines after it are read")
            }
            BoxListProblem::MalformedBox => write!(formatter, "a box line without four numbers is left out"),
            BoxListProblem::BoxOutsideList => write!(formatter, "a box line beyond any list's count is left out"),
        }
    }
}
