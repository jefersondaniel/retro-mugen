//! Which moves a computer player expects its opponent to begin each kind of attack with: the
//! catalog's, in groups, before anything is seen; what was seen, as itself, with a share left
//! for what wasn't; and the power bar read. The character is written here.

#[path = "../../mugen-fight/tests/support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_ai::{
    CharacterBrief, Commitment, CommitmentsSeen, CommittedMove, EnemyIdentity, ExpectedInputs, ExpectedMoves, MoveKey,
    MoveSource, ReachSeen, Sighting, StandIn, WatchedMoves, WatchedOf, BEYOND_THE_BAR_PARTS, NO_ACTION_SHOWN,
    PRIOR_COMMITMENTS, WHOLE_KIND,
};
use mugen_characters::{CharacterData, MoveCatalog};

use synthetic_fight::{character_with, GAME_WIDTH};

/// Two light attacks, a heavy special, a special that has to be guarded crouching, a special
/// that fires, a super that fires and takes two levels of power, one that takes more than the
/// bar holds, and an attack made in the air.
const JAB: i32 = 200;
const KICK: i32 = 210;
const HEAVY: i32 = 220;
const SWEEP: i32 = 230;
const SHOT: i32 = 1000;
const SUPER: i32 = 3000;
const BEYOND: i32 = 3100;
const AIR_KICK: i32 = 600;
/// What the super takes, what the one beyond takes, and what the bar holds.
const SUPER_POWER: i32 = 2000;
const BEYOND_POWER: i32 = 4000;
const MOST_POWER: u16 = 3000;

/// Each move: its command's name and button, its state, the power it takes, and where it is
/// made from. The air kick is made in the air, the rest standing free.
const MOVES: [(&str, &str, i32, i32, &str); 8] = [
    ("jab", "x", JAB, 0, "S"),
    ("kick", "y", KICK, 0, "S"),
    ("heavy", "z", HEAVY, 0, "S"),
    ("sweep", "a", SWEEP, 0, "S"),
    ("shot", "b", SHOT, 0, "S"),
    ("super", "c", SUPER, SUPER_POWER, "S"),
    ("beyond", "s", BEYOND, BEYOND_POWER, "S"),
    ("airkick", "x", AIR_KICK, 0, "A"),
];

/// The commands and entries, the super's triggers asking `super_asks` of power.
fn commands(super_asks: i32) -> String {
    let mut text = String::new();
    for (name, button, ..) in MOVES {
        text.push_str(&format!("[Command]\nname = \"{name}\"\ncommand = {button}\ntime = 1\n"));
    }
    text.push_str("[Statedef -1]\n");
    for (name, _, state, power, stance) in MOVES {
        let power = if state == SUPER { super_asks } else { power };
        text.push_str(&format!(
            "[State -1, {name}]\ntype = ChangeState\nvalue = {state}\ntriggerall = command = \"{name}\"\n\
             triggerall = power >= {power}\ntrigger1 = statetype = {stance}\ntrigger1 = ctrl\n"
        ));
    }
    text
}

/// An attack in `state`, hitting for `damage` from the tick its action shows a box, guarded as
/// `guard` says, over when its action is.
fn strike(state: i32, damage: i32, attribute: &str, guard: &str, state_type: &str) -> String {
    format!(
        "[Statedef {state}]\ntype = {state_type}\nmovetype = A\nphysics = N\nctrl = 0\nanim = {state}\n\
         [State {state}, hit]\ntype = HitDef\ntrigger1 = Time = 0\nattr = {attribute}\ndamage = {damage}\n\
         guardflag = {guard}\npausetime = 0,0\nground.hittime = 5\n\
         [State {state}, end]\ntype = ChangeState\ntrigger1 = AnimTime = 0\nvalue = 0\nctrl = 1\n"
    )
}

/// Something fired out of `state`, taking `power`.
fn shot(state: i32, damage: i32, power: i32, attribute: &str) -> String {
    format!(
        "[Statedef {state}]\ntype = S\nmovetype = A\nphysics = S\nctrl = 0\nanim = 0\npoweradd = {cost}\n\
         [State {state}, shot]\ntype = Projectile\ntrigger1 = Time = 2\nprojanim = 500\nvelocity = 6, 0\n\
         damage = {damage}\nguardflag = MA\nattr = {attribute}\n\
         [State {state}, end]\ntype = ChangeState\ntrigger1 = Time = 30\nvalue = 0\nctrl = 1\n",
        cost = -power
    )
}

