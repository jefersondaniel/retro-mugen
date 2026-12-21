//! [`ContentTree`]: the files and folders of the input as a tree, with their names as stored,
//! and [`Spelling`]: the names a lookup reads, stored or after the repair.

use crate::game_source::{ListedEntry, ListedKind, SkipReason, SkippedEntry, SourceFileId, SourceListing};

/// A file or a folder of a [`ContentTree`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct NodeId(usize);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NodeKind {
    Folder,
    /// A file, which its source sends as `source`.
    File {
        source: SourceFileId,
        size: u64,
    },
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Node {
    /// Its name as stored, with the case its maker gave it.
    pub name: String,
    pub parent: Option<NodeId>,
    pub kind: NodeKind,
    children: Vec<NodeId>,
}

/// The input's files and folders. The top folder has no name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ContentTree {
    nodes: Vec<Node>,
}

/// The names a path is spelled with: as stored, or as they will be once renamed.
pub trait Spelling {
    fn name<'a>(&'a self, tree: &'a ContentTree, node: NodeId) -> &'a str;
}

/// The names as the input stores them.
pub struct StoredSpelling;

impl Spelling for StoredSpelling {
    fn name<'a>(&'a self, tree: &'a ContentTree, node: NodeId) -> &'a str {
        &tree.node(node).name
    }
}

impl ContentTree {
    pub const TOP: NodeId = NodeId(0);

    fn empty() -> Self {
        Self {
            nodes: vec![Node {
                name: String::new(),
                parent: None,
                kind: NodeKind::Folder,
                children: Vec::new(),
            }],
        }
    }

    /// The tree of `listing`'s entries, with the folders their names imply. An entry whose name
    /// is taken by a file where a folder should be, or the other way round, is returned as
    /// skipped.
    pub fn from_listing(listing: &SourceListing) -> (Self, Vec<SkippedEntry>) {
        let mut tree = Self::empty();
        let mut skipped = Vec::new();
        for entry in &listing.entries {
            if !tree.insert(entry) {
                skipped.push(SkippedEntry {
                    name: entry.name.to_string(),
                    reason: SkipReason::FileAndFolderShareName,
                });
            }
        }
        (tree, skipped)
    }

    /// Adds `entry` and the folders above it. False when a name on its way is taken by
    /// something else.
    fn insert(&mut self, entry: &ListedEntry) -> bool {
        let parts = entry.name.parts();
        let mut folder = Self::TOP;
        for part in &parts[..parts.len() - 1] {
            folder = match self.child_named(folder, part, &StoredSpelling) {
                Some(child) if self.node(child).kind == NodeKind::Folder => child,
                Some(_) => return false,
                None => self.add_node(folder, part, NodeKind::Folder),
            };
        }
        let name = &parts[parts.len() - 1];
        let kind = match entry.kind {
            ListedKind::Folder => NodeKind::Folder,
            ListedKind::File { size } => NodeKind::File { source: entry.id, size },
        };
        match self.child_named(folder, name, &StoredSpelling) {
            None => {
                self.add_node(folder, name, kind);
                true
            }
            Some(existing) => kind == NodeKind::Folder && self.node(existing).kind == NodeKind::Folder,
        }
    }

    fn add_node(&mut self, parent: NodeId, name: &str, kind: NodeKind) -> NodeId {
        let id = NodeId(self.nodes.len());
        self.nodes.push(Node {
            name: name.to_string(),
            parent: Some(parent),
            kind,
            children: Vec::new(),
        });
        self.nodes[parent.0].children.push(id);
        id
    }

    /// A tree of what `top` holds, `top` becoming its top folder.
    pub fn subtree(&self, top: NodeId) -> Self {
        let mut tree = Self::empty();
        let mut pending = vec![(top, Self::TOP)];
        while let Some((from, to)) = pending.pop() {
            for &child in &self.node(from).children {
                let node = self.node(child);
                let copy = tree.add_node(to, &node.name, node.kind);
                pending.push((child, copy));
            }
        }
        tree
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.0]
    }

    /// Every node's name as stored, the top folder's first, by [`ContentTree::index`].
    pub fn stored_names(&self) -> Vec<String> {
        self.nodes.iter().map(|node| node.name.clone()).collect()
    }

    /// Every node but the top folder, in the order they were added.
    pub fn ids(&self) -> impl Iterator<Item = NodeId> {
        (1..self.nodes.len()).map(NodeId)
    }

    /// Where the node is in a list with one place for each node.
    pub fn index(id: NodeId) -> usize {
        id.0
    }

    pub fn children(&self, folder: NodeId) -> &[NodeId] {
        &self.node(folder).children
    }

    /// The entry of `folder` named exactly `name` in `spelling`.
    pub fn child_named(&self, folder: NodeId, name: &str, spelling: &dyn Spelling) -> Option<NodeId> {
        self.children(folder)
            .iter()
            .copied()
            .find(|&child| spelling.name(self, child) == name)
    }

    /// The entries of `folder` named `name` when ASCII letters' case is ignored.
    pub fn children_named_ignoring_case<'a>(
        &'a self,
        folder: NodeId,
        name: &'a str,
        spelling: &'a dyn Spelling,
    ) -> impl Iterator<Item = NodeId> + 'a {
        self.children(folder)
            .iter()
            .copied()
            .filter(move |&child| spelling.name(self, child).eq_ignore_ascii_case(name))
    }

    /// The nodes from the top folder down to `node`, the top folder left out.
    pub fn chain(&self, node: NodeId) -> Vec<NodeId> {
        let mut chain = Vec::new();
        let mut current = Some(node);
        while let Some(id) = current.filter(|&id| id != Self::TOP) {
            chain.push(id);
            current = self.node(id).parent;
        }
        chain.reverse();
        chain
    }

    /// Where `node` is from the top folder, as `spelling` names it, with `/` between parts.
    pub fn path(&self, node: NodeId, spelling: &dyn Spelling) -> String {
        let names: Vec<&str> = self.chain(node).into_iter().map(|id| spelling.name(self, id)).collect();
        names.join("/")
    }

    /// The node at `path`, each of its parts spelled exactly as `spelling` names it.
    pub fn find_exact(&self, path: &str, spelling: &dyn Spelling) -> Option<NodeId> {
        let mut node = Self::TOP;
        for part in path.split('/').filter(|part| !part.is_empty()) {
            node = self.child_named(node, part, spelling)?;
        }
        Some(node)
    }
}
