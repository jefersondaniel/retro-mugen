//! [`Sight`]: everything a computer player is told about a fight on one tick.
//!
//! It is the whole of what the computer plays with. What isn't here it can't use: no buttons
//! anyone holds, no commands, no variables, no random numbers, nothing of what a state is about
//! to do. Its own body it knows as it is, with which of its character's modes it is in; its
//! enemies' it gets through [`DelayedSights`](crate::DelayedSights), as late as its level
//! says, and of that only what the screen shows. It is shown every enemy on every tick, and
//! told which of them the fight has its player facing.

use mugen_characters::{CountTestsHeld, RoleTestsHeld};
use mugen_expressions::{MoveType, StateType};

use crate::{EnemyIdentity, MarkersOut};

/// The most a power bar is seen to hold: what [`OpponentSight::power`] has room for, which
/// is more levels of power than any counter is drawn with.
pub const MOST_POWER_SEEN: i32 = u16::MAX as i32;

/// How much of a game unit a [`Motion`] counts in: sixteenths.
pub const MOTION_FRACTION: i32 = 16;
/// The most [`Hazard`]s a computer player is shown on one tick: the nearest ones.
pub const HAZARDS_SEEN: usize = 6;
/// What [`BodySight::life`] counts in: thousandths of all the life its player can have.
pub const WHOLE_LIFE: i32 = 1000;

/// A place in the stage, in game units: `x` grows to the right and `y` grows down, with the
/// floor at 0.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Spot {
    pub x: i32,
    pub y: i32,
}

/// How far something moves each tick, in sixteenths of a game unit, on the screen: `x` grows to
/// the right.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Motion {
    pub x: i16,
    pub y: i16,
}

/// A box on the stage, in game units: `x` grows to the right and `y` grows down, with the
/// floor at 0.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Area {
    pub left: i16,
    pub top: i16,
    pub right: i16,
    pub bottom: i16,
}

impl Area {
    /// Whether it is around anything at all.
    pub const fn is_shown(self) -> bool {
        self.left < self.right
    }

    /// Where the area is after moving as `motion` says for `ticks`.
    pub fn after(self, motion: Motion, ticks: i32) -> Self {
        let moved = |value: i16, speed: i16| {
            (value as i32 + speed as i32 * ticks / MOTION_FRACTION).clamp(i16::MIN as i32, i16::MAX as i32) as i16
        };
        Self {
            left: moved(self.left, motion.x),
            top: moved(self.top, motion.y),
            right: moved(self.right, motion.x),
            bottom: moved(self.bottom, motion.y),
        }
    }
}

/// What anyone watching the screen sees of a player.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BodySight {
    pub spot: Spot,
    pub motion: Motion,
    pub facing_left: bool,
    pub state_type: StateType,
    pub move_type: MoveType,
    /// The number of the state it is in, as a name for what it is seen doing.
    pub state: i32,
    /// How long it has been doing it, in ticks.
    pub state_time: u16,
    /// Whether the state is one of its own character's. It isn't while someone throws it.
    pub in_own_states: bool,
    /// Its life bar, from 0 to [`WHOLE_LIFE`].
    pub life: u16,
}

impl BodySight {
    /// Numbers for all of it, for telling two computer players apart.
    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.spot.x as u32);
        fold(self.spot.y as u32);
        fold(self.motion.x as u16 as u32 | (self.motion.y as u16 as u32) << 16);
        fold(self.state as u32);
        fold(self.state_time as u32 | (self.life as u32) << 16);
        fold(
            self.state_type as u32
                | (self.move_type as u32) << 8
                | (self.facing_left as u32) << 16
                | (self.in_own_states as u32) << 17,
        );
    }
}

impl Default for BodySight {
    fn default() -> Self {
        Self {
            spot: Spot::default(),
            motion: Motion::default(),
            facing_left: false,
            state_type: StateType::Standing,
            move_type: MoveType::Idle,
            state: 0,
            state_time: 0,
            in_own_states: true,
            life: WHOLE_LIFE as u16,
        }
    }
}

