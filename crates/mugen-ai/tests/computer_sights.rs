//! What a computer player is shown of the other side, on state code written here: where a
//! body's limbs reach, what flies with the name each shot keeps, and the power bar as finely as
//! it is drawn.

#[path = "../../mugen-fight/tests/support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_ai::{
    enemy_identity, BodySight, CharacterBriefs, Commitment, ComputerSeat, ComputerSeats, HabitsOfPeople,
    HazardIdentity, HazardSource, OpponentHabits, Policy, ProjectileReadings, Sight, TacticalContext, Threat,
};
use mugen_characters::CharacterData;
use mugen_expressions::{cell, MoveType};
use mugen_fight::{
    Controller, FightCharacters, FightData, FightScreenDefinition, FightState, ProjectilePhase, RootPlayer, Teams,
    HIGHEST_AI_LEVEL, LOWEST_AI_LEVEL,
};
use mugen_input::ButtonSet;
use mugen_random::Random;
use mugen_text::TextFile;

use synthetic_fight::{character_with, Fight, ACTIONS, NOTHING};

/// Longer than anything here takes.
const PATIENCE: usize = 600;
const SEED: i32 = 5;
/// The slot of the player that watches, and of the one watched.
const WATCHER: usize = 1;
const WATCHED: usize = 0;

const STANDS: &str = "\
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = 0
";

/// A projectile standing still where it is fired, with `projid` and `projremovetime` as given,
/// fired when `trigger` holds.
fn standing_projectile(trigger: &str, id: i32, remove_time: i32) -> String {
    format!(
        "[State -1, fire {id}]\ntype = Projectile\ntrigger1 = {trigger}\nprojid = {id}\nprojanim = 500\n\
         velocity = 0, 0\noffset = 20, -30\nattr = S, NP\nprojremovetime = {remove_time}\n"
    )
}

/// What the second player's computer would be shown of `state`.
fn seen(fight: &Fight, state: &FightState) -> Sight {
    let seat = ComputerSeat::new(WATCHER, HIGHEST_AI_LEVEL, Policy::Adaptive, SEED);
    seat.sees(state, &fight.data())
}

/// The names of the hazards `sight` shows, in the order it shows them.
fn names(sight: &Sight) -> Vec<HazardIdentity> {
    let shown = sight.faced_now().expect("someone to see");
    shown.hazards.iter().flatten().map(|hazard| hazard.identity).collect()
}

/// Two shots that look the same and stand on one spot are two names, each the same from tick
/// to tick. When the first ends and a third is fired in the room it left, the third has a name
/// of its own, not the first's. A player's projectiles are placed after the last it holds, as
/// Ikemen-GO places them, so the third comes after the second.
#[test]
fn a_shot_keeps_its_name_and_what_takes_its_place_has_another() {
    let fires = format!(
        "[Statedef -1]\n{}{}{}[State -1, fired]\ntype = VarSet\ntrigger1 = RoundState = 2 && Var(0) = 0\nv = 0\nvalue = 1\n",
        standing_projectile("RoundState = 2 && Var(0) = 0", 1, 2),
        standing_projectile("RoundState = 2 && Var(0) = 0", 2, -1),
        standing_projectile("Var(0) = 1 && NumProjID(1) = 0 && NumProjID(3) = 0", 3, -1),
    );
    let fight = Fight::new(&fires, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "two fired", |state| {
        state.players[WATCHED].projectiles.len() == 2
    });
    let sight = seen(&fight, &state);
    let first_two = names(&sight);
    assert_eq!(first_two.len(), 2, "both are shown");
    assert!(first_two.iter().all(|name| name.is_known()));
    assert!(
        !first_two[0].is_the_same_as(first_two[1]),
        "two shots alike on one spot are two"
    );
    let maker = enemy_identity(&state, &fight.data(), WATCHED);
    for hazard in sight.hazards.iter().flatten() {
        assert_eq!(hazard.source, HazardSource::Projectile);
        assert_eq!(hazard.action, 500, "the action the screen plays for it");
        assert_eq!(hazard.maker, maker, "whose shot it is");
    }
    // The second, which stays, by the place it has in its player's room.
    let staying_place = state.players[WATCHED]
        .projectiles
        .iter()
        .position(|projectile| projectile.id == 2)
        .expect("the second");
    let staying = first_two[staying_place];
    fight.until(&mut state, PATIENCE, "the third fired", |state| {
        state.players[WATCHED]
            .projectiles
            .iter()
            .any(|projectile| projectile.id == 3)
    });
    let places: Vec<u16> = state.players[WATCHED]
        .projectiles
        .iter()
        .map(|projectile| projectile.place)
        .collect();
    assert_eq!(
        places,
        [1, 2],
        "the third goes after the second, in the room the first left"
    );
    let later = names(&seen(&fight, &state));
    assert_eq!(later.len(), 2);
    let kept: Vec<&HazardIdentity> = later.iter().filter(|name| name.is_the_same_as(staying)).collect();
    assert_eq!(kept.len(), 1, "the second is the shot it was");
    let new: Vec<&HazardIdentity> = later.iter().filter(|name| !name.is_the_same_as(staying)).collect();
    assert_eq!(new.len(), 1);
    assert!(new[0].is_known());
    assert!(
        first_two.iter().all(|old| !old.is_the_same_as(*new[0])),
        "what took the first's room isn't the first"
    );
    // And a name is the same on every tick its shot is shown.
    state.tick(&fight.data(), synthetic_fight::NOTHING);
    let next = names(&seen(&fight, &state));
    assert!(later
        .iter()
        .all(|name| next.iter().any(|other| other.is_the_same_as(*name))));
}

/// The actions of the shots that end: one that flies, with boxes, over and over; a burst with
/// none; a removal that still has boxes; and a standing body.
const ENDING_ACTIONS: &str = "\
[Begin Action 0]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 500]
Clsn1: 1
 Clsn1[0] = -6, -6, 6, 6
0,0, 0,0, 4
0,0, 0,0, 4
[Begin Action 510]
0,0, 0,0, 6
0,0, 0,0, 6
[Begin Action 511]
Clsn1: 1
 Clsn1[0] = -6, -6, 6, 6
0,0, 0,0, 10
";

/// A fight whose first player fires one shot at the second once the round is fought, going
/// `speed` forward, with what else of `projectile` says how it ends.
fn shot_fight(speed: i32, projectile: &str) -> Fight {
    let fires = format!(
        "[Statedef -1]\n[State -1, fire]\ntype = Projectile\ntrigger1 = RoundState = 2 && Var(0) = 0\n\
         projid = 1\nprojanim = 500\nvelocity = {speed}, 0\noffset = 20, -30\nattr = S, NP\ndamage = 10\n\
         {projectile}\n[State -1, fired]\ntype = VarSet\ntrigger1 = RoundState = 2 && Var(0) = 0\nv = 0\nvalue = 1\n"
    );
    Fight {
        first: character_with("", &fires, ENDING_ACTIONS),
        second: character_with("", STANDS, ENDING_ACTIONS),
        ..Fight::new(STANDS, STANDS)
    }
}

