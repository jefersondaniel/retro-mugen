//! [`FightState`]: everything in a fight that changes from tick to tick.

use mugen_backgrounds::BackgroundState;
use mugen_characters::CharacterData;
use mugen_commands::CommandRoom;
use mugen_expressions::{cell, MoveType};
use mugen_geometry::{LocalScale, Size, StageSpace, Vec2};
use mugen_input::ButtonSet;
use mugen_random::Random;
use mugen_stages::{Camera, CameraRules, CameraView, PlayerSpace, StageDefinition, StagePlayer};
use mugen_states::Assertions;

use crate::announcements::Announcements;
use crate::bounds::{body_distance_x, screen_limits};
use crate::clipboard::Clipboards;
use crate::explod::{Explod, EXPLODS_SHOWN};
use crate::fight_colors::FightColors;
use crate::fight_rumble::FightRumble;
use crate::fight_tick::{FightTick, FightWorld};
use crate::round::{Round, RoundPhase};
use crate::round_flow::RoundStep;
use crate::screen_shake::ScreenShake;
use crate::team::other_side;
use crate::team_life::{match_life_multipliers, round_life_recovery, scaled_life};
use crate::team_variables::{KeptVariables, TeamVariables};
use crate::tick_scratch::TickScratch;
use crate::training::DummySight;
use crate::{
    AfterImages, ButtonSource, ComboHits, Controller, DummyControl, DummySettings, EndlessMember, EndlessTeam,
    FightCharacters, FightInput, FightPauses, FightScreenDefinition, FightScreenLayout, FightScreenShown,
    FightScreenState, FightSound, FightSoundPan, FightSoundStop, GameAnimation, HitCheck, LifeRecovery, MatchScore,
    NoOtherButtons, Player, PlayerSlots, RootPlayer, RoundResult, StageScene, StateDigest, StateHasher, Teams,
    Training, TrainingRules, WonRound, MOST_CHARACTERS, MOST_ROOT_PLAYERS, PERSON_COUNT, SIDE_COUNT,
};

/// A round's timer that never runs out.
const NO_TIME_LIMIT: i32 = -1;
/// How near the screen's edge behind it training's cooperative dummy counts as at the edge, where
/// it walks back no further: 10 units of a game [`SCREEN_EDGE_REFERENCE_WIDTH`] wide, the same
/// share of the screen at any width. Follows Ikemen-GO's training script.
const SCREEN_EDGE_DISTANCE: f64 = 10.0;
/// The width of the game [`SCREEN_EDGE_DISTANCE`] is written for.
const SCREEN_EDGE_REFERENCE_WIDTH: f64 = 320.0;

/// Whether training's cooperative dummy, `behind` game units from the screen's edge behind its
/// body, is at that edge in a game `game_width` wide.
fn dummy_at_screen_edge(behind: f64, game_width: u32) -> bool {
    behind <= SCREEN_EDGE_DISTANCE * game_width as f64 / SCREEN_EDGE_REFERENCE_WIDTH
}

/// `Super.TargetDefenceMul` when `mugen.cfg` doesn't say. Follows Ikemen-GO, whose default is the
/// stock `mugen.cfg`'s.
const STOCK_SUPER_TARGET_DEFENCE_MULTIPLIER: f32 = 1.5;
/// [`FightRules::ai_partner_keeps_fighting`] when `[Options] Team.LoseOnKO` is not written: the
/// side loses with its person, whatever its computer partner, as the game's settings read an
/// unwritten key. Follows Ikemen-GO, whose default configuration sets `Simul.LoseOnKO`.
const AI_PARTNER_KEEPS_FIGHTING_WHEN_UNWRITTEN: bool = false;
/// The draws survival allows: none, so a double knockout or a time over ends the run. Follows
/// Ikemen-GO.
const SURVIVAL_DRAWS_ALLOWED: i32 = 0;
/// The length of the bars [`FightState::skip_intro`] closes: none, so they have closed already.
const BARS_CLOSED_AT_ONCE: i32 = 0;

/// Room for the sounds of a tick, which is more than state code asks for, so that a tick
/// allocates nothing: two for each player a fight can hold, a voice and a hit. More than this
/// only grows it.
const SOUNDS_PER_TICK: usize = 2 * crate::MOST_PLAYER_SLOTS;
/// Room for the stops of a tick: one for each player, which is what being hit stops.
const SOUND_STOPS_PER_TICK: usize = crate::MOST_PLAYER_SLOTS;
/// Room for the rumbles a tick asks for: a pad each, a few times.
const RUMBLES_PER_TICK: usize = 8;
/// Room for the pans of a tick (`SndPan`): one for each player, as for the stops. More than this
/// only grows it.
const SOUND_PANS_PER_TICK: usize = crate::MOST_PLAYER_SLOTS;

/// The `ID` of the root player in `slot`: after one for each helper slot, in the order root
/// players are made. Follows Ikemen-GO.
pub(crate) fn root_id(helpers: usize, slot: usize) -> i32 {
    (helpers + slot) as i32
}

/// The `ID` of a match's first helper: after the root players'.
fn first_helper_id(helpers: usize, root_count: usize) -> i32 {
    root_id(helpers, root_count)
}

/// `BackEdgeBodyDist` of `player`, whose character has `scale` game units per unit of its own
/// coordinates, the screen's limits being `limits`: from the back of its body, as `Width`'s edge
/// gives it, to the screen's edge behind it, in game units.
fn back_edge_body_distance(player: &Player, scale: f64, limits: (f32, f32)) -> f64 {
    let (left, right) = (f64::from(limits.0), f64::from(limits.1));
    let to_the_edge = if player.facing.is_left() {
        right - player.position.x
    } else {
        player.position.x - left
    };
    to_the_edge - f64::from(player.width.edge_back) * scale
}

/// `LayeredSpriteMax` of the stock `mugen.cfg`: the most sprites sorted by priority a fight's
/// frame draws, unless its [`FightRules`] say otherwise.
pub const LAYERED_SPRITES_SHOWN: usize = 256;

/// What `mugen.cfg`'s `[Rules]` and `[Config]` say of a fight, beyond its round's time.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FightRules {
    /// `Super.TargetDefenceMul`: the defence multiplier a super pause that says `p2defmul = 0`
    /// uses for its player's targets.
    pub super_target_defence_multiplier: f32,
    /// `HelperMax`: how many helpers the whole fight can have at once, from
    /// [`FEWEST_HELPERS`](crate::FEWEST_HELPERS) to [`MOST_HELPERS`](crate::MOST_HELPERS).
    pub helper_maximum: usize,
    /// `ExplodMax`: how many explods the whole fight shows at once, its hit sparks, dust and
    /// super pauses' charges among them. Past it, none is made.
    pub explod_maximum: usize,
    /// `PlayerProjectileMax`: how many projectiles each root player has at once, its helpers'
    /// among them. Past it, a `Projectile` fires nothing.
    pub projectile_maximum: usize,
    /// `AfterImageMax`: how many after-images the fight runs at once, players' and projectiles'
    /// together. Past it, one that would start doesn't.
    pub after_image_maximum: usize,
    /// `LayeredSpriteMax`: how many of the sprites sorted by priority a frame draws, the first
    /// asked for first. It changes nothing in the fight, only what shows of it.
    pub layered_sprite_maximum: usize,
    /// A demo fight while the title waits. Follows Ikemen-GO: it starts as any fight does, its
    /// timer and power as they would be; what differs is the round's, which knocks nobody out and
    /// calls neither itself nor the fight. The time running out and the win or draw are announced.
    pub demo: bool,
    /// `[Options] Life`: each player's life is its character's times this, in percent. Follows
    /// Ikemen-GO.
    pub life_percent: i32,
    /// `[Options] Team.1VS2Life`: in percent, what the life of a lone player facing a team, in
    /// Simul or in turns, is multiplied by besides [`life_percent`](Self::life_percent). Every
    /// other side keeps its life. Follows Ikemen-GO.
    pub single_against_simul_life: i32,
    /// `[Options] Team.LoseOnKO`, as read: true for 0. Follows Ikemen-GO: with it set, a side
    /// loses once its person is knocked out, whatever its computer partner; with 0, the side
    /// fights on while any of its players stands.
    pub ai_partner_keeps_fighting: bool,
    /// A fight of training mode: nobody is knocked out, the timer doesn't run, players fill up
    /// when idle, and the dummy is played as its menu says. See [`Training`](crate::Training).
    pub training: Option<TrainingRules>,
    /// How many ticks the fight runs a second, which `TicksPerSecond` answers: the game speed
    /// the fight is played at. The fight itself runs a tick at a time, whatever it is.
    pub ticks_per_second: u32,
    /// `[Debug] AllowDebugMode` or `Debug` other than 0: the debug display can show players'
    /// clipboards, so the fight keeps them. It changes nothing else in the fight.
    pub keeps_clipboards: bool,
}

/// The ticks a second of a fight at the stock game speed.
const NORMAL_TICKS_PER_SECOND: u32 = 60;

impl Default for FightRules {
    /// What is used when `mugen.cfg` doesn't say, and the stock `mugen.cfg`'s
    /// `HelperMax`, room for effects, `Life` and `Team.1VS2Life`; `Team.LoseOnKO` as when it is
    /// not written.
    fn default() -> Self {
        Self {
            super_target_defence_multiplier: STOCK_SUPER_TARGET_DEFENCE_MULTIPLIER,
            helper_maximum: crate::MOST_HELPERS,
            explod_maximum: EXPLODS_SHOWN,
            projectile_maximum: crate::PROJECTILES_PER_PLAYER,
            after_image_maximum: crate::AFTER_IMAGES_RUN,
            layered_sprite_maximum: crate::LAYERED_SPRITES_SHOWN,
            demo: false,
            life_percent: crate::team_life::FULL_LIFE_PERCENT,
            single_against_simul_life: crate::team_life::STOCK_SINGLE_AGAINST_SIMUL_LIFE,
            ai_partner_keeps_fighting: AI_PARTNER_KEEPS_FIGHTING_WHEN_UNWRITTEN,
            training: None,
            ticks_per_second: NORMAL_TICKS_PER_SECOND,
            keeps_clipboards: false,
        }
    }
}

