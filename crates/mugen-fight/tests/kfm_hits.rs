//! Stock KFM hitting stock KFM: a punch landing, the same punch guarded, a throw and a trip, tick
//! by tick. What is expected comes from reading KFM's `.cns` and `.air` and the fight's
//! `fight.def` and `fightfx.air`.
//!
//! The game is 640 wide and KFM is written for 320, so each of its units is two of the game's.
//!
//! Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

use std::path::PathBuf;

use mugen_animations::AnimationFile;
use mugen_expressions::cell;
use mugen_fight::{ExplodAnimations, FightScreenDefinition, FightSoundFile, FightState};
use mugen_geometry::{GameVector, Size};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;
use mugen_sounds::SoundId;

#[path = "../examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;

use fight_files::{read_character, read_stage, read_text, stock_definition, FightFiles};

const GAME_WIDTH: u32 = 640;
/// Game units per KFM unit.
const KFM_SCALE: f64 = 2.0;
const STANDING: i32 = 0;
const CROUCHING: i32 = 11;
/// Long enough for its animation of crouching to end, which is what gets it to state 11.
const TICKS_TO_CROUCH: usize = 20;
/// Where the second player starts on KFM's stage, facing left.
const SECOND_PLAYER_X: f64 = 140.0;
const FULL_LIFE: i32 = 1000;

/// `[Statedef 200]`, the standing light punch: `poweradd = 10`, and its `HitDef`'s
/// `damage = 23`, `pausetime = 8, 8`, `ground.hittime = 11`, `ground.slidetime = 5`,
/// `sparkno = 0`, `sparkxy = -10, -76`, `hitsound = 5, 0`, `guardsound = 6, 0`.
const PUNCH_STATE: i32 = 200;
const PUNCH_POWER: i32 = 10;
const PUNCH_DAMAGE: i32 = 23;
const PUNCH_PAUSE: usize = 8;
const PUNCH_HIT_TIME: usize = 11;
/// Action 200's first element lasts 2 ticks and its second 1; its third has the `Clsn1`.
const TICKS_TO_PUNCH_CONTACT: usize = 3;
/// Close enough for the punch's reach, far enough that bodies don't push.
const PUNCH_DISTANCE: f64 = 136.0;

/// KFM's `ground.front = 16`.
const KFM_GROUND_FRONT: f64 = 16.0;

/// `[Statedef 440]`, the crouching strong kick: `poweradd = 35`, `damage = 72`,
/// `pausetime = 12, 12`, `ground.type = Trip`, `fall = 1`.
const TRIP_STATE: i32 = 440;
const TRIP_POWER: i32 = 35;
const TRIP_DAMAGE: i32 = 72;
const TRIP_SHAKE: usize = 12;
/// Action 440's elements last 4, 3 and 2 ticks before the one with the `Clsn1`.
const TICKS_TO_TRIP_CONTACT: usize = 9;
const TRIP_DISTANCE: f64 = 88.0;

/// The throw, `[Statedef 800]`: a `HitDef` on its first tick, `p1stateno = 810`,
/// `p2stateno = 820`; `[Statedef 821]` lands the target with `damage = 78` and gives it 40 power.
const THROWING_STATE: i32 = 810;
const THROWN_STATE: i32 = 820;
const THROW_DAMAGE: i32 = 78;
const THROWN_POWER: i32 = 40;
/// Both bodies' fronts touching: `p2bodydist X < 3` lets the throw start.
const THROW_DISTANCE: f64 = 2.0 * KFM_GROUND_FRONT * KFM_SCALE;

/// `Default.Attack.LifeToPowerMul = .7` and `Default.GetHit.LifeToPowerMul = .6` of
/// `data/mugen.cfg`, cut toward zero; a guard gives half of a hit's.
fn power_from_hitting(damage: i32) -> i32 {
    damage * 7 / 10
}

fn power_from_being_hit(damage: i32) -> i32 {
    damage * 6 / 10
}