/// The one hazard `sight` shows.
fn the_shot(sight: &Sight) -> Option<mugen_ai::Hazard> {
    let shown: Vec<_> = sight.hazards.iter().flatten().copied().collect();
    assert!(shown.len() <= 1, "{shown:?}");
    shown.first().copied()
}

/// A shot ending at its time can still hit: it is shown as something that hits, displaying
/// its removal, under the name it flew with.
#[test]
fn a_shot_being_removed_is_shown_as_a_threat_under_its_name() {
    let fight = shot_fight(0, "projremovetime = 3\nprojremanim = 511");
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "fired", |state| {
        !state.players[WATCHED].projectiles.is_empty()
    });
    let flying = the_shot(&seen(&fight, &state)).expect("shown flying");
    assert!(flying.hits);
    fight.until(&mut state, PATIENCE, "being removed", |state| {
        state.players[WATCHED]
            .projectiles
            .first()
            .is_some_and(|shot| shot.shows_its_ending())
    });
    assert_eq!(state.players[WATCHED].projectiles[0].phase, ProjectilePhase::Removing);
    let removed = the_shot(&seen(&fight, &state)).expect("shown as it is removed");
    assert!(removed.hits, "it can still hit");
    assert!(!removed.is_a_harmless_ending());
    assert_eq!(removed.action, 511);
    assert!(removed.identity.is_the_same_as(flying.identity), "the same shot");
}

/// A shot that hits is shown as it flew on the tick it hit, which is what the screen draws,
/// and, once it displays its burst, as that, hitting nothing, under the same name.
#[test]
fn a_shot_that_hit_is_shown_harmless_under_its_name_once_its_burst_displays() {
    let fight = shot_fight(4, "projhitanim = 510");
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "fired", |state| {
        !state.players[WATCHED].projectiles.is_empty()
    });
    let flying = the_shot(&seen(&fight, &state)).expect("shown flying");
    fight.until(&mut state, PATIENCE, "hit", |state| {
        state.players[WATCHED]
            .projectiles
            .first()
            .is_some_and(|shot| shot.phase == ProjectilePhase::Hit)
    });
    assert!(!state.players[WATCHED].projectiles[0].shows_its_ending());
    let on_the_tick = the_shot(&seen(&fight, &state)).expect("shown on the tick it hit");
    assert!(on_the_tick.hits, "as it flew: nothing on the screen says it is over");
    assert_eq!(on_the_tick.action, 500);
    assert!(on_the_tick.identity.is_the_same_as(flying.identity));
    state.tick(&fight.data(), NOTHING);
    assert!(state.players[WATCHED].projectiles[0].shows_its_ending());
    let bursting = the_shot(&seen(&fight, &state)).expect("shown bursting");
    assert!(bursting.is_a_harmless_ending(), "{bursting:?}");
    assert_eq!(bursting.action, 510);
    assert!(bursting.identity.is_the_same_as(flying.identity), "the same shot");
}

/// A shot whose burst plays the action it flew with looks on the screen as it did: it is
/// shown as something that hits for as long as it is drawn.
#[test]
fn a_shot_ending_with_the_action_it_flew_with_is_shown_as_it_flew() {
    let fight = shot_fight(4, "projhitanim = 500");
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "hit", |state| {
        state.players[WATCHED]
            .projectiles
            .first()
            .is_some_and(|shot| shot.phase == ProjectilePhase::Hit)
    });
    let mut ticks_shown = 0;
    while !state.players[WATCHED].projectiles.is_empty() {
        let shown = the_shot(&seen(&fight, &state)).expect("shown while drawn");
        assert!(shown.hits && shown.action == 500, "{shown:?}");
        ticks_shown += 1;
        assert!(ticks_shown < PATIENCE, "it ends");
        state.tick(&fight.data(), NOTHING);
    }
    assert!(ticks_shown > 1, "it was drawn ending for some ticks");
}

/// A body whose picture has boxes it hits with shows where they reach, and one whose picture
/// has none shows nothing of the kind, whatever either is doing.
#[test]
fn a_limb_is_seen_where_its_picture_draws_it() {
    let reaching = "\
[Begin Action 0]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
Clsn1: 1
 Clsn1[0] = 12, -50, 40, -30
0,0, 0,0, -1
";
    let mut fight = Fight::new(STANDS, STANDS);
    fight.first = character_with("", STANDS, reaching);
    let mut state = fight.start();
    state.tick(&fight.data(), synthetic_fight::NOTHING);
    let shown = seen(&fight, &state).faced_now().expect("someone to see");
    let watched = &state.players[WATCHED];
    let x = watched.position.x as i16;
    assert!(shown.attack_area.is_shown());
    // The first player faces right: the boxes are where the picture has them from its axis.
    assert_eq!(
        (shown.attack_area.left, shown.attack_area.right),
        (x + 12, x + 40),
        "from its axis at {x}"
    );
    assert_eq!((shown.attack_area.top, shown.attack_area.bottom), (-50, -30));
    // The other way round, the plain body shows no limb.
    let seat = ComputerSeat::new(WATCHED, HIGHEST_AI_LEVEL, Policy::Adaptive, SEED);
    let plain = seat.sees(&state, &fight.data()).faced_now().expect("someone to see");
    assert!(!plain.attack_area.is_shown());
    assert!(plain.area.is_shown(), "its body is there to hit all the same");
}

/// The power bar is seen as finely as it is drawn: here ten pixels for three thousand points,
/// so three hundred points a pixel, whatever the power is between two.
#[test]
fn the_power_bar_is_seen_by_the_pixels_it_fills() {
    let gains = "\
[Statedef -1]
[State -1, power]
type = PowerSet
trigger1 = RoundState = 2
value = 1234
";
    let screen = "\
[Round]
start.waittime = 1
ctrl.time = 0
callfight.time = 0
[Powerbar]
p1.range.x = 0, 9
p2.range.x = 0, 9
";
    let mut fight = Fight::new(gains, STANDS);
    fight.fight_screen = FightScreenDefinition::from_text("fight.def", &TextFile::parse(screen));
    fight.first = character_with("", gains, ACTIONS);
    let mut state = fight.start();
    assert_eq!(seen(&fight, &state).faced_now().map(|shown| shown.power), Some(0));
    fight.until(&mut state, PATIENCE, "the bar has filled to its power", |state| {
        state.fight_screen.power_bars[0].shown_power == 1234
    });
    let shown = seen(&fight, &state).faced_now().expect("someone to see");
    assert_eq!(
        shown.power, 1200,
        "four pixels of ten are filled, which 1200 points fill"
    );
    // The bar of the one who watches is its own side's, which gained nothing.
    let seat = ComputerSeat::new(WATCHED, HIGHEST_AI_LEVEL, Policy::Adaptive, SEED);
    let other = seat.sees(&state, &fight.data()).faced_now().expect("someone to see");
    assert_eq!(other.power, 0);
}

/// A body that can be hit, and an attack whose picture reaches out in front.
const ACTIONS_WITH_AN_ATTACK: &str = "\
[Begin Action 0]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 200]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
Clsn1: 1
 Clsn1[0] = 12, -50, 40, -30
