//! [`PlayerSlots`]: every player of a fight, the root players and their helpers, each in a slot
//! that lasts the whole match.

use std::ops::{Deref, DerefMut};

use mugen_commands::CommandRoom;

use crate::team::leader_slot;
use crate::{Player, MOST_ROOT_PLAYERS};

/// The most helpers a fight can have at once, what `mugen.cfg`'s `HelperMax` is cut to.
pub const MOST_HELPERS: usize = 56;
/// The fewest, what a smaller `HelperMax` is raised to.
pub const FEWEST_HELPERS: usize = 4;
/// Every slot a fight can have: its root players, then the helpers.
pub const MOST_PLAYER_SLOTS: usize = MOST_ROOT_PLAYERS + MOST_HELPERS;

/// Something true or not of each slot, for a tick: room for the most a fight can have, so that it
/// lives on the stack.
pub(crate) type SlotFlags = [bool; MOST_PLAYER_SLOTS];

/// Every player of a fight, in slots made when the match starts: one for each root player, in the
/// order they are made (the first side's, then the second side's), then one for each helper
/// `HelperMax` allows. How many root players there are is fixed for the match. A helper takes the first free slot.
/// Slot order is storage only: a slot freed by a helper that went is taken by the next one made, so
/// where the order players were made in matters, as for which helper `helper` names, it goes by
/// their `ID`s, which only go up in a match.
///
/// A slot keeps its room when its helper goes, so making helpers allocates nothing, and a save
/// copies only the slots in use: what a free slot holds means nothing, and isn't compared either.
#[derive(Debug)]
pub struct PlayerSlots {
    slots: Vec<Player>,
    /// How many of the first slots are root players'.
    root_count: usize,
    /// One past the last slot in use. Going through players stops here, so free slots past the
    /// last helper cost nothing: a player is several kilobytes, and reading whether each of
    /// the 56 free slots is in use costs a cache miss apiece on the slowest targets.
    reach: usize,
}

impl PlayerSlots {
    /// The root players, in slot order, and room for `helpers` more, each with room for `cells`
    /// cells and `command_room` for the commands of any character in the fight.
    pub fn new(
        roots: impl IntoIterator<Item = Player>,
        helpers: usize,
        cells: usize,
        command_room: CommandRoom,
    ) -> Self {
        let mut slots = Vec::with_capacity(MOST_ROOT_PLAYERS + helpers);
        slots.extend(roots);
        let root_count = slots.len();
        assert!(
            root_count <= MOST_ROOT_PLAYERS,
            "at most {MOST_ROOT_PLAYERS} root players"
        );
        slots.extend((0..helpers).map(|_| Player::free_slot(cells, root_count, command_room)));
        Self {
            slots,
            root_count,
            reach: root_count,
        }
    }

    /// Room in every slot, in use or not, for `cells` cells and the commands of `command_room`,
    /// one list for each root player, as for a character that comes in once the fight has
    /// started. Allocates only for more than a slot had room for: it is for loading, never for a
    /// fight's tick.
    pub(crate) fn make_room(&mut self, cells: usize, command_room: CommandRoom) {
        let list_count = self.root_count;
        for player in &mut self.slots {
            player.cells.reserve(cells.saturating_sub(player.cells.len()));
            player.commands.make_room(list_count, command_room);
        }
    }

    /// How many root players there are, in the first slots.
    pub fn root_count(&self) -> usize {
        self.root_count
    }

    /// One past the last slot in use: every slot in use is before it.
    pub fn reach(&self) -> usize {
        self.reach
    }

    /// The slots before [`reach`](Self::reach), in use or not.
    pub fn reached(&self) -> &[Player] {
        &self.slots[..self.reach]
    }

    pub fn reached_mut(&mut self) -> &mut [Player] {
        &mut self.slots[..self.reach]
    }

    /// Says that `slot` has just been taken.
    pub(crate) fn taken(&mut self, slot: usize) {
        self.reach = self.reach.max(slot + 1);
    }

    /// Says that slots have just been freed: the reach comes back to the last one in use.
    pub(crate) fn freed(&mut self) {
        while self.reach > self.root_count && !self.slots[self.reach - 1].in_use {
            self.reach -= 1;
        }
    }

    /// The root players, in slot order.
    pub fn roots(&self) -> &[Player] {
        &self.slots[..self.root_count]
    }

    pub fn roots_mut(&mut self) -> &mut [Player] {
        &mut self.slots[..self.root_count]
    }

    /// The slots of the helpers there is room for.
    pub fn helper_slots(&self) -> std::ops::Range<usize> {
        self.root_count..self.slots.len()
    }

    /// The slot of `side`'s leader, its first root player.
    pub fn leader_of(&self, side: usize) -> usize {
        leader_slot(self.roots(), side)
    }