/// An action showing a box `reach` forward from its fourth tick to its seventh.
fn action(number: i32, reach: i32) -> String {
    format!(
        "[Begin Action {number}]\nClsn2: 1\n Clsn2[0] = -10, -60, 10, 0\n0,0, 0,0, 3\n\
         Clsn1: 1\n Clsn1[0] = 10, -40, {reach}, -30\nClsn2: 1\n Clsn2[0] = -10, -60, 10, 0\n0,0, 0,0, 4\n\
         Clsn2: 1\n Clsn2[0] = -10, -60, 10, 0\n0,0, 0,0, 6\n"
    )
}

fn fighter() -> CharacterData {
    fighter_asking(SUPER_POWER)
}

/// The fighter, its super's triggers asking `super_asks` of power: its state takes two levels
/// all the same.
fn fighter_asking(super_asks: i32) -> CharacterData {
    let states = [
        strike(JAB, 20, "S, NA", "MA", "S"),
        strike(KICK, 25, "S, NA", "MA", "S"),
        strike(HEAVY, 150, "S, SA", "MA", "S"),
        strike(SWEEP, 60, "C, SA", "L", "S"),
        shot(SHOT, 70, 0, "S, SP"),
        shot(SUPER, 300, SUPER_POWER, "S, HP"),
        shot(BEYOND, 500, BEYOND_POWER, "S, HP"),
        strike(AIR_KICK, 30, "A, NA", "HA", "A"),
    ]
    .concat();
    let actions = [
        synthetic_fight::ACTIONS.to_string(),
        action(JAB, 40),
        action(KICK, 55),
        action(HEAVY, 70),
        action(SWEEP, 60),
        action(AIR_KICK, 45),
    ]
    .concat();
    let mut character = character_with(&commands(super_asks), &states, &actions);
    character.catalog_moves(GAME_WIDTH);
    character
}

const ENEMY: EnemyIdentity = EnemyIdentity::new(2, 0);

fn inputs<'a>(catalog: &'a MoveCatalog, ring: &'a CommitmentsSeen, power: u16) -> ExpectedInputs<'a> {
    ExpectedInputs {
        enemy: ENEMY,
        catalog,
        committed: ring,
        watched: WatchedOf {
            moves: None,
            under_way: None,
            sightings_needed: 1,
            my_life_maximum: 1000,
        },
        aloft: false,
        power,
        most_power: MOST_POWER,
    }
}

fn committed(state: i32, kind: Commitment, power: u16) -> CommittedMove {
    CommittedMove {
        identity: MoveKey::of_body(state, state),
        kind,
        in_the_air: false,
        power,
    }
}

fn ring_of(moves: &[(i32, Commitment)], power: u16) -> CommitmentsSeen {
    let mut ring = CommitmentsSeen::default();
    for (state, kind) in moves {
        ring.note(committed(*state, *kind, power));
    }
    ring
}

/// A ring of `moves`, each made with its own power on the bar, the first oldest.
fn ring_with(moves: &[(i32, Commitment, u16)]) -> CommitmentsSeen {
    let mut ring = CommitmentsSeen::default();
    for (state, kind, power) in moves {
        ring.note(committed(*state, *kind, *power));
    }
    ring
}

fn weight_of(stand_ins: &[StandIn], state: i32) -> i32 {
    stand_ins
        .iter()
        .filter(|stand_in| stand_in.state == state)
        .map(|stand_in| stand_in.weight as i32)
        .sum()
}

fn total(stand_ins: &[StandIn]) -> i32 {
    stand_ins.iter().map(|stand_in| stand_in.weight as i32).sum()
}

#[test]
fn a_move_is_filed_by_what_it_is_in_both_briefs() {
    let character = fighter();
    let brief = CharacterBrief::of(&character.moves);
    let states =
        |threats: &mugen_ai::ThreatMoves| threats.known().iter().map(|threat| threat.state).collect::<Vec<_>>();
    // The super fires: it is something fired, whatever its files call it.
    assert!(!states(&brief.strike).contains(&SUPER), "{:?}", states(&brief.strike));
    assert!(brief.can[Commitment::Ranged.index()]);
    // The special guarded only crouching is low.
    assert!(states(&brief.low).contains(&SWEEP), "{:?}", states(&brief.low));
}

