//! The options screen's pages and their rows: what each row says, and where their groups start.

use crate::options::settings::{FileAction, OptionSetting, OptionValue};

/// A page of the options screen.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OptionsPage {
    /// The main page: the computer, rounds, speed and volumes, and the way to the other pages.
    Main,
    /// The team page: how Simul sides are balanced and lose.
    Team,
    /// The advanced page: this engine's own settings.
    Advanced,
    /// The input page: each player's column, with the way to the key and joystick config.
    Input,
}

/// The main page's rows. Our own order, after the settings `mugen.cfg` says the options screen
/// changes: the basic options, the volumes, the ways to the other pages, then the file, the
/// reset and the way back.
const MAIN_ROWS: [OptionRow; 13] = [
    OptionRow::Setting(OptionSetting::Difficulty),
    OptionRow::Setting(OptionSetting::Life),
    OptionRow::Setting(OptionSetting::TimeLimit),
    OptionRow::Setting(OptionSetting::GameSpeed),
    OptionRow::Setting(OptionSetting::MasterVolume),
    OptionRow::Setting(OptionSetting::SoundVolume),
    OptionRow::Setting(OptionSetting::MusicVolume),
    OptionRow::InputConfig,
    OptionRow::TeamConfig,
    OptionRow::Advanced,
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
/// The advanced page's rows, those only some games have included ([`OfferedRows`]): this engine's
/// settings, the reset and the way back.
const ADVANCED_ROWS: [OptionRow; 6] = [
    OptionRow::Setting(OptionSetting::OnlineStatistics),
    OptionRow::Setting(OptionSetting::ShowFps),
    OptionRow::Setting(OptionSetting::GamepadVibration),
    OptionRow::Setting(OptionSetting::StereoSound),
    OptionRow::AdvancedDefaults,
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

/// How many slots, the steps rows are placed down a page by, a row takes.
pub(crate) const SLOTS_PER_ROW: i32 = 2;
/// How many slots are left empty above a group of rows: half a row, so that a group stands apart
/// from the one above without looking like another page. Our own look.
pub(crate) const GROUP_GAP_SLOTS: i32 = 1;

/// The rows that start a group of their own, on every page.
const GROUP_STARTS: [OptionRow; 6] = [
    OptionRow::Setting(OptionSetting::MasterVolume),
    OptionRow::InputConfig,
    OptionRow::OptionsFile,
    OptionRow::TeamDefaults,
    OptionRow::AdvancedDefaults,
    OptionRow::Setting(OptionSetting::Joystick),
];
/// The input page's last group, which starts there alone.
const INPUT_GROUP_STARTS: [OptionRow; 1] = [OptionRow::InputDefaults];

/// How many columns the input page has: one for each player.
const PLAYER_COLUMNS: usize = 2;
/// The slots the input page keeps above its rows for the players' names, over their columns.
const PLAYER_NAME_SLOTS: i32 = SLOTS_PER_ROW;

/// Which of the rows that only some games or hosts have this one has. Every other row is on its page
/// in every game. A new such row takes a field here and its line in [`OfferedRows::has`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct OfferedRows {
    /// Online Statistics: the game offers online play.
    pub online_statistics: bool,
}

impl OfferedRows {
    /// Every row there is.
    pub const EVERY: OfferedRows = OfferedRows {
        online_statistics: true,
    };

    /// Whether `row` is on its page here.
    fn has(self, row: OptionRow) -> bool {
        match row {
            OptionRow::Setting(OptionSetting::OnlineStatistics) => self.online_statistics,
            _ => true,
        }
    }
}

impl OptionsPage {
    /// Every page.
    pub const ALL: [OptionsPage; 4] = [
        OptionsPage::Main,
        OptionsPage::Team,
        OptionsPage::Advanced,
        OptionsPage::Input,
    ];

    /// The rows it has where `offered` is what is offered.
    pub fn rows(self, offered: OfferedRows) -> PageRows {
        PageRows { page: self, offered }
    }

    /// Its rows, from the top, with those only some games have.
    fn every_row(self) -> &'static [OptionRow] {
        match self {
            OptionsPage::Main => &MAIN_ROWS,
            OptionsPage::Team => &TEAM_ROWS,
            OptionsPage::Advanced => &ADVANCED_ROWS,
            OptionsPage::Input => &INPUT_ROWS,
        }
    }

    /// Whether `row` starts a group, with [`GROUP_GAP_SLOTS`] above it. Our own grouping.
    fn starts_group(self, row: OptionRow) -> bool {
        GROUP_STARTS.contains(&row) || (self == OptionsPage::Input && INPUT_GROUP_STARTS.contains(&row))
    }

    /// How many columns of rows it has: the input page one for each player, the others one.
    pub fn columns(self) -> usize {
        match self {
            OptionsPage::Input => PLAYER_COLUMNS,
            OptionsPage::Main | OptionsPage::Team | OptionsPage::Advanced => 1,
        }
    }

    /// What the page's title says, in capitals so a title font with only those can write it.
    pub fn title(self) -> &'static str {
        match self {
            OptionsPage::Main => "OPTIONS",
            OptionsPage::Team => "TEAM CONFIG",
            OptionsPage::Advanced => "ADVANCED",
            OptionsPage::Input => "INPUT CONFIG",
        }
    }

    /// Whether its first row holds the players' names, over their columns.
    pub fn shows_player_names(self) -> bool {
        self.name_slots() > 0
    }

    /// The slots kept above the page's rows for the players' names.
    fn name_slots(self) -> i32 {
        match self {
            OptionsPage::Input => PLAYER_NAME_SLOTS,
            OptionsPage::Main | OptionsPage::Team | OptionsPage::Advanced => 0,
        }
    }
}

