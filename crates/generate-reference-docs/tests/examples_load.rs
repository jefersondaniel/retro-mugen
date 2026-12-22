//! Every `[State]` and `[Statedef]` example on the site loads, on the generated pages and on the
//! handwritten ones. It says nothing of what an example does once it runs.

use std::fs;
use std::path::Path;

use generate_reference_docs::{reference_pages, Catalog, Page, Repository};
use mugen_commands::CommandList;
use mugen_states::{StateFileCursor, StatesBuilder};
use mugen_text::TextFile;

const HANDWRITTEN_PAGES: &str = "docs/src/content/docs";
const EXAMPLE_START: &str = "```ini\n";
const EXAMPLE_END: &str = "```";
const STATE_HEADER: &str = "[state ";
const STATE_DEFINITION_HEADER: &str = "[statedef";
/// The language the commands are read in: any, as no example has language sections.
const LANGUAGE: &str = "en";

/// Every page under `folder`, with the generated ones an earlier build left there.
fn pages_on_disk(folder: &Path, pages: &mut Vec<Page>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            pages_on_disk(&path, pages);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "md" || extension == "mdx")
        {
            pages.push(Page {
                path: path.display().to_string(),
                text: fs::read_to_string(&path).unwrap(),
            });
        }
    }
}

fn state_examples(page: &str) -> impl Iterator<Item = &str> {
    page.split(EXAMPLE_START)
        .skip(1)
        .filter_map(|rest| rest.split(EXAMPLE_END).next())
        .filter(|example| {
            let example = example.to_ascii_lowercase();
            example.contains(STATE_HEADER) || example.contains(STATE_DEFINITION_HEADER)
        })
}

/// A command for each text in quotes, so an example can ask for any `Command`.
fn commands_named_in(example: &str) -> CommandList {
    let commands: String = example
        .lines()
        .filter_map(|line| line.split('"').nth(1))
        .map(|name| format!("[Command]\nname = \"{name}\"\ncommand = a\n"))
        .collect();
    CommandList::from_text(&TextFile::parse(&commands), LANGUAGE)
}

/// What is wrong with an example, as the engine says it.
fn problems_of(example: &str) -> Vec<String> {
    let has_definition = example.to_ascii_lowercase().contains(STATE_DEFINITION_HEADER);
    let text = if has_definition {
        example.to_string()
    } else {
        format!("[Statedef 0]\n{example}")
    };
    let commands = commands_named_in(example);
    let mut states = StatesBuilder::new(&commands);
    let mut cursor = StateFileCursor::new(TextFile::parse(&text), true);
    if let Err(error) = states.advance(&mut cursor, usize::MAX) {
        return vec![format!("{error:?}")];
    }
    states.problems().iter().map(|problem| format!("{problem:?}")).collect()
}

#[test]
fn every_state_example_loads() {
    let repository = Repository::of_this_crate();
    let catalog = Catalog::read(&repository).unwrap_or_else(|error| panic!("{error}"));
    let mut pages = Vec::new();
    // The generated pages on disk can be older than the code.
    pages_on_disk(&repository.path(HANDWRITTEN_PAGES), &mut pages);
    pages.retain(|page| !page.text.contains("Written by generate-reference-docs"));
    pages.extend(reference_pages(&catalog, "0000000"));

    let mut examples = 0;
    let mut problems = Vec::new();
    for page in &pages {
        for example in state_examples(&page.text) {
            examples += 1;
            problems.extend(
                problems_of(example)
                    .into_iter()
                    .map(|problem| format!("{}: {problem}", page.path)),
            );
        }
    }
    assert!(
        examples > catalog.state_controllers.documented.len(),
        "only {examples} examples were found"
    );
    assert!(problems.is_empty(), "\n{}\n", problems.join("\n"));
}

#[test]
fn an_example_that_does_not_load_is_a_problem() {
    let example = "[State 200, A]\ntype = Null\ntrigger1 = StateNo = [200, 210] && MoveContact\n";
    assert_eq!(problems_of(example).len(), 1);
}