0,0, 0,0, -1
";

/// The state of an attack that never ends.
const ATTACK_STATE: &str = "\
[Statedef 200]
type = S
movetype = A
anim = 200
ctrl = 0
[State 200, 1]
type = Null
trigger1 = 0
";

/// A character with one attack on a button, which is another character than one with none.
fn striker() -> CharacterData {
    let commands = "\
[Command]
name = \"a\"
command = a
time = 1
[Statedef -1]
[State -1, strike]
type = ChangeState
value = 200
triggerall = command = \"a\"
trigger1 = statetype = S && ctrl
";
    let mut character = character_with(commands, ATTACK_STATE, ACTIONS_WITH_AN_ATTACK);
    // What its files say of its moves, worked out here as a game has it worked out.
    character.catalog_moves(synthetic_fight::GAME_WIDTH);
    character
}

/// A character that goes into its attack as the round starts and stays in it.
fn always_attacking() -> CharacterData {
    let states = format!(
        "[Statedef -1]\n[State -1, attack]\ntype = ChangeState\ntrigger1 = RoundState = 2 && StateNo = 0\n\
         value = 200\n{ATTACK_STATE}"
    );
    character_with("", &states, ACTIONS_WITH_AN_ATTACK)
}

/// A fight of two against two on characters written here, nobody pressing anything: the
/// first side's two, then the second side's.
struct Pairs {
    fight: Fight,
    characters: [CharacterData; 4],
}

impl Pairs {
    fn new(characters: [CharacterData; 4]) -> Self {
        Self {
            fight: Fight::new(STANDS, STANDS),
            characters,
        }
    }

    fn data(&self) -> FightData<'_> {
        let [first, partner, second, their_partner] = &self.characters;
        let person = Controller::Person { input: 0 };
        FightData {
            characters: FightCharacters::new([first, second, partner, their_partner]),
            teams: Teams::new(&[
                RootPlayer::alone_on(0),
                RootPlayer::partner_on(0, 2, person),
                RootPlayer::alone_on(1),
                RootPlayer::partner_on(1, 3, person),
            ]),
            ..self.fight.data()
        }
    }

    fn start(&self) -> FightState {
        FightState::new(self.data(), Random::new(1), 99)
    }
}

/// The slots of the root players of `side`, in their order.
fn roots_of(state: &FightState, side: usize) -> Vec<usize> {
    (0..state.players.root_count())
        .filter(|slot| state.players[*slot].side == side)
        .collect()
}

/// Ticks `state` until the round is fought.
fn until_fought(pairs: &Pairs, state: &mut FightState) {
    for _ in 0..PATIENCE {
        if state.is_fought() {
            return;
        }
        state.tick(&pairs.data(), NOTHING);
    }
    panic!("the round never started");
}

/// Two against two with two different characters on the other side, one near and one far,
/// who change places again and again: the fight has the computer's player face the nearer,
/// and its computer goes on seeing whichever that is, as late as its level reads and never
/// later. Before each enemy had a record of its own, every such change started what it kept
/// over, and it saw nobody for as long as its level's delay.
#[test]
fn two_against_two_it_sees_whom_it_turns_to_through_every_change() {
    let plain = || character_with("", STANDS, ACTIONS_WITH_AN_ATTACK);
    let pairs = Pairs::new([plain(), plain(), plain(), striker()]);
    let data = pairs.data();
    let mut state = pairs.start();
    until_fought(&pairs, &mut state);
    let me = roots_of(&state, 0)[0];
    let them = roots_of(&state, 1);
    let digest = |slot: usize| data.characters.get(state.players[slot].character).moves.digest();
    assert_ne!(digest(them[0]), digest(them[1]), "two different characters");
    // The easiest level reads latest: the longest it could be left seeing nobody.
    let mut seat = ComputerSeat::new(me, LOWEST_AI_LEVEL, Policy::Adaptive, SEED);
    let briefs = CharacterBriefs::of_fight(&data);
    let my_x = state.players[me].position.x;
    let stand = |state: &mut FightState, near: usize, far: usize| {
        state.players[near].position.x = my_x + 50.0;
        state.players[far].position.x = my_x + 120.0;
    };
    // Long enough for everything it keeps to fill.
    for _ in 0..90 {
        stand(&mut state, them[0], them[1]);
        seat.hold(&state, &data, &briefs, true);
        state.tick(&data, NOTHING);
    }
    let settled = seat.player.counters;
    assert!(
        settled.ticks_seeing_nobody > 0,
        "before its first late sight it saw nobody"
    );
    assert_eq!(
        seat.player.enemies_watched().count(),
        2,
        "both are watched from the start"
    );
    for turn in 0..30 {
        let (near, far) = if turn % 2 == 0 {
            (them[1], them[0])
        } else {
            (them[0], them[1])
        };
        for _ in 0..4 {
            stand(&mut state, near, far);
            seat.hold(&state, &data, &briefs, true);
            state.tick(&data, NOTHING);
        }
        let sight = seat.sees(&state, &data);
        assert_eq!(sight.faced, enemy_identity(&state, &data, near), "it faces the nearer");
        assert_eq!(sight.enemies.iter().flatten().count(), 2, "and is shown both");
    }
    let after = seat.player.counters;
    assert!(
        after.opponent_changes - settled.opponent_changes >= 25,
        "the one it faces changed {} times",
        after.opponent_changes - settled.opponent_changes
    );
    assert_eq!(
        after.ticks_seeing_nobody, settled.ticks_seeing_nobody,
        "no change left it seeing nobody"
    );
    assert_eq!(seat.player.enemies_watched().count(), 2);
}

/// An enemy that attacks while its partner is the one faced is a body among the enemies and
/// no hazard: what it hits with is read off its body, once.
#[test]
fn an_enemy_beside_the_one_faced_is_a_body_and_not_a_hazard() {
    let plain = || character_with("", STANDS, ACTIONS_WITH_AN_ATTACK);
    let pairs = Pairs::new([plain(), plain(), plain(), always_attacking()]);
    let data = pairs.data();
    let mut state = pairs.start();
    until_fought(&pairs, &mut state);
    let me = roots_of(&state, 0)[0];
    let them = roots_of(&state, 1);
    let seat = ComputerSeat::new(me, HIGHEST_AI_LEVEL, Policy::Adaptive, SEED);
    let my_x = state.players[me].position.x;
    // Whichever of the two attacks, by what it is seen doing.
    for _ in 0..10 {
        state.tick(&data, NOTHING);
    }
    let attacking: Vec<usize> = them
        .iter()
        .copied()
        .filter(|slot| state.players[*slot].state_number() == 200)
        .collect();
    assert_eq!(attacking.len(), 1, "one of the two attacks");
    let attacker = attacking[0];
    let other = *them.iter().find(|slot| **slot != attacker).unwrap();
    // The one that stands is nearer, and faced.
    for _ in 0..3 {
        state.players[other].position.x = my_x + 50.0;
        state.players[attacker].position.x = my_x + 120.0;
        state.tick(&data, NOTHING);
    }
    let sight = seat.sees(&state, &data);
    assert_eq!(sight.faced, enemy_identity(&state, &data, other));
    assert!(
        sight.hazards.iter().all(Option::is_none),
        "an enemy shown as a body is no hazard besides: {:?}",
        sight.hazards
    );
    let read = sight.faced_now().expect("someone faced");
    let beside = read.other_enemy.expect("the one that attacks, off its body");
    assert_eq!(beside.source, HazardSource::Player);
    assert_eq!(beside.maker, enemy_identity(&state, &data, attacker));
    assert!(beside.hits, "its picture has what it hits with");
    assert_eq!(read.all_hazards().count(), 1, "counted once");
    // Faced itself, it is the body read and nothing else.
    for _ in 0..3 {
        state.players[attacker].position.x = my_x + 50.0;
        state.players[other].position.x = my_x + 120.0;
        state.tick(&data, NOTHING);
    }
    let sight = seat.sees(&state, &data);
    assert_eq!(sight.faced, enemy_identity(&state, &data, attacker));
    let read = sight.faced_now().expect("someone faced");
    assert!(read.attack_area.is_shown());
    assert_eq!(read.all_hazards().count(), 0, "its partner only stands there");
}