#[test]
fn with_nothing_seen_every_kind_is_its_catalog_and_adds_up_to_the_whole() {
    let character = fighter();
    let ring = CommitmentsSeen::default();
    let expected = ExpectedMoves::work_out(&inputs(&character.moves, &ring, MOST_POWER));
    for kind in [
        Commitment::Strike,
        Commitment::Low,
        Commitment::Ranged,
        Commitment::Jump,
    ] {
        let stand_ins = expected.of_kind(kind);
        assert!(!stand_ins.is_empty(), "{kind:?}");
        assert_eq!(total(stand_ins), WHOLE_KIND, "{kind:?}");
    }
    let strikes: Vec<i32> = expected
        .of_kind(Commitment::Strike)
        .iter()
        .map(|stand_in| stand_in.state)
        .collect();
    assert!(
        strikes.iter().all(|state| [JAB, KICK, HEAVY].contains(state)),
        "{strikes:?}"
    );
    // The heavy special is unlike the light attacks: it stands for itself.
    assert!(strikes.contains(&HEAVY), "{strikes:?}");
    assert_eq!(expected.of_kind(Commitment::Jump)[0].state, AIR_KICK);
    // No throw, nothing seen of one: none.
    assert!(expected.of_kind(Commitment::Throw).is_empty());
}

#[test]
fn what_was_seen_leaves_a_share_for_what_was_not_by_how_much_was_seen_once() {
    let character = fighter();
    let catalog = &character.moves;
    // Eight commitments of two moves: a tenth for what wasn't seen.
    let mut moves = Vec::new();
    for _ in 0..4 {
        moves.extend([(JAB, Commitment::Strike), (KICK, Commitment::Strike)]);
    }
    let ring = ring_of(&moves, 0);
    let expected = ExpectedMoves::work_out(&inputs(catalog, &ring, 0));
    let strikes = expected.of_kind(Commitment::Strike);
    assert_eq!(total(strikes), WHOLE_KIND);
    let seen = weight_of(strikes, JAB) + weight_of(strikes, KICK);
    let unseen = WHOLE_KIND - seen;
    assert!((unseen - WHOLE_KIND / 10).abs() <= 2, "{unseen} of {WHOLE_KIND}");
    // The heavy special, never seen, is still there, as itself.
    assert!(weight_of(strikes, HEAVY) > 0);

    // A move seen once raises the share left: two in eleven.
    moves.push((HEAVY, Commitment::Strike));
    let ring = ring_of(&moves, 0);
    let again = ExpectedMoves::work_out(&inputs(catalog, &ring, 0));
    assert!(
        !expected.is_of(&inputs(catalog, &ring, 0)),
        "a new commitment is worked out again"
    );
    let strikes = again.of_kind(Commitment::Strike);
    let unseen = WHOLE_KIND - weight_of(strikes, JAB) - weight_of(strikes, KICK) - weight_of(strikes, HEAVY);
    let heavy = weight_of(strikes, HEAVY);
    // The first heavy special seen is in what was seen at once.
    assert!(heavy > 0, "{strikes:?}");
    let left = (WHOLE_KIND as i64 * 2 / 11) as i32;
    assert!(
        heavy + unseen >= left - 2,
        "the heavy special and what is still unseen: {heavy} + {unseen}"
    );

    // One commitment, seen once: the move seen keeps a third, never nothing.
    let once = ring_of(&[(KICK, Commitment::Strike)], 0);
    let after_one = ExpectedMoves::work_out(&inputs(catalog, &once, 0));
    let kick = weight_of(after_one.of_kind(Commitment::Strike), KICK);
    assert!(kick >= WHOLE_KIND / 3 - 2, "{kick} of {WHOLE_KIND}");

    // What was done on the ground says nothing of what is made in the air.
    let nothing = CommitmentsSeen::default();
    let before = ExpectedMoves::work_out(&inputs(catalog, &nothing, 0));
    assert_eq!(again.of_kind(Commitment::Jump), before.of_kind(Commitment::Jump));
}

