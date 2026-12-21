//! Why a simple loop beats the computer: a study of every decision the computer makes against
//! one of the loops a person finds ([`crate::simple_loops`]).
//!
//! `loop-study` plays the computer against one loop and says, from [`LoopCensus`], what became
//! of each of the loop's attacks and what the computer was doing when one landed. Each of its
//! decisions is laid open ([`WeighedDecision`]): what it picked and expected, where guarding
//! low, guarding standing, the jumps away and waiting stood among what it weighed and at what
//! score, whether defending occurred to it, and how likely it took each commitment of the
//! opponent's to be next. Beside it, what it read of the opponent for now ([`ReadingAhead`]) and
//! what the opponent was really doing then, with the kind of reading it was
//! ([`crate::present_reading`]). A plain action weighed but not shown is found by making a copy
//! of the fight start it, as the planner's audit does.
//!
//! Each time the computer gets up, what it had chosen for getting up and whether it was hit
//! within [`WAKE_UP_TICKS`] of it is counted.
//!
//! It reads the fight and the computer as only a harness may: none of it is in a game.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use mugen_ai::{enemy_identity, Action, ComputerSeats, ReadingAhead, TacticalContext, Threat, WeighedDecision};
use mugen_characters::{MoveCatalog, Stance};
use mugen_fight::{FightData, FightState};
use mugen_input::ButtonSet;

use crate::fight_files::FightFiles;
use crate::loop_census::{BodyOnTick, LoopCensus};
use crate::present_reading::{
    longest_ground_reach, reading_columns, threat_branch, truth_at, ReadingSummary, TrueBody, Truths, READING_COLUMNS,
};
use crate::simple_loops::NamedLoop;
use crate::{scripts_hold, Match, Seat, LONGEST_MATCH};

/// The plain actions whose place among a decision's candidates is looked for.
const PLAIN_LOOKED_FOR: [Action; 5] = [
    Action::GuardLow,
    Action::GuardBack,
    Action::JumpBack,
    Action::JumpUp,
    Action::Wait,
];
const GUARD_LOW_PLACE: usize = 0;
const WAIT_PLACE: usize = 4;
/// How many of the loop's attacks a match has seen when the opponent model is printed.
const REPETITIONS_SHOWN: [u32; 4] = [1, 5, 10, 20];
/// How soon after getting up a hit counts as one it got up into.
pub const WAKE_UP_TICKS: u32 = 30;
/// The share of a commitment that is certain, as [`mugen_ai::CERTAIN`] says.
const CERTAIN: u32 = mugen_ai::CERTAIN;
/// The places of the commitments in a [`mugen_ai::Distribution`]: nothing, a guard, a strike, a
/// low, a jump, something fired, a throw.
const SHARE_PLACES: usize = 7;
const NOTHING_SHARE: usize = 0;
const STRIKE_SHARE: usize = 2;
const LOW_SHARE: usize = 3;
const JUMP_SHARE: usize = 4;

/// The states of `catalog` whose attack must be guarded crouching.
fn low_states_of(catalog: &MoveCatalog) -> Vec<i32> {
    catalog
        .moves()
        .iter()
        .filter_map(|profile| catalog.attack_of(profile).map(|attack| (profile.state, attack)))
        .filter(|(_, attack)| !attack.guarded_by.standing && attack.guarded_by.crouching)
        .map(|(state, _)| state)
        .collect()
}

/// The states of `catalog` of its attacks made on the ground.
fn ground_attack_states_of(catalog: &MoveCatalog) -> Vec<i32> {
    catalog
        .moves()
        .iter()
        .filter(|profile| matches!(profile.stance, Stance::Standing | Stance::Crouching))
        .filter(|profile| catalog.attack_of(profile).is_some())
        .map(|profile| profile.state)
        .collect()
}

/// Where an action stood among what a decision weighed: its place, and its score when it was
/// shown or its expectation when it was found by starting it on a copy.
#[derive(Clone, Copy, Debug)]
struct Placed {
    place: u8,
    value: i32,
    shown: bool,
}

impl Placed {
    fn text(place: Option<Placed>) -> String {
        match place {
            Some(Placed {
                place,
                value,
                shown: true,
            }) => format!("{place}:{value}"),
            Some(Placed { place, value, .. }) => format!("{place}:e{value}"),
            None => "-".to_string(),
        }
    }
}

