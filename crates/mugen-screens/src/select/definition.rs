//! [`SelectScreenDefinition`]: the `[Select Info]` section of a motif.

use mugen_animations::Flip;
use mugen_elements::{ElementDefinition, ElementType};
use mugen_fonts::FontSelection;
use mugen_geometry::Vec2;
use mugen_sounds::SoundId;
use mugen_sprites::SpriteId;
use mugen_text::{TextFile, TextSection, ValueSource};

use crate::{CellPosition, TeamMenuDefinition};

/// The sprite a small portrait shows when the motif names none.
pub const SMALL_PORTRAIT: SpriteId = SpriteId::new(9000, 0);
/// The sprite a large portrait shows when the motif names none.
pub const LARGE_PORTRAIT: SpriteId = SpriteId::new(9000, 1);

/// The key after a portrait's prefix that says which way it faces.
const FACING_KEY: &str = "facing";
/// `random.move.snd.cancel` when it isn't given, and the value that leaves random sounds to
/// play over each other.
const RANDOM_SOUNDS_OVERLAP: i32 = 0;
/// Values used when `[Select Info]` omits a key: Ikemen-GO's defaults, which are the stock
/// motif's values but for `title.offset`, whose y Ikemen-GO puts at 19 where the stock motif
/// writes 13.
const DEFAULT_ROWS: u32 = 2;
const DEFAULT_COLUMNS: u32 = 5;
const DEFAULT_POSITION: Vec2 = Vec2::new(90.0, 170.0);
const DEFAULT_CELL_SIZE: Vec2 = Vec2::new(27.0, 27.0);
const DEFAULT_CELL_SPACING: f32 = 2.0;
const DEFAULT_P2_START_CELL: CellPosition = CellPosition { row: 0, column: 4 };
const DEFAULT_P2_CURSOR_BLINK: bool = true;
const DEFAULT_TEAM_MENU_WRAPPING: bool = true;
const DEFAULT_TITLE_OFFSET: Vec2 = Vec2::new(159.0, 19.0);
/// `fadein.time` and `fadeout.time` when they aren't given: Ikemen-GO's, the stock motif's.
const DEFAULT_FADE_TIME: u32 = 10;
/// A fade of no ticks: none.
const NO_FADE: u32 = 0;
/// `cell.random.switchtime` when it isn't given.
const DEFAULT_RANDOM_SWITCH_TIME: u32 = 4;
/// `pN.name.spacing` when it isn't given, on the select screen.
const DEFAULT_NAME_SPACING: Vec2 = Vec2::new(0.0, 14.0);

/// One player's part of `[Select Info]`.
#[derive(Clone, PartialEq, Debug)]
pub struct PlayerSelectDefinition {
    pub start_cell: CellPosition,
    pub cursor_active: ElementDefinition,
    pub cursor_done: ElementDefinition,
    pub cursor_move_sound: Option<SoundId>,
    pub cursor_done_sound: Option<SoundId>,
    pub random_move_sound: Option<SoundId>,
    /// The large portrait. Its sprite, [`LARGE_PORTRAIT`] unless it names one, is the character's:
    /// see [`crate::PortraitSprites`].
    pub face: ElementDefinition,
    /// Shown in place of the large portrait until it arrives.
    pub face_loading: ElementDefinition,
    /// Where the name under the first box is: each next box's goes `name_spacing` further.
    pub name_offset: Vec2,
    pub name_font: FontSelection,
    pub name_spacing: Vec2,
    /// The team menu drawn with this player's layout.
    pub team_menu: TeamMenuDefinition,
}

impl PlayerSelectDefinition {
    /// Where the name under the side's box at `index` is: its first pick's, its second's...
    pub fn name_position(&self, index: usize) -> Vec2 {
        self.name_offset + self.name_spacing * index as f32
    }
}

