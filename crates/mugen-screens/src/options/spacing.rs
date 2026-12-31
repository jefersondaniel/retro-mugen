//! [`MenuSpacing`]: how one of the options screen's menus spaces its box, rows and cursor bar,
//! as `[Option Info]` says.
//!
//! Every distance is in layout units: an eleventh of the options font's height, so a pixel of
//! a 320×240 screen for the stock font, and Ikemen-GO's numbers, written for its own font on
//! that screen, read about the same here. The keys use Ikemen-GO's names where it has one for
//! the same thing, with `menu.` for the pages and `keymenu.` for the key config; where it has
//! none, the key is our own, named in the same way. A key a motif doesn't write, or writes
//! with a value that can't be one, takes our own default, which leaves room around every text.

use mugen_geometry::IVec2;
use mugen_text::{TextSection, ValueSource};

use crate::options::key_config::KEY_CONFIG_ROW_SLOTS;
use crate::options::rows::OptionsPage;

/// The options screen's menus, each spaced on its own: the pages, and the key config.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OptionsMenu {
    Pages,
    KeyConfig,
}

/// How many slots a page is tall ([`OptionsPage::row_slots`]), and whether its first row holds the players' names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PageShape {
    pub row_slots: i32,
    pub player_names: bool,
}

/// Every page the pages' menu shows.
const PAGES: [OptionsPage; 5] = [
    OptionsPage::Main,
    OptionsPage::MainWithAdvanced,
    OptionsPage::Team,
    OptionsPage::Advanced,
    OptionsPage::Input,
];

/// The least width of a page's single column, from its labels' left end to its values' right
/// end: Ikemen-GO's `menu.item.value.offset`.
const PAGE_COLUMN_UNITS: i32 = 150;
/// The least width of each player's column on the key config: Ikemen-GO's
/// `keymenu.item.value.offset`.
pub(crate) const KEY_CONFIG_COLUMN_UNITS: i32 = 101;

impl OptionsMenu {
    /// The prefix of its keys in `[Option Info]`: Ikemen-GO's.
    pub fn prefix(self) -> &'static str {
        match self {
            OptionsMenu::Pages => "menu",
            OptionsMenu::KeyConfig => "keymenu",
        }
    }

    /// The shapes of the pages it shows; all of them share its spacing and its text's size.
    pub fn shapes(self) -> Vec<PageShape> {
        match self {
            OptionsMenu::Pages => PAGES
                .iter()
                .map(|&page| PageShape {
                    row_slots: page.row_slots(),
                    player_names: page.shows_player_names(),
                })
                .collect(),
            OptionsMenu::KeyConfig => vec![PageShape {
                row_slots: KEY_CONFIG_ROW_SLOTS,
                player_names: true,
            }],
        }
    }

    /// Where its values end across, from the row's position, when the motif doesn't say:
    /// Ikemen-GO's `item.value.offset`.
    pub(crate) fn default_column_units(self) -> i32 {
        match self {
            OptionsMenu::Pages => PAGE_COLUMN_UNITS,
            OptionsMenu::KeyConfig => KEY_CONFIG_COLUMN_UNITS,
        }
    }
}

/// The cursor bar around a row's text, from the row's position: its labels' left end and its
/// baseline. `left` and `top` are negative, left and above; `right` is from the labels' left
/// end too, with the column's values ending at the value offset, as Ikemen-GO's
/// `menu.boxcursor.coords` is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CursorBox {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// How far the bar reaches past a row's text on each side when the motif doesn't say.
/// Ikemen-GO's cursor reaches 5; ours a little more, so the text doesn't crowd the bar's ends.
pub(crate) const BAR_REACH_UNITS: i32 = 8;
/// The room inside the bar above a row's letters and below them when the motif doesn't say.
pub(crate) const BAR_PADDING_UNITS: i32 = 3;
/// The room between one row's bar and the next's when the motif doesn't say.
pub(crate) const ROW_GAP_UNITS: i32 = 2;
/// The room between the box's borders and its rows' bars when the motif doesn't say: across
/// and down.
const BOX_MARGINS: IVec2 = IVec2::new(6, 4);
/// How much farther the players' names are from the first row than one row is from the next,
/// when the motif doesn't say.
pub(crate) const PLAYER_NAME_GAP_UNITS: i32 = 4;
/// The room above the screen's own title and between it and the box when the motif doesn't
/// say.
const TITLE_MARGINS: IVec2 = IVec2::new(6, 6);