/// What a fight reads and never changes.
#[derive(Clone, Copy)]
pub struct FightData<'a> {
    pub stage: &'a StageDefinition,
    pub fight_screen: &'a FightScreenDefinition,
    /// Every character of the fight, by the index [`teams`](Self::teams) gives them.
    pub characters: FightCharacters<'a>,
    /// `GameWidth`, what a fight's units are measured against. It comes from the game's
    /// files, not the screen, so peers share it.
    pub game_width: u32,
    /// `GameHeight`, from the same place.
    pub game_height: u32,
    /// Where game units land, which state code can ask about.
    pub player_space: PlayerSpace,
    /// Who fights: each root player's side, number, character, palette, and who plays it.
    pub teams: Teams,
    /// The side `IsHomeTeam` answers 1 for: the first in versus mode, the computer's in arcade.
    /// It decides nothing else. Follows Ikemen-GO: a match both sides win at once is a draw,
    /// whichever side is at home.
    pub home_side: usize,
    /// What `MatchNo` answers: arcade mode's match number, from 1, else 1.
    pub match_number: i32,
}

impl<'a> FightData<'a> {
    /// `characters` against each other on `stage`, each side's played by its person in the first
    /// palette, in versus mode's first match, in a game of `game_size`.
    pub fn versus(
        stage: &'a StageDefinition,
        fight_screen: &'a FightScreenDefinition,
        characters: [&'a CharacterData; SIDE_COUNT],
        game_size: Size,
    ) -> Self {
        Self {
            stage,
            fight_screen,
            characters: FightCharacters::new(characters),
            game_width: game_size.width,
            game_height: game_size.height,
            player_space: stage.player_space(game_size),
            teams: Teams::versus(),
            home_side: 0,
            match_number: 1,
        }
    }

    /// The same fight of one against one, with what `AILevel` answers for each side's player:
    /// [`PERSON_AI_LEVEL`](crate::PERSON_AI_LEVEL) for its person to play it, else the level the computer plays it at.
    pub fn with_ai_levels(mut self, levels: [i32; SIDE_COUNT]) -> Self {
        for root in self.teams.roots_mut() {
            root.controller = Controller::from_ai_level(root.side, levels[root.side]);
        }
        self
    }

    /// The same fight of one against one, with the palette each side chose, from 1.
    pub fn with_palettes(mut self, palette_numbers: [i32; SIDE_COUNT]) -> Self {
        for root in self.teams.roots_mut() {
            root.palette_number = palette_numbers[root.side];
        }
        self
    }

    /// What the stage's coordinates are worth in game units.
    pub fn stage_scale(&self) -> LocalScale<StageSpace> {
        self.stage.local_scale_in(self.game_width)
    }

    /// How far left on the stage, in game units, the stage's own wall is, which a projectile's
    /// stage bound counts from: the camera's `boundleft`, less half of what the screen shows at the
    /// stage's `zoomout`. Follows Ikemen-GO: as far as the screen's left edge can ever go.
    pub fn stage_wall_left(&self) -> f64 {
        let bound = self.stage_scale().length_to_game(self.stage.camera.bound_left as f64);
        bound - self.half_width_zoomed_out()
    }

    /// How far right on the stage, in game units, the stage's own wall is: as for
    /// [`stage_wall_left`](Self::stage_wall_left), from `boundright`.
    pub fn stage_wall_right(&self) -> f64 {
        let bound = self.stage_scale().length_to_game(self.stage.camera.bound_right as f64);
        bound + self.half_width_zoomed_out()
    }

    /// Half of what the screen shows across at the stage's `zoomout`, in game units.
    fn half_width_zoomed_out(&self) -> f64 {
        self.game_width as f64 / self.stage.camera.zoom_out as f64 / 2.0
    }

    /// How many rounds each side needs to win the match: `match.wins`, or under team rules as
    /// many as the other side has members, if it fights in turns.
    pub fn wins_needed(&self) -> [i32; SIDE_COUNT] {
        self.teams.wins_needed(self.fight_screen.round.match_wins)
    }

    /// How many draws the match allows: `match.maxdrawgames`, whoever fights, but none in
    /// survival, where a draw ends the run. Follows Ikemen-GO, which holds every kind of team to
    /// the same number, and sets survival's to 0.
    pub fn draws_allowed(&self) -> i32 {
        if (0..SIDE_COUNT).any(|side| self.teams.is_endless(side)) {
            SURVIVAL_DRAWS_ALLOWED
        } else {
            self.fight_screen.round.max_draw_games
        }
    }

    /// Whether `draws` draws are more than the match allows, which makes a drawn round a win for
    /// both sides. A negative `match.maxdrawgames` allows any number, as the stock file says.
    pub fn draws_count_as_wins(&self, draws: i32) -> bool {
        let allowed = self.draws_allowed();
        allowed >= 0 && draws > allowed
    }

    /// What a side gets back of its life when it wins a round: some under team rules, otherwise
    /// nothing, as every round starts with full life.
    pub fn life_recovery(&self) -> Option<LifeRecovery> {
        round_life_recovery(&self.teams)
    }

    /// Where the stage starts the player of `player_number`, from 1.
    pub fn stage_start(&self, player_number: usize) -> &'a StagePlayer {
        &self.stage.players[player_number - 1]
    }
}

/// Everything in a fight that changes from tick to tick, and nothing else: no files,
/// handles or references. Saving a tick for rollback is a copy of this value, and
/// [`clone_from`](Clone::clone_from) over an older copy allocates nothing.
///
/// A tick can run again after a late input, so it asks nobody for anything. What it wants
/// heard is a value here, [`sounds`](Self::sounds), for whoever shows the fight to carry out.
///
/// A tick moves things much in the order Ikemen-GO does: the pauses and the stage, then the
/// round, the players one after another, what they fired, the hits between them, the camera, and
/// the effects last; the fight screen and the announcements follow what that left. A match is one
/// fight: a round that ends starts the next in place, and the fight is over once
/// [`score`](Self::score) has a winner.
#[derive(PartialEq, Debug)]
pub struct FightState {
    pub tick: u32,
    /// Each root player's buttons, with what was held on the tick before.
    pub input: FightInput,
    /// The game's one generator, for as long as the fight lasts.
    pub random: Random,
    pub background: BackgroundState,
    pub camera: Camera,
    /// The stage's camera rules in game units, which don't change in a fight: worked out as it
    /// starts, not on each tick.
    pub camera_rules: CameraRules,
    /// The root players, then their helpers.
    pub players: PlayerSlots,
    /// The flags state code set for the whole fight on the last tick.
    pub assertions: Assertions,
    pub fight_screen: FightScreenState,
    /// The layout each side's part of the fight screen follows, which the teams fix for the
    /// match: worked out as it starts, not on each tick.
    pub fight_screen_layouts: [FightScreenLayout; SIDE_COUNT],
    pub pauses: FightPauses,
    /// What the last tick asked to hear.
    pub sounds: Vec<FightSound>,
    /// What the last tick asked to stop hearing, which comes before its sounds.
    pub sound_stops: Vec<FightSoundStop>,
    /// The new pans the last tick gave sounds already playing (`SndPan`), which few characters
    /// ask for. It has its room from the start all the same, so that neither the first pan nor a
    /// save over a copy made before it allocates.
    pub sound_pans: Vec<FightSoundPan>,
    /// What the last tick asked pads to do.
    pub rumbles: Vec<FightRumble>,
    /// What `GameMakeAnim` shows, for as long as it does. What it shows counts as explods do
    /// against `ExplodMax`, so its room is that.
    pub game_animations: Vec<GameAnimation>,
    /// What players and the fight show by themselves, and the sparks of hits. Its room is
    /// `ExplodMax`, which [`rules`](Self::rules) say.
    pub explods: Vec<Explod>,
    /// The after-images that run, of players and projectiles. Its room is `AfterImageMax`.
    pub after_images: AfterImages,
    /// `BGPalFX`, `AllPalFX` and `EnvColor`.
    pub colors: FightColors,
    /// What each side's hits did this tick, for its combo counter.
    pub combo_hits: [ComboHits; SIDE_COUNT],
    pub shake: ScreenShake,
    /// Room for finding hits. It holds nothing a save needs.
    pub hit_check: HitCheck,
    pub round: Round,
    pub score: MatchScore,
    pub announcements: Announcements,
    /// Ticks on the timer a round starts with, from `mugen.cfg`.
    pub round_time: i32,
    pub rules: FightRules,
    /// Whether this tick started a round, which stops every sound still playing.
    pub stops_sounds: bool,
    /// The `ID` the next helper takes. Those before are the helpers' slots', then the root
    /// players', and none is taken again in a match.
    pub next_player_id: i32,
    /// The scene the stage shows once the match is over, if any.
    pub stage_scene: Option<StageScene>,
    /// What each side's places keep past their characters' persist indexes: what they came into
    /// the match with, and what each member of a team that fights in turns left with.
    ///
    /// Boxed, as it is several kilobytes that ticks don't read: inline it would set the rest of
    /// the state, which every tick reads, apart, on more pages and cache lines than it needs on
    /// the slowest targets, where a tick's data starts out of the caches.
    pub team_variables: Box<[TeamVariables; SIDE_COUNT]>,
    /// Training's dummy and rules, in a fight of training mode.
    pub training: Option<Training>,
    /// What `DisplayToClipboard` and `AppendToClipboard` wrote for each player, kept when the
    /// rules say. Nothing in the fight reads it: only the debug display shows it.
    pub clipboards: Clipboards,
    scratch: TickScratch,
}

