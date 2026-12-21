//! The options screen's pages and their rows: what each row says, and where the blank rows sit.

use crate::options::settings::{FileAction, OptionSetting, OptionValue};

/// A page of the options screen.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OptionsPage {
    /// The main page: the computer, rounds, speed and volumes, and the way to the other pages.
    Main,
    /// The main page of a game that offers online play, with this engine's Online Statistics
    /// row. A game without online play keeps the plain main page.
    MainWithOnline,
    /// The team page: how Simul sides are balanced and lose.
    Team,
    /// The input page: each player's column, with the way to the key and joystick config.
    Input,
}

/// The main page's rows. Our own order, after the settings `mugen.cfg` says the options screen
/// changes: the basic options, the volumes, the ways to the other pages, then the file, the
/// reset and the way back.
const MAIN_ROWS: [OptionRow; 12] = [
    OptionRow::Setting(OptionSetting::Difficulty),
    OptionRow::Setting(OptionSetting::Life),
    OptionRow::Setting(OptionSetting::TimeLimit),
    OptionRow::Setting(OptionSetting::GameSpeed),
    OptionRow::Setting(OptionSetting::MasterVolume),
    OptionRow::Setting(OptionSetting::SoundVolume),
    OptionRow::Setting(OptionSetting::MusicVolume),
    OptionRow::InputConfig,
    OptionRow::TeamConfig,
    OptionRow::OptionsFile,
    OptionRow::MainDefaults,
    OptionRow::ReturnToTitle,
];
/// The main page with online play's row, after the volumes.
const MAIN_WITH_ONLINE_ROWS: [OptionRow; 13] = [
    OptionRow::Setting(OptionSetting::Difficulty),
    OptionRow::Setting(OptionSetting::Life),
    OptionRow::Setting(OptionSetting::TimeLimit),
    OptionRow::Setting(OptionSetting::GameSpeed),
    OptionRow::Setting(OptionSetting::MasterVolume),
    OptionRow::Setting(OptionSetting::SoundVolume),
    OptionRow::Setting(OptionSetting::MusicVolume),
    OptionRow::Setting(OptionSetting::OnlineStatistics),
    OptionRow::InputConfig,
    OptionRow::TeamConfig,
    OptionRow::OptionsFile,
    OptionRow::MainDefaults,
    OptionRow::ReturnToTitle,
];
/// The team page's rows: `[Options] Team.1VS2Life` and `Team.LoseOnKO`, the reset and the way
/// back.
const TEAM_ROWS: [OptionRow; 4] = [
    OptionRow::Setting(OptionSetting::SingleAgainstSimulLife),
    OptionRow::Setting(OptionSetting::KnockedOutPlayer),
    OptionRow::TeamDefaults,
    OptionRow::ReturnToMain,
];
/// The input page's rows, in each player's column.
const INPUT_ROWS: [OptionRow; 5] = [
    OptionRow::KeyConfig,
    OptionRow::Setting(OptionSetting::Joystick),
    OptionRow::JoystickConfig,
    OptionRow::InputDefaults,
    OptionRow::ReturnToMain,
];

/// The rows a blank row sits above, on every page: each starts a group of its own.
const ROWS_AFTER_A_BLANK: [OptionRow; 5] = [
    OptionRow::Setting(OptionSetting::MasterVolume),
    OptionRow::InputConfig,
    OptionRow::OptionsFile,
    OptionRow::TeamDefaults,
    OptionRow::Setting(OptionSetting::Joystick),
];
/// The input page's last group, which a blank row also starts there.
const INPUT_ROWS_AFTER_A_BLANK: [OptionRow; 1] = [OptionRow::InputDefaults];

/// How many columns the input page has: one for each player.
const PLAYER_COLUMNS: usize = 2;
/// The rows the input page keeps above its own for the players' names, over their columns.
const PLAYER_NAME_ROWS: i32 = 1;

