//! The title menu: its items, where they are drawn, and how many show at
//! once.

use mugen_fonts::FontSelection;
use mugen_geometry::{IVec2, Size, Vec2};
use mugen_text::{FromValue, TextSection, ValueList, ValueSource};

use crate::BoxCursor;

/// Where the first item is anchored when `menu.pos` is missing.
const DEFAULT_MENU_POSITION: IVec2 = IVec2::new(159, 158);
/// `menu.item.spacing` when missing.
const DEFAULT_ITEM_SPACING: IVec2 = IVec2::new(0, 13);
/// `menu.window.visibleitems` when missing.
const DEFAULT_VISIBLE_ITEMS: i32 = 5;
/// What an item name writes for a line break: a backslash and an `n`, quoted or not.
const WRITTEN_LINE_BREAK: &str = "\\n";

/// The items of the title menu, in their fixed order.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MainMenuOption {
    Arcade,
    Versus,
    TeamArcade,
    TeamVersus,
    TeamCoop,
    Survival,
    SurvivalCoop,
    Training,
    Watch,
    /// Not an item of 1.1's: playing against someone on another machine. The game hides it
    /// where online play isn't offered.
    Online,
    Options,
    Exit,
}

impl MainMenuOption {
    pub const ALL: [MainMenuOption; 12] = [
        MainMenuOption::Arcade,
        MainMenuOption::Versus,
        MainMenuOption::TeamArcade,
        MainMenuOption::TeamVersus,
        MainMenuOption::TeamCoop,
        MainMenuOption::Survival,
        MainMenuOption::SurvivalCoop,
        MainMenuOption::Training,
        MainMenuOption::Watch,
        MainMenuOption::Online,
        MainMenuOption::Options,
        MainMenuOption::Exit,
    ];

    /// The end of its `menu.itemname.` key.
    pub fn key(self) -> &'static str {
        match self {
            MainMenuOption::Arcade => "arcade",
            MainMenuOption::Versus => "versus",
            MainMenuOption::TeamArcade => "teamarcade",
            MainMenuOption::TeamVersus => "teamversus",
            MainMenuOption::TeamCoop => "teamcoop",
            MainMenuOption::Survival => "survival",
            MainMenuOption::SurvivalCoop => "survivalcoop",
            MainMenuOption::Training => "training",
            MainMenuOption::Watch => "watch",
            MainMenuOption::Online => "online",
            MainMenuOption::Options => "options",
            MainMenuOption::Exit => "exit",
        }
    }

    /// The name shown when the motif gives none. Follows Ikemen-GO's defaults, the stock motif's
    /// names. Online, which Ikemen-GO's title doesn't have, is named the same way: our own rule.
    pub fn default_name(self) -> &'static str {
        match self {
            MainMenuOption::Arcade => "ARCADE",
            MainMenuOption::Versus => "VS MODE",
            MainMenuOption::TeamArcade => "TEAM ARCADE",
            MainMenuOption::TeamVersus => "TEAM VS",
            MainMenuOption::TeamCoop => "TEAM CO-OP",
            MainMenuOption::Survival => "SURVIVAL",
            MainMenuOption::SurvivalCoop => "SURVIVAL CO-OP",
            MainMenuOption::Training => "TRAINING",
            MainMenuOption::Watch => "WATCH",
            MainMenuOption::Online => "ONLINE",
            MainMenuOption::Options => "OPTIONS",
            MainMenuOption::Exit => "EXIT",
        }
    }
}

/// A shown menu item.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MenuItem {
    pub kind: MainMenuOption,
    pub name: String,
}

impl MenuItem {
    /// The item named by `menu.itemname.<key>`, or by its default name when
    /// the key is missing. An empty name hides the item, so it is absent.
    ///
    /// Follows Ikemen-GO: the name is taken whole, without its quotes, and a backslash followed
    /// by `n` breaks its line, whether it is quoted or not; any other backslash stays as written.
    fn from_section(section: &TextSection, kind: MainMenuOption) -> Option<Self> {
        let key = format!("menu.itemname.{}", kind.key());
        let name = match section.raw(&key) {
            None => kind.default_name().to_string(),
            Some(written) if written.trim().is_empty() => return None,
            Some(written) => written.replace(WRITTEN_LINE_BREAK, "\n"),
        };
        Some(Self { kind, name })
    }
}

/// Extra space shown above the first visible item and below the last, in
/// motif pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MenuMargins {
    pub top: i32,
    pub bottom: i32,
}

impl MenuMargins {
    /// The margins when `menu.window.margins.y` is missing.
    pub const DEFAULT: MenuMargins = MenuMargins { top: 12, bottom: 8 };
}

/// `top, bottom`.
impl FromValue for MenuMargins {
    fn from_value(value: &str) -> Option<Self> {
        Some(Self::from_value_or(value, Self::DEFAULT))
    }

