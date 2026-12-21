//! [`CaseRepair`]: our own rule for making a game's references name its files exactly, as
//! case-sensitive hosts need:
//!
//! 1. A reference whose first candidate spelled exactly as a file is fine as it is.
//! 2. Otherwise, when a candidate reaches a file ignoring case, every file or folder on its way
//!    whose stored name differs from what the reference spells is renamed to lowercase.
//! 3. Once every rename is decided, every reference whose written parts differ from the final
//!    names is rewritten to them, including references that were exact but go through a renamed
//!    folder, and references spelling one file in different cases.
//! 4. Two entries of a folder that would both be called the same lowercase name are not
//!    renamed: that is a conflict.
//! 5. A reference to no file at all is reported, never invented.
//!
//! The rewrite of a reference changes only its path's bytes on its line (see [`crate::line_rewrite`]).

use std::collections::{HashMap, HashSet};

use mugen_file_system::parent_folder;

use crate::content_tree::{ContentTree, NodeId, NodeKind, Spelling, StoredSpelling};
use crate::references::{
    reached, ByteSpan, Necessity, Reference, ReferenceInventory, ReferenceKind, ReferencePlace, WrittenForm,
};
use crate::resolution::Resolution;

/// What music is written as where it is to be silent, and select lists often write in a cell
/// left empty: no file is meant. (Rows written `randomselect` name none either, and aren't
/// references.)
const PLACEHOLDER: &str = "blank";
/// The extension of a character's definition, which a select list row leaves out.
const DEFINITION_EXTENSION: &str = "def";

/// The extensions of TrueType font files.
const TRUE_TYPE_EXTENSIONS: [&str; 2] = ["ttf", "ttc"];

/// How many other places a missing file's name is shown at, in the report.
const MOST_PLACES_ELSEWHERE: usize = 3;

/// The names every node will have in the output.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FinalNames {
    names: Vec<String>,
}

impl FinalNames {
    fn stored(tree: &ContentTree) -> Self {
        Self {
            names: tree.stored_names(),
        }
    }

    fn rename(&mut self, node: NodeId, name: String) {
        self.names[ContentTree::index(node)] = name;
    }
}

impl Spelling for FinalNames {
    fn name<'a>(&'a self, _tree: &'a ContentTree, node: NodeId) -> &'a str {
        &self.names[ContentTree::index(node)]
    }
}

/// A file or folder whose name changes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Rename {
    pub node: NodeId,
    /// Its path as stored.
    pub before: String,
    /// Its path in the output.
    pub after: String,
}

/// A reference whose path is written again.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Rewrite {
    /// Its place in the inventory's references.
    pub reference: usize,
    pub file: NodeId,
    pub line: u32,
    pub span: ByteSpan,
    pub before: String,
    pub after: String,
}

/// What became of a reference.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// It named its file exactly, and still does.
    Exact,
    /// It names its file exactly now, by a rename on its way, by a rewrite, or both.
    Repaired {
        renamed: bool,
        rewritten: bool,
    },
    Conflict(Conflict),
    /// No file is there. `elsewhere` holds files of the same name, ignoring case, in other places.
    Missing {
        elsewhere: Vec<String>,
    },
    /// What is written names no file on purpose: a select list row written as a folder, or music
    /// such as `blank`, written without an extension.
    NamesNoFile,
    /// A select list row that names no character the game has, or music written `blank`: a
    /// placeholder for an empty cell or silence.
    Placeholder,
    /// A file the engine does without, which isn't there: one of its own fonts, a debug start
    /// stage, or a TrueType font the documentation says is looked for among Windows' own.
    OptionalAbsent,
    /// A file named only in the section of a language other than `mugen.cfg`'s, `[ja.Files]`,
    /// which isn't there: the game reads it only when the player picks that language.
    AbsentInOneLanguage,
}

/// Why a reference can't be made to name its file exactly.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Conflict {
    /// The folder holds several entries whose names differ only in case, and the reference spells
    /// none of them exactly.
    NamesDifferOnlyInCase { folder: String, names: Vec<String> },
    /// Renaming `path` to lowercase would give it the name of another entry of its folder.
    RenameWouldCollide { path: String, names: Vec<String> },
    /// The path can't be written again: `reason` says why.
    CannotRewrite { reason: &'static str },
    /// Spelled again, the reference would reach another file first, `node`.
    ReachesAnotherFile { path: String, node: NodeId },
    /// Renaming `path` to lowercase would make another reference reach it instead of the file
    /// that reference reads, so it keeps its name.
    RenameWouldRedirect { path: String },
}

/// The repair of a game's references.
pub struct CaseRepair {
    pub final_names: FinalNames,
    pub renames: Vec<Rename>,
    pub rewrites: Vec<Rewrite>,
    /// What became of each reference, by its place in the inventory.
    pub outcomes: Vec<Outcome>,
}