/// How big a character's body is taken to be, in game units, from its constants.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BodySize {
    /// From its axis to its front, on the ground.
    pub front: i16,
    pub height: i16,
}

/// How a character moves, from its constants, in sixteenths of a game unit a tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct OwnSpeeds {
    pub walk_forward: i16,
    pub walk_back: i16,
    pub jump_forward: i16,
}

/// What a computer player knows of the player it plays, as of this tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct OwnSight {
    pub body: BodySight,
    /// The number of the state it was in before the one it is in.
    pub previous_state: i32,
    pub size: BodySize,
    /// Around what of its body can be hit on this tick.
    pub area: Area,
    pub speeds: OwnSpeeds,
    pub control: bool,
    /// Whether its own player could recover from the fall it is in on this tick, as its
    /// own state says: the hit that knocked it down allows it, and has for long enough.
    /// What a person knows of their own character by pressing; nothing of the opponent.
    pub can_recover: bool,
    pub power: i32,
    /// All the power its bar can hold, as the screen shows it full.
    pub power_maximum: i32,
    /// Its move touched the opponent, hit or guarded, and it is still in that move.
    pub move_contact: bool,
    /// For how many ticks its body's own hit has held, counted from 1 on the tick it landed:
    /// what `MoveHit` reads of it. 0 while none has, or the last was guarded, or it has left
    /// the move that hit. What its shots and helpers hit sets nothing here: a person sees their
    /// own fist land and tells it from their shot, and the fight keeps the two apart the same
    /// way (`MoveHit` against `ProjHit`).
    pub move_hit: i32,
    /// All the life it can have, which turns what a hit takes into thousandths.
    pub life_maximum: i32,
    /// Which of the modes its character's rehearsal measured it is in: the mode's place among
    /// its catalog's. `None` for the plain condition. A person sees as much of their own
    /// character: that it flies, or that it has transformed.
    pub mode: Option<u8>,
    /// Its own press markers out, and its hit pause, where the fight tells them: as a person
    /// knows which buttons they just pressed. Nothing where it doesn't.
    pub markers_out: MarkersOut,
    /// Who plays it, as the fight answers `AILevel` where it says who plays: the
    /// level the computer plays it at, 0 where a person does, as on the hosted peer, whose
    /// players are people to the fight. A person knows who they chose to fight as, and with.
    pub computer_level: u8,
    /// Which of its catalog's [role tests](mugen_characters::MoveCatalog::role_tests) hold of its
    /// variables: what its character wrote by who plays, as a person knows the mode their own
    /// character is in.
    pub role_tests_held: RoleTestsHeld,
    /// Which of its catalog's [count tests](mugen_characters::MoveCatalog::count_tests) hold of
    /// the helpers and projectiles of its own out: what the screen shows it, as it shows a person
    /// their shot still out.
    pub counts_held: CountTestsHeld,
}

/// How far `MoveHit` has counted, at most, by the tick the life a hit of its body took is
/// shown gone from whoever it hit: to 2, the count going on on the tick it landed, when the hit
/// pauses nobody; to 1, held through the pause, when it does, the life shown gone as the pause
/// goes on. Measured on the fight's own code (`its_own_hit_is_shown_as_it_lands…`).
pub const HIT_SHOWN_WITHIN: i32 = 2;

impl OwnSight {
    /// Whether what an enemy is shown to have lost to it on this tick is its body's own hit
    /// landing now ([`move_hit`](Self::move_hit)), not guarded: so far as it has just counted.
    /// A shot or a helper of its, or a hit through a guard, sets nothing of it, and one that
    /// lands later in a move that hit before finds it counted on.
    pub const fn its_hit_landed_now(&self) -> bool {
        self.move_hit > 0 && self.move_hit <= HIT_SHOWN_WITHIN
    }