/// The farthest any distance a motif writes may reach, in layout units, either way: sixteen
/// times the width of the 320×240 screen they are written for. A distance beyond it is no
/// layout's and keeps its default. Our own rule.
const MAX_DISTANCE_UNITS: i32 = 16 * 320;

/// How a menu is spaced, in layout units, as `[Option Info]` says or our defaults.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MenuSpacing {
    /// `<menu>.item.spacing`: how far each row is from the one above it, across and down, from
    /// baseline to baseline; each row's cursor bar moves with it. `None`: straight down, as far
    /// as the bar is tall and the gap between rows. Ikemen-GO's key: its x moves each row
    /// across, a row further each time.
    pub item_spacing: Option<IVec2>,
    /// `<menu>.boxcursor.coords`: the cursor bar around a row, its corners included. `None`:
    /// the bar reaches [`BAR_REACH_UNITS`] past the text across, and [`BAR_PADDING_UNITS`]
    /// past its letters down. Ikemen-GO's key. Either way the bar holds the row's letters
    /// whole.
    pub cursor_box: Option<CursorBox>,
    /// `<menu>.item.value.offset`: where a row's value is written from the row's position, its
    /// right end across and its baseline down. `None`: at the right end of a column as wide as
    /// its widest row, on the row's baseline. Ikemen-GO's key, which places the values of the
    /// pages with a single column, as its menus have, and of the key config's columns; the
    /// input page's two columns are as wide as their rows, and their values move down by y.
    pub value_offset: Option<IVec2>,
    /// `<menu>.item.value.minoffset`: the least distance from a row's position to its value's
    /// right end when [`Self::value_offset`] doesn't say where the value is. Our own key; its
    /// default is Ikemen-GO's `item.value.offset`.
    pub least_value_offset: i32,
    /// `<menu>.boxbg.margins`: the room between the box's borders and its rows' bars, across
    /// and down. Our own key; Ikemen-GO's box ends at the cursor's reach.
    pub box_margins: IVec2,
    /// `<menu>.playerno.spacing`, its y: from the players' names' baseline to the first row's.
    /// `None`: a row's spacing and [`PLAYER_NAME_GAP_UNITS`]. Our own key, after
    /// `<menu>.item.spacing`.
    pub player_name_spacing: Option<i32>,
    /// `<menu>.title.margins`: the room above the screen's own title, which the box also keeps
    /// below it to the screen's bottom, and between the title and the box. Our own key. The box
    /// stays as low when the motif draws its own title.
    pub title_margins: IVec2,
}

impl MenuSpacing {
    /// What a motif that says nothing of `menu` gets.
    pub fn default_for(menu: OptionsMenu) -> Self {
        Self {
            item_spacing: None,
            cursor_box: None,
            value_offset: None,
            least_value_offset: menu.default_column_units(),
            box_margins: BOX_MARGINS,
            player_name_spacing: None,
            title_margins: TITLE_MARGINS,
        }
    }