/// Where `action` stood among what `decision` weighed: its place and score when it was shown,
/// or its place and expectation, found by making a copy of the fight start each candidate past
/// those shown in turn. `None` when it wasn't weighed at all.
#[allow(clippy::too_many_arguments)]
fn place_of(
    action: Action,
    decision: &WeighedDecision,
    state: &FightState,
    computers: &ComputerSeats,
    data: &FightData,
    briefs: &mugen_ai::CharacterBriefs,
    held: [ButtonSet; 2],
    slot: usize,
    copy: &mut (FightState, ComputerSeats),
) -> Option<Placed> {
    if let Some(place) = decision.shown().iter().position(|shown| shown.plan.action == action) {
        return Some(Placed {
            place: place as u8,
            value: decision.shown()[place].score,
            shown: true,
        });
    }
    for place in decision.count..decision.weighed {
        copy.0.clone_from(state);
        copy.1.clone_from(computers);
        copy.1.start_instead(slot, place);
        copy.0.tick_with(data, held, &mut copy.1.lent(briefs));
        let plan = copy.1.player(slot).map(|player| player.plan())?;
        if plan.action == action {
            return Some(Placed {
                place,
                value: plan.expected,
                shown: false,
            });
        }
    }
    None
}

fn percent_of(share: u16) -> u32 {
    share as u32 * 100 / CERTAIN
}

fn threat_name(threat: Threat) -> String {
    match threat {
        Threat::None => "none".to_string(),
        Threat::Incoming { commitment, ticks } => format!("incoming-{commitment:?}-in-{ticks}"),
        Threat::UnderWay { commitment, ticks } => format!("under-way-{commitment:?}-{ticks}"),
        Threat::Open { ticks } => format!("open-{ticks}"),
        Threat::Down { ticks } => format!("down-{ticks}"),
    }
}

/// One decision of the computer, kept until the match is over and the truth of its tick known.
struct StudiedDecision {
    /// The fight's tick it was made on, before it was played, and after.
    tick_before: u32,
    tick: u32,
    /// Its columns of the file of decisions, up to the reading's.
    columns: String,
    reading: Option<ReadingAhead>,
    picked: Action,
    picked_score: i32,
    picked_place: u8,
    best: Action,
    best_score: i32,
    guard_low: Option<Placed>,
    wait: Option<Placed>,
    for_getting_up: bool,
}

/// A hit the loop landed on the computer, kept until the match is over.
struct HitTaken {
    tick: u32,
    attack_state: i32,
    doing: String,
    freed_from: String,
    since_free: Option<u32>,
    gap: i32,
    /// The last decision before it, by its place among the match's.
    last_decision: Option<usize>,
    on_the_ground: bool,
    /// Ticks since the computer last got up, when that was no more than [`WAKE_UP_TICKS`] ago.
    since_rising: Option<u32>,
}

/// Each time the computer got up: what it had chosen for it, and whether it was hit within
/// [`WAKE_UP_TICKS`].
#[derive(Default)]
struct Rises {
    /// By what it had chosen: how many times it got up, how many of those it was hit within
    /// the ticks, and how many hits it took in them.
    by_choice: BTreeMap<String, (u32, u32, u32)>,
}

impl Rises {
    fn total(&self) -> (u32, u32, u32) {
        self.by_choice
            .values()
            .fold((0, 0, 0), |sum, each| (sum.0 + each.0, sum.1 + each.1, sum.2 + each.2))
    }
}

/// Totals over every decision of a study.
#[derive(Default)]
struct DecisionTotals {
    decisions: u32,
    off_guard: u32,
    hesitated: u32,
    picked: BTreeMap<String, u32>,
    guard_low_weighed: u32,
    guard_low_shown: u32,
    guard_low_best: u32,
    guard_low_picked: u32,
    guard_low_gap_summed: i64,
    guard_low_gap_count: u32,
    wake_ups: u32,
    wake_up_picked: BTreeMap<String, u32>,
}

/// What a match of a study keeps as it is played, and makes into lines once it is over.
struct MatchStudy {
    decisions: Vec<StudiedDecision>,
    hits: Vec<HitTaken>,
    /// Lines of the file of decisions other than decisions', by the tick they were of.
    other_lines: Vec<(u32, String)>,
    /// The tick it last got up on, what it had chosen, and how many hits it took since.
    rising: Option<(u32, String, u32)>,
}

