//! Finding the game in the input: the folder that holds `data/mugen.cfg`, at any depth, its
//! names matched ignoring case, as a game made on Windows may spell them `Data/Mugen.cfg`.

use mugen_config::CONFIG_PATH;

use crate::content_tree::{ContentTree, NodeId, NodeKind, StoredSpelling};

/// Why no single game folder could be chosen.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum RootProblem {
    /// No folder holds `data/mugen.cfg`. `found` says what the input's top folder holds.
    NoGame { found: Vec<String> },
    /// Several folders do: `--root` picks one.
    SeveralGames { roots: Vec<String> },
    /// `--root` names none of them.
    NotAGame { requested: String, roots: Vec<String> },
}

/// Every folder of `tree` that holds `data/mugen.cfg`, ignoring case, in the order found.
pub fn game_roots(tree: &ContentTree) -> Vec<NodeId> {
    let parts: Vec<&str> = CONFIG_PATH.split('/').collect();
    let mut roots = Vec::new();
    let mut pending = vec![ContentTree::TOP];
    while let Some(folder) = pending.pop() {
        if holds_ignoring_case(tree, folder, &parts) {
            roots.push(folder);
        }
        let folders = tree
            .children(folder)
            .iter()
            .rev()
            .filter(|&&child| tree.node(child).kind == NodeKind::Folder);
        pending.extend(folders);
    }
    roots
}

/// Whether `folder` holds a file at `parts`, ignoring case.
fn holds_ignoring_case(tree: &ContentTree, folder: NodeId, parts: &[&str]) -> bool {
    let Some((first, rest)) = parts.split_first() else {
        return tree.node(folder).kind != NodeKind::Folder;
    };
    tree.children_named_ignoring_case(folder, first, &StoredSpelling)
        .any(|child| holds_ignoring_case(tree, child, rest))
}

/// The game folder to import: the only one there is, or the one `requested` names (its path
/// from the input's top, as the report of several lists them).
pub fn choose_root(tree: &ContentTree, requested: Option<&str>) -> Result<NodeId, RootProblem> {
    let roots = game_roots(tree);
    let shown = |roots: &[NodeId]| roots.iter().map(|&root| shown_path(tree, root)).collect::<Vec<_>>();
    if let Some(requested) = requested {
        let wanted = mugen_file_system::normalize(requested);
        return roots
            .iter()
            .copied()
            .find(|&root| tree.path(root, &StoredSpelling) == wanted)
            .ok_or_else(|| RootProblem::NotAGame {
                requested: requested.to_string(),
                roots: shown(&roots),
            });
    }
    match roots.as_slice() {
        [root] => Ok(*root),
        [] => Err(RootProblem::NoGame {
            found: tree
                .children(ContentTree::TOP)
                .iter()
                .map(|&child| tree.node(child).name.clone())
                .collect(),
        }),
        _ => Err(RootProblem::SeveralGames { roots: shown(&roots) }),
    }
}

/// A game folder's path for messages: `.` for the input's top folder.
pub fn shown_path(tree: &ContentTree, root: NodeId) -> String {
    match tree.path(root, &StoredSpelling) {
        path if path.is_empty() => ".".to_string(),
        path => path,
    }
}
