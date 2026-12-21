//! [`ImportPlan`]: everything an import will do, worked out before anything is written: the
//! game folder in the input, its references, the case repair, and which files are copied.
//! `check` stops here; `import` carries it out ([`crate::output_writer`]). Made through
//! [`crate::character_archives::plan_import`], which unpacks the characters written as archives.

use std::collections::{HashMap, HashSet};

use retro_mugen_game::online::SHIPPED_MANIFEST_PATH;

use crate::archive_limits::{ArchiveLimits, BYTES_PER_MEGABYTE};
use crate::case_repair::{CaseRepair, Rewrite};
use crate::character_archives::ArchiveUnpacking;
use crate::content_tree::{ContentTree, NodeId, NodeKind, StoredSpelling};
use crate::file_policy::{copy_decision, CopyDecision, SkipCause};
use crate::game_root::{choose_root, shown_path, RootProblem};
use crate::game_source::{GameSource, SkippedEntry, SourceError, SourceFileId};
use crate::line_rewrite::rewritten_bytes;
use crate::memory_destination::MemoryDestination;
use crate::references::{reached, FileKind, ReferenceInventory, SourceText};
use crate::resolution::Resolution;

/// The name of the full report the import writes at the top of its output.
pub const REPORT_FILE_NAME: &str = "retro-mugen-packer-report.txt";

/// The extensions of the files read for their references before any is followed: definitions,
/// the configuration and fonts, whose contents say whether they are FNT v2 definitions. Read in
/// the first pass, a solid archive needn't be unpacked again to follow them.
const TEXT_EXTENSIONS: [&str; 3] = ["def", "cfg", "fnt"];

/// The largest file read for its references. Definitions are some kilobytes; one this large is
/// not one.
const MOST_TEXT_BYTES: u64 = 16 * 1024 * 1024;

/// The most bytes of text held at once to plan an import. Every definition is read in one pass
/// over the input, since a solid archive is unpacked whole for each pass; a large community game
/// holds some tens of megabytes of them, so this is room to spare that still bounds memory.
const MOST_PLANNING_TEXT_BYTES: u64 = 512 * BYTES_PER_MEGABYTE;

/// Why the input is refused before anything is written.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refusal {
    Unreadable(SourceError),
    OverLimits(String),
    Root(RootProblem),
}

/// What becomes of one file of the game folder.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileCopy {
    pub node: NodeId,
    pub source: SourceFileId,
    pub size: u64,
    /// Where it goes in the output, with its final names.
    pub destination: String,
    pub decision: CopyDecision,
}