/// A helper that fights as a player does, standing nearer than the player that made it, is
/// the one the fight has its enemy facing. The computer is shown it as a body in its maker's
/// place, under its maker's name and marked as standing in: it is never an enemy of its own.
/// Its maker, which attacks meanwhile, is then seen as a hazard, once.
#[test]
fn a_helper_faced_in_its_makers_place_is_a_body_under_its_makers_name() {
    let summons = format!(
        "[Statedef -1]\n\
         [State -1, helper]\ntype = Helper\ntrigger1 = RoundState = 2 && NumHelper(77) = 0\nhelpertype = player\n\
         id = 77\nstateno = 300\npos = 60, 0\npostype = p1\n\
         [State -1, attack]\ntype = ChangeState\ntrigger1 = RoundState = 2 && StateNo = 0\nvalue = 200\n\
         {ATTACK_STATE}\
         [Statedef 300]\ntype = S\nanim = 0\n[State 300, 1]\ntype = Null\ntrigger1 = 0\n"
    );
    let mut fight = Fight::new(STANDS, STANDS);
    fight.first = character_with("", &summons, ACTIONS_WITH_AN_ATTACK);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "the helper is the one faced", |state| {
        state.players[WATCHER]
            .opponent
            .is_some_and(|slot| state.players[slot].helper.is_some())
    });
    let helper = state.players[WATCHER].opponent.unwrap();
    assert_eq!(state.players[WATCHED].state_number(), 200, "its maker attacks");
    let sight = seen(&fight, &state);
    let maker = enemy_identity(&state, &fight.data(), WATCHED);
    let shown: Vec<_> = sight.enemies.iter().flatten().collect();
    assert_eq!(shown.len(), 1, "one enemy, as before the helper came");
    assert_eq!(shown[0].identity, maker, "under its maker's name");
    assert_eq!(sight.faced, maker);
    assert!(shown[0].shown.stands_in, "and marked as standing in");
    assert_eq!(
        shown[0].shown.body.spot.x, state.players[helper].position.x as i32,
        "the body shown is the helper's"
    );
    let hazards: Vec<_> = sight.hazards.iter().flatten().collect();
    assert_eq!(hazards.len(), 1, "its maker, which attacks, and not the helper besides");
    assert_eq!(hazards[0].source, HazardSource::Player);
    assert_eq!(hazards[0].maker, maker);
    assert!(hazards[0].hits);
    // A computer player shown this keeps one record, its maker's.
    let mut seat = ComputerSeat::new(WATCHER, HIGHEST_AI_LEVEL, Policy::Adaptive, SEED);
    let briefs = CharacterBriefs::of_fight(&fight.data());
    seat.hold(&state, &fight.data(), &briefs, true);
    let watched: Vec<_> = seat.player.enemies_watched().collect();
    assert_eq!(watched, [maker]);
}

/// A computer player whose own player lies knocked out while its partner fights on decides
/// nothing and holds nothing: there is nothing its buttons could do.
#[test]
fn a_knocked_out_player_holds_nothing_and_decides_nothing() {
    let plain = || character_with("", STANDS, ACTIONS_WITH_AN_ATTACK);
    let pairs = Pairs::new([plain(), plain(), plain(), plain()]);
    let data = pairs.data();
    let mut state = pairs.start();
    until_fought(&pairs, &mut state);
    let me = roots_of(&state, 0)[0];
    let mut seat = ComputerSeat::new(me, HIGHEST_AI_LEVEL, Policy::Adaptive, SEED);
    let briefs = CharacterBriefs::of_fight(&data);
    for _ in 0..120 {
        seat.hold(&state, &data, &briefs, true);
        state.tick(&data, NOTHING);
    }
    let standing = seat.player.counters;
    assert!(standing.decisions > 0, "standing, it decides");
    // Knocked out, with its partner and both enemies still in the round.
    state.players[me].cells[cell::LIFE] = 0;
    state.players[me].cells[cell::ALIVE] = 0;
    for _ in 0..120 {
        let held = seat.hold(&state, &data, &briefs, true);
        assert_eq!(held, ButtonSet::EMPTY, "it holds nothing");
        state.tick(&data, NOTHING);
        // The round goes on around it.
        state.players[me].cells[cell::ALIVE] = 0;
    }
    let down = seat.player.counters;
    assert_eq!(down.decisions, standing.decisions, "and decides nothing");
    assert!(
        down.outcomes <= standing.outcomes + 1,
        "only what was under way when it fell is summed up"
    );
    // Nobody but a person plays this fight's root players: the fight's own computers, which
    // are none, decide nothing for it either.
    let computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    assert_eq!(computers.decision_ahead(&state, &data, &briefs, me), None);
}

/// What a tick takes off an enemy is told enemy by enemy: the one that was hit is the one
/// said to have lost it, faced or not, and what someone else took off it is said of no one.
#[test]
fn what_an_enemy_loses_is_credited_to_that_enemy_whichever_is_faced() {
    const TAKEN: i32 = 80;
    let plain = || character_with("", STANDS, ACTIONS_WITH_AN_ATTACK);
    let pairs = Pairs::new([plain(), plain(), plain(), plain()]);
    let data = pairs.data();
    let mut state = pairs.start();
    until_fought(&pairs, &mut state);
    let mine = roots_of(&state, 0);
    let (me, partner) = (mine[0], mine[1]);
    let them = roots_of(&state, 1);
    let (near, far) = (them[0], them[1]);
    let mut seat = ComputerSeat::new(me, HIGHEST_AI_LEVEL, Policy::Adaptive, SEED);
    let briefs = CharacterBriefs::of_fight(&data);
    let my_x = state.players[me].position.x;
    for _ in 0..5 {
        state.players[near].position.x = my_x + 50.0;
        state.players[far].position.x = my_x + 120.0;
        seat.hold(&state, &data, &briefs, true);
        state.tick(&data, NOTHING);
    }
    let dealt_to = |state: &FightState, seat: &ComputerSeat, slot: usize| {
        let sight = seat.sees(state, &data);
        assert_eq!(sight.faced, enemy_identity(state, &data, near), "it faces the nearer");
        let name = enemy_identity(state, &data, slot);
        sight.enemy(name).expect("shown").damage_dealt
    };
    assert_eq!(dealt_to(&state, &seat, far), 0);
    // Its own hit lands on the one it isn't facing.
    state.players[far].cells[cell::LIFE] -= TAKEN;
    state.players[far].get_hit.attacker_id = state.players[me].id();
    assert_eq!(
        dealt_to(&state, &seat, far),
        TAKEN,
        "credited to the enemy that was hit"
    );
    assert_eq!(dealt_to(&state, &seat, near), 0, "and not to the one faced");
    // Shown that tick, the next one took nothing more.
    seat.hold(&state, &data, &briefs, true);
    assert_eq!(dealt_to(&state, &seat, far), 0);
    // What its partner takes off an enemy is nobody's doing as far as it is told.
    state.players[near].cells[cell::LIFE] -= TAKEN;
    state.players[near].get_hit.attacker_id = state.players[partner].id();
    assert_eq!(dealt_to(&state, &seat, near), 0, "its partner's hit isn't its own");
    assert_eq!(dealt_to(&state, &seat, far), 0);
}