#[test]
fn the_power_bar_is_read() {
    let character = fighter();
    let catalog = &character.moves;
    let nothing = CommitmentsSeen::default();
    let ranged = |power: u16| {
        let expected = ExpectedMoves::work_out(&inputs(catalog, &nothing, power));
        let stand_ins = expected.of_kind(Commitment::Ranged).to_vec();
        stand_ins
    };
    // With an empty bar the super is proven out of reach and weighs a part of what the shot
    // does; the one that takes more than the bar holds is out at any power.
    let empty = ranged(0);
    let parts = BEYOND_THE_BAR_PARTS;
    assert!(
        (weight_of(&empty, SUPER) - WHOLE_KIND / (parts + 1)).abs() <= 2,
        "{empty:?}"
    );
    assert_eq!(weight_of(&empty, BEYOND), 0);
    // With its two levels on the bar it is as likely as the shot.
    let paid = ranged(SUPER_POWER as u16);
    assert!((weight_of(&paid, SUPER) - WHOLE_KIND / 2).abs() <= 2, "{paid:?}");
    assert_eq!(weight_of(&paid, BEYOND), 0);
    assert_eq!(weight_of(&ranged(MOST_POWER), BEYOND), 0);

    // Shots fired with little power say nothing of the super once the bar has two levels: it
    // weighs what it would with nothing seen, and the shots still the rest.
    let low_power = ring_of(&[(SHOT, Commitment::Ranged); 8], 300);
    let expected = ExpectedMoves::work_out(&inputs(catalog, &low_power, SUPER_POWER as u16));
    let ranged_now = expected.of_kind(Commitment::Ranged);
    assert!(weight_of(ranged_now, SUPER) >= WHOLE_KIND / 3 - 2, "{ranged_now:?}");
    assert!(
        weight_of(ranged_now, SHOT) > weight_of(ranged_now, SUPER),
        "{ranged_now:?}"
    );
    // While at the power they were fired with, they leave the super a ninth at the most.
    let expected = ExpectedMoves::work_out(&inputs(catalog, &low_power, 300));
    assert!(weight_of(expected.of_kind(Commitment::Ranged), SUPER) <= WHOLE_KIND / 9 + 2);
}

/// What a move's state takes once entered isn't what it asks to be entered: a fight enters it
/// with less, and empties the bar. Only what its triggers ask can prove it out of reach.
#[test]
fn a_move_whose_state_takes_power_its_triggers_dont_ask_is_not_out_of_reach_with_an_empty_bar() {
    let character = fighter_asking(0);
    let catalog = &character.moves;
    let nothing = CommitmentsSeen::default();
    let expected = ExpectedMoves::work_out(&inputs(catalog, &nothing, 0));
    let empty = expected.of_kind(Commitment::Ranged);
    // As likely as the shot, with nothing on the bar.
    assert!((weight_of(empty, SUPER) - WHOLE_KIND / 2).abs() <= 2, "{empty:?}");
}

#[test]
fn a_super_that_cannot_be_paid_for_is_no_strike_after_only_light_attacks() {
    let character = fighter();
    let catalog = &character.moves;
    let mut moves = Vec::new();
    for _ in 0..6 {
        moves.extend([(JAB, Commitment::Strike), (KICK, Commitment::Strike)]);
    }
    let ring = ring_of(&moves, 0);
    let expected = ExpectedMoves::work_out(&inputs(catalog, &ring, 900));
    let strikes = expected.of_kind(Commitment::Strike);
    assert!(strikes.iter().all(|stand_in| stand_in.state != SUPER));
    // What the light attacks are expected to be is most of the strikes.
    assert!(weight_of(strikes, JAB) + weight_of(strikes, KICK) > WHOLE_KIND * 9 / 10);
    // Among what is fired the super is a reduced part.
    let ranged = expected.of_kind(Commitment::Ranged);
    assert!(weight_of(ranged, SUPER) < WHOLE_KIND / 4, "{ranged:?}");
}

#[test]
fn what_is_worked_out_stays_until_something_it_goes_by_changes() {
    let character = fighter();
    let catalog = &character.moves;
    let ring = ring_of(&[(JAB, Commitment::Strike)], 0);
    let expected = ExpectedMoves::work_out(&inputs(catalog, &ring, 100));
    assert!(expected.is_of(&inputs(catalog, &ring, 100)));
    // The bar rising within what proves nothing new.
    assert!(expected.is_of(&inputs(catalog, &ring, 900)));
    // Up to a level, or to what the super takes.
    assert!(!expected.is_of(&inputs(catalog, &ring, 1000)));
    assert!(!expected.is_of(&inputs(catalog, &ring, SUPER_POWER as u16)));
    let aloft = ExpectedInputs {
        aloft: true,
        ..inputs(catalog, &ring, 100)
    };
    assert!(!expected.is_of(&aloft));
}