impl CaseRepair {
    /// Plans the repair. A rename that would make another reference reach a different file is
    /// cancelled, and the plan made again without it, until no rename does: the output never
    /// loads another file than the game did.
    pub fn plan(tree: &ContentTree, inventory: &ReferenceInventory) -> Self {
        let mut kept: HashSet<NodeId> = HashSet::new();
        loop {
            let repair = Self::plan_keeping(tree, inventory, &kept);
            let renamed: HashSet<NodeId> = repair.renames.iter().map(|rename| rename.node).collect();
            let redirecting: Vec<NodeId> = repair
                .outcomes
                .iter()
                .filter_map(|outcome| match outcome {
                    Outcome::Conflict(Conflict::ReachesAnotherFile { node, .. }) => Some(*node),
                    _ => None,
                })
                .flat_map(|node| tree.chain(node))
                .filter(|id| renamed.contains(id))
                .collect();
            if redirecting.is_empty() {
                return repair;
            }
            kept.extend(redirecting);
        }
    }

    /// Plans the repair, leaving the entries `kept` with their names.
    fn plan_keeping(tree: &ContentTree, inventory: &ReferenceInventory, kept: &HashSet<NodeId>) -> Self {
        let mut final_names = FinalNames::stored(tree);
        let mut renamed: HashSet<NodeId> = HashSet::new();
        // The collision that keeps each reference from being repaired, if one does.
        let mut collisions: HashMap<usize, Conflict> = HashMap::new();
        for (index, reference) in inventory.references.iter().enumerate() {
            let Resolution::CaseDiffers { node, candidate } = inventory.resolutions[index] else {
                continue;
            };
            let candidates = inventory.candidates(tree, &StoredSpelling, reference);
            let written_parts = candidates[candidate].split('/');
            for (part, id) in written_parts.zip(tree.chain(node)) {
                let stored = &tree.node(id).name;
                if stored == part {
                    continue;
                }
                let lowercase = stored.to_ascii_lowercase();
                if lowercase == *stored {
                    // Already lowercase: the reference is spelled again instead.
                    continue;
                }
                if kept.contains(&id) {
                    collisions.entry(index).or_insert(Conflict::RenameWouldRedirect {
                        path: tree.path(id, &StoredSpelling),
                    });
                    continue;
                }
                let folder = tree.node(id).parent.unwrap_or(ContentTree::TOP);
                let others: Vec<String> = tree
                    .children_named_ignoring_case(folder, &lowercase, &StoredSpelling)
                    .filter(|&other| other != id)
                    .map(|other| tree.node(other).name.clone())
                    .collect();
                if others.is_empty() {
                    if renamed.insert(id) {
                        final_names.rename(id, lowercase);
                    }
                } else {
                    let mut names = others;
                    names.insert(0, stored.clone());
                    collisions.entry(index).or_insert(Conflict::RenameWouldCollide {
                        path: tree.path(id, &StoredSpelling),
                        names,
                    });
                }
            }
        }
        let mut renames: Vec<Rename> = renamed
            .iter()
            .map(|&node| Rename {
                node,
                before: tree.path(node, &StoredSpelling),
                after: tree.path(node, &final_names),
            })
            .collect();
        renames.sort_by(|first, second| first.before.cmp(&second.before));
        let elsewhere = FilesByName::of(tree);
        let mut repair = Self {
            final_names,
            renames,
            rewrites: Vec::new(),
            outcomes: Vec::new(),
        };
        for index in 0..inventory.references.len() {
            let outcome = match collisions.remove(&index) {
                Some(conflict) => Outcome::Conflict(conflict),
                None => repair.outcome(tree, inventory, index, &renamed, &elsewhere),
            };
            repair.outcomes.push(outcome);
        }
        repair
    }

