//! [`BotOptions`]: what the bot is told on its command line.

use std::fmt;
use std::path::PathBuf;

use mugen_ai::{HIGHEST_LEVEL, LOWEST_LEVEL};
use netplay_protocol::RoomCode;

/// How the bot plays when no level is given: the middle of the eight.
pub const DEFAULT_LEVEL: i32 = 4;
/// How many matches the bot plays when not told: one, then it leaves.
pub const DEFAULT_MATCHES: u32 = 1;
/// The name the other player sees when none is given.
pub const DEFAULT_NAME: &str = "retro-mugen-bot";

pub const USAGE: &str = "\
usage: retro-mugen-bot --game <folder> --service <wss://…> (--create | --join <code> | --queue)
               [--level <1..8>] [--character <roster index>] [--matches <n>] [--name <text>]
               [--round-time <counts>] [--life <percent>] [--extra-latency <milliseconds>]";

/// How the bot meets its opponent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LobbyChoice {
    /// Makes a room and waits there for someone to join it with its code.
    CreateRoom,
    /// Joins the room with this code.
    JoinRoom(RoomCode),
    /// Waits in the queue for anyone with the same game.
    Queue,
}

/// Everything the command line says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BotOptions {
    /// The game's folder, the one holding `data/`, `chars/` and `stages/`.
    pub game_folder: PathBuf,
    /// The service's base address: `wss://host`, or `ws://127.0.0.1:8787` on this machine.
    pub service: String,
    pub lobby: LobbyChoice,
    /// The computer player's level, from 1 to 8.
    pub level: i32,
    /// The place in the roster of the character to pick; the first one the game has when
    /// `None`.
    pub character: Option<usize>,
    /// How many matches to play with the same opponent before leaving.
    pub matches: u32,
    pub name: String,
    /// `[Options] Time` for the matches this bot sets the rules of, in the timer's counts.
    pub round_time: Option<i32>,
    /// `[Options] Life` for the matches this bot sets the rules of, in percent.
    pub life_percent: Option<i32>,
    /// How long each of the fight's datagrams is held back before it goes, to try the bot over a
    /// slower network than the one it is on.
    pub extra_latency_milliseconds: u64,
}

