//! M.U.G.E.N fights.
//!
//! [`FightState`] is everything in a fight that changes from tick to tick. It holds
//! plain values only (no handle, file or reference), so saving a tick for rollback
//! is a [`clone_from`](Clone::clone_from) of it. What it reads and never changes is
//! [`FightData`]: the stage, the fight screen's definition and the characters.
//!
//! - [`FightScreenDefinition`] is `fight.def`: the [`LifeBar`]s, [`PowerBar`]s,
//!   [`FightScreenFace`]s and [`FightScreenTime`] around a fight, each side's bars, faces and
//!   names in the [`FightScreenLayout`] its team fights in.
//! - [`FightScreenState`] is what changes in them, moved by
//!   [`FightScreenState::step`].
//! - [`Teams`] says who fights: each side's root players, who plays them and which of the
//!   [`FightCharacters`] each is, and the members of a side that fights in turns, whose
//!   [`TeamProgress`] the [`MatchScore`] keeps. [`TeamVariables`] are what a side's places
//!   carry from one match of a run to the next. Survival's computer team is an
//!   [`EndlessTeam`], given its members as the match goes on.
//! - [`Training`] is what a fight of training mode adds: its rules, and its dummy, played as
//!   the [`TrainingMenu`] sets [`DummySettings`].
//! - [`Player`] holds what changes of each player: its state, where it is, how it moves
//!   and how far its animation has got. [`PlayerLook`] says what that shows.
//!
//! Each tick runs players' states over the character's compiled code, then moves them,
//! keeps them on the stage and has the camera follow, in that order.
//!
//! A [`FightState`] is a whole match: its [`Round`] goes through a round's phases, a round that
//! ends starts the next in place, and [`MatchScore`] counts them until a side has won.
//!
//! Only what a rollback has to save is here. Esc and its fade belong to whoever shows the
//! fight, and a tick asks for nothing: what it wants is in the state.
//!
//! [`FightState::digest`] is a hash of that state, the same on every target, which two machines
//! playing one match compare to know they still agree. Each type of the state mixes
//! itself into a [`StateHasher`] as a [`StateDigest`].

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod after_image;
mod announcements;
mod attack;
mod being_hit;
mod bounds;
mod button_source;
mod clipboard;
mod combo_count;
mod data_crate_digests;
mod dust;
mod endless_team;
mod explod;
mod facing;
mod fight_characters;
mod fight_colors;
mod fight_input;
mod fight_pause;
mod fight_rumble;
mod fight_screen;
mod fight_sound;
mod fight_state;
mod fight_tick;
mod game_animation;
mod get_hit;
mod guard_states;
mod helper;
mod hit_check;
mod hit_controllers;
mod hit_definition;
mod hit_resolution;
mod hold;
mod movement;
mod opponent;
mod palette_effect;
mod palette_remap;
mod player;
mod player_drawing;
mod player_look;
mod player_push;
mod player_size;
mod player_slots;
mod projectile;
mod projectile_hits;
mod room_places;
mod round;
mod round_cover;
mod round_ending;
mod round_flow;
mod round_stage;
mod run_order;
mod screen_shake;
mod shown_effects;
mod slow_motion;
mod stage_scene;
mod state_controllers;
mod state_digest;
mod state_machine;
mod team;
mod team_life;
mod team_progress;
mod team_variables;
mod tick_scratch;
mod training;
mod trigger_answers;