    /// Whether nothing its player holds can change what it does: it has no control, and it is
    /// being hit, a guarded hit among them, lying down, or in states that aren't its own
    /// character's, as while someone throws it. A decision made then is made helpless, and one
    /// made at any other time free.
    pub fn is_helpless(&self) -> bool {
        let body = &self.body;
        let held =
            body.move_type == MoveType::BeingHit || body.state_type == StateType::LyingDown || !body.in_own_states;
        !self.control && held
    }
}

/// What the screen shows of a pause on one tick (`Pause` or `SuperPause`), which freezes the
/// fight, from where one player stands: that the fight is frozen, and whether its own body is
/// held by it. A pause holds whoever it doesn't let move: the player whose pause it is, and
/// others its files say, may go on moving through it, or for part of it. Nothing of how long
/// it lasts, or of how long anyone is let move in it, is in it: only how the tick shown was.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Freeze {
    /// Nothing freezes the fight.
    #[default]
    None,
    /// The fight is frozen, and its own player moves in it, as in a pause its own side made.
    LetMove,
    /// The fight is frozen, and its own player with it: what it presses goes nowhere.
    Held,
}

impl Freeze {
    /// Whether a pause freezes the fight.
    pub const fn is_frozen(self) -> bool {
        !matches!(self, Self::None)
    }

    /// Whether its own player is held by it.
    pub const fn holds_its_player(self) -> bool {
        matches!(self, Self::Held)
    }
}

/// How many of the things its own player fired or placed a computer player is shown.
pub const OWN_THINGS_SEEN: usize = 4;

/// Something its own player fired or placed that is still there: a projectile, or a helper.
/// Its own player's state is its own to know on the tick, as a person knows what they fired
/// and sees it burst, and nothing of the opponent's is in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct OwnThing {
    /// Its name for as long as it is there, given as a [`Hazard`]'s is. No name, for a place
    /// that holds nothing.
    pub identity: HazardIdentity,
    /// It can hit someone now: what flies until it ends, a helper while it attacks.
    pub hits: bool,
    /// It has touched someone, hit or guarded: what flies, ever; a helper, in what it is doing.
    pub touched: bool,
    /// It is ending, and hits no more: what flew has burst, or been put out.
    pub ended: bool,
}

/// The latest attack of its own player's body: which it is, counted as its character's files
/// start each, and whether it has reached anyone yet, hit or guarded. Its own to know on the
/// tick, as a person knows their punch landed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct OwnAttack {
    pub serial: u32,
    pub landed: bool,
}

/// What a [`Hazard`] shows no action for: a number no action has.
pub const NO_ACTION_SHOWN: i32 = -1;

/// The name of one [`Hazard`] for as long as it is on the screen, for telling it from every
/// other: two shots that look alike, one behind the other, are two names, and the same shot
/// is the same name on every tick it is shown, wherever it comes in the list. Whoever shows
/// the hazards names them, and a computer player can ask whether two names are the same and
/// no more: a name says nothing of what the thing is, does or is worth. What comes into the
/// room something else left has another name. What couldn't be named has
/// [`HazardIdentity::NONE`], which is never taken to be the same as anything, itself included.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct HazardIdentity {
    number: u32,
}

impl HazardIdentity {
    /// No name: what it is given to wasn't told from everything else.
    pub const NONE: Self = Self { number: 0 };

    /// The name `number` stands for. Whoever names hazards gives each a number of its own,
    /// and never 0.
    pub const fn new(number: u32) -> Self {
        Self { number }
    }

    /// Whether it names something.
    pub const fn is_known(self) -> bool {
        self.number != Self::NONE.number
    }

    /// Whether the two are names, and of the same thing. No name is the same as nothing.
    pub const fn is_the_same_as(self, other: Self) -> bool {
        self.is_known() && self.number == other.number
    }

