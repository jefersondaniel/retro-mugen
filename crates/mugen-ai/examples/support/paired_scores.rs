//! What each pair of matches came to, and the paired bounds a comparison is read by.
//!
//! A seed played from both sides is one pair: the side measured plays the first seat in one
//! match and the second in the other, from the same seed. A match scores 1 for a win, a half
//! for a draw and 0 for a loss, and a pair scores the mean of its matches. Two runs, or two
//! policies of one run, are compared pair by pair: the mean of the differences, with the
//! one-sided bounds at 95% of a paired t interval, in percentage points of match score and of a
//! life bar a round.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

/// What a match scores for the side measured.
const WIN: f64 = 1.0;
const DRAW: f64 = 0.5;
const LOSS: f64 = 0.0;
/// What a pair scores when its two sides are as strong: a draw's.
const EVEN: f64 = DRAW;
/// Match scores and shares are printed in percentage points.
const POINTS: f64 = 100.0;

/// The columns of a pair's line.
pub const PAIR_COLUMNS: &str = "#columns\tpair\tmode\tlevel\tpolicy\topponent\tfirst_character\tsecond_character\t\
pairing\tseed\tmatches\tfaults\tscore\tlife_lead_percent";
/// The columns of a comparison's line.
pub const PAIRED_COLUMNS: &str = "#columns\tpaired\tcomparison\tpolicy\tlevel\tpairs\tscore_points\t\
score_lower_points\tscore_upper_points\tlife_lead_points\tlife_lead_lower_points\tlife_lead_upper_points";

/// What the matches of one pairing played from one seed came to, for the side measured.
#[derive(Clone, Copy, Debug)]
pub struct PairOutcome {
    /// Which pairing of characters it is, by its place among them: the first character against
    /// itself is the first.
    pub pairing: usize,
    pub seed: i32,
    pub matches: u32,
    /// Matches that panicked, which count as nothing else: a pair with one is incomplete.
    pub faults: u32,
    /// The scores of its matches, summed.
    scores: f64,
    /// The life the side had left over the other, summed over the rounds of its matches, in
    /// percent of a bar, and those rounds.
    life_lead: i64,
    rounds: u32,
}

impl PairOutcome {
    pub fn new(pairing: usize, seed: i32) -> Self {
        Self {
            pairing,
            seed,
            matches: 0,
            faults: 0,
            scores: 0.0,
            life_lead: 0,
            rounds: 0,
        }
    }

    /// Adds a match the side measured won (`Some(true)`), lost or drew (`None`), with the life
    /// it had left over the other side summed over the match's `rounds`.
    pub fn add(&mut self, won: Option<bool>, life_lead: i64, rounds: u32) {
        self.matches += 1;
        self.scores += match won {
            Some(true) => WIN,
            Some(false) => LOSS,
            None => DRAW,
        };
        self.life_lead += life_lead;
        self.rounds += rounds;
    }

    pub fn add_fault(&mut self) {
        self.faults += 1;
    }

    /// The pair's score: the mean of its matches'.
    pub fn score(&self) -> f64 {
        self.scores / self.matches.max(1) as f64
    }

    /// Its life lead a round, in percent of a bar.
    pub fn life_lead_a_round(&self) -> f64 {
        self.life_lead as f64 / self.rounds.max(1) as f64
    }
}

/// Adds `outcome` to the pair of its pairing and seed among `pairs`, or makes it one: one way,
/// the two sides of a seed are played in two pairings, which are one pair.
pub fn merge_pair(pairs: &mut Vec<PairOutcome>, outcome: PairOutcome) {
    let same = |pair: &&mut PairOutcome| pair.pairing == outcome.pairing && pair.seed == outcome.seed;
    match pairs.iter_mut().find(same) {
        Some(pair) => {
            pair.matches += outcome.matches;
            pair.faults += outcome.faults;
            pair.scores += outcome.scores;
            pair.life_lead += outcome.life_lead;
            pair.rounds += outcome.rounds;
        }
        None => pairs.push(outcome),
    }
}

/// What a pair is of: everything but its outcome.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct PairKey {
    pub mode: String,
    pub level: i32,
    pub policy: String,
    pub opponent: String,
    pub characters: [String; 2],
    pub pairing: usize,
    pub seed: i32,
}

/// One pair's line.
#[derive(Clone, Debug)]
pub struct PairRow {
    pub key: PairKey,
    pub matches: u32,
    pub faults: u32,
    pub score: f64,
    pub life_lead: f64,
}