impl OptionsPage {
    /// Its rows, from the top.
    pub fn rows(self) -> &'static [OptionRow] {
        match self {
            OptionsPage::Main => &MAIN_ROWS,
            OptionsPage::MainWithOnline => &MAIN_WITH_ONLINE_ROWS,
            OptionsPage::Team => &TEAM_ROWS,
            OptionsPage::Input => &INPUT_ROWS,
        }
    }

    /// Whether a blank row sits above `row`. Our own grouping: one blank row before each group
    /// of rows after the first.
    pub fn follows_blank_row(self, row: OptionRow) -> bool {
        ROWS_AFTER_A_BLANK.contains(&row) || (self == OptionsPage::Input && INPUT_ROWS_AFTER_A_BLANK.contains(&row))
    }

    /// How many columns of rows it has: the input page one for each player, the others one.
    pub fn columns(self) -> usize {
        match self {
            OptionsPage::Input => PLAYER_COLUMNS,
            OptionsPage::Main | OptionsPage::MainWithOnline | OptionsPage::Team => 1,
        }
    }

    /// What the page's title says, in capitals so a title font with only those can write it.
    pub fn title(self) -> &'static str {
        match self {
            OptionsPage::Main | OptionsPage::MainWithOnline => "OPTIONS",
            OptionsPage::Team => "TEAM CONFIG",
            OptionsPage::Input => "INPUT CONFIG",
        }
    }

    /// Whether it is the main page, with or without online play's row.
    pub fn is_main(self) -> bool {
        matches!(self, OptionsPage::Main | OptionsPage::MainWithOnline)
    }

    /// How many rows its box is tall: its rows and the blank rows between them, and on the input
    /// page the row of the players' names above them.
    pub fn row_slots(self) -> i32 {
        self.row_slot(self.rows().len() - 1) + 1
    }

    /// How many rows down row `index` is drawn, counting the blank rows above it and, on the
    /// input page, the row of the players' names.
    pub fn row_slot(self, index: usize) -> i32 {
        let blank_rows = self.rows()[..=index]
            .iter()
            .filter(|&&row| self.follows_blank_row(row))
            .count();
        self.name_rows() + (index + blank_rows) as i32
    }

    /// Whether its first row holds the players' names, over their columns.
    pub fn shows_player_names(self) -> bool {
        self.name_rows() > 0
    }

    /// The rows kept above the page's own for the players' names.
    fn name_rows(self) -> i32 {
        match self {
            OptionsPage::Input => PLAYER_NAME_ROWS,
            OptionsPage::Main | OptionsPage::MainWithOnline | OptionsPage::Team => 0,
        }
    }
}

/// One row of a page. [`OptionRow::label`] says what it says.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OptionRow {
    /// A setting, which left and right change.
    Setting(OptionSetting),
    /// Loads or saves the settings, as left and right turn it.
    OptionsFile,
    InputConfig,
    TeamConfig,
    /// The main page's reset of its settings.
    MainDefaults,
    /// Back to the title.
    ReturnToTitle,
    /// The team page's reset of its settings.
    TeamDefaults,
    /// Back to the main page, from the team or the input page.
    ReturnToMain,
    /// The keyboard's bindings, for both players.
    KeyConfig,
    /// The pads' bindings, for both players. It opens but on a host that remaps controls itself
    /// ([`OptionsScreenState::joystick_config_available`](crate::OptionsScreenState::joystick_config_available)).
    JoystickConfig,
    /// The input page's reset of the player's pad switch.
    InputDefaults,
}

/// The hints of the rows a key leads to, as Ikemen-GO writes a key in place of a value.
const F1_HINT: &str = "(F1)";
const F2_HINT: &str = "(F2)";
const ESC_HINT: &str = "(Esc)";

impl OptionRow {
    /// What the row says on its left. Ikemen-GO's words where it has the row, our own
    /// otherwise.
    pub fn label(self) -> &'static str {
        match self {
            OptionRow::Setting(setting) => setting.label(),
            OptionRow::OptionsFile => "Options File",
            OptionRow::InputConfig => "Input Config",
            OptionRow::TeamConfig => "Team Config",
            OptionRow::MainDefaults | OptionRow::TeamDefaults | OptionRow::InputDefaults => "Default Values",
            OptionRow::ReturnToTitle | OptionRow::ReturnToMain => "Return",
            OptionRow::KeyConfig => "Key Config",
            OptionRow::JoystickConfig => "Joystick Config",
        }
    }

    /// The key that does what the row does, written where a value would be, as Ikemen-GO writes
    /// it: F1 leads to the input page, F1 and F2 on it to the configurations they name, Esc goes
    /// back. Team Config has no key, as Ikemen-GO's pages reached by their row alone, so no hint.
    pub fn hint(self) -> Option<&'static str> {
        match self {
            OptionRow::InputConfig | OptionRow::KeyConfig => Some(F1_HINT),
            OptionRow::JoystickConfig => Some(F2_HINT),
            OptionRow::ReturnToTitle | OptionRow::ReturnToMain => Some(ESC_HINT),
            OptionRow::Setting(_)
            | OptionRow::OptionsFile
            | OptionRow::TeamConfig
            | OptionRow::MainDefaults
            | OptionRow::TeamDefaults
            | OptionRow::InputDefaults => None,
        }
    }

    /// Every value the row can show, from the lowest up: none for one without a value.
    pub fn every_value(self) -> Vec<OptionValue> {
        match self {
            OptionRow::Setting(setting) => setting.every_value(),
            OptionRow::OptionsFile => FileAction::ALL.map(OptionValue::File).to_vec(),
            OptionRow::InputConfig
            | OptionRow::TeamConfig
            | OptionRow::MainDefaults
            | OptionRow::ReturnToTitle
            | OptionRow::TeamDefaults
            | OptionRow::ReturnToMain
            | OptionRow::KeyConfig
            | OptionRow::JoystickConfig
            | OptionRow::InputDefaults => Vec::new(),
        }
    }

    /// Whether it shows a value, which left and right change.
    pub fn has_value(self) -> bool {
        matches!(self, OptionRow::Setting(_) | OptionRow::OptionsFile)
    }
}
