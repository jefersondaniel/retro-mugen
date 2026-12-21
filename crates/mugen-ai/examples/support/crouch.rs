//! The `react` tactic as a croucher (`on=crouch`).
//!
//! It walks to a gap just inside the reach of its longest crouching low, crouches there with down and back held (a
//! crouching guard against whatever comes), and after `lead` ticks crouched does what its mode says: a low (`kick`),
//! nothing but standing up for a moment (`nothing`), a low, a throw after walking in or a jump-in, by its own draw, a
//! third each (`mix`); it crouch-guards throughout and sweeps only the computer's attacks that touched nothing
//! (`guard`), or lows a few ticks after each attack of the computer it guarded (`guardlow`); or it kicks after its
//! crouches until `switch_at` fought ticks of the match, and then crouches the same way and does nothing or throws, half
//! each (`switch`). It sees the computer late, by its delay, only for the whiffs it sweeps. It presses ordinary buttons
//! through the template's held entry. What it counts ([`CrouchTally`]) is from the fight as it is and steers nothing.
//!
//! More ways to repeat, and their opposites. After its crouch it jumps in with its air strike
//! and sweeps with its low as it lands (`jumpsweep`); it presses its special that reaches farthest from that special's
//! reach (`special`); it draws among four, its low two times in five and its throw, jump-in and special one time in five
//! each (`biased`); it presses its three longest lows by turns (`lows3`); it does one thing (`before`) until
//! `switch_at` fought ticks of the match and another (`after`) from then (`change`); with `vary=1` its kick's lead and
//! space go by turns through three; and it walks in pressing one button every `mash_every` ticks (`mash`), crouching
//! never. with `rest`, `guardlow` answers a guard only `rest` ticks or more after its last
//! answer, guarding crouched in between (the patient croucher).

use mugen_characters::{AttackKind, MoveCatalog, MoveProfile, MoveRole, Stance};
use mugen_expressions::{cell, MoveType, StateType};
use mugen_fight::{is_common_guard_state, Player};
use mugen_input::{ButtonSet, PlayerButton};

use super::{starts_from_control, HeldEntry, HeldHistory, PickedMove, GUARD_SHAKEN};

/// How many ticks of the computer are kept: more than the latest sight and one more.
const KEPT: usize = 64;
/// The gap it holds is this far inside its low's reach, in written units.
const SPACE: u16 = 20;
/// It stands this many ticks between two crouches.
const STAND_TICKS: u8 = 20;
/// A press that never comes out is given up after this many ticks; a walk in for a throw after this many.
const PRESS_GIVE_UP: u32 = 40;
/// What came of a move is followed this many ticks at most.
const FOLLOW_TICKS: u32 = 60;
/// A throw is pressed this much nearer than its triggers ask, in game units, to be sure of them.
const THROW_SPARE: f64 = 1.0;
/// After a guarded attack, the low comes this many ticks after it is free again, drawn between the two.
const GUARD_LOW_FROM: u32 = 5;
const GUARD_LOW_TO: u32 = 10;
/// The default fought ticks of a match after which `switch` stops kicking.
const SWITCH_AT: u32 = 2400;
/// Ticks it holds a jump's direction to leave the ground.
const JUMP_HOLD: u8 = 4;
/// Ticks it waits on the ground for its jump to leave it.
const JUMP_WAIT: u32 = 15;
/// Its default lead, in ticks crouched.
const LEAD: u8 = 20;
/// Two guards are of one string when the second shake begins this many ticks or fewer after the
/// first one's guard ended.
const STRING_GAP: u32 = 30;
/// After a guard, `guardleave` jumps or walks away for this many ticks, and `guarddrop` stands
/// open for this many.
const LEAVE_TICKS: u32 = 20;
const OPEN_TICKS: u32 = 20;
/// The leads (ticks crouched) and spaces (written units inside its low's reach) `vary=1` goes
/// through by turns: soon and far, its default, and late and near.
const VARIED_TURNS: [(u8, u16); 3] = [(2, 10), (LEAD, SPACE), (35, 35)];
/// How many lows `lows3` presses by turns.
const LOWS_BY_TURNS: usize = 3;
/// `biased` draws one of this many, its low taking two of them.
const BIASED_DRAWS: u32 = 5;
/// The masher's default interval between two presses, and how long each is held, in ticks.
const MASH_EVERY: u8 = 12;
const MASH_HOLD_TICKS: u32 = 2;

/// What it does after its crouch.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CrouchMode {
    #[default]
    Kick,
    Nothing,
    Mix,
    Guard,
    GuardLow,
    Switch,
    /// Guards everything (down and back; back alone against what it sees in the air), answers
    /// nothing.
    Turtle,
    /// Guards as `guard`, and after each guard walks in and throws.
    GuardThrow,
    /// Guards as `guard`, and after each guard jumps back or walks away, half each.
    GuardLeave,
    /// Guards as `guard`, and answers with its low only after the second guard of a string.
    Blockstring,
    /// Guards as `guard`, and after each guard stands open, holding nothing, for a while.
    GuardDrop,
    /// See the module's text.
    JumpSweep,
    Special,
    Biased,
    Lows3,
    Change,
    Mash,
}

impl CrouchMode {
    /// The modes that guard throughout.
    fn guards_throughout(self) -> bool {
        !matches!(
            self,
            Self::Kick
                | Self::Nothing
                | Self::Mix
                | Self::Switch
                | Self::JumpSweep
                | Self::Special
                | Self::Biased
                | Self::Lows3
                | Self::Change
                | Self::Mash
        )
    }

    /// The modes this step added, whose counts go on the line.
    fn is_guard_study(self) -> bool {
        matches!(
            self,
            Self::Turtle | Self::GuardThrow | Self::GuardLeave | Self::Blockstring | Self::GuardDrop
        )
    }
}