impl PairRow {
    pub fn of(key: PairKey, outcome: &PairOutcome) -> Self {
        Self {
            key,
            matches: outcome.matches,
            faults: outcome.faults,
            score: outcome.score(),
            life_lead: outcome.life_lead_a_round(),
        }
    }

    /// Whether it can be compared: every match of it was played.
    fn is_whole(&self) -> bool {
        self.faults == 0 && self.matches > 0
    }

    pub fn line(&self) -> String {
        let key = &self.key;
        format!(
            "pair\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.2}",
            key.mode,
            key.level,
            key.policy,
            key.opponent,
            key.characters[0],
            key.characters[1],
            key.pairing,
            key.seed,
            self.matches,
            self.faults,
            self.score,
            self.life_lead,
        )
    }

    /// The row a line written by [`Self::line`] holds; `None` for any other line.
    fn read(line: &str) -> Option<Self> {
        let fields: Vec<&str> = line.split('\t').collect();
        let ["pair", mode, level, policy, opponent, first, second, pairing, seed, matches, faults, score, life_lead] =
            fields[..]
        else {
            return None;
        };
        let number = |text: &str| text.parse::<f64>().expect("a pair's line holds numbers");
        Some(Self {
            key: PairKey {
                mode: mode.to_string(),
                level: level.parse().ok()?,
                policy: policy.to_string(),
                opponent: opponent.to_string(),
                characters: [first.to_string(), second.to_string()],
                pairing: pairing.parse().ok()?,
                seed: seed.parse().ok()?,
            },
            matches: matches.parse().ok()?,
            faults: faults.parse().ok()?,
            score: number(score),
            life_lead: number(life_lead),
        })
    }
}

/// The file the pairs of a run are written to as they are played, under a line that says how
/// the run was asked for.
pub struct PairsFile {
    file: std::fs::File,
}

impl PairsFile {
    pub fn create(path: &Path, asked: &str) -> Self {
        let mut file = std::fs::File::create(path).expect("the file of pairs can be written");
        writeln!(file, "# {asked}\n{PAIR_COLUMNS}").expect("the file of pairs can be written");
        Self { file }
    }

    pub fn write(&mut self, row: &PairRow) {
        writeln!(self.file, "{}", row.line()).expect("the file of pairs can be written");
    }
}

/// The pairs a file written by [`PairsFile`] holds.
pub fn read_pairs(path: &Path) -> Vec<PairRow> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    text.lines().filter_map(PairRow::read).collect()
}

/// The mean of paired differences, or of pairs' own scores, with its one-sided bounds at 95%.
#[derive(Clone, Copy, Debug)]
pub struct Bounded {
    pub mean: f64,
    pub lower: f64,
    pub upper: f64,
}

impl Bounded {
    /// Of `differences`, by a paired t interval; with fewer than two, no bound is known and
    /// both are the mean.
    pub fn of(differences: &[f64]) -> Self {
        let count = differences.len() as f64;
        let mean = differences.iter().sum::<f64>() / count.max(1.0);
        if differences.len() < 2 {
            return Self {
                mean,
                lower: mean,
                upper: mean,
            };
        }
        let squares: f64 = differences.iter().map(|difference| (difference - mean).powi(2)).sum();
        let standard_error = (squares / (count - 1.0)).sqrt() / count.sqrt();
        let half_width = one_sided_t_at_95(differences.len() - 1) * standard_error;
        Self {
            mean,
            lower: mean - half_width,
            upper: mean + half_width,
        }
    }
}

/// The one-sided 95% point of Student's t with `freedom` degrees of freedom: from its table up
/// to 30, and past that from the normal point by the Cornish-Fisher expansion, which agrees with
/// the table at 30 to the third decimal.
fn one_sided_t_at_95(freedom: usize) -> f64 {
    /// Student's t, one-sided 95%, for 1 to 30 degrees of freedom, as any table prints it.
    const TABLE: [f64; 30] = [
        6.314, 2.920, 2.353, 2.132, 2.015, 1.943, 1.895, 1.860, 1.833, 1.812, 1.796, 1.782, 1.771, 1.761, 1.753, 1.746,
        1.740, 1.734, 1.729, 1.725, 1.721, 1.717, 1.714, 1.711, 1.708, 1.706, 1.703, 1.701, 1.699, 1.697,
    ];
    /// The normal distribution's one-sided 95% point.
    const NORMAL: f64 = 1.644_853_6;
    if (1..=TABLE.len()).contains(&freedom) {
        return TABLE[freedom - 1];
    }
    let freedom = freedom.max(1) as f64;
    let z = NORMAL;
    // The expansion's first two terms past the normal point.
    z + (z.powi(3) + z) / (4.0 * freedom) + (5.0 * z.powi(5) + 16.0 * z.powi(3) + 3.0 * z) / (96.0 * freedom.powi(2))
}

