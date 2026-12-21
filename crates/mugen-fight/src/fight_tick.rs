//! [`FightTick`]: what one tick of a fight does to its players, and in what order.

use mugen_expressions::{cell, Machine, MoveType};
use mugen_geometry::GameVector;
use mugen_random::Random;
use mugen_stages::{Camera, CameraRules, CameraSubject, CameraView};
use mugen_states::{Assertion, Assertions};

use crate::announcements::Announcements;
use crate::explod::Explod;
use crate::hit_check::{CheckedPlayers, HitCheck};
use crate::movement::ready_to_guard;
use crate::player_slots::SlotFlags;
use crate::round::{MatchScore, Round, RoundPhase};
use crate::round_flow::RoundStep;
use crate::run_order::RunOrder;
use crate::screen_shake::ScreenShake;
use crate::{
    FightData, FightInput, FightPauses, FightSound, FightSoundStop, GameAnimation, MoveTimes, Player, PlayerSlots,
    PlayerWidth, MOST_CHARACTERS, MOST_PLAYER_SLOTS, SIDE_COUNT,
};

/// What state code asserts for the whole fight that a `Pause` or `SuperPause` in force keeps
/// from one tick to the next. Follows Ikemen-GO: all else goes at the start of every tick.
const KEPT_THROUGH_PAUSES: [Assertion; 2] = [Assertion::TimerFreeze, Assertion::NoKoSlow];

/// The round's parts in which a player that fights as a player does pushes others by default:
/// `RoundState` 1 to 3. Follows Ikemen-GO.
const PUSHING_PHASES: [RoundPhase; 3] = [RoundPhase::Intro, RoundPhase::Fight, RoundPhase::PreOver];

/// How fast each player moves along x on the screen, by its slot, as the camera takes it.
type CameraVelocities = [f64; MOST_PLAYER_SLOTS];

/// What fills the room for the camera's subjects past those of the tick.
const NO_SUBJECT: CameraSubject = CameraSubject {
    position: GameVector::ZERO,
    velocity_x: 0.0,
    edge_left: 0.0,
    edge_right: 0.0,
    moves_camera_x: false,
    moves_camera_y: false,
};

/// Whether `player` reads buttons: a root player does, and a helper with `keyctrl`, which reads
/// its root's.
fn reads_buttons(player: &Player) -> bool {
    player.helper.is_none_or(|helper| helper.key_control)
}

/// Whose state code a player runs: the character whose files it was written in, whose command
/// list its `Command` triggers were made with. Its own for the negative states it runs, even in
/// another's states; the state owner's for the state it is in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct WorkingCode {
    pub player: usize,
    pub character: usize,
}

