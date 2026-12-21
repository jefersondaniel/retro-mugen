//! The audit of a computer player's planner: what its candidates were expected to be worth,
//! against what each came to when a copy of the fight carried it out.
//!
//! At one decision in so many, the fight is copied, and for each of the best candidates the
//! copy's computer player is made to start that candidate. The copy is then played on for a
//! while with both sides' real controllers: the computer goes on by its own policy, and its
//! opponent is its script, copied with the fight, or its own computer player. What happened is
//! summed up the way a computer player sums up an action ([`OutcomeParts`]), in the planner's
//! score, and held against what the planner expected.
//!
//! One played-out copy is one draw of what could follow, not a mean: the tables say how far
//! off the planner is on average, and regret, the best candidate's outcome less the picked
//! one's, is read too high by as much as the best of several draws is lucky.
//!
//! The instrument checks itself as it goes. A decision read ahead of a tick has to be the one
//! the tick makes; and a copy left alone and played on has to come to the very fight the real
//! one comes to, which is also what a rollback counts on. What differed first, when one
//! didn't, is counted by name.
//!
//! With `AUDIT_ALTERNATIVES` set, each sampled decision is also played out against the plain
//! alternatives the planner ranked low or that its level's willingness left out, found among
//! every candidate it weighed: waiting, both guards, walking forward, jumping forward, and its
//! best attack. Each candidate's play-out is then looked at for [`LATE_TICKS`] more ticks, for
//! damage that lands only after it: how much of what a candidate leads to the play-out is too
//! short to see. One line of columns is printed for each, for a program to put in tables by
//! situation and by the kind of action.
//!
//! This runs on a desktop, from the example. Nothing of it is in a game.

use std::collections::BTreeMap;

use mugen_ai::{
    Action, CharacterBriefs, ComputerSeats, OutcomeParts, Plan, Threat, WeighedCandidate, WeighedDecision,
    MOST_WEIGHED_SHOWN, WHOLE_LIFE,
};
use mugen_characters::AttackKind;
use mugen_expressions::{cell, MoveType};
use mugen_fight::{FightData, FightState, Player};
use mugen_input::ButtonSet;

use crate::audit_tables::{kind_of, most_possible_worth, preparation_of, AuditTables, Row};
use crate::fight_difference::first_difference;
use crate::{scripts_hold, Match, Scripts, LONGEST_MATCH};

/// How long each candidate is played out for: as far as the hardest level looks ahead.
pub const PLAYED_OUT_TICKS: usize = 48;

/// How many ticks after a play-out are looked at for damage that lands only then.
pub const LATE_TICKS: usize = 30;

/// The plain alternatives each sampled decision is played out against, with
/// `AUDIT_ALTERNATIVES` set, besides its best attack.
const PLAIN_ALTERNATIVES: [Action; 5] = [
    Action::Wait,
    Action::GuardBack,
    Action::GuardLow,
    Action::WalkForward,
    Action::JumpForward,
];

/// The columns of the line printed for each candidate played out, with `AUDIT_ALTERNATIVES` set.
const ALTERNATIVE_COLUMNS: &str = "#columns\talternative\ttitle\tmatch\ttick\tplace\tpicked\tshown\taction\tsort\t\
expected\tcame_to\tdealt\ttaken\tdamage_after\tsituation\tgap\tweighed\thelpless";

/// The columns of the line printed for each candidate played out, with `AUDIT_ROWS` set.
const CANDIDATE_COLUMNS: &str = "#columns\tcandidate\ttitle\ttick\tround_ticks_left\tsituation\tseen\tseen_ticks\t\
nothing\tguard\tstrike\tlow\tjump\tranged\tthrow\ttheir_free_in\tcontrol\tmy_life\ttheir_life\tgap\tplace\tpicked\t\
kind\tset_about\texpected\tscore\tcame_to\tdealt\ttaken\topen_ticks\tstanding\ttheir_move\ttheir_state_type\ttheir_time\ttheir_control\tmy_state_type\thelpless";

