//! [`Resolution`]: which file a reference's candidates reach, spelled exactly or only when ASCII
//! letters' case is ignored.

use crate::content_tree::{ContentTree, NodeId, NodeKind, Spelling};

/// What a reference reaches.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Resolution {
    /// Candidate `candidate`, the first spelled exactly as a file is: what retro-mugen reads.
    Exact {
        node: NodeId,
        candidate: usize,
    },
    /// No candidate is spelled exactly; candidate `candidate`, the first to reach a file when
    /// case is ignored, reaches `node`.
    CaseDiffers {
        node: NodeId,
        candidate: usize,
    },
    /// The first candidate that reaches anything ignoring case finds several entries of
    /// `folder` whose names differ only in case, none of them spelled as written.
    Ambiguous {
        candidate: usize,
        folder: NodeId,
        names: Vec<String>,
    },
    Missing,
}

/// What looking a path up ignoring case finds.
enum Lookup {
    Found(NodeId),
    Ambiguous { folder: NodeId, names: Vec<String> },
    Missing,
}

/// Where `candidates`, tried in order, reach in `tree` as `spelling` names its entries, as a
/// game finds them on Windows, where case doesn't matter: each candidate is tried in
/// turn, spelled exactly or not, and the search moves on only when it reaches nothing. A
/// later candidate spelled exactly never beats an earlier one spelled in another case.
pub fn resolve(tree: &ContentTree, spelling: &dyn Spelling, candidates: &[String]) -> Resolution {
    for (candidate, path) in candidates.iter().enumerate() {
        if let Some(node) = tree.find_exact(path, spelling).filter(|&node| is_file(tree, node)) {
            return Resolution::Exact { node, candidate };
        }
        match find_ignoring_case(tree, spelling, path) {
            Lookup::Found(node) => return Resolution::CaseDiffers { node, candidate },
            Lookup::Ambiguous { folder, names } => {
                return Resolution::Ambiguous {
                    candidate,
                    folder,
                    names,
                }
            }
            Lookup::Missing => {}
        }
    }
    Resolution::Missing
}

/// The file the first of `candidates` spelled exactly as one names: what retro-mugen reads, its
/// paths being case-sensitive.
pub fn first_exact(tree: &ContentTree, spelling: &dyn Spelling, candidates: &[String]) -> Option<NodeId> {
    candidates
        .iter()
        .find_map(|path| tree.find_exact(path, spelling).filter(|&node| is_file(tree, node)))
}

fn is_file(tree: &ContentTree, node: NodeId) -> bool {
    matches!(tree.node(node).kind, NodeKind::File { .. })
}

/// The file at `path`, each part matched exactly where an entry is spelled so, else ignoring
/// case when one entry alone matches.
fn find_ignoring_case(tree: &ContentTree, spelling: &dyn Spelling, path: &str) -> Lookup {
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let mut node = ContentTree::TOP;
    for (index, part) in parts.iter().enumerate() {
        let wants_file = index + 1 == parts.len();
        let fits = |child: &NodeId| is_file(tree, *child) == wants_file;
        if let Some(exact) = tree.child_named(node, part, spelling).filter(fits) {
            node = exact;
            continue;
        }
        let matches: Vec<NodeId> = tree
            .children_named_ignoring_case(node, part, spelling)
            .filter(fits)
            .collect();
        match matches.as_slice() {
            [] => return Lookup::Missing,
            [only] => node = *only,
            several => {
                return Lookup::Ambiguous {
                    folder: node,
                    names: several
                        .iter()
                        .map(|&child| spelling.name(tree, child).to_string())
                        .collect(),
                }
            }
        }
    }
    if parts.is_empty() {
        Lookup::Missing
    } else {
        Lookup::Found(node)
    }
}
