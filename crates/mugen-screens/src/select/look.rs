//! What the select screen shows, for presentation to compare from one frame to the
//! next.

use mugen_animations::{AnimationFile, AnimationFrame};
use mugen_geometry::Vec2;
use mugen_sprites::Color;

use crate::select::state::BLINKING_SIDE;
use crate::{
    PlayerSelectDefinition, ScreenFade, SelectCell, SelectData, SelectScreenDefinition, SelectScreenState, StageChoice,
    TeamItemFont, TeamMenuFrames, TeamMenuLook,
};

/// How many ticks the stage text shows in each of its two active fonts, in turn, while the stage
/// is chosen: Ikemen-GO's default for its own `stage.active.switchtime`, which counts one tick
/// fewer than this.
const STAGE_FONT_TICKS: u32 = 3;
/// How many ticks a team menu's highlighted item shows in each of its two fonts, in turn:
/// Ikemen-GO's default for its own `pN.teammenu.item.active.switchtime`, which counts one tick
/// fewer than this.
const TEAM_ITEM_FONT_TICKS: u32 = 3;

/// What a side's cursor shows, or one of its done boxes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CursorLook {
    /// In motif pixels.
    pub position: Vec2,
    /// Whether it is a done box: it shows the `done` element then.
    pub done: bool,
    /// Off when no one picks for the side, or while it blinks out on a shared cell.
    pub visible: bool,
    /// The frame of the element it shows, when that is an animation.
    pub frame: Option<AnimationFrame>,
    /// The side whose `cursor.active` or `cursor.done` it shows: its own side's, whoever picks
    /// for it, but for a co-op partner, which shows the cursor of the person who picks it. See
    /// [`SelectScreenState::box_layout_side`].
    pub layout_side: usize,
}

/// The frames of the elements every cell shows, `None` for one that isn't an animation.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CellFrames {
    /// `cell.bg`, on every cell.
    pub background: Option<AnimationFrame>,
    /// `cell.random`, on every random cell.
    pub random: Option<AnimationFrame>,
}

/// Which font the stage text shows in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StageFont {
    Active,
    ActiveSecond,
    Done,
}

/// What the stage text shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StageLook {
    pub choice: StageChoice,
    pub font: StageFont,
}

impl SelectScreenState {
    pub fn fade(&self) -> ScreenFade {
        ScreenFade {
            level: self.shown_fade.level(),
            color: Color::BLACK,
        }
    }

    /// The cursor of `side`, while someone picks for it.
    pub fn cursor_look(
        &self,
        side: usize,
        definition: &SelectScreenDefinition,
        animations: &AnimationFile,
    ) -> CursorLook {
        let state = &self.players[side];
        let layout_side = self.box_layout_side(side, state.pick_count());
        let look: &PlayerSelectDefinition = &definition.players[layout_side];
        let cell_position = definition.cell_position(state.cursor.current_cell);
        CursorLook {
            position: state.cursor.position_or(cell_position),
            done: false,
            visible: self.cursor_visible(side),
            frame: look
                .cursor_active
                .animation_frame(animations, &self.players[layout_side].active_cursor),
            layout_side,
        }
    }

    /// The done box of `side`'s pick at `index`, on the cell it was picked on, if it has picked
    /// that many. A side no one chooses shows none.
    pub fn done_box_look(
        &self,
        side: usize,
        index: usize,
        definition: &SelectScreenDefinition,
        animations: &AnimationFile,
    ) -> Option<CursorLook> {
        self.mode.chooser(side)?;
        let pick = self.players[side].picks().nth(index)?;
        let layout_side = self.box_layout_side(side, index);
        Some(CursorLook {
            position: definition.cell_position(pick.cell),
            done: true,
            visible: true,
            frame: definition.players[layout_side]
                .cursor_done
                .animation_frame(animations, &self.players[layout_side].done_cursor),
            layout_side,
        })
    }

    /// Whether `side`'s cursor is drawn on the frame of this tick: while someone picks for its
    /// side, but for the second side's while it blinks out on a cell it shares with the first's
    /// (see [`SelectScreenState::update_shared_cursor_blink`]).
    pub(crate) fn cursor_visible(&self, side: usize) -> bool {
        self.shows_cursor(side) && !(side == BLINKING_SIDE && self.second_cursor_blinked_out)
    }