/// What an audit found, over every match it was given.
#[derive(Default)]
pub struct Audit {
    /// One decision in this many is sampled.
    sampled_one_in: u64,
    matches: u32,
    /// Decisions made with no move of the player's own under way, which are the ones sampled,
    /// and every decision, those made while a move was under way among them. The first is
    /// the column `free_decisions`, named before decisions were told apart as made free or
    /// helpless: it counts both.
    free_decisions: u64,
    all_decisions: u64,
    /// Of the first of those, the ones made while the player could do nothing: being hit,
    /// lying down or thrown. And of those sampled.
    helpless_decisions: u64,
    sampled_helpless: u64,
    /// Cells those decisions worked out, and those that stood on a stand-in for a move that
    /// wasn't measured.
    cells_weighed: u64,
    cells_unmeasured: u64,
    sampled: u64,
    played_out: u64,
    /// Decisions read ahead of a tick that the tick then made otherwise, and copies left alone
    /// that were checked against the fight, and were the same: what says the instrument holds.
    foretold_wrong: u64,
    copies_checked: u64,
    copies_same: u64,
    /// What differed first in the copies that weren't the same, and how often.
    differences: BTreeMap<String, u64>,
    picked_was_best: u64,
    first_was_best: u64,
    regret: i64,
    picked: Row,
    tables: AuditTables,
    /// Sampled decisions whose regret is at least this are printed whole, when `AUDIT_DUMP`
    /// gives it.
    dump_from: Option<i32>,
    /// With `AUDIT_ROWS` set, every candidate played out is printed as one line of columns,
    /// under this title: for whoever sorts them another way than the tables do.
    rows_under: Option<String>,
    /// With `AUDIT_ALTERNATIVES` set, the plain alternatives are played out too, and every
    /// candidate is printed as one line under this title.
    alternatives_under: Option<String>,
}

/// A candidate of a sampled decision that is played out against the plain alternatives: where
/// it stands among everything weighed, what it does, what it was expected to be worth, and
/// whether it was among those shown.
struct Alternative {
    place: u8,
    action: Action,
    expected: i32,
    shown: bool,
}

/// What one play-out came to, and whether life was lost on either side in the ticks after it.
struct PlayedOut {
    parts: OutcomeParts,
    damage_after: bool,
}

/// A copy of the fight with its computer players, which a play-out runs on.
#[derive(PartialEq)]
struct SeatedCopy {
    state: FightState,
    computers: ComputerSeats,
}

impl SeatedCopy {
    /// A copy of `state` and its `computers`, made before the fight starts and written over from
    /// then on.
    fn of(state: &FightState, computers: &ComputerSeats) -> Self {
        Self {
            state: state.clone(),
            computers: computers.clone(),
        }
    }

    /// Writes `state` and its `computers` over the copy, which has the room.
    fn copy_from(&mut self, state: &FightState, computers: &ComputerSeats) {
        self.state.clone_from(state);
        self.computers.clone_from(computers);
    }

    /// One tick of the copy, with what the scripts hold and what its computers hold, lent
    /// `briefs`, those of the characters of `data`.
    fn tick(&mut self, data: &FightData, briefs: &CharacterBriefs, held: [ButtonSet; 2]) {
        self.state.tick_with(data, held, &mut self.computers.lent(briefs));
    }
}

/// The fight at a sampled decision: everything a copy starts from.
struct Sampled<'a> {
    data: &'a FightData<'a>,
    briefs: &'a CharacterBriefs,
    state: &'a FightState,
    computers: &'a ComputerSeats,
    /// The scripts as they are once they said what they hold on the tick of the decision, and
    /// what that was.
    scripts: Scripts,
    held: [ButtonSet; 2],
    measured: usize,
    /// How far the measured player's quick attacks reach: where it wants its opponent.
    useful_reach: i32,
}

/// How far forward `player`'s body reaches from its axis, in game units, as a computer player
/// is shown it.
fn front_of(player: &Player, data: &FightData) -> i32 {
    let scale = data.characters.get(player.character).local_scale_in(data.game_width);
    (player.size.ground_front as f32 * player.size.scale.x * scale.factor()) as i16 as i32
}