    /// A number for it, for telling two computer players apart.
    pub fn fold(self, mut fold: impl FnMut(u32)) {
        fold(self.number);
    }
}

/// What a [`Hazard`] is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HazardSource {
    /// A projectile in flight.
    Projectile,
    /// A helper, which is how many characters make their projectiles, beams, traps and
    /// partners.
    Helper,
    /// A player of the other side's that isn't a body among the enemies shown: one whose
    /// place there a helper of its has taken, or the other enemy as whoever faces its partner
    /// reads it.
    Player,
}

/// Something of the other side's that can hit, besides the body of the enemy read, as the
/// screen shows it: where it is and how it moves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hazard {
    /// Around the boxes it hits with. Around its body, for a helper or a player that is
    /// attacking and shows none of those; a point, for what shows neither.
    pub area: Area,
    pub motion: Motion,
    pub source: HazardSource,
    /// Whether the area is around boxes that hit. A body hits nobody by being where they
    /// are: it is in an attack, and what it hits with isn't out. A projectile not hitting is
    /// one the screen shows ending on what it hit, or put out by another: no threat any
    /// longer ([`Hazard::is_a_harmless_ending`]).
    pub hits: bool,
    /// The action it displays: the number of the animation the screen plays for it, which
    /// is all that tells one kind of shot from another. [`NO_ACTION_SHOWN`] where none is
    /// kept.
    pub action: i32,
    /// Which enemy made it, where that was seen: whose shot it is, whose helper, or the
    /// player itself. Nobody's, where it wasn't. Which of its maker's moves made it is said
    /// nowhere: a maker can be known and the move not.
    pub maker: EnemyIdentity,
    /// Its name while it is on the screen.
    pub identity: HazardIdentity,
}

impl Hazard {
    /// Whether it is something that flew, seen ending where it threatens nothing more: it
    /// burst on what it hit, or another put it out. Whoever shows the hazards shows such an
    /// ending only in a place no threat took, so a list that holds one held every threat
    /// there was.
    pub const fn is_a_harmless_ending(&self) -> bool {
        matches!(self.source, HazardSource::Projectile) && !self.hits
    }

    /// A number for it, for telling two computer players apart.
    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.area.left as u16 as u32 | (self.area.top as u16 as u32) << 16);
        fold(self.area.right as u16 as u32 | (self.area.bottom as u16 as u32) << 16);
        fold(self.motion.x as u16 as u32 | (self.motion.y as u16 as u32) << 16);
        fold(self.source as u32 | (self.hits as u32) << 8);
        fold(self.action as u32);
        self.maker.fold(&mut fold);
        self.identity.fold(&mut fold);
    }
}

/// The most enemies a computer player is shown at once: the root players of the other side,
/// of which a fight has two at most.
pub const ENEMIES_SEEN: usize = 2;

/// What the screen shows of one enemy's body on one tick: what is kept of each enemy, tick
/// after tick, and read late.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EnemyBody {
    pub body: BodySight,
    /// Around what of its body can be hit, as the screen shows it. Nothing wide, when it
    /// shows nothing that can be.
    pub area: Area,
    /// Around what its body hits with on this tick, as the screen draws a limb: where it
    /// reaches, and no more. Nothing wide, on a tick its picture has nothing of the kind. It
    /// doesn't say that a hit is under way, what would guard it, or who has control: a limb
    /// drawn out may hit nobody, and what it would do is known from watching it land.
    pub attack_area: Area,
    /// Its side's power bar, in the points its character counts power in, as the screen
    /// shows it: the least power that draws what the bar and its counter of levels show (see
    /// whoever fills this in for how fine that is). It is what the screen shows, late like
    /// the rest, and none of its character's variables.
    pub power: u16,
    /// The action it displays: the number of the animation the screen plays for it, as a
    /// [`Hazard`] shows its own. It tells two moves of one state apart, and a move from the
    /// same state played another way. [`NO_ACTION_SHOWN`] where none is kept.
    pub action: i32,
    /// The body isn't the enemy's own: it is a helper of its that fights as a player does,
    /// which the fight has the computer's player facing in its place on this tick. It is seen
    /// as a body in its enemy's place for as long as that lasts, and never is an enemy: what
    /// is kept of it is kept as its enemy's, under its enemy's name. Its enemy's own body is
    /// then among the hazards while it attacks.
    pub stands_in: bool,
    /// The state number its enemy's own body is in, which the screen shows beside the one that
    /// stands in: what `enemy, StateNo` and `p2stateno` ask of, whoever is faced. It is the
    /// body's own state where the body is its enemy's ([`EnemyBody::enemys_state`]).
    pub enemys_own_state: i32,
}

