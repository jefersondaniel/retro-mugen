//! [`TransportQueue`]: one of the desk's two bounded queues.

use std::collections::VecDeque;

/// What a queue needs to know of what it holds: whether it may be dropped to make room.
pub(crate) trait Droppable {
    /// Datagrams repeat what came before, so losing the oldest costs nothing a datagram lost on
    /// the way would not.
    fn is_datagram(&self) -> bool;
}

/// A full queue.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TransportDeskFull;

/// A queue of at most `capacity` items, made with room for all of them so that it never
/// allocates again.
pub(crate) struct TransportQueue<Item> {
    items: VecDeque<Item>,
    capacity: usize,
}

impl<Item: Droppable> TransportQueue<Item> {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            items: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    /// Adds `item` at the back. A full queue drops its oldest datagram to make room for a new
    /// datagram, and refuses anything else.
    pub(crate) fn push(&mut self, item: Item) -> Result<(), TransportDeskFull> {
        if self.items.len() >= self.capacity {
            let oldest_datagram = self.items.iter().position(Droppable::is_datagram);
            match oldest_datagram {
                Some(index) if item.is_datagram() => {
                    self.items.remove(index);
                }
                _ => return Err(TransportDeskFull),
            }
        }
        self.items.push_back(item);
        Ok(())
    }

    pub(crate) fn pop(&mut self) -> Option<Item> {
        self.items.pop_front()
    }

    pub(crate) fn len(&self) -> usize {
        self.items.len()
    }
}