    /// The slot of `side`'s first root player still in the fight, or its leader when none is.
    pub fn first_root_of(&self, side: usize) -> usize {
        self.roots()
            .iter()
            .position(|root| root.side == side && root.in_use)
            .unwrap_or_else(|| self.leader_of(side))
    }

    /// The root player of the player in `slot`: itself for a root player, else the one whose
    /// helper it is.
    pub fn root_slot_of(&self, slot: usize) -> usize {
        self.slots[slot].helper.map_or(slot, |helper| helper.root)
    }

    /// The slots of everyone in the fight, in slot order.
    pub fn in_use(&self) -> impl Iterator<Item = usize> + '_ {
        self.reached()
            .iter()
            .enumerate()
            .filter(|(_, player)| player.in_use)
            .map(|(slot, _)| slot)
    }

    /// Everyone in the fight, in slot order.
    pub fn players_in_use(&self) -> impl Iterator<Item = &Player> {
        self.reached().iter().filter(|player| player.in_use)
    }

    /// The player that made the helper in `slot`, while it is still in the fight.
    pub fn parent_of(&self, slot: usize) -> Option<usize> {
        let helper = self.slots[slot].helper?;
        let parent = &self.slots[helper.parent];
        (parent.in_use && parent.cells[mugen_expressions::cell::ID] == helper.parent_id).then_some(helper.parent)
    }

    /// Whose palette effects and remaps the player in `slot` shows: its own, or for a helper
    /// without `ownpal`, its parent's, and so on up. Once a parent has gone, its helper goes on
    /// with the one it showed through it, while that one is in the fight
    /// ([`Helper::follows_colors_of`](crate::Helper::follows_colors_of)).
    pub fn palette_owner(&self, slot: usize) -> usize {
        let mut owner = slot;
        while let Some(helper) = self.slots[owner].helper.filter(|helper| !helper.own_palette) {
            let next = self
                .parent_of(owner)
                .or_else(|| helper.follows_colors_of.and_then(|followed| followed.in_fight(self)));
            match next {
                Some(next) => owner = next,
                None => break,
            }
        }
        owner
    }

    /// How many helpers there is room for.
    pub fn helper_room(&self) -> usize {
        self.slots.len() - self.root_count
    }

    /// One player to read and another to change.
    pub(crate) fn read_and_write(&mut self, read: usize, written: usize) -> (&Player, &mut Player) {
        assert_ne!(read, written, "two players");
        if read < written {
            let (before, after) = self.slots.split_at_mut(written);
            (&before[read], &mut after[0])
        } else {
            let (before, after) = self.slots.split_at_mut(read);
            (&after[0], &mut before[written])
        }
    }

    /// The first free slot, if any.
    pub fn free_slot(&self) -> Option<usize> {
        self.helper_slots().find(|slot| !self.slots[*slot].in_use)
    }
}

impl Deref for PlayerSlots {
    type Target = [Player];

    fn deref(&self) -> &[Player] {
        &self.slots
    }
}

impl DerefMut for PlayerSlots {
    fn deref_mut(&mut self) -> &mut [Player] {
        &mut self.slots
    }
}

/// Whether a slot holds someone.
fn holds_someone(player: &&Player) -> bool {
    player.in_use
}

impl<'a> IntoIterator for &'a PlayerSlots {
    type Item = &'a Player;
    type IntoIter = std::iter::Filter<std::slice::Iter<'a, Player>, fn(&&'a Player) -> bool>;

    /// Everyone in the fight, in slot order. Indexing, and `iter`, reach free slots too.
    fn into_iter(self) -> Self::IntoIter {
        self.reached().iter().filter(holds_someone)
    }
}

impl Clone for PlayerSlots {
    fn clone(&self) -> Self {
        Self {
            slots: self.slots.clone(),
            root_count: self.root_count,
            reach: self.reach,
        }
    }

    /// Copies the slots in use and frees the others, which keep their room, so saving over an
    /// older copy of the same match allocates nothing.
    fn clone_from(&mut self, source: &Self) {
        if self.slots.len() != source.slots.len() || self.root_count != source.root_count {
            *self = source.clone();
            return;
        }
        // Slots past both reaches are free in both.
        let reach = self.reach.max(source.reach);
        self.reach = source.reach;
        for (player, saved) in self.slots[..reach].iter_mut().zip(&source.slots[..reach]) {
            if saved.in_use {
                player.clone_from(saved);
            } else {
                player.in_use = false;
            }
        }
    }
}

/// Free slots are the same whatever they still hold.
impl PartialEq for PlayerSlots {
    fn eq(&self, other: &Self) -> bool {
        self.slots.len() == other.slots.len()
            && self.root_count == other.root_count
            && self
                .slots
                .iter()
                .zip(&other.slots)
                .all(|(first, second)| match (first.in_use, second.in_use) {
                    (true, true) => first == second,
                    (false, false) => true,
                    _ => false,
                })
    }
}

