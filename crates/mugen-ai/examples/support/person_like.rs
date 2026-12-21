//! [`Persona`]: a scripted opponent set by the numbers a person's play shows, and
//! [`PersonPlay`], which plays one.
//!
//! The other scripts each have one habit and no limits: they press on the tick they mean to.
//! A level that beats them all can still be one no ordinary player has a chance against, and
//! nothing they measure says so. A persona has a person's limits instead. It sets about an
//! attack every so often and not sooner, it walks or jumps in for it and sometimes presses from
//! too far, it presses light buttons far more than it enters a motion, it sees what comes at
//! it late and by a time that differs from one occasion to the next, and it guards only some
//! of what it sees.
//!
//! The numbers of [`Persona::CASUAL`] are those of matches a person played and lost, read
//! from their play logs: how soon an attack follows being free, from how far, how many of them
//! in the air, crouching and special, how much was guarded. Against the level those matches
//! were lost to it loses as that person did, with the same share of its time spent hit and
//! about as many attacks a minute, and it does a little over half the damage that person
//! did: it is somewhat weaker than who it stands for. [`Persona::NEWCOMER`] is that person
//! made less practised, by assumption, until play logs of such people say otherwise.
//!
//! A persona is no judge of how strong a level is: it doesn't change its play as a person
//! does, and one person's matches on one character are behind it. It shows whether someone
//! with a person's hands and eyes gets to play at all, which no script without them does, and
//! the levels below the seventh were set against it.

use mugen_characters::{MoveCatalog, MoveRole};
use mugen_expressions::{MoveType, StateType};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;

use super::move_picks::{starts_from_control, PickedMove};
use super::{CatalogPlay, Scene, ATTACKS, NO_THREAT, PRESS_TICKS};

/// How many places the tables a persona draws from have: each is as likely as any other.
const DRAWN_FROM: usize = 8;
/// How many ticks of what threatened the player are kept: more than the slowest sight.
const SIGHT_KEPT: usize = 48;
/// How many of a character's special moves a persona plays with.
const SPECIALS_KEPT: usize = 8;
/// A jump is made at an opponent no farther than this many of the jump's own travel.
const JUMPS_FROM_PART: f64 = 1.1;
/// In the air, the button is pressed no farther from the opponent than this, in the units a
/// script's distances are written in.
const AIR_PRESS_WITHIN: f64 = 120.0;
/// How many ticks after a press a second button follows, when one does.
const FOLLOW_UP_AFTER: u8 = 8;
/// A threat nearer than this is one to guard, in the units a script's distances are written in.
const GUARDS_WITHIN: f64 = 220.0;
/// Every share is in a hundred.
const HUNDRED: i32 = 100;

/// The numbers of one person-like opponent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Persona {
    /// How many ticks late it sees what comes at it: drawn anew for each thing that comes.
    pub sight_ticks: [u8; DRAWN_FROM],
    /// How many ticks it lets pass, free on the ground, before it sets about its next attack.
    pub pause_ticks: [u16; DRAWN_FROM],
    /// From how far it presses a button on the ground, in the units a script's distances are
    /// written in: it walks in as far as that and no farther, whether or not the button
    /// reaches from there.
    pub presses_from: [u16; DRAWN_FROM],
    /// Of a hundred things it sees coming in time, how many it guards.
    pub guard_percent: u8,
    /// Of a hundred attacks, how many are a jump at the opponent with a button on the way down,
    /// and how many a special move.
    pub air_percent: u8,
    pub special_percent: u8,
    /// Of a hundred attacks on the ground, how many are made crouching.
    pub crouch_percent: u8,
    /// Of a hundred jumps at the opponent, how many are made from where it stands, however
    /// far that is.
    pub jumps_from_anywhere_percent: u8,
    /// Of a hundred presses on the ground, how many are followed by a second button.
    pub follow_up_percent: u8,
    /// Of a hundred presses on the ground, after how many the same button is pressed again
    /// from where it stands, the moment it can.
    pub again_percent: u8,
    /// How often in a hundred each of the four attack buttons is the one pressed: the two
    /// light ones, then the two strong ones.
    pub button_percents: [u8; ATTACKS.len()],
}