    /// Reads `menu`'s keys from `[Option Info]`. Each key is read on its own, and keeps its
    /// default when it can't be what it says: a number missing or beyond
    /// [`MAX_DISTANCE_UNITS`], a room or a spacing down that is negative, a spacing down or an
    /// offset across that isn't positive, or a cursor box that doesn't hold its row's position.
    /// A missing x of a spacing or an offset, or y of an offset, is 0.
    pub fn from_section(section: &TextSection, menu: OptionsMenu) -> Self {
        let default = Self::default_for(menu);
        let key = |name: &str| format!("{}.{name}", menu.prefix());
        Self {
            item_spacing: pair(section, &key("item.spacing")).filter(|spacing| spacing.y > 0),
            cursor_box: cursor_box(section, &key("boxcursor.coords")),
            value_offset: pair(section, &key("item.value.offset")).filter(|offset| offset.x > 0),
            least_value_offset: section
                .list(&key("item.value.minoffset"))
                .and_then(|list| distance(list.integer(0)))
                .filter(|&offset| offset > 0)
                .unwrap_or(default.least_value_offset),
            box_margins: rooms(section, &key("boxbg.margins"), default.box_margins),
            player_name_spacing: pair(section, &key("playerno.spacing"))
                .map(|spacing| spacing.y)
                .filter(|&spacing| spacing > 0),
            title_margins: rooms(section, &key("title.margins"), default.title_margins),
        }
    }
}

/// `value` when it is a distance a layout can have.
fn distance(value: Option<i32>) -> Option<i32> {
    value.filter(|value| value.unsigned_abs() <= MAX_DISTANCE_UNITS.unsigned_abs())
}

/// `key`'s `x, y` pair, a missing x 0. `None` without a y, or with a part that isn't a
/// distance.
fn pair(section: &TextSection, key: &str) -> Option<IVec2> {
    let list = section.list(key)?;
    let x = match list.item(0) {
        Some(_) => distance(list.integer(0))?,
        None => 0,
    };
    Some(IVec2::new(x, distance(list.integer(1))?))
}

/// `key`'s two rooms, each part that is missing, not a distance or negative keeping
/// `default`'s.
fn rooms(section: &TextSection, key: &str, default: IVec2) -> IVec2 {
    let Some(list) = section.list(key) else {
        return default;
    };
    let part = |index: usize, default: i32| {
        distance(list.integer(index))
            .filter(|&value| value >= 0)
            .unwrap_or(default)
    };
    IVec2::new(part(0, default.x), part(1, default.y))
}

