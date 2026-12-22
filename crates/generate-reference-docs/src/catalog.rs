//! [`Catalog`]: every controller, trigger and key the engine accepts, with the `# Reference`
//! section that documents each, or the list that says it isn't documented yet.

use std::path::Path;

use mugen_expressions::{ConstKey, HitVarKey, Trigger, Unit, ValueType, CONST_KEYS};

use crate::{
    documented_items, names_matched_in, DocumentedItem, ReferenceBlock, ReferenceSection, Repository, Support,
};
use crate::{KeyTableRow, Origin};

/// The controllers or the triggers.
#[derive(Clone, Debug)]
pub struct ItemGroup {
    /// Every name the engine accepts, in lower case.
    pub accepted: Vec<String>,
    pub documented: Vec<DocumentedName>,
    /// The checked-in list of names not documented yet, as written there.
    pub not_documented: Vec<String>,
}

/// A name and the section that documents it, shared with the other names it lists.
#[derive(Clone, Debug)]
pub struct DocumentedName {
    /// In the case the section writes it.
    pub name: String,
    pub section: ReferenceSection,
    pub file: String,
    pub line: usize,
}

/// The keys of `Const(...)` or of `GetHitVar(...)`.
#[derive(Clone, Debug)]
pub struct KeyGroup {
    /// Every key the engine accepts, in lower case, in the order of its code.
    pub accepted: Vec<AcceptedKey>,
    pub documented: Vec<DocumentedKey>,
    pub not_documented: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct AcceptedKey {
    pub name: String,
    /// What it answers as, from the code: `int`, `float`, or either and `a length`.
    pub answers_as: String,
}

/// A row of a key table, or a key's own section: what one key, or several that answer the same,
/// answer.
#[derive(Clone, Debug)]
pub struct DocumentedKey {
    pub names: Vec<String>,
    pub what_it_answers: String,
    pub origin: Origin,
    pub support: Support,
    pub file: String,
    pub line: usize,
}

#[derive(Clone, Debug)]
pub struct Catalog {
    pub state_controllers: ItemGroup,
    pub triggers: ItemGroup,
    pub const_keys: KeyGroup,
    pub hit_var_keys: KeyGroup,
}

/// Where the code the pages come from is, from the repository's root.
pub const CONTROLLER_SOURCES: &str = "crates/mugen-states/src";
pub const TRIGGER_SOURCES: &str = "crates/mugen-expressions/src";
pub const CONST_KEY_SOURCE: &str = "crates/mugen-expressions/src/const_key.rs";
pub const HIT_VAR_KEY_SOURCE: &str = "crates/mugen-expressions/src/hit_var_key.rs";
/// The function that matches each controller type, and the one that matches each trigger.
const CONTROLLER_NAMES: (&str, &str) = ("crates/mugen-states/src/controller_reader.rs", "read_kind");
const TRIGGER_NAMES: (&str, &str) = ("crates/mugen-expressions/src/tree_builder.rs", "known_trigger");
const HIT_VAR_KEY_NAMES: (&str, &str) = (HIT_VAR_KEY_SOURCE, "from_name");
/// The checked-in lists of names not documented yet, from this crate's folder.
pub const NOT_DOCUMENTED_STATE_CONTROLLERS: &str = "not-documented/state-controllers.txt";
pub const NOT_DOCUMENTED_TRIGGERS: &str = "not-documented/triggers.txt";
pub const NOT_DOCUMENTED_CONST_KEYS: &str = "not-documented/const-keys.txt";
pub const NOT_DOCUMENTED_HIT_VAR_KEYS: &str = "not-documented/gethitvar-keys.txt";

impl Catalog {
    /// Reads the code and the lists. Fails on a section that doesn't read, not on a name that
    /// isn't documented: [`Catalog::problems`] says that.
    pub fn read(repository: &Repository) -> Result<Self, String> {
        let key_files = [CONST_KEY_SOURCE, HIT_VAR_KEY_SOURCE];
        let controller_items = items_in_folder(repository, CONTROLLER_SOURCES, &[])?;
        let trigger_items = items_in_folder(repository, TRIGGER_SOURCES, &key_files)?;
        let hit_var_items = items_in_file(repository, HIT_VAR_KEY_SOURCE)?;
        let const_items = items_in_file(repository, CONST_KEY_SOURCE)?;
        Ok(Self {
            state_controllers: ItemGroup {
                accepted: accepted(repository, CONTROLLER_NAMES)?,
                documented: documented_names(&controller_items)?,
                not_documented: not_documented(repository, NOT_DOCUMENTED_STATE_CONTROLLERS)?,
            },
            triggers: ItemGroup {
                accepted: accepted(repository, TRIGGER_NAMES)?,
                documented: documented_names(&trigger_items)?,
                not_documented: not_documented(repository, NOT_DOCUMENTED_TRIGGERS)?,
            },
            const_keys: KeyGroup {
                accepted: CONST_KEYS
                    .iter()
                    .enumerate()
                    .map(|(index, key)| {
                        // What `Const(...)` answers for it, as the trigger works it out.
                        let trigger = Trigger::Const(ConstKey(index as u8));
                        AcceptedKey {
                            name: key.name.to_ascii_lowercase(),
                            answers_as: answers_as(trigger.value_type(), trigger.unit()),
                        }
                    })
                    .collect(),
                documented: keys_in_tables(&const_items)?,
                not_documented: not_documented(repository, NOT_DOCUMENTED_CONST_KEYS)?,
            },
            hit_var_keys: KeyGroup {
                accepted: accepted(repository, HIT_VAR_KEY_NAMES)?
                    .into_iter()
                    .map(|name| {
                        let key = HitVarKey::from_name(&name)
                            .ok_or_else(|| format!("HitVarKey::from_name doesn't take {name}"))?;
                        Ok(AcceptedKey {
                            answers_as: answers_as(key.value_type(), key.unit()),
                            name,
                        })
                    })
                    .collect::<Result<_, String>>()?,
                documented: keys_in_sections(&hit_var_items)?,
                not_documented: not_documented(repository, NOT_DOCUMENTED_HIT_VAR_KEYS)?,
            },
        })
    }