    /// What `side`'s team menu shows, while someone chooses its team, on the side's own layout.
    /// Its title is the enemy's on the computer's side, and in watch mode on the second side;
    /// else the side's own.
    pub fn team_menu_look(
        &self,
        side: usize,
        definition: &SelectScreenDefinition,
        animations: &AnimationFile,
    ) -> Option<TeamMenuLook> {
        if !self.is_choosing_team_for(side) {
            return None;
        }
        let state = &self.players[side];
        Some(TeamMenuLook {
            title: self.mode.team_menu_title(side),
            menu: state.team_menu,
            // In turn, from the first tick the menu shows, as in Ikemen-GO.
            font: if shows_second_font(state.team_menu_shown_ticks, TEAM_ITEM_FONT_TICKS) {
                TeamItemFont::ActiveSecond
            } else {
                TeamItemFont::Active
            },
            frames: TeamMenuFrames::new(
                state
                    .team_menu_elements
                    .frames(definition.players[side].team_menu.elements(), animations),
            ),
        })
    }

    /// The frames every cell's `cell.bg` and every random cell's `cell.random` show.
    pub fn cell_frames(&self, definition: &SelectScreenDefinition, animations: &AnimationFile) -> CellFrames {
        CellFrames {
            background: definition
                .cell_background
                .animation_frame(animations, &self.cell_background),
            random: definition.cell_random.animation_frame(animations, &self.cell_random),
        }
    }

    /// The frame shown in place of each small portrait until it arrives.
    pub fn portrait_loading_frame(
        &self,
        definition: &SelectScreenDefinition,
        animations: &AnimationFile,
    ) -> Option<AnimationFrame> {
        definition
            .portrait_loading
            .animation_frame(animations, &self.portrait_loading)
    }

    /// The frame shown in place of a player's large portrait until it arrives.
    pub fn face_loading_frame(
        &self,
        player: usize,
        definition: &SelectScreenDefinition,
        animations: &AnimationFile,
    ) -> Option<AnimationFrame> {
        definition.players[player]
            .face_loading
            .animation_frame(animations, &self.players[player].face_loading)
    }

    /// What the stage text shows, `None` while it doesn't show: from once every side is done, when
    /// someone chooses the stage, as in Ikemen-GO. While it is chosen it shows in
    /// `stage.active.font` and `stage.active2.font` in turn, from the first tick it shows, then in
    /// `stage.done.font`.
    pub fn stage_look(&self) -> Option<StageLook> {
        if !self.stage_shown {
            return None;
        }
        let font = if self.stage.done {
            StageFont::Done
        } else if shows_second_font(self.stage_choosing_ticks, STAGE_FONT_TICKS) {
            StageFont::ActiveSecond
        } else {
            StageFont::Active
        };
        Some(StageLook {
            choice: self.stage.choice,
            font,
        })
    }

    /// The name under `side`'s box at `index`: each pick's, in order, then the cursor's while it
    /// picks. A random cell's is "Random" while the cursor is on it, and the character it gave once
    /// picked, as in Ikemen-GO.
    pub fn shown_name<'a>(&self, side: usize, index: usize, data: &'a SelectData) -> Option<&'a str> {
        self.mode.chooser(side)?;
        let state = &self.players[side];
        let picked = state.pick_count();
        if index < picked {
            let pick = state.picks().nth(index)?;
            return Some(data.characters[pick.character.reference.0].name.as_str());
        }
        if index > picked || !self.shows_cursor(side) {
            return None;
        }
        match data.cell(state.cursor.current_cell) {
            SelectCell::RandomSelect => Some(RANDOM_NAME),
            SelectCell::Character(character) => Some(data.characters[character.0].name.as_str()),
            SelectCell::Empty => None,
        }
    }
}

/// The name of a random cell.
const RANDOM_NAME: &str = "Random";

/// Whether a text shown for `shown_ticks` ticks, this one included, is in the second of the two
/// fonts it takes in turn, each for `ticks_each` ticks, the first font first.
fn shows_second_font(shown_ticks: u32, ticks_each: u32) -> bool {
    !(shown_ticks.saturating_sub(1) / ticks_each).is_multiple_of(2)
}
