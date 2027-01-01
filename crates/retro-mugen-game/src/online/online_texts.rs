//! Every text the online screens show, in English, in one place.

pub const ONLINE_HEADING: &str = "Online";

pub const PREPARING_LINE: &str = "Getting the game ready for online play…";

pub const NOTICE_HEADING: &str = "Before you play online";
pub const NOTICE_LINES: [&str; 3] = [
    "Playing online connects you directly to your opponent.",
    "Your opponent can see your public IP address,",
    "and you can see theirs.",
];
pub const ACCEPT_ITEM: &str = "Accept";
pub const BACK_ITEM: &str = "Back";

pub const QUICK_MATCH_ITEM: &str = "Quick match";
pub const CREATE_ROOM_ITEM: &str = "Create room";
pub const JOIN_ROOM_ITEM: &str = "Join room";

pub const CREATING_ROOM_LINE: &str = "Making a room…";
pub const ROOM_CREATED_HEADING: &str = "Room created";
pub const ROOM_CODE_LINE: &str = "Give the other player this code:";
pub const WAITING_FOR_OPPONENT_LINE: &str = "Waiting for the other player to join…";
pub const BACK_TO_CANCEL_LINE: &str = "Back to cancel.";

pub const JOIN_ROOM_HEADING: &str = "Join room";
pub const CODE_ENTRY_LINES: [&str; 2] = [
    "Enter the room's code.",
    "Up and down change a digit; left and right move between them.",
];
pub const JOINING_LINE: &str = "Joining the room…";

pub const QUICK_MATCH_HEADING: &str = "Quick match";
pub const SEARCHING_LINE: &str = "Looking for an opponent…";
pub const CONNECTING_LINE: &str = "Connecting to the other player…";
pub const WAITING_FOR_MATCH_LINE: &str = "Waiting for the other player…";

pub const CONFIRM_ITEM: &str = "OK";

pub const MATCH_OVER_HEADING: &str = "Match over";
pub const REMATCH_ITEM: &str = "Rematch";
pub const CHANGE_CHARACTERS_ITEM: &str = "Change characters";
pub const LEAVE_ITEM: &str = "Leave";
pub const YOU_CHOSE: &str = "You chose:";
pub const OPPONENT_CHOSE: &str = "The other player chose:";
pub const OPPONENT_CHOOSING_LINE: &str = "The other player is choosing.";

pub const LEAVE_MATCH_HEADING: &str = "Leave the match?";
pub const KEEP_PLAYING_ITEM: &str = "Keep playing";

pub const OPPONENT_QUIET_HEADING: &str = "Waiting for the opponent";
pub const OPPONENT_QUIET_LINE: &str = "Nothing has come from the other player for a moment.";

pub const BOT_OPPONENT_HEADING: &str = "Bot opponent";
/// Followed by the bot's name.
pub const OPPONENT_IS_A_BOT: &str = "Your opponent is a bot:";

/// The words of the statistics line along the bottom of an online fight.
pub const STATISTICS_PING: &str = "ping";
pub const STATISTICS_MILLISECONDS: &str = "ms";
/// What the ping reads before a round trip is measured.
pub const STATISTICS_UNMEASURED: &str = "-";
pub const STATISTICS_FRAMES: &str = "fps";
pub const STATISTICS_AHEAD: &str = "ahead";
pub const STATISTICS_PREDICTED: &str = "predicted";
pub const STATISTICS_ROLLBACK: &str = "rollback";
pub const STATISTICS_PER_SECOND: &str = "/s";
pub const STATISTICS_DEEPEST: &str = "deepest";
pub const STATISTICS_STALLS: &str = "stalls";
pub const STATISTICS_SKIPS: &str = "skips";
/// Between two of the line's numbers.
pub const STATISTICS_SEPARATOR: &str = " · ";

/// The name a person's game gives itself to the other peer.
pub const PLAYER_NAME: &str = "Player";

// What ends online play or a match, each on the message screen.
pub const CANNOT_PREPARE: &str = "The game's files for online play couldn't be read:";
pub const ROOM_NOT_FOUND: &str = "No room has that code.";
pub const ROOM_FULL: &str = "That room already has two players.";
pub const PROTOCOL_DIFFERS: &str = "The other player's game speaks another version of online play.";
pub const ROOM_PROTOCOL: &str = "The room's version:";
pub const ENGINE_VERSION_DIFFERS: &str = "The other player has another version of retro-mugen.";
pub const ROOM_ENGINE_VERSION: &str = "The room's version:";
pub const OWN_ENGINE_VERSION: &str = "Yours:";
pub const GAME_DATA_DIFFERS: &str = "The other player's game data differs from yours.";
pub const SERVICE_BUSY: &str = "The online service is busy. Try again later.";
pub const BAD_REQUEST: &str = "The online service didn't understand the request.";
pub const SERVICE_UNREACHABLE: &str = "The online service can't be reached.";
/// Under [`SERVICE_UNREACHABLE`].
pub const CHECK_CLOCK: &str = "Check this device's date and time.";
pub const SERVICE_CLOSED: &str = "The online service closed the connection.";
pub const CANNOT_REACH_PEER: &str = "No way to the other player's machine was found.";
pub const NO_PEER: &str = "The other player isn't connected.";
pub const OPPONENT_LEFT: &str = "The other player left.";
pub const OPPONENT_LOST: &str = "The connection to the other player was lost.";
pub const OPPONENT_MISBEHAVED: &str = "The other player's game sent something no game should.";
pub const MATCH_TOO_LONG: &str = "The match ran longer than a match can.";
pub const OUT_OF_SYNC: &str = "The two games no longer play the same fight.";
pub const OUT_OF_SYNC_TICK: &str = "They parted at tick";
pub const LOADED_DATA_DIFFERS: &str = "The two games didn't load the same match:";
pub const STARTING_STATE_DIFFERS: &str = "the fight as it starts differs.";
pub const FIRST_CHARACTER_DIFFERS: &str = "the first player's character differs.";
pub const SECOND_CHARACTER_DIFFERS: &str = "the second player's character differs.";
pub const STAGE_DIFFERS: &str = "the stage differs.";
pub const FIGHT_SCREEN_DIFFERS: &str = "the fight screen differs.";
pub const RULES_DIFFER: &str = "the rules differ.";
pub const RESULTS_DIFFER: &str = "The two games saw the match end differently.";
pub const TIMED_OUT: &str = "The other player took too long to answer.";
pub const PROTOCOL_ERROR: &str = "The other player's game sent something that can't be read.";
pub const RULES_UNREADABLE: &str = "The other player's rules can't be read.";
pub const PICK_UNKNOWN: &str = "The other player picked a character your game doesn't have.";
pub const STAGE_UNKNOWN: &str = "The other player chose a stage your game doesn't have.";
pub const MATCH_CANNOT_LOAD: &str = "This match can't be loaded.";
pub const CANNOT_SEND: &str = "The game couldn't send to the other player.";
