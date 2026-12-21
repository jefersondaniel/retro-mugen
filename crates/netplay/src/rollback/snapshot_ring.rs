//! [`SnapshotRing`]: the saved states a correction restores, made once when the session is.

use crate::rollback::simulation::Simulation;

/// A slot that holds no tick yet.
const NO_TICK: u32 = u32::MAX;

#[derive(Clone)]
struct Snapshot<Saved> {
    /// The tick this is the state before.
    tick: u32,
    saved: Saved,
    /// The digest of this state, taken when the state was saved, if it is one the session
    /// compares.
    digest: Option<u64>,
}

/// Snapshots of the latest ticks: from the session's confirmed tick to its current one, which
/// the prediction window bounds.
#[derive(Clone)]
pub(crate) struct SnapshotRing<Saved> {
    snapshots: Vec<Snapshot<Saved>>,
    mask: u32,
}

impl<Saved> SnapshotRing<Saved> {
    /// Room for at least `ticks` snapshots, rounded up to a power of two so that finding a
    /// tick's slot is a mask.
    pub(crate) fn new<S: Simulation<Saved = Saved>>(ticks: u32, simulation: &S) -> Self {
        let length = ticks.next_power_of_two();
        let snapshots = (0..length)
            .map(|_| Snapshot {
                tick: NO_TICK,
                saved: simulation.new_saved(),
                digest: None,
            })
            .collect();
        Self {
            snapshots,
            mask: length - 1,
        }
    }

    /// Saves `simulation` as the state before `tick`, and its digest if `with_digest`.
    pub(crate) fn save<S: Simulation<Saved = Saved>>(&mut self, tick: u32, simulation: &S, with_digest: bool) {
        let snapshot = &mut self.snapshots[(tick & self.mask) as usize];
        snapshot.tick = tick;
        simulation.save(&mut snapshot.saved);
        snapshot.digest = with_digest.then(|| simulation.digest());
    }

    /// Puts `simulation` back as it was before `tick`, or does nothing and says so when that
    /// snapshot is no longer kept.
    pub(crate) fn restore<S: Simulation<Saved = Saved>>(&self, tick: u32, simulation: &mut S) -> bool {
        let snapshot = &self.snapshots[(tick & self.mask) as usize];
        if snapshot.tick != tick {
            return false;
        }
        simulation.restore(&snapshot.saved);
        true
    }

    /// The digest taken of the state before `tick`, if it is kept.
    pub(crate) fn digest(&self, tick: u32) -> Option<u64> {
        let snapshot = &self.snapshots[(tick & self.mask) as usize];
        if snapshot.tick == tick {
            snapshot.digest
        } else {
            None
        }
    }
}