/// An id no player of `state` has: that of something that hit and has left the fight since,
/// as a helper that ends itself has.
fn an_id_nobody_has(state: &FightState) -> i32 {
    let highest = state.players.in_use().map(|slot| state.players[slot].id()).max();
    highest.unwrap_or(0) + 1000
}

/// What an enemy loses to something that is no longer in the fight can't be told to be the
/// doing of one of two partners: it is said of no one. Fighting alone, nobody else can have
/// sent it, and it is the player's own.
#[test]
fn what_something_that_is_gone_took_is_nobodys_with_a_partner_and_its_own_alone() {
    const TAKEN: i32 = 80;
    let plain = || character_with("", STANDS, ACTIONS_WITH_AN_ATTACK);
    let pairs = Pairs::new([plain(), plain(), plain(), plain()]);
    let data = pairs.data();
    let briefs = CharacterBriefs::of_fight(&data);
    let mut state = pairs.start();
    until_fought(&pairs, &mut state);
    let gone = an_id_nobody_has(&state);
    for me in roots_of(&state, 0) {
        let mut seat = ComputerSeat::new(me, HIGHEST_AI_LEVEL, Policy::Adaptive, SEED);
        seat.hold(&state, &data, &briefs, true);
        let mut hit = state.clone();
        for enemy in roots_of(&state, 1) {
            hit.players[enemy].cells[cell::LIFE] -= TAKEN;
            hit.players[enemy].get_hit.attacker_id = gone;
        }
        let sight = seat.sees(&hit, &data);
        let shown: Vec<_> = sight.enemies.iter().flatten().collect();
        assert_eq!(shown.len(), 2, "both enemies are shown");
        for enemy in shown {
            assert_eq!(enemy.damage_dealt, 0, "credited to neither partner");
        }
        // The same loss with the player itself as the one that hit is its own.
        for enemy in roots_of(&state, 1) {
            hit.players[enemy].get_hit.attacker_id = state.players[me].id();
        }
        let sight = seat.sees(&hit, &data);
        for enemy in sight.enemies.iter().flatten() {
            assert_eq!(enemy.damage_dealt, TAKEN);
        }
    }

    // One against one: whatever is gone was the player's own, as it has always been told.
    let fight = Fight::new(STANDS, STANDS);
    let data = fight.data();
    let mut state = fight.start();
    let mut seat = ComputerSeat::new(WATCHER, HIGHEST_AI_LEVEL, Policy::Adaptive, SEED);
    let briefs = CharacterBriefs::of_fight(&data);
    for _ in 0..5 {
        seat.hold(&state, &data, &briefs, true);
        state.tick(&data, NOTHING);
    }
    seat.hold(&state, &data, &briefs, true);
    state.players[WATCHED].cells[cell::LIFE] -= TAKEN;
    state.players[WATCHED].get_hit.attacker_id = an_id_nobody_has(&state);
    let sight = seat.sees(&state, &data);
    let shown: Vec<_> = sight.enemies.iter().flatten().collect();
    assert_eq!(shown.len(), 1, "one enemy");
    assert_eq!(shown[0].damage_dealt, TAKEN);
}

/// A fight of one computer against two people, on the characters given.
struct AgainstTwoPeople {
    fight: Fight,
    characters: [CharacterData; 3],
}

impl AgainstTwoPeople {
    fn data(&self) -> FightData<'_> {
        let [computer, first, second] = &self.characters;
        let mut alone = RootPlayer::alone_on(0);
        alone.controller = Controller::Computer {
            level: HIGHEST_AI_LEVEL,
        };
        FightData {
            characters: FightCharacters::new([computer, first, second]),
            teams: Teams::new(&[
                alone,
                RootPlayer::alone_on(1),
                RootPlayer::partner_on(1, 2, Controller::Person { input: 1 }),
            ]),
            ..self.fight.data()
        }
    }
}

/// A character with one attack on `button`: another character for each button.
fn striker_on(button: &str) -> CharacterData {
    let commands = format!(
        "[Command]\nname = \"{button}\"\ncommand = {button}\ntime = 1\n[Statedef -1]\n[State -1, strike]\n\
         type = ChangeState\nvalue = 200\ntriggerall = command = \"{button}\"\ntrigger1 = statetype = S && ctrl\n"
    );
    let mut character = character_with(&commands, ATTACK_STATE, ACTIONS_WITH_AN_ATTACK);
    character.catalog_moves(synthetic_fight::GAME_WIDTH);
    character
}

/// Habits of the character with `digest`, seen to go low `lows` times: what an earlier fight
/// could have left.
fn habits_seen(digest: u64, lows: usize) -> OpponentHabits {
    let mut habits = OpponentHabits::of_character(digest);
    let near = TacticalContext::new(true, false, false);
    for _ in 0..lows {
        habits.watch(near, &BodySight::default(), Some(Commitment::Low), false);
    }
    habits
}

/// Two people on two characters: what was learned of each character before is handed to the
/// record of the person who plays it, and what is learned of each in the fight is kept past
/// it, as for one person.
#[test]
fn habits_of_two_people_on_two_characters_are_carried_each_by_its_character() {
    let against = AgainstTwoPeople {
        fight: Fight::new(STANDS, STANDS),
        characters: [striker_on("a"), striker_on("b"), striker_on("c")],
    };
    let data = against.data();
    let digests = [1, 2].map(|character| data.characters.get(character).moves.digest());
    assert_ne!(digests[0], digests[1], "two characters");
    let mut known = HabitsOfPeople::default();
    known.keep(habits_seen(digests[0], 3));
    known.keep(habits_seen(digests[1], 5));
    let mut state = FightState::new(data, Random::new(1), 99);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive).knowing_people_of(data, known);
    let briefs = CharacterBriefs::of_fight(&data);
    state.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
    let people = roots_of(&state, 1);
    let player = &computers.seats()[0].player;
    for (person, (digest, lows)) in people.iter().zip([(digests[0], 3), (digests[1], 5)]) {
        let name = enemy_identity(&state, &data, *person);
        assert_eq!(
            player.habits_of(name),
            Some(habits_seen(digest, lows)),
            "each record starts from what is known of its person's character"
        );
    }
    for _ in 0..PATIENCE {
        state.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
    }
    let kept = computers.habits_of_people();
    for digest in digests {
        let learned = kept.of_character(digest).expect("kept by its character");
        assert_ne!(
            learned,
            OpponentHabits::of_character(digest),
            "with what the fight added"
        );
    }
}