    fn from_value_or(value: &str, default: Self) -> Self {
        let list = ValueList::new(value);
        match (list.integer(0), list.integer(1)) {
            (Some(top), Some(bottom)) => Self { top, bottom },
            partial => partial_margins(partial, default),
        }
    }
}

/// `menu.window.margins.y` written with a part missing (`partial`, by place).
///
/// Follows Ikemen-GO: a value that gives only some of its parts replaces the whole pair, its
/// missing parts 0, so `3` is a top margin of 3 and none at the bottom. A value that gives no
/// part, such as a blank one, is no value: the default stays.
fn partial_margins(partial: (Option<i32>, Option<i32>), default: MenuMargins) -> MenuMargins {
    match partial {
        (None, None) => default,
        (top, bottom) => MenuMargins {
            top: top.unwrap_or(0),
            bottom: bottom.unwrap_or(0),
        },
    }
}

/// The rows the menu may be drawn in, in motif pixels: from `top`, included, to `bottom`, left
/// out, as a clipping rectangle's edges are.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MenuWindow {
    pub top: f32,
    pub bottom: f32,
}

/// A chosen menu item and the player (0 or 1) who chose it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MenuChoice {
    pub item: MainMenuOption,
    pub player: usize,
}

/// The menu of `[Title Info]`.
#[derive(Clone, PartialEq, Debug)]
pub struct MenuDefinition {
    /// Where the first item's text is anchored: its alignment point and
    /// bottom row.
    pub position: Vec2,
    pub item_font: FontSelection,
    pub active_item_font: FontSelection,
    /// The second part of `menu.item.spacing`: how far down each item is from the one before, in
    /// motif pixels, and how far one row of scrolling moves.
    pub spacing: i32,
    /// The first part of `menu.item.spacing`: how far across each item is from the one before, in
    /// motif pixels. Follows Ikemen-GO, which places items along both.
    pub spacing_across: i32,
    /// Shown items only, in menu order.
    pub items: Vec<MenuItem>,
    /// Extra space shown above the first visible item and below the last.
    pub window_margins: MenuMargins,
    /// How many items show at once, one at least. Follows Ikemen-GO: a count under one shows
    /// them all.
    pub visible_items: i32,
    pub box_cursor: Option<BoxCursor>,
    /// How tall the motif's screen is, in motif pixels: the menu's window without margins.
    pub screen_height: f32,
}

impl MenuDefinition {
    /// The rows the menu may be drawn in, as top and bottom, in motif pixels.
    ///
    /// Follows Ikemen-GO: from the top margin above the first item's row, no higher than the
    /// screen's top, to the bottom margin below the last visible row. Without either margin the
    /// menu isn't clipped: the window is the whole screen.
    pub fn window(&self) -> MenuWindow {
        if self.window_margins.top == 0 && self.window_margins.bottom == 0 {
            return MenuWindow {
                top: 0.0,
                bottom: self.screen_height,
            };
        }
        let last_row = (self.visible_items - 1) * self.spacing;
        MenuWindow {
            top: (self.position.y - self.window_margins.top as f32).max(0.0),
            bottom: self.position.y + (last_row + self.window_margins.bottom) as f32,
        }
    }

    /// Where item `index` is anchored before any scrolling, in motif
    /// pixels: the menu's position, moved by the item spacing once for each item before it, down
    /// and across. Follows Ikemen-GO.
    pub fn item_position(&self, index: usize) -> Vec2 {
        let steps = index as f32;
        self.position + Vec2::new(self.spacing_across as f32, self.spacing as f32) * steps
    }

    /// Reads the `menu.` keys of `[Title Info]`, for a motif whose screen is `local_size` big.
    /// Missing keys, and parts missing from a value, take their defaults.
    pub fn from_section(section: &TextSection, local_size: Size) -> Self {
        let position: IVec2 = section.get_or("menu.pos", DEFAULT_MENU_POSITION);
        let spacing: IVec2 = section.get_or("menu.item.spacing", DEFAULT_ITEM_SPACING);
        let items: Vec<MenuItem> = MainMenuOption::ALL
            .iter()
            .filter_map(|&kind| MenuItem::from_section(section, kind))
            .collect();
        let visible_items = section
            .integer("menu.window.visibleitems")
            .unwrap_or(DEFAULT_VISIBLE_ITEMS);
        Self {
            position: position.as_vec2(),
            item_font: section.get_or_default("menu.item.font"),
            active_item_font: section.get_or_default("menu.item.active.font"),
            spacing: spacing.y,
            spacing_across: spacing.x,
            window_margins: section.get_or("menu.window.margins.y", MenuMargins::DEFAULT),
            visible_items: if visible_items > 0 {
                visible_items
            } else {
                (items.len() as i32).max(1)
            },
            items,
            box_cursor: section
                .get_or("menu.boxcursor.visible", true)
                .then(|| section.get_or("menu.boxcursor.coords", BoxCursor::DEFAULT)),
            screen_height: local_size.height as f32,
        }
    }
}