/// The engine's own states of `common1.cns`.
const STANDING_HIT_SHAKE: i32 = 5000;
const STANDING_HIT_SLIDE: i32 = 5001;
const TRIPPED: i32 = 5070;
const TRIPPED_FALLING: i32 = 5071;
const HIT_GROUND: i32 = 5100;
const LYING_DOWN: i32 = 5110;
const GETTING_UP: i32 = 5120;
const WALKING: i32 = 20;
/// KFM's `stand.friction`.
const KFM_STAND_FRICTION: f64 = 0.85;
/// How near a velocity worked out here is to one the fight worked out in its own steps.
const VELOCITY_TOLERANCE: f64 = 1e-4;
/// Long enough for a walk to be under way.
const WALK_TICKS: usize = 4;
const GUARD_START: i32 = 120;
const STANDING_GUARD: i32 = 130;
const STANDING_GUARD_SHAKE: i32 = 150;
const STANDING_GUARD_PUSHED: i32 = 151;

/// `fightfx.air`'s actions for KFM's `sparkno = 0` and `guard.sparkno = 40`.
const PUNCH_SPARK: i32 = 0;
const GUARD_SPARK: i32 = 40;

fn scene() -> Option<(FightFiles, FightState)> {
    let Some(content) = std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from) else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return None;
    };
    let kfm = || read_character(&content, &stock_definition(&content, "kfm"), GAME_WIDTH).unwrap();
    let data = content.join("data");
    let mut fight_screen = FightScreenDefinition::from_text("fight.def", &read_text(&data.join("fight.def")).unwrap());
    fight_screen.effects = AnimationFile::from_text(&read_text(&data.join("fightfx.air")).unwrap());
    let files = FightFiles {
        stage: read_stage(&content, "kfm.def").unwrap(),
        fight_screen,
        first: kfm(),
        second: kfm(),
        game_size: Size::new(GAME_WIDTH, 480),
    };
    let mut state = FightState::new(files.data(), Random::new(1), 99);
    state.skip_intro();
    Some((files, state))
}

fn held(written: &str) -> ButtonSet {
    let mut buttons = ButtonSet::EMPTY;
    for letter in written.chars() {
        buttons.insert(match letter {
            'U' => PlayerButton::Up,
            'D' => PlayerButton::Down,
            'R' => PlayerButton::Right,
            'L' => PlayerButton::Left,
            'a' => PlayerButton::A,
            'b' => PlayerButton::B,
            'x' => PlayerButton::X,
            'y' => PlayerButton::Y,
            other => panic!("no button {other}"),
        });
    }
    buttons
}

struct Play<'a> {
    files: &'a FightFiles,
    state: FightState,
}

impl Play<'_> {
    /// `first` and `second` held by each side, as written on the pad: the first player faces
    /// right, so its forward is `R`, and the second's is `L`.
    fn tick(&mut self, first: &str, second: &str) {
        self.state.tick(&self.files.data(), [held(first), held(second)]);
    }

    fn ticks(&mut self, count: usize, first: &str, second: &str) {
        for _ in 0..count {
            self.tick(first, second);
        }
    }

    fn state_number(&self, side: usize) -> i32 {
        self.state.players[side].cells[cell::STATE_NUMBER]
    }

    fn time(&self, side: usize) -> i32 {
        self.state.players[side].cells[cell::TIME]
    }

    fn life(&self, side: usize) -> i32 {
        self.state.players[side].cells[cell::LIFE]
    }

    fn power(&self, side: usize) -> i32 {
        self.state.players[side].cells[cell::POWER]
    }

    /// The sparks of hits showing, by their actions and whose actions they are, with where they
    /// are and their scale: the explods that belong to no one, shown on top.
    fn sparks(&self) -> Vec<(i32, ExplodAnimations, GameVector, f32)> {
        let data = self.files.data();
        self.state
            .explods
            .iter()
            .filter(|explod| explod.owner.is_none() && explod.on_top)
            .map(|explod| {
                let action = explod.animation_file(&data).at(explod.animation_index).number;
                (action, explod.animations, explod.position, explod.scale.x)
            })
            .collect()
    }

    fn control(&self, side: usize) -> bool {
        self.state.players[side].cells[cell::CONTROL] != 0
    }

    /// Both standing in control, `distance` apart. The stock `fight.def` gives control
    /// `ctrl.time` into the fight.
    fn settle(&mut self, distance: f64) {
        while !self.control(0) || !self.control(1) {
            self.tick("", "");
        }
        self.ticks(2, "", "");
        assert_eq!(self.state_number(0), STANDING);
        assert_eq!(self.state_number(1), STANDING);
        self.state.players[0].position.x = SECOND_PLAYER_X - distance;
        assert_eq!(self.state.players[1].position.x, SECOND_PLAYER_X);
    }

    /// Ticks until `side` is in `state`, at most `limit`, returning how many it took.
    fn until_state(&mut self, side: usize, state: i32, limit: usize) -> usize {
        for count in 1..=limit {
            self.tick("", "");
            if self.state_number(side) == state {
                return count;
            }
        }
        panic!(
            "side {side} never reached state {state} in {limit} ticks; it is in {}",
            self.state_number(side)
        );
    }
}

