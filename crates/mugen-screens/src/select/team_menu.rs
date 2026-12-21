//! The team menu: where a side chooses Single, Simul or Turns and how many fight in turns,
//! before picking its characters.
//!
//! - [`TeamMenuDefinition`]: one layout side's `pN.teammenu.*` keys of `[Select Info]`.
//! - [`TeamMenuState`]: the item and value a menu is on.
//! - [`TeamChoice`]: what a confirmed menu chose, which the next menu on that layout side starts
//!   from until the title is back.

use mugen_animations::AnimationFrame;
use mugen_elements::ElementDefinition;
use mugen_fonts::FontSelection;
use mugen_geometry::Vec2;
use mugen_input::{PlayerButton, PlayerInput};
use mugen_sounds::SoundId;
use mugen_text::{TextSection, ValueSource};

use crate::select::definition::read_sound;
use crate::{TeamMode, FEWEST_TURNS_MEMBERS, MOST_TEAM_MEMBERS, SIMUL_MEMBERS};

/// The menu's items, top to bottom: every side that chooses its team chooses among all three, as
/// in Ikemen-GO's modes. A co-op mode's own side has no menu (`SelectMode::fixed_team`).
pub const TEAM_MENU_ITEMS: [TeamMode; 3] = [TeamMode::Single, TeamMode::Simul, TeamMode::Turns];
/// The layout of the first side, whose menu adds members to the right.
const FIRST_LAYOUT: usize = 0;

/// The name written for a team menu item. It isn't the motif's to change.
pub fn team_menu_item_name(mode: TeamMode) -> &'static str {
    match mode {
        TeamMode::Single => "Single",
        TeamMode::Simul => "Simul",
        TeamMode::Turns => "Turns",
    }
}

/// The fewest and most characters an item can pick, which its value goes between, and how many
/// value icons it shows: none for Single.
pub fn team_menu_item_values(mode: TeamMode) -> Option<std::ops::RangeInclusive<usize>> {
    match mode {
        TeamMode::Single => None,
        TeamMode::Simul => Some(SIMUL_MEMBERS..=SIMUL_MEMBERS),
        TeamMode::Turns => Some(FEWEST_TURNS_MEMBERS..=MOST_TEAM_MEMBERS),
    }
}

/// How many value icons `mode`'s item has places for: one per character it can pick, filled or
/// empty.
pub fn team_menu_value_places(mode: TeamMode) -> usize {
    team_menu_item_values(mode).map_or(0, |values| *values.end())
}

/// One layout side's team menu, from `pN.teammenu.*`.
#[derive(Clone, PartialEq, Debug)]
pub struct TeamMenuDefinition {
    /// Where the menu is: its background and title are drawn here.
    pub position: Vec2,
    pub background: ElementDefinition,
    /// The title over a menu the side chooses for itself.
    pub self_title: ElementDefinition,
    /// The title over a menu chosen for the side by someone else.
    pub enemy_title: ElementDefinition,
    pub move_sound: Option<SoundId>,
    pub value_sound: Option<SoundId>,
    pub done_sound: Option<SoundId>,
    /// From `position` to the first item.
    pub item_offset: Vec2,
    /// From one item to the next.
    pub item_spacing: Vec2,
    pub item_font: FontSelection,
    /// The highlighted item's name, which takes turns with `item_active_second_font`.
    pub item_active_font: FontSelection,
    pub item_active_second_font: FontSelection,
    /// Drawn at the highlighted item.
    pub item_cursor: ElementDefinition,
    /// One for each character an item picks, from its own position.
    pub value_icon: ElementDefinition,
    /// One for each character an item could pick and doesn't.
    pub value_empty_icon: ElementDefinition,
    /// From one value icon to the next.
    pub value_spacing: Vec2,
}

/// How many of a team menu's elements can play an animation.
pub const TEAM_MENU_ELEMENTS: usize = 6;

impl TeamMenuDefinition {
    /// The elements that can play an animation, in the order [`TeamMenuFrames::new`] takes
    /// their frames.
    pub fn elements(&self) -> [&ElementDefinition; TEAM_MENU_ELEMENTS] {
        [
            &self.background,
            &self.self_title,
            &self.enemy_title,
            &self.item_cursor,
            &self.value_icon,
            &self.value_empty_icon,
        ]
    }
}