pub use after_image::{
    AfterImage, AfterImageRecord, AfterImageShown, AfterImages, AFTER_IMAGES_RUN, AFTER_IMAGES_SHOWN,
    AFTER_IMAGE_RECORDS,
};
pub use announcements::{AnnouncementKind, Announcements, ShownAnnouncement, ANNOUNCEMENTS_SHOWN};
pub use attack::{Attack, Target};
pub use bounds::{body_distance_x, screen_limits};
pub use button_source::{ButtonSource, NoOtherButtons};
pub use clipboard::{Clipboard, Clipboards, CLIPBOARD_LINES, CLIPBOARD_LINE_ROOM};
pub use endless_team::{EndlessMember, EndlessTeam, ENDLESS_SEATS};
pub use explod::{
    Explod, ExplodAnimations, ExplodBlending, PlayerInSlot, EXPLODS_SHOWN, EXPLOD_STAYS, EXPLOD_UNTIL_ITS_ACTION_ENDS,
};
pub use facing::Facing;
pub use fight_characters::FightCharacters;
pub use fight_colors::{EnvironmentColor, FightColors};
pub use fight_input::FightInput;
pub use fight_pause::{FightPauses, MoveTimes, PauseKind};
pub use fight_rumble::FightRumble;
pub(crate) use fight_screen::FightScreenShown;
pub use fight_screen::{
    Announcement, BarElements, BarSpan, ComboHits, ComboState, FaceState, FightScreenCombo, FightScreenDefinition,
    FightScreenFace, FightScreenFiles, FightScreenLayer, FightScreenLayout, FightScreenName, FightScreenRound,
    FightScreenState, FightScreenTeammates, FightScreenTime, FightScreenTimeState, FightScreenWinIcons, LayoutParts,
    LifeBar, LifeBarState, NameState, PowerBar, PowerBarState, RoundEndSounds, TeammatePlace, TeammatesState, WinIcon,
    WinIconPlaces, WinIconsState, BACKGROUND_ELEMENT_COUNT, FACE_BACKGROUND_ELEMENT_COUNT, NUMBERED_ROUNDS,
    POWER_PER_LEVEL,
};
pub use fight_sound::{
    FightSound, FightSoundChannel, FightSoundFile, FightSoundPan, FightSoundStop, SoundSource, StoppedSounds,
    AFTER_EVERY_REQUEST,
};
pub use fight_state::{FightData, FightRules, FightState, LAYERED_SPRITES_SHOWN};
pub use game_animation::GameAnimation;
pub use get_hit::GetHit;
pub use guard_states::is_common_guard_state;
pub use helper::Helper;
pub use hit_check::HitCheck;
pub use hit_definition::{HitDefinition, HitSound, HitVelocity, Shake, Spark};
pub use hold::{HeldFacing, Hold, HoldTime};
/// Where an explod is: on the stage or on the screen.
pub use mugen_states::ExplodSpace;
pub use palette_effect::{ChannelValues, PaletteColors, PaletteEffect, FULL_CHANNEL};
pub use palette_remap::{PaletteRemap, PaletteRemaps, PALETTE_REMAPS};
pub use player::{HitBySlot, HitOverrideSlot, Player, PlayerWidth, HIT_BY_SLOTS, HIT_OVERRIDE_SLOTS, RANDOM_QUOTE};
pub use player_drawing::PlayerDrawing;
pub use player_look::{character_scale, shadow_of, CastShadow, PlayerLook, SpriteLook, SpritePlacement};
pub use player_size::{BodyWidth, PlayerSize};
pub use player_slots::{PlayerSlots, FEWEST_HELPERS, MOST_HELPERS, MOST_PLAYER_SLOTS};
pub use projectile::{
    Projectile, ProjectileBounds, ProjectileContact, ProjectileContactKind, ProjectilePhase, NO_PROJECTILE_ACTION,
    PROJECTILES_PER_PLAYER,
};
pub use round::{MatchOutcome, MatchScore, Round, RoundPhase, WonRound, WonRounds};
pub use round_ending::RoundResult;
pub use run_order::RunOrder;
pub use screen_shake::ScreenShake;
pub use slow_motion::SlowMotion;
pub use stage_scene::{StageScene, StageSceneKind};
pub(crate) use state_digest::{digest_fields, digest_variants};
pub use state_digest::{StateDigest, StateHasher};
pub use team::{other_side, HIGHEST_AI_LEVEL, LOWEST_AI_LEVEL, PERSON_AI_LEVEL};
pub use team::{
    Controller, EndlessSeats, RootPlayer, TeamMember, Teams, ENDLESS_WINS_NEEDED, FEWEST_TURNS_MEMBERS,
    MOST_CHARACTERS, MOST_ROOTS_A_SIDE, MOST_ROOT_PLAYERS, MOST_TEAM_MEMBERS, PERSON_COUNT, SIDE_COUNT,
};
pub use team_life::{
    match_life_multipliers, round_life_recovery, survival_turns_life, team_life_multipliers, LifeRecovery,
    TEAM_LIFE_RECOVERY,
};
pub use team_progress::TeamProgress;
pub use team_variables::{KeptVariables, TeamVariables};
pub use training::{
    ButtonJam, DummyControl, DummyDistance, DummySettings, DummyStance, GuardMode, Training, TrainingMenu,
    TrainingMenuItem, TrainingMenuMove, TrainingRules,
};
