//! [`ArcadeRoster`]: who arcade mode fights, in order.

use mugen_random::Random;

use crate::{CharacterReference, SelectData, DEFAULT_ORDER, LAST_ORDER};

/// The opponents of a run, in the order they are fought. The characters are shuffled, then each
/// `order` is taken in turn, from 1, as many of it as its `maxmatches` allows: within an order
/// the draw is random, and against one character at a time no character comes twice. The
/// player's own character may come.
///
/// Against a team of the computer's, each match takes as many characters as the team has, so an
/// order gives up to its `maxmatches` times that many. An order that has some characters left,
/// but fewer than a team, still gives its match: the team takes those left and fills its other
/// places with characters drawn at random from the whole order, those already fought included.
/// So a team may have a character twice, and a character alone in its order makes up its team
/// by itself. Once every character of an order has been drawn, the order gives no more matches,
/// whatever its `maxmatches`. This follows Ikemen-GO.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ArcadeRoster {
    pub opponents: Vec<CharacterReference>,
}

impl ArcadeRoster {
    /// Draws a run's opponents against one character at a time, by `arcade.maxmatches`.
    pub fn new(data: &SelectData, random: &mut Random) -> Self {
        Self::for_teams(data, 1, &data.arcade_max_matches, random)
    }

    /// Draws a run's opponents in teams of `team_size`, by `max_matches`, one number of teams a
    /// match for each order from 1.
    ///
    /// When the orders and `max_matches` let nobody fight, one team is drawn at random from
    /// every character, whatever its order, so that the run still has its match. Our own rule:
    /// Ikemen-GO leaves such a run without opponents.
    pub fn for_teams(data: &SelectData, team_size: usize, max_matches: &[i32], random: &mut Random) -> Self {
        let mut characters: Vec<CharacterReference> = (0..data.characters.len()).map(CharacterReference).collect();
        shuffle(&mut characters, random);
        let order = |character: &CharacterReference| data.arcade[character.0].order;
        // A stable sort keeps the shuffled order within each order.
        characters.sort_by_key(order);
        // A team has one member at least; `chunks` below needs it.
        let team_size = team_size.max(1);
        let mut opponents = Vec::new();
        for group in DEFAULT_ORDER..=LAST_ORDER {
            let matches = max_matches
                .get((group - DEFAULT_ORDER) as usize)
                .copied()
                .unwrap_or(0)
                .max(0) as usize;
            // The order's characters, together after the sort, in their shuffled order.
            let first = characters.partition_point(|character| order(character) < group);
            let end = characters.partition_point(|character| order(character) <= group);
            let members = &characters[first..end];
            // Taking them in turn draws each match's team at random from the characters of the
            // order not drawn yet, all different. A last team that finds fewer than it needs is
            // still fought, its other places filled from the whole order; no team is left once
            // every character has been drawn.
            for drawn in members.chunks(team_size).take(matches) {
                opponents.extend_from_slice(drawn);
                for _ in drawn.len()..team_size {
                    // Any character of the order, each as likely as the others.
                    let filler = random.new_int(0, members.len() as i32 - 1) as usize;
                    opponents.push(members[filler]);
                }
            }
        }
        if opponents.is_empty() && !characters.is_empty() {
            shuffle(&mut characters, random);
            opponents.extend(characters.iter().cycle().take(team_size));
        }
        Self { opponents }
    }
}

/// Puts `items` in a random order, each order as likely as any other.
fn shuffle<T>(items: &mut [T], random: &mut Random) {
    for last in (1..items.len()).rev() {
        let other = random.new_int(0, last as i32) as usize;
        items.swap(last, other);
    }
}