const MODES: [(&str, CrouchMode); 17] = [
    ("kick", CrouchMode::Kick),
    ("nothing", CrouchMode::Nothing),
    ("mix", CrouchMode::Mix),
    ("guard", CrouchMode::Guard),
    ("guardlow", CrouchMode::GuardLow),
    ("switch", CrouchMode::Switch),
    ("turtle", CrouchMode::Turtle),
    ("guardthrow", CrouchMode::GuardThrow),
    ("guardleave", CrouchMode::GuardLeave),
    ("blockstring", CrouchMode::Blockstring),
    ("guarddrop", CrouchMode::GuardDrop),
    ("jumpsweep", CrouchMode::JumpSweep),
    ("special", CrouchMode::Special),
    ("biased", CrouchMode::Biased),
    ("lows3", CrouchMode::Lows3),
    ("change", CrouchMode::Change),
    ("mash", CrouchMode::Mash),
];

/// The croucher's setting.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CrouchSetting {
    pub mode: CrouchMode,
    /// Ticks crouched before the move's buttons; 0 with `stand`: the low as soon as it is crouched.
    pub lead: u8,
    pub stand: bool,
    pub space: u16,
    /// Its quickest low instead of its longest.
    pub quick: bool,
    pub switch_at: u32,
    /// Its lead and space by turns (`kick`); what it does before and after `switch_at`
    /// (`change`); the ticks between two presses (`mash`).
    pub vary: bool,
    pub before: Branch,
    pub after: Branch,
    pub mash_every: u8,
    /// The fewest ticks from one low that answers a guard to the next (`guardlow`); a guard
    /// ended sooner is not answered.
    pub rest: u16,
}

impl Default for CrouchSetting {
    fn default() -> Self {
        Self {
            mode: CrouchMode::Kick,
            lead: LEAD,
            stand: false,
            space: SPACE,
            quick: false,
            switch_at: SWITCH_AT,
            vary: false,
            before: Branch::Low,
            after: Branch::Throw,
            mash_every: MASH_EVERY,
            rest: 0,
        }
    }
}

impl CrouchSetting {
    /// Reads one key; `false` when it isn't one of these.
    pub fn read(&mut self, key: &str, value: &str) -> Result<bool, String> {
        let number = |value: &str| {
            value
                .parse::<i32>()
                .map_err(|_| format!("{key}={value} isn't a number"))
        };
        match key {
            "mode" => {
                self.mode = MODES
                    .iter()
                    .find(|(name, _)| *name == value)
                    .ok_or(format!("mode={value}"))?
                    .1
            }
            "lead" => self.lead = number(value)?.clamp(0, u8::MAX as i32) as u8,
            "stand" => self.stand = number(value)? != 0,
            "space" => self.space = number(value)?.clamp(0, u16::MAX as i32) as u16,
            "low" => self.quick = value == "quick",
            "switch_at" => self.switch_at = number(value)?.max(0) as u32,
            "vary" => self.vary = number(value)? != 0,
            "before" => self.before = Branch::named(value).ok_or(format!("before={value}"))?,
            "after" => self.after = Branch::named(value).ok_or(format!("after={value}"))?,
            "mash_every" => self.mash_every = number(value)?.clamp(1, u8::MAX as i32) as u8,
            "rest" => self.rest = number(value)?.clamp(0, u16::MAX as i32) as u16,
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub fn text(&self) -> String {
        let mode = MODES
            .iter()
            .find(|(_, mode)| *mode == self.mode)
            .map_or("?", |(name, _)| name);
        // Their keys only where they are used, so earlier texts read as they did.
        let mut added = String::new();
        if self.vary {
            added += ",vary=1";
        }
        if self.mode == CrouchMode::Change {
            added += &format!(",before={},after={}", self.before.name(), self.after.name());
        }
        if self.mode == CrouchMode::Mash {
            added += &format!(",mash_every={}", self.mash_every);
        }
        if self.rest > 0 {
            added += &format!(",rest={}", self.rest);
        }
        format!(
            ",mode={mode},lead={},stand={},space={},low={},switch_at={}{added}",
            self.lead,
            self.stand as u8,
            self.space,
            if self.quick { "quick" } else { "long" },
            self.switch_at
        )
    }
}

/// A branch of what follows a crouch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Branch {
    Low,
    Nothing,
    Throw,
    JumpIn,
    /// A sweep of a whiff, or a low after a guard.
    Answer,
    /// Its special that reaches farthest.
    Special,
}

const BRANCHES: usize = 6;
const BRANCH_NAMES: [&str; BRANCHES] = ["low", "nothing", "throw", "jumpin", "answer", "special"];

impl Branch {
    const ALL: [Branch; BRANCHES] = [
        Branch::Low,
        Branch::Nothing,
        Branch::Throw,
        Branch::JumpIn,
        Branch::Answer,
        Branch::Special,
    ];

    fn index(self) -> usize {
        self as usize
    }

    fn name(self) -> &'static str {
        BRANCH_NAMES[self.index()]
    }

    fn named(name: &str) -> Option<Branch> {
        Branch::ALL.into_iter().find(|branch| branch.name() == name)
    }
}

/// The counts of one branch.
#[derive(Clone, Copy, Default, Debug)]
pub struct BranchCounts {
    pub reached: u32,
    pub attempted: u32,
    pub out: u32,
    pub hit: u32,
    pub guarded: u32,
    pub missed: u32,
    pub unavailable: u32,
    /// Ticks crouched before the move came out, summed, and how many were summed.
    pub crouched_sum: u32,
    pub crouched_n: u32,
}