/// Plays the computer of `computer` against `named` from each of `seeds`, on both sides, and
/// writes what it found to `out`, and every decision and outcome to `detail`. The match with the
/// computer on each side is of the files `by_slot` has for that side: the same for a character
/// against itself, and the two ways of a pairing for one against another.
pub fn study_computer(
    by_slot: [&FightFiles; 2],
    computer: Seat,
    named: &NamedLoop,
    seeds: &[i32],
    out: &mut String,
    detail: &mut impl std::io::Write,
) {
    let mut census = LoopCensus::default();
    let mut totals = DecisionTotals::default();
    let mut readings = ReadingSummary::default();
    let mut rises = Rises::default();
    let mut truths = Truths::default();
    let mut wins = [0u32; 3];
    let mut life_lead_summed = 0i64;
    let mut rounds = 0u32;
    let mut hit_lines: Vec<String> = Vec::new();
    let mut model_lines: Vec<String> = Vec::new();
    let mut outcome_by_kind: BTreeMap<u8, (u32, i64, i64)> = BTreeMap::new();
    let _ = writeln!(
        detail,
        "#columns\tdecision\tseed\tside\ttick\tbegun\tgap\tmy_state\ttheir_state\tseen_state\tseen_ago\tpicked\tpicked_expected\t\
picked_score\tpicked_place\tweighed\tbest\tbest_score\tguard_low\tguard_back\tjump_back\tjump_up\twait\tnothing\tstrike\tlow\tjump\t\
their_free_in\tthreat\tnear\tafter_their_move\tback_foot\toff_guard\thesitated\tfor_getting_up\thelpless\tlands_at_startup\t\
expected_lows\texpected_strikes\t{READING_COLUMNS}"
    );
    for seed in seeds {
        for computer_slot in 0..2 {
            let loop_slot = 1 - computer_slot;
            let mut seats = [Seat::Loop(named.simple); 2];
            seats[computer_slot] = computer;
            let mut fight = Match::new(by_slot[computer_slot], seats, *seed);
            let data = fight.data;
            let (theirs, mine) = {
                let roots = fight.state.players.roots();
                (
                    &data.characters.get(roots[loop_slot].character).moves,
                    &data.characters.get(roots[computer_slot].character).moves,
                )
            };
            let low_states = low_states_of(theirs);
            let ground_states = ground_attack_states_of(theirs);
            let longest_reach = longest_ground_reach(theirs);
            let mut copy = (fight.state.clone(), fight.computers.clone());
            census.start_match();
            truths.start_match(fight.state.tick);
            let mut study = MatchStudy {
                decisions: Vec::new(),
                hits: Vec::new(),
                other_lines: Vec::new(),
                rising: None,
            };
            let mut shown_repetitions = 0usize;
            let mut round_counted = false;
            for _ in 0..LONGEST_MATCH {
                let held = scripts_hold(&mut fight.scripts, &fight.state, &data);
                let ahead = fight
                    .computers
                    .decision_ahead(&fight.state, &data, &fight.briefs, computer_slot);
                let reading = ahead.as_ref().and_then(|_| {
                    fight
                        .computers
                        .reading_ahead(&fight.state, &data, &fight.briefs, computer_slot)
                });
                let player_before = fight.computers.player(computer_slot).expect("a computer player");
                let (decisions_before, outcomes_before) =
                    (player_before.counters.decisions, player_before.counters.outcomes);
                let kept_before = player_before.kept_for_getting_up();
                let tick_before = fight.state.tick;
                let roots = fight.state.players.roots();
                let bodies_before = [BodyOnTick::of(&roots[0]), BodyOnTick::of(&roots[1])];
                truths.push(tick_before, TrueBody::of(&roots[loop_slot], &roots[computer_slot]));
                // Where each plain action stood, found before the tick, on the fight it decides on.
                let places: Vec<Option<Placed>> = match &ahead {
                    Some(decision) => PLAIN_LOOKED_FOR
                        .iter()
                        .map(|action| {
                            place_of(
                                *action,
                                decision,
                                &fight.state,
                                &fight.computers,
                                &data,
                                &fight.briefs,
                                held,
                                computer_slot,
                                &mut copy,
                            )
                        })
                        .collect(),
                    None => Vec::new(),
                };
                fight
                    .state
                    .tick_with(&data, held, &mut fight.computers.lent(&fight.briefs));
                let roots = fight.state.players.roots();
                let bodies = [BodyOnTick::of(&roots[0]), BodyOnTick::of(&roots[1])];
                let tick = fight.state.tick;
                let landed_before = census.landed.len();
                if fight.state.is_fought() {
                    census.watch(
                        tick,
                        &bodies_before[loop_slot],
                        &bodies[loop_slot],
                        &bodies_before[computer_slot],
                        &bodies[computer_slot],
                        &low_states,
                    );
                }
                let player = fight.computers.player(computer_slot).expect("a computer player");
                let enemy = enemy_identity(&fight.state, &data, loop_slot);
                let rose = fight.state.is_fought()
                    && bodies_before[computer_slot].is_down()
                    && !bodies[computer_slot].is_helpless();
                if rose {
                    let chosen = kept_before
                        .or(player.kept_for_getting_up())
                        .map_or("nothing chosen".to_string(), |action| format!("{action:?}"));
                    study.end_rise(&mut rises);
                    study.rising = Some((tick, chosen, 0));
                }
                // A decision made on this tick.
                if player.counters.decisions != decisions_before {
                    if let Some(decision) = &ahead {
                        let note = player.notes().decision;
                        let gap = (bodies[0].x - bodies[1].x).abs() as i32;
                        let read = player.read_late_of(enemy);
                        let shares = decision.their_shares;
                        let context = decision.context;
                        let lands_at = match note.plan.action {
                            Action::Move(index) => mine
                                .moves()
                                .get(index as usize)
                                .and_then(|profile| mine.attack_of(profile))
                                .map_or("-".to_string(), |attack| {
                                    (tick_before as i32 + attack.startup).to_string()
                                }),
                            _ => "-".to_string(),
                        };
                        let mut columns = format!(
                            "decision\t{seed}\t{computer_slot}\t{tick}\t{}\t{gap}\t{}\t{}\t{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{:?}\t{}",
                            census.begun_this_match,
                            bodies[computer_slot].state,
                            bodies[loop_slot].state,
                            read.map_or(-1, |read| read.body.body.state),
                            read.map_or(-1, |read| read.ticks_ago as i32),
                            decision.picked.plan.action,
                            decision.picked.plan.expected,
                            decision.picked.score,
                            decision.picked_place,
                            decision.weighed,
                            decision.shown().first().map(|best| best.plan.action).unwrap_or_default(),
                            decision.shown().first().map_or(0, |best| best.score),
                        );
                        for place in &places {
                            let _ = write!(columns, "\t{}", Placed::text(*place));
                        }
                        let _ = write!(
                            columns,
                            "\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{lands_at}\t{}\t{}",
                            percent_of(shares[NOTHING_SHARE]),
                            percent_of(shares[STRIKE_SHARE]),
                            percent_of(shares[LOW_SHARE]),
                            percent_of(shares[JUMP_SHARE]),
                            decision.their_free_in,
                            threat_name(decision.threat),
                            context_near(context),
                            context_after(context),
                            context_back_foot(context),
                            note.off_guard as u8,
                            note.hesitated as u8,
                            note.for_getting_up as u8,
                            decision.helpless as u8,
                            stand_ins_of(player, enemy, mugen_ai::Commitment::Low),
                            stand_ins_of(player, enemy, mugen_ai::Commitment::Strike),
                        );
                        totals.decisions += 1;
                        totals.off_guard += note.off_guard as u32;
                        totals.hesitated += note.hesitated as u32;
                        *totals.picked.entry(format!("{:?}", note.plan.action)).or_default() += 1;
                        if let Some(placed) = places[GUARD_LOW_PLACE] {
                            totals.guard_low_weighed += 1;
                            totals.guard_low_shown += placed.shown as u32;
                            totals.guard_low_best += (placed.place == 0) as u32;
                            if placed.shown {
                                let behind = decision.shown()[0].score - placed.value;
                                totals.guard_low_gap_summed += behind as i64;
                                totals.guard_low_gap_count += 1;
                            }
                        }
                        totals.guard_low_picked += (note.plan.action == Action::GuardLow) as u32;
                        if note.for_getting_up {
                            totals.wake_ups += 1;
                            *totals
                                .wake_up_picked
                                .entry(format!("{:?}", note.plan.action))
                                .or_default() += 1;
                        }
                        study.decisions.push(StudiedDecision {
                            tick_before,
                            tick,
                            columns,
                            reading,
                            picked: note.plan.action,
                            picked_score: decision.picked.score,
                            picked_place: decision.picked_place,
                            best: decision
                                .shown()
                                .first()
                                .map(|best| best.plan.action)
                                .unwrap_or_default(),
                            best_score: decision.shown().first().map_or(0, |best| best.score),
                            guard_low: places[GUARD_LOW_PLACE],
                            wait: places[WAIT_PLACE],
                            for_getting_up: note.for_getting_up,
                        });
                        // The opponent model, after so many of the loop's attacks in this match.
                        while shown_repetitions < REPETITIONS_SHOWN.len()
                            && census.begun_this_match >= REPETITIONS_SHOWN[shown_repetitions]
                        {
                            let mut line = format!(
                                "seed {seed} side {computer_slot} after {} attacks (tick {tick}, gap {gap}, context near {} after {} back-foot {}): \
                                 shares used now:",
                                census.begun_this_match,
                                context_near(context),
                                context_after(context),
                                context_back_foot(context),
                            );
                            for share in shares.iter().take(SHARE_PLACES) {
                                let _ = write!(line, " {}", percent_of(*share));
                            }
                            line.push_str("; by context [nothing/strike/low/jump]:");
                            for index in 0..TacticalContext::COUNT {
                                if let Some(each) = player.shares_of(enemy, TacticalContext::from_index(index)) {
                                    let _ = write!(
                                        line,
                                        " c{index} {}/{}/{}/{}",
                                        percent_of(each[NOTHING_SHARE]),
                                        percent_of(each[STRIKE_SHARE]),
                                        percent_of(each[LOW_SHARE]),
                                        percent_of(each[JUMP_SHARE])
                                    );
                                }
                            }
                            model_lines.push(line);
                            shown_repetitions += 1;
                        }
                    }
                }
                if player.counters.outcomes != outcomes_before {
                    let outcome = player.notes().outcome;
                    study.other_lines.push((
                        tick,
                        format!(
                            "outcome\t{seed}\t{computer_slot}\t{tick}\t{}\tkind {}\tcontext {}\texpected {}\tcame_to {}\tdealt {}\ttaken {}",
                            census.begun_this_match,
                            outcome.kind,
                            outcome.context.index(),
                            outcome.expected,
                            outcome.came_to,
                            outcome.dealt,
                            outcome.taken
                        ),
                    ));
                    let entry = outcome_by_kind.entry(outcome.kind).or_default();
                    entry.0 += 1;
                    entry.1 += outcome.expected as i64;
                    entry.2 += outcome.came_to as i64;
                }
                // A hit that landed on this tick.
                if census.landed.len() > landed_before {
                    let landed = census.landed.last().expect("a hit");
                    let since_rising = match &mut study.rising {
                        Some((rose_at, _, hits)) if tick - *rose_at <= WAKE_UP_TICKS => {
                            *hits += 1;
                            Some(tick - *rose_at)
                        }
                        _ => None,
                    };
                    study.hits.push(HitTaken {
                        tick: landed.tick,
                        attack_state: landed.attack_state,
                        doing: landed.doing.clone(),
                        freed_from: format!("{:?}", landed.freed_from),
                        since_free: landed.since_free,
                        gap: landed.gap,
                        last_decision: study.decisions.len().checked_sub(1),
                        on_the_ground: ground_states.contains(&landed.attack_state),
                        since_rising,
                    });
                }
                let decided = fight.state.round.result().is_some();
                if decided && !round_counted {
                    let roots = fight.state.players.roots();
                    let percent =
                        |slot: usize| roots[slot].life().max(0) as i64 * 100 / roots[slot].life_maximum().max(1) as i64;
                    life_lead_summed += percent(computer_slot) - percent(loop_slot);
                    rounds += 1;
                }
                round_counted = decided;
                if fight.state.score.is_over() {
                    break;
                }
            }
            study.end_rise(&mut rises);
            match fight.state.score.winner {
                Some(winner) if winner == computer_slot => wins[0] += 1,
                Some(_) => wins[2] += 1,
                None => wins[1] += 1,
            }
            // The truth of every decision's tick is known now.
            let mut lines: Vec<(u32, String)> = std::mem::take(&mut study.other_lines);
            let mut truths_of = Vec::with_capacity(study.decisions.len());
            for decided in &study.decisions {
                let truth = decided
                    .reading
                    .as_ref()
                    .and_then(|reading| truth_at(&truths, theirs, decided.tick_before, reading));
                if let (Some(reading), Some(truth)) = (&decided.reading, &truth) {
                    readings.add(reading, truth, theirs, longest_reach);
                }
                let reading_text = match &decided.reading {
                    Some(reading) => reading_columns(reading, truth.as_ref(), theirs),
                    None => "-".to_string(),
                };
                lines.push((decided.tick, format!("{}\t{reading_text}", decided.columns)));
                truths_of.push(truth);
            }
            for hit in &study.hits {
                let last = hit
                    .last_decision
                    .map(|place| (&study.decisions[place], &truths_of[place]));
                if let Some((decided, Some(truth))) = last {
                    if let Some(reading) = &decided.reading {
                        readings.add_before_a_hit(reading, truth, theirs, longest_reach, hit.on_the_ground);
                    }
                }
                hit_lines.push(hit_line(*seed, computer_slot, hit, last, theirs));
            }
            lines.sort_by_key(|(tick, _)| *tick);
            for (_, line) in lines {
                let _ = writeln!(detail, "{line}");
            }
            let _ = writeln!(
                detail,
                "match\t{seed}\t{computer_slot}\twinner {:?}",
                fight.state.score.winner
            );
            let _ = detail.flush();
        }
    }
    let (rose, rose_hit, hits_on_rising) = rises.total();
    let hits = census.landed.len() as u32;
    let _ = writeln!(
        out,
        "summary\twins {}\tdraws {}\tlosses {}\thits taken {hits}\trises {rose}\thit within {WAKE_UP_TICKS} of rising {rose_hit}\thits then {hits_on_rising}\tdecisions {}",
        wins[0], wins[1], wins[2], totals.decisions
    );
    let _ = writeln!(
        out,
        "computer W/D/L {}/{}/{}, life lead a round {:+}",
        wins[0],
        wins[1],
        wins[2],
        life_lead_summed / rounds.max(1) as i64
    );
    for line in census.lines() {
        let _ = writeln!(out, "{line}");
    }
    for line in readings.lines() {
        let _ = writeln!(out, "{line}");
    }
    let _ = writeln!(
        out,
        "decisions {}: defending didn't occur to it at {} ({}%), attacking at {}; guarding low weighed at {}, shown at {}, ranked first at {}, picked at {}; \
         where shown, the best scored {} more on average",
        totals.decisions,
        totals.off_guard,
        totals.off_guard * 100 / totals.decisions.max(1),
        totals.hesitated,
        totals.guard_low_weighed,
        totals.guard_low_shown,
        totals.guard_low_best,
        totals.guard_low_picked,
        totals.guard_low_gap_summed / totals.guard_low_gap_count.max(1) as i64,
    );
    let mut picked: Vec<(&String, &u32)> = totals.picked.iter().collect();
    picked.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
    let picked: Vec<String> = picked
        .iter()
        .map(|(action, count)| format!("{action} {count}"))
        .collect();
    let _ = writeln!(out, "picked: {}", picked.join(", "));
    let wake: Vec<String> = totals
        .wake_up_picked
        .iter()
        .map(|(action, count)| format!("{action} {count}"))
        .collect();
    let _ = writeln!(out, "decided for getting up ({}): {}", totals.wake_ups, wake.join(", "));
    let by_choice: Vec<String> = rises
        .by_choice
        .iter()
        .map(|(action, (count, hit, taken))| format!("{action}: hit {hit} of {count} times, {taken} hits"))
        .collect();
    let _ = writeln!(
        out,
        "got up {rose} times, hit within {WAKE_UP_TICKS} ticks {rose_hit} times, {hits_on_rising} hits in all ({} a rise); by what it had chosen as it got up: {}",
        format_per(hits_on_rising, rose),
        by_choice.join("; ")
    );
    let outcomes: Vec<String> = outcome_by_kind
        .iter()
        .map(|(kind, (count, expected, came_to))| {
            format!(
                "kind {kind}: {count} expected {} came to {}",
                expected / *count.max(&1) as i64,
                came_to / *count.max(&1) as i64
            )
        })
        .collect();
    let _ = writeln!(out, "outcomes by kind (mean): {}", outcomes.join("; "));
    let _ = writeln!(out, "opponent model:");
    for line in model_lines {
        let _ = writeln!(out, "    {line}");
    }
    let _ = writeln!(out, "every hit that landed:");
    for line in hit_lines {
        let _ = writeln!(out, "    {line}");
    }
}