impl Sampled<'_> {
    fn opponent_slot(&self, state: &FightState) -> usize {
        let me = &state.players[self.measured];
        me.faced_opponent(&state.players).unwrap_or(1 - self.measured)
    }

    /// How well the measured player stands in `state`.
    fn standing(&self, state: &FightState) -> i32 {
        let me = &state.players[self.measured];
        let them = &state.players[self.opponent_slot(state)];
        let gap = (them.position.x - me.position.x).abs() as i32;
        OutcomeParts::standing_worth(gap, self.useful_reach + front_of(them, self.data))
    }

    /// Plays `copy` on from the decision. With a `place`, its computer player starts the
    /// candidate there; with none, it is left alone. A copy that measures stops when the round
    /// is no longer fought. Says what the ticks came to for the measured player, and whether
    /// life was lost on either side in the `look_after` ticks after, while the round is fought.
    fn play_out(&self, copy: &mut SeatedCopy, place: Option<u8>, measures: bool, look_after: usize) -> PlayedOut {
        copy.copy_from(self.state, self.computers);
        if let Some(place) = place {
            copy.computers.start_instead(self.measured, place);
        }
        let them = self.opponent_slot(&copy.state);
        let life_of = |state: &FightState, slot: usize| state.players[slot].life();
        let mut lives = [life_of(&copy.state, self.measured), life_of(&copy.state, them)];
        let life_maxima = [self.measured, them].map(|slot| copy.state.players[slot].life_maximum().max(1));
        let power_at_start = copy.state.players[self.measured].power();
        let standing_at_start = self.standing(&copy.state);
        let mut lost = [0; 2];
        let mut open_ticks = 0;
        let mut scripts = self.scripts;
        let mut held = self.held;
        for tick in 0..PLAYED_OUT_TICKS {
            if tick > 0 {
                held = scripts_hold(&mut scripts, &copy.state, self.data);
            }
            copy.tick(self.data, self.briefs, held);
            let now = [life_of(&copy.state, self.measured), life_of(&copy.state, them)];
            for side in 0..lives.len() {
                lost[side] += (lives[side] - now[side]).max(0);
            }
            lives = now;
            let me = &copy.state.players[self.measured];
            open_ticks += (me.move_type() == MoveType::Attack && me.cells[cell::MOVE_CONTACT] == 0) as i32;
            if measures && !copy.state.is_fought() {
                break;
            }
        }
        let parts = OutcomeParts {
            dealt: lost[1] * WHOLE_LIFE / life_maxima[1],
            taken: lost[0] * WHOLE_LIFE / life_maxima[0],
            open_ticks,
            power_spent: (power_at_start - copy.state.players[self.measured].power()).max(0),
            standing_gained: self.standing(&copy.state) - standing_at_start,
        };
        let mut damage_after = false;
        for _ in 0..look_after {
            if !copy.state.is_fought() {
                break;
            }
            held = scripts_hold(&mut scripts, &copy.state, self.data);
            copy.tick(self.data, self.briefs, held);
            let now = [life_of(&copy.state, self.measured), life_of(&copy.state, them)];
            damage_after |= now[0] < lives[0] || now[1] < lives[1];
            lives = now;
        }
        PlayedOut { parts, damage_after }
    }
}