impl Clone for FightState {
    fn clone(&self) -> Self {
        Self {
            tick: self.tick,
            input: self.input,
            random: self.random,
            background: self.background.clone(),
            camera: self.camera,
            camera_rules: self.camera_rules,
            players: self.players.clone(),
            assertions: self.assertions,
            fight_screen: self.fight_screen,
            fight_screen_layouts: self.fight_screen_layouts,
            pauses: self.pauses,
            sounds: {
                // With the room it has, so that saving over it allocates nothing.
                let mut sounds = Vec::with_capacity(self.sounds.capacity());
                sounds.extend_from_slice(&self.sounds);
                sounds
            },
            sound_stops: {
                let mut stops = Vec::with_capacity(self.sound_stops.capacity());
                stops.extend_from_slice(&self.sound_stops);
                stops
            },
            sound_pans: {
                let mut pans = Vec::with_capacity(self.sound_pans.capacity());
                pans.extend_from_slice(&self.sound_pans);
                pans
            },
            rumbles: {
                let mut rumbles = Vec::with_capacity(self.rumbles.capacity());
                rumbles.extend_from_slice(&self.rumbles);
                rumbles
            },
            game_animations: {
                let mut animations = Vec::with_capacity(self.game_animations.capacity());
                animations.extend_from_slice(&self.game_animations);
                animations
            },
            explods: {
                let mut explods = Vec::with_capacity(self.explods.capacity());
                explods.extend_from_slice(&self.explods);
                explods
            },
            after_images: self.after_images.clone(),
            colors: self.colors,
            combo_hits: self.combo_hits,
            shake: self.shake,
            hit_check: self.hit_check.clone(),
            round: self.round,
            score: self.score.clone(),
            announcements: self.announcements,
            round_time: self.round_time,
            rules: self.rules,
            stops_sounds: self.stops_sounds,
            next_player_id: self.next_player_id,
            stage_scene: self.stage_scene,
            team_variables: self.team_variables.clone(),
            training: self.training,
            clipboards: self.clipboards.clone(),
            scratch: TickScratch::default(),
        }
    }

    /// Naming every field means a new one can't be left out of a save.
    fn clone_from(&mut self, source: &Self) {
        let Self {
            tick,
            input,
            random,
            background,
            camera,
            camera_rules,
            players,
            assertions,
            fight_screen,
            fight_screen_layouts,
            pauses,
            sounds,
            sound_stops,
            sound_pans,
            rumbles,
            game_animations,
            explods,
            after_images,
            colors,
            combo_hits,
            shake,
            hit_check,
            round,
            score,
            announcements,
            round_time,
            rules,
            stops_sounds,
            next_player_id,
            stage_scene,
            team_variables,
            training,
            clipboards,
            scratch: _,
        } = source;
        self.tick = *tick;
        self.input = *input;
        self.random = *random;
        self.background.clone_from(background);
        self.camera = *camera;
        self.camera_rules = *camera_rules;
        self.players.clone_from(players);
        self.assertions = *assertions;
        self.fight_screen = *fight_screen;
        self.fight_screen_layouts = *fight_screen_layouts;
        self.pauses = *pauses;
        self.sounds.clone_from(sounds);
        self.sound_stops.clone_from(sound_stops);
        self.sound_pans.clone_from(sound_pans);
        self.rumbles.clone_from(rumbles);
        self.game_animations.clone_from(game_animations);
        self.explods.clone_from(explods);
        self.after_images.clone_from(after_images);
        self.colors = *colors;
        self.combo_hits = *combo_hits;
        self.shake = *shake;
        self.hit_check.clone_from(hit_check);
        self.round = *round;
        self.score.clone_from(score);
        self.announcements = *announcements;
        self.round_time = *round_time;
        self.rules = *rules;
        self.stops_sounds = *stops_sounds;
        self.next_player_id = *next_player_id;
        self.stage_scene = *stage_scene;
        *self.team_variables = **team_variables;
        self.training = *training;
        self.clipboards.clone_from(clipboards);
    }
}

/// What [`clone_from`](Clone::clone_from) copies, but for what only tells the host what to do
/// and what holds nothing from one tick to another.
impl StateDigest for FightState {
    fn digest_into(&self, hasher: &mut StateHasher) {
        let Self {
            tick,
            input,
            random,
            background,
            camera,
            camera_rules,
            players,
            assertions,
            fight_screen,
            fight_screen_layouts,
            pauses,
            // What the host is to play, stop, pan and rumble: a tick empties them before it
            // starts, and nothing in the fight reads them back.
            sounds: _,
            sound_stops: _,
            sound_pans: _,
            rumbles: _,
            game_animations,
            explods,
            after_images,
            colors,
            combo_hits,
            shake,
            // Room for finding hits, made again on each tick: a save doesn't copy it.
            hit_check: _,
            round,
            score,
            announcements,
            round_time,
            rules,
            // A notice to the host that the round started again, cleared before the next tick.
            stops_sounds: _,
            next_player_id,
            stage_scene,
            team_variables,
            training,
            // For the debug display only: nothing in the fight reads it.
            clipboards: _,
            // Room a tick works in, holding nothing from one tick to another.
            scratch: _,
        } = self;
        tick.digest_into(hasher);
        input.digest_into(hasher);
        random.digest_into(hasher);
        background.digest_into(hasher);
        camera.digest_into(hasher);
        camera_rules.digest_into(hasher);
        players.digest_into(hasher);
        assertions.digest_into(hasher);
        fight_screen.digest_into(hasher);
        fight_screen_layouts.digest_into(hasher);
        pauses.digest_into(hasher);
        game_animations.digest_into(hasher);
        explods.digest_into(hasher);
        after_images.digest_into(hasher);
        colors.digest_into(hasher);
        combo_hits.digest_into(hasher);
        shake.digest_into(hasher);
        round.digest_into(hasher);
        score.digest_into(hasher);
        announcements.digest_into(hasher);
        round_time.digest_into(hasher);
        rules.digest_into(hasher);
        next_player_id.digest_into(hasher);
        stage_scene.digest_into(hasher);
        team_variables.digest_into(hasher);
        match training {
            None => false.digest_into(hasher),
            Some(training) => {
                true.digest_into(hasher);
                training.digest_into(players, hasher);
            }
        }
    }
}

impl StateDigest for FightRules {
    fn digest_into(&self, hasher: &mut StateHasher) {
        let Self {
            super_target_defence_multiplier,
            helper_maximum,
            explod_maximum,
            projectile_maximum,
            after_image_maximum,
            // Read by whoever draws the fight only.
            layered_sprite_maximum: _,
            demo,
            life_percent,
            single_against_simul_life,
            ai_partner_keeps_fighting,
            training,
            ticks_per_second,
            // Whether this machine's debug display may show clipboards: the fight plays the same.
            keeps_clipboards: _,
        } = self;
        super_target_defence_multiplier.digest_into(hasher);
        helper_maximum.digest_into(hasher);
        explod_maximum.digest_into(hasher);
        projectile_maximum.digest_into(hasher);
        after_image_maximum.digest_into(hasher);
        demo.digest_into(hasher);
        life_percent.digest_into(hasher);
        single_against_simul_life.digest_into(hasher);
        ai_partner_keeps_fighting.digest_into(hasher);
        training.digest_into(hasher);
        ticks_per_second.digest_into(hasher);
    }
}

impl FightState {
    /// Starts a match, which holds `random` until it ends. `round_time` is `mugen.cfg`'s, in
    /// counts of the timer.
    pub fn new(data: FightData, random: Random, round_time: i32) -> Self {
        let rules = FightRules::default();
        let players = Self::starting_players(&data, rules);
        let round_time = data.fight_screen.time.round_ticks(round_time);
        let slots = players.len();
        let root_count = players.root_count();
        Self {
            tick: 0,
            input: FightInput::default(),
            random,
            background: Self::starting_background(&data),
            camera: Self::starting_camera(&data),
            camera_rules: Self::camera_rules(&data),
            fight_screen: FightScreenState::new(players.roots()),
            fight_screen_layouts: FightScreenLayout::of_each_side(&data.teams),
            players,
            assertions: Assertions::NONE,
            pauses: FightPauses::default(),
            sounds: Vec::with_capacity(SOUNDS_PER_TICK),
            sound_stops: Vec::with_capacity(SOUND_STOPS_PER_TICK),
            sound_pans: Vec::with_capacity(SOUND_PANS_PER_TICK),
            rumbles: Vec::with_capacity(RUMBLES_PER_TICK),
            game_animations: Vec::with_capacity(rules.explod_maximum),
            explods: Vec::with_capacity(rules.explod_maximum),
            after_images: AfterImages::with_room(rules.after_image_maximum),
            colors: FightColors::default(),
            combo_hits: [ComboHits::default(); SIDE_COUNT],
            shake: ScreenShake::default(),
            hit_check: HitCheck::with_room(slots, root_count, rules.projectile_maximum),
            round: Round::new(round_time),
            score: MatchScore::new(&data.teams, data.wins_needed()),
            announcements: Announcements::default(),
            round_time,
            rules,
            stops_sounds: false,
            next_player_id: first_helper_id(slots - root_count, root_count),
            stage_scene: None,
            team_variables: Box::new([TeamVariables::default(); SIDE_COUNT]),
            training: None,
            clipboards: Clipboards::default(),
            scratch: TickScratch::default(),
        }
    }