/// The frame each team menu element shows, `None` for one that isn't an animation. Every
/// element's animation starts on the first tick it shows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TeamMenuFrames {
    pub background: Option<AnimationFrame>,
    pub self_title: Option<AnimationFrame>,
    pub enemy_title: Option<AnimationFrame>,
    pub item_cursor: Option<AnimationFrame>,
    pub value_icon: Option<AnimationFrame>,
    pub value_empty_icon: Option<AnimationFrame>,
}

impl TeamMenuFrames {
    /// From frames in the order of [`TeamMenuDefinition::elements`].
    pub fn new(frames: [Option<AnimationFrame>; TEAM_MENU_ELEMENTS]) -> Self {
        let [background, self_title, enemy_title, item_cursor, value_icon, value_empty_icon] = frames;
        Self {
            background,
            self_title,
            enemy_title,
            item_cursor,
            value_icon,
            value_empty_icon,
        }
    }
}

impl TeamMenuDefinition {
    /// Reads the keys under `prefix`, such as `p1.teammenu`.
    pub(crate) fn from_section(section: &TextSection, prefix: &str) -> Self {
        let key = |suffix: &str| format!("{prefix}.{suffix}");
        let element = |suffix: &str| ElementDefinition::from_section(section, &key(suffix));
        let font = |suffix: &str| section.get_or_default::<FontSelection>(&key(suffix));
        let place = |suffix: &str| section.get_or(&key(suffix), Vec2::ZERO);
        Self {
            position: place("pos"),
            background: element("bg"),
            self_title: element("selftitle"),
            enemy_title: element("enemytitle"),
            move_sound: read_sound(section, &key("move.snd")),
            value_sound: read_sound(section, &key("value.snd")),
            done_sound: read_sound(section, &key("done.snd")),
            item_offset: place("item.offset"),
            item_spacing: place("item.spacing"),
            item_font: font("item.font"),
            item_active_font: font("item.active.font"),
            item_active_second_font: font("item.active2.font"),
            item_cursor: element("item.cursor"),
            value_icon: element("value.icon"),
            value_empty_icon: element("value.empty.icon"),
            value_spacing: place("value.spacing"),
        }
    }

    /// Where the item at `index`, from the top, is drawn: its name, its cursor and its first
    /// value icon.
    pub fn item_position(&self, index: usize) -> Vec2 {
        self.position + self.item_offset + self.item_spacing * index as f32
    }

    /// Where an item's value icon at `index` is, from its first.
    pub fn value_icon_offset(&self, index: usize) -> Vec2 {
        self.value_spacing * index as f32
    }

    /// The fonts the menu draws with.
    pub(crate) fn fonts(&self) -> impl Iterator<Item = FontSelection> + '_ {
        let elements = [
            &self.background,
            &self.self_title,
            &self.enemy_title,
            &self.item_cursor,
            &self.value_icon,
            &self.value_empty_icon,
        ]
        .into_iter()
        .filter_map(ElementDefinition::font);
        elements.chain([self.item_font, self.item_active_font, self.item_active_second_font])
    }
}

/// What a confirmed team menu chose.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TeamChoice {
    pub mode: TeamMode,
    /// How many characters the team picks: 1 for Single, 2 for Simul, 2 to 4 for Turns.
    pub character_count: usize,
}

impl TeamChoice {
    /// One character alone: what a side without a team menu picks.
    pub const SINGLE: Self = Self {
        mode: TeamMode::Single,
        character_count: 1,
    };
}

/// Which way a menu's input moved it on a tick, which says which sound plays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TeamMenuMove {
    Stayed,
    /// Another item is highlighted.
    Item,
    /// The highlighted item's value changed, and the item didn't.
    Value,
}

/// Turns' value as a menu starts, from what its layout side's last confirmed menu chose: that
/// many when it chose Turns, else the fewest. The select screen gives the menu the value its side
/// last left whichever item was confirmed, with [`TeamMenuState::with_kept_turns_members`].
fn turns_members_at_start(remembered: Option<TeamChoice>) -> usize {
    match remembered {
        Some(TeamChoice {
            mode: TeamMode::Turns,
            character_count,
        }) => character_count,
        _ => FEWEST_TURNS_MEMBERS,
    }
}

/// A team menu as it runs: the highlighted item, and how many fight in turns.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TeamMenuState {
    /// The highlighted item.
    pub mode: TeamMode,
    /// Turns' value: how many members fight in turns.
    pub turns_members: usize,
}