impl Sampled<'_> {
    /// What the computer starts when made to start the candidate at `place`: its plan after
    /// one tick of a copy.
    fn plan_at(&self, copy: &mut SeatedCopy, place: u8) -> Option<Plan> {
        copy.copy_from(self.state, self.computers);
        copy.computers.start_instead(self.measured, place);
        copy.tick(self.data, self.briefs, self.held);
        copy.computers.player(self.measured).map(|player| player.plan())
    }

    /// The kind of action `action` is, for the tables: a guard, waiting, walking forward, a
    /// jump, an attack of its own that strikes or that fires, or another move.
    fn sort_of(&self, action: Action) -> &'static str {
        match action {
            Action::Wait => "wait",
            Action::GuardBack | Action::GuardLow => "guard",
            Action::WalkForward => "walk forward",
            Action::JumpForward | Action::JumpBack | Action::JumpUp => "jump",
            Action::Move(index) => {
                let me = &self.state.players[self.measured];
                let catalog = &self.data.characters.get(me.character).moves;
                let attack = catalog
                    .moves()
                    .get(index as usize)
                    .and_then(|profile| catalog.attack_of(profile));
                match attack {
                    Some(attack) if attack.kind == AttackKind::Projectile => "own shot",
                    Some(_) => "own strike",
                    None => "other move",
                }
            }
        }
    }

    /// The candidates of `decision` played out against each other: those shown, the picked
    /// one, and the plain alternatives and best attack found among the rest weighed.
    fn alternatives(&self, decision: &WeighedDecision, scratch: &mut SeatedCopy) -> Vec<Alternative> {
        let shown = decision.shown();
        let mut alternatives: Vec<Alternative> = shown
            .iter()
            .enumerate()
            .map(|(place, candidate)| Alternative {
                place: place as u8,
                action: candidate.plan.action,
                expected: candidate.plan.expected,
                shown: true,
            })
            .collect();
        if decision.picked_place as usize >= shown.len() {
            alternatives.push(Alternative {
                place: decision.picked_place,
                action: decision.picked.plan.action,
                expected: decision.picked.plan.expected,
                shown: false,
            });
        }
        let is_attack = |sampled: &Self, action: Action| matches!(sampled.sort_of(action), "own strike" | "own shot");
        let mut has_attack = alternatives.iter().any(|held| is_attack(self, held.action));
        let mut missing: Vec<Action> = PLAIN_ALTERNATIVES
            .into_iter()
            .filter(|plain| !alternatives.iter().any(|held| held.action == *plain))
            .collect();
        for place in shown.len()..decision.weighed as usize {
            if missing.is_empty() && has_attack {
                break;
            }
            if alternatives.iter().any(|held| held.place as usize == place) {
                continue;
            }
            let Some(plan) = self.plan_at(scratch, place as u8) else {
                continue;
            };
            let wanted = match missing.iter().position(|plain| *plain == plan.action) {
                Some(found) => {
                    missing.remove(found);
                    true
                }
                None => !has_attack && is_attack(self, plan.action),
            };
            if wanted {
                has_attack |= is_attack(self, plan.action);
                alternatives.push(Alternative {
                    place: place as u8,
                    action: plan.action,
                    expected: plan.expected,
                    shown: false,
                });
            }
        }
        alternatives
    }

    /// Plays out the alternatives of `decision` and prints one line for each, under `title`,
    /// of the match counted `match_index`.
    fn print_alternatives(&self, title: &str, match_index: u32, decision: &WeighedDecision, scratch: &mut SeatedCopy) {
        let me = &self.state.players[self.measured];
        let them = &self.state.players[self.opponent_slot(self.state)];
        let gap = (them.position.x - me.position.x).abs() as i32;
        let situation = match decision.threat {
            Threat::Incoming { .. } | Threat::UnderWay { .. } => "seen coming",
            Threat::Open { .. } | Threat::Down { .. } => "open or down",
            Threat::None if decision.context.is_near() => "close range",
            Threat::None => "free at range",
        };
        for alternative in self.alternatives(decision, scratch) {
            let played = self.play_out(scratch, Some(alternative.place), true, LATE_TICKS);
            println!(
                "alternative\t{title}\t{match_index}\t{}\t{}\t{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{situation}\t{gap}\t{}\t{}",
                self.state.tick,
                alternative.place,
                (alternative.place == decision.picked_place) as u8,
                alternative.shown as u8,
                alternative.action,
                self.sort_of(alternative.action),
                alternative.expected,
                played.parts.worth(),
                played.parts.dealt,
                played.parts.taken,
                played.damage_after as u8,
                decision.weighed,
                decision.helpless as u8,
            );
        }
    }

    /// Prints one line of columns for the candidate at `place` of `decision`, under `title`.
    fn print_row(
        &self,
        title: &str,
        decision: &WeighedDecision,
        place: usize,
        candidate: &WeighedCandidate,
        came_to: &OutcomeParts,
    ) {
        let state = self.state;
        let me = &state.players[self.measured];
        let them = &state.players[self.opponent_slot(state)];
        let thousandths = |player: &Player| player.life().max(0) * WHOLE_LIFE / player.life_maximum().max(1);
        let (seen, seen_ticks) = match decision.threat {
            Threat::None => ("nothing".to_string(), 0),
            Threat::Open { ticks } => ("opening".to_string(), ticks),
            Threat::Down { ticks } => ("down".to_string(), ticks),
            Threat::Incoming { commitment, ticks } => (format!("{commitment:?}"), ticks),
            Threat::UnderWay { commitment, ticks } => (format!("under way {commitment:?}"), ticks),
        };
        let shares: Vec<String> = decision.their_shares.iter().map(u16::to_string).collect();
        println!(
            "candidate\t{title}\t{}\t{}\t{}\t{seen}\t{seen_ticks}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{:?}\t{}\t{}\t{:?}\t{}",
            state.tick,
            state.round.time_left,
            decision.context.index(),
            shares.join("\t"),
            decision.their_free_in,
            me.has_control() as u8,
            thousandths(me),
            thousandths(them),
            (them.position.x - me.position.x).abs() as i32,
            place,
            (place == decision.picked_place as usize) as u8,
            kind_of(candidate).1,
            preparation_of(candidate).1,
            candidate.plan.expected,
            candidate.score,
            came_to.worth(),
            came_to.dealt,
            came_to.taken,
            came_to.open_ticks,
            came_to.standing_gained,
            them.move_type(),
            them.state_type(),
            them.time(),
            them.has_control() as u8,
            me.state_type(),
            decision.helpless as u8,
        );
    }

    /// Prints the decision whole: the two players, what was made of the opponent, and each
    /// candidate shown with what it was expected to be worth and what it came to.
    fn dump(&self, decision: &WeighedDecision, reals: &[i32], parts: &[OutcomeParts], regret: i32) {
        let state = self.state;
        let me = &state.players[self.measured];
        let them = &state.players[self.opponent_slot(state)];
        let line = |player: &Player| {
            format!(
                "x {:>6.1} y {:>6.1} vx {:>5.1} state {:>5} time {:>3} {:?}/{:?} ctrl {} life {:>4} power {:>4}",
                player.position.x,
                player.position.y,
                player.velocity.x,
                player.state_number(),
                player.time(),
                player.state_type(),
                player.move_type(),
                player.has_control() as u8,
                player.life(),
                player.power(),
            )
        };
        println!(
            "dump tick {} regret {regret} picked place {} | {:?} near {} | {:?} | expects {:?} free in {}",
            state.tick,
            decision.picked_place,
            decision.context.index(),
            decision.context.is_near(),
            decision.threat,
            decision.their_shares,
            decision.their_free_in
        );
        println!("  me   {}", line(me));
        println!("  them {}", line(them));
        // Whatever else of the opponent's is out: its helpers, and what it has fired.
        for other in state.players.players_in_use() {
            if other.side != them.side {
                continue;
            }
            if other.id() != them.id() {
                println!("  also {}", line(other));
            }
            for projectile in other.projectiles.iter().filter(|projectile| projectile.is_live()) {
                println!(
                    "  shot x {:>6.1} y {:>6.1} vx {:>5.1}",
                    projectile.position.x, projectile.position.y, projectile.velocity.x
                );
            }
        }
        let catalog = &self.data.characters.get(me.character).moves;
        for (place, candidate) in decision.shown().iter().enumerate() {
            let what = match candidate.plan.action {
                mugen_ai::Action::Move(index) => {
                    let profile = &catalog.moves()[index as usize];
                    match catalog.attack_of(profile) {
                        Some(attack) => format!(
                            "move {index} state {} {:?} startup {} active {} duration {} reach {} damage {} known {} guarded {}{}{}",
                            profile.state,
                            profile.role,
                            attack.startup,
                            attack.active,
                            attack.duration,
                            attack.reach.front,
                            attack.damage,
                            attack.known.count(),
                            if attack.guarded_by.standing { "standing " } else { "" },
                            if attack.guarded_by.crouching { "crouching " } else { "" },
                            if attack.guarded_by.air { "in the air" } else { "" },
                        ),
                        None => format!("move {index} state {} {:?}", profile.state, profile.role),
                    }
                }
                action => format!("{action:?}"),
            };
            println!(
                "  {}{place} ranked by {:>6} expected {:>6} came to {:>6} (dealt {:>4} taken {:>4} open {:>3} stand {:>4}) {:?} {what}",
                if place == decision.picked_place as usize {
                    '*'
                } else {
                    ' '
                },
                candidate.score,
                candidate.plan.expected,
                reals[place],
                parts[place].dealt,
                parts[place].taken,
                parts[place].open_ticks,
                parts[place].standing_gained,
                candidate.plan.preparation,
            );
        }
    }
}