/// `[Select Info]`.
#[derive(Clone, PartialEq, Debug)]
pub struct SelectScreenDefinition {
    pub fade_in_time: u32,
    pub fade_out_time: u32,
    pub rows: usize,
    pub columns: usize,
    pub wrapping: bool,
    /// The top left of the first cell.
    pub position: Vec2,
    pub show_empty_boxes: bool,
    pub move_over_empty_boxes: bool,
    pub cell_size: Vec2,
    pub cell_spacing: f32,
    pub cell_background: ElementDefinition,
    pub cell_random: ElementDefinition,
    pub random_switch_time: u32,
    /// `random.move.snd.cancel`: whether a random move sound cancels itself when played
    /// repeatedly: see [`SelectScreenEvent::RestartSound`](crate::SelectScreenEvent::RestartSound).
    pub random_move_sound_cancels: bool,
    /// `p2.cursor.blink`: whether the second side's active cursor blinks while it shares a cell
    /// with the first side's, which stays shown.
    pub cursors_blink_when_shared: bool,
    pub players: [PlayerSelectDefinition; 2],
    /// `teammenu.move.wrapping`: up from a team menu's first item goes to its last.
    pub team_menu_wrapping: bool,
    pub stage_move_sound: Option<SoundId>,
    pub stage_done_sound: Option<SoundId>,
    /// `cancel.snd`: plays as Esc, or a pad's East, leaves the screen for the title.
    pub cancel_sound: Option<SoundId>,
    /// The small portrait. Its sprite, [`SMALL_PORTRAIT`] unless it names one, is the character's:
    /// see [`crate::PortraitSprites`].
    pub portrait: ElementDefinition,
    /// Shown in place of a small portrait until it arrives.
    pub portrait_loading: ElementDefinition,
    pub title_offset: Vec2,
    pub title_font: FontSelection,
    pub stage_position: Vec2,
    pub stage_active_font: FontSelection,
    pub stage_active_second_font: FontSelection,
    pub stage_done_font: FontSelection,
}

impl SelectScreenDefinition {
    /// Reads `[Select Info]`, or `[<language>.Select Info]` when it exists.
    pub fn from_text(text: &TextFile, language: &str) -> Self {
        let section = text.localized_section_or_empty("Select Info", language);
        let font = |key: &str| section.get_or_default::<FontSelection>(key);
        Self {
            fade_in_time: read_fade_time(section.integer("fadein.time")),
            fade_out_time: read_fade_time(section.integer("fadeout.time")),
            rows: section.get_or::<u32>("rows", DEFAULT_ROWS) as usize,
            columns: section.get_or::<u32>("columns", DEFAULT_COLUMNS) as usize,
            wrapping: section.get_or_default("wrapping"),
            position: section.get_or("pos", DEFAULT_POSITION),
            show_empty_boxes: section.get_or_default("showemptyboxes"),
            move_over_empty_boxes: section.get_or_default("moveoveremptyboxes"),
            cell_size: section.get_or("cell.size", DEFAULT_CELL_SIZE),
            cell_spacing: section.float("cell.spacing").unwrap_or(DEFAULT_CELL_SPACING),
            cell_background: ElementDefinition::from_section(section, "cell.bg"),
            cell_random: ElementDefinition::from_section(section, "cell.random"),
            random_switch_time: section
                .get_or("cell.random.switchtime", DEFAULT_RANDOM_SWITCH_TIME)
                .max(1),
            // An integer: 0.5 is 0.
            random_move_sound_cancels: section.get_or("random.move.snd.cancel", RANDOM_SOUNDS_OVERLAP)
                != RANDOM_SOUNDS_OVERLAP,
            cursors_blink_when_shared: section.get_or("p2.cursor.blink", DEFAULT_P2_CURSOR_BLINK),
            players: [read_player(section, "p1", false), read_player(section, "p2", true)],
            team_menu_wrapping: section.get_or("teammenu.move.wrapping", DEFAULT_TEAM_MENU_WRAPPING),
            stage_move_sound: read_sound(section, "stage.move.snd"),
            stage_done_sound: read_sound(section, "stage.done.snd"),
            cancel_sound: read_sound(section, "cancel.snd"),
            portrait: read_portrait(section, "portrait", SMALL_PORTRAIT, false),
            portrait_loading: ElementDefinition::from_section(section, "portrait.loading"),
            title_offset: section.get_or("title.offset", DEFAULT_TITLE_OFFSET),
            title_font: font("title.font"),
            stage_position: section.get_or("stage.pos", Vec2::ZERO),
            stage_active_font: font("stage.active.font"),
            stage_active_second_font: font("stage.active2.font"),
            stage_done_font: font("stage.done.font"),
        }
    }