    /// What becomes of reference `index`, adding its rewrite when it needs one.
    fn outcome(
        &mut self,
        tree: &ContentTree,
        inventory: &ReferenceInventory,
        index: usize,
        renamed: &HashSet<NodeId>,
        elsewhere: &FilesByName,
    ) -> Outcome {
        let reference = &inventory.references[index];
        let resolution = &inventory.resolutions[index];
        let Some(node) = reached(resolution) else {
            return unreached(tree, reference, resolution, elsewhere);
        };
        let final_path = tree.path(node, &self.final_names);
        let candidates = inventory.candidates(tree, &self.final_names, reference);
        let Some(candidate) = candidates
            .iter()
            .find(|candidate| candidate.eq_ignore_ascii_case(&final_path))
        else {
            return Outcome::Conflict(Conflict::CannotRewrite {
                reason: "its search no longer reaches the file",
            });
        };
        let mut rewrite = None;
        let mut respelled_as = None;
        if *candidate != final_path || reference.form.always_respelled() {
            let ReferencePlace::Line { file, line, span } = reference.place else {
                return Outcome::Conflict(Conflict::CannotRewrite {
                    reason: "the engine reads this path as it is",
                });
            };
            let folder = tree.path(file, &self.final_names);
            let folder = parent_folder(&folder);
            let Some(after) = reference
                .form
                .respelled(&reference.written, candidate, &final_path, folder)
            else {
                return Outcome::Conflict(Conflict::CannotRewrite {
                    reason: "a folder its search adds would have to change",
                });
            };
            respelled_as = Some(after.clone());
            // A path always looked at may already be as it is to be written.
            if after != reference.written {
                let Some(span) = span else {
                    return Outcome::Conflict(Conflict::CannotRewrite {
                        reason: "its line isn't UTF-8 text, so the path wasn't found in its bytes",
                    });
                };
                rewrite = Some(Rewrite {
                    reference: index,
                    file,
                    line,
                    span,
                    before: reference.written.clone(),
                    after,
                });
            }
        }
        // Checked as retro-mugen reads it once written again, even where it isn't changed.
        let respelled = match respelled_as {
            Some(written) => Reference {
                written,
                form: reference.form.after_respelling(),
                rule: reference.rule.after_respelling(),
                ..reference.clone()
            },
            None => reference.clone(),
        };
        match inventory.reached_exactly(tree, &self.final_names, &respelled) {
            Some(now) if now == node => {}
            Some(other) => {
                return Outcome::Conflict(Conflict::ReachesAnotherFile {
                    path: tree.path(other, &self.final_names),
                    node: other,
                })
            }
            None => {
                return Outcome::Conflict(Conflict::CannotRewrite {
                    reason: "spelled again, it still doesn't name the file exactly",
                })
            }
        }
        let was_exact = matches!(resolution, Resolution::Exact { .. });
        let renamed = tree.chain(node).iter().any(|id| renamed.contains(id));
        let rewritten = rewrite.is_some();
        if let Some(rewrite) = rewrite {
            self.rewrites.push(rewrite);
        }
        if was_exact && !renamed && !rewritten {
            Outcome::Exact
        } else {
            Outcome::Repaired { renamed, rewritten }
        }
    }
}

/// What becomes of a reference that reaches no single file.
fn unreached(tree: &ContentTree, reference: &Reference, resolution: &Resolution, elsewhere: &FilesByName) -> Outcome {
    if let Resolution::Ambiguous { folder, names, .. } = resolution {
        return Outcome::Conflict(Conflict::NamesDifferOnlyInCase {
            folder: tree.path(*folder, &StoredSpelling),
            names: names.clone(),
        });
    }
    let placeholder = reference.written.eq_ignore_ascii_case(PLACEHOLDER)
        && matches!(reference.kind, ReferenceKind::Character | ReferenceKind::Music);
    if placeholder || names_no_character(tree, reference, elsewhere) {
        return Outcome::Placeholder;
    }
    let file_name = reference.written.rsplit(['/', '\\']).next().unwrap_or_default();
    let names_no_file =
        reference.form == WrittenForm::Folder || (reference.kind == ReferenceKind::Music && !file_name.contains('.'));
    if names_no_file {
        Outcome::NamesNoFile
    } else if reference.necessity == Necessity::Optional || is_true_type_glyphs(reference, file_name) {
        Outcome::OptionalAbsent
    } else if reference.necessity == Necessity::OneLanguage {
        Outcome::AbsentInOneLanguage
    } else {
        Outcome::Missing {
            elsewhere: elsewhere.places(tree, file_name),
        }
    }
}

/// Whether `reference` is a select list row of one word that no character of the game is called:
/// the game has no definition of that name anywhere. Follows Ikemen-GO: such a cell is empty
/// whatever the word is, `empty` as much as `blank`, and games fill their grids with them.
/// A row whose character is there under another folder is still a missing file.
fn names_no_character(tree: &ContentTree, reference: &Reference, elsewhere: &FilesByName) -> bool {
    let one_word = !reference.written.contains(['/', '\\', '.']);
    reference.kind == ReferenceKind::Character
        && reference.form == WrittenForm::CharacterName
        && one_word
        && elsewhere
            .places(tree, &format!("{}.{DEFINITION_EXTENSION}", reference.written))
            .is_empty()
}

/// Whether `reference` is a font's TrueType file, which the documentation says is looked for in
/// Windows' font folder when the game hasn't it, and retro-mugen draws with a font of its own
/// instead.
fn is_true_type_glyphs(reference: &Reference, file_name: &str) -> bool {
    let extension = file_name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase());
    reference.kind == ReferenceKind::FontGlyphs
        && extension.is_some_and(|extension| TRUE_TYPE_EXTENSIONS.contains(&extension.as_str()))
}

/// The game's files by their name in lowercase, for saying where a missing one may be.
struct FilesByName {
    files: HashMap<String, Vec<NodeId>>,
}

impl FilesByName {
    fn of(tree: &ContentTree) -> Self {
        let mut files: HashMap<String, Vec<NodeId>> = HashMap::new();
        for node in tree.ids() {
            if matches!(tree.node(node).kind, NodeKind::File { .. }) {
                files
                    .entry(tree.node(node).name.to_ascii_lowercase())
                    .or_default()
                    .push(node);
            }
        }
        Self { files }
    }

    fn places(&self, tree: &ContentTree, file_name: &str) -> Vec<String> {
        self.files
            .get(&file_name.to_ascii_lowercase())
            .into_iter()
            .flatten()
            .take(MOST_PLACES_ELSEWHERE)
            .map(|&node| tree.path(node, &StoredSpelling))
            .collect()
    }
}