/// What is wrong with a command line.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum OptionsError {
    /// An option this program doesn't have.
    Unknown(String),
    /// An option given without the value it needs.
    MissingValue(&'static str),
    /// A value that can't be what the option needs.
    BadValue { option: &'static str, value: String },
    /// A required option not given.
    Missing(&'static str),
    /// More than one of `--create`, `--join` and `--queue`.
    TwoWaysToMeet,
    /// `--life` or `--round-time` with `--queue`: the queue promises the game's own rules.
    RulesInTheQueue,
}

impl fmt::Display for OptionsError {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self {
            OptionsError::Unknown(option) => write!(formatter, "unknown option {option}"),
            OptionsError::MissingValue(option) => write!(formatter, "{option} needs a value"),
            OptionsError::BadValue { option, value } => write!(formatter, "{option} can't be {value:?}"),
            OptionsError::Missing(option) => write!(formatter, "{option} is required"),
            OptionsError::TwoWaysToMeet => write!(formatter, "give one of --create, --join and --queue"),
            OptionsError::RulesInTheQueue => write!(
                formatter,
                "--life and --round-time are for a room the bot creates: a queue match is played with the \
                 game's own rules, which whoever the queue pairs the bot with expects"
            ),
        }
    }
}

impl BotOptions {
    /// Reads the options from the program's arguments, the program's name left out.
    pub fn from_arguments(arguments: impl IntoIterator<Item = String>) -> Result<Self, OptionsError> {
        let mut arguments = arguments.into_iter();
        let mut game_folder = None;
        let mut service = None;
        let mut lobby = None;
        let mut level = DEFAULT_LEVEL;
        let mut character = None;
        let mut matches = DEFAULT_MATCHES;
        let mut name = DEFAULT_NAME.to_string();
        let mut round_time = None;
        let mut life_percent = None;
        let mut extra_latency_milliseconds = 0;
        let mut choose_lobby = |choice: LobbyChoice| match lobby.replace(choice) {
            Some(_) => Err(OptionsError::TwoWaysToMeet),
            None => Ok(()),
        };
        while let Some(argument) = arguments.next() {
            let mut value_of = |option: &'static str| arguments.next().ok_or(OptionsError::MissingValue(option));
            match argument.as_str() {
                "--game" => game_folder = Some(PathBuf::from(value_of("--game")?)),
                "--service" => service = Some(value_of("--service")?),
                "--create" => choose_lobby(LobbyChoice::CreateRoom)?,
                "--queue" => choose_lobby(LobbyChoice::Queue)?,
                "--join" => {
                    let code = parsed("--join", value_of("--join")?)?;
                    choose_lobby(LobbyChoice::JoinRoom(code))?;
                }
                "--level" => {
                    level = parsed("--level", value_of("--level")?)?;
                    if !(LOWEST_LEVEL..=HIGHEST_LEVEL).contains(&level) {
                        return Err(OptionsError::BadValue {
                            option: "--level",
                            value: level.to_string(),
                        });
                    }
                }
                "--character" => character = Some(parsed("--character", value_of("--character")?)?),
                "--matches" => {
                    matches = parsed("--matches", value_of("--matches")?)?;
                    if matches == 0 {
                        return Err(OptionsError::BadValue {
                            option: "--matches",
                            value: matches.to_string(),
                        });
                    }
                }
                "--name" => name = value_of("--name")?,
                "--round-time" => round_time = Some(parsed("--round-time", value_of("--round-time")?)?),
                "--life" => life_percent = Some(parsed("--life", value_of("--life")?)?),
                "--extra-latency" => {
                    extra_latency_milliseconds = parsed("--extra-latency", value_of("--extra-latency")?)?
                }
                _ => return Err(OptionsError::Unknown(argument)),
            }
        }
        let lobby = lobby.ok_or(OptionsError::Missing("one of --create, --join and --queue"))?;
        if lobby == LobbyChoice::Queue && (round_time.is_some() || life_percent.is_some()) {
            return Err(OptionsError::RulesInTheQueue);
        }
        Ok(Self {
            game_folder: game_folder.ok_or(OptionsError::Missing("--game"))?,
            service: service.ok_or(OptionsError::Missing("--service"))?,
            lobby,
            level,
            character,
            matches,
            name,
            round_time,
            life_percent,
            extra_latency_milliseconds,
        })
    }
}

/// `value` read as what `option` takes.
fn parsed<T: std::str::FromStr>(option: &'static str, value: String) -> Result<T, OptionsError> {
    value.parse().map_err(|_| OptionsError::BadValue { option, value })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Result<BotOptions, OptionsError> {
        BotOptions::from_arguments(line.split_whitespace().map(String::from))
    }

    #[test]
    fn the_least_a_bot_is_told_takes_the_defaults() {
        let options = read("--game /games/stock --service ws://127.0.0.1:8787 --queue").unwrap();
        assert_eq!(
            options,
            BotOptions {
                game_folder: PathBuf::from("/games/stock"),
                service: "ws://127.0.0.1:8787".into(),
                lobby: LobbyChoice::Queue,
                level: DEFAULT_LEVEL,
                character: None,
                matches: DEFAULT_MATCHES,
                name: DEFAULT_NAME.into(),
                round_time: None,
                life_percent: None,
                extra_latency_milliseconds: 0,
            }
        );
    }

    #[test]
    fn every_option_is_read() {
        let options = read(
            "--join 012345 --game g --service s --level 8 --character 1 --matches 3 --name Kung \
             --round-time 10 --life 5 --extra-latency 80",
        )
        .unwrap();
        assert_eq!(options.lobby, LobbyChoice::JoinRoom("012345".parse().unwrap()));
        assert_eq!(options.level, 8);
        assert_eq!(options.character, Some(1));
        assert_eq!(options.matches, 3);
        assert_eq!(options.name, "Kung");
        assert_eq!(options.round_time, Some(10));
        assert_eq!(options.life_percent, Some(5));
        assert_eq!(options.extra_latency_milliseconds, 80);
    }

    #[test]
    fn a_wrong_command_line_says_what_is_wrong() {
        assert_eq!(
            read("--game g --service s"),
            Err(OptionsError::Missing("one of --create, --join and --queue"))
        );
        assert_eq!(read("--service s --create"), Err(OptionsError::Missing("--game")));
        assert_eq!(
            read("--game g --service s --create --queue"),
            Err(OptionsError::TwoWaysToMeet)
        );
        assert_eq!(
            read("--game g --service s --create --level"),
            Err(OptionsError::MissingValue("--level"))
        );
        assert_eq!(
            read("--game g --service s --create --level 9"),
            Err(OptionsError::BadValue {
                option: "--level",
                value: "9".into()
            })
        );
        assert_eq!(
            read("--game g --service s --join 12"),
            Err(OptionsError::BadValue {
                option: "--join",
                value: "12".into()
            })
        );
        assert_eq!(
            read("--game g --service s --create --matches 0"),
            Err(OptionsError::BadValue {
                option: "--matches",
                value: "0".into()
            })
        );
        assert_eq!(
            read("--game g --frobnicate"),
            Err(OptionsError::Unknown("--frobnicate".into()))
        );
        assert_eq!(
            read("--game g --service s --queue --life 5"),
            Err(OptionsError::RulesInTheQueue)
        );
        assert_eq!(
            read("--game g --service s --queue --round-time 10"),
            Err(OptionsError::RulesInTheQueue)
        );
    }
}