impl Persona {
    /// Someone who hasn't played fighting games: slower to set about anything, jumping a lot
    /// and from anywhere, pressing from too far, with no motion in their hands and no guard.
    /// Assumed.
    pub const NEWCOMER: Self = Self {
        sight_ticks: [20, 23, 25, 26, 28, 31, 36, 44],
        pause_ticks: [4, 8, 12, 18, 25, 35, 50, 80],
        presses_from: [60, 100, 130, 160, 190, 220, 260, 320],
        guard_percent: 0,
        air_percent: 45,
        special_percent: 0,
        crouch_percent: 10,
        jumps_from_anywhere_percent: 60,
        follow_up_percent: 25,
        again_percent: 50,
        button_percents: [50, 30, 10, 10],
    };

    /// Someone who plays now and then and says they aren't good at it: the numbers of the
    /// matches such a person played. Light buttons, a third of them in the air, a special move
    /// once in twenty-five attacks, nothing guarded.
    pub const CASUAL: Self = Self {
        sight_ticks: [16, 18, 19, 20, 21, 23, 26, 34],
        pause_ticks: [0, 1, 1, 2, 3, 4, 6, 10],
        presses_from: [90, 110, 125, 140, 160, 180, 200, 220],
        guard_percent: 0,
        air_percent: 37,
        special_percent: 4,
        crouch_percent: 28,
        jumps_from_anywhere_percent: 30,
        follow_up_percent: 10,
        again_percent: 35,
        button_percents: [60, 30, 6, 4],
    };
}

/// What a persona has set about.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Intent {
    /// Nothing yet: the pause runs.
    #[default]
    Nothing,
    /// A button on the ground, crouching or not.
    Ground { button: PlayerButton, crouching: bool },
    /// A jump at the opponent, and a button on the way down.
    JumpIn { button: PlayerButton, jumped: bool },
    /// One of the character's special moves.
    Special { picked: PickedMove },
}

/// What a persona keeps between ticks. All of it is plain values, so that a copy of a script
/// plays on as the script does.
#[derive(Clone, Copy)]
pub struct PersonPlay {
    intent: Intent,
    pause: u16,
    /// From how far this attack's button is pressed, when it is one on the ground, and whether
    /// its jump is made from wherever the player stands, when it is one in the air.
    presses_from: u16,
    jumps_from_anywhere: bool,
    /// It was hit since its last attack: it presses the moment it can and from where it is, as
    /// someone does who kept pressing all the while.
    out_of_a_hit: bool,
    /// Buttons being pressed, and for how many ticks more.
    pressed: ButtonSet,
    press_ticks: u8,
    /// A second button to press, and in how many ticks.
    follow_up: Option<PlayerButton>,
    follow_up_in: u8,
    /// How near what threatened the player was on each of the last ticks, and whether the
    /// opponent was crouching then.
    threats: [u16; SIGHT_KEPT],
    crouching: [bool; SIGHT_KEPT],
    /// How late the thing coming now is seen, whether something comes, and whether it is one
    /// this persona guards.
    sight: u8,
    coming: bool,
    guards_it: bool,
    /// The character's special moves, and the catalog they are of.
    specials: [Option<PickedMove>; SPECIALS_KEPT],
    special_count: u8,
    specials_of: u64,
}

impl Default for PersonPlay {
    fn default() -> Self {
        Self {
            intent: Intent::Nothing,
            pause: 0,
            presses_from: 0,
            jumps_from_anywhere: false,
            out_of_a_hit: false,
            pressed: ButtonSet::EMPTY,
            press_ticks: 0,
            follow_up: None,
            follow_up_in: 0,
            threats: [NO_THREAT; SIGHT_KEPT],
            crouching: [false; SIGHT_KEPT],
            sight: 0,
            coming: false,
            guards_it: false,
            specials: [None; SPECIALS_KEPT],
            special_count: 0,
            specials_of: 0,
        }
    }
}

/// One of a table's places, each as likely as any other.
fn drawn<T: Copy>(table: &[T; DRAWN_FROM], random: &mut Random) -> T {
    table[random.new_int(0, DRAWN_FROM as i32 - 1) as usize]
}

/// Whether something that happens `percent` times in a hundred happens this time.
fn happens(percent: u8, random: &mut Random) -> bool {
    random.new_int(1, HUNDRED) <= percent as i32
}