/// Two people on one character: nothing kept by character says which of them it is of. What
/// was known of the character is handed to neither record and is left as it was, nothing
/// learned of either is kept past the fight, and in the fight each has habits of its own.
#[test]
fn habits_of_two_people_on_one_character_are_neither_handed_in_nor_kept_back() {
    let against = AgainstTwoPeople {
        fight: Fight::new(STANDS, STANDS),
        characters: [striker_on("a"), striker_on("b"), striker_on("b")],
    };
    let data = against.data();
    let digest = data.characters.get(1).moves.digest();
    assert_eq!(digest, data.characters.get(2).moves.digest(), "one character");
    let mut known = HabitsOfPeople::default();
    known.keep(habits_seen(digest, 3));
    let mut state = FightState::new(data, Random::new(1), 99);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive).knowing_people_of(data, known);
    let briefs = CharacterBriefs::of_fight(&data);
    state.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
    let people = roots_of(&state, 1);
    let names = [people[0], people[1]].map(|person| enemy_identity(&state, &data, person));
    let player = computers.seats()[0].player;
    for name in names {
        assert_eq!(
            player.habits_of(name),
            Some(OpponentHabits::of_character(digest)),
            "neither starts from what was known of the character"
        );
    }
    // One of the two stays near and the other far, so that what is seen of them differs.
    let me = roots_of(&state, 0)[0];
    for _ in 0..PATIENCE {
        let my_x = state.players[me].position.x;
        state.players[people[1]].position.x = my_x + 150.0;
        state.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
    }
    let player = computers.seats()[0].player;
    let learned = names.map(|name| player.habits_of(name).expect("kept in the fight"));
    assert!(
        learned
            .iter()
            .any(|habits| *habits != OpponentHabits::of_character(digest)),
        "it learned of them in the fight"
    );
    assert_eq!(
        computers.habits_of_people().of_character(digest),
        Some(habits_seen(digest, 3)),
        "what was known before is as it was: nothing of either was put in its place"
    );
}

/// How often the pushing character sends out a helper, in ticks of the fight.
const PUSHER_EVERY: i32 = 15;
/// How fast a helper it sends flies, in game units a tick: across the gap between the two
/// players in a few ticks.
const PUSHER_SPEED: i32 = 8;
/// How long a helper it sends lasts, in ticks: long enough to reach the other player.
const PUSHER_LASTS: i32 = 20;
/// How far ahead of a player in [`ACTIONS_WITH_AN_ATTACK`]'s action 200 another's axis can be
/// for the attack box to reach its body: the box's front, and half the body's width.
const ATTACK_BOX_MEETS_BODY: f64 = 40.0 + 10.0;
/// The state its helpers are in.
const PUSHER_STATE: i32 = 400;
/// What a pushing helper's state holds besides pushing: nothing.
const PUSHES_ONLY: &str = "";
/// A hit definition in a pushing helper's state that never fires: the state can still hit,
/// as its code says, whether or not it ever does.
const HITS_IF_IT_FIRES: &str = "[State 400, hit]\ntype = HitDef\ntrigger1 = 0\nattr = S, NA\ndamage = 30\n";

/// A hit definition in a -1 state that never fires.
const HITS_IN_KEYS_STATE_IF_IT_FIRES: &str =
    "[State -1, hit]\ntype = HitDef\ntrigger1 = 0\nattr = S, NA\ndamage = 30\n";

/// A character that sends out a helper every [`PUSHER_EVERY`] ticks while the round is fought,
/// which flies at its enemy in an attack state with an attack box in its picture and pushes,
/// with `besides` in its state.
fn sends_pushers(besides: &str) -> CharacterData {
    sends_pushers_with("", "", besides)
}

/// [`sends_pushers`], whose helpers are sent with `sent_with` written in their `Helper`, and
/// whose -1 state holds `in_keys_state` besides.
fn sends_pushers_with(sent_with: &str, in_keys_state: &str, besides: &str) -> CharacterData {
    let states = format!(
        "[Statedef -1]\n{in_keys_state}[State -1, send]\ntype = Helper\n\
         trigger1 = RoundState = 2 && GameTime % {PUSHER_EVERY} = 0 && !IsHelper\n{sent_with}\
         id = 40\nstateno = {PUSHER_STATE}\npos = 20, 0\npostype = p1\n\
         [Statedef {PUSHER_STATE}]\ntype = S\nmovetype = A\nanim = 200\nvelset = {PUSHER_SPEED}, 0\nctrl = 0\n\
         [State {PUSHER_STATE}, push]\ntype = PlayerPush\ntrigger1 = 1\nvalue = 1\n\
         [State {PUSHER_STATE}, end]\ntype = DestroySelf\ntrigger1 = Time >= {PUSHER_LASTS}\n{besides}"
    );
    character_with("", &states, ACTIONS_WITH_AN_ATTACK)
}

/// Ticks until a helper of the watched player's is in its pushing state, attacking with an
/// attack box shown, and answers its slot.
fn until_a_pusher_flies(fight: &Fight, state: &mut FightState) -> usize {
    let pusher = |state: &FightState| {
        (state.players.root_count()..state.players.reach()).find(|slot| {
            let player = &state.players[*slot];
            player.in_use && player.helper.is_some() && player.state_number() == PUSHER_STATE && player.time() > 0
        })
    };
    fight.until(state, PATIENCE, "a helper flies", |state| pusher(state).is_some());
    let slot = pusher(state).unwrap();
    assert_eq!(state.players[slot].move_type(), MoveType::Attack, "it attacks");
    slot
}

/// The helpers among what `sight` shows that can hit.
fn helpers_shown(sight: &Sight) -> Vec<mugen_ai::Hazard> {
    sight
        .hazards
        .iter()
        .flatten()
        .filter(|hazard| hazard.source == HazardSource::Helper)
        .copied()
        .collect()
}

/// A helper in an attack state with an attack box in its picture, whose state holds nothing
/// that can hit, only pushes: it is no hazard, as its character's files say it can't hurt.
#[test]
fn a_helper_whose_states_cant_hit_is_no_hazard() {
    let mut fight = Fight::new(STANDS, STANDS);
    fight.first = sends_pushers(PUSHES_ONLY);
    let mut state = fight.start();
    until_a_pusher_flies(&fight, &mut state);
    let sight = seen(&fight, &state);
    assert_eq!(helpers_shown(&sight), [], "it can't hit");
}