#[test]
fn shots_fired_with_little_power_keep_their_weight_when_the_bar_passes_a_level() {
    let character = fighter();
    let catalog = &character.moves;
    let ring = ring_of(&[(SHOT, Commitment::Ranged); 15], 300);
    let at_their_power = ExpectedMoves::work_out(&inputs(catalog, &ring, 300));
    // A level up, the super still out of reach: nothing the bar pays for is new, and what
    // the shots said stands as it was.
    let a_level_up = ExpectedMoves::work_out(&inputs(catalog, &ring, 1000));
    let ranged = a_level_up.of_kind(Commitment::Ranged);
    assert_eq!(ranged, at_their_power.of_kind(Commitment::Ranged));
    assert!(weight_of(ranged, SHOT) > WHOLE_KIND * 3 / 4, "{ranged:?}");
    assert_eq!(total(ranged), WHOLE_KIND);
}

#[test]
fn a_super_the_bar_newly_pays_for_weighs_what_it_would_with_nothing_seen_before_and_after_it_is_seen() {
    let character = fighter();
    let catalog = &character.moves;
    let mut moves = vec![(SHOT, Commitment::Ranged, 300); 15];
    let ring = ring_with(&moves);
    let bar = SUPER_POWER as u16;
    let unseen = ExpectedMoves::work_out(&inputs(catalog, &ring, bar));
    let ranged = unseen.of_kind(Commitment::Ranged);
    // Three moves fired in the catalog: a third, with the bar paying for it whole.
    let before = weight_of(ranged, SUPER);
    assert!(before >= WHOLE_KIND / 3 - 2, "{ranged:?}");
    assert_eq!(total(ranged), WHOLE_KIND);
    // Seen once with the power for it, it weighs no less.
    moves.push((SUPER, Commitment::Ranged, bar));
    let ring = ring_with(&moves);
    let seen = ExpectedMoves::work_out(&inputs(catalog, &ring, bar));
    let ranged = seen.of_kind(Commitment::Ranged);
    assert!(weight_of(ranged, SUPER) >= before, "{before} then {ranged:?}");
    assert_eq!(total(ranged), WHOLE_KIND);
}

#[test]
fn what_is_seen_with_the_power_replaces_the_prior_at_the_rate_the_prior_counts_for() {
    let character = fighter();
    let catalog = &character.moves;
    let bar = SUPER_POWER as u16;
    let mut moves = vec![(SHOT, Commitment::Ranged, 300); 15];
    let mut last = 0;
    let mut weights = Vec::new();
    for supers in [0, PRIOR_COMMITMENTS, 4 * PRIOR_COMMITMENTS] {
        while (moves.len() as i64) < 15 + supers {
            moves.push((SUPER, Commitment::Ranged, bar));
        }
        let expected = ExpectedMoves::work_out(&inputs(catalog, &ring_with(&moves), bar));
        let ranged = expected.of_kind(Commitment::Ranged);
        assert_eq!(total(ranged), WHOLE_KIND);
        let super_weight = weight_of(ranged, SUPER);
        assert!(super_weight > last, "{supers} seen: {ranged:?}");
        last = super_weight;
        weights.push((super_weight, weight_of(ranged, SHOT)));
    }
    // As many seen with the power as the prior counts for: halfway from the prior to the
    // super being all that is fired, near enough for what the rest weighs.
    let (prior, _) = weights[0];
    let (halfway, _) = weights[1];
    assert!(halfway > prior + (WHOLE_KIND - prior) / 4, "{weights:?}");
    // Many: what was seen with the power is most of it.
    let (super_weight, shot_weight) = weights[2];
    assert!(super_weight > shot_weight * 2, "{weights:?}");
}

#[test]
fn a_move_seen_with_more_power_than_the_late_bar_shows_keeps_a_reduced_weight() {
    let character = fighter();
    let catalog = &character.moves;
    let ring = ring_with(&[(SUPER, Commitment::Ranged, SUPER_POWER as u16); 8]);
    let paid = ExpectedMoves::work_out(&inputs(catalog, &ring, SUPER_POWER as u16));
    // The bar seen late shows less than it takes: it may have filled since.
    let late = ExpectedMoves::work_out(&inputs(catalog, &ring, 300));
    let (paid, late) = (paid.of_kind(Commitment::Ranged), late.of_kind(Commitment::Ranged));
    assert!(weight_of(late, SUPER) > 0, "{late:?}");
    assert!(
        weight_of(late, SUPER) < weight_of(paid, SUPER),
        "{late:?} against {paid:?}"
    );
    assert!(weight_of(late, SUPER) < WHOLE_KIND, "never certain");
    assert_eq!(total(late), WHOLE_KIND);
}

