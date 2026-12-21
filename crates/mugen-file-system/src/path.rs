//! Path rules: how a path written in a M.U.G.E.N file becomes a path in
//! the content folder, and where it is searched for.

/// Normalizes a path written in a M.U.G.E.N file: `\` becomes `/`, `.` and
/// empty parts are removed, and `..` removes the part before it.
pub fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.trim().split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}

/// The folder holding `path`, or `""` at the content root.
pub fn parent_folder(path: &str) -> &str {
    match path.rfind('/') {
        Some(index) => &path[..index],
        None => "",
    }
}

/// `relative` resolved from `folder`.
pub fn join(folder: &str, relative: &str) -> String {
    if folder.is_empty() {
        normalize(relative)
    } else {
        normalize(&format!("{folder}/{relative}"))
    }
}

/// Where a path written in a content file may point: the search strategy,
/// kept apart from how a file is read once found. Its candidates go to
/// [`FileCache::first_found`](crate::FileCache::first_found), which tries
/// them in order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ContentPath<'a> {
    /// A path in a motif file, such as `system.def`: searched in the motif
    /// folder, then the content root, then `data/`.
    Motif { motif_folder: &'a str },
    /// A font file in a motif: searched like [`ContentPath::Motif`], then in
    /// `font/`.
    Font { motif_folder: &'a str },
    /// A path a file outside the motif names, such as what `fight.def` names, searched for in
    /// that file's folder, then the motif folder, then the content root, then `data/`. Follows
    /// Ikemen-GO, which looks there for what `fight.def` names.
    Beside { folder: &'a str, motif_folder: &'a str },
    /// A character's `stcommon`, searched for in the character's folder, then the content root,
    /// then the motif folder, then `data/`. Follows Ikemen-GO.
    CommonStates { folder: &'a str, motif_folder: &'a str },
    /// A font a file outside the motif names: searched like [`ContentPath::Beside`], then in
    /// `font/`.
    FontBeside { folder: &'a str, motif_folder: &'a str },
    /// A path only searched in one folder.
    Folder { folder: &'a str },
}

impl ContentPath<'_> {
    /// The paths to try, in order, without duplicates.
    pub fn candidates(&self, written: &str) -> Vec<String> {
        let mut candidates = Vec::new();
        let mut add = |path: String| {
            if !candidates.contains(&path) {
                candidates.push(path);
            }
        };
        match *self {
            ContentPath::Motif { motif_folder } => {
                add(join(motif_folder, written));
                add(normalize(written));
                add(join("data", written));
            }
            ContentPath::Font { motif_folder } => {
                add(join(motif_folder, written));
                add(normalize(written));
                add(join("data", written));
                add(join("font", written));
            }
            ContentPath::Beside { folder, motif_folder } => {
                add(join(folder, written));
                add(join(motif_folder, written));
                add(normalize(written));
                add(join("data", written));
            }
            ContentPath::CommonStates { folder, motif_folder } => {
                add(join(folder, written));
                add(normalize(written));
                add(join(motif_folder, written));
                add(join("data", written));
            }
            ContentPath::FontBeside { folder, motif_folder } => {
                add(join(folder, written));
                add(join(motif_folder, written));
                add(normalize(written));
                add(join("data", written));
                add(join("font", written));
            }
            ContentPath::Folder { folder } => add(join(folder, written)),
        }
        candidates
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_windows_separators_and_dots() {
        assert_eq!(normalize(".\\data\\mugen1\\..\\system.def"), "data/system.def");
        assert_eq!(parent_folder("data/mugen1/system.def"), "data/mugen1");
        assert_eq!(join("data/mugen1", "../system.snd"), "data/system.snd");
    }

    #[test]
    fn motif_paths_fall_back_to_root_then_data() {
        let candidates = ContentPath::Motif {
            motif_folder: "data/mugen1",
        }
        .candidates("system.snd");
        assert_eq!(candidates, ["data/mugen1/system.snd", "system.snd", "data/system.snd"]);
        let fonts = ContentPath::Font { motif_folder: "data" }.candidates("jg.fnt");
        assert_eq!(fonts, ["data/jg.fnt", "jg.fnt", "font/jg.fnt"]);
    }

    #[test]
    fn a_file_beside_another_is_looked_for_in_the_motif_before_the_root() {
        let beside = ContentPath::Beside {
            folder: "data/bars",
            motif_folder: "data/skin",
        };
        assert_eq!(
            beside.candidates("shared.sff"),
            [
                "data/bars/shared.sff",
                "data/skin/shared.sff",
                "shared.sff",
                "data/shared.sff"
            ]
        );
        let font = ContentPath::FontBeside {
            folder: "data/bars",
            motif_folder: "data/custom",
        };
        assert_eq!(
            font.candidates("label.fnt"),
            [
                "data/bars/label.fnt",
                "data/custom/label.fnt",
                "label.fnt",
                "data/label.fnt",
                "font/label.fnt"
            ]
        );
        let common_states = ContentPath::CommonStates {
            folder: "chars/kfm",
            motif_folder: "data/skin",
        };
        assert_eq!(
            common_states.candidates("common1.cns"),
            [
                "chars/kfm/common1.cns",
                "common1.cns",
                "data/skin/common1.cns",
                "data/common1.cns"
            ],
            "the root before the motif"
        );
        // In the motif's own folder, it is searched once.
        let same = ContentPath::Beside {
            folder: "data",
            motif_folder: "data",
        };
        assert_eq!(same.candidates("common.snd"), ["data/common.snd", "common.snd"]);
    }
}