impl Audit {
    pub fn new(sampled_one_in: u64, title: &str) -> Self {
        let rows_under = std::env::var("AUDIT_ROWS").is_ok().then(|| title.to_string());
        if rows_under.is_some() {
            println!("{CANDIDATE_COLUMNS}");
        }
        let alternatives_under = std::env::var("AUDIT_ALTERNATIVES").is_ok().then(|| title.to_string());
        if alternatives_under.is_some() {
            println!("{ALTERNATIVE_COLUMNS}");
        }
        Self {
            sampled_one_in: sampled_one_in.max(1),
            dump_from: std::env::var("AUDIT_DUMP").ok().and_then(|regret| regret.parse().ok()),
            rows_under,
            alternatives_under,
            ..Self::default()
        }
    }

    /// Plays `fight` to its end, auditing the computer player of the root player in
    /// `measured`.
    pub fn audit_match(&mut self, mut fight: Match, measured: usize) {
        let data = fight.data;
        // The copies are made before the fight starts, and written over from then on.
        let mut scratch = SeatedCopy::of(&fight.state, &fight.computers);
        let mut alone = SeatedCopy::of(&fight.state, &fight.computers);
        let mut alone_due = None;
        let briefs = &fight.briefs;
        let character = fight.state.players.roots()[measured].character;
        let useful_reach = briefs
            .lend(character, &data.characters.get(character).moves)
            .brief
            .useful_reach;
        for _ in 0..LONGEST_MATCH {
            let held = scripts_hold(&mut fight.scripts, &fight.state, &data);
            if alone_due == Some(fight.state.tick) {
                self.copies_checked += 1;
                if alone.state == fight.state && alone.computers == fight.computers {
                    self.copies_same += 1;
                } else {
                    *self
                        .differences
                        .entry(first_difference(
                            &alone.state,
                            &alone.computers,
                            &fight.state,
                            &fight.computers,
                        ))
                        .or_default() += 1;
                }
                alone_due = None;
            }
            let ahead = fight.computers.decision_ahead(&fight.state, &data, briefs, measured);
            if let Some(decision) = &ahead {
                self.free_decisions += 1;
                self.helpless_decisions += decision.helpless as u64;
                if self.free_decisions.is_multiple_of(self.sampled_one_in) {
                    let sampled = Sampled {
                        data: &data,
                        briefs,
                        state: &fight.state,
                        computers: &fight.computers,
                        scripts: fight.scripts,
                        held,
                        measured,
                        useful_reach,
                    };
                    self.play_candidates(decision, &sampled, &mut scratch);
                    if let Some(title) = &self.alternatives_under {
                        sampled.print_alternatives(title, self.matches, decision, &mut scratch);
                    }
                    if alone_due.is_none() {
                        sampled.play_out(&mut alone, None, false, 0);
                        alone_due = Some(alone.state.tick);
                    }
                }
            }
            fight.state.tick_with(&data, held, &mut fight.computers.lent(briefs));
            if let Some(decision) = ahead {
                let started = fight.computers.player(measured).map(|player| player.plan());
                self.foretold_wrong += (started != Some(decision.picked.plan)) as u64;
            }
            if fight.state.score.is_over() {
                break;
            }
        }
        self.matches += 1;
        let player = fight.computers.player(measured);
        self.all_decisions += player.map_or(0, |player| player.counters.decisions as u64);
        self.cells_weighed += player.map_or(0, |player| player.counters.cells_weighed as u64);
        self.cells_unmeasured += player.map_or(0, |player| player.counters.cells_unmeasured as u64);
    }