/// `count` for each of `of`, to two places.
fn format_per(count: u32, of: u32) -> String {
    format!("{:.2}", count as f64 / of.max(1) as f64)
}

impl MatchStudy {
    /// The rise under way is over: what it came to is counted.
    fn end_rise(&mut self, rises: &mut Rises) {
        if let Some((_, chosen, hits)) = self.rising.take() {
            let entry = rises.by_choice.entry(chosen).or_default();
            entry.0 += 1;
            entry.1 += (hits > 0) as u32;
            entry.2 += hits;
        }
    }
}

/// A line of `hit`, with the last decision before it and the truth of its tick.
fn hit_line(
    seed: i32,
    side: usize,
    hit: &HitTaken,
    last: Option<(&StudiedDecision, &Option<crate::present_reading::TruthAt>)>,
    theirs: &MoveCatalog,
) -> String {
    let mut line = format!(
        "seed {seed} side {side} tick {} hit by {} on {} (freed from {}, {} ticks free{}), gap at its start {}",
        hit.tick,
        hit.attack_state,
        hit.doing,
        hit.freed_from,
        hit.since_free.map_or("-".to_string(), |since| since.to_string()),
        hit.since_rising
            .map_or(String::new(), |since| format!(", {since} after getting up")),
        hit.gap,
    );
    let Some((last, truth)) = last else {
        return line;
    };
    let _ = write!(
        line,
        "; last decision {} ticks before: picked {:?} score {} (place {}), best {:?} {}, guard low {}, wait {}, for getting up {}",
        hit.tick - last.tick,
        last.picked,
        last.picked_score,
        last.picked_place,
        last.best,
        last.best_score,
        Placed::text(last.guard_low),
        Placed::text(last.wait),
        last.for_getting_up,
    );
    if let (Some(reading), Some(truth)) = (&last.reading, truth) {
        let _ = write!(
            line,
            "; read {} ({}), gap {}, free in {}; truly {} {} at {}, gap {}, free in {}; {}",
            crate::present_reading::Doing::read_of(reading.situation.threat).name(),
            threat_branch(reading),
            reading.situation.gap,
            reading.situation.their_free_in,
            truth.doing.name(),
            truth.state,
            truth.time,
            truth.gap,
            truth.free_in.map_or("-".to_string(), |ticks| ticks.to_string()),
            crate::present_reading::kind_of(reading, truth, theirs).name(),
        );
    }
    line
}

