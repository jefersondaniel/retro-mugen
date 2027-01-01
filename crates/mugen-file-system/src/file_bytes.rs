//! [`FileBytes`]: the bytes of a file, or of a part of one, shared by everything that reads them.

use std::fmt;
use std::ops::Deref;
use std::sync::{Arc, Weak};

/// What holds a file's bytes: a buffer the host read the file into, or a mapping of the file
/// the system can page out and read again.
type Owner = dyn AsRef<[u8]> + Send + Sync;

/// The bytes of a file, or of a part of one, as the host fetched them. Cloning shares them, and
/// they are freed once the last clone goes. They are held by whatever the host gave, so no
/// file is copied on its way in: a `Vec<u8>` it read into, or any other owner of bytes, such as
/// a memory-mapped file.
#[derive(Clone)]
pub struct FileBytes {
    owner: Arc<Owner>,
    /// Where they start in what `owner` holds.
    start: usize,
    mapped: bool,
}

impl FileBytes {
    /// The bytes `owner` holds in memory, kept by it.
    pub fn new(owner: impl AsRef<[u8]> + Send + Sync + 'static) -> Self {
        Self {
            owner: Arc::new(owner),
            start: 0,
            mapped: false,
        }
    }

    /// The bytes of a file the host mapped: the system reads them in as they are touched and
    /// can drop them again, since the file still holds them, so they aren't memory the game
    /// holds as it holds what it read.
    pub fn mapped(owner: impl AsRef<[u8]> + Send + Sync + 'static) -> Self {
        Self {
            owner: Arc::new(owner),
            start: 0,
            mapped: true,
        }
    }

    /// The bytes from `start` on, or none past the end: shared with these, not copied.
    pub fn from_offset(&self, start: usize) -> Self {
        Self {
            start: self.start + start.min(self.len()),
            ..self.clone()
        }
    }

    /// Whether the bytes are a mapping of the file rather than memory they were read into.
    pub fn is_mapped(&self) -> bool {
        self.mapped
    }

    /// Whether `self` and `other` are the same bytes, not merely equal ones.
    pub fn same_bytes(&self, other: &Self) -> bool {
        let (mine, theirs) = (self.as_ref(), other.as_ref());
        std::ptr::eq(mine.as_ptr(), theirs.as_ptr()) && mine.len() == theirs.len()
    }

    /// A reference that doesn't keep the bytes, to find them again while anything else does.
    pub fn downgrade(&self) -> WeakFileBytes {
        WeakFileBytes {
            owner: Arc::downgrade(&self.owner),
            start: self.start,
            mapped: self.mapped,
        }
    }
}

impl Deref for FileBytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &(*self.owner).as_ref()[self.start..]
    }
}

impl AsRef<[u8]> for FileBytes {
    fn as_ref(&self) -> &[u8] {
        self
    }
}

impl From<Vec<u8>> for FileBytes {
    /// Keeps the vector's own buffer: nothing is copied.
    fn from(bytes: Vec<u8>) -> Self {
        Self::new(bytes)
    }
}

impl From<Arc<[u8]>> for FileBytes {
    fn from(bytes: Arc<[u8]>) -> Self {
        Self::new(bytes)
    }
}

impl From<&[u8]> for FileBytes {
    /// Copies the bytes, for content made in code.
    fn from(bytes: &[u8]) -> Self {
        Self::new(bytes.to_vec())
    }
}

impl<const LENGTH: usize> From<[u8; LENGTH]> for FileBytes {
    fn from(bytes: [u8; LENGTH]) -> Self {
        Self::new(bytes)
    }
}

/// Equal when their bytes are, as for any slice; the same bytes are equal without a look.
impl PartialEq for FileBytes {
    fn eq(&self, other: &Self) -> bool {
        self.same_bytes(other) || **self == **other
    }
}

impl Eq for FileBytes {}

impl fmt::Debug for FileBytes {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "FileBytes({} bytes)", self.len())
    }
}

/// [`FileBytes`] that are found again only while something else holds them.
#[derive(Clone)]
pub struct WeakFileBytes {
    owner: Weak<Owner>,
    start: usize,
    mapped: bool,
}

impl WeakFileBytes {
    /// Whether nothing holds the bytes any more.
    pub fn is_gone(&self) -> bool {
        self.owner.strong_count() == 0
    }

    /// The bytes, while anything holds them.
    pub fn upgrade(&self) -> Option<FileBytes> {
        self.owner.upgrade().map(|owner| FileBytes {
            owner,
            start: self.start,
            mapped: self.mapped,
        })
    }
}

impl fmt::Debug for WeakFileBytes {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let held = self.owner.strong_count() > 0;
        write!(formatter, "WeakFileBytes({})", if held { "held" } else { "gone" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vector_is_kept_as_it_is_and_its_clones_share_it() {
        let vector = vec![1, 2, 3];
        let address = vector.as_ptr();
        let bytes = FileBytes::from(vector);
        let clone = bytes.clone();
        assert_eq!(bytes.as_ptr(), address, "not copied");
        assert!(bytes.same_bytes(&clone));
        assert!(
            !bytes.same_bytes(&FileBytes::from(vec![1, 2, 3])),
            "equal is not the same"
        );
        assert_eq!(&*clone, &[1, 2, 3]);
    }

    #[test]
    fn a_weak_reference_finds_the_bytes_only_while_something_holds_them() {
        let bytes = FileBytes::from(vec![7; 4]);
        let weak = bytes.downgrade();
        assert!(weak.upgrade().is_some_and(|found| found.same_bytes(&bytes)));
        drop(bytes);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn a_later_part_shares_the_bytes_and_stays_mapped() {
        let bytes = FileBytes::mapped(vec![1, 2, 3, 4]);
        let part = bytes.from_offset(1).from_offset(1);
        assert_eq!(&*part, &[3, 4]);
        assert_eq!(part.as_ptr(), bytes[2..].as_ptr(), "not copied");
        assert!(part.is_mapped());
        let weak = part.downgrade();
        drop((bytes, part));
        assert!(weak.is_gone());
        let whole = FileBytes::from(vec![5; 4]);
        assert!(whole.from_offset(9).is_empty());
        assert!(whole
            .from_offset(3)
            .downgrade()
            .upgrade()
            .is_some_and(|found| *found == [5]));
    }

    #[test]
    fn mapped_bytes_say_so_and_stay_mapped_when_found_again() {
        let bytes = FileBytes::mapped(vec![7; 4]);
        assert!(bytes.is_mapped());
        assert!(!FileBytes::from(vec![7; 4]).is_mapped());
        let weak = bytes.downgrade();
        assert!(weak.upgrade().is_some_and(|found| found.is_mapped()));
    }
}
