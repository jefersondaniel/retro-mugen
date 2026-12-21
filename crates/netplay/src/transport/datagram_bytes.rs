//! [`DatagramBytes`]: one datagram, in a fixed array, so it is made, queued and carried without
//! allocating.

use std::fmt;

use crate::rollback::LARGEST_DATAGRAM;

/// The most bytes a datagram holds: the session's largest.
pub const DATAGRAM_CAPACITY: usize = LARGEST_DATAGRAM;

/// The bytes of one datagram.
#[derive(Clone, Copy)]
pub struct DatagramBytes {
    length: usize,
    bytes: [u8; DATAGRAM_CAPACITY],
}

impl DatagramBytes {
    /// A datagram of no bytes.
    pub const fn new() -> Self {
        Self {
            length: 0,
            bytes: [0; DATAGRAM_CAPACITY],
        }
    }

    /// The datagram of `bytes`, or nothing when they are more than [`DATAGRAM_CAPACITY`]: no
    /// datagram that long is ever sent, so a host drops what it cannot hold.
    pub fn from_slice(bytes: &[u8]) -> Option<Self> {
        let mut datagram = Self::new();
        datagram.bytes.get_mut(..bytes.len())?.copy_from_slice(bytes);
        datagram.length = bytes.len();
        Some(datagram)
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    pub fn len(&self) -> usize {
        self.length
    }

    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// Every byte the datagram has room for, to be written before [`set_length`](Self::set_length).
    pub(crate) fn capacity_mut(&mut self) -> &mut [u8; DATAGRAM_CAPACITY] {
        &mut self.bytes
    }

    pub(crate) fn set_length(&mut self, length: usize) {
        self.length = length.min(DATAGRAM_CAPACITY);
    }
}

impl Default for DatagramBytes {
    fn default() -> Self {
        Self::new()
    }
}

impl PartialEq for DatagramBytes {
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl Eq for DatagramBytes {}

impl fmt::Debug for DatagramBytes {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_tuple("DatagramBytes").field(&self.as_slice()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_up_to_its_capacity() {
        assert_eq!(DatagramBytes::from_slice(&[1, 2, 3]).unwrap().as_slice(), [1, 2, 3]);
        assert!(DatagramBytes::from_slice(&[0; DATAGRAM_CAPACITY]).is_some());
        assert!(DatagramBytes::from_slice(&[0; DATAGRAM_CAPACITY + 1]).is_none());
    }
}