/// The same helper, whose state holds a hit definition that hasn't fired, is a hazard that
/// hits: its state can make a hit.
#[test]
fn a_helper_whose_state_holds_a_hit_is_a_hazard_before_the_hit_fires() {
    let mut fight = Fight::new(STANDS, STANDS);
    fight.first = sends_pushers(HITS_IF_IT_FIRES);
    let mut state = fight.start();
    let slot = until_a_pusher_flies(&fight, &mut state);
    assert!(!state.players[slot].attack.active, "its hit hasn't fired");
    let shown = helpers_shown(&seen(&fight, &state));
    assert_eq!(shown.len(), 1, "it is shown");
    assert!(shown[0].hits, "with its attack box");
}

/// What a pushing helper's state holds besides pushing: a change, halfway, into the state
/// `destination` names, which `then` follows.
fn goes_on_to(destination: &str, then: &str) -> String {
    format!(
        "[State {PUSHER_STATE}, on]\ntype = ChangeState\ntrigger1 = Time >= {PUSHER_GOES_ON}\n\
         value = {destination}\n{then}"
    )
}

/// When a helper that goes on from its first state does: before it would end there.
const PUSHER_GOES_ON: i32 = PUSHER_LASTS / 2;
/// A state with a hit definition, which never fires, for a helper to go on to.
const STATE_THAT_HITS: &str = "[Statedef 401]\ntype = S\nmovetype = A\nanim = 200\n\
    [State 401, hit]\ntype = HitDef\ntrigger1 = 0\nattr = S, NA\ndamage = 30\n";
/// An idle state that ends its helper, for a helper to go on to.
const STATE_THAT_ENDS: &str = "[Statedef 402]\ntype = S\nmovetype = I\nanim = 200\n\
    [State 402, end]\ntype = DestroySelf\ntrigger1 = 1\n";

/// Whether the watched player's helper is shown as a hazard on the first tick it is in its
/// first state, with `besides` in that state.
fn shown_winding_up(besides: &str) -> bool {
    let mut fight = Fight::new(STANDS, STANDS);
    fight.first = sends_pushers(besides);
    let mut state = fight.start();
    let slot = until_a_pusher_flies(&fight, &mut state);
    assert!(state.players[slot].time() < PUSHER_GOES_ON, "it hasn't gone on yet");
    !helpers_shown(&seen(&fight, &state)).is_empty()
}

/// A helper winding up for a hit, in an attack state whose code holds nothing that hits but
/// goes on into a state that does, is a hazard from the wind-up on: the screen shows it
/// coming, as it shows a body's.
#[test]
fn a_helper_winding_up_for_a_hit_is_a_hazard_from_the_wind_up_on() {
    assert!(shown_winding_up(&goes_on_to("401", STATE_THAT_HITS)));
}

/// A helper whose state goes on only where nothing hits, an idle state that ends it, or
/// where it goes when hit, is still no hazard.
#[test]
fn a_helper_going_on_only_where_nothing_hits_is_no_hazard() {
    assert!(!shown_winding_up(&goes_on_to("402", STATE_THAT_ENDS)));
    let caught = format!(
        "[State {PUSHER_STATE}, caught]\ntype = HitOverride\ntrigger1 = 1\nattr = SCA, AA\nstateno = 402\n\
         {STATE_THAT_ENDS}"
    );
    assert!(!shown_winding_up(&caught));
}

/// A helper whose state goes on to a state worked out as the fight runs may be on its way to a
/// hit, as far as its files tell: it is a hazard.
#[test]
fn a_helper_going_on_where_the_fight_decides_is_a_hazard() {
    assert!(shown_winding_up(&goes_on_to("402 + var(0)", STATE_THAT_ENDS)));
}

/// What a pushing helper's state holds besides pushing: a `Helper`, which never fires, making
/// a helper that starts in the state `start` names, which `then` defines.
fn makes_a_helper_in(start: &str, then: &str) -> String {
    format!("[State {PUSHER_STATE}, makes]\ntype = Helper\ntrigger1 = 0\nstateno = {start}\n{then}")
}

/// A helper whose state makes another helper that can hit may send out a hit: it is a hazard,
/// whose own attack box, which hits nothing, is shown hitting nothing. One that makes a helper
/// that can't, or makes it where it starts idle and ends, is still none. One winding up for a
/// hit of its own is shown hitting with its box.
#[test]
fn a_helper_making_a_helper_that_can_hit_is_a_hazard_whose_box_hits_nothing() {
    let shown = |besides: &str| {
        let mut fight = Fight::new(STANDS, STANDS);
        fight.first = sends_pushers(besides);
        let mut state = fight.start();
        until_a_pusher_flies(&fight, &mut state);
        helpers_shown(&seen(&fight, &state))
    };
    for sends in [
        makes_a_helper_in("401", STATE_THAT_HITS),
        makes_a_helper_in("402 + var(0)", STATE_THAT_ENDS),
    ] {
        let hazards = shown(&sends);
        assert_eq!(hazards.len(), 1, "{sends}");
        assert!(!hazards[0].hits, "its own box hits nothing");
    }
    assert!(shown(&makes_a_helper_in("402", STATE_THAT_ENDS)).is_empty());
    let winding_up = shown(&goes_on_to("401", STATE_THAT_HITS));
    assert!(
        winding_up.len() == 1 && winding_up[0].hits,
        "its own box is on its way to a hit"
    );
}

/// A helper runs its character's -1 state with `keyctrl`, and only then: a hit there, which
/// hasn't fired, makes the pushing helper that runs it a hazard, and leaves one that doesn't
/// as it was.
#[test]
fn a_helper_can_hit_by_the_negative_states_it_runs() {
    let shown_with = |sent_with: &str| {
        let mut fight = Fight::new(STANDS, STANDS);
        fight.first = sends_pushers_with(sent_with, HITS_IN_KEYS_STATE_IF_IT_FIRES, PUSHES_ONLY);
        let mut state = fight.start();
        until_a_pusher_flies(&fight, &mut state);
        helpers_shown(&seen(&fight, &state)).len()
    };
    assert_eq!(shown_with("keyctrl = 1\n"), 1, "it runs the hit");
    assert_eq!(shown_with(""), 0, "it doesn't");
}

/// A root player in an attack whose state holds nothing that can hit is read as it always
/// was: what its picture hits with is shown on its body.
#[test]
fn a_root_players_attack_is_read_off_its_body_whatever_its_state_holds() {
    let mut fight = Fight::new(STANDS, STANDS);
    fight.first = always_attacking();
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "it attacks", |state| {
        state.players[WATCHED].state_number() == 200
    });
    state.tick(&fight.data(), NOTHING);
    let sight = seen(&fight, &state);
    let read = sight.faced_now().expect("someone faced");
    assert!(read.attack_area.is_shown(), "its attack box is shown");
    assert!(read.all_hazards().all(|hazard| hazard.source != HazardSource::Helper));
}