/// How one pair differs from the pair it is compared with, in match score and in life lead a
/// round, with the policy and level it is counted under.
struct Difference {
    policy: String,
    level: i32,
    score: f64,
    life_lead: f64,
}

/// What differences are counted together: those of one policy, at one level or at all.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Group {
    policy: String,
    level: Option<i32>,
}

/// The differences of one group, in percentage points.
#[derive(Default)]
struct Differences {
    scores: Vec<f64>,
    life_leads: Vec<f64>,
}

/// Prints, under `comparison`, the mean paired difference of each policy at each level and over
/// all its levels, with their bounds: `paired` lines under [`PAIRED_COLUMNS`]. Nothing, with
/// nothing compared.
fn print_differences(comparison: &str, differences: Vec<Difference>) {
    if differences.is_empty() {
        return;
    }
    let mut groups: BTreeMap<Group, Differences> = BTreeMap::new();
    for difference in differences {
        for level in [Some(difference.level), None] {
            let group = Group {
                policy: difference.policy.clone(),
                level,
            };
            let kept = groups.entry(group).or_default();
            kept.scores.push(difference.score * POINTS);
            kept.life_leads.push(difference.life_lead);
        }
    }
    println!("{PAIRED_COLUMNS}");
    for (group, kept) in &groups {
        let score = Bounded::of(&kept.scores);
        let life_lead = Bounded::of(&kept.life_leads);
        println!(
            "paired\t{comparison}\t{}\t{}\t{}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{:.2}",
            group.policy,
            group.level.map_or("all".to_string(), |level| level.to_string()),
            kept.scores.len(),
            score.mean,
            score.lower,
            score.upper,
            life_lead.mean,
            life_lead.lower,
            life_lead.upper,
        );
    }
}

/// Prints how each pair of `after` differs from the same pair of `before`: same mode, level,
/// policy, opponent, characters, pairing and seed, both whole.
pub fn print_runs_compared(before: &[PairRow], after: &[PairRow]) {
    let before: BTreeMap<&PairKey, &PairRow> = before
        .iter()
        .filter(|row| row.is_whole())
        .map(|row| (&row.key, row))
        .collect();
    let differences = after
        .iter()
        .filter(|row| row.is_whole())
        .filter_map(|row| {
            let earlier = before.get(&row.key)?;
            Some(Difference {
                policy: row.key.policy.clone(),
                level: row.key.level,
                score: row.score - earlier.score,
                life_lead: row.life_lead - earlier.life_lead,
            })
        })
        .collect();
    print_differences("after-before", differences);
}

/// Prints, where `rows` hold the same pairs played by a player that learns (`learns`) and by one
/// that doesn't (`unlearned`), how the pairs of the first differ from those of the second.
pub fn print_policies_compared(rows: &[PairRow], learns: &str, unlearned: &str) {
    let without_policy = |row: &PairRow| PairKey {
        policy: String::new(),
        ..row.key.clone()
    };
    let unlearned_rows: BTreeMap<PairKey, &PairRow> = rows
        .iter()
        .filter(|row| row.is_whole() && row.key.policy == unlearned)
        .map(|row| (without_policy(row), row))
        .collect();
    let differences = rows
        .iter()
        .filter(|row| row.is_whole() && row.key.policy == learns)
        .filter_map(|row| {
            let other = unlearned_rows.get(&without_policy(row))?;
            Some(Difference {
                policy: format!("{learns}-{unlearned}"),
                level: row.key.level,
                score: row.score - other.score,
                life_lead: row.life_lead - other.life_lead,
            })
        })
        .collect();
    print_differences("policies", differences);
}

/// Prints how the pairs of `rows`, each between two computer players, differ from an even
/// match: for the side measured, its score less a half, and its life lead.
pub fn print_against_even(rows: &[PairRow]) {
    let differences = rows
        .iter()
        .filter(|row| row.is_whole())
        .map(|row| Difference {
            policy: row.key.policy.clone(),
            level: row.key.level,
            score: row.score - EVEN,
            life_lead: row.life_lead,
        })
        .collect();
    print_differences("against-even", differences);
}