impl PersonPlay {
    /// A round is over: what was under way is dropped, and what is known of the character
    /// kept.
    pub fn end_round(&mut self) {
        *self = Self {
            specials: self.specials,
            special_count: self.special_count,
            specials_of: self.specials_of,
            ..Self::default()
        };
    }

    /// The special moves of `catalog` someone standing free can make: those entered by a
    /// motion or more than one press, which is what takes hands.
    fn know_specials(&mut self, catalog: &MoveCatalog) {
        if self.specials_of == catalog.digest() {
            return;
        }
        self.specials_of = catalog.digest();
        self.specials = [None; SPECIALS_KEPT];
        self.special_count = 0;
        for (index, profile) in catalog.moves().iter().enumerate() {
            let special = matches!(profile.role, MoveRole::Special | MoveRole::Projectile | MoveRole::Super);
            if !special || !starts_from_control(catalog, profile) || self.special_count as usize == SPECIALS_KEPT {
                continue;
            }
            let reach = catalog.attack_of(profile).map_or(0, |attack| attack.reach.front);
            self.specials[self.special_count as usize] = Some(PickedMove {
                index: index as u16,
                reach,
                power_cost: profile.power_cost,
            });
            self.special_count += 1;
        }
    }

    /// Takes in how near what threatens the player is on tick `ticks`, and says how near what
    /// this persona sees by now was, with whether the opponent crouched then: nothing while it
    /// sees nothing coming. What comes and lands sooner than it is seen is never guarded, as
    /// with a person, who guards a quick attack only by having expected it.
    fn see(
        &mut self,
        persona: &Persona,
        threat: u16,
        scene: &Scene,
        ticks: u32,
        random: &mut Random,
    ) -> Option<(f64, bool)> {
        let now = ticks as usize % SIGHT_KEPT;
        self.threats[now] = threat;
        self.crouching[now] = scene.opponent.state_type() == StateType::Crouching;
        if threat != NO_THREAT && !self.coming {
            // Something new comes: how late it is seen and whether it is guarded are drawn for it.
            self.sight = drawn(&persona.sight_ticks, random);
            self.guards_it = happens(persona.guard_percent, random);
        }
        self.coming = threat != NO_THREAT;
        let late = (now + SIGHT_KEPT - self.sight as usize) % SIGHT_KEPT;
        let seen = self.threats[late];
        (seen != NO_THREAT).then_some((seen as f64, self.crouching[late]))
    }

    /// The button of this attack.
    fn button(persona: &Persona, random: &mut Random) -> PlayerButton {
        let mut drawn = random.new_int(1, HUNDRED);
        for (button, percent) in ATTACKS.iter().zip(persona.button_percents) {
            drawn -= percent as i32;
            if drawn <= 0 {
                return *button;
            }
        }
        ATTACKS[0]
    }

    /// What this persona sets about next.
    fn intend(&mut self, persona: &Persona, scene: &Scene, random: &mut Random) -> Intent {
        self.presses_from = drawn(&persona.presses_from, random);
        self.jumps_from_anywhere = happens(persona.jumps_from_anywhere_percent, random);
        if std::mem::take(&mut self.out_of_a_hit) {
            self.presses_from = u16::MAX;
            self.jumps_from_anywhere = true;
        }
        let kind = random.new_int(1, HUNDRED);
        let button = Self::button(persona, random);
        let crouching = happens(persona.crouch_percent, random);
        if kind <= persona.air_percent as i32 {
            return Intent::JumpIn { button, jumped: false };
        }
        if kind <= persona.air_percent as i32 + persona.special_percent as i32 && self.special_count > 0 {
            let place = random.new_int(0, self.special_count as i32 - 1) as usize;
            if let Some(picked) = self.specials[place].filter(|picked| scene.me.power() >= picked.power_cost) {
                return Intent::Special { picked };
            }
        }
        Intent::Ground { button, crouching }
    }

    /// Presses `held` for a press's ticks, starting now.
    fn press(&mut self, held: ButtonSet) -> ButtonSet {
        self.pressed = held;
        self.press_ticks = PRESS_TICKS as u8 - 1;
        held
    }

