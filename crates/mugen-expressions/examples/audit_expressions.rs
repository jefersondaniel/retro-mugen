//! Reads every trigger line and parameter of the characters under a folder, and lists what
//! isn't understood. Run it over stock KFM and over a game:
//!
//! ```text
//! cargo run --release -p mugen-expressions --example audit_expressions -- <game folder>
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use mugen_expressions::{
    is_expression_parameter, parse_expression, parse_expression_list, without_resource_prefix, Names,
};
use mugen_text::{TextFile, ValueSource};

#[derive(Default)]
struct Totals {
    characters: usize,
    trigger_lines: usize,
    parameters: usize,
    not_understood: BTreeMap<String, usize>,
}

fn main() {
    let root = PathBuf::from(std::env::args().nth(1).expect("a game folder"));
    let mut totals = Totals::default();
    for definition in character_definitions(&root) {
        audit_character(&root, &definition, &mut totals);
    }
    println!(
        "{} characters, {} trigger lines, {} parameters",
        totals.characters, totals.trigger_lines, totals.parameters
    );
    let distinct = totals.not_understood.len();
    let lines: usize = totals.not_understood.values().sum();
    println!("not understood: {lines} lines, {distinct} distinct");
    let mut worst: Vec<_> = totals.not_understood.iter().collect();
    worst.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
    for (text, count) in worst.iter().take(200) {
        println!("{count:6}  {text}");
    }
}

/// `chars/<name>/*.def` that name a state file.
fn character_definitions(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(folders) = std::fs::read_dir(root.join("chars")) else {
        return found;
    };
    for folder in folders.flatten() {
        let Ok(files) = std::fs::read_dir(folder.path()) else {
            continue;
        };
        for file in files.flatten() {
            let path = file.path();
            if path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("def"))
            {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

fn read(path: &Path) -> Option<TextFile> {
    std::fs::read(path).ok().map(|bytes| TextFile::from_bytes(&bytes))
}

/// A file a character names: next to it, or in the game's folders.
fn find(root: &Path, character: &Path, name: &str) -> Option<PathBuf> {
    let name = name.replace('\\', "/");
    [character.join(&name), root.join("data").join(&name), root.join(&name)]
        .into_iter()
        .find(|path| path.is_file())
}

fn audit_character(root: &Path, definition: &Path, totals: &mut Totals) {
    let Some(file) = read(definition) else { return };
    let Some(files) = file.section("Files") else { return };
    let folder = definition.parent().unwrap();
    let mut state_files = Vec::new();
    let mut names = Vec::new();
    for key in ["cmd", "cns", "st", "stcommon"] {
        if let Some(name) = files.text(key) {
            names.push(name.to_string());
        }
    }
    for number in 0..10 {
        if let Some(name) = files.text(&format!("st{number}")) {
            names.push(name.to_string());
        }
    }
    let mut commands = Vec::new();
    for name in names {
        let Some(path) = find(root, folder, &name) else {
            continue;
        };
        let Some(text) = read(&path) else { continue };
        for section in text.sections_named("Command") {
            if let Some(command) = section.raw("name") {
                commands.push(command.trim().trim_matches('"').to_string());
            }
        }
        state_files.push(text);
    }
    if state_files.is_empty() {
        return;
    }
    totals.characters += 1;
    let mut names = Names::new(commands);
    for text in &state_files {
        audit_file(text, &mut names, totals);
    }
}

fn audit_file(text: &TextFile, names: &mut Names, totals: &mut Totals) {
    for section in text.sections() {
        let name = section.name().to_ascii_lowercase();
        if !name.starts_with("state ") && !name.starts_with("statedef") {
            continue;
        }
        let controller = section.text("type").unwrap_or_default().to_ascii_lowercase();
        // These write attack attributes where other controllers write expressions.
        let value_is_attributes = matches!(controller.as_str(), "hitby" | "nothitby");
        // This does nothing, so nothing reads what else it says.
        let parameters_are_ignored = controller == "null";
        for entry in section.entries() {
            let key = entry.key.to_ascii_lowercase();
            if (value_is_attributes && key.starts_with("value"))
                || (parameters_are_ignored && !key.starts_with("trigger"))
            {
                continue;
            }
            if key.starts_with("trigger") {
                totals.trigger_lines += 1;
                if let Err(error) = parse_expression(entry.value, names) {
                    note(totals, "trigger", entry.value, &error.message);
                }
            } else if is_expression_parameter(&key) {
                totals.parameters += 1;
                audit_parameter(&key, entry.value, names, totals);
            }
        }
    }
}

fn audit_parameter(key: &str, value: &str, names: &mut Names, totals: &mut Totals) {
    // `BindToTarget` ends its position with a word for where on the target.
    let value = strip_body_part(value);
    if parse_expression_list(value, names).is_ok() {
        return;
    }
    if let Some(rest) = without_resource_prefix(value) {
        if parse_expression_list(rest, names).is_ok() {
            return;
        }
    }
    if let Err(error) = parse_expression_list(value, names) {
        note(totals, key, value, &error.message);
    }
}

fn strip_body_part(value: &str) -> &str {
    match value.rsplit_once(',') {
        Some((rest, last)) if ["foot", "mid", "head"].contains(&last.trim().to_ascii_lowercase().as_str()) => rest,
        _ => value,
    }
}

fn note(totals: &mut Totals, key: &str, text: &str, message: &str) {
    let shown: String = text.chars().take(90).collect();
    *totals
        .not_understood
        .entry(format!("{key} | {message} | {shown}"))
        .or_default() += 1;
}
