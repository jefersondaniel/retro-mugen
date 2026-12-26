//! [`OnlineScreen`]: the screens of online play that aren't the match's own, as game state: what
//! each is, what it shows, and how it follows the menus' input.

use std::time::Duration;

use mugen_input::{PlayerButton, TickInput};
use netplay_protocol::RoomCode;

use super::online_texts::*;
use super::online_view::OnlineView;
use super::room_code_entry::RoomCodeEntry;

/// The buttons that choose an item or confirm a code, as on the title.
const CONFIRM_BUTTONS: [PlayerButton; 7] = [
    PlayerButton::A,
    PlayerButton::B,
    PlayerButton::C,
    PlayerButton::X,
    PlayerButton::Y,
    PlayerButton::Z,
    PlayerButton::Start,
];
/// The device of the person at this machine: the first.
const LOCAL_DEVICE: usize = 0;

/// The notice's items.
pub const NOTICE_ITEMS: [&str; 2] = [ACCEPT_ITEM, BACK_ITEM];
pub const NOTICE_ACCEPT: usize = 0;
/// The online menu's items.
pub const MENU_ITEMS: [&str; 4] = [QUICK_MATCH_ITEM, CREATE_ROOM_ITEM, JOIN_ROOM_ITEM, BACK_ITEM];
pub const MENU_QUICK_MATCH: usize = 0;
pub const MENU_CREATE_ROOM: usize = 1;
pub const MENU_JOIN_ROOM: usize = 2;
/// What comes after a match.
pub const AFTER_ITEMS: [&str; 3] = [REMATCH_ITEM, CHANGE_CHARACTERS_ITEM, LEAVE_ITEM];
pub const AFTER_REMATCH: usize = 0;
pub const AFTER_CHANGE_CHARACTERS: usize = 1;
/// The choice over a fight that Esc or a hold of Start opens.
pub const LEAVE_MATCH_ITEMS: [&str; 2] = [KEEP_PLAYING_ITEM, LEAVE_ITEM];
pub const LEAVE_MATCH_LEAVE: usize = 1;

/// How long, from a fight's first tick, it shows that the opponent is a bot.
pub const BOT_NOTICE_TIME: Duration = Duration::from_secs(3);

/// Which online screen shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OnlinePage {
    /// The game's manifest and the roster are worked out.
    Preparing,
    /// Once ever: the opponent can see the player's address.
    Notice,
    /// Quick match, create room, join room, back.
    Menu,
    CreatingRoom,
    /// The room's code, while the other player is waited for.
    RoomCreated(RoomCode),
    CodeEntry(RoomCodeEntry),
    Joining,
    Searching,
    Connecting,
    /// Connected, or between two parts of a match: waiting for the other player.
    WaitingForMatch,
    /// Rematch, change characters or leave.
    AfterMatch,
    /// Why online play or a match ended; confirming goes back to the online menu.
    Message,
}

/// What the person did on an online screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OnlineScreenAction {
    /// Chose the item at this index.
    Chosen(usize),
    /// Esc, or a pad's back button.
    Back,
    /// Confirmed the code entered.
    CodeEntered(RoomCode),
}

/// An online screen and what it shows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OnlineScreen {
    pub page: OnlinePage,
    pub view: OnlineView,
}

impl OnlineScreen {
    pub fn new(page: OnlinePage, view: OnlineView) -> Self {
        Self { page, view }
    }

    pub fn preparing() -> Self {
        Self::new(
            OnlinePage::Preparing,
            OnlineView::of_lines(ONLINE_HEADING, &[PREPARING_LINE, BACK_TO_CANCEL_LINE]),
        )
    }

    pub fn notice() -> Self {
        Self::new(
            OnlinePage::Notice,
            OnlineView::of_lines(NOTICE_HEADING, &NOTICE_LINES).with_items(&NOTICE_ITEMS),
        )
    }

    pub fn menu() -> Self {
        Self::new(
            OnlinePage::Menu,
            OnlineView::of_lines(ONLINE_HEADING, &[]).with_items(&MENU_ITEMS),
        )
    }