/// `key`'s four corners, when each is a distance and they hold the row's position: left and
/// top at or before it, right and bottom at or after it.
fn cursor_box(section: &TextSection, key: &str) -> Option<CursorBox> {
    let list = section.list(key)?;
    let corners = CursorBox {
        left: distance(list.integer(0))?,
        top: distance(list.integer(1))?,
        right: distance(list.integer(2))?,
        bottom: distance(list.integer(3))?,
    };
    (corners.left <= 0 && corners.top <= 0 && corners.right >= 0 && corners.bottom >= 0).then_some(corners)
}

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;

    fn read(source: &str, menu: OptionsMenu) -> MenuSpacing {
        let text = TextFile::parse(source);
        let section = text.localized_section_or_empty("Option Info", "en");
        MenuSpacing::from_section(section, menu)
    }

    #[test]
    fn unwritten_keys_take_the_defaults() {
        for menu in [OptionsMenu::Pages, OptionsMenu::KeyConfig] {
            assert_eq!(read("[Option Info]\n", menu), MenuSpacing::default_for(menu));
        }
        assert_eq!(MenuSpacing::default_for(OptionsMenu::Pages).least_value_offset, 150);
        assert_eq!(MenuSpacing::default_for(OptionsMenu::KeyConfig).least_value_offset, 101);
    }

    #[test]
    fn each_menu_reads_its_own_keys() {
        let source = "[Option Info]
menu.item.spacing = 2, 14
menu.boxcursor.coords = -5, -10, 154, 3
menu.item.value.offset = 160, 1
menu.item.value.minoffset = 120
menu.boxbg.margins = 3, 2
menu.playerno.spacing = 0, 20
menu.title.margins = 4, 5
keymenu.item.spacing = 0, 12
keymenu.boxcursor.coords = -5, -9, 106, 2
";
        let pages = read(source, OptionsMenu::Pages);
        assert_eq!(pages.item_spacing, Some(IVec2::new(2, 14)));
        assert_eq!(
            pages.cursor_box,
            Some(CursorBox {
                left: -5,
                top: -10,
                right: 154,
                bottom: 3
            })
        );
        assert_eq!(pages.value_offset, Some(IVec2::new(160, 1)));
        assert_eq!(pages.least_value_offset, 120);
        assert_eq!(pages.box_margins, IVec2::new(3, 2));
        assert_eq!(pages.player_name_spacing, Some(20));
        assert_eq!(pages.title_margins, IVec2::new(4, 5));
        let key_config = read(source, OptionsMenu::KeyConfig);
        assert_eq!(key_config.item_spacing, Some(IVec2::new(0, 12)));
        assert_eq!(key_config.cursor_box.map(|corners| corners.right), Some(106));
        assert_eq!(
            key_config.box_margins, BOX_MARGINS,
            "the pages' keys aren't the key config's"
        );
    }

    #[test]
    fn bad_values_keep_the_defaults() {
        let source = "[Option Info]
menu.item.spacing = 0, -3
menu.boxcursor.coords = -5, -10, 154
menu.item.value.offset = wide
menu.item.value.minoffset = 0
menu.boxbg.margins = -1, 7
menu.playerno.spacing = 14
menu.title.margins = , x
keymenu.boxcursor.coords = 5, -9, 106, 2
keymenu.item.value.offset = -3, 0
";
        let pages = read(source, OptionsMenu::Pages);
        let default = MenuSpacing::default_for(OptionsMenu::Pages);
        assert_eq!(pages.item_spacing, None, "a spacing down that isn't positive");
        assert_eq!(pages.cursor_box, None, "a corner missing");
        assert_eq!(pages.value_offset, None);
        assert_eq!(pages.least_value_offset, default.least_value_offset);
        assert_eq!(pages.box_margins, IVec2::new(BOX_MARGINS.x, 7), "each part on its own");
        assert_eq!(pages.player_name_spacing, None, "no y");
        assert_eq!(pages.title_margins, TITLE_MARGINS);
        let key_config = read(source, OptionsMenu::KeyConfig);
        assert_eq!(key_config.cursor_box, None, "a box right of the row's position");
        assert_eq!(key_config.value_offset, None, "a value left of the row's position");
    }

    /// The largest and smallest numbers a motif can write are no layout's distances: each
    /// keeps its default, so nothing measured from them overflows.
    #[test]
    fn numbers_at_the_ends_of_the_range_keep_the_defaults() {
        let (max, min) = (i32::MAX, i32::MIN);
        let source = format!(
            "[Option Info]
menu.item.spacing = {max}, 14
menu.boxcursor.coords = {min}, -10, 154, 3
menu.item.value.offset = {max}, 0
menu.item.value.minoffset = {max}
menu.boxbg.margins = {max}, 4
menu.playerno.spacing = 0, {max}
menu.title.margins = {max}, {max}
keymenu.item.spacing = 0, {max}
keymenu.boxcursor.coords = -5, {min}, 106, 2
keymenu.item.value.offset = 101, {min}
"
        );
        let default = MenuSpacing::default_for(OptionsMenu::Pages);
        assert_eq!(
            read(&source, OptionsMenu::Pages),
            MenuSpacing {
                box_margins: IVec2::new(BOX_MARGINS.x, 4),
                ..default
            }
        );
        let key_config = read(&source, OptionsMenu::KeyConfig);
        assert_eq!(key_config, MenuSpacing::default_for(OptionsMenu::KeyConfig));
        let edge = format!("[Option Info]\nmenu.boxbg.margins = {MAX_DISTANCE_UNITS}, 0\n");
        assert_eq!(
            read(&edge, OptionsMenu::Pages).box_margins.x,
            MAX_DISTANCE_UNITS,
            "the farthest is one"
        );
    }
}
