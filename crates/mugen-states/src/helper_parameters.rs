//! What the controllers of helpers say: `Helper`, `DestroySelf`, `BindToParent` and `BindToRoot`,
//! compiled when a character loads and worked out when they fire.

use mugen_expressions::ExpressionId;

use crate::{ExpressionPair, PositionType};

/// `helpertype`: how a helper stands in the fight.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum HelperType {
    /// Off the screen's edges and the camera, pushes nobody and runs no -3 or -2 state, unless
    /// it says otherwise for a tick.
    #[default]
    Normal,
    /// Kept on the screen, followed by the camera, pushing, running -3 and -2, and an opponent's
    /// `P2` if it is the nearest.
    Player,
}

impl HelperType {
    /// `proj`, and what starts with it, is read as `normal`.
    pub fn from_text(written: &str) -> Option<Self> {
        let written = written.trim().to_ascii_lowercase();
        match written.as_str() {
            "normal" => Some(Self::Normal),
            "player" => Some(Self::Player),
            _ if written.starts_with("proj") => Some(Self::Normal),
            _ => None,
        }
    }
}

/// The `size.*` of a `Helper`, each of which replaces its parent's when written.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HelperSizeParameters {
    /// `size.xscale` and `size.yscale`.
    pub scale: ExpressionPair,
    pub ground_back: Option<ExpressionId>,
    pub ground_front: Option<ExpressionId>,
    pub air_back: Option<ExpressionId>,
    pub air_front: Option<ExpressionId>,
    pub height: Option<ExpressionId>,
    /// `size.proj.doscale`.
    pub projectiles_scaled: Option<ExpressionId>,
    pub head_position: ExpressionPair,
    pub mid_position: ExpressionPair,
    /// `size.shadowoffset`.
    pub shadow_offset: Option<ExpressionId>,
}

/// `Helper`.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HelperParameters {
    pub helper_type: Option<HelperType>,
    /// What `helper(id)` and `NumHelper(id)` look for.
    pub id: Option<ExpressionId>,
    pub position: ExpressionPair,
    pub position_type: Option<PositionType>,
    pub facing: Option<ExpressionId>,
    /// The state it starts in.
    pub state: Option<ExpressionId>,
    /// `keyctrl`: whether it reads its player's buttons and runs the -1 state.
    pub key_control: Option<ExpressionId>,
    /// `ownpal`: whether it has palette effects of its own rather than its parent's.
    pub own_palette: Option<ExpressionId>,
    /// `remappal`, used only with `ownpal`.
    pub remap_palette: ExpressionPair,
    pub super_move_time: Option<ExpressionId>,
    pub pause_move_time: Option<ExpressionId>,
    pub size: HelperSizeParameters,
}

/// `DestroySelf`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DestroySelfParameters {
    /// Whether its own helpers go too, and theirs.
    pub recursive: Option<ExpressionId>,
    /// Whether its explods go with it, rather than staying with no one to own them.
    pub remove_explods: Option<ExpressionId>,
}

/// `BindToParent` and `BindToRoot`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FamilyBindParameters {
    pub time: Option<ExpressionId>,
    /// -1 or 1 turns the helper to face as the one it binds to does, the other way round for -1.
    pub facing: Option<ExpressionId>,
    /// From the axis of the one it binds to, forward of where that one faces.
    pub position: ExpressionPair,
}