/// The rows a page has in one game, from the top: every row of the page but those the game doesn't
/// offer. Reading them allocates nothing.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PageRows {
    page: OptionsPage,
    offered: OfferedRows,
}

impl PageRows {
    /// The page whose rows they are.
    pub fn page(self) -> OptionsPage {
        self.page
    }

    /// The rows, from the top.
    pub fn iter(self) -> impl Iterator<Item = OptionRow> {
        let every_row = self.page.every_row().iter().copied();
        every_row.filter(move |&row| self.offered.has(row))
    }

    /// How many rows there are. Every page has at least its way back.
    pub fn count(self) -> usize {
        self.iter().count()
    }

    /// The row at `index`.
    pub fn row(self, index: usize) -> OptionRow {
        self.iter().nth(index).expect("a row of the page")
    }

    /// How many slots the page's box is tall: its rows and the gaps between their groups, and on
    /// the input page the players' names above them.
    pub fn row_slots(self) -> i32 {
        self.row_slot(self.count() - 1) + SLOTS_PER_ROW
    }

    /// How many slots down row `index` is drawn, counting the gaps above it and, on the input
    /// page, the players' names.
    pub fn row_slot(self, index: usize) -> i32 {
        let rows_down_to_it = self.iter().take(index + 1);
        let gaps = rows_down_to_it.filter(|&row| self.page.starts_group(row)).count();
        self.page.name_slots() + index as i32 * SLOTS_PER_ROW + gaps as i32 * GROUP_GAP_SLOTS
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
    /// The advanced page.
    Advanced,
    /// The main page's reset of its settings.
    MainDefaults,
    /// Back to the title.
    ReturnToTitle,
    /// The team page's reset of its settings.
    TeamDefaults,
    /// The advanced page's reset of its settings.
    AdvancedDefaults,
    /// Back to the main page, from another page.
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
            OptionRow::Advanced => "Advanced",
            OptionRow::MainDefaults
            | OptionRow::TeamDefaults
            | OptionRow::AdvancedDefaults
            | OptionRow::InputDefaults => "Default Values",
            OptionRow::ReturnToTitle | OptionRow::ReturnToMain => "Return",
            OptionRow::KeyConfig => "Key Config",
            OptionRow::JoystickConfig => "Joystick Config",
        }
    }

    /// The key that does what the row does, written where a value would be, as Ikemen-GO writes
    /// it: F1 leads to the input page, F1 and F2 on it to the configurations they name, Esc goes
    /// back. Team Config and Advanced have no key, as Ikemen-GO's pages reached by their row alone,
    /// so no hint.
    pub fn hint(self) -> Option<&'static str> {
        match self {
            OptionRow::InputConfig | OptionRow::KeyConfig => Some(F1_HINT),
            OptionRow::JoystickConfig => Some(F2_HINT),
            OptionRow::ReturnToTitle | OptionRow::ReturnToMain => Some(ESC_HINT),
            OptionRow::Setting(_)
            | OptionRow::OptionsFile
            | OptionRow::TeamConfig
            | OptionRow::Advanced
            | OptionRow::MainDefaults
            | OptionRow::TeamDefaults
            | OptionRow::AdvancedDefaults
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
            | OptionRow::Advanced
            | OptionRow::MainDefaults
            | OptionRow::ReturnToTitle
            | OptionRow::TeamDefaults
            | OptionRow::AdvancedDefaults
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