    /// The fonts the screen draws with.
    pub fn fonts(&self) -> impl Iterator<Item = FontSelection> + '_ {
        let elements = [&self.cell_background, &self.cell_random, &self.portrait_loading]
            .into_iter()
            .chain(
                self.players
                    .iter()
                    .flat_map(|player| [&player.cursor_active, &player.cursor_done, &player.face_loading]),
            )
            .filter_map(ElementDefinition::font);
        let named = [
            self.title_font,
            self.stage_active_font,
            self.stage_active_second_font,
            self.stage_done_font,
            self.players[0].name_font,
            self.players[1].name_font,
        ];
        let team_menus = self.players.iter().flat_map(|player| player.team_menu.fonts());
        elements.chain(named).chain(team_menus)
    }

    /// The top left of a cell, in motif pixels.
    pub fn cell_position(&self, cell: CellPosition) -> Vec2 {
        self.position
            + Vec2::new(
                cell.column as f32 * (self.cell_size.x + self.cell_spacing),
                cell.row as f32 * (self.cell_size.y + self.cell_spacing),
            )
    }
}

/// `fadein.time` or `fadeout.time` as written, `None` when missing: [`DEFAULT_FADE_TIME`] when
/// missing, as written otherwise, and no fade for 0 or less. Follows Ikemen-GO, where a written 0
/// is no fade; our own rule that a negative time is none either.
fn read_fade_time(written: Option<i32>) -> u32 {
    match written {
        None => DEFAULT_FADE_TIME,
        Some(ticks) => u32::try_from(ticks).unwrap_or(NO_FADE),
    }
}

fn read_player(section: &TextSection, player: &str, is_second: bool) -> PlayerSelectDefinition {
    let key = |suffix: &str| format!("{player}.{suffix}");
    PlayerSelectDefinition {
        start_cell: if is_second {
            section.get_or(&key("cursor.startcell"), DEFAULT_P2_START_CELL)
        } else {
            section.get_or_default(&key("cursor.startcell"))
        },
        cursor_active: ElementDefinition::from_section(section, &key("cursor.active")),
        cursor_done: ElementDefinition::from_section(section, &key("cursor.done")),
        cursor_move_sound: read_sound(section, &key("cursor.move.snd")),
        cursor_done_sound: read_sound(section, &key("cursor.done.snd")),
        random_move_sound: read_sound(section, &key("random.move.snd")),
        face: read_portrait(section, &key("face"), LARGE_PORTRAIT, is_second),
        face_loading: ElementDefinition::from_section(section, &key("face.loading")),
        name_offset: section.get_or(&key("name.offset"), Vec2::ZERO),
        name_font: section.get_or_default(&key("name.font")),
        name_spacing: section.get_or(&key("name.spacing"), DEFAULT_NAME_SPACING),
        team_menu: TeamMenuDefinition::from_section(section, &key("teammenu")),
    }
}

/// A portrait element. With nothing saying what it draws, it draws `sprite`. The second player's
/// faces the other way unless the motif gives its `facing`, as Ikemen-GO's default
/// `p2.face.facing = -1` has it.
pub(crate) fn read_portrait(
    section: &TextSection,
    prefix: &str,
    sprite: SpriteId,
    is_second: bool,
) -> ElementDefinition {
    let mut element = ElementDefinition::from_section(section, prefix);
    if !element.draws_something() {
        element.element_type = ElementType::Static(sprite);
    }
    if is_second && !section.has(&format!("{prefix}.{FACING_KEY}")) {
        element.flip = Flip {
            horizontal: true,
            ..element.flip
        };
    }
    element
}

/// `group, number`. A negative group means no sound.
pub(crate) fn read_sound(section: &TextSection, key: &str) -> Option<SoundId> {
    section.get::<SoundId>(key).filter(|sound| sound.group >= 0)
}
