//! `generate-reference-docs [--output FOLDER] [--commit COMMIT]`: writes the state controller and
//! trigger pages of the documentation site from the code's `# Reference` sections.
//!
//! - `--output`: the site's `reference/` folder, `docs/src/content/docs/reference` by default.
//!   Its `state-controllers/` and `triggers/` folders are emptied and written again.
//! - `--commit`: the commit the pages' links to the code point at. By default the
//!   `REFERENCE_DOCS_COMMIT` environment variable, or else the commit checked out.
//!
//! A name without a section that isn't listed as not documented yet is a warning here, so the
//! site still builds; the crate's tests fail on it.

use std::path::PathBuf;
use std::process::ExitCode;

use generate_reference_docs::{reference_pages, write_pages, Catalog, Repository};

/// The site's `reference/` folder, from the repository's root.
const DEFAULT_OUTPUT: &str = "docs/src/content/docs/reference";
const COMMIT_VARIABLE: &str = "REFERENCE_DOCS_COMMIT";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("generate-reference-docs: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let repository = Repository::of_this_crate();
    let mut output = None;
    let mut commit = std::env::var(COMMIT_VARIABLE).ok().filter(|commit| !commit.is_empty());
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        let mut value = || arguments.next().ok_or_else(|| format!("{argument} needs a value"));
        match argument.as_str() {
            "--output" => output = Some(PathBuf::from(value()?)),
            "--commit" => commit = Some(value()?),
            other => return Err(format!("unknown argument {other}; see the crate's main.rs")),
        }
    }
    let output = output.unwrap_or_else(|| repository.path(DEFAULT_OUTPUT));
    let commit = match commit {
        Some(commit) => commit,
        None => repository.head_commit()?,
    };

    let catalog = Catalog::read(&repository)?;
    for problem in catalog.problems() {
        eprintln!("warning: {problem}");
    }
    let pages = reference_pages(&catalog, &commit);
    write_pages(&output, &pages)?;
    let output = output.canonicalize().unwrap_or(output);
    println!(
        "Wrote {} pages to {}. Documented: {} of {} state controllers, {} of {} triggers.",
        pages.len(),
        output.display(),
        catalog.state_controllers.documented.len(),
        catalog.state_controllers.accepted.len(),
        catalog.triggers.documented.len(),
        catalog.triggers.accepted.len(),
    );
    Ok(())
}