    /// The attack set about is made or given up: the pause before the next starts.
    fn done(&mut self, persona: &Persona, random: &mut Random) {
        self.intent = Intent::Nothing;
        self.pause = drawn(&persona.pause_ticks, random);
    }

    /// What `persona` holds on tick `ticks`, with `threat` how near what threatens its player
    /// is now. `play` enters its special moves and starts its jumps.
    pub fn next(
        &mut self,
        persona: &Persona,
        scene: &Scene,
        play: &mut CatalogPlay,
        threat: u16,
        ticks: u32,
        random: &mut Random,
    ) -> ButtonSet {
        self.know_specials(scene.mine);
        let seen = self.see(persona, threat, scene, ticks, random);
        if self.press_ticks > 0 {
            self.press_ticks -= 1;
            return self.pressed;
        }
        if let Some(button) = self.follow_up {
            // The second press goes in whatever the first came to, as a person's does.
            self.follow_up_in = self.follow_up_in.saturating_sub(1);
            if self.follow_up_in == 0 {
                self.follow_up = None;
                return self.press(ButtonSet::EMPTY.with(button));
            }
        }
        if scene.me.move_type() == MoveType::BeingHit {
            self.intent = Intent::Nothing;
            self.follow_up = None;
            self.pause = 0;
            self.out_of_a_hit = true;
            return ButtonSet::EMPTY;
        }
        if scene.in_the_air {
            return self.in_the_air(persona, scene, random);
        }
        if !scene.free {
            return ButtonSet::EMPTY;
        }
        if let Intent::JumpIn { jumped: true, .. } = self.intent {
            // Back on the ground without having pressed: the jump came to nothing.
            self.done(persona, random);
        }
        if let Some((distance, crouching)) = seen {
            if self.guards_it && distance <= GUARDS_WITHIN * scene.unit {
                let held = ButtonSet::EMPTY.with(scene.away);
                return if crouching { held.with(PlayerButton::Down) } else { held };
            }
        }
        let reach = play.picks.quick_reach() as f64 + scene.their_front;
        if self.pause > 0 {
            self.pause -= 1;
            // Between two attacks a person closes in, and stands once near.
            return if scene.distance > reach {
                ButtonSet::EMPTY.with(scene.toward)
            } else {
                ButtonSet::EMPTY
            };
        }
        if self.intent == Intent::Nothing {
            self.intent = self.intend(persona, scene, random);
        }
        match self.intent {
            Intent::Nothing => ButtonSet::EMPTY,
            Intent::Ground { button, crouching } => {
                if scene.distance > self.presses_from as f64 * scene.unit {
                    return ButtonSet::EMPTY.with(scene.toward);
                }
                if happens(persona.follow_up_percent, random) {
                    self.follow_up = Some(Self::button(persona, random));
                    self.follow_up_in = FOLLOW_UP_AFTER;
                }
                if happens(persona.again_percent, random) {
                    // The same again, from here, once this one is over.
                    self.presses_from = u16::MAX;
                } else {
                    self.done(persona, random);
                }
                let held = ButtonSet::EMPTY.with(button);
                self.press(if crouching { held.with(PlayerButton::Down) } else { held })
            }
            Intent::JumpIn { button, .. } => {
                if scene.distance > scene.jump_travel * JUMPS_FROM_PART && !self.jumps_from_anywhere {
                    return ButtonSet::EMPTY.with(scene.toward);
                }
                self.intent = Intent::JumpIn { button, jumped: true };
                play.jump(Some(scene.toward))
            }
            Intent::Special { picked } => {
                self.done(persona, random);
                play.start_move(scene, picked)
            }
        }
    }

    /// In the air: the button of a jump at the opponent goes in on the way down, once near.
    fn in_the_air(&mut self, persona: &Persona, scene: &Scene, random: &mut Random) -> ButtonSet {
        let Intent::JumpIn { button, jumped: true } = self.intent else {
            return ButtonSet::EMPTY;
        };
        let coming_down = scene.me.velocity.y > 0.0;
        if !coming_down || scene.distance > AIR_PRESS_WITHIN * scene.unit {
            return ButtonSet::EMPTY;
        }
        self.done(persona, random);
        self.press(ButtonSet::EMPTY.with(button))
    }
}
