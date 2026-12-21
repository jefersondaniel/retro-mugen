//! Writing the output folder: each copied file under its final names, rewritten ones from their
//! new bytes, the others streamed from the input. Files are created, never overwritten, and
//! never made executable.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

use crate::archive_limits::{ArchiveLimits, LimitedWriter};
use crate::confined_path::confined_path;
use crate::game_source::{FileDestination, GameSource, SourceError, SourceFileId};
use crate::import_plan::{FileCopy, ImportPlan};

/// Where an import writes.
pub trait ContentOutput {
    /// A new file at `path`, from the output's top folder, with `/` between parts.
    fn create(&mut self, path: &str) -> io::Result<Box<dyn Write>>;
}

/// An output folder on disk.
pub struct DiskOutput {
    root: PathBuf,
}

impl DiskOutput {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
        }
    }
}

impl ContentOutput for DiskOutput {
    fn create(&mut self, path: &str) -> io::Result<Box<dyn Write>> {
        let target = confined_path(&self.root, path)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        // `create_new`: two copies never land on one file. The mode is the default for new
        // files, without execute bits.
        let file = OpenOptions::new().write(true).create_new(true).open(&target)?;
        Ok(Box::new(io::BufWriter::new(file)))
    }
}

/// Sends the copied files that aren't rewritten from the source to the output.
struct CopyDestination<'a> {
    copies: HashMap<SourceFileId, &'a FileCopy>,
    output: &'a mut dyn ContentOutput,
    total: Arc<AtomicU64>,
    most_total: u64,
}

impl FileDestination for CopyDestination<'_> {
    fn wants(&self, id: SourceFileId) -> bool {
        self.copies.contains_key(&id)
    }

    fn open(&mut self, id: SourceFileId) -> io::Result<Box<dyn Write>> {
        let copy = self.copies[&id];
        let writer = self.output.create(&copy.destination)?;
        Ok(Box::new(LimitedWriter::new(
            writer,
            copy.size,
            Arc::clone(&self.total),
            self.most_total,
        )))
    }
}

/// Writes `plan`'s output from `source` to `output`.
pub fn write_output(
    plan: &ImportPlan,
    source: &mut dyn GameSource,
    output: &mut dyn ContentOutput,
    limits: &ArchiveLimits,
) -> Result<(), SourceError> {
    for copy in plan.copied() {
        if let Some(bytes) = plan.rewritten.get(&copy.node) {
            let mut writer = output.create(&copy.destination)?;
            writer.write_all(bytes)?;
            writer.flush()?;
        }
    }
    let mut destination = CopyDestination {
        copies: plan
            .copied()
            .filter(|copy| !plan.rewritten.contains_key(&copy.node))
            .map(|copy| (copy.source, copy))
            .collect(),
        output,
        total: Arc::new(AtomicU64::new(0)),
        most_total: limits.most_bytes,
    };
    source.send_files(&mut destination)
}