/// The fight's part of a tick: everything state code can read or change. It is what the
/// [`Machine`] evaluates in, so it holds no machine itself.
pub(crate) struct FightWorld<'a> {
    pub data: &'a FightData<'a>,
    pub players: &'a mut PlayerSlots,
    pub random: &'a mut Random,
    pub camera: &'a mut Camera,
    /// How far `zoffsetlink` drew the floor down from `zoffset` as the tick began, in game units.
    pub floor_shift: f64,
    pub input: &'a FightInput,
    /// Flags `AssertSpecial` sets for the whole fight.
    pub assertions: &'a mut Assertions,
    /// Game units per unit of each of the fight's characters, by its index.
    pub scales: [f64; MOST_CHARACTERS],
    pub camera_rules: &'a CameraRules,
    pub pauses: &'a mut FightPauses,
    /// What this tick asked to hear.
    pub sounds: &'a mut Vec<FightSound>,
    /// What this tick asked to stop hearing.
    pub sound_stops: &'a mut Vec<FightSoundStop>,
    /// The new pans this tick gave sounds already playing.
    pub sound_pans: &'a mut Vec<crate::FightSoundPan>,
    /// How many sounds and pans players asked for so far this tick: the next one's
    /// [`order`](crate::FightSound::order).
    pub sound_requests: u16,
    /// What this tick asked pads to do.
    pub rumbles: &'a mut Vec<crate::FightRumble>,
    /// What `GameMakeAnim` shows, for as long as it does.
    pub game_animations: &'a mut Vec<GameAnimation>,
    /// What players and the fight show by themselves, the sparks of hits among them.
    pub explods: &'a mut Vec<Explod>,
    /// The after-images that run, of players and projectiles.
    pub after_images: &'a mut crate::AfterImages,
    pub colors: &'a mut crate::FightColors,
    /// What each side's hits did this tick.
    pub combo_hits: &'a mut [crate::ComboHits; SIDE_COUNT],
    pub shake: &'a mut ScreenShake,
    /// Room for finding hits, which holds nothing from one tick to the next.
    pub hit_check: &'a mut HitCheck,
    /// The tick it is.
    pub tick: u32,
    pub round: &'a mut Round,
    /// Whether the match is over and a scene plays on its stage, which stops the round.
    pub in_stage_scene: bool,
    pub score: &'a mut MatchScore,
    pub announcements: &'a mut Announcements,
    pub rules: crate::FightRules,
    /// The `ID` the next helper takes. IDs are never taken again in a match.
    pub next_player_id: &'a mut i32,
    /// Training's dummy and rules, in a fight of training mode.
    pub training: Option<&'a mut crate::Training>,
    /// What clipboard controllers wrote for each player.
    pub clipboards: &'a mut crate::Clipboards,
    /// Who runs on this tick: who is in the fight and isn't stopped by a pause, and a helper
    /// made during it.
    pub runs: SlotFlags,
    /// Who stands still in its own hit pause on this tick, stopped by a pause of the fight too or
    /// not: whoever had ticks of it left as the tick began. Neither a hit of this tick nor the
    /// pause running out on it changes that, so what comes after the hits asks this and not what is
    /// left. A helper made during the tick isn't in one. Follows Ikemen-GO.
    pub frozen: SlotFlags,
    /// Who could guard by hand as this tick began ([`ready_to_guard`]). A helper made during the
    /// tick couldn't.
    pub ready_to_guard: SlotFlags,
    /// Whose code runs, while a player's state code does: set around each walk through a
    /// state's controllers, which evaluate everything state code holds. Nothing between ticks.
    pub working_code: Option<WorkingCode>,
}

/// One tick. It lives only as long as the tick does: what lasts is in the state.
pub(crate) struct FightTick<'a> {
    pub world: FightWorld<'a>,
    pub machine: &'a mut Machine,
    /// Where each player was along x as the tick began, up to the reach it began with.
    pub starting_x: &'a mut [f64; MOST_PLAYER_SLOTS],
    /// Who was knocked out as it ran on this tick.
    pub knocked_out: SlotFlags,
    /// Whether a helper was made since players last went through, so they go through again.
    pub made_a_helper: bool,
}

impl<'a> FightWorld<'a> {
    /// Who the player in `slot` fights, its `P2`, as last worked out, if anyone.
    pub fn opponent_of(&self, slot: usize) -> Option<usize> {
        self.players[slot].opponent
    }