    /// The same match, under `rules`, before it starts: with room for the helpers they allow, and
    /// the life they give each player.
    pub fn with_rules(mut self, data: FightData, rules: FightRules) -> Self {
        let helpers = rules.helper_maximum.clamp(crate::FEWEST_HELPERS, crate::MOST_HELPERS);
        self.rules = FightRules {
            helper_maximum: helpers,
            ..rules
        };
        self.players = Self::starting_players(&data, self.rules);
        self.hit_check = HitCheck::with_room(self.players.len(), self.players.root_count(), rules.projectile_maximum);
        // The room the rules give is reserved now, so that a tick fills it and allocates nothing.
        self.explods = Vec::with_capacity(rules.explod_maximum);
        self.after_images = AfterImages::with_room(rules.after_image_maximum);
        self.next_player_id = first_helper_id(helpers, self.players.root_count());
        self.fight_screen = FightScreenState::new(self.players.roots());
        if rules.training.is_some() {
            self.round_time = NO_TIME_LIMIT;
            self.round.time_left = NO_TIME_LIMIT;
        }
        // A demo fight starts as any other: see `FightRules::demo`.
        self.training = rules
            .training
            .map(|training| Training::new(data.teams.leader_of(training.dummy_side), training));
        // Room for every player's clipboard, made now when a character of the fight writes one,
        // or when an endless team's characters come later, while the fight runs, so that the
        // first tick one writes allocates nothing.
        let writes_clipboards = data
            .characters
            .iter()
            .any(|character| character.states.writes_clipboards());
        let characters_come_later = (0..SIDE_COUNT).any(|side| data.teams.is_endless(side));
        let room = if writes_clipboards || characters_come_later {
            self.players.len()
        } else {
            0
        };
        self.clipboards = Clipboards::new(rules.keeps_clipboards, room);
        self
    }

    /// How training's dummy is played, in a fight of training mode.
    pub fn training_dummy(&self) -> Option<DummySettings> {
        self.training.map(|training| training.dummy)
    }

    /// Whether the round is being fought: past its intro, and not yet decided.
    pub fn is_fought(&self) -> bool {
        self.round.phase() == RoundPhase::Fight
    }

    /// The way of winning the win icon of `side`'s `place`, from 0, shows: how it won that round.
    /// Follows Ikemen-GO: a win's icon comes as its round's win poses start, and a side that
    /// didn't win the round gets none.
    pub fn win_shown(&self, side: usize, place: usize) -> Option<WonRound> {
        self.score.won_rounds[side].as_slice().get(place).copied()
    }

    /// Whether the next tick runs the players and reads buttons: the match goes on, and the slow
    /// motion of a knockout doesn't hold that tick back. Asked between ticks; nothing changes.
    pub fn next_tick_reads_buttons(&self) -> bool {
        self.plays_on() && self.round.slow_motion.is_off_next_tick()
    }

    /// Whether the match goes on: it has no winner yet, or a scene plays on its stage. Once it is
    /// over, a tick only counts itself.
    fn plays_on(&self) -> bool {
        !self.score.is_over() || self.stage_scene.is_some()
    }

    /// Training's dummy is played as `settings` say from the next tick. Only the settings change:
    /// its cooperative script goes on as it was, its pause between jam presses and the walk it is
    /// on included, so another jam button is first pressed when the pause runs out. What it holds
    /// is worked out afresh each tick anyway. Follows Ikemen-GO, whose menu only writes the new
    /// setting.
    pub fn set_training_dummy(&mut self, settings: DummySettings) {
        let Some(training) = &mut self.training else {
            return;
        };
        training.dummy = settings;
        // Who plays the dummy is its menu's to say, and its helpers were told as they were made.
        let level = settings.computer_level();
        let side = self.players[training.dummy_slot].side;
        for player in self.players.reached_mut() {
            if player.side == side {
                player.cells[cell::COMPUTER_LEVEL] = level;
            }
        }
    }

    /// The root players, and free slots with room for the helpers `rules` allow, of any of them.
    /// Every slot has room for the cells and commands of the fight's largest character, so that
    /// a member of a team coming in allocates nothing.
    fn starting_players(data: &FightData, rules: FightRules) -> PlayerSlots {
        let helpers = rules.helper_maximum;
        let cells = data.characters.most_cells();
        let command_room = Self::command_room(data);
        let command_lists = data.teams.roots().len();
        let players = data.teams.roots().iter().enumerate().map(|(slot, root)| {
            let mut player = Player::root_slot(cells, command_lists, command_room, rules.projectile_maximum);
            Self::start_root(&mut player, data, rules, slot, *root, root_id(helpers, slot));
            player
        });
        PlayerSlots::new(players, helpers, cells, command_room)
    }

    /// The room a player's commands need for the command list of any of the fight's characters.
    fn command_room(data: &FightData) -> CommandRoom {
        CommandRoom::for_lists(data.characters.iter().map(|character| &character.commands))
    }

    /// Starts the root player in `slot` again, as `root` says, with `id`: as its character and
    /// palette, where the stage starts its player number, facing the other side's leader, with the
    /// life `rules` give it. What a round keeps is the caller's to put back.
    pub(crate) fn start_root(
        player: &mut Player,
        data: &FightData,
        rules: FightRules,
        slot: usize,
        root: RootPlayer,
        id: i32,
    ) {
        let character = data.characters.get(root.character);
        player.start_again(
            &root,
            character,
            data.characters.most_cells(),
            data.stage_start(root.player_number),
            data.stage_scale(),
            data.game_width,
        );
        player.opponent = Some(data.teams.leader_of(other_side(root.side)));
        // Follows Ikemen-GO: the character's life, times the Life option and the team rules'
        // multiplier of its side.
        let multipliers = match_life_multipliers(&data.teams, rules.single_against_simul_life);
        let life = scaled_life(character.constants.life, multipliers[root.side], rules.life_percent);
        player.cells[cell::LIFE] = life;
        player.cells[cell::LIFE_MAXIMUM] = life;
        // The side's power is its leader's, out of what its leader's character can hold: in Simul
        // `PowerMax` answers the first player's, its partner's too.
        // - https://mugenguild.com/forum/topics/powermax-triggers-169770.msg2174296.html#msg2174296
        // - https://w.atwiki.jp/mugencns/pages/188.html
        // A side that fights in turns has one root player, its leader, whoever fights.
        let leader_character = data.teams.leader_character_of(slot, root.character);
        player.cells[cell::POWER_MAXIMUM] = data.characters.get(leader_character).constants.power;
        player.cells[cell::PALETTE_NUMBER] = root.palette_number;
        player.cells[cell::TICKS_PER_SECOND] = i32::try_from(rules.ticks_per_second).unwrap_or(i32::MAX);
        Self::set_root_cells(player, data, root);
        player.cells[cell::ID] = id;
    }

    /// What `root` answers about who it plays with, and for whoever plays it: `AILevel`, `IsHomeTeam`,
    /// `MatchNo`, `NumPartner` and `NumEnemy`. Helpers take them from their parents.
    fn set_root_cells(player: &mut Player, data: &FightData, root: RootPlayer) {
        // No player is told the computer plays it: what a character's files do when they are
        // told is the character's own computer player, which no fight runs. Who plays
        // it is kept beside, for a controller that asks what kind of fight this is.
        player.cells[cell::AI_LEVEL] = crate::PERSON_AI_LEVEL;
        player.cells[cell::COMPUTER_LEVEL] = root.controller.ai_level();
        player.cells[cell::IS_HOME_TEAM] = (root.side == data.home_side) as i32;
        player.cells[cell::MATCH_NUMBER] = data.match_number;
        player.cells[cell::PARTNER_COUNT] = data.teams.count_on(root.side) as i32 - 1;
        player.cells[cell::ENEMY_COUNT] = data.teams.count_on(other_side(root.side)) as i32;
    }

    /// The stage's background as it starts, placed and not yet moved. Follows Ikemen-GO: the stage
    /// moves once at the start of each tick that runs, and never before the first.
    fn starting_background(data: &FightData) -> BackgroundState {
        BackgroundState::new(&data.stage.background)
    }

    fn camera_rules(data: &FightData) -> CameraRules {
        CameraRules::new(
            &data.stage.camera,
            data.stage_scale(),
            mugen_geometry::Size::new(data.game_width, data.game_height),
            data.stage.camera_floor_on_screen(&data.player_space),
        )
        .with_screen_margins(data.stage_scale(), data.stage.screen_left, data.stage.screen_right)
    }

    fn starting_camera(data: &FightData) -> Camera {
        Camera::new(&data.stage.camera, data.stage_scale(), data.game_width)
    }

    /// Runs one tick with the buttons each person holds. A root player no person plays holds
    /// nothing: see [`tick_with`](Self::tick_with).
    pub fn tick(&mut self, data: &FightData, held: [ButtonSet; PERSON_COUNT]) {
        self.tick_with(data, held, &mut NoOtherButtons);
    }

    /// Runs one tick with the buttons each person holds, and those `others` hold for the root
    /// players no person plays.
    ///
    /// What the host is to play and stop comes from this tick alone, and the round's fade moves on
    /// whatever else happens. Once the match is over, that is all a tick does. Otherwise, follows
    /// Ikemen-GO: the slow motion of a knockout holds whole ticks back, and a tick it holds back
    /// moves nothing of the fight: no buttons are read, and the round, the stage, the pauses,
    /// the colours, the players and the fight screen stand still; it only hands the combo
    /// counters the hits it carries. A tick that runs runs whole: buttons, pauses, colours, the
    /// stage unless a pause stops it, then the round and the players, and the fight screen
    /// steps. The round end's calls count every tick, held ones too, and the announcements step
    /// on every tick, so slow motion stretches neither.
    pub fn tick_with(&mut self, data: &FightData, held: [ButtonSet; PERSON_COUNT], others: &mut impl ButtonSource) {
        self.sounds.clear();
        self.sound_stops.clear();
        self.sound_pans.clear();
        self.rumbles.clear();
        self.stops_sounds = false;
        if !self.plays_on() {
            self.tick = self.tick.saturating_add(1);
            return;
        }
        self.round.fade = self.round.fade.and_then(|fade| fade.stepped());
        self.round.bars = self.round.bars.and_then(|bars| bars.stepped());
        if self.tick == 0 {
            self.order_turns_at_start(data, held);
        }
        self.round.slow_motion.begin_tick();
        let runs = !self.round.slow_motion.holds_tick();
        for hits in &mut self.combo_hits {
            hits.added = 0;
            hits.damaged = false;
        }
        if runs {
            let by_root = self.held_by_roots(data, held, others);
            self.input = self.input.next(by_root);
            self.pauses.begin_tick(self.round.slow_motion.is_off());
            self.colors.begin_tick();
            if !self.pauses.stops_background() {
                self.background.step(&data.stage.background, &data.stage.animations);
            }
            let floor_shift = data.stage.floor_shift(self.background.elements(), data.game_width);
            if self.tick_players(data, floor_shift) == RoundStep::NextRound {
                self.start_next_round(data, held);
            }
            self.colors.end_tick();
        }
        self.call_round_end(data);
        let shown = FightScreenShown {
            drawn: self.shows_fight_screen(),
            teammate_places: std::array::from_fn(|side| data.teams.teammate_places(side)),
            round_ended: self.round.ended(data.fight_screen.round.over_hit_time),
        };
        self.fight_screen.step(
            data.fight_screen,
            self.fight_screen_layouts,
            &data.characters,
            self.players.roots(),
            &self.score,
            shown,
            self.tick,
            runs,
            self.combo_hits,
            &mut self.sounds,
        );
        self.announcements
            .step(&data.fight_screen.round, &data.fight_screen.animations);
        self.tick = self.tick.saturating_add(1);
    }