impl TeamMenuState {
    /// A menu from what `remembered` chose when that layout side's last menu was confirmed, else on
    /// the mode's `first` item.
    pub(crate) fn new(remembered: Option<TeamChoice>, first: TeamMode) -> Self {
        Self {
            mode: remembered.map_or(first, |choice| choice.mode),
            turns_members: turns_members_at_start(remembered),
        }
    }

    /// The same menu with Turns' value at `kept`, what the side's last confirmed menu was left
    /// with, whichever item it confirmed, held between the fewest and the most members. Follows
    /// Ikemen-GO, which keeps the Turns count from one visit of a mode to the next and starts
    /// from the fewest when the mode is entered.
    pub(crate) fn with_kept_turns_members(mut self, kept: usize) -> Self {
        self.turns_members = kept.clamp(FEWEST_TURNS_MEMBERS, MOST_TEAM_MEMBERS);
        self
    }

    /// Whether an item shows an empty value icon now: Turns, with fewer members than it can have.
    pub fn shows_empty_value_icons(&self) -> bool {
        self.turns_members < MOST_TEAM_MEMBERS
    }

    /// How many characters `mode`'s item picks as the menu stands.
    pub fn value_of(&self, mode: TeamMode) -> usize {
        match mode {
            TeamMode::Single => 1,
            TeamMode::Simul => SIMUL_MEMBERS,
            TeamMode::Turns => self.turns_members,
        }
    }

    /// What confirming now chooses.
    pub fn choice(&self) -> TeamChoice {
        TeamChoice {
            mode: self.mode,
            character_count: self.value_of(self.mode),
        }
    }

    /// Follows the directions pressed. Up and down move between items, round the ends when
    /// `wrapping`; left and right change the value of an item that has a range, the way that
    /// adds icons outward from the screen's middle: right on the first side's layout, left on the
    /// second's. One action counts a tick, the first pressed of up, down, fewer and more, even
    /// when it moves nothing, as in Ikemen-GO.
    pub(crate) fn follow_input(&mut self, input: &PlayerInput, wrapping: bool, layout_side: usize) -> TeamMenuMove {
        if input.was_pressed(PlayerButton::Up) {
            return self.highlight(TEAM_MENU_ITEMS.iter().rev(), wrapping);
        }
        if input.was_pressed(PlayerButton::Down) {
            return self.highlight(TEAM_MENU_ITEMS.iter(), wrapping);
        }
        let (more, fewer) = if layout_side == FIRST_LAYOUT {
            (PlayerButton::Right, PlayerButton::Left)
        } else {
            (PlayerButton::Left, PlayerButton::Right)
        };
        let Some(values) = team_menu_item_values(self.mode) else {
            return TeamMenuMove::Stayed;
        };
        let value = self.value_of(self.mode);
        let changed = if input.was_pressed(fewer) {
            value.checked_sub(1).filter(|fewer| values.contains(fewer))
        } else if input.was_pressed(more) {
            Some(value + 1).filter(|more| values.contains(more))
        } else {
            None
        };
        match changed {
            Some(value) if self.mode == TeamMode::Turns => {
                self.turns_members = value;
                TeamMenuMove::Value
            }
            _ => TeamMenuMove::Stayed,
        }
    }

    /// Highlights the item after the highlighted one among `items`, every item in the order the
    /// highlight goes through them; after the last, the first when `wrapping`, else it stays.
    fn highlight<'a>(&mut self, items: impl Iterator<Item = &'a TeamMode> + Clone, wrapping: bool) -> TeamMenuMove {
        let after = items.clone().skip_while(|&&mode| mode != self.mode).nth(1);
        let first = items.clone().next().filter(|_| wrapping);
        match after.or(first) {
            Some(&mode) => {
                self.mode = mode;
                TeamMenuMove::Item
            }
            None => TeamMenuMove::Stayed,
        }
    }
}

/// Which font a team menu's highlighted item shows in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TeamItemFont {
    Active,
    ActiveSecond,
}

/// Which title a team menu shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TeamMenuTitle {
    /// The side chooses for itself.
    OwnTeam,
    /// Someone else chooses for the side.
    EnemyTeam,
}

/// What a side's team menu shows, while it is being chosen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TeamMenuLook {
    pub title: TeamMenuTitle,
    pub menu: TeamMenuState,
    pub font: TeamItemFont,
    pub frames: TeamMenuFrames,
}

#[cfg(test)]
mod tests {
    use mugen_input::{ButtonSet, TickInput};
    use mugen_text::TextFile;