    /// The character the player in `slot` is: its root's.
    pub fn character_of(&self, slot: usize) -> &'a mugen_characters::CharacterData {
        self.data.characters.get(self.players[slot].character)
    }

    /// Game units per unit of the coordinates of the character in `slot`.
    pub fn scale_of(&self, slot: usize) -> f64 {
        self.scales[self.players[slot].character]
    }

    /// Game units per unit of the coordinates of the state the player in `slot` is running.
    pub fn running_scale(&self, slot: usize) -> f64 {
        self.scales[self.players[slot].state_owner]
    }

    /// Moves the camera after every player and helper that moves it. Follows Ikemen-GO: once a
    /// tick, after hits. The camera is set up anew for every round, so each round's first move
    /// lands on its targets and every later one eases, whatever the round's phase (see
    /// [`Camera::follow`]).
    fn move_camera(&mut self, velocities: &CameraVelocities) {
        let mut subjects = [NO_SUBJECT; MOST_PLAYER_SLOTS];
        let mut count = 0;
        for (slot, velocity) in velocities.iter().enumerate().take(self.players.reach()) {
            if self.players[slot].in_use {
                subjects[count] = self.camera_subject(slot, *velocity);
                count += 1;
            }
        }
        self.camera.follow(self.camera_rules, &subjects[..count]);
    }

    /// Holds every player in the fight on the screen, as the camera stands now, and on the stage.
    fn hold_players_in_view(&mut self) {
        self.hold_all_on_screen();
        for slot in 0..self.players.reach() {
            if self.players[slot].in_use {
                self.hold_on_stage(slot);
            }
        }
    }

    /// What the camera follows of the player in `slot`. Follows Ikemen-GO: its edges are its
    /// `Width` edges in game units, the back one behind it and the front one ahead, as it faces,
    /// and not made whole; its speed is `velocity_x` ([`camera_velocities`](Self::camera_velocities)).
    fn camera_subject(&self, slot: usize, velocity_x: f64) -> CameraSubject {
        let player = &self.players[slot];
        let scale = self.running_scale(slot);
        let front = player.width.edge_front as f64 * scale;
        let back = player.width.edge_back as f64 * scale;
        let (edge_left, edge_right) = if player.facing.is_left() {
            (front, back)
        } else {
            (back, front)
        };
        CameraSubject {
            position: player.position,
            velocity_x,
            edge_left,
            edge_right,
            moves_camera_x: player.moves_camera_x,
            moves_camera_y: player.moves_camera_y,
        }
    }

    /// How fast each player moves along x, for the camera, once everyone has moved and before the
    /// tick's hits start and end holds.
    fn camera_velocities(&self) -> CameraVelocities {
        let mut velocities = [0.0; MOST_PLAYER_SLOTS];
        for (slot, velocity) in velocities.iter_mut().enumerate().take(self.players.reach()) {
            if self.players[slot].in_use {
                *velocity = self.camera_velocity_x(slot);
            }
        }
        velocities
    }

    /// How fast the player in `slot` moves along x on the screen, for the camera. Follows
    /// Ikemen-GO:
    ///
    /// - its own speed when it moves by itself: it runs on this tick, out of its hit pause and with
    ///   no `PosFreeze`, and nothing holds it across;
    /// - else the speed of whoever carries it: of what holds it across, or of the one that holds it
    ///   as a target, on any axis, the hold's time being over included;
    /// - else none.
    fn camera_velocity_x(&self, slot: usize) -> f64 {
        let player = &self.players[slot];
        let held_across = player.hold.filter(|hold| hold.keeps_still_x());
        let holder_across = held_across.and_then(|hold| self.player_with_id(hold.holder_id));
        let moves_itself = self.runs[slot] && !self.frozen[slot] && !player.position_frozen && holder_across.is_none();
        let mover = if moves_itself {
            Some(slot)
        } else {
            holder_across.or_else(|| self.holder_of_target(slot))
        };
        mover.map_or(0.0, |mover| self.players[mover].velocity.x)
    }

    /// Where `position`, in game units on the stage, is on the screen, from its top left corner:
    /// where a player standing there is drawn, with the camera's position, its zoom, the `Zoom`
    /// controller's close-up and the floor `zoffsetlink` moves, as the camera is now. Follows
    /// Ikemen-GO, whose `ScreenPos` measures from the screen's left edge and its top as the camera
    /// shows them.
    pub fn on_screen(&self, position: mugen_geometry::GameVector) -> mugen_geometry::GameVector {
        let drawn = self.data.player_space.to_output(position, &self.camera_view());
        mugen_geometry::GameVector::new(drawn.x as f64, drawn.y as f64)
    }

    /// How the camera turns positions on the stage into the output, as state code sees it.
    pub fn camera_view(&self) -> CameraView {
        self.camera.view().with_floor_shift(self.floor_shift)
    }
}