fn with_scene(test: impl Fn(&FightFiles, FightState)) {
    if let Some((files, state)) = scene() {
        test(&files, state);
    }
}

#[test]
fn a_light_punch_lands_pauses_both_and_pushes_the_target_back() {
    with_scene(|files, state| {
        let mut play = Play { files, state };
        play.settle(PUNCH_DISTANCE);
        play.tick("x", "");
        assert_eq!(play.state_number(0), PUNCH_STATE);
        assert_eq!(play.power(0), PUNCH_POWER);
        play.ticks(TICKS_TO_PUNCH_CONTACT - 1, "", "");
        assert_eq!(play.state_number(1), STANDING, "no contact before the third element");

        // Contact: the target goes into its shake at once, with its power, but its life drops
        // only after its next states.
        play.tick("", "");
        assert_eq!(play.state_number(1), STANDING_HIT_SHAKE);
        assert_eq!(play.state.players[0].cells[cell::MOVE_HIT], 1);
        assert_eq!(play.power(0), PUNCH_POWER + power_from_hitting(PUNCH_DAMAGE));
        assert_eq!(play.power(1), power_from_being_hit(PUNCH_DAMAGE));
        assert_eq!(play.life(1), FULL_LIFE);
        let sparks: Vec<_> = play.sparks().iter().map(|spark| (spark.0, spark.1)).collect();
        assert_eq!(sparks, [(PUNCH_SPARK, ExplodAnimations::Fight)]);
        // In front of the target as the attacker sees it, at the attacker's height:
        // 140 - (16 - 10) * 2 across, and -76 * 2 up.
        let spark = play.sparks()[0].2;
        assert_eq!(
            spark,
            GameVector::new(
                SECOND_PLAYER_X - (KFM_GROUND_FRONT - 10.0) * KFM_SCALE,
                -76.0 * KFM_SCALE
            )
        );
        let hit_sound = play
            .state
            .sounds
            .iter()
            .find(|sound| sound.file == FightSoundFile::Common);
        assert_eq!(hit_sound.map(|sound| sound.sound), Some(SoundId::new(5, 0)));

        // The attacker is frozen for the pause, its `Time` and its `MoveHit` held.
        let frozen_time = play.time(0);
        for tick in 0..PUNCH_PAUSE {
            play.tick("", "");
            assert_eq!(play.time(0), frozen_time, "attacker frozen, tick {tick} of the pause");
            assert_eq!(play.state.players[0].cells[cell::MOVE_HIT], 1);
            assert_eq!(play.state_number(1), STANDING_HIT_SHAKE);
            assert_eq!(play.life(1), FULL_LIFE - PUNCH_DAMAGE);
        }
        // Both free again: the attacker's `MoveHit` counts on, and the target, its shake over,
        // slides back.
        play.tick("", "");
        assert_eq!(play.time(0), frozen_time + 1);
        assert_eq!(play.state.players[0].cells[cell::MOVE_HIT], 2);
        assert_eq!(play.state_number(1), STANDING_HIT_SLIDE);
        assert!(play.state.players[1].position.x > SECOND_PLAYER_X);

        // After its hit time the target stands again in control. Its stun counts down by one a tick
        // from `ground.hittime`, from the tick its shake ends, the one before this slide's first,
        // and `HitOver` is true once it is below 0. State 5001 reads it the tick after, and stands
        // it.
        let ticks = play.until_state(1, STANDING, 4 * PUNCH_HIT_TIME);
        assert_eq!(ticks, PUNCH_HIT_TIME, "from the slide's first tick to standing");
        assert!(play.control(1));
        assert_eq!(play.life(1), FULL_LIFE - PUNCH_DAMAGE);
        assert_eq!(play.state_number(0), STANDING);
    });
}