    use super::*;

    fn press(button: PlayerButton) -> PlayerInput {
        let input = TickInput::default().next([ButtonSet::EMPTY.with(button), ButtonSet::EMPTY], false);
        input.players[0]
    }

    #[test]
    fn reads_both_layouts_of_the_stock_keys() {
        let text = TextFile::parse(
            "[Select Info]\n\
             p1.teammenu.pos = 80, 130\n\
             p1.teammenu.selftitle.font = 3,3, 1\n\
             p1.teammenu.selftitle.text = \"TEAM MODE\"\n\
             p1.teammenu.move.snd = 100,0\n\
             p1.teammenu.done.snd = 100,1\n\
             p1.teammenu.item.offset = 0,110\n\
             p1.teammenu.item.spacing = 0,60\n\
             p1.teammenu.item.active2.font = 3,3, 1, 224,224,240\n\
             p1.teammenu.item.cursor.offset = -30, 0\n\
             p1.teammenu.item.cursor.anim = 180\n\
             p1.teammenu.value.icon.offset = 210,1\n\
             p1.teammenu.value.icon.spr = 181,0\n\
             p1.teammenu.value.spacing = 30,0\n\
             p2.teammenu.pos = 1200, 130\n\
             p2.teammenu.item.cursor.anim = 190\n\
             p2.teammenu.value.empty.icon.spr = 192,0\n\
             p2.teammenu.value.spacing = -30,0\n",
        );
        let section = text.section("Select Info").unwrap();
        let first = TeamMenuDefinition::from_section(section, "p1.teammenu");
        assert_eq!(first.position, Vec2::new(80.0, 130.0));
        assert_eq!(first.item_position(2), Vec2::new(80.0, 130.0 + 110.0 + 120.0));
        assert_eq!(first.value_icon_offset(3), Vec2::new(90.0, 0.0));
        assert_eq!(first.item_cursor.offset, Vec2::new(-30.0, 0.0));
        assert_eq!(
            first.item_cursor.element_type,
            mugen_elements::ElementType::Animation(180)
        );
        assert_eq!(first.move_sound, Some(SoundId::new(100, 0)));
        assert_eq!(first.value_sound, None);
        assert_eq!(first.item_active_second_font.font, 3);
        assert!(matches!(
            &first.self_title.element_type,
            mugen_elements::ElementType::Text { text, .. } if text == "TEAM MODE"
        ));
        assert!(!first.enemy_title.draws_something());
        let second = TeamMenuDefinition::from_section(section, "p2.teammenu");
        assert_eq!(second.position, Vec2::new(1200.0, 130.0));
        assert_eq!(second.value_icon_offset(1), Vec2::new(-30.0, 0.0));
        assert_eq!(
            second.value_empty_icon.element_type,
            mugen_elements::ElementType::Static(mugen_sprites::SpriteId::new(192, 0))
        );
        assert_eq!(second.item_font, FontSelection::default(), "no font, no name");
    }

    #[test]
    fn items_move_and_wrap_or_stop_at_the_ends() {
        let mut menu = TeamMenuState::new(None, TeamMode::Simul);
        assert_eq!(menu.mode, TeamMode::Simul);
        assert_eq!(
            menu.follow_input(&press(PlayerButton::Down), true, 0),
            TeamMenuMove::Item
        );
        assert_eq!(menu.mode, TeamMode::Turns);
        menu.follow_input(&press(PlayerButton::Down), true, 0);
        assert_eq!(menu.mode, TeamMode::Single, "round the end");
        menu.follow_input(&press(PlayerButton::Up), true, 0);
        assert_eq!(menu.mode, TeamMode::Turns, "and back");

        let mut stopping = TeamMenuState::new(None, TeamMode::Single);
        assert_eq!(
            stopping.follow_input(&press(PlayerButton::Up), false, 0),
            TeamMenuMove::Stayed
        );
        assert_eq!(stopping.mode, TeamMode::Single, "no wrapping");
    }