/// What the croucher counted in a match.
#[derive(Clone, Copy, Default, Debug)]
pub struct CrouchTally {
    pub branches: [BranchCounts; BRANCHES],
    pub fought: u32,
    pub crouched_ticks: u32,
    pub guards_taken: u32,
    pub throws_captured: u32,
    pub switched: u32,
    /// What its picks are: the low's state, start-up, whether it must be guarded low; the throw's state; the air strike's
    /// state and whether it must be guarded standing; whether it has a standing strike that must be guarded standing.
    pub low_state: i32,
    pub low_startup: i32,
    pub low_is_low: bool,
    pub throw_state: i32,
    pub air_state: i32,
    pub air_is_high: bool,
    pub standing_high: bool,
    /// Whether the mode is one of this step's (its counts below go on the line); guard strings
    /// of two or more guards, guards in them after the first; leaves reached / begun / off the ground or walked / hit
    /// during the leave; open windows begun, hit by the computer within them; ticks held standing-guarded against what
    /// it saw in the air; the guarded contacts taken, and the hits taken by the computer outside open windows.
    pub guard_study_mode: bool,
    pub strings: u32,
    pub string_later_guards: u32,
    pub leaves: [u32; 4],
    pub opens: u32,
    pub open_hits: u32,
    pub high_guard_ticks: u32,
    pub hits_taken: u32,
}

impl CrouchTally {
    pub fn text(&self) -> String {
        let mut fields = Vec::new();
        for (index, name) in BRANCH_NAMES.iter().enumerate() {
            let counts = &self.branches[index];
            fields.push(format!(
                "{name} {}/{}/{}/{}/{}/{}/{}/{}/{}",
                counts.reached,
                counts.attempted,
                counts.out,
                counts.hit,
                counts.guarded,
                counts.missed,
                counts.unavailable,
                counts.crouched_sum,
                counts.crouched_n
            ));
        }
        format!(
            "{} fought {} crouched_ticks {} guards_taken {} throws_captured {} switched {} low_state {} low_startup {} low_is_low {} throw_state {} air_state {} air_is_high {} standing_high {} fields reached/attempted/out/hit/guarded/missed/unavailable/crouched_sum/crouched_n",
            fields.join(" "),
            self.fought,
            self.crouched_ticks,
            self.guards_taken,
            self.throws_captured,
            self.switched,
            self.low_state,
            self.low_startup,
            self.low_is_low as u8,
            self.throw_state,
            self.air_state,
            self.air_is_high as u8,
            self.standing_high as u8
        ) + &if self.guard_study_mode {
            format!(
                " v strings {} string_later_guards {} leaves {} opens {} open_hits {} high_guard_ticks {} hits_taken {}",
                self.strings,
                self.string_later_guards,
                self.leaves.map(|count| count.to_string()).join("/"),
                self.opens,
                self.open_hits,
                self.high_guard_ticks,
                self.hits_taken
            )
        } else {
            String::new()
        }
    }
}

/// Its moves, picked once.
#[derive(Clone, Copy, Default)]
struct Picks {
    digest: u64,
    picked: bool,
    low: Option<PickedMove>,
    throw: Option<PickedMove>,
    air: Option<PickedMove>,
    /// Its special that reaches farthest, and its longest lows, longest first.
    special: Option<PickedMove>,
    lows: [Option<PickedMove>; LOWS_BY_TURNS],
}

fn pick(
    catalog: &MoveCatalog,
    wanted: impl Fn(&MoveProfile, &mugen_characters::AttackProfile) -> bool,
    better: impl Fn(&mugen_characters::AttackProfile, &mugen_characters::AttackProfile) -> bool,
) -> Option<PickedMove> {
    let mut best: Option<(PickedMove, mugen_characters::AttackProfile)> = None;
    for (index, profile) in catalog.moves().iter().enumerate() {
        let Some(attack) = catalog.attack_of(profile) else {
            continue;
        };
        if profile.power_cost != 0
            || !profile.role.attacks()
            || !starts_from_control(catalog, profile)
            || !wanted(profile, attack)
        {
            continue;
        }
        if best.is_none_or(|(_, kept)| better(attack, &kept)) {
            best = Some((
                PickedMove {
                    index: index as u16,
                    reach: attack.reach.front,
                    power_cost: 0,
                },
                *attack,
            ));
        }
    }
    best.map(|(picked, _)| picked)
}