    /// What each root player holds, by slot: its person's buttons from `held`, or what `others`
    /// hold for it, with training's dummy's script as marked below.
    fn held_by_roots(
        &mut self,
        data: &FightData,
        held: [ButtonSet; PERSON_COUNT],
        others: &mut impl ButtonSource,
    ) -> [ButtonSet; MOST_ROOT_PLAYERS] {
        let fighting = self.is_fought();
        let mut by_root = [ButtonSet::EMPTY; MOST_ROOT_PLAYERS];
        for (root_held, root) in by_root.iter_mut().zip(self.players.roots()) {
            if let Controller::Person { input: person } = root.controller {
                *root_held = held[person];
            }
        }
        if let Some(training) = &self.training {
            let slot = training.dummy_slot;
            let own = by_root[slot];
            // The script holds for the dummy's root, as its own buttons do, so the helpers that
            // read its buttons read the script's too, as in Ikemen-GO. Its own buttons still
            // count: the script holds nothing against them.
            if let Some(dummy_held) = self.training_dummy_held(data, fighting, own) {
                by_root[slot] = own.union(dummy_held);
            }
        }
        others.hold(self, data, &mut by_root);
        by_root
    }

    /// What training's dummy holds, when its menu says its cooperative script plays it, which
    /// holds nothing outside the fight, its own buttons holding `own`. `None` when its person
    /// plays it, or the computer, whose buttons come from whoever holds them for the root players
    /// no person plays.
    ///
    /// Out of line, so that fights other than training's don't carry its code through their
    /// ticks: on the slowest targets a tick's code starts out of the caches.
    #[inline(never)]
    fn training_dummy_held(&mut self, data: &FightData, fighting: bool, own: ButtonSet) -> Option<ButtonSet> {
        let training = self.training.as_mut()?;
        let slot = training.dummy_slot;
        let settings = training.dummy;
        match settings.control {
            DummyControl::Manual | DummyControl::Computer => None,
            DummyControl::Cooperative if fighting => {
                let sight = self.dummy_sight(data, slot, own);
                let training = self.training.as_mut()?;
                let held = training.script.next(&settings, &sight);
                Some(held.relative_to_facing(self.players[slot].facing.is_left()))
            }
            DummyControl::Cooperative => {
                training.script.rest();
                Some(ButtonSet::EMPTY)
            }
        }
    }

    /// What training's dummy in `slot` sees as the tick starts, its own buttons holding `own`.
    fn dummy_sight(&self, data: &FightData, slot: usize, own: ButtonSet) -> DummySight {
        let dummy = &self.players[slot];
        // With no one to fight, it watches the other side's leader.
        let opponent = dummy
            .opponent
            .unwrap_or_else(|| self.players.leader_of(other_side(dummy.side)));
        let opponent = &self.players[opponent];
        let scale_of = |player: &Player| {
            data.characters
                .get(player.character)
                .local_scale_in(data.game_width)
                .game_units_per_local()
        };
        let (dummy_scale, opponent_scale) = (scale_of(dummy), scale_of(opponent));
        let limits = screen_limits(data, &self.camera);
        let dummy_edge = back_edge_body_distance(dummy, dummy_scale, limits);
        let opponent_edge = back_edge_body_distance(opponent, opponent_scale, limits);
        // Each velocity as its player faces, as `Vel X` reads it: of opposite signs, they move
        // the same way on the screen while they face each other.
        let velocity_as_faced = |player: &Player| player.velocity.x * player.facing.sign() as f64;
        let moving_alike = velocity_as_faced(dummy) * velocity_as_faced(opponent) < 0.0;
        let attacking = opponent.move_type() == MoveType::Attack;
        DummySight {
            threatened: dummy.in_guard_distance,
            guarding: dummy.guarding,
            free: dummy.move_type() == MoveType::Idle && dummy.has_control(),
            on_the_ground: dummy.position.y == 0.0,
            falling: dummy.velocity.y > 0.0,
            distance: body_distance_x(dummy, dummy_scale, opponent, opponent_scale),
            // Whether it is at the screen's edge is `dummy_at_screen_edge`'s to say.
            at_screen_edge: dummy_at_screen_edge(dummy_edge, data.game_width),
            walk_carries_on: moving_alike && dummy_edge > 0.0 && opponent_edge > 0.0,
            ground_width: f64::from(dummy.size.ground_front + dummy.size.ground_back) * dummy_scale,
            own_held: own.relative_to_facing(dummy.facing.is_left()),
            attack_guard_flags: opponent
                .attack
                .definition
                .filter(|_| attacking)
                .map(|definition| definition.guard_flags),
            game_width: data.game_width,
        }
    }

    /// Whether shadows and reflections show, of players, projectiles and explods: not while state
    /// code asserts `GlobalNoShadow`.
    pub fn shows_shadows(&self) -> bool {
        !self.assertions.contains(mugen_states::Assertion::GlobalNoShadow)
    }

    /// Whether the bars and the rest of the fight screen show: not while state code asserts
    /// `NoBarDisplay`. Announcements show either way.
    pub fn shows_fight_screen(&self) -> bool {
        !self.assertions.contains(mugen_states::Assertion::NoBarDisplay)
    }

    /// Whether the stage's back layer shows: not while state code asserts `NoBG`.
    pub fn shows_background(&self) -> bool {
        !self.assertions.contains(mugen_states::Assertion::NoBackground)
    }

    /// Whether the stage's front layer shows: not while state code asserts `NoFG`.
    pub fn shows_foreground(&self) -> bool {
        !self.assertions.contains(mugen_states::Assertion::NoForeground)
    }

    /// Whether the stage's music plays: it pauses while state code asserts `NoMusic`, and goes
    /// on from where it was.
    pub fn plays_music(&self) -> bool {
        !self.assertions.contains(mugen_states::Assertion::NoMusic)
    }

    /// Skips the intro as a button press does, with no bars to close or open: the next tick
    /// lands the skip, which goes on to the round's call with players back where they start,
    /// standing. Follows Ikemen-GO, where a skip lands once its bars have closed.
    pub fn skip_intro(&mut self) {
        self.round.skip_intro(BARS_CLOSED_AT_ONCE);
    }

    /// The next round, in place: players back at the start with what a round keeps (power,
    /// `RoundsExisted` and the variables past the persist indexes), the camera, the stage if it
    /// starts again, and nothing left of the last round's effects, pauses and announcements.
    /// Sounds still playing stop.
    ///
    /// When a side that lost the round fights in turns with a member waiting, that member comes
    /// in, after its person, if it has one, turns the order with what `held` holds. A draw is a
    /// loss for both sides only once draws count as wins; before, both keep their members. Every player starts the round with all its life, but for the winner
    /// of a round whose loser fights in turns and brings in its next member: it keeps the life it
    /// had, up to its maximum. Follows Ikemen-GO, where that is a new match for the new member,
    /// which the winner goes on into as it stands.
    ///
    /// Once a round, so kept out of the tick's own code, which starts out of the caches on the
    /// slowest targets.
    #[cold]
    fn start_next_round(&mut self, data: &FightData, held: [ButtonSet; PERSON_COUNT]) {
        for slot in self.players.helper_slots() {
            self.players[slot].in_use = false;
        }
        self.players.freed();
        let winner = self.round.result().and_then(RoundResult::winner);
        // Follows Ikemen-GO: the next member comes in for a side that lost the round, which is one
        // the round counted as a win for the other side of.
        let counted = self.round.wins().unwrap_or_default();
        let lost = |side: usize| counted[other_side(side)];
        let members_change: [bool; SIDE_COUNT] = std::array::from_fn(|side| {
            lost(side) && data.teams.fights_in_turns(side) && self.score.teams[side].has_next_member()
        });
        for slot in 0..self.players.root_count() {
            let side = self.players[slot].side;
            let won = winner == Some(side);
            if members_change[side] {
                // The side's member changes once, as its leader's slot comes: an endless team's
                // partner comes in with it.
                if slot == data.teams.leader_of(side) {
                    self.next_member_of(data, slot, side, held);
                }
                let root = self.score.fighting(&data.teams, slot);
                self.bring_in(data, slot, root);
                continue;
            }
            let root = self.score.fighting(&data.teams, slot);
            let player = &mut self.players[slot];
            let kept = player.kept_between_rounds();
            let remaps = player.palette_remaps;
            let id = player.cells[cell::ID];
            Self::start_root(player, data, self.rules, slot, root, id);
            let character = data.characters.get(player.character);
            player.keep_between_rounds(&kept, &character.constants);
            player.carry_palette_remaps(&remaps);
            if won && members_change[other_side(side)] {
                player.keep_life(&kept);
            }
        }
        self.score.start_next_round();
        self.camera = Self::starting_camera(data);
        // As when the fight was built, it starts again placed, and moves on the round's first tick.
        if data.stage.reset_background {
            self.background.start_again(&data.stage.background);
        }
        self.round = Round::new(self.round_time);
        self.fight_screen = FightScreenState::new(self.players.roots());
        self.pauses = FightPauses::default();
        self.assertions = Assertions::NONE;
        self.game_animations.clear();
        self.explods.clear();
        self.after_images.release_all();
        self.colors.start_round();
        self.shake = ScreenShake::default();
        self.announcements.clear();
        // The players keep their clipboards: only state code empties one. Follows Ikemen-GO.
        self.stops_sounds = true;
    }