impl Default for EnemyBody {
    /// A body standing at the middle of the stage, showing nothing and no action.
    fn default() -> Self {
        Self {
            body: BodySight::default(),
            area: Area::default(),
            attack_area: Area::default(),
            power: 0,
            action: NO_ACTION_SHOWN,
            stands_in: false,
            enemys_own_state: 0,
        }
    }
}

impl EnemyBody {
    /// The state number its enemy is in, as a selector of the enemy reads it: its own body's,
    /// never a helper's that stands in for it.
    pub fn enemys_state(&self) -> i32 {
        if self.stands_in {
            self.enemys_own_state
        } else {
            self.body.state
        }
    }

    /// The body as something that can hit, for whoever faces another enemy: around what it
    /// hits with when its picture has that, around its body otherwise, and where it stands
    /// when it shows neither. `None` while it isn't attacking. Its name is nobody's: it is
    /// told from the rest by being the one body it is.
    pub fn as_a_hazard(&self, maker: EnemyIdentity) -> Option<Hazard> {
        if self.body.move_type != MoveType::Attack {
            return None;
        }
        let around = |value: i32| value.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
        let spot = self.body.spot;
        let where_it_stands = Area {
            left: around(spot.x),
            top: around(spot.y),
            right: around(spot.x),
            bottom: around(spot.y),
        };
        let hits = self.attack_area.is_shown();
        Some(Hazard {
            area: if hits {
                self.attack_area
            } else if self.area.is_shown() {
                self.area
            } else {
                where_it_stands
            },
            motion: self.body.motion,
            source: if self.stands_in {
                HazardSource::Helper
            } else {
                HazardSource::Player
            },
            hits,
            action: self.action,
            maker,
            identity: HazardIdentity::NONE,
        })
    }

    /// A number for it, for telling two computer players apart.
    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        self.body.fold(&mut fold);
        let shown = self.area;
        fold(shown.left as u16 as u32 | (shown.top as u16 as u32) << 16);
        fold(shown.right as u16 as u32 | (shown.bottom as u16 as u32) << 16);
        let reach = self.attack_area;
        fold(reach.left as u16 as u32 | (reach.top as u16 as u32) << 16);
        fold(reach.right as u16 as u32 | (reach.bottom as u16 as u32) << 16);
        fold(self.power as u32 | (self.stands_in as u32) << 16);
        fold(self.action as u32);
        // Its enemy's own state is another body's only while one stands in.
        if self.stands_in {
            fold(self.enemys_own_state as u32);
        }
    }
}

/// One enemy as a computer player is shown it on one tick: a root player of the other side.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct EnemySight {
    /// Its name: the same for as long as it is in the fight, whoever the computer's player
    /// faces, and another for the next member of its team.
    pub identity: EnemyIdentity,
    pub shown: EnemyBody,
    /// How big the body shown is taken to be, and all the life it can have.
    pub size: BodySize,
    pub life_maximum: i32,
    /// All the power its side's bar can hold: what the bar shows full, in power points.
    pub power_maximum: i32,
    /// The life the body shown lost on the last tick to this player or to something of its,
    /// in life points: nothing, when what took it was someone else's, or when another body
    /// was shown for this enemy on the tick before.
    pub damage_dealt: i32,
    /// Who plays it, as the fight answers `AILevel` of it where it says who plays: 0 for a
    /// person. A person knows whom they chose to fight.
    pub computer_level: u8,
}

