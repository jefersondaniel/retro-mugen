//! What a computer player is told of its own player's press markers: the markers a press of its
//! buttons leaves, which its character's own entries read. They are its own state, which it may
//! read, and what the fair-play check of a way's presses reads them by
//! ([`crate::planner`]'s `press_markers`).

/// How many of its own markers a decision is told of at most: more than a character keeps out at
/// once but rarely. Those past it aren't told.
pub const MOST_MARKERS_TOLD: usize = 48;
/// The last laid tick of a marker that stays until something removes it.
pub const OUT_UNTIL_REMOVED: i32 = i32::MAX;

/// One of the computer player's own markers out at the decision: its id, and the last laid tick
/// (0 being the decision's) the entries read it on, as things stand.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MarkerOut {
    pub id: i32,
    pub last_read: i32,
}

/// What the fight tells a deciding computer player of its own player: its markers out, and its
/// hit pause. Nothing, where it isn't told.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MarkersOut {
    pub markers: [MarkerOut; MOST_MARKERS_TOLD],
    pub count: u8,
    /// Ticks of hit pause its player has left.
    pub hit_pause: i32,
}

impl Default for MarkersOut {
    fn default() -> Self {
        Self::NONE
    }
}

impl MarkersOut {
    pub const NONE: Self = Self {
        markers: [MarkerOut { id: 0, last_read: 0 }; MOST_MARKERS_TOLD],
        count: 0,
        hit_pause: 0,
    };

    /// A marker with `id`, read until `last_read`, taken in: the latest of those with one id is kept.
    pub fn take(&mut self, id: i32, last_read: i32) {
        let count = self.count as usize;
        if let Some(known) = self.markers[..count].iter_mut().find(|known| known.id == id) {
            known.last_read = known.last_read.max(last_read);
        } else if count < MOST_MARKERS_TOLD {
            self.markers[count] = MarkerOut { id, last_read };
            self.count += 1;
        }
    }

    /// The last laid tick the marker `id` is read on, if it is out.
    pub fn last_read_of(&self, id: i32) -> Option<i32> {
        self.markers[..self.count as usize]
            .iter()
            .find(|known| known.id == id)
            .map(|known| known.last_read)
    }
}