    pub fn creating_room() -> Self {
        Self::waiting(OnlinePage::CreatingRoom, CREATE_ROOM_ITEM, CREATING_ROOM_LINE)
    }

    pub fn room_created(code: RoomCode) -> Self {
        let mut view = OnlineView::of_lines(
            ROOM_CREATED_HEADING,
            &[ROOM_CODE_LINE, "", WAITING_FOR_OPPONENT_LINE, BACK_TO_CANCEL_LINE],
        );
        view.lines[1] = code.to_string();
        Self::new(OnlinePage::RoomCreated(code), view)
    }

    pub fn code_entry() -> Self {
        let entry = RoomCodeEntry::default();
        let mut view = OnlineView::of_lines(JOIN_ROOM_HEADING, &CODE_ENTRY_LINES);
        view.code_entry = Some(entry.view());
        Self::new(OnlinePage::CodeEntry(entry), view)
    }

    pub fn joining() -> Self {
        Self::waiting(OnlinePage::Joining, JOIN_ROOM_HEADING, JOINING_LINE)
    }

    pub fn searching() -> Self {
        Self::waiting(OnlinePage::Searching, QUICK_MATCH_HEADING, SEARCHING_LINE)
    }

    pub fn connecting() -> Self {
        Self::waiting(OnlinePage::Connecting, ONLINE_HEADING, CONNECTING_LINE)
    }

    pub fn waiting_for_match() -> Self {
        Self::waiting(OnlinePage::WaitingForMatch, ONLINE_HEADING, WAITING_FOR_MATCH_LINE)
    }

    /// What comes after a match, with what each player chose so far, and `bot_line` when the
    /// opponent is a bot.
    pub fn after_match(own: Option<&'static str>, opponent: Option<&'static str>, bot_line: Option<&str>) -> Self {
        let mut screen = Self::new(
            OnlinePage::AfterMatch,
            OnlineView::of_lines(MATCH_OVER_HEADING, &[]).with_items(&AFTER_ITEMS),
        );
        screen.show_choices(own, opponent, bot_line);
        screen
    }

    /// The after-match lines: that the opponent is a bot, if it is, what this player chose, and
    /// what the other did.
    pub fn show_choices(&mut self, own: Option<&'static str>, opponent: Option<&'static str>, bot_line: Option<&str>) {
        let mut lines = Vec::new();
        lines.extend(bot_line.map(str::to_string));
        if let Some(own) = own {
            lines.push(format!("{YOU_CHOSE} {own}"));
        }
        lines.push(match opponent {
            Some(choice) => format!("{OPPONENT_CHOSE} {choice}"),
            None => OPPONENT_CHOOSING_LINE.to_string(),
        });
        self.view.lines = lines;
        if own.is_some() {
            self.view.items.clear();
            self.view.selected_item = None;
        }
    }

    /// A message, with OK to go back to the online menu.
    pub fn message(lines: Vec<String>) -> Self {
        let mut view = OnlineView::of_lines(ONLINE_HEADING, &[]).with_items(&[CONFIRM_ITEM]);
        view.lines = lines;
        Self::new(OnlinePage::Message, view)
    }

    fn waiting(page: OnlinePage, heading: &'static str, line: &str) -> Self {
        Self::new(page, OnlineView::of_lines(heading, &[line, BACK_TO_CANCEL_LINE]))
    }

    /// Follows one tick of the menus' input: the first device moves through the items, or the
    /// digits of a code, and any choose button chooses; Esc or a pad's back button goes back.
    pub fn follow_input(&mut self, input: &TickInput) -> Option<OnlineScreenAction> {
        if let OnlinePage::CodeEntry(entry) = &mut self.page {
            if goes_back(input) {
                return Some(OnlineScreenAction::Back);
            }
            let person = &input.players[LOCAL_DEVICE];
            if CONFIRM_BUTTONS.iter().any(|&button| person.was_pressed(button)) {
                return Some(OnlineScreenAction::CodeEntered(entry.code()));
            }
            if entry.follow_input(person) {
                self.view.code_entry = Some(entry.view());
            }
            return None;
        }
        follow_items(&mut self.view, input)
    }
}

