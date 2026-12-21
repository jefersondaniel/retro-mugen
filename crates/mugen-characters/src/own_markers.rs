//! What the catalog keeps of the character's own press markers ([`OwnMarkers`]).
//!
//! Some characters remember a press: a negative state makes an effect object of a fixed life on
//! the tick a button's press is heard (by its player or by a helper that hears its buttons), and
//! an entry into a move reads that object as well as, or instead of, the press itself. Such an
//! entry can start its move on any tick the object is still out, after the press is over. The
//! catalog keeps, for each entry so fed, the button, the move, how long the object can be read and
//! the entry's ways in (as a catalog's ways): a few dozen bytes an entry, read from the same files
//! as the moves and no part of the digest, as the route out of a fall isn't.
//!
//! Only this pattern is kept. An entry that reads a marker made otherwise (a release, a direction,
//! a step of a motion, a rule that reads something not read here) is counted by kind and left out.

use mugen_commands::{CommandList, OneStep};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_states::{MarkerAnalysis, MarkerAtom, MarkerLife, MarkerRule, StateRange};

use crate::{MoveCatalog, MoveProfile, MoveWay};

/// The buttons a press marker is read for: the attack buttons, one at a time.
const ATTACK_BUTTONS: [PlayerButton; 6] = [
    PlayerButton::A,
    PlayerButton::B,
    PlayerButton::C,
    PlayerButton::X,
    PlayerButton::Y,
    PlayerButton::Z,
];
/// How many other markers an entry's way may ask to be out besides its press marker and still be
/// kept: more than the entries read ask (a motion's last step).
pub const MOST_OTHER_MARKERS: usize = 2;
/// The longest life a press marker is kept with: longer is read as not a press's memory.
const LONGEST_KEPT_LIFE: i32 = u8::MAX as i32;

/// An entry fed by a press marker, one of its ways.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PressMarkerFeed {
    /// The marker's id.
    pub marker: i32,
    /// The move the entry leads to: its place in the catalog.
    pub move_index: u16,
    /// The button whose press makes the marker.
    pub button: ButtonSet,
    /// How many ticks the press's command stays true once pressed: the marker is made on each.
    pub press_true_for: u8,
    /// The marker's remove time: it is read on the tick it is made and this many after.
    pub life: u8,
    /// Made in its player's hit pause, it lives that pause's ticks less one longer.
    pub lengthened: bool,
    /// The entry also reads the press's own command: on the ticks that is true the press makes the
    /// move by itself, as the character's order of entries decides.
    pub with_command: bool,
    /// The way asks something not read here (of the opponent, or not understood): its verdict is
    /// uncertain.
    pub unread: bool,
    /// Other markers the way asks to be out.
    pub others: [i32; MOST_OTHER_MARKERS],
    pub other_count: u8,
    /// For each other marker that is itself a press marker, its button: a press of it with this
    /// feed's makes both (`EMPTY` for one made otherwise).
    pub other_buttons: [ButtonSet; MOST_OTHER_MARKERS],
    /// Its ways in, in [`OwnMarkers::ways`].
    pub first_way: u32,
    pub way_count: u16,
}

/// What was read of the character's own markers, counted by kind.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct OwnMarkerCoverage {
    /// Rules of the negative states that make or remove a marker with a written id.
    pub rules: u32,
    /// Ways of entries that ask a marker to be out.
    pub entry_ways: u32,
    /// Those kept as fed by a press marker.
    pub fed: u32,
    /// Left out: the entry leads to no move of the catalog.
    pub no_move: u32,
    /// Left out: no marker it asks is a press marker (made by a release, a hold, a direction or a
    /// motion's step, by a rule reading something not read, or with a life not written as a
    /// number).
    pub not_a_press: u32,
    /// Left out: it asks more other markers to be out than are kept.
    pub too_many_markers: u32,
}

