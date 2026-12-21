//! [`SelectMemory`]: what the select screen remembers from one visit to the next, until the title
//! is back.

use crate::select::random_pick::RandomPick;
use crate::{CellPosition, StageBag, StageReference, TeamChoice, MOST_TEAM_MEMBERS};

/// Where each side's cursors were and what its team menu chose, the last time each was
/// confirmed, the stage last chosen, and what random choices of characters and stages have still
/// to give. It is all forgotten at the title.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct SelectMemory {
    /// By side, then by the order a team picks: the cell the cursor was on as each character was
    /// picked.
    pub cells: [[Option<CellPosition>; MOST_TEAM_MEMBERS]; 2],
    /// By the side whose layout the menu is drawn with.
    pub team_menus: [Option<TeamChoice>; 2],
    /// By the side whose layout the menu is drawn with: Turns' value as its last confirmed menu
    /// left it, whichever item that menu chose.
    pub team_menu_turns: [Option<usize>; 2],
    /// The stage the last visit's stage cursor chose, none when it chose Random.
    pub stage: Option<StageReference>,
    /// What the stage cursor's Random draws from, so that the session's matches go through every
    /// offered stage before one comes again.
    pub stage_bag: StageBag,
    /// By side: what random choices of a character draw from, a person's random cell and the
    /// computer's random members alike, so that the session goes through every character before
    /// one comes again.
    pub(crate) random_picks: [RandomPick; 2],
}