/// The moves `player` expects `enemy` to begin `commitment` with, as `state:weight%:reach/nearest@startup`
/// each, or `none` when it worked out none of the kind, or `not-of-them` when what it worked out
/// isn't of that enemy.
fn stand_ins_of(
    player: &mugen_ai::ComputerPlayer,
    enemy: mugen_ai::EnemyIdentity,
    commitment: mugen_ai::Commitment,
) -> String {
    let expected = player.expected_moves();
    if expected.enemy() != Some(enemy) {
        return "not-of-them".to_string();
    }
    let stand_ins: Vec<String> = expected
        .of_kind(commitment)
        .iter()
        .map(|stand_in| {
            let threat = stand_in.threat();
            format!(
                "{}:{}%:{}/{}@{}",
                stand_in.state,
                stand_in.weight as u32 * 100 / mugen_ai::WHOLE_KIND as u32,
                threat.reach,
                threat.nearest,
                threat.startup
            )
        })
        .collect();
    if stand_ins.is_empty() {
        "none".to_string()
    } else {
        stand_ins.join(",")
    }
}

/// The three things a tactical context tells, as the bits of its place say them
/// ([`TacticalContext::index`]): near, just after the opponent's move, on the back foot.
const NEAR_BIT: usize = 1;
const AFTER_THEIR_MOVE_BIT: usize = 2;
const BACK_FOOT_BIT: usize = 4;

fn context_near(context: TacticalContext) -> u8 {
    (context.index() & NEAR_BIT != 0) as u8
}

fn context_after(context: TacticalContext) -> u8 {
    (context.index() & AFTER_THEIR_MOVE_BIT != 0) as u8
}

fn context_back_foot(context: TacticalContext) -> u8 {
    (context.index() & BACK_FOOT_BIT != 0) as u8
}
