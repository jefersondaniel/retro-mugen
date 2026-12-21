//! The fight screen: `fight.def`, the bars and the rest drawn around a fight.
//!
//! Each side's life bars, faces and names follow one of three layouts, [`FightScreenLayout`]:
//! the plain one, Simul's or Turns'. The power bars, timer, combos and win icons are the same in
//! all of them.

mod bar;
mod combo;
mod definition;
mod face;
mod layer;
mod layout;
mod life_bar;
mod name;
mod power_bar;
mod round;
mod state;
mod teammates;
mod time;
mod win_icon;

pub use bar::{BarElements, BarSpan, BACKGROUND_ELEMENT_COUNT};
pub use combo::{ComboHits, ComboState, FightScreenCombo};
pub use definition::{FightScreenDefinition, FightScreenFiles};
pub use face::{FaceState, FightScreenFace, FACE_BACKGROUND_ELEMENT_COUNT};
pub use layer::FightScreenLayer;
use layout::player_keys;
pub use layout::{FightScreenLayout, LayoutParts};
pub use life_bar::{LifeBar, LifeBarState};
pub use name::{FightScreenName, NameState};
pub use power_bar::{PowerBar, PowerBarState, POWER_PER_LEVEL};
pub use round::{Announcement, FightScreenRound, RoundEndSounds, NUMBERED_ROUNDS};
pub(crate) use state::FightScreenShown;
pub use state::FightScreenState;
pub use teammates::{FightScreenTeammates, TeammatePlace, TeammatesState};
pub use time::{FightScreenTime, FightScreenTimeState};
pub use win_icon::{FightScreenWinIcons, WinIcon, WinIconPlaces, WinIconsState};