/// Something that flies, of a helper with no move of its own, seen made with `power` on the bar
/// `times` times: nothing its catalog has reads it.
fn helper_ring(power: u16, times: usize) -> CommitmentsSeen {
    let mut ring = CommitmentsSeen::default();
    for _ in 0..times {
        ring.note(CommittedMove {
            identity: helper(),
            kind: Commitment::Ranged,
            in_the_air: false,
            power,
        });
    }
    ring
}

const HELPER_ACTION: i32 = 6081;

fn helper() -> MoveKey {
    MoveKey::of_flying(MoveSource::Helper, MoveKey::NO_STATE, HELPER_ACTION)
}

/// What stands for the helper: the stand-in that is none of the catalog's moves.
fn helper_stand_in(stand_ins: &[StandIn]) -> StandIn {
    *stand_ins
        .iter()
        .find(|stand_in| ![SHOT, SUPER, BEYOND].contains(&stand_in.state))
        .expect("a stand-in for the helper")
}

#[test]
fn something_made_with_little_power_is_never_stood_for_by_a_move_that_needs_more() {
    let character = fighter();
    let catalog = &character.moves;
    // Made with a few hundred on the bar, then the bar filled: still only what a few hundred
    // pays for stands for it, the shot and never the super.
    let ring = helper_ring(300, 6);
    let expected = ExpectedMoves::work_out(&inputs(catalog, &ring, MOST_POWER));
    let ranged = expected.of_kind(Commitment::Ranged);
    let helper = helper_stand_in(ranged).threat();
    let shot = threat_of_state(ranged, SHOT);
    assert_eq!(helper.damage, shot.damage, "{ranged:?}");
    assert_eq!(helper.reach, shot.reach, "{ranged:?}");
}

#[test]
fn a_helper_seen_that_never_hit_is_priced_by_what_was_seen_and_by_what_its_power_paid_for() {
    let character = fighter();
    let catalog = &character.moves;
    let ring = helper_ring(300, 6);
    // Seen three times coming out near and slow, never once hitting.
    let mut table = WatchedMoves::default();
    for seen_at in 1..=3 {
        table.record(&Sighting {
            key: helper(),
            then_action: NO_ACTION_SHOWN,
            seen_at,
            startup: Some(20),
            reach: Some(ReachSeen {
                forward: 78,
                top: -80,
                bottom: 0,
            }),
            length: Some(20),
            speed: Some(mugen_ai::SpeedSeen { forward: 4, down: 0 }),
            ..Sighting::default()
        });
    }
    let watched = ExpectedInputs {
        watched: WatchedOf {
            moves: Some(&table),
            under_way: None,
            sightings_needed: 1,
            my_life_maximum: 1000,
        },
        ..inputs(catalog, &ring, MOST_POWER)
    };
    let expected = ExpectedMoves::work_out(&watched);
    let ranged = expected.of_kind(Commitment::Ranged);
    let helper = helper_stand_in(ranged).threat();
    // What was seen of it first: where it came out, how fast and how long it stayed.
    assert_eq!(helper.reach, 78, "{ranged:?}");
    assert_eq!(helper.speed, 4);
    assert_eq!(helper.active, 20);
    // What it takes was never seen: what the power it was made with pays for, not the super.
    let (shot, super_move) = (threat_of_state(ranged, SHOT), super_threat(catalog));
    assert_eq!(helper.damage, shot.damage, "{ranged:?}");
    assert!(helper.damage < super_move.damage);
}

fn threat_of_state(stand_ins: &[StandIn], state: i32) -> mugen_ai::ThreatMove {
    stand_ins
        .iter()
        .find(|stand_in| stand_in.state == state)
        .unwrap_or_else(|| panic!("{state} stands in: {stand_ins:?}"))
        .threat()
}

fn super_threat(catalog: &MoveCatalog) -> mugen_ai::ThreatMove {
    let nothing = CommitmentsSeen::default();
    let expected = ExpectedMoves::work_out(&inputs(catalog, &nothing, MOST_POWER));
    threat_of_state(expected.of_kind(Commitment::Ranged), SUPER)
}