impl Picks {
    fn of(catalog: &MoveCatalog, quick: bool, tally: &mut CrouchTally) -> Self {
        let strike = |attack: &mugen_characters::AttackProfile| attack.kind == AttackKind::Strike;
        let low = pick(
            catalog,
            |profile, attack| profile.stance == Stance::Crouching && strike(attack) && attack.must_be_guarded_low(),
            |attack, kept| {
                if quick {
                    (-attack.startup, attack.reach.front) > (-kept.startup, kept.reach.front)
                } else {
                    (attack.reach.front, -attack.startup) > (kept.reach.front, -kept.startup)
                }
            },
        );
        let throw = pick(
            catalog,
            |profile, attack| profile.stance == Stance::Standing && attack.kind == AttackKind::Throw,
            |attack, kept| (-attack.startup, attack.reach.front) > (-kept.startup, kept.reach.front),
        );
        let air = pick(
            catalog,
            |profile, attack| profile.stance == Stance::Air && strike(attack),
            |attack, kept| (-attack.startup, attack.reach.front) > (-kept.startup, kept.reach.front),
        );
        let standing_high = pick(
            catalog,
            |profile, attack| profile.stance == Stance::Standing && strike(attack) && attack.must_be_guarded_high(),
            |attack, kept| attack.startup < kept.startup,
        );
        let state =
            |picked: Option<PickedMove>| picked.map_or(-1, |picked| catalog.moves()[picked.index as usize].state);
        let attack = |picked: Option<PickedMove>| {
            picked.and_then(|picked| catalog.attack_of(&catalog.moves()[picked.index as usize]).copied())
        };
        tally.low_state = state(low);
        tally.low_startup = attack(low).map_or(-1, |attack| attack.startup);
        tally.low_is_low = attack(low).is_some_and(|attack| attack.must_be_guarded_low());
        tally.throw_state = state(throw);
        tally.air_state = state(air);
        tally.air_is_high = attack(air).is_some_and(|attack| attack.must_be_guarded_high());
        tally.standing_high = standing_high.is_some();
        let special = pick(
            catalog,
            |profile, attack| profile.role == MoveRole::Special && strike(attack),
            |attack, kept| (attack.reach.front, -attack.startup) > (kept.reach.front, -kept.startup),
        );
        let mut lows: [Option<PickedMove>; LOWS_BY_TURNS] = [None; LOWS_BY_TURNS];
        for place in 0..LOWS_BY_TURNS {
            let taken = lows;
            lows[place] = pick(
                catalog,
                |profile, attack| {
                    profile.stance == Stance::Crouching
                        && strike(attack)
                        && attack.must_be_guarded_low()
                        && !taken
                            .iter()
                            .flatten()
                            .any(|picked| catalog.moves()[picked.index as usize].state == profile.state)
                },
                |attack, kept| (attack.reach.front, -attack.startup) > (kept.reach.front, -kept.startup),
            );
        }
        Self {
            digest: catalog.digest(),
            picked: true,
            low,
            throw,
            air,
            special,
            lows,
        }
    }
}

/// What it is doing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Doing {
    /// Walking to its gap, or standing between crouches for `stand` more ticks.
    #[default]
    Spacing,
    Standing {
        ticks_left: u8,
    },
    /// Crouched with down and back held, for so many ticks.
    Crouching {
        ticks: u32,
    },
    /// Walking in to throw.
    WalkingIn {
        since: u32,
    },
    /// Holding up and toward to leave the ground, then its air strike on the way down.
    Jumping {
        held: u8,
        since: u32,
    },
    /// Its buttons going in for `branch`.
    Entering {
        branch: Branch,
        since: u32,
        came: bool,
        from: i32,
        crouched: u32,
    },
    /// Crouch-guarding (`guard`, `guardlow`); a low due at a tick after a guard.
    Guarding {
        low_at: Option<u32>,
    },
    /// Jumping back or walking away since a tick, after a guard (`guardleave`).
    Leaving {
        since: u32,
        jump: bool,
        out: bool,
    },
    /// Standing open, holding nothing, until a tick (`guarddrop`).
    Open {
        until: u32,
        hit: bool,
    },
    /// After its jump-in's air strike, coming down, its sweep due as it lands (`jumpsweep`).
    Landing {
        since: u32,
    },
}

#[derive(Clone, Copy, Debug)]
struct Followed {
    branch: Branch,
    state: i32,
    ticks: u32,
    hit: bool,
    guarded: bool,
}

/// The computer as kept, late.
#[derive(Clone, Copy, Default)]
struct Kept {
    attack: bool,
    air: bool,
    state: i32,
    time: i32,
    touched: bool,
    x: f64,
}

/// What the croucher keeps between ticks. Plain values.
#[derive(Clone, Copy)]
pub struct CrouchPlay {
    kept: [Kept; KEPT],
    ticks: u32,
    delay: u8,
    picks: Picks,
    doing: Doing,
    entry: HeldEntry,
    followed: Option<Followed>,
    /// Its own crouch so far, in ticks, from the fight.
    crouched_for: u32,
    /// Fought ticks of the match (they go on across rounds).
    match_ticks: u32,
    whiff_answered: Option<u32>,
    was_guard_shaken: bool,
    random: u64,
    /// The guards of the string it is in, and the tick its last guard ended; whether it was
    /// being hit by the computer on the last tick.
    string_guards: u32,
    last_guard_end: u32,
    was_hit: bool,
    /// Its turns (`lows3`, `vary`), counted as each crouch's move is chosen; and whether its
    /// lows go by turns.
    turn: u32,
    lows_turned: bool,
    /// Its tick when it last set about the low that answers a guard (`guardlow` with `rest`).
    last_answer_at: Option<u32>,
    pub tally: CrouchTally,
}

impl CrouchPlay {
    pub fn new(delay: u8) -> Self {
        Self {
            kept: [Kept::default(); KEPT],
            ticks: 0,
            delay: delay.min((KEPT - 2) as u8),
            picks: Picks::default(),
            doing: Doing::Spacing,
            entry: HeldEntry::default(),
            followed: None,
            crouched_for: 0,
            match_ticks: 0,
            whiff_answered: None,
            was_guard_shaken: false,
            random: 0x9e37_79b9_7f4a_7c15,
            string_guards: 0,
            last_guard_end: 0,
            was_hit: false,
            turn: 0,
            lows_turned: false,
            last_answer_at: None,
            tally: CrouchTally::default(),
        }
    }

    /// Between rounds: everything but the counts, the picks, the match's clock and the draw starts again.
    pub fn between_rounds(&mut self) {
        if let Some(followed) = self.followed.take() {
            self.close(&followed);
        }
        *self = Self {
            tally: self.tally,
            picks: self.picks,
            match_ticks: self.match_ticks,
            random: self.random,
            turn: self.turn,
            ..Self::new(self.delay)
        };
    }