#[test]
fn a_player_walking_back_as_an_attack_starts_guards_with_the_velocity_it_had() {
    with_scene(|files, state| {
        let mut play = Play { files, state };
        play.settle(PUNCH_DISTANCE);
        play.ticks(WALK_TICKS, "", "R");
        assert_eq!(play.state_number(1), WALKING);
        let walking = play.state.players[1].velocity.x;
        assert!(walking > 0.0, "back, away from the first player");
        // Still walking on the punch's first tick; on the next it is in guard distance and
        // starts to guard, its velocity kept and slowed by the standing friction from then on.
        play.tick("x", "R");
        assert_eq!(play.state_number(1), WALKING);
        play.tick("", "R");
        assert_eq!(play.state_number(1), GUARD_START);
        let slowed = |velocity: f64, ticks: i32| velocity * KFM_STAND_FRICTION.powi(ticks);
        assert!((play.state.players[1].velocity.x - slowed(walking, 1)).abs() < VELOCITY_TOLERANCE);
        play.tick("", "R");
        assert_eq!(play.state_number(1), STANDING_GUARD);
        assert!((play.state.players[1].velocity.x - slowed(walking, 2)).abs() < VELOCITY_TOLERANCE);
    });
}

#[test]
fn a_guarded_punch_costs_no_life_and_gives_half_the_power() {
    with_scene(|files, state| {
        let mut play = Play { files, state };
        play.settle(PUNCH_DISTANCE);
        // The second player holds back, which is right for it, from the tick after the punch's
        // first, so it doesn't walk back first.
        play.tick("x", "");
        play.tick("", "R");
        assert_eq!(play.state_number(1), GUARD_START, "an attack in guard distance");
        assert_eq!(play.state.players[1].velocity.x, 0.0, "it never walked");
        play.tick("", "R");
        assert_eq!(play.state_number(1), STANDING_GUARD);
        play.tick("", "R");
        assert_eq!(play.state_number(1), STANDING_GUARD_SHAKE);
        assert_eq!(play.state.players[0].cells[cell::MOVE_GUARDED], 1);
        assert_eq!(play.state.players[0].cells[cell::MOVE_HIT], 0);
        assert_eq!(play.power(0), PUNCH_POWER + power_from_hitting(PUNCH_DAMAGE) / 2);
        assert_eq!(play.power(1), power_from_being_hit(PUNCH_DAMAGE) / 2);
        let sparks: Vec<_> = play.sparks().iter().map(|spark| spark.0).collect();
        assert_eq!(sparks, [GUARD_SPARK]);
        let guard_sound = play
            .state
            .sounds
            .iter()
            .find(|sound| sound.file == FightSoundFile::Common);
        assert_eq!(guard_sound.map(|sound| sound.sound), Some(SoundId::new(6, 0)));

        play.ticks(PUNCH_PAUSE, "", "R");
        assert_eq!(play.state_number(1), STANDING_GUARD_SHAKE, "shaking through the pause");
        play.tick("", "R");
        assert_eq!(play.state_number(1), STANDING_GUARD_PUSHED);
        // Its push lasts for the punch's hit time, and control comes back sooner, after its slide.
        // Once the punch is over and nothing is in guard distance, holding back walks it back.
        // Follows Ikemen-GO: a player with control walks by what it holds, before its states run,
        // in a guard state too, so it doesn't stop at the guard's end first.
        for _ in 0..PUNCH_HIT_TIME {
            play.tick("", "R");
            if play.state_number(1) != STANDING_GUARD_PUSHED {
                break;
            }
        }
        assert_eq!(play.state_number(1), WALKING, "out of its push");
        assert_eq!(play.life(1), FULL_LIFE);
    });
}