    /// `side`, whose leader is in `slot`, makes way for its next member: what its member leaves
    /// is kept for its place, unless it is the endless team, whose members start without, and
    /// its person may turn the order of those left.
    fn next_member_of(&mut self, data: &FightData, slot: usize, side: usize, held: [ButtonSet; PERSON_COUNT]) {
        if data.teams.is_endless(side) {
            self.score.teams[side].bring_in_next_member();
            if let Some(endless) = &mut self.score.endless {
                endless.bring_in_next();
            }
            return;
        }
        self.keep_variables_of(data, slot);
        self.score.teams[side].bring_in_next_member();
        self.turn_order(data, side, held);
    }

    /// Room in every player's slot for any of `data`'s characters: their cells, and their
    /// command lists. For a character read once the match has started, as survival's next
    /// member: call it once the character is in `data`, before the tick that may bring it in, so
    /// that no tick allocates. It changes nothing a tick reads.
    pub fn make_room(&mut self, data: &FightData) {
        self.players
            .make_room(data.characters.most_cells(), Self::command_room(data));
    }

    /// Survival's computer team, when the match has one.
    pub fn endless_team(&self) -> Option<&EndlessTeam> {
        self.score.endless.as_ref()
    }

    /// Gives survival's computer team the member that comes in once the one fighting is beaten,
    /// in place of any it was given before.
    pub fn give_next_member(&mut self, member: EndlessMember) {
        if let Some(endless) = &mut self.score.endless {
            endless.next = Some(member);
        }
    }

    /// The root player in `slot` starts again as `root`, a member of its side that comes in: a new
    /// player, with the next `ID` of the match, the power of the one it takes over from, full
    /// life, and no round, variables or anything else behind it.
    pub(crate) fn bring_in(&mut self, data: &FightData, slot: usize, root: RootPlayer) {
        let id = self.next_player_id;
        self.next_player_id = id.saturating_add(1);
        self.start_as_member(data, slot, root, id);
    }

    /// The root player in `slot` starts again as `root` with `id`, keeping only its power, and
    /// the variables its place in the team kept.
    fn start_as_member(&mut self, data: &FightData, slot: usize, root: RootPlayer, id: i32) {
        let place = self.place_of(data, slot);
        let player = &mut self.players[slot];
        self.after_images.release_owned_by(player);
        let kept = player.kept_between_rounds().handed_to_a_new_member();
        Self::start_root(player, data, self.rules, slot, root, id);
        let character = data.characters.get(player.character);
        player.keep_between_rounds(&kept, &character.constants);
        self.team_variables[root.side]
            .place(place)
            .put_into(player, &character.constants);
    }

    /// The same match before it starts, with `side`'s places keeping `variables` from the match
    /// before: its root players take theirs.
    pub fn with_team_variables(mut self, data: FightData, side: usize, variables: TeamVariables) -> Self {
        self.team_variables[side] = variables;
        for slot in 0..self.players.root_count() {
            if self.players[slot].side != side {
                continue;
            }
            let place = self.place_of(&data, slot);
            let player = &mut self.players[slot];
            let constants = &data.characters.get(player.character).constants;
            variables.place(place).put_into(player, constants);
        }
        self
    }

    /// What `side`'s places keep as the match stands, for the next match of a run: those of its
    /// root players now, and what its members that fought in turns before left with.
    pub fn team_variables(&self, data: FightData, side: usize) -> TeamVariables {
        let mut variables = self.team_variables[side];
        for slot in 0..self.players.root_count() {
            let player = &self.players[slot];
            if player.side == side {
                let constants = &data.characters.get(player.character).constants;
                variables.set_place(self.place_of(&data, slot), KeptVariables::of(player, constants));
            }
        }
        variables
    }

    /// The root player in `slot` leaves its place's variables behind, as its member is about to
    /// make way for the next.
    fn keep_variables_of(&mut self, data: &FightData, slot: usize) {
        let player = &self.players[slot];
        let constants = &data.characters.get(player.character).constants;
        let kept = KeptVariables::of(player, constants);
        let place = self.place_of(data, slot);
        self.team_variables[player.side].set_place(place, kept);
    }

    /// The place in its team of the root player in `slot`: its member fighting now in a team
    /// that fights in turns, else whether it is its side's leader or partner.
    fn place_of(&self, data: &FightData, slot: usize) -> usize {
        let side = data.teams.roots()[slot].side;
        if data.teams.fights_in_turns(side) {
            self.score.teams[side].fighting_member()
        } else {
            slot - data.teams.leader_of(side)
        }
    }

    /// As the match starts, before its first tick runs, a person whose side fights in turns
    /// turns its order with what it holds; the member at the front fights first. Once a match,
    /// so kept out of the tick's own code.
    #[cold]
    fn order_turns_at_start(&mut self, data: &FightData, held: [ButtonSet; PERSON_COUNT]) {
        let mut turned = false;
        for side in 0..SIDE_COUNT {
            let first = self.score.teams[side].fighting_member();
            self.turn_order(data, side, held);
            if self.score.teams[side].fighting_member() == first {
                continue;
            }
            let slot = data.teams.leader_of(side);
            let root = self.score.fighting(&data.teams, slot);
            // The member it now is takes the root player's `ID`, as nothing has been made yet.
            let id = self.players[slot].cells[cell::ID];
            self.start_as_member(data, slot, root, id);
            turned = true;
        }
        if turned {
            self.fight_screen = FightScreenState::new(self.players.roots());
        }
    }

    /// The members of `side` left to fight turn their order, as a person does by holding a
    /// direction: when the side fights in turns, more than one is left, and the one at the
    /// front is played by a person, with what that person holds.
    fn turn_order(&mut self, data: &FightData, side: usize, held: [ButtonSet; PERSON_COUNT]) {
        if !data.teams.fights_in_turns(side) {
            return;
        }
        let progress = &mut self.score.teams[side];
        let next = data.teams.member(side, progress.fighting_member());
        if let Controller::Person { input } = next.controller {
            progress.turn_order(held[input], side);
        }
    }

    /// Runs what the round and players do on a tick. The machine holds nothing from one tick to
    /// another, so it isn't part of what a rollback saves.
    fn tick_players(&mut self, data: &FightData, floor_shift: f64) -> RoundStep {
        let mut scales = [0.0; MOST_CHARACTERS];
        for (scale, character) in scales.iter_mut().zip(data.characters.iter()) {
            *scale = character.local_scale_in(data.game_width).game_units_per_local();
        }
        let mut tick = FightTick {
            world: FightWorld {
                data,
                players: &mut self.players,
                random: &mut self.random,
                camera: &mut self.camera,
                floor_shift,
                input: &self.input,
                assertions: &mut self.assertions,
                scales,
                camera_rules: &self.camera_rules,
                pauses: &mut self.pauses,
                sounds: &mut self.sounds,
                sound_stops: &mut self.sound_stops,
                sound_pans: &mut self.sound_pans,
                sound_requests: 0,
                rumbles: &mut self.rumbles,
                game_animations: &mut self.game_animations,
                explods: &mut self.explods,
                after_images: &mut self.after_images,
                colors: &mut self.colors,
                combo_hits: &mut self.combo_hits,
                shake: &mut self.shake,
                hit_check: &mut self.hit_check,
                tick: self.tick,
                round: &mut self.round,
                in_stage_scene: self.stage_scene.is_some(),
                score: &mut self.score,
                announcements: &mut self.announcements,
                rules: self.rules,
                next_player_id: &mut self.next_player_id,
                training: self.training.as_mut(),
                clipboards: &mut self.clipboards,
                runs: [false; crate::MOST_PLAYER_SLOTS],
                frozen: [false; crate::MOST_PLAYER_SLOTS],
                ready_to_guard: [false; crate::MOST_PLAYER_SLOTS],
                working_code: None,
            },
            machine: &mut self.scratch.machine,
            starting_x: &mut self.scratch.starting_x,
            knocked_out: [false; crate::MOST_PLAYER_SLOTS],
            made_a_helper: false,
        };
        tick.run(self.tick)
    }

    /// A hash of everything that decides what the fight does next, the same on every target, for
    /// two machines playing one match to compare. Two states that are equal have the same one.
    /// It allocates nothing.
    pub fn digest(&self) -> u64 {
        let mut hasher = StateHasher::new();
        self.digest_into(&mut hasher);
        hasher.finish()
    }

    /// Where the camera is in the stage's background's coordinates: where the view looks, moved
    /// by the `Zoom` controller's close-up ([`Camera::view_position`](mugen_stages::Camera::view_position)).
    pub fn background_camera(&self, data: &FightData) -> Vec2 {
        data.stage
            .background_camera(self.camera.view_position(), data.game_width)
    }

    /// Where the camera is down the stage for its parallax elements' `yscalestart` and
    /// `yscaledelta`: where the view looks, times how far it zooms, the `Zoom` controller's
    /// close-up included ([`StageDefinition::parallax_camera_height`]).
    pub fn parallax_camera_height(&self, data: &FightData) -> f32 {
        data.stage
            .parallax_camera_height(self.camera.view_position(), self.camera.view().scale, data.game_width)
    }