/// What an import does.
pub struct ImportPlan {
    /// The game folder's path in the input, `.` for its top.
    pub root: String,
    /// Entries left out while listing the input, and why.
    pub skipped_entries: Vec<SkippedEntry>,
    /// Files of the input outside the game folder, which aren't copied.
    pub outside_root: usize,
    /// The names of the game folder that aren't ASCII.
    pub non_ascii_names: Vec<String>,
    /// The game folder, its top being the content folder.
    pub tree: ContentTree,
    pub texts: HashMap<NodeId, SourceText>,
    pub inventory: ReferenceInventory,
    pub repair: CaseRepair,
    pub copies: Vec<FileCopy>,
    /// The files whose references are rewritten, with their new bytes.
    pub rewritten: HashMap<NodeId, Vec<u8>>,
    /// Files followed whose text couldn't be read, and why.
    pub unread: Vec<(String, &'static str)>,
    /// The character archives the select list names, and what became of each
    /// ([`crate::character_archives`]).
    pub character_archives: Vec<ArchiveUnpacking>,
}

impl ImportPlan {
    pub fn make(source: &mut dyn GameSource, root: Option<&str>, limits: &ArchiveLimits) -> Result<Self, Refusal> {
        if let Some(refusal) = limits.refusal(source.listing()) {
            return Err(Refusal::OverLimits(refusal));
        }
        let (whole, mut skipped_entries) = ContentTree::from_listing(source.listing());
        skipped_entries.splice(0..0, source.listing().skipped.iter().cloned());
        let top = choose_root(&whole, root).map_err(Refusal::Root)?;
        let tree = whole.subtree(top);
        let file_count = |tree: &ContentTree| {
            tree.ids()
                .filter(|&id| matches!(tree.node(id).kind, NodeKind::File { .. }))
                .count()
        };
        let mut texts = HashMap::new();
        let mut unread = Vec::new();
        let first_texts: Vec<NodeId> = tree.ids().filter(|&id| is_text(&tree, id)).collect();
        read_texts(source, &tree, &first_texts, limits, &mut texts, &mut unread)?;
        let mut inventory = ReferenceInventory::take(&tree, &texts);
        // Files followed that don't look like text, such as a motif named `system.txt`.
        while !inventory.unread.is_empty() {
            let wanted: Vec<NodeId> = inventory
                .unread
                .iter()
                .copied()
                .filter(|node| {
                    !unread
                        .iter()
                        .any(|(path, _)| *path == tree.path(*node, &StoredSpelling))
                })
                .filter(|&node| !is_bitmap_font(&tree, &inventory, node))
                .collect();
            if wanted.is_empty() {
                break;
            }
            read_texts(source, &tree, &wanted, limits, &mut texts, &mut unread)?;
            inventory = ReferenceInventory::take(&tree, &texts);
        }
        let repair = CaseRepair::plan(&tree, &inventory);
        let mut plan = Self {
            root: shown_path(&whole, top),
            skipped_entries,
            outside_root: file_count(&whole) - file_count(&tree),
            non_ascii_names: tree
                .ids()
                .filter(|&id| !tree.node(id).name.is_ascii())
                .map(|id| tree.path(id, &StoredSpelling))
                .collect(),
            copies: Vec::new(),
            rewritten: HashMap::new(),
            unread,
            character_archives: Vec::new(),
            tree,
            texts,
            inventory,
            repair,
        };
        plan.copies = plan.file_copies();
        plan.rewritten = plan.rewritten_files();
        Ok(plan)
    }

    fn file_copies(&self) -> Vec<FileCopy> {
        let needed = self.needed_files();
        self.tree
            .ids()
            .filter_map(|node| {
                let NodeKind::File { source, size } = self.tree.node(node).kind else {
                    return None;
                };
                let stored = self.tree.path(node, &StoredSpelling);
                let written_by_the_import =
                    stored == REPORT_FILE_NAME || stored.eq_ignore_ascii_case(SHIPPED_MANIFEST_PATH);
                let decision = if written_by_the_import {
                    CopyDecision::Skip(SkipCause::WrittenByTheImport)
                } else {
                    copy_decision(&self.tree.node(node).name, needed.contains(&node))
                };
                Some(FileCopy {
                    node,
                    source,
                    size,
                    destination: self.tree.path(node, &self.repair.final_names),
                    decision,
                })
            })
            .collect()
    }

    /// The files the game needs: those a reference reaches, and those of a conflict, which a
    /// person has yet to choose between.
    fn needed_files(&self) -> HashSet<NodeId> {
        let mut needed: HashSet<NodeId> = self.inventory.resolutions.iter().filter_map(reached).collect();
        for resolution in &self.inventory.resolutions {
            let Resolution::Ambiguous { folder, names, .. } = resolution else {
                continue;
            };
            let entries = names
                .iter()
                .filter_map(|name| self.tree.child_named(*folder, name, &StoredSpelling));
            for entry in entries {
                needed.extend(files_under(&self.tree, entry));
            }
        }
        needed
    }

    fn rewritten_files(&self) -> HashMap<NodeId, Vec<u8>> {
        let mut by_file: HashMap<NodeId, Vec<&Rewrite>> = HashMap::new();
        for rewrite in &self.repair.rewrites {
            by_file.entry(rewrite.file).or_default().push(rewrite);
        }
        by_file
            .into_iter()
            .filter_map(|(file, rewrites)| {
                let source = self.texts.get(&file)?;
                Some((file, rewritten_bytes(source, &rewrites)))
            })
            .collect()
    }