/// What a computer player reads of one enemy and of what else can hit, late: one tick of what
/// it kept of that enemy's body, with the hazards it was shown on that same tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OpponentSight {
    /// The enemy's body on that tick.
    pub body: BodySight,
    /// Around what of its body can be hit, as the screen shows it. Nothing wide, when it
    /// shows nothing that can be.
    pub area: Area,
    /// Around what its body hits with ([`EnemyBody::attack_area`]).
    pub attack_area: Area,
    /// Its power bar ([`EnemyBody::power`]).
    pub power: u16,
    /// The action it displays ([`EnemyBody::action`]).
    pub action: i32,
    /// What else of its side can hit, the nearest first.
    pub hazards: [Option<Hazard>; HAZARDS_SEEN],
    /// The other enemy on that tick, while it attacks: its body, as something that can hit
    /// ([`EnemyBody::as_a_hazard`]). An enemy is kept as a body and is never among
    /// `hazards` while it is, so that what it does counts once.
    pub other_enemy: Option<Hazard>,
    /// The body was a helper standing in for the enemy on that tick
    /// ([`EnemyBody::stands_in`]), as late as the rest of it is read.
    pub stands_in: bool,
}

impl Default for OpponentSight {
    /// The default body, with nothing else that can hit.
    fn default() -> Self {
        Self::of(&EnemyBody::default(), [None; HAZARDS_SEEN])
    }
}

impl OpponentSight {
    /// `body` with `hazards`, as seen on one tick, and nobody else attacking.
    pub fn of(body: &EnemyBody, hazards: [Option<Hazard>; HAZARDS_SEEN]) -> Self {
        Self {
            body: body.body,
            area: body.area,
            attack_area: body.attack_area,
            power: body.power,
            action: body.action,
            hazards,
            other_enemy: None,
            stands_in: body.stands_in,
        }
    }

    /// Everything else that can hit: the hazards and the other enemy.
    pub fn all_hazards(&self) -> impl Iterator<Item = &Hazard> {
        self.hazards.iter().flatten().chain(self.other_enemy.iter())
    }
}

/// Everything a computer player is told on one tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Sight {
    pub me: OwnSight,
    /// Every enemy there is to fight, as of this tick: the computer only ever reads them
    /// late. Each is shown on every tick it is in the fight, whichever the player faces.
    pub enemies: [Option<EnemySight>; ENEMIES_SEEN],
    /// Which of them the fight has its player facing: the one its next decision is made
    /// against. Nobody, when there is no one to fight.
    pub faced: EnemyIdentity,
    /// What of the other side can hit besides the bodies shown in `enemies`, the nearest to
    /// its own player first: what flies, the helpers that attack, and an enemy whose place
    /// among `enemies` a helper of its has taken, while it attacks. After those, in what room
    /// is left, what flew and is seen ending harmlessly ([`Hazard::is_a_harmless_ending`]).
    /// A list full of threats may have left some out.
    pub hazards: [Option<Hazard>; HAZARDS_SEEN],
    /// What its own player fired or placed that is still there, the newest first: of its
    /// own, with no delay. A player with more has the oldest left out.
    pub own_things: [OwnThing; OWN_THINGS_SEEN],
    /// The latest attack of its own player's body.
    pub own_attack: OwnAttack,
    /// How far left and right a player can go on the screen as it is now.
    pub left_edge: i32,
    pub right_edge: i32,
    /// Where the screen's own edges are on the stage now, which what flies is removed some
    /// way past: nowhere, when the left isn't left of the right.
    pub screen_left: i32,
    pub screen_right: i32,
    /// Where the stage's walls are, as far as the screen's edges go on it: what flies is
    /// removed some way past them, going out. Nowhere, when the left isn't left of the right.
    pub stage_left: i32,
    pub stage_right: i32,
    /// The life this player lost on the last tick, in life points.
    pub damage_taken: i32,
    /// Whether a hit reached this player on the last tick, taken or guarded: what whoever
    /// plays a character sees and hears of their own body, when life comes off it or not.
    pub struck: bool,
    /// Its partner's life bar, from 0 to [`WHOLE_LIFE`], when it fights beside one: a round
    /// the clock ends is decided by what each side's bars come to together, not by its own.
    pub partner_life: Option<u16>,
    /// What the screen showed of a pause on the tick it shows: whether the fight was frozen,
    /// and its own player held. A computer player reads it as late as it reads its enemies.
    pub freeze: Freeze,
    /// The ticks left on the round's timer, which the screen shows counting down: none, or
    /// fewer, when the round has no time limit. And the ticks the round has been fought for,
    /// which whoever watched it has seen go by.
    pub round_ticks_left: i32,
    pub round_ticks_fought: i32,
}