/// As a save copies them and as they are compared: a free slot only as free, since what it still
/// holds means nothing.
impl crate::StateDigest for PlayerSlots {
    fn digest_into(&self, hasher: &mut crate::StateHasher) {
        let Self {
            slots,
            root_count,
            reach,
        } = self;
        slots.len().digest_into(hasher);
        for player in slots {
            if player.in_use {
                player.digest_into(hasher);
            } else {
                false.digest_into(hasher);
            }
        }
        root_count.digest_into(hasher);
        reach.digest_into(hasher);
    }
}

#[cfg(test)]
mod tests {
    use mugen_expressions::cell;

    use super::*;
    use crate::{Helper, PlayerInSlot};

    const ROOT: usize = 0;
    const ROOT_ID: i32 = 1;
    const HELPER_ROOM: usize = 3;
    const PARENT: usize = 1;
    const CHILD: usize = 2;
    const GRANDCHILD: usize = 3;

    /// A root player and room for [`HELPER_ROOM`] helpers.
    fn slots() -> PlayerSlots {
        let mut root = Player::default();
        root.cells[cell::ID] = ROOT_ID;
        PlayerSlots::new([root], HELPER_ROOM, cell::FIRST_COMMAND, CommandRoom::default())
    }

    /// A helper of the player in `parent` in `slot`, with an `ID` no one has had.
    fn make_helper(players: &mut PlayerSlots, slot: usize, parent: usize, own_palette: bool) {
        let newest_id = players
            .iter()
            .filter_map(|player| player.cells.get(cell::ID).copied())
            .max()
            .unwrap_or(ROOT_ID);
        let mut helper = Player::default();
        helper.cells[cell::ID] = newest_id + 1;
        helper.helper = Some(Helper {
            id: 0,
            parent,
            parent_id: players[parent].cells[cell::ID],
            root: ROOT,
            helper_type: Default::default(),
            key_control: false,
            own_palette,
            follows_colors_of: None,
            born: 0,
        });
        players[slot] = helper;
        players.taken(slot);
    }

    fn follow(players: &mut PlayerSlots, slot: usize, followed: usize) {
        let followed = PlayerInSlot::of(players, followed);
        if let Some(helper) = &mut players[slot].helper {
            helper.follows_colors_of = Some(followed);
        }
    }

    #[test]
    fn a_helper_without_its_own_palette_shows_the_colours_of_the_nearest_owner_up() {
        let mut players = slots();
        make_helper(&mut players, PARENT, ROOT, false);
        make_helper(&mut players, CHILD, PARENT, false);
        assert_eq!(players.palette_owner(CHILD), ROOT);
        assert_eq!(players.palette_owner(ROOT), ROOT);
        make_helper(&mut players, PARENT, ROOT, true);
        make_helper(&mut players, CHILD, PARENT, false);
        assert_eq!(players.palette_owner(CHILD), PARENT, "its parent's own palette");
        make_helper(&mut players, CHILD, PARENT, true);
        assert_eq!(players.palette_owner(CHILD), CHILD, "its own palette");
    }

    #[test]
    fn once_its_parent_goes_a_helper_shows_whom_it_follows_while_that_one_stays() {
        let mut players = slots();
        make_helper(&mut players, PARENT, ROOT, true);
        make_helper(&mut players, CHILD, PARENT, false);
        make_helper(&mut players, GRANDCHILD, CHILD, false);
        players[CHILD].in_use = false;
        assert_eq!(players.palette_owner(GRANDCHILD), GRANDCHILD, "following no one");
        follow(&mut players, GRANDCHILD, PARENT);
        assert_eq!(players.palette_owner(GRANDCHILD), PARENT);
        players[PARENT].in_use = false;
        assert_eq!(
            players.palette_owner(GRANDCHILD),
            GRANDCHILD,
            "the one it followed has gone"
        );
        make_helper(&mut players, PARENT, ROOT, true);
        assert_eq!(
            players.palette_owner(GRANDCHILD),
            GRANDCHILD,
            "whoever takes the slot after isn't followed"
        );
    }

    #[test]
    fn a_helper_shows_through_its_parent_whom_its_parent_follows() {
        let mut players = slots();
        make_helper(&mut players, PARENT, ROOT, false);
        make_helper(&mut players, CHILD, PARENT, false);
        make_helper(&mut players, GRANDCHILD, CHILD, false);
        players[PARENT].in_use = false;
        follow(&mut players, CHILD, ROOT);
        assert_eq!(players.palette_owner(GRANDCHILD), ROOT, "through its parent");
    }
}