    /// A draw below `n`, from its own generator, stirred by the fight (so that each fight draws its own).
    fn draw(&mut self, n: u32, stir: u64) -> u32 {
        self.random ^= stir;
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random % n as u64) as u32
    }

    fn late(&self) -> Option<Kept> {
        let ago = self.delay as u32;
        (self.ticks > ago).then(|| self.kept[((self.ticks - 1 - ago) as usize) % KEPT])
    }

    /// One tick before the fight's: what to hold, and whether something began.
    #[allow(clippy::too_many_arguments)]
    pub fn respond(
        &mut self,
        setting: &CrouchSetting,
        me: &Player,
        other: &Player,
        mine: &MoveCatalog,
        theirs: &MoveCatalog,
        held: &HeldHistory,
        my_front: f64,
        their_front: f64,
        unit: f64,
        fought: bool,
    ) -> (Option<ButtonSet>, bool) {
        if !self.picks.picked || self.picks.digest != mine.digest() {
            self.picks = Picks::of(mine, setting.quick, &mut self.tally);
        }
        self.lows_turned = setting.mode == CrouchMode::Lows3;
        self.kept[self.ticks as usize % KEPT] = Kept {
            attack: other.move_type() == MoveType::Attack,
            air: other.state_type() == StateType::Air,
            state: other.state_number(),
            time: other.time(),
            touched: other.cells[cell::MOVE_CONTACT] != 0,
            x: other.position.x,
        };
        self.ticks += 1;
        let now = self.ticks;
        if fought {
            self.match_ticks += 1;
            self.tally.fought += 1;
            self.follow(me, other);
        }
        let i_crouch = me.state_type() == StateType::Crouching && me.move_type() != MoveType::Attack;
        self.crouched_for = if i_crouch { self.crouched_for + 1 } else { 0 };
        if fought && i_crouch {
            self.tally.crouched_ticks += 1;
        }
        let shaken = GUARD_SHAKEN.contains(&me.state_number());
        if fought && shaken && !self.was_guard_shaken {
            self.tally.guards_taken += 1;
        }
        // Its guard strings, and the hits it takes.
        self.tally.guard_study_mode = setting.mode.is_guard_study();
        if shaken && !self.was_guard_shaken {
            let same_string = self.string_guards > 0 && now <= self.last_guard_end + STRING_GAP;
            self.string_guards = if same_string { self.string_guards + 1 } else { 1 };
            if fought && same_string {
                self.tally.string_later_guards += 1;
                if self.string_guards == 2 {
                    self.tally.strings += 1;
                }
            }
        }
        let hit_by_it =
            me.move_type() == MoveType::BeingHit && !shaken && me.get_hit.attacker_id == other.cells[cell::ID];
        if fought && hit_by_it && !self.was_hit {
            match &mut self.doing {
                Doing::Open { hit, .. } if !*hit => {
                    *hit = true;
                    self.tally.open_hits += 1;
                }
                Doing::Open { .. } => {}
                Doing::Leaving { .. } => self.tally.leaves[3] += 1,
                _ => self.tally.hits_taken += 1,
            }
        }
        self.was_hit = hit_by_it;
        if let Doing::Leaving {
            since,
            jump: true,
            out: false,
        } = self.doing
        {
            if me.state_type() == StateType::Air {
                self.doing = Doing::Leaving {
                    since,
                    jump: true,
                    out: true,
                };
                if fought {
                    self.tally.leaves[2] += 1;
                }
            }
        }
        let guard_ended = self.was_guard_shaken && !shaken;
        if guard_ended {
            self.last_guard_end = now;
        }
        self.was_guard_shaken = shaken;
        let stir = (other.position.x.to_bits() ^ me.position.x.to_bits()).rotate_left(now % 61);
        let toward_right = other.position.x >= me.position.x;
        let (toward, away) = if toward_right {
            (PlayerButton::Right, PlayerButton::Left)
        } else {
            (PlayerButton::Left, PlayerButton::Right)
        };
        let down_back = ButtonSet::EMPTY.with(PlayerButton::Down).with(away);
        let gap = (other.position.x - me.position.x).abs();
        // The masher walks in and presses one button every so often, whatever happens.
        if setting.mode == CrouchMode::Mash {
            let pressing = self.ticks % (setting.mash_every as u32) < MASH_HOLD_TICKS;
            let walking = ButtonSet::EMPTY.with(toward);
            let held = if pressing {
                walking.with(PlayerButton::X)
            } else {
                walking
            };
            return (Some(held), pressing && fought);
        }
        let Some(low) = self.picks.low else {
            return (Some(down_back), false);
        };
        let low_profile = &mine.moves()[low.index as usize];
        // `special` keeps to its special's reach; `vary` takes its lead and space by turns.
        let (lead_now, space_now) = self.lead_and_space(setting);
        let spaced_by = match setting.mode {
            CrouchMode::Special => self.picks.special.unwrap_or(low),
            _ => low,
        };
        let reach = spaced_by.reach as f64 + their_front;
        let target = reach - space_now as f64 * unit;
        // Its buttons going in come first.
        if let Doing::Entering {
            branch,
            since,
            came,
            from,
            crouched,
        } = self.doing
        {
            let profile_state = self.state_of(mine, branch);
            let led_to = me.move_type() == MoveType::Attack && me.state_number() != from;
            if !came && (me.state_number() == profile_state || led_to) {
                self.doing = Doing::Entering {
                    branch,
                    since,
                    came: true,
                    from,
                    crouched,
                };
                self.came_out(branch, me.state_number(), crouched, fought);
            }
            match self.entry.step(me, mine, held) {
                Some(buttons) if now - since < PRESS_GIVE_UP => return (Some(buttons), false),
                // After the jump-in's air strike, the sweep as it lands.
                _ if branch == Branch::JumpIn && setting.mode == CrouchMode::JumpSweep => {
                    self.doing = Doing::Landing { since: now }
                }
                _ => self.doing = self.rest_doing(setting),
            }
        }
        let in_the_air = me.state_type() == StateType::Air;
        let being_hit = me.move_type() == MoveType::BeingHit;
        if let Doing::Jumping {
            held: held_ticks,
            since,
        } = self.doing
        {
            if now - since > PRESS_GIVE_UP * 2 || being_hit {
                self.doing = self.rest_doing(setting);
            } else if !in_the_air && (held_ticks < JUMP_HOLD || now - since < JUMP_WAIT) {
                // Up and toward until it leaves the ground (its jump's start runs a few ticks on the ground).
                self.doing = Doing::Jumping {
                    held: held_ticks.saturating_add(1),
                    since,
                };
                return (Some(ButtonSet::EMPTY.with(PlayerButton::Up).with(toward)), false);
            } else if in_the_air {
                // On the way down, its air strike.
                if me.velocity.y > 0.0 {
                    if let Some(air) = self.picks.air {
                        self.entry.start(air.index);
                        self.doing = Doing::Entering {
                            branch: Branch::JumpIn,
                            since: now,
                            came: false,
                            from: me.state_number(),
                            crouched: 0,
                        };
                        if fought {
                            self.tally.branches[Branch::JumpIn.index()].attempted += 1;
                        }
                        if let Some(buttons) = self.entry.step(me, mine, held) {
                            return (Some(buttons), true);
                        }
                        self.doing = self.rest_doing(setting);
                    }
                }
                return (Some(ButtonSet::EMPTY), false);
            } else {
                self.doing = self.rest_doing(setting);
            }
        }
        // Coming down from the jump-in, its sweep as soon as it stands with control.
        if let Doing::Landing { since } = self.doing {
            if being_hit || now - since > PRESS_GIVE_UP * 2 {
                self.doing = self.rest_doing(setting);
            } else if in_the_air || !me.has_control() {
                return (Some(ButtonSet::EMPTY), false);
            } else {
                if fought {
                    self.tally.branches[Branch::Low.index()].reached += 1;
                }
                return self.press(Branch::Low, low, mine, held, me, now, fought, setting);
            }
        }
        let free = !in_the_air
            && !being_hit
            && (me.has_control()
                || GUARD_SHAKEN.contains(&me.state_number())
                || is_common_guard_state(me.state_number()));
        if !free {
            return (Some(down_back), false);
        }
        // The modes that guard throughout.
        if setting.mode.guards_throughout() && !matches!(self.doing, Doing::WalkingIn { .. }) {
            // What follows a guard, in this step's modes.
            match self.doing {
                Doing::Open { until, .. } if now < until => return (Some(ButtonSet::EMPTY), false),
                Doing::Leaving { since, jump, out } if now < since + LEAVE_TICKS => {
                    if jump {
                        let up = if out {
                            ButtonSet::EMPTY
                        } else {
                            ButtonSet::EMPTY.with(PlayerButton::Up)
                        };
                        return (Some(up.with(away)), false);
                    }
                    if fought && !out {
                        self.doing = Doing::Leaving { since, jump, out: true };
                        self.tally.leaves[2] += 1;
                    }
                    return (Some(ButtonSet::EMPTY.with(away)), false);
                }
                Doing::Open { .. } | Doing::Leaving { .. } => self.doing = Doing::Guarding { low_at: None },
                _ => {}
            }
            if guard_ended {
                match setting.mode {
                    CrouchMode::GuardThrow if self.picks.throw.is_some() => {
                        if fought {
                            self.tally.branches[Branch::Throw.index()].reached += 1;
                        }
                        self.doing = Doing::WalkingIn { since: now };
                        return (Some(ButtonSet::EMPTY.with(toward)), true);
                    }
                    CrouchMode::GuardLeave => {
                        let jump = self.draw(2, stir) == 0;
                        if fought {
                            self.tally.leaves[0] += 1;
                            self.tally.leaves[1] += 1;
                        }
                        self.doing = Doing::Leaving {
                            since: now,
                            jump,
                            out: false,
                        };
                        let first = if jump {
                            ButtonSet::EMPTY.with(PlayerButton::Up)
                        } else {
                            ButtonSet::EMPTY
                        };
                        return (Some(first.with(away)), true);
                    }
                    CrouchMode::GuardDrop => {
                        if fought {
                            self.tally.opens += 1;
                        }
                        self.doing = Doing::Open {
                            until: now + OPEN_TICKS,
                            hit: false,
                        };
                        return (Some(ButtonSet::EMPTY), true);
                    }
                    _ => {}
                }
            }
            if gap > reach + setting.space as f64 * unit && !shaken {
                return (Some(ButtonSet::EMPTY.with(toward)), false);
            }
            let mut low_at = match self.doing {
                Doing::Guarding { low_at } => low_at,
                _ => None,
            };
            let answers_now = match setting.mode {
                CrouchMode::GuardLow => true,
                CrouchMode::Blockstring => self.string_guards >= 2,
                _ => false,
            };
            let rested = self
                .last_answer_at
                .is_none_or(|at| now.saturating_sub(at) >= setting.rest as u32);
            if answers_now && guard_ended && rested {
                low_at = Some(now + GUARD_LOW_FROM + self.draw(GUARD_LOW_TO - GUARD_LOW_FROM + 1, stir));
                if fought {
                    self.tally.branches[Branch::Answer.index()].reached += 1;
                }
            }
            let mut press = false;
            if let Some(at) = low_at {
                if now >= at && me.has_control() {
                    press = true;
                    low_at = None;
                    self.last_answer_at = Some(now);
                }
            }
            if setting.mode == CrouchMode::Guard {
                if let Some(seen) = self.late() {
                    if seen.attack && !seen.air && !seen.touched && gap <= reach {
                        if let Some(attack) = theirs.attack_in_state(seen.state) {
                            let began = now - self.delay as u32 - seen.time.max(0) as u32;
                            if seen.time >= attack.startup + attack.active && self.whiff_answered != Some(began) {
                                self.whiff_answered = Some(began);
                                if fought {
                                    self.tally.branches[Branch::Answer.index()].reached += 1;
                                }
                                press = me.has_control();
                            }
                        }
                    }
                }
            }
            self.doing = Doing::Guarding { low_at };
            if press {
                return self.press(Branch::Answer, low, mine, held, me, now, fought, setting);
            }
            // The turtle guards standing what it sees coming down from the air.
            if setting.mode == CrouchMode::Turtle && self.late().is_some_and(|seen| seen.air) {
                if fought {
                    self.tally.high_guard_ticks += 1;
                }
                return (Some(ButtonSet::EMPTY.with(away)), false);
            }
            return (Some(down_back), false);
        }
        match self.doing {
            Doing::Standing { ticks_left } => {
                if ticks_left > 0 {
                    self.doing = Doing::Standing {
                        ticks_left: ticks_left - 1,
                    };
                    return (Some(ButtonSet::EMPTY), false);
                }
                self.doing = Doing::Spacing;
            }
            Doing::WalkingIn { since } => {
                let Some(throw) = self.picks.throw else {
                    self.doing = self.rest_doing(setting);
                    return (Some(ButtonSet::EMPTY), false);
                };
                let profile = &mine.moves()[throw.index as usize];
                let body_within = mine.ways_of(profile).iter().filter_map(|way| way.body_within()).min();
                let within = my_front + body_within.unwrap_or(0) as f64 + their_front - THROW_SPARE;
                if now - since > PRESS_GIVE_UP {
                    if fought {
                        self.tally.branches[Branch::Throw.index()].unavailable += 1;
                    }
                    self.doing = self.rest_doing(setting);
                    return (Some(ButtonSet::EMPTY), false);
                }
                if gap <= within && me.has_control() {
                    return self.press(Branch::Throw, throw, mine, held, me, now, fought, setting);
                }
                return (Some(ButtonSet::EMPTY.with(toward)), false);
            }
            _ => {}
        }
        if matches!(self.doing, Doing::Spacing | Doing::Guarding { .. }) {
            if gap > target {
                return (Some(ButtonSet::EMPTY.with(toward)), false);
            }
            self.doing = Doing::Crouching { ticks: 0 };
        }
        if let Doing::Crouching { ticks } = self.doing {
            // Out of reach again (it walked back): walk in first.
            if gap > reach {
                self.doing = Doing::Spacing;
                return (Some(ButtonSet::EMPTY.with(toward)), false);
            }
            let lead = if setting.stand { 0 } else { lead_now as u32 };
            // The low's own buttons let go for a moment and press over a frame or more: begun that much before the lead
            // is up, so that it comes out after `lead` ticks crouched.
            let extra = held.quiet_needed(mine, low_profile) as u32
                + mine.frames_of(low_profile).len().saturating_sub(1) as u32
                + 1;
            let crouched_enough = if setting.stand {
                self.crouched_for >= 1
            } else {
                self.crouched_for + extra >= lead.max(1)
            };
            if !crouched_enough {
                self.doing = Doing::Crouching { ticks: ticks + 1 };
                return (Some(down_back), false);
            }
            let kicks = match setting.mode {
                CrouchMode::Switch => self.match_ticks <= setting.switch_at,
                _ => true,
            };
            let branch = match setting.mode {
                CrouchMode::Kick => Branch::Low,
                CrouchMode::Nothing => Branch::Nothing,
                CrouchMode::Mix => [Branch::Low, Branch::Throw, Branch::JumpIn][self.draw(3, stir) as usize],
                CrouchMode::Switch if kicks => Branch::Low,
                CrouchMode::Switch => {
                    if fought {
                        self.tally.switched += 1;
                    }
                    [Branch::Nothing, Branch::Throw][self.draw(2, stir) as usize]
                }
                CrouchMode::JumpSweep => Branch::JumpIn,
                CrouchMode::Special => Branch::Special,
                CrouchMode::Biased => match self.draw(BIASED_DRAWS, stir) {
                    0 | 1 => Branch::Low,
                    2 => Branch::Throw,
                    3 => Branch::JumpIn,
                    _ => Branch::Special,
                },
                CrouchMode::Lows3 => Branch::Low,
                CrouchMode::Change if self.match_ticks <= setting.switch_at => setting.before,
                CrouchMode::Change => {
                    if fought {
                        self.tally.switched += 1;
                    }
                    setting.after
                }
                _ => Branch::Nothing,
            };
            self.turn = self.turn.wrapping_add(1);
            if fought {
                self.tally.branches[branch.index()].reached += 1;
            }
            match branch {
                Branch::Low | Branch::Answer => {
                    let low = self.low_now().unwrap_or(low);
                    return self.press(Branch::Low, low, mine, held, me, now, fought, setting);
                }
                Branch::Special => {
                    let Some(special) = self.picks.special else {
                        if fought {
                            self.tally.branches[Branch::Special.index()].unavailable += 1;
                        }
                        self.doing = self.rest_doing(setting);
                        return (Some(ButtonSet::EMPTY), false);
                    };
                    return self.press(Branch::Special, special, mine, held, me, now, fought, setting);
                }
                Branch::Nothing => {
                    if fought {
                        let counts = &mut self.tally.branches[Branch::Nothing.index()];
                        counts.attempted += 1;
                        counts.out += 1;
                        counts.crouched_sum += self.crouched_for;
                        counts.crouched_n += 1;
                    }
                    self.doing = Doing::Standing {
                        ticks_left: STAND_TICKS,
                    };
                    return (Some(ButtonSet::EMPTY), false);
                }
                Branch::Throw => {
                    if self.picks.throw.is_none() {
                        if fought {
                            self.tally.branches[Branch::Throw.index()].unavailable += 1;
                        }
                        self.doing = self.rest_doing(setting);
                        return (Some(ButtonSet::EMPTY), false);
                    }
                    if fought {
                        let counts = &mut self.tally.branches[Branch::Throw.index()];
                        counts.crouched_sum += self.crouched_for;
                        counts.crouched_n += 1;
                    }
                    self.doing = Doing::WalkingIn { since: now };
                    return (Some(ButtonSet::EMPTY.with(toward)), true);
                }
                Branch::JumpIn => {
                    if fought {
                        let counts = &mut self.tally.branches[Branch::JumpIn.index()];
                        counts.crouched_sum += self.crouched_for;
                        counts.crouched_n += 1;
                    }
                    if self.picks.air.is_none() {
                        if fought {
                            self.tally.branches[Branch::JumpIn.index()].unavailable += 1;
                        }
                        self.doing = self.rest_doing(setting);
                        return (Some(ButtonSet::EMPTY), false);
                    }
                    self.doing = Doing::Jumping { held: 1, since: now };
                    return (Some(ButtonSet::EMPTY.with(PlayerButton::Up).with(toward)), true);
                }
            }
        }
        (Some(down_back), false)
    }

    /// What it goes back to after a move: standing a moment, or guarding.
    fn rest_doing(&self, setting: &CrouchSetting) -> Doing {
        if setting.mode.guards_throughout() {
            Doing::Guarding { low_at: None }
        } else {
            Doing::Standing {
                ticks_left: STAND_TICKS,
            }
        }
    }

    fn state_of(&self, mine: &MoveCatalog, branch: Branch) -> i32 {
        let picked = match branch {
            Branch::Low | Branch::Answer | Branch::Nothing => self.low_now(),
            Branch::Throw => self.picks.throw,
            Branch::JumpIn => self.picks.air,
            Branch::Special => self.picks.special,
        };
        picked.map_or(-1, |picked| mine.moves()[picked.index as usize].state)
    }

    /// The low it presses now: its longest, or with `lows3` the one whose turn it is.
    fn low_now(&self) -> Option<PickedMove> {
        self.lows_by_turns().or(self.picks.low)
    }

    fn lows_by_turns(&self) -> Option<PickedMove> {
        let count = self.picks.lows.iter().flatten().count();
        (self.lows_turned && count > 0)
            .then(|| self.picks.lows[self.turn as usize % count])
            .flatten()
    }

    /// Its lead and space now: by turns with `vary`, else the setting's.
    fn lead_and_space(&self, setting: &CrouchSetting) -> (u8, u16) {
        if setting.vary {
            VARIED_TURNS[self.turn as usize % VARIED_TURNS.len()]
        } else {
            (setting.lead, setting.space)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn press(
        &mut self,
        branch: Branch,
        picked: PickedMove,
        mine: &MoveCatalog,
        held: &HeldHistory,
        me: &Player,
        now: u32,
        fought: bool,
        setting: &CrouchSetting,
    ) -> (Option<ButtonSet>, bool) {
        if fought {
            self.tally.branches[branch.index()].attempted += 1;
        }
        self.entry.start(picked.index);
        self.doing = Doing::Entering {
            branch,
            since: now,
            came: false,
            from: me.state_number(),
            crouched: self.crouched_for,
        };
        if let Some(buttons) = self.entry.step(me, mine, held) {
            return (Some(buttons), true);
        }
        self.doing = self.rest_doing(setting);
        (Some(ButtonSet::EMPTY), true)
    }

    fn came_out(&mut self, branch: Branch, state: i32, crouched: u32, fought: bool) {
        if !fought {
            return;
        }
        let counts = &mut self.tally.branches[branch.index()];
        counts.out += 1;
        if matches!(branch, Branch::Low | Branch::Answer) {
            // Crouched before the low: the crouch it was in until its buttons went in, and the ticks they took.
            counts.crouched_sum += crouched;
            counts.crouched_n += 1;
        }
        self.followed = Some(Followed {
            branch,
            state,
            ticks: 0,
            hit: false,
            guarded: false,
        });
    }

    fn follow(&mut self, me: &Player, other: &Player) {
        let Some(mut followed) = self.followed else {
            return;
        };
        followed.ticks += 1;
        let by_me = other.get_hit.attacker_id == me.cells[cell::ID];
        if other.move_type() == MoveType::BeingHit && by_me {
            if GUARD_SHAKEN.contains(&other.state_number()) {
                followed.guarded = true;
            } else {
                followed.hit = true;
            }
        }
        followed.guarded |= me.cells[cell::MOVE_GUARDED] != 0;
        followed.hit |= me.cells[cell::MOVE_HIT] != 0;
        let over = me.state_number() != followed.state && me.move_type() != MoveType::Attack
            || followed.ticks >= FOLLOW_TICKS
            || followed.hit
            || followed.guarded;
        if over {
            self.close(&followed);
            self.followed = None;
        } else {
            self.followed = Some(followed);
        }
    }

    fn close(&mut self, followed: &Followed) {
        let counts = &mut self.tally.branches[followed.branch.index()];
        if followed.hit {
            counts.hit += 1;
            if followed.branch == Branch::Throw {
                self.tally.throws_captured += 1;
            }
        } else if followed.guarded {
            counts.guarded += 1;
        } else {
            counts.missed += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_crouch_keys_read_back() {
        let mut setting = CrouchSetting::default();
        for (key, value) in [("mode", "mix"), ("lead", "35"), ("low", "quick")] {
            assert_eq!(setting.read(key, value), Ok(true));
        }
        assert_eq!(setting.mode, CrouchMode::Mix);
        assert!(setting.text().contains(",mode=mix,lead=35,"));
        assert_eq!(setting.read("band", "near"), Ok(false));
    }
}