    /// How the camera turns positions on the stage into the output now, with the floor where
    /// `zoffsetlink` draws it.
    pub fn camera_view(&self, data: &FightData) -> CameraView {
        let floor_shift = data.stage.floor_shift(self.background.elements(), data.game_width);
        self.camera.view().with_floor_shift(floor_shift)
    }
}

#[cfg(test)]
mod tests {
    use mugen_animations::AnimationFile;
    use mugen_characters::CharacterSize;
    use mugen_geometry::GameVector;
    use mugen_input::PlayerButton;
    use mugen_text::TextFile;

    use super::*;
    use crate::{Facing, RoundPhase};

    const STAGE: &str = "\
[Camera]
startx = 30
starty = 4
[PlayerInfo]
leftbound = -1000
rightbound = 1000
p1startx = -70
p1facing = 1
p2startx = 80
p2starty = 5
p2facing = -1
[BGdef]
[BG moving]
type = normal
spriteno = 0,0
velocity = 1,0
[BG waving]
type = normal
spriteno = 0,0
sin.x = 3,20,0
";

    const FIGHT: &str = "\
[Lifebar]
p1.bg0.anim = 10
[Time]
counter.font = 2,0,0
[Begin Action 10]
10,0, 0,0, 2
10,1, 0,0, 2
";

    const ACTIONS: &str = "[Begin Action 0]\n0,0, 0,0, 2\n0,1, 0,0, 2\n";

    const NOTHING_HELD: [ButtonSet; PERSON_COUNT] = [ButtonSet::EMPTY; PERSON_COUNT];

    struct Definitions {
        stage: StageDefinition,
        fight_screen: FightScreenDefinition,
        character: CharacterData,
    }

    impl Definitions {
        fn new() -> Self {
            Self {
                stage: StageDefinition::from_text("stages/a.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE),
                fight_screen: FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(FIGHT)),
                character: CharacterData::standing(
                    Size::new(320, 240),
                    CharacterSize::default(),
                    AnimationFile::from_text(&TextFile::parse(ACTIONS)),
                    320,
                )
                .unwrap(),
            }
        }

        fn data(&self) -> FightData<'_> {
            FightData::versus(
                &self.stage,
                &self.fight_screen,
                [&self.character, &self.character],
                Size::new(640, 480),
            )
        }