    /// Plays out each candidate shown of `decision`, and the picked one when it isn't among
    /// them, and takes in what each came to.
    fn play_candidates(&mut self, decision: &WeighedDecision, sampled: &Sampled, scratch: &mut SeatedCopy) {
        self.sampled += 1;
        self.sampled_helpless += decision.helpless as u64;
        let shown = decision.shown();
        let mut reals = [0; MOST_WEIGHED_SHOWN];
        let mut parts = [OutcomeParts::default(); MOST_WEIGHED_SHOWN];
        for (place, candidate) in shown.iter().enumerate() {
            parts[place] = sampled.play_out(scratch, Some(place as u8), true, 0).parts;
            reals[place] = parts[place].worth();
            self.tables.add_candidate(candidate, decision, reals[place]);
        }
        self.played_out += shown.len() as u64;
        let picked_real = match reals[..shown.len()].get(decision.picked_place as usize) {
            Some(real) => *real,
            None => {
                let real = sampled
                    .play_out(scratch, Some(decision.picked_place), true, 0)
                    .parts
                    .worth();
                self.tables.add_candidate(&decision.picked, decision, real);
                self.played_out += 1;
                real
            }
        };
        let best = reals[..shown.len()].iter().copied().fold(picked_real, i32::max);
        let regret = best - picked_real;
        // The picked one, when nothing came to more; else the first of those that did.
        let best_place = reals[..shown.len()].iter().position(|real| *real == best);
        let best_candidate = match best_place {
            Some(place) if regret > 0 => shown[place],
            _ => decision.picked,
        };
        self.picked.add(decision.picked.plan.expected, picked_real);
        self.regret += regret as i64;
        self.picked_was_best += (regret == 0) as u64;
        self.first_was_best += (reals[0] == best) as u64;
        self.tables.add_regret(decision, &best_candidate, picked_real, regret);
        if let Some(title) = &self.rows_under {
            for (place, candidate) in shown.iter().enumerate() {
                sampled.print_row(title, decision, place, candidate, &parts[place]);
            }
        }
        if self.dump_from.is_some_and(|from| regret >= from) {
            sampled.dump(decision, &reals[..shown.len()], &parts[..shown.len()], regret);
        }
    }