    /// What the guard tests refuse: a name the engine accepts that is neither documented nor
    /// listed as not documented yet, one that is both, a documented or listed name the engine
    /// doesn't accept, and a name documented or listed twice.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let names = |documented: &[DocumentedName]| -> Vec<String> {
            documented.iter().map(|entry| entry.name.clone()).collect()
        };
        let key_names = |documented: &[DocumentedKey]| -> Vec<String> {
            documented.iter().flat_map(|entry| entry.names.clone()).collect()
        };
        let key_list = |keys: &[AcceptedKey]| -> Vec<String> { keys.iter().map(|key| key.name.clone()).collect() };
        coverage_problems(
            "state controller",
            &self.state_controllers.accepted,
            &names(&self.state_controllers.documented),
            &self.state_controllers.not_documented,
            NOT_DOCUMENTED_STATE_CONTROLLERS,
            &mut problems,
        );
        coverage_problems(
            "trigger",
            &self.triggers.accepted,
            &names(&self.triggers.documented),
            &self.triggers.not_documented,
            NOT_DOCUMENTED_TRIGGERS,
            &mut problems,
        );
        coverage_problems(
            "Const key",
            &key_list(&self.const_keys.accepted),
            &key_names(&self.const_keys.documented),
            &self.const_keys.not_documented,
            NOT_DOCUMENTED_CONST_KEYS,
            &mut problems,
        );
        coverage_problems(
            "GetHitVar key",
            &key_list(&self.hit_var_keys.accepted),
            &key_names(&self.hit_var_keys.documented),
            &self.hit_var_keys.not_documented,
            NOT_DOCUMENTED_HIT_VAR_KEYS,
            &mut problems,
        );
        problems
    }
}

/// `what` an answer is, as the key pages say it.
fn answers_as(value_type: ValueType, unit: Unit) -> String {
    let kind = match value_type {
        ValueType::Int => "int",
        ValueType::Float => "float",
    };
    match unit {
        Unit::None => kind.to_string(),
        Unit::Local | Unit::LocalTruncated => format!("{kind}, a length"),
    }
}

/// Adds to `problems` what is wrong with how `documented` and `listed` cover `accepted`, all
/// compared in lower case.
pub fn coverage_problems(
    what: &str,
    accepted: &[String],
    documented: &[String],
    listed: &[String],
    list_file: &str,
    problems: &mut Vec<String>,
) {
    let lower = |names: &[String]| -> Vec<String> { names.iter().map(|name| name.to_ascii_lowercase()).collect() };
    let (accepted, documented_lower, listed_lower) = (lower(accepted), lower(documented), lower(listed));
    for name in &accepted {
        if !documented_lower.contains(name) && !listed_lower.contains(name) {
            problems.push(format!(
                "the {what} {name} has no # Reference section: write one, or add it to {list_file}"
            ));
        }
    }
    for (index, name) in documented_lower.iter().enumerate() {
        if listed_lower.contains(name) {
            problems.push(format!(
                "the {what} {} is documented: take it off {list_file}",
                documented[index]
            ));
        }
        if !accepted.contains(name) {
            problems.push(format!(
                "a # Reference section names the {what} {}, which the engine doesn't accept",
                documented[index]
            ));
        }
        if documented_lower[..index].contains(name) {
            problems.push(format!("the {what} {} is documented twice", documented[index]));
        }
    }
    for (index, name) in listed_lower.iter().enumerate() {
        if !accepted.contains(name) {
            problems.push(format!(
                "{list_file} lists {}, which isn't a {what} the engine accepts",
                listed[index]
            ));
        }
        if listed_lower[..index].contains(name) {
            problems.push(format!("{list_file} lists {} twice", listed[index]));
        }
    }
}

fn accepted(repository: &Repository, (file, function): (&str, &str)) -> Result<Vec<String>, String> {
    names_matched_in(&repository.path(file), function)
}

