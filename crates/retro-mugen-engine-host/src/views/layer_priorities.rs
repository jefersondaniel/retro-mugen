//! [`LayerPriorities`]: the drawing order of engine layers.

/// Hands out engine layer priorities in the order layers are made: each new
/// layer draws over the ones before it. Priorities are shared only by layers whose
/// items must sort together, through [`last`](Self::last): layers that share one
/// interleave their items by `z`, which splits them into more draw calls and
/// rebuilds them when an item lands between another layer's items.
pub(crate) struct LayerPriorities {
    next: i32,
    /// Past the last it may hand out: the end of the priorities set aside for it, if they were.
    end: i32,
}

impl Default for LayerPriorities {
    fn default() -> Self {
        Self::starting_at(0)
    }
}

impl LayerPriorities {
    /// Priorities from `first` up, for a view drawn over the ones handed out from 0.
    pub(crate) fn starting_at(first: i32) -> Self {
        Self {
            next: first,
            end: i32::MAX,
        }
    }

    pub(crate) fn next(&mut self) -> i32 {
        debug_assert!(self.next < self.end, "more layers than the priorities set aside");
        let priority = self.next;
        self.next += 1;
        priority
    }

    /// Sets the next `count` priorities aside, for the counter given back to hand out, and goes on
    /// past them: for layers made after those this counter hands out next that draw under them.
    pub(crate) fn set_aside(&mut self, count: i32) -> Self {
        let set_aside = Self {
            next: self.next,
            end: self.next + count,
        };
        self.next += count;
        set_aside
    }

    /// The priority handed out last, for a layer whose items sort among that one's.
    pub(crate) fn last(&self) -> i32 {
        self.next - 1
    }
}
