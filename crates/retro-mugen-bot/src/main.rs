//! `retro-mugen-bot`: a retro-mugen peer without a window. It reads a game from disk, meets an
//! opponent through the online service, and plays online matches as a person would, a computer
//! player at the pad.
//!
//! - [`bot_options`]: the command line.
//! - [`game_host`]: what the engine does for a game, done here: files from disk, with their case
//!   exact, and the background work of move catalogs and rehearsals.
//! - [`prepared_game`]: the game's motif, roster, manifest and match key, read before anything.
//! - [`online_bot`]: the match flow, from the lobby to leaving, the steps the game's own online
//!   play takes without its screens; [`match_loading`] reads an agreed match, [`bot_fight`] runs
//!   its fight under the session, paced by [`running_fight`], and [`bot_hands`] choose the bot's
//!   buttons from outside the fight. [`fight_report`] says what the connection and rollback
//!   cost, every few seconds and when the fight ends.

mod bot_fight;
mod bot_hands;
mod bot_log;
mod bot_options;
mod character_choice;
mod delayed_datagrams;
mod fight_report;
// The case-exact reading of a game folder that the game's examples use, shared rather than copied.
#[allow(dead_code)]
#[path = "../../retro-mugen-game/examples/support/disk_files.rs"]
mod disk_files;
mod game_host;
mod match_loading;
mod online_bot;
mod prepared_game;
mod running_fight;

use std::process::ExitCode;

use bot_options::{BotOptions, USAGE};

/// The exit code of a command line that can't be read.
const USAGE_EXIT_CODE: u8 = 2;

fn main() -> ExitCode {
    match BotOptions::from_arguments(std::env::args().skip(1)) {
        Ok(options) => online_bot::run(options),
        Err(error) => {
            eprintln!("{error}\n{USAGE}");
            ExitCode::from(USAGE_EXIT_CODE)
        }
    }
}