    /// The files copied, and their bytes together.
    pub fn copied(&self) -> impl Iterator<Item = &FileCopy> {
        self.copies.iter().filter(|copy| copy.decision == CopyDecision::Copy)
    }
}

/// `top` when it is a file, else every file under it.
fn files_under(tree: &ContentTree, top: NodeId) -> Vec<NodeId> {
    let mut files = Vec::new();
    let mut pending = vec![top];
    while let Some(node) = pending.pop() {
        match tree.node(node).kind {
            NodeKind::File { .. } => files.push(node),
            NodeKind::Folder => pending.extend(tree.children(node)),
        }
    }
    files
}

/// Whether `node` is followed only as a font and is too large to be text: an FNT v1 bitmap
/// font, which names no other file, so it isn't read.
fn is_bitmap_font(tree: &ContentTree, inventory: &ReferenceInventory, node: NodeId) -> bool {
    let NodeKind::File { size, .. } = tree.node(node).kind else {
        return false;
    };
    let mut roles = inventory.followed.iter().filter(|(followed, _)| *followed == node);
    size > MOST_TEXT_BYTES && roles.all(|(_, kind)| *kind == FileKind::Font)
}

/// Whether the file `node` is read for its references before any is followed.
fn is_text(tree: &ContentTree, node: NodeId) -> bool {
    let name = tree.node(node).name.to_ascii_lowercase();
    let NodeKind::File { size, .. } = tree.node(node).kind else {
        return false;
    };
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension)
        .unwrap_or_default();
    size <= MOST_TEXT_BYTES && TEXT_EXTENSIONS.contains(&extension)
}

/// Reads the files `nodes` from `source` into `texts`; those too large to be text go to `unread`.
fn read_texts(
    source: &mut dyn GameSource,
    tree: &ContentTree,
    nodes: &[NodeId],
    limits: &ArchiveLimits,
    texts: &mut HashMap<NodeId, SourceText>,
    unread: &mut Vec<(String, &'static str)>,
) -> Result<(), Refusal> {
    let mut wanted = HashMap::new();
    let mut nodes_by_source = HashMap::new();
    for &node in nodes {
        let NodeKind::File { source, size } = tree.node(node).kind else {
            continue;
        };
        if size > MOST_TEXT_BYTES {
            unread.push((tree.path(node, &StoredSpelling), "too large to be a definition"));
            continue;
        }
        wanted.insert(source, size);
        nodes_by_source.insert(source, node);
    }
    if wanted.is_empty() {
        return Ok(());
    }
    let held: u64 = texts.values().map(|text| text.bytes.len() as u64).sum();
    let asked = wanted.values().fold(held, |total, &size| total.saturating_add(size));
    if asked > MOST_PLANNING_TEXT_BYTES {
        return Err(Refusal::OverLimits(format!(
            "its definitions hold {} megabytes, more than the {} read to plan an import",
            asked / BYTES_PER_MEGABYTE,
            MOST_PLANNING_TEXT_BYTES / BYTES_PER_MEGABYTE
        )));
    }
    let mut destination = MemoryDestination::new(wanted, limits.most_bytes.min(MOST_PLANNING_TEXT_BYTES));
    source.send_files(&mut destination).map_err(Refusal::Unreadable)?;
    for (id, bytes) in destination.into_files() {
        let node = nodes_by_source[&id];
        texts.insert(node, SourceText::new(node, bytes));
    }
    for &node in nodes {
        if !texts.contains_key(&node) && !unread.iter().any(|(path, _)| *path == tree.path(node, &StoredSpelling)) {
            unread.push((tree.path(node, &StoredSpelling), "the input didn't give its bytes"));
        }
    }
    Ok(())
}