/// The character's press markers, as its catalog keeps them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct OwnMarkers {
    pub(crate) feeds: Vec<PressMarkerFeed>,
    pub(crate) ways: Vec<MoveWay>,
    pub(crate) ranges: Vec<StateRange>,
    /// The markers a check reads out, each once and in order: every feed's own and the others its
    /// way asks. A fight looks through its effects for these on every tick, so the list is made
    /// once, here, and not out of the feeds each time.
    pub(crate) followed: Vec<i32>,
    pub(crate) coverage: OwnMarkerCoverage,
}

impl OwnMarkers {
    /// Bytes the tables take, inline and on the heap, for whoever measures.
    pub fn bytes(&self) -> usize {
        use std::mem::size_of;
        size_of::<Self>()
            + self.feeds.len() * size_of::<PressMarkerFeed>()
            + self.ways.len() * size_of::<MoveWay>()
            + self.ranges.len() * size_of::<StateRange>()
            + self.followed.len() * size_of::<i32>()
    }

    pub fn coverage(&self) -> OwnMarkerCoverage {
        self.coverage
    }

    /// Reads `analysis`'s markers of a character whose commands are `commands` and whose moves are
    /// `moves`, laying each way out with `lay_out`.
    pub(crate) fn read(
        analysis: &MarkerAnalysis,
        commands: &CommandList,
        moves: &[MoveProfile],
        mut lay_out: impl FnMut(&mugen_states::Requirements, &mut Vec<StateRange>) -> MoveWay,
    ) -> Self {
        let mut markers = Self {
            coverage: OwnMarkerCoverage {
                rules: analysis.rules.len() as u32,
                ..OwnMarkerCoverage::default()
            },
            ..Self::default()
        };
        for entry in &analysis.entries {
            let fed = moves.iter().position(|profile| profile.state == entry.destination);
            for way in &entry.ways {
                markers.coverage.entry_ways += 1;
                let Some(move_index) = fed else {
                    markers.coverage.no_move += 1;
                    continue;
                };
                let asked: Vec<i32> = way
                    .atoms
                    .iter()
                    .filter_map(|atom| match atom {
                        MarkerAtom::Marker { id, out: true } => Some(*id),
                        _ => None,
                    })
                    .collect();
                let press = asked
                    .iter()
                    .find_map(|id| press_marker(&analysis.rules, *id, commands).map(|press| (*id, press)));
                let Some((marker, press)) = press else {
                    markers.coverage.not_a_press += 1;
                    continue;
                };
                let others: Vec<i32> = asked.iter().copied().filter(|id| *id != marker).collect();
                if others.len() > MOST_OTHER_MARKERS {
                    markers.coverage.too_many_markers += 1;
                    continue;
                }
                let mut kept_others = [0; MOST_OTHER_MARKERS];
                kept_others[..others.len()].copy_from_slice(&others);
                let mut other_buttons = [ButtonSet::EMPTY; MOST_OTHER_MARKERS];
                for (place, id) in others.iter().enumerate() {
                    if let Some(other) = press_marker(&analysis.rules, *id, commands) {
                        other_buttons[place] = other.button;
                    }
                }
                // What else the way asks of markers and commands can only keep it from passing, and
                // is read as maybe: only what isn't read at all leaves it uncertain.
                let unread = way.atoms.iter().any(|atom| matches!(atom, MarkerAtom::Unread));
                let with_command = entry.command_names.contains(&press.command);
                let first_way = markers.ways.len() as u32;
                markers.ways.push(lay_out(&way.rest, &mut markers.ranges));
                markers.feeds.push(PressMarkerFeed {
                    marker,
                    move_index: move_index as u16,
                    button: press.button,
                    press_true_for: press.true_for,
                    life: press.life,
                    lengthened: press.lengthened,
                    with_command,
                    unread,
                    others: kept_others,
                    other_count: others.len() as u8,
                    other_buttons,
                    first_way,
                    way_count: 1,
                });
                markers.coverage.fed += 1;
            }
        }
        markers.followed = markers
            .feeds
            .iter()
            .flat_map(|feed| {
                std::iter::once(feed.marker).chain(feed.others[..feed.other_count as usize].iter().copied())
            })
            .collect();
        markers.followed.sort_unstable();
        markers.followed.dedup();
        markers
    }
}