/// What `GameTime` answers on the fight's tick `tick`: the ticks of the fight so far, 0 on its
/// first, and one more on each tick after, the ones slow motion holds back included. Follows
/// Ikemen-GO, whose count reads 0 as a match's first tick runs and never starts over within it.
/// Ikemen-GO also goes on counting from the matches before; here the count starts with the fight,
/// as nothing else of the game is part of it. Characters read it as a clock that only goes on,
/// mostly through `GameTime % n`, which either way does.
fn game_time_at(tick: u32) -> i32 {
    i32::try_from(tick).unwrap_or(i32::MAX)
}

impl FightTick<'_> {
    /// What a tick does to the round and players. Nothing here looks at the output, and it asks
    /// nobody for anything, so it can run again after a late input. A round that ends leaves the
    /// rest of the tick undone.
    ///
    /// Follows Ikemen-GO's order: the round steps first, with what state code asserted on the
    /// last tick still in force, then that is let go of; the players run, then what holds helpers
    /// and their projectiles; then players push each other, hits are found and land, animations
    /// step and hit pauses count down; then the camera moves, a button may skip the intro or the
    /// win poses, and the effects move last.
    ///
    /// While a scene plays on the stage once the match is over, the round's timer and rules stop:
    /// the round doesn't step, its cells aren't written, and no button skips anything. The scene's
    /// players run all the same.
    pub fn run(&mut self, tick: u32) -> RoundStep {
        let in_stage_scene = self.world.in_stage_scene;
        if !in_stage_scene {
            let step = self.world.step_round();
            if step != RoundStep::GoesOn {
                return step;
            }
            self.world.write_round_cells();
        }
        self.let_go_of_fight_assertions();
        let reach = self.world.players.reach();
        self.begin_players(tick);
        self.world.choose_opponents();
        self.world.camera.clear_zoom_request();
        self.update_players();
        self.release_targets_of_those_knocked_out();
        self.forget_players_gone();
        let runs = self.world.runs;
        self.world.place_helpers_held_to_family(&runs);
        let camera_velocities = self.world.camera_velocities();
        self.world.update_projectiles();
        self.show_animations(&runs);
        self.world.push_players();
        self.world.see_combos_go_on();
        self.check_hits();
        self.world.count_down_holds();
        self.step_animations(&runs);
        self.count_down_hit_pauses(&runs);
        self.record_after_images(&runs);
        self.world.spend_projectile_move_times();
        self.world.raise_own_dust(&self.starting_x[..reach]);
        self.world.step_shake();
        self.world.move_camera(&camera_velocities);
        self.world.hold_players_in_view();
        self.world.camera.update_close_up(self.world.camera_rules);
        if !in_stage_scene {
            self.world.skip_on_buttons();
        }
        self.world.let_go_of_targets();
        self.world.step_game_animations();
        self.world.update_explods();
        self.world.announce();
        RoundStep::GoesOn
    }

    /// What state code asserted for the whole fight goes, but `TimerFreeze` and `NoKOSlow` while
    /// a pause is in force. Follows Ikemen-GO.
    fn let_go_of_fight_assertions(&mut self) {
        let asserted = *self.world.assertions;
        let mut kept = Assertions::NONE;
        if self.world.pauses.in_force.is_some() {
            for assertion in KEPT_THROUGH_PAUSES {
                kept.add(asserted.only(assertion));
            }
        }
        *self.world.assertions = kept;
    }

    /// As players begin the tick: where each is along x, the `GameTime` it reads, one tick less of
    /// what keeps it from being hit, and whether it runs, which a pause decides by what it has
    /// left of moving through it. Follows Ikemen-GO: a player a pause stops can be hit again all
    /// the same once its time is up.
    fn begin_players(&mut self, tick: u32) {
        let game_time = game_time_at(tick);
        for slot in 0..self.world.players.reach() {
            let player = &mut self.world.players[slot];
            self.starting_x[slot] = player.position.x;
            self.world.frozen[slot] = player.in_use && player.cells[cell::HIT_PAUSE_TIME] > 0;
            self.world.ready_to_guard[slot] = player.in_use && ready_to_guard(player);
            if !player.in_use {
                self.world.runs[slot] = false;
                continue;
            }
            player.cells[cell::GAME_TIME] = game_time;
            if player.get_hit.unhittable_time > 0 {
                player.get_hit.unhittable_time -= 1;
            }
            self.world.runs[slot] = self.world.pauses.lets_run(&player.move_times);
        }
    }

    /// A player gone during its tick, as a helper that destroyed itself, runs no more of it: what
    /// follows the players holds, moves, animates and records only those still in the fight.
    fn forget_players_gone(&mut self) {
        for slot in 0..self.world.players.reach() {
            if !self.world.players[slot].in_use {
                self.world.runs[slot] = false;
            }
        }
    }

    /// Every running player's hit pause counts down, once the animations have stepped. Follows
    /// Ikemen-GO: after the hits of the tick have been looked for.
    fn count_down_hit_pauses(&mut self, runs: &SlotFlags) {
        for (slot, &running) in runs.iter().enumerate().take(self.world.players.reach()) {
            let player = &mut self.world.players[slot];
            if !running || !player.in_use {
                continue;
            }
            let pause = &mut player.cells[cell::HIT_PAUSE_TIME];
            if *pause > 0 {
                *pause -= 1;
            }
        }
    }

    /// Finds what touches and applies what lands.
    /// Whether an enemy's attack has each player within guard distance is worked out with them,
    /// what `InGuardDist` answers until the next tick looks again. Follows Ikemen-GO.
    fn check_hits(&mut self) {
        let world = &mut self.world;
        let players = CheckedPlayers {
            players: world.players.reached(),
            characters: world.data.characters,
        };
        world.hit_check.find(&players);
        world.hit_check.find_projectiles(&players);
        world.players.find_who_is_in_guard_distance();
        world.resolve_hits();
        world.resolve_projectile_contacts();
        world.keep_out_hit_pauses_of_those_hit();
    }

    /// Runs every player that runs this tick, helpers made on the way included. Follows Ikemen-GO:
    /// a player a pause stops reads its buttons all the same, so commands go on through pauses, and
    /// it guards by what it holds; those that run go in [`RunOrder`]; each gets ready, then each
    /// runs its states. A helper made during the tick runs once the others have, in the order
    /// helpers were made, and isn't readied, also one made in the slot of a helper that went before
    /// its turn: the turn isn't its own.
    fn update_players(&mut self) {
        for slot in 0..self.world.players.reach() {
            let player = &self.world.players[slot];
            if player.in_use && !self.world.runs[slot] && reads_buttons(player) {
                self.read_input(slot);
                self.world.update_guard_flag(slot);
            }
        }
        let order = RunOrder::of_those(self.world.players, |slot| self.world.runs[slot]);
        for turn in order.turns() {
            self.prepare_player(turn.slot);
        }
        // The `ID` of whoever ran in each slot, which a helper made in a slot freed during the
        // tick doesn't have.
        let mut ran: [Option<i32>; MOST_PLAYER_SLOTS] = [None; MOST_PLAYER_SLOTS];
        self.made_a_helper = false;
        for turn in order.turns() {
            if turn.in_fight(self.world.players).is_none() {
                continue;
            }
            ran[turn.slot] = Some(turn.id);
            self.update_player(turn.slot);
        }
        while let Some(slot) = self.next_made_helper(&ran) {
            ran[slot] = Some(self.world.players[slot].id());
            self.update_player(slot);
        }
    }

    /// The helper made this tick that runs next: of those that haven't run, the first made.
    fn next_made_helper(&mut self, ran: &[Option<i32>; MOST_PLAYER_SLOTS]) -> Option<usize> {
        if !self.made_a_helper {
            return None;
        }
        let players = &*self.world.players;
        let next = (0..players.reach())
            .filter(|slot| {
                let player = &players[*slot];
                self.world.runs[*slot] && player.in_use && ran[*slot] != Some(player.id())
            })
            .min_by_key(|slot| players[*slot].id());
        if next.is_none() {
            self.made_a_helper = false;
        }
        next
    }

    /// What a player does before any player runs its states. Follows Ikemen-GO: its `PalFX` moves
    /// on, if it shows its own; a root player turns to face its opponent where it may; a root
    /// player or a helper with `keyctrl` reads its buttons; what lasts a tick goes back to how it
    /// is by default, and, out of its hit pause, it spends a tick of moving through a pause.
    ///
    /// Ikemen-GO moves a `PalFX` on once the player's states have run, and shows it as it was
    /// before that step, so an effect shows on the tick it is made and for as many ticks as its
    /// `time` says. Moving it on here, as the next tick begins, shows the same.
    fn prepare_player(&mut self, slot: usize) {
        if self.world.players.palette_owner(slot) == slot {
            self.world.players[slot].palette_effect.advance();
        }
        let player = &self.world.players[slot];
        let is_root = player.helper.is_none();
        let reads_buttons = reads_buttons(player);
        if is_root {
            self.auto_turn(slot);
        }
        self.begin_player_tick(slot);
        if reads_buttons {
            self.read_input(slot);
        }
        self.reset_for_this_tick(slot);
        if !self.world.frozen[slot] {
            self.spend_pause_move_time(slot);
        }
    }

    /// A player's states and what follows them. Follows Ikemen-GO: in training, training's rules
    /// for it run first; in its hit pause it runs only the controllers that say to, and its `Time`
    /// and the time since its projectiles' last contact stand still while the ticks its state has
    /// run go on; its guard flag is worked out again from the state its states left; out of its
    /// hit pause, what being hit counts down follows. Then the offset it is drawn at is
    /// complete, it is held on the screen and the stage, and the targets it holds go where it
    /// holds them.
    ///
    /// Follows Ikemen-GO: a hold ends in its holder's own tick, once its time is used up, so a
    /// target that runs before its holder reads the hold of its holder's last tick. A holder gone
    /// during its tick holds no one.
    fn update_player(&mut self, slot: usize) {
        // Its `P2` as everyone stands now, those that ran before it moved. Follows Ikemen-GO.
        self.world.choose_opponent(slot);
        // In a fight of training mode, training's rules for the player run once on each of its
        // ticks, first, before its -3, -2 and -1 states and the state it is in, and on the ticks
        // its hit pause freezes as on the others. Follows Ikemen-GO.
        if self.world.training.is_some() {
            self.world.follow_training_rules(slot);
        }
        let frozen = self.world.frozen[slot];
        let keeps_last_drawing = frozen && self.plays_by_older_rules(slot);
        self.run_states(slot, frozen);
        if !self.world.players[slot].in_use {
            return;
        }
        // The guard flag goes by the state its state code left too, in its hit pause as well.
        // Follows Ikemen-GO.
        self.world.update_guard_flag(slot);
        let player = &mut self.world.players[slot];
        let cells = &mut player.cells;
        if !frozen {
            cells[cell::TIME] = cells[cell::TIME].saturating_add(1);
            player.projectile_contact.count_tick();
        }
        cells[cell::STATE_TICKS] = cells[cell::STATE_TICKS].saturating_add(1);
        if !frozen {
            self.after_states(slot);
        }
        // Kept from the last tick, the offset already holds `draw.offset`.
        if !keeps_last_drawing {
            self.world.apply_draw_offset(slot);
        }
        self.world.hold_on_screen(slot);
        self.world.hold_on_stage(slot);
        self.world.place_held_targets(slot);
    }

    /// Whether the state the player in `slot` runs is of a character older than 1.0.
    fn plays_by_older_rules(&self, slot: usize) -> bool {
        let owner = self.world.players[slot].state_owner;
        self.world.data.characters[owner].plays_by_older_rules()
    }

    /// One tick less of moving through a pause. Being hit ends what there was, when there is none.
    ///
    /// Follows Ikemen-GO: out of its hit pause, a player that runs spends a tick of its move time
    /// for the pause in force, a super pause's when one is, and never below 0; with no pause in
    /// force, a player being hit loses what it had left of both.
    fn spend_pause_move_time(&mut self, slot: usize) {
        let in_force = self.world.pauses.in_force;
        let player = &mut self.world.players[slot];
        match in_force {
            Some(kind) => {
                let left = player.move_times.in_kind_mut(kind);
                if *left > 0 {
                    *left -= 1;
                }
            }
            None if player.move_type() == MoveType::BeingHit => {
                player.move_times = MoveTimes::NONE;
            }
            None => {}
        }
    }

    /// What lasts a tick goes back to how it is by default. Follows Ikemen-GO: out of its hit
    /// pause, a player that fights as a player does, a root player or a `player` helper, is held
    /// on the screen and moves the camera, and pushes others from the intro to the round's end;
    /// a normal helper does none of that; and `Width` is gone. Its draw offset, how it is drawn
    /// and what it asserts go each tick, in its hit pause too, but for a character older than 1.0,
    /// which keeps them through its hit pause. A knocked-out partner is then set aside.
    fn reset_for_this_tick(&mut self, slot: usize) {
        let frozen = self.world.frozen[slot];
        let keeps_last_drawing = frozen && self.plays_by_older_rules(slot);
        let round_lets_push = PUSHING_PHASES.contains(&self.world.round.phase());
        let player = &mut self.world.players[slot];
        if !frozen {
            let like_a_player = player.helper.is_none_or(|helper| helper.is_player_type());
            player.stays_on_screen = like_a_player;
            player.moves_camera_x = like_a_player;
            player.moves_camera_y = like_a_player;
            player.pushes_players = like_a_player && round_lets_push;
            player.width = PlayerWidth::default();
        }
        if !keeps_last_drawing {
            player.draw_offset = GameVector::ZERO;
            player.draw_offset_has_size = false;
            player.drawing.begin_tick();
            player.assertions = Assertions::NONE;
        }
        self.set_knocked_out_partner_aside(slot);
    }

    /// Every running player picks the element of its animation it shows on this tick, but in
    /// its hit pause, once its states have run and before players push each other and hits are
    /// looked for. Follows Ikemen-GO: the boxes a tick checks are those of the element it shows.
    fn show_animations(&mut self, runs: &SlotFlags) {
        for (slot, &running) in runs.iter().enumerate().take(self.world.players.reach()) {
            let player = &mut self.world.players[slot];
            if !running || !player.in_use || self.world.frozen[slot] {
                continue;
            }
            let animation = self.world.data.characters[player.animation_owner]
                .animations
                .at(player.animation_index);
            player.animation.show(animation);
        }
    }

    /// Every running player's animation moves on from the element it shows, but in its hit
    /// pause, which holds the element, and with it the boxes, to the end of a tick on which
    /// another's hit ends it. Follows Ikemen-GO.
    fn step_animations(&mut self, runs: &SlotFlags) {
        for (slot, &running) in runs.iter().enumerate().take(self.world.players.reach()) {
            let player = &mut self.world.players[slot];
            if !running || !player.in_use || self.world.frozen[slot] {
                continue;
            }
            let animation = self.world.data.characters[player.animation_owner]
                .animations
                .at(player.animation_index);
            player.animation.step(animation);
            player.set_animation_time(animation);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn helper(key_control: bool) -> Player {
        Player {
            helper: Some(crate::helper::Helper {
                id: 0,
                parent: 0,
                parent_id: 0,
                root: 0,
                helper_type: mugen_states::HelperType::Normal,
                key_control,
                own_palette: false,
                follows_colors_of: None,
                born: 0,
            }),
            ..Player::default()
        }
    }

    #[test]
    fn game_time_is_the_fights_tick_and_stops_at_the_largest_number() {
        assert_eq!(game_time_at(0), 0);
        assert_eq!(game_time_at(1234), 1234);
        assert_eq!(game_time_at(u32::MAX), i32::MAX);
    }

    #[test]
    fn root_players_and_helpers_with_keyctrl_read_buttons() {
        assert!(reads_buttons(&Player::default()));
        assert!(reads_buttons(&helper(true)));
        assert!(!reads_buttons(&helper(false)));
    }

    /// The size of the game, and of the characters' coordinates: the stock 320 by 240.
    const GAME_SIZE: mugen_geometry::Size = mugen_geometry::Size::new(320, 240);
    /// `mugen.cfg`'s round time in the stock game, in counts of the timer.
    const ROUND_TIME: i32 = 99;
    /// Any seed: nothing below draws on chance.
    const SEED: i32 = 1;
    /// Ticks each fight below runs: a second at the stock game speed, from the round's start.
    const TICKS_RUN: u32 = 60;
    const STAGE: &str = "[Camera]\n[PlayerInfo]\n[BGdef]\n";
    const FIGHT_SCREEN: &str = "[Lifebar]\n";
    const ACTIONS: &str = "[Begin Action 0]\n0,0, 0,0, 2\n";

    /// A fight of `roots` with room for `helpers` helpers, after [`TICKS_RUN`] ticks with nothing
    /// held. Every root player is the same standing character.
    fn fight_after_ticks(roots: &[crate::RootPlayer], helpers: usize) -> crate::FightState {
        let stage = mugen_stages::StageDefinition::from_text(
            "stages/a.def",
            &mugen_text::TextFile::parse(STAGE),
            mugen_text::NO_LANGUAGE,
        );
        let fight_screen =
            crate::FightScreenDefinition::from_text("data/fight.def", &mugen_text::TextFile::parse(FIGHT_SCREEN));
        let character = mugen_characters::CharacterData::standing(
            GAME_SIZE,
            mugen_characters::CharacterSize::default(),
            mugen_animations::AnimationFile::from_text(&mugen_text::TextFile::parse(ACTIONS)),
            GAME_SIZE.width,
        )
        .expect("a standing character");
        let data = FightData {
            characters: crate::FightCharacters::new([&character; crate::MOST_ROOT_PLAYERS]),
            teams: crate::Teams::new(roots),
            ..FightData::versus(&stage, &fight_screen, [&character; SIDE_COUNT], GAME_SIZE)
        };
        let rules = crate::FightRules {
            helper_maximum: helpers,
            ..crate::FightRules::default()
        };
        let mut fight = crate::FightState::new(data, Random::new(SEED), ROUND_TIME).with_rules(data, rules);
        for _ in 0..TICKS_RUN {
            fight.tick(&data, [mugen_input::ButtonSet::EMPTY; crate::PERSON_COUNT]);
        }
        fight
    }

    /// Ticks a fight of `roots` with room for the fewest helpers and for the most: either way it
    /// has fewer slots than [`MOST_PLAYER_SLOTS`] but with four root players and the most helpers,
    /// and a tick goes only through the slots the fight has.
    fn ticks_with_any_room_for_helpers(roots: &[crate::RootPlayer]) {
        for helpers in [crate::FEWEST_HELPERS, crate::MOST_HELPERS] {
            let fight = fight_after_ticks(roots, helpers);
            assert_eq!(fight.players.len(), roots.len() + helpers);
            assert_eq!(fight.tick, TICKS_RUN);
        }
    }

    #[test]
    fn two_root_players_tick_with_fewer_slots_than_a_fight_can_hold() {
        ticks_with_any_room_for_helpers(&[crate::RootPlayer::alone_on(0), crate::RootPlayer::alone_on(1)]);
    }

    #[test]
    fn four_root_players_tick_with_fewer_slots_than_a_fight_can_hold() {
        let computer = crate::Controller::Computer {
            level: crate::LOWEST_AI_LEVEL,
        };
        let first_partner = SIDE_COUNT;
        ticks_with_any_room_for_helpers(&[
            crate::RootPlayer::alone_on(0),
            crate::RootPlayer::partner_on(0, first_partner, computer),
            crate::RootPlayer::alone_on(1),
            crate::RootPlayer::partner_on(1, first_partner + 1, computer),
        ]);
    }
}
