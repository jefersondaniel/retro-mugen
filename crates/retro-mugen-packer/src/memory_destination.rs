//! [`MemoryDestination`]: files a source sends into memory, for reading the game's text files.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{self, Write};
use std::rc::Rc;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

use crate::archive_limits::LimitedWriter;
use crate::game_source::{FileDestination, SourceFileId};

/// Bytes a writer appends to while someone else keeps hold of them.
#[derive(Clone, Default)]
struct SharedBuffer(Rc<RefCell<Vec<u8>>>);

impl Write for SharedBuffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Takes the files it is given the declared sizes of, each into its own buffer.
pub struct MemoryDestination {
    declared: HashMap<SourceFileId, u64>,
    buffers: HashMap<SourceFileId, SharedBuffer>,
    total: Arc<AtomicU64>,
    most_total: u64,
}

impl MemoryDestination {
    /// Wants the files of `declared`, by their declared size, holding no more than `most_total`
    /// bytes in all.
    pub fn new(declared: HashMap<SourceFileId, u64>, most_total: u64) -> Self {
        Self {
            declared,
            buffers: HashMap::new(),
            total: Arc::new(AtomicU64::new(0)),
            most_total,
        }
    }

    /// The bytes of each file sent.
    pub fn into_files(self) -> HashMap<SourceFileId, Vec<u8>> {
        self.buffers
            .into_iter()
            .map(|(id, buffer)| (id, buffer.0.take()))
            .collect()
    }
}

impl FileDestination for MemoryDestination {
    fn wants(&self, id: SourceFileId) -> bool {
        self.declared.contains_key(&id)
    }

    fn open(&mut self, id: SourceFileId) -> io::Result<Box<dyn Write>> {
        let buffer = SharedBuffer::default();
        self.buffers.insert(id, buffer.clone());
        let declared = self.declared.get(&id).copied().unwrap_or_default();
        Ok(Box::new(LimitedWriter::new(
            Box::new(buffer),
            declared,
            Arc::clone(&self.total),
            self.most_total,
        )))
    }
}