    /// Prints what was found: as tables to read, or with `as_columns` one line a row, with
    /// `title` in each, for a program to add up over several runs.
    pub fn print(&self, title: &str, as_columns: bool) {
        if as_columns {
            self.print_columns(title);
            return;
        }
        let mean = |sum: i64, count: u64| sum as f64 / count.max(1) as f64;
        println!(
            "audit {title}: {} matches, {} decisions made with no move under way and {} while a move ran, {} sampled (1 in {}), \
             {} candidates played out for {PLAYED_OUT_TICKS} ticks",
            self.matches,
            self.free_decisions,
            self.all_decisions.saturating_sub(self.free_decisions),
            self.sampled,
            self.sampled_one_in,
            self.played_out,
        );
        println!(
            "free and helpless: of the decisions made with no move under way, {} were made while the player could do \
             nothing (being hit, lying down or thrown), and {} of the {} sampled",
            self.helpless_decisions, self.sampled_helpless, self.sampled
        );
        println!(
            "fallback: {} of {} cells stood on a stand-in for a move that wasn't measured",
            self.cells_unmeasured, self.cells_weighed
        );
        println!(
            "the instrument: {} decisions read ahead that the tick made otherwise; {} of {} copies left alone played \
             as the fight did",
            self.foretold_wrong, self.copies_same, self.copies_checked
        );
        for (what, count) in &self.differences {
            println!("  {count} copies differed first in {what}");
        }
        println!(
            "regret {:.1} a sampled decision, in the planner's score (8 is a thousandth of a life bar taken); the \
             picked candidate was the best played out in {} of {}, and the one ranked first in {}",
            mean(self.regret, self.sampled),
            self.picked_was_best,
            self.sampled,
            self.first_was_best,
        );
        println!(
            "the picked candidates: expected {:+.1}, came to {:+.1}, off by {:.1}; {} were expected to be worth more \
             than a whole life bar ({}), and the rest were off by {:.1}",
            mean(self.picked.expected, self.picked.count),
            mean(self.picked.real, self.picked.count),
            mean(self.picked.off, self.picked.count),
            self.picked.beyond,
            most_possible_worth(),
            mean(self.picked.off_of_the_rest, self.picked.rest()),
        );
        for (name, table) in self.tables.of_candidates() {
            println!(
                "  by {name:<43} {:>6} {:>10} {:>9} {:>10} {:>7} {:>9}",
                "n", "expected", "came to", "off by", "beyond", "the rest"
            );
            for ((_, sort), row) in table {
                println!(
                    "    {sort:<44} {:>6} {:>+10.1} {:>+9.1} {:>10.1} {:>7} {:>9.1}",
                    row.count,
                    mean(row.expected, row.count),
                    mean(row.real, row.count),
                    mean(row.off, row.count),
                    row.beyond,
                    mean(row.off_of_the_rest, row.rest()),
                );
            }
        }
        for (name, table) in self.tables.of_regret() {
            println!(
                "  regret by {name:<36} {:>6} {:>10} {:>9} {:>10}",
                "n", "expected", "came to", "regret"
            );
            for ((_, sort), row) in table {
                println!(
                    "    {sort:<44} {:>6} {:>+10.1} {:>+9.1} {:>10.1}",
                    row.count,
                    mean(row.expected, row.count),
                    mean(row.real, row.count),
                    mean(row.regret, row.count),
                );
            }
        }
    }