fn not_documented(repository: &Repository, list: &str) -> Result<Vec<String>, String> {
    let path = repository.generator_path(list);
    let text = std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect())
}

/// The documented items of every Rust file in `folder` and the folders inside it, but `skipped`.
fn items_in_folder(repository: &Repository, folder: &str, skipped: &[&str]) -> Result<Vec<DocumentedItem>, String> {
    let mut files = Vec::new();
    rust_files(&repository.path(folder), folder, &mut files)?;
    files.sort();
    let mut items = Vec::new();
    for file in files.iter().filter(|file| !skipped.contains(&file.as_str())) {
        items.extend(items_in_file(repository, file)?);
    }
    Ok(items)
}

fn items_in_file(repository: &Repository, file: &str) -> Result<Vec<DocumentedItem>, String> {
    documented_items(&repository.path(file), file)
}

fn rust_files(path: &Path, name: &str, files: &mut Vec<String>) -> Result<(), String> {
    let entries = std::fs::read_dir(path).map_err(|error| format!("{}: {error}", path.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let entry_name = format!("{name}/{}", entry.file_name().to_string_lossy());
        let entry_path = entry.path();
        if entry_path.is_dir() {
            rust_files(&entry_path, &entry_name, files)?;
        } else if entry_name.ends_with(".rs") {
            files.push(entry_name);
        }
    }
    Ok(())
}

/// One entry for each name of each item section.
fn documented_names(items: &[DocumentedItem]) -> Result<Vec<DocumentedName>, String> {
    let mut names = Vec::new();
    for item in items {
        for block in &item.blocks {
            let ReferenceBlock::Item(section) = block else {
                return Err(format!(
                    "{}:{}: a key table belongs to a table of keys, not to {}",
                    item.file, item.line, item.item
                ));
            };
            names.extend(section.names.iter().map(|name| DocumentedName {
                name: name.clone(),
                section: section.clone(),
                file: item.file.clone(),
                line: item.line,
            }));
        }
    }
    Ok(names)
}

/// Keys documented in a section each, with no subsections: what they answer is their summary.
fn keys_in_sections(items: &[DocumentedItem]) -> Result<Vec<DocumentedKey>, String> {
    let mut keys = Vec::new();
    for item in items {
        for block in &item.blocks {
            let ReferenceBlock::Item(section) = block else {
                return Err(format!(
                    "{}:{}: a key here takes a section, not a table",
                    item.file, item.line
                ));
            };
            if !section.parts.is_empty() || section.differs.is_some() {
                return Err(format!(
                    "{}:{}: a key's section is its summary alone, which goes in a table cell",
                    item.file, item.line
                ));
            }
            keys.push(DocumentedKey {
                names: section.names.clone(),
                what_it_answers: section.summary.replace('\n', " "),
                origin: section.origin,
                support: section.support,
                file: item.file.clone(),
                line: item.line,
            });
        }
    }
    Ok(keys)
}

/// Keys documented in a table, one row each.
fn keys_in_tables(items: &[DocumentedItem]) -> Result<Vec<DocumentedKey>, String> {
    let mut keys = Vec::new();
    for item in items {
        for block in &item.blocks {
            let ReferenceBlock::KeyTable(rows) = block else {
                return Err(format!("{}:{}: the keys here take a key table", item.file, item.line));
            };
            keys.extend(rows.iter().map(|row: &KeyTableRow| DocumentedKey {
                names: row.names.clone(),
                what_it_answers: row.what_it_answers.clone(),
                origin: row.origin,
                support: row.support,
                file: item.file.clone(),
                line: item.line,
            }));
        }
    }
    Ok(keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn full_coverage_has_no_problems() {
        let mut problems = Vec::new();
        coverage_problems(
            "trigger",
            &strings(&["time", "vel"]),
            &strings(&["Time"]),
            &strings(&["Vel"]),
            "list.txt",
            &mut problems,
        );
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn every_gap_and_overlap_is_a_problem() {
        let mut problems = Vec::new();
        coverage_problems(
            "trigger",
            &strings(&["time", "vel", "pos", "life"]),
            &strings(&["Time", "Vel", "Ghost", "Life", "Life"]),
            &strings(&["Vel", "Phantom", "Life"]),
            "list.txt",
            &mut problems,
        );
        let expected = [
            "the trigger pos has no # Reference section",
            "the trigger Vel is documented: take it off list.txt",
            "names the trigger Ghost, which the engine doesn't accept",
            "the trigger Life is documented twice",
            "list.txt lists Phantom, which isn't a trigger",
        ];
        for text in expected {
            assert!(
                problems.iter().any(|problem| problem.contains(text)),
                "{text} in {problems:?}"
            );
        }
    }

    #[test]
    fn a_key_answers_as_its_kind_and_whether_it_is_a_length() {
        assert_eq!(answers_as(ValueType::Int, Unit::None), "int");
        assert_eq!(answers_as(ValueType::Float, Unit::Local), "float, a length");
        assert_eq!(answers_as(ValueType::Int, Unit::LocalTruncated), "int, a length");
    }
}