        fn state(&self) -> FightState {
            FightState::new(self.data(), Random::new(1), 99)
        }
    }

    #[test]
    fn starts_where_the_stage_and_the_config_say() {
        let definitions = Definitions::new();
        let state = definitions.state();
        assert_eq!(state.camera.position(), GameVector::new(60.0, 8.0));
        assert_eq!(definitions.fight_screen.time.count(state.round.time_left), Some(99));
        assert_eq!(state.round.phase(), crate::RoundPhase::PreIntro);
        assert_eq!(state.score.round_number, 1);
        assert_eq!(state.players[0].life(), state.players[0].life_maximum());
        assert_eq!(state.players[1].power(), 0);
        // A stage of the default 320 in a game of 640: its units are worth two.
        assert_eq!(state.players[0].position, GameVector::new(-140.0, 0.0));
        assert_eq!(state.players[0].facing, Facing::Right);
        assert_eq!(state.players[1].position, GameVector::new(160.0, 10.0));
        assert_eq!(state.players[1].facing, Facing::Left);
        // The stage moves on each tick that runs, and none has.
        assert_eq!(state.background.tick(), 0);
    }

    #[test]
    fn each_side_knows_the_palette_it_chose() {
        let definitions = Definitions::new();
        let data = definitions.data().with_palettes([2, 5]);
        let state = FightState::new(data, Random::new(1), 99);
        assert_eq!(state.players[0].cells[cell::PALETTE_NUMBER], 2);
        assert_eq!(state.players[1].cells[cell::PALETTE_NUMBER], 5);
    }

    #[test]
    fn both_sides_know_the_match_number() {
        let definitions = Definitions::new();
        let data = FightData {
            match_number: 3,
            ..definitions.data()
        };
        let state = FightState::new(data, Random::new(1), 99);
        assert_eq!(state.players[0].cells[cell::MATCH_NUMBER], 3);
        assert_eq!(state.players[1].cells[cell::MATCH_NUMBER], 3);
    }

    #[test]
    fn the_camera_follows_a_linked_floor_from_where_its_element_starts() {
        let linked = format!("{STAGE}id = 7\nstart = 0, 10\n[StageInfo]\nzoffset = 200\nzoffsetlink = 7\n");
        let definitions = Definitions {
            stage: StageDefinition::from_text("stages/a.def", &TextFile::parse(&linked), mugen_text::NO_LANGUAGE),
            ..Definitions::new()
        };
        let data = definitions.data();
        // The element starts 10 stage units down, worth 2 game units each in a game of 640.
        let floor = data.player_space.floor_on_screen() + 20.0;
        let expected = CameraRules::new(&data.stage.camera, data.stage_scale(), Size::new(640, 480), floor)
            .with_screen_margins(data.stage_scale(), data.stage.screen_left, data.stage.screen_right);
        assert_eq!(FightState::camera_rules(&data), expected);
    }

    #[test]
    fn ticks_per_second_is_the_rate_the_rules_give() {
        let definitions = Definitions::new();
        let state = definitions.state();
        assert_eq!(
            state.players[0].cells[cell::TICKS_PER_SECOND],
            60,
            "the stock game speed"
        );
        let rules = FightRules {
            ticks_per_second: 85,
            ..FightRules::default()
        };
        let state = definitions.state().with_rules(definitions.data(), rules);
        assert_eq!(state.players[0].cells[cell::TICKS_PER_SECOND], 85);
        assert_eq!(state.players[1].cells[cell::TICKS_PER_SECOND], 85);
    }

    /// The life bar's animated `bg0` as the frame of a fight's tick shows it.
    fn life_bar_background(state: &FightState) -> mugen_elements::ElementState {
        state.fight_screen.life_bars[0].background_animations()[0]
    }

    /// More ticks than a round of the stock `[Round]` takes to give control.
    const TICKS_TO_CONTROL_AT_MOST: usize = 1000;
    /// Ticks the pre-intro waits in a fight that waits long before its intro: more than a round
    /// of the stock `[Round]` takes to give control.
    const LONG_WAIT: usize = 2 * TICKS_TO_CONTROL_AT_MOST;
    /// Ticks played before an intro is skipped, so that the bars have moved on before it.
    const PLAYED_BEFORE_SKIPPING: usize = 2;

    /// Runs ticks of `state` with nothing held until `done`, as long as a round takes to give
    /// control at most, and gives how many ran.
    fn tick_until(state: &mut FightState, data: &FightData, done: impl Fn(&FightState) -> bool) -> usize {
        for ticks in 0..TICKS_TO_CONTROL_AT_MOST {
            if done(state) {
                return ticks;
            }
            state.tick(data, NOTHING_HELD);
        }
        panic!("never done");
    }

    #[test]
    fn neither_a_skipped_intro_nor_a_played_one_starts_the_fight_screen_animations_again() {
        let definitions = Definitions::new();
        let data = definitions.data();

        // The tick after a skip lands it: the round's call starts with players where they start,
        // standing, and the fight screen's animations go on where they were, as in a fight that
        // ran as many ticks without a skip. Follows Ikemen-GO, where a skipped intro goes on to
        // the round's call and starts the players again, not the fight screen.
        let mut skipped = definitions.state();
        let mut not_skipped = definitions.state();
        for _ in 0..PLAYED_BEFORE_SKIPPING {
            skipped.tick(&data, NOTHING_HELD);
            not_skipped.tick(&data, NOTHING_HELD);
        }
        skipped.skip_intro();
        skipped.tick(&data, NOTHING_HELD);
        not_skipped.tick(&data, NOTHING_HELD);
        assert_eq!(skipped.round.phase(), RoundPhase::Intro);
        assert_eq!(
            skipped.round.call_ticks(),
            Some(1),
            "no bars to wait for: the call has run its first tick"
        );
        assert_eq!(skipped.players[0].state_number(), 0);
        assert_eq!(skipped.players[0].position, GameVector::new(-140.0, 0.0));
        assert_eq!(life_bar_background(&skipped), life_bar_background(&not_skipped));

        // A played intro hands over without starting them again: they are where they are in a
        // fight that is still waiting after as many ticks.
        let waiting_definitions = Definitions {
            fight_screen: FightScreenDefinition::from_text(
                "data/fight.def",
                &TextFile::parse(&format!("{FIGHT}[Round]\nstart.waittime = {LONG_WAIT}\n")),
            ),
            ..Definitions::new()
        };
        let waiting_data = waiting_definitions.data();
        let mut played = definitions.state();
        let mut waiting = waiting_definitions.state();
        while played.round.phase() != RoundPhase::Fight {
            assert!(played.tick < TICKS_TO_CONTROL_AT_MOST as u32, "the intro ends");
            played.tick(&data, NOTHING_HELD);
            waiting.tick(&waiting_data, NOTHING_HELD);
        }
        assert_eq!(waiting.round.phase(), RoundPhase::PreIntro);
        assert_eq!(life_bar_background(&played), life_bar_background(&waiting));
    }

    #[test]
    fn the_timer_counts_down_once_the_fight_starts_and_the_bars_stand_still() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let mut state = definitions.state();
        let full = state.round.time_left;
        let mut stage_ticks = state.background.tick();
        tick_until(&mut state, &data, |state| {
            let player = &state.players[0];
            player.has_control() || {
                assert_eq!(state.round.time_left, full, "before control, tick {}", state.tick);
                assert_eq!(player.life(), player.life_maximum());
                assert_eq!(player.power(), 0);
                false
            }
        });
        // Follows Ikemen-GO: the tick control is given counts already.
        assert_eq!(state.round.time_left, full - 1);
        assert!(state.background.tick() > stage_ticks, "the stage moved on");
        stage_ticks = state.background.tick();
        state.tick(&data, NOTHING_HELD);
        assert_eq!(state.round.time_left, full - 2);
        assert_eq!(state.background.tick(), stage_ticks + 1);
    }

    #[test]
    fn without_mugen_cfg_a_super_pause_weakens_by_half_again_and_a_side_loses_with_its_person() {
        let rules = FightRules::default();
        assert_eq!(rules.super_target_defence_multiplier, 1.5);
        // Follows Ikemen-GO: an unwritten `Team.LoseOnKO` is set, as the game's settings read it.
        assert!(!rules.ai_partner_keeps_fighting);
    }

    #[test]
    fn the_dummy_is_at_the_edge_within_ten_units_of_a_game_320_wide() {
        assert!(dummy_at_screen_edge(0.0, 320));
        assert!(dummy_at_screen_edge(10.0, 320));
        assert!(!dummy_at_screen_edge(10.5, 320));
        assert!(dummy_at_screen_edge(20.0, 640), "twice as far in a game twice as wide");
        assert!(!dummy_at_screen_edge(21.0, 640));
    }

    #[test]
    fn the_stage_walls_are_as_far_as_the_screen_can_go() {
        let stage = "[Camera]\nboundleft = -100\nboundright = 120\nzoomout = 0.5\n[PlayerInfo]\n[BGdef]\n";
        let definitions = Definitions {
            stage: StageDefinition::from_text("stages/a.def", &TextFile::parse(stage), mugen_text::NO_LANGUAGE),
            ..Definitions::new()
        };
        let data = definitions.data();
        // A stage of 320 in a game of 640, which shows 1280 across zoomed out.
        assert_eq!(data.stage_wall_left(), -200.0 - 640.0);
        assert_eq!(data.stage_wall_right(), 240.0 + 640.0);
    }

    #[test]
    fn a_match_allows_the_draws_its_round_says_whoever_fights() {
        let definitions = Definitions {
            fight_screen: FightScreenDefinition::from_text(
                "data/fight.def",
                &TextFile::parse("[Round]\nmatch.maxdrawgames = 3\n"),
            ),
            ..Definitions::new()
        };
        assert_eq!(definitions.data().draws_allowed(), 3);
    }

    /// The idle action, two elements of 2 ticks each, plays one element after the other and starts
    /// over: whatever tick it starts on, each element shows for its 2 ticks once it has changed.
    #[test]
    fn players_play_their_idle_animation_over_and_over() {
        const TICKS: usize = 40;
        const ELEMENT_TICKS: usize = 2;
        let definitions = Definitions::new();
        let data = definitions.data();
        let mut state = definitions.state();
        let mut shown = Vec::with_capacity(TICKS);
        for _ in 0..TICKS {
            state.tick(&data, NOTHING_HELD);
            shown.push(state.players[0].animation.element());
        }
        let runs: Vec<(usize, usize)> = shown
            .chunk_by(|first, second| first == second)
            .map(|run| (run[0], run.len()))
            .collect();
        assert!(runs.len() > 4, "it changes element: {shown:?}");
        for pair in runs.windows(2) {
            assert_ne!(pair[0].0, pair[1].0);
            assert!(pair[1].0 < 2, "only its two elements: {shown:?}");
        }
        let (_, inner) = runs.split_at(1);
        for (element, length) in &inner[..inner.len() - 1] {
            assert_eq!(*length, ELEMENT_TICKS, "element {element}: {shown:?}");
        }
    }

    #[test]
    fn it_remembers_what_was_held() {
        let definitions = Definitions::new();
        let mut state = definitions.state();
        let held = [ButtonSet::EMPTY.with(PlayerButton::A), ButtonSet::EMPTY];
        state.tick(&definitions.data(), held);
        assert!(state.input.players[0].pressed.contains(PlayerButton::A));
        state.tick(&definitions.data(), held);
        assert!(!state.input.players[0].pressed.contains(PlayerButton::A));
        assert!(state.input.players[0].held.contains(PlayerButton::A));
    }

    /// What rollback does: save, go on, go back, and go on again, with the buttons
    /// held differently from the tick that was saved on.
    #[test]
    fn a_restored_tick_replays_to_the_same_states() {
        let definitions = Definitions::new();
        let mut state = definitions.state();
        let held_on = |tick: usize| {
            if tick.is_multiple_of(3) {
                [ButtonSet::EMPTY.with(PlayerButton::A), ButtonSet::EMPTY]
            } else {
                NOTHING_HELD
            }
        };
        for tick in 0..37 {
            state.tick(&definitions.data(), held_on(tick));
        }
        let mut saved = state.clone();
        let mut first_run = Vec::new();
        for tick in 37..67 {
            state.tick(&definitions.data(), held_on(tick));
            first_run.push(state.clone());
        }
        state.clone_from(&saved);
        for (tick, expected) in (37..67).zip(&first_run) {
            state.tick(&definitions.data(), held_on(tick));
            assert_eq!(&state, expected, "tick {tick}");
        }
        saved.clone_from(&state);
        assert_eq!(saved, state);
    }

    #[test]
    fn equal_states_have_equal_digests_and_the_same_buttons_keep_them_so() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let mut first = definitions.state();
        for _ in 0..20 {
            first.tick(&data, NOTHING_HELD);
        }
        let mut second = definitions.state();
        second.clone_from(&first);
        assert_eq!(first.digest(), second.digest());
        let held = [ButtonSet::EMPTY.with(PlayerButton::A), ButtonSet::EMPTY];
        for _ in 0..30 {
            first.tick(&data, held);
            second.tick(&data, held);
            assert_eq!(first.digest(), second.digest(), "tick {}", first.tick);
        }
    }

    #[test]
    fn different_buttons_soon_give_different_digests() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let mut first = definitions.state();
        let mut second = first.clone();
        let other = [ButtonSet::EMPTY, ButtonSet::EMPTY.with(PlayerButton::Down)];
        first.tick(&data, NOTHING_HELD);
        second.tick(&data, other);
        assert_ne!(first.digest(), second.digest(), "what was held differs");
        // Held the same again, what the other held is still remembered.
        first.tick(&data, NOTHING_HELD);
        second.tick(&data, NOTHING_HELD);
        assert_ne!(first.digest(), second.digest());
    }

    #[test]
    fn one_thing_changed_changes_the_digest() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let mut state = definitions.state();
        state.tick(&data, NOTHING_HELD);
        let digest = state.digest();
        let changed = |change: &dyn Fn(&mut FightState)| {
            let mut changed = state.clone();
            change(&mut changed);
            changed.digest()
        };
        assert_eq!(changed(&|_| {}), digest);
        assert_ne!(
            changed(&|state| state.players[0].position.x += 1.0),
            digest,
            "a position"
        );
        assert_ne!(
            changed(&|state| state.players[1].cells[cell::LIFE] -= 1),
            digest,
            "a cell"
        );
        assert_ne!(
            changed(&|state| state.players[0].facing = Facing::Left),
            digest,
            "a facing"
        );
        assert_ne!(
            changed(&|state| state.players[0].position.y = -0.0),
            digest,
            "-0 is not 0"
        );
        assert_ne!(changed(&|state| _ = state.random.random()), digest, "the generator");
        assert_ne!(
            changed(&|state| state.round.time_left -= 1),
            digest,
            "the round's timer"
        );
        assert_ne!(changed(&|state| state.score.draws = 1), digest, "the score");
        assert_ne!(changed(&|state| state.camera.left += 1.0), digest, "the camera");
        assert_ne!(changed(&|state| state.tick += 1), digest, "the tick");
        assert_ne!(
            changed(&|state| state.pauses = FightPauses {
                in_force: Some(crate::PauseKind::Pause),
                ..state.pauses
            }),
            digest
        );
        assert_ne!(
            changed(&|state| state.round.slow_motion.time = 5),
            digest,
            "slow motion"
        );
        assert_ne!(
            changed(&|state| state.fight_screen.combos[0].shown_hits += 1),
            digest,
            "the fight screen"
        );
        assert_ne!(
            changed(&|state| state.input.players[0].held = ButtonSet::EMPTY.with(PlayerButton::B)),
            digest,
            "what is held"
        );
    }

    #[test]
    fn what_only_the_host_reads_and_what_a_free_slot_still_holds_are_left_out() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let mut state = definitions.state();
        state.tick(&data, NOTHING_HELD);
        let digest = state.digest();
        let mut changed = state.clone();
        changed.sound_pans.push(FightSoundPan {
            tick: changed.tick,
            player: crate::PlayerInSlot { slot: 0, id: 0 },
            channel: Some(0),
            screen_x: 0,
            source: crate::SoundSource::Screen,
            order: 0,
        });
        changed.rumbles.clear();
        let free = changed.players.root_count();
        assert!(!changed.players[free].in_use);
        changed.players[free].position.x += 1.0;
        assert_eq!(changed.players, state.players, "as a save sees them");
        assert_eq!(changed.digest(), digest);
    }

    #[test]
    fn a_match_starts_with_room_for_the_pans_of_a_tick() {
        let definitions = Definitions::new();
        let state = definitions.state();
        assert!(state.sound_pans.capacity() >= SOUND_PANS_PER_TICK);
        assert!(state.clone().sound_pans.capacity() >= SOUND_PANS_PER_TICK);
    }

    #[test]
    fn saving_over_an_older_copy_keeps_its_memory() {
        let definitions = Definitions::new();
        let mut state = definitions.state();
        let mut saved = state.clone();
        let list = saved.background.elements().as_ptr();
        state.tick(&definitions.data(), NOTHING_HELD);
        saved.clone_from(&state);
        assert_eq!(saved.background.elements().as_ptr(), list);
    }
}