    #[test]
    fn only_turns_has_a_value_which_grows_outward_on_each_layout() {
        let mut menu = TeamMenuState::new(None, TeamMode::Simul);
        assert_eq!(
            menu.follow_input(&press(PlayerButton::Right), true, 0),
            TeamMenuMove::Stayed,
            "Simul is always two"
        );
        assert_eq!(menu.choice().character_count, 2);
        menu.follow_input(&press(PlayerButton::Down), true, 0);
        assert_eq!(
            menu.choice(),
            TeamChoice {
                mode: TeamMode::Turns,
                character_count: 2
            }
        );
        assert_eq!(
            menu.follow_input(&press(PlayerButton::Right), true, 0),
            TeamMenuMove::Value
        );
        menu.follow_input(&press(PlayerButton::Right), true, 0);
        assert_eq!(
            menu.follow_input(&press(PlayerButton::Right), true, 0),
            TeamMenuMove::Stayed,
            "four at most"
        );
        assert_eq!(menu.turns_members, 4);
        menu.follow_input(&press(PlayerButton::Left), true, 0);
        assert_eq!(menu.turns_members, 3);

        let mut second = TeamMenuState::new(None, TeamMode::Turns);
        second.follow_input(&press(PlayerButton::Right), true, 1);
        assert_eq!(
            second.turns_members, 2,
            "two at least, and right is fewer on the second side"
        );
        second.follow_input(&press(PlayerButton::Left), true, 1);
        assert_eq!(second.turns_members, 3);
    }

    #[test]
    fn a_menu_starts_where_its_layout_sides_last_one_was_confirmed() {
        let remembered = TeamChoice {
            mode: TeamMode::Turns,
            character_count: 4,
        };
        let menu = TeamMenuState::new(Some(remembered), TeamMode::Simul);
        assert_eq!(menu.choice(), remembered);
        let menu = TeamMenuState::new(Some(TeamChoice::SINGLE), TeamMode::Simul);
        assert_eq!(menu.choice(), TeamChoice::SINGLE);
        assert_eq!(
            menu.turns_members, FEWEST_TURNS_MEMBERS,
            "a remembered Single alone says nothing of Turns"
        );
        let kept = menu.with_kept_turns_members(3);
        assert_eq!((kept.mode, kept.turns_members), (TeamMode::Single, 3));
        assert_eq!(menu.with_kept_turns_members(0).turns_members, FEWEST_TURNS_MEMBERS);
        assert_eq!(menu.with_kept_turns_members(9).turns_members, MOST_TEAM_MEMBERS);
    }

    #[test]
    fn the_places_turns_leaves_empty_show_until_it_is_full() {
        let turns = |character_count| {
            let choice = TeamChoice {
                mode: TeamMode::Turns,
                character_count,
            };
            TeamMenuState::new(Some(choice), TeamMode::Single)
        };
        assert!(turns(MOST_TEAM_MEMBERS - 1).shows_empty_value_icons());
        assert!(!turns(MOST_TEAM_MEMBERS).shows_empty_value_icons());
    }

    #[test]
    fn one_action_counts_a_tick_up_before_down_and_fewer_before_more() {
        let both = |first: PlayerButton, second: PlayerButton| {
            let held = ButtonSet::EMPTY.with(first).with(second);
            TickInput::default().next([held, ButtonSet::EMPTY], false).players[0]
        };
        let mut menu = TeamMenuState::new(None, TeamMode::Simul);
        assert_eq!(
            menu.follow_input(&both(PlayerButton::Up, PlayerButton::Down), false, 0),
            TeamMenuMove::Item
        );
        assert_eq!(menu.mode, TeamMode::Single, "up first");
        assert_eq!(
            menu.follow_input(&both(PlayerButton::Up, PlayerButton::Down), false, 0),
            TeamMenuMove::Stayed,
            "up at the top without wrapping takes the tick"
        );
        assert_eq!(menu.mode, TeamMode::Single);

        let mut turns = TeamMenuState::new(
            Some(TeamChoice {
                mode: TeamMode::Turns,
                character_count: 3,
            }),
            TeamMode::Single,
        );
        assert_eq!(
            turns.follow_input(&both(PlayerButton::Left, PlayerButton::Right), true, 0),
            TeamMenuMove::Value
        );
        assert_eq!(turns.turns_members, 2, "fewer first, on either layout");
        assert_eq!(
            turns.follow_input(&both(PlayerButton::Left, PlayerButton::Right), true, 1),
            TeamMenuMove::Stayed,
            "two at least, and more isn't tried"
        );
        assert_eq!(
            turns.follow_input(&both(PlayerButton::Down, PlayerButton::Right), true, 0),
            TeamMenuMove::Item,
            "a move between items comes before the value"
        );
        assert_eq!((turns.mode, turns.turns_members), (TeamMode::Single, 2));
    }
}