#[test]
fn a_throw_holds_the_target_then_lands_it() {
    with_scene(|files, state| {
        let mut play = Play { files, state };
        play.settle(THROW_DISTANCE);
        // State 800 starts, its `HitDef` turns on at `Time = 0`, and its box is out on its first
        // element: the check after both players' states finds it on the button's own tick.
        play.tick("Ry", "");
        assert_eq!(play.state_number(0), THROWING_STATE);
        assert_eq!(play.state_number(1), THROWN_STATE);
        // The thrown player runs the thrower's states.
        assert_eq!(play.state.players[1].state_owner, 0);
        assert_eq!(play.power(1), 0, "a throw's HitDef gives nothing until it lands");

        play.until_state(1, HIT_GROUND, 120);
        assert_eq!(play.state.players[1].state_owner, 1, "back in its own states");
        assert_eq!(play.life(1), FULL_LIFE - THROW_DAMAGE);
        assert_eq!(play.power(1), THROWN_POWER);
        play.until_state(1, LYING_DOWN, 60);
        play.until_state(1, GETTING_UP, 120);
        play.until_state(1, STANDING, 60);
        assert_eq!(play.life(1), FULL_LIFE - THROW_DAMAGE);
    });
}

#[test]
fn a_trip_knocks_the_target_down_without_a_bounce() {
    with_scene(|files, state| {
        let mut play = Play { files, state };
        play.settle(TRIP_DISTANCE);
        play.ticks(TICKS_TO_CROUCH, "D", "");
        assert_eq!(play.state_number(0), CROUCHING);
        play.tick("Db", "");
        assert_eq!(play.state_number(0), TRIP_STATE);
        let power_before = play.power(0);
        assert_eq!(power_before, TRIP_POWER);
        play.ticks(TICKS_TO_TRIP_CONTACT - 1, "D", "");
        assert_eq!(play.state_number(1), STANDING);
        play.tick("D", "");
        assert_eq!(play.state_number(1), TRIPPED);
        assert_eq!(play.power(0), TRIP_POWER + power_from_hitting(TRIP_DAMAGE));
        assert_eq!(play.power(1), power_from_being_hit(TRIP_DAMAGE));

        // It shakes, then falls, then lies down without bouncing: a trip skips `HIT_GROUND`. Its
        // shake counts down by one a tick from `pausetime`'s second number, and `HitShakeOver` is
        // true once it is over: state 5070 reads it the tick after, and falls.
        let ticks = play.until_state(1, TRIPPED_FALLING, 4 * TRIP_SHAKE);
        assert_eq!(ticks, TRIP_SHAKE + 1, "from contact to falling");
        assert_eq!(play.life(1), FULL_LIFE - TRIP_DAMAGE);
        let mut states = Vec::new();
        while play.state_number(1) != LYING_DOWN {
            play.tick("", "");
            states.push(play.state_number(1));
            assert!(states.len() < 120, "never lay down");
        }
        assert!(!states.contains(&HIT_GROUND), "a trip doesn't bounce");
        play.until_state(1, GETTING_UP, 120);
        play.until_state(1, STANDING, 60);
        assert!(play.control(1));
    });
}

#[test]
fn a_fight_spark_is_drawn_in_its_motifs_units() {
    // The stock `fight.def` is written for 320, at scale 1; the stock motif's own is written in
    // its motif's 1280, at scale 4. Both make a spark as large as KFM's own pixels.
    for (local_width, effects_scale) in [(320, 1.0), (1280, 4.0)] {
        let Some((mut files, state)) = scene() else {
            return;
        };
        files.fight_screen.local_width = local_width;
        files.fight_screen.effects_scale = effects_scale;
        let mut play = Play { files: &files, state };
        play.settle(PUNCH_DISTANCE);
        play.tick("x", "");
        play.ticks(TICKS_TO_PUNCH_CONTACT, "", "");
        assert_eq!(play.sparks()[0].3 as f64, KFM_SCALE, "fight.def {local_width} wide");
    }
}