/// The computer, at its highest level, against a player who keeps sending out helpers that
/// fly at it and can only push: it never guards against them, nor takes them for something
/// coming at it.
#[test]
fn a_computer_doesnt_guard_against_a_helper_that_cant_hit() {
    let mut fight = Fight::new(STANDS, STANDS);
    fight.first = sends_pushers(PUSHES_ONLY);
    let data = FightData {
        teams: Teams::new(&[
            RootPlayer::alone_on(0),
            RootPlayer {
                controller: Controller::Computer {
                    level: HIGHEST_AI_LEVEL,
                },
                ..RootPlayer::alone_on(1)
            },
        ]),
        ..fight.data()
    };
    let mut state = FightState::new(data, Random::new(1), 99);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut decided = 0;
    let mut met = 0;
    for _ in 0..PATIENCE {
        state.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
        if let Some(decision) = computers.decision_ahead(&state, &data, &briefs, WATCHER) {
            decided += 1;
            assert!(
                !decision.picked.plan.action.is_guard(),
                "it guards: {:?}, seeing {:?}",
                decision.picked.plan.action,
                decision.threat
            );
            assert!(
                !matches!(decision.threat, Threat::Incoming { .. } | Threat::UnderWay { .. }),
                "it sees something coming: {:?}",
                decision.threat
            );
        }
        let reach = state.players.reach();
        met += (state.players.root_count()..reach)
            .filter(|slot| {
                let player = &state.players[*slot];
                let gap = state.players[WATCHER].position.x - player.position.x;
                player.in_use && player.helper.is_some() && gap <= ATTACK_BOX_MEETS_BODY
            })
            .count();
    }
    assert!(decided > 0, "it decided");
    assert!(met > 0, "helpers reached it");
}

/// A body that can be hit, an attack whose picture reaches out in front, and a shot.
const ACTIONS_WITH_AN_ATTACK_AND_A_SHOT: &str = "\
[Begin Action 0]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 200]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
Clsn1: 1
 Clsn1[0] = 12, -50, 40, -30
0,0, 0,0, -1
[Begin Action 500]
Clsn1: 1
 Clsn1[0] = -6, -40, 6, -20
0,0, 0,0, -1
";

/// What its body's own hit takes, and what its shot takes.
const STRUCK_FOR: i32 = 40;
const SHOT_FOR: i32 = 25;

/// A character that goes into an attack as the round starts, hits with it at once, pausing both
/// players for `pause` ticks, and fires a shot from it some ticks later, which stands where it
/// is fired, in front, while its player is still in the attack that hit.
fn hitter(pause: i32) -> CharacterData {
    let states = format!(
        "[Statedef -1]\n[State -1, attack]\ntype = ChangeState\ntrigger1 = RoundState = 2 && StateNo = 0\n\
         value = 200\n\
         [Statedef 200]\ntype = S\nmovetype = A\nanim = 200\nctrl = 0\n\
         [State 200, hit]\ntype = HitDef\ntrigger1 = Time = 1\nattr = S, NA\ndamage = {STRUCK_FOR}\n\
         pausetime = {pause}, {pause}\n\
         [State 200, fire]\ntype = Projectile\ntrigger1 = Time = 30\nprojanim = 500\nvelocity = 0, 0\n\
         offset = 30, 0\ndamage = {SHOT_FOR}\nattr = S, NP\n"
    );
    character_with("", &states, ACTIONS_WITH_AN_ATTACK_AND_A_SHOT)
}

/// Its body's own hit is shown landing on the tick the life it took is shown gone, with a
/// pause and without; a shot of its that hits while its player is still in the move that hit,
/// touching, shows no hit of the body landing. The rule a computer keeps its own hit's hold by.
#[test]
fn its_own_hit_is_shown_as_it_lands_and_a_shot_of_its_shows_no_hit_of_the_body() {
    const PAUSES: [i32; 2] = [0, 8];
    for pause in PAUSES {
        let mut fight = Fight::new(STANDS, STANDS);
        fight.second = hitter(pause);
        let data = fight.data();
        let mut state = fight.start();
        let mut seat = ComputerSeat::new(WATCHER, HIGHEST_AI_LEVEL, Policy::Adaptive, SEED);
        let briefs = CharacterBriefs::of_fight(&data);
        let mut seen_hits = Vec::new();
        for _ in 0..PATIENCE {
            // Kept near enough for the attack to reach.
            state.players[WATCHED].position.x = state.players[WATCHER].position.x - 30.0;
            seat.hold(&state, &data, &briefs, true);
            state.tick(&data, NOTHING);
            let sight = seat.sees(&state, &data);
            let dealt: i32 = sight.enemies.iter().flatten().map(|enemy| enemy.damage_dealt).sum();
            if dealt > 0 {
                seen_hits.push((dealt, sight.me.its_hit_landed_now(), sight.me.move_contact));
            }
            if seen_hits.len() == 2 {
                break;
            }
        }
        assert_eq!(
            seen_hits,
            [(STRUCK_FOR, true, true), (SHOT_FOR, false, true)],
            "pausing for {pause}"
        );
    }
}

/// Goes into its attack once it has control, and stays in it: a `HitDef` as the attack starts,
/// and another later in the same state.
const ATTACKS_TWICE: &str = "\
[Statedef -1]
[State -1, attack]
type = ChangeState
trigger1 = RoundState = 2 && StateNo = 0
value = 200
[Statedef 200]
type = S
movetype = A
anim = 200
ctrl = 0
[State 200, hit]
type = HitDef
trigger1 = Time = 1
trigger2 = Time = 30
attr = S, NA
damage = 10
hitflag = MAF
pausetime = 0, 0
ground.velocity = 0
ground.hittime = 10
sparkno = -1
";
/// The time in its state at which [`ATTACKS_TWICE`] fires its `HitDef` again.
const SECOND_HIT_DEF_TIME: i32 = 30;

/// A computer player is shown its own attack as its own: which it is, a new one each time its
/// `HitDef` fires, and whether that one has reached anyone yet.
#[test]
fn its_own_attack_is_told_from_the_last_and_whether_it_has_landed() {
    let fight = Fight {
        second: character_with("", ATTACKS_TWICE, ACTIONS_WITH_AN_ATTACK),
        ..Fight::new(STANDS, STANDS)
    };
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "attacking", |state| {
        state.players[WATCHER].state_number() == 200
    });
    // Close enough for its box, in front of it, to reach the body it faces.
    state.players[WATCHED].position.x = 50.0;
    state.players[WATCHER].position.x = 70.0;
    let before = seen(&fight, &state).own_attack;
    assert!(!before.landed, "no attack yet");

    state.tick(&fight.data(), NOTHING);
    let first = seen(&fight, &state).own_attack;
    assert_ne!(first.serial, before.serial, "its HitDef fired");
    assert!(first.landed, "and reached the body it faces");
    assert_eq!(state.players[WATCHED].get_hit.times_reached, 1);

    // Out of reach of the next.
    state.players[WATCHED].position.x = -50.0;
    // Past the tick its state's time was 30 on, whichever way `time` counts it.
    fight.until(&mut state, PATIENCE, "the second HitDef", |state| {
        state.players[WATCHER].time() > SECOND_HIT_DEF_TIME
    });
    let second = seen(&fight, &state).own_attack;
    assert_ne!(second.serial, first.serial, "another attack");
    assert!(!second.landed, "which has reached no one");
}