/// What makes a press marker: the button, the command heard, how long that stays true, the life.
#[derive(Clone, Copy, Debug)]
struct PressMaker {
    button: ButtonSet,
    command: u16,
    true_for: u8,
    life: u8,
    lengthened: bool,
}

/// The press `id` remembers, when every rule of the negative states that makes it does so on the
/// press of one attack button (heard by its player or by a helper that hears its buttons) and asks
/// nothing else but that the player isn't in a hit pause or has none out already, with a life
/// written as a number. `None` for any other marker.
fn press_marker(rules: &[MarkerRule], id: i32, commands: &CommandList) -> Option<PressMaker> {
    let mut found: Option<PressMaker> = None;
    for rule in rules.iter().filter(|rule| rule.id == id && rule.makes) {
        let MarkerLife::Ticks { ticks, lengthened } = rule.life else {
            return None;
        };
        if rule.more_than_kept || !(0..=LONGEST_KEPT_LIFE).contains(&ticks) {
            return None;
        }
        for way in &rule.ways {
            let mut command = None;
            for atom in way {
                match atom {
                    MarkerAtom::Command { name, wanted: true, .. } if command.is_none() => command = Some(*name),
                    MarkerAtom::HitPause { wanted: false } => {}
                    MarkerAtom::Marker { id: own, out: false } if *own == id => {}
                    _ => return None,
                }
            }
            let name = command?;
            let button = one_button_press(commands, name)?;
            let true_for = commands.one_steps_of(name)?.true_for;
            let maker = PressMaker {
                button,
                command: name,
                true_for,
                life: ticks as u8,
                lengthened,
            };
            match found {
                Some(known) if known.button != button => return None,
                Some(known) => {
                    found = Some(PressMaker {
                        true_for: known.true_for.max(true_for),
                        ..known
                    })
                }
                None => found = Some(maker),
            }
        }
    }
    found
}

/// The one attack button every command of `name` is a press of.
fn one_button_press(commands: &CommandList, name: u16) -> Option<ButtonSet> {
    let read = commands.one_steps_of(name)?;
    let mut button = None;
    for step in &read.steps[..read.count as usize] {
        let OneStep::Press(pressed) = step else {
            return None;
        };
        let one = ATTACK_BUTTONS
            .iter()
            .find(|attack| *pressed == ButtonSet::EMPTY.with(**attack))?;
        let one = ButtonSet::EMPTY.with(*one);
        if button.is_some_and(|known| known != one) {
            return None;
        }
        button = Some(one);
    }
    button
}

impl MoveCatalog {
    /// The character's press markers.
    pub fn own_markers(&self) -> &OwnMarkers {
        &self.own_markers
    }

    /// The entries fed by a press marker.
    pub fn press_marker_feeds(&self) -> &[PressMarkerFeed] {
        &self.own_markers.feeds
    }

    /// Whether a check reads the character's marker `id` out.
    pub fn followed_marker(&self, id: i32) -> bool {
        self.own_markers.followed.binary_search(&id).is_ok()
    }

    /// The ways in of `feed`.
    pub fn ways_of_feed(&self, feed: &PressMarkerFeed) -> &[MoveWay] {
        let first = feed.first_way as usize;
        &self.own_markers.ways[first..first + feed.way_count as usize]
    }

    /// Whether `way`, one of a feed's, can be made from state `number`.
    pub fn feed_way_allows_state(&self, way: &MoveWay, number: i32) -> bool {
        let first = way.first_range as usize;
        let ranges = &self.own_markers.ranges;
        let allowed = &ranges[first..first + way.allowed_count as usize];
        let refused_from = first + way.allowed_count as usize;
        let refused = &ranges[refused_from..refused_from + way.refused_count as usize];
        let is_allowed = allowed.is_empty() || allowed.iter().any(|range| range.contains(number));
        is_allowed && !refused.iter().any(|range| range.contains(number))
    }
}