impl Sight {
    /// The enemy named `identity`, when it is shown.
    pub fn enemy(&self, identity: EnemyIdentity) -> Option<&EnemySight> {
        self.enemies
            .iter()
            .flatten()
            .find(|enemy| identity.is_someone() && enemy.identity == identity)
    }

    /// The enemy its player faces, when there is one.
    pub fn faced_enemy(&self) -> Option<&EnemySight> {
        self.enemy(self.faced)
    }

    /// What it would read of the enemy it faces with no delay at all: that enemy's body and
    /// the hazards of this tick, and the other enemy while it attacks.
    pub fn faced_now(&self) -> Option<OpponentSight> {
        let faced = self.faced_enemy()?;
        let other_enemy = self
            .enemies
            .iter()
            .flatten()
            .filter(|enemy| enemy.identity != faced.identity)
            .find_map(|enemy| enemy.shown.as_a_hazard(enemy.identity));
        Some(OpponentSight {
            other_enemy,
            ..OpponentSight::of(&faced.shown, self.hazards)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own(control: bool, body: BodySight) -> OwnSight {
        OwnSight {
            body,
            control,
            ..OwnSight::default()
        }
    }

    #[test]
    fn a_player_is_helpless_without_control_while_hit_lying_down_or_thrown() {
        let hit = BodySight {
            move_type: MoveType::BeingHit,
            ..BodySight::default()
        };
        let lying_down = BodySight {
            state_type: StateType::LyingDown,
            ..BodySight::default()
        };
        let thrown = BodySight {
            in_own_states: false,
            ..BodySight::default()
        };
        for body in [hit, lying_down, thrown] {
            assert!(own(false, body).is_helpless(), "{body:?}");
            assert!(!own(true, body).is_helpless(), "with control, {body:?}");
        }
    }

    #[test]
    fn a_hazard_with_no_name_is_the_same_as_nothing() {
        let first = HazardIdentity::new(7);
        assert!(first.is_the_same_as(HazardIdentity::new(7)));
        assert!(!first.is_the_same_as(HazardIdentity::new(8)), "another shot");
        assert!(!first.is_the_same_as(HazardIdentity::NONE));
        assert!(
            !HazardIdentity::NONE.is_the_same_as(HazardIdentity::NONE),
            "two that weren't told apart from the rest aren't thereby one"
        );
        assert_eq!(HazardIdentity::default(), HazardIdentity::NONE);
    }

    #[test]
    fn a_player_in_a_move_of_its_own_is_not_helpless() {
        let attacking = BodySight {
            move_type: MoveType::Attack,
            ..BodySight::default()
        };
        assert!(!own(false, attacking).is_helpless());
        assert!(!own(false, BodySight::default()).is_helpless());
        assert!(!own(true, BodySight::default()).is_helpless());
    }
}