/// Esc, or a pad's back button.
fn goes_back(input: &TickInput) -> bool {
    input.exit.pressed || input.menu_back.pressed
}

/// Follows one tick of the menus' input on `view`'s items: the first device moves up and down
/// through them, wrapping, and any choose button chooses; Esc or a pad's back button goes back.
pub(crate) fn follow_items(view: &mut OnlineView, input: &TickInput) -> Option<OnlineScreenAction> {
    if goes_back(input) {
        return Some(OnlineScreenAction::Back);
    }
    let person = &input.players[LOCAL_DEVICE];
    let selected = view.selected_item?;
    let count = view.items.len();
    if CONFIRM_BUTTONS.iter().any(|&button| person.was_pressed(button)) {
        return Some(OnlineScreenAction::Chosen(selected));
    }
    if person.was_pressed(PlayerButton::Up) {
        view.selected_item = Some((selected + count - 1) % count);
    }
    if person.was_pressed(PlayerButton::Down) {
        view.selected_item = Some((selected + 1) % count);
    }
    None
}

/// The view over a fight while the other player has gone quiet.
pub fn opponent_quiet_view() -> OnlineView {
    OnlineView::of_lines(OPPONENT_QUIET_HEADING, &[OPPONENT_QUIET_LINE])
}

/// The line saying the opponent is the bot `name`: its control characters, which no name shows,
/// are left out.
pub fn bot_line(name: &str) -> String {
    let name: String = name.chars().filter(|character| !character.is_control()).collect();
    format!("{OPPONENT_IS_A_BOT} {name}")
}

/// Over the first seconds of a fight against a bot: that it is one.
pub fn bot_notice_view(bot_line: &str) -> OnlineView {
    OnlineView::of_lines(BOT_OPPONENT_HEADING, &[bot_line])
}

/// What shows over an online fight: the leave choice, else that the opponent has gone quiet,
/// else, for [`BOT_NOTICE_TIME`] from the fight's first tick, that it is a bot. `fight_time` is
/// `None` before that tick.
pub fn fight_overlay<'view>(
    leave_choice: Option<&'view OnlineView>,
    opponent_quiet: Option<&'view OnlineView>,
    bot_notice: Option<&'view OnlineView>,
    fight_time: Option<Duration>,
) -> Option<&'view OnlineView> {
    let bot_notice = bot_notice.filter(|_| fight_time.is_none_or(|time| time < BOT_NOTICE_TIME));
    leave_choice.or(opponent_quiet).or(bot_notice)
}

/// The choice over a fight that Esc or a hold of Start opens.
pub fn leave_match_view() -> OnlineView {
    OnlineView::of_lines(LEAVE_MATCH_HEADING, &[]).with_items(&LEAVE_MATCH_ITEMS)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOT_NAME: &str = "Sparring\u{7}Bot";

    #[test]
    fn a_bot_is_shown_as_one_over_the_first_seconds_of_its_fights() {
        let line = bot_line(BOT_NAME);
        assert_eq!(line, "Your opponent is a bot: SparringBot");
        let notice = bot_notice_view(&line);
        let quiet = opponent_quiet_view();
        let leave = leave_match_view();
        let just_past = BOT_NOTICE_TIME + Duration::from_millis(1);
        for (fight_time, shown) in [(None, true), (Some(Duration::ZERO), true), (Some(just_past), false)] {
            let overlay = fight_overlay(None, None, Some(&notice), fight_time);
            assert_eq!(overlay.is_some(), shown, "{fight_time:?}");
        }
        let start = Some(Duration::ZERO);
        assert_eq!(fight_overlay(None, Some(&quiet), Some(&notice), start), Some(&quiet));
        assert_eq!(
            fight_overlay(Some(&leave), Some(&quiet), Some(&notice), start),
            Some(&leave)
        );
        // A person shows nothing new.
        assert_eq!(fight_overlay(None, None, None, start), None);
        let after = OnlineScreen::after_match(None, None, Some(&line));
        assert_eq!(after.view.lines[0], line);
        let with_a_person = OnlineScreen::after_match(None, None, None);
        assert_eq!(with_a_person.view.lines, [OPPONENT_CHOOSING_LINE]);
    }
}
