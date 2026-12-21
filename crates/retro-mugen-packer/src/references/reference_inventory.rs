//! [`ReferenceInventory`]: every file reference the game makes, found by following its files
//! from `data/mugen.cfg` as the game reaches them: the configuration names the motif, the motif
//! its select list, fight screen, storyboards and fonts, the select list its characters and
//! stages, and so on down.

use std::collections::{HashMap, HashSet, VecDeque};

use mugen_config::{CONFIG_PATH, DEFAULT_LANGUAGE};
use mugen_file_system::parent_folder;
use mugen_screens::{FOOTER_FONT_PATH, OPTIONS_FALLBACK_FONT_PATH, OPTIONS_FONT_PATH};
use mugen_text::ValueSource;

use crate::content_tree::{ContentTree, NodeId, Spelling, StoredSpelling};
use crate::references::{
    FileKind, Necessity, Reference, ReferenceKind, ReferenceList, ReferencePlace, SearchFolders, SearchRule,
    SourceText, WrittenForm,
};
use crate::resolution::{first_exact, resolve, Resolution};

/// The language `mugen.cfg`'s `[Config] Language` runs the game in, as the engine reads it.
fn configured_language(source: &SourceText) -> String {
    source
        .text
        .section_or_empty("Config")
        .text("Language")
        .unwrap_or(DEFAULT_LANGUAGE)
        .to_string()
}

/// The fonts the engine's own screens draw with when the game has them.
const ENGINE_FONTS: [&str; 3] = [OPTIONS_FONT_PATH, OPTIONS_FALLBACK_FONT_PATH, FOOTER_FONT_PATH];

/// The references found, and what each reaches in the input.
pub struct ReferenceInventory {
    pub references: Vec<Reference>,
    /// What each reference reaches, by its place in `references`, as stored.
    pub resolutions: Vec<Resolution>,
    /// The motif's file, which some searches start from.
    pub motif: Option<NodeId>,
    /// The files followed, and as what.
    pub followed: Vec<(NodeId, FileKind)>,
    /// Files to follow whose text isn't in hand yet.
    pub unread: Vec<NodeId>,
}

impl ReferenceInventory {
    /// Follows the game's files in `tree` from `data/mugen.cfg`, reading those in `texts`.
    pub fn take(tree: &ContentTree, texts: &HashMap<NodeId, SourceText>) -> Self {
        let mut inventory = Self {
            references: engine_references(),
            resolutions: Vec::new(),
            motif: None,
            followed: Vec::new(),
            unread: Vec::new(),
        };
        let mut pending: VecDeque<(NodeId, FileKind)> = VecDeque::new();
        // A file may serve in two roles, such as a motif that holds its own select list, and is
        // read once for each.
        let mut seen: HashSet<(NodeId, FileKind)> = HashSet::new();
        // The configuration is followed first, so its language is known for the files after it.
        let mut language = DEFAULT_LANGUAGE.to_string();
        loop {
            while inventory.resolutions.len() < inventory.references.len() {
                let reference = &inventory.references[inventory.resolutions.len()];
                let resolution = inventory.resolve(tree, &StoredSpelling, reference, &StoredSpelling);
                let reference_kind = reference.kind;
                if let Some(node) = reached(&resolution) {
                    if reference_kind == ReferenceKind::Motif && inventory.motif.is_none() {
                        inventory.motif = Some(node);
                    }
                    // A font is read whatever its name: its contents say whether it names glyphs.
                    let followed = reference_kind.followed();
                    if let Some(kind) = followed.filter(|&kind| seen.insert((node, kind))) {
                        pending.push_back((node, kind));
                    }
                }
                inventory.resolutions.push(resolution);
            }
            let Some((node, kind)) = pending.pop_front() else {
                break;
            };
            inventory.followed.push((node, kind));
            match texts.get(&node) {
                Some(source) => {
                    if kind == FileKind::Configuration {
                        language = configured_language(source);
                    }
                    kind.read(&mut ReferenceList::new(source, &mut inventory.references, &language));
                }
                None => inventory.unread.push(node),
            }
        }
        inventory
    }

    /// The candidates of `reference`, with the folders as `spelling` names them.
    pub fn candidates(&self, tree: &ContentTree, spelling: &dyn Spelling, reference: &Reference) -> Vec<String> {
        let source = match reference.place {
            ReferencePlace::Engine => String::new(),
            ReferencePlace::Line { file, .. } => tree.path(file, spelling),
        };
        let motif = self.motif.map(|motif| tree.path(motif, spelling)).unwrap_or_default();
        reference.rule.candidates(
            &reference.written,
            SearchFolders {
                source: &source,
                motif_folder: parent_folder(&motif),
            },
        )
    }

    /// What `reference`'s candidates, from folders as `folders` names them, reach in `tree` as
    /// `spelling` names its entries.
    pub fn resolve(
        &self,
        tree: &ContentTree,
        folders: &dyn Spelling,
        reference: &Reference,
        spelling: &dyn Spelling,
    ) -> Resolution {
        if reference.form == WrittenForm::Folder {
            return Resolution::Missing;
        }
        resolve(tree, spelling, &self.candidates(tree, folders, reference))
    }

    /// The file `reference` reaches in `tree` as retro-mugen reads it: the first of its candidates,
    /// from folders and entries as `spelling` names them, that is spelled exactly as a file.
    pub fn reached_exactly(
        &self,
        tree: &ContentTree,
        spelling: &dyn Spelling,
        reference: &Reference,
    ) -> Option<NodeId> {
        if reference.form == WrittenForm::Folder {
            return None;
        }
        first_exact(tree, spelling, &self.candidates(tree, spelling, reference))
    }
}

/// The file a resolution reaches, exactly or ignoring case.
pub fn reached(resolution: &Resolution) -> Option<NodeId> {
    match *resolution {
        Resolution::Exact { node, .. } | Resolution::CaseDiffers { node, .. } => Some(node),
        Resolution::Ambiguous { .. } | Resolution::Missing => None,
    }
}

/// What the engine reads without being told: the configuration, and its own screens' fonts.
fn engine_references() -> Vec<Reference> {
    let engine = |path: &str, kind, necessity| Reference {
        place: ReferencePlace::Engine,
        kind,
        written: path.to_string(),
        form: WrittenForm::Path,
        rule: SearchRule::Root,
        necessity,
    };
    std::iter::once(engine(CONFIG_PATH, ReferenceKind::Configuration, Necessity::Required))
        .chain(ENGINE_FONTS.map(|font| engine(font, ReferenceKind::Font, Necessity::Optional)))
        .collect()
}