    /// Sums, not means, so that runs can be added up.
    fn print_columns(&self, title: &str) {
        println!(
            "#columns\taudit\ttitle\tmatches\tfree_decisions\tall_decisions\tsampled\tplayed_out\tforetold_wrong\t\
             copies_checked\tcopies_same\tpicked_was_best\tfirst_was_best\tregret_sum\tpicked_expected_sum\t\
             picked_real_sum\tpicked_off_sum\tpicked_beyond\tpicked_off_of_the_rest_sum\thelpless_decisions\t\
             sampled_helpless"
        );
        println!(
            "audit\t{title}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            self.matches,
            self.free_decisions,
            self.all_decisions,
            self.sampled,
            self.played_out,
            self.foretold_wrong,
            self.copies_checked,
            self.copies_same,
            self.picked_was_best,
            self.first_was_best,
            self.regret,
            self.picked.expected,
            self.picked.real,
            self.picked.off,
            self.picked.beyond,
            self.picked.off_of_the_rest,
            self.helpless_decisions,
            self.sampled_helpless,
        );
        println!("#columns\tfallback\ttitle\tcells_weighed\tcells_unmeasured");
        println!("fallback\t{title}\t{}\t{}", self.cells_weighed, self.cells_unmeasured);
        println!("#columns\taudit-difference\ttitle\twhat\tcount");
        for (what, count) in &self.differences {
            println!("audit-difference\t{title}\t{what}\t{count}");
        }
        println!(
            "#columns\taudit-row\ttitle\ttable\tsort\tcount\texpected_sum\treal_sum\toff_sum\tbeyond\t\
             off_of_the_rest_sum"
        );
        for (name, table) in self.tables.of_candidates() {
            for ((_, sort), row) in table {
                println!(
                    "audit-row\t{title}\t{name}\t{sort}\t{}\t{}\t{}\t{}\t{}\t{}",
                    row.count, row.expected, row.real, row.off, row.beyond, row.off_of_the_rest
                );
            }
        }
        println!("#columns\taudit-regret\ttitle\ttable\tsort\tcount\tpicked_expected_sum\tpicked_real_sum\tregret_sum");
        for (name, table) in self.tables.of_regret() {
            for ((_, sort), row) in table {
                println!(
                    "audit-regret\t{title}\t{name}\t{sort}\t{}\t{}\t{}\t{}",
                    row.count, row.expected, row.real, row.regret
                );
            }
        }
    }
}
