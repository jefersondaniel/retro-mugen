//! [`StagePlayer`]: where a player starts on a stage.

use mugen_text::{TextSection, ValueSource};

use crate::default_scale::scaled_default;

/// How many players a stage says where to put.
pub const PLAYER_COUNT: usize = 4;

/// `p1startx` and `p2startx`, as distances from the middle, when a stage doesn't say, for a
/// stage of the default `localcoord`.
const DEFAULT_START_DISTANCE: i32 = 70;
/// Facing right, as `p1facing` writes it. Every player a stage doesn't give a facing faces as
/// its side does: the first side right and the second left, so they face each other.
const FACING_RIGHT: i32 = 1;
/// Players take sides in turn by number: odd numbers on the first side, even on the second.
const SIDE_COUNT: usize = 2;
const FIRST_SIDE_REMAINDER: usize = 1;
/// How much further out than their partners the third and fourth players start when a stage
/// doesn't say, for a stage of the default `localcoord`. Follows Ikemen-GO.
const PARTNER_DISTANCE: i32 = 25;

/// One player's part of `[PlayerInfo]`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct StagePlayer {
    pub start_x: i32,
    pub start_y: i32,
    pub start_z: i32,
    /// `1` faces right, `-1` left.
    pub facing: i32,
}

impl StagePlayer {
    /// Reads every player of a stage `local_width` wide, whose distances when it doesn't say grow
    /// with it. Unless the stage says otherwise, the third starts further out than the first
    /// and the fourth than the second, at their partner's height and depth, facing as their side
    /// does. Follows Ikemen-GO.
    pub fn read_all(section: &TextSection, local_width: u32) -> [Self; PLAYER_COUNT] {
        let start_distance = scaled_default(DEFAULT_START_DISTANCE, local_width);
        let partner_distance = scaled_default(PARTNER_DISTANCE, local_width);
        let start = |start_x, facing| Self {
            start_x,
            start_y: 0,
            start_z: 0,
            facing,
        };
        let first = Self::read(section, 1, start(-start_distance, unwritten_facing(1)));
        let second = Self::read(section, 2, start(start_distance, unwritten_facing(2)));
        let behind = |partner: Self, further_out: i32, facing: i32| Self {
            start_x: partner.start_x + further_out,
            facing,
            ..partner
        };
        [
            first,
            second,
            Self::read(section, 3, behind(first, -partner_distance, FACING_RIGHT)),
            Self::read(section, 4, behind(second, partner_distance, -FACING_RIGHT)),
        ]
    }

    /// Reads a player's keys, with `default` for those that aren't given.
    fn read(section: &TextSection, player: usize, default: Self) -> Self {
        Self {
            start_x: section.get_or(&format!("p{player}startx"), default.start_x),
            start_y: section.get_or(&format!("p{player}starty"), default.start_y),
            start_z: section.get_or(&format!("p{player}startz"), default.start_z),
            facing: section.get_or(&format!("p{player}facing"), default.facing),
        }
    }
}

/// `p1facing` or `p2facing` when a stage doesn't write it: as the player's side does, right for
/// the first and left for the second, as the third and fourth face when it doesn't write theirs.
/// Our own rule: Ikemen-GO gives the third and fourth a facing by side but leaves the first two
/// at 0, which faces neither way, and the documentation gives no default.
fn unwritten_facing(player: usize) -> i32 {
    if player % SIDE_COUNT == FIRST_SIDE_REMAINDER {
        FACING_RIGHT
    } else {
        -FACING_RIGHT
    }
}

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;

    #[test]
    fn the_third_and_fourth_start_behind_their_partners() {
        let file = TextFile::parse(
            "[PlayerInfo]\np1startx = -70\np1starty = 2\np1facing = 1\np2startx = 70\np2facing = -1\np4startx = 200\np4facing = 1\n",
        );
        let players = StagePlayer::read_all(file.section("PlayerInfo").unwrap(), 320);
        assert_eq!((players[0].start_x, players[0].start_y, players[0].facing), (-70, 2, 1));
        assert_eq!(
            players[2],
            StagePlayer {
                start_x: -95,
                start_y: 2,
                start_z: 0,
                facing: 1,
            },
            "further out than the first, at its height"
        );
        assert_eq!((players[3].start_x, players[3].facing), (200, 1));
        assert_eq!(players[1].facing, -1);
    }

    #[test]
    fn the_third_and_fourth_face_as_their_side_does_and_keep_their_partners_depth() {
        let file = TextFile::parse("[PlayerInfo]\np1facing = -1\np1startz = 3\np2facing = 1\n");
        let players = StagePlayer::read_all(file.section("PlayerInfo").unwrap(), 320);
        assert_eq!((players[2].facing, players[2].start_z), (1, 3));
        assert_eq!(players[3].facing, -1);
    }

    #[test]
    fn a_stage_that_doesnt_say_has_them_face_each_other() {
        let players = StagePlayer::read_all(TextFile::parse("").section_or_empty("PlayerInfo"), 320);
        assert_eq!(players[0].start_x, -70);
        assert_eq!(players[1].start_x, 70);
        assert_eq!((players[3].start_x, players[3].facing), (95, -1));
        assert_eq!(players[0].facing, 1, "the first faces right");
        assert_eq!(players[1].facing, -1, "the second left");
        assert_eq!(players[2].facing, 1);
        let one_written = TextFile::parse("[PlayerInfo]\np1facing = -1\n");
        let players = StagePlayer::read_all(one_written.section("PlayerInfo").unwrap(), 320);
        assert_eq!((players[0].facing, players[1].facing), (-1, -1), "each on its own");
    }

    #[test]
    fn a_larger_stage_starts_them_further_apart() {
        let players = StagePlayer::read_all(TextFile::parse("").section_or_empty("PlayerInfo"), 1280);
        let starts = players.map(|player| player.start_x);
        assert_eq!(starts, [-280, 280, -380, 380]);
    }
}
