//! [`EndlessTeam`]: survival's computer team as a match goes on, the member fighting for it and
//! the one waiting, which whoever runs the fight gives it.
//!
//! The next member is drawn ahead, so that its character can be read while the round before is
//! fought: it is given to the fight as soon as the one before it comes in, and its characters are
//! read into the seat after the fighting member's (see [`EndlessSeats`](crate::EndlessSeats)). A
//! third seat keeps the member before the one fighting, so that a rollback reaching back over a
//! member coming in still finds it.

use crate::{Controller, TeamMember, MOST_ROOTS_A_SIDE};

/// How many members' characters an endless team keeps: the one fighting, the next, and the one
/// before, whose seat is only read into again a whole round after it went.
pub const ENDLESS_SEATS: usize = 3;

/// One member of an endless team, as it is given to the fight: the palette of each of its
/// players, from 1, and who plays each, its leader's first. Its characters are those of its
/// seat.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EndlessMember {
    pub palette_numbers: [i32; MOST_ROOTS_A_SIDE],
    pub controllers: [Controller; MOST_ROOTS_A_SIDE],
}

impl EndlessMember {
    /// The member as its player at `index_on_side`, whose character is `character`.
    pub fn as_member(&self, index_on_side: usize, character: usize) -> TeamMember {
        TeamMember {
            character,
            palette_number: self.palette_numbers[index_on_side],
            controller: self.controllers[index_on_side],
        }
    }
}

/// Where survival's computer team is in its match: its member fighting, how many came before it,
/// and the member waiting to come in once it is beaten, when it has been given. A plain value,
/// which a rollback copies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EndlessTeam {
    pub fighting: EndlessMember,
    /// The fighting member's number, from 0 for the first: its seat is this number's place
    /// among the seats.
    pub fighting_number: u32,
    pub next: Option<EndlessMember>,
}

impl EndlessTeam {
    /// A team whose first member is `first`, waiting for its next.
    pub fn new(first: EndlessMember) -> Self {
        Self {
            fighting: first,
            fighting_number: 0,
            next: None,
        }
    }

    /// The number of the member waiting, or to be given: the one after the fighting member.
    pub fn next_number(&self) -> u32 {
        self.fighting_number + 1
    }

    /// The seat of the member numbered `number`.
    pub fn seat_of(number: u32) -> usize {
        number as usize % ENDLESS_SEATS
    }

    /// The fighting member is beaten: the next comes in. Without one given, the same member comes
    /// in again as a new one.
    pub(crate) fn bring_in_next(&mut self) {
        if let Some(next) = self.next.take() {
            self.fighting = next;
        }
        self.fighting_number += 1;
    }
}

crate::digest_fields!(EndlessMember {
    palette_numbers,
    controllers
});
crate::digest_fields!(EndlessTeam {
    fighting,
    fighting_number,
    next
});

#[cfg(test)]
mod tests {
    use super::*;

    fn member(level: i32) -> EndlessMember {
        EndlessMember {
            palette_numbers: [1, 2],
            controllers: [Controller::Computer { level }; MOST_ROOTS_A_SIDE],
        }
    }

    #[test]
    fn members_take_the_seats_in_turn_and_the_next_comes_in() {
        let mut team = EndlessTeam::new(member(1));
        assert_eq!(team.next_number(), 1);
        team.next = Some(member(2));
        team.bring_in_next();
        assert_eq!((team.fighting, team.fighting_number, team.next), (member(2), 1, None));
        team.bring_in_next();
        assert_eq!(team.fighting, member(2), "none given: the same again");
        assert_eq!((0..5).map(EndlessTeam::seat_of).collect::<Vec<_>>(), [0, 1, 2, 0, 1]);
        assert_eq!(
            member(3).as_member(1, 7),
            TeamMember {
                character: 7,
                palette_number: 2,
                controller: Controller::Computer { level: 3 }
            }
        );
    }
}
