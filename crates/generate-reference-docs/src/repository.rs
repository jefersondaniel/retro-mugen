//! [`Repository`]: where the code the pages come from is, and the commit their links point at.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Where a page's **Source** link points: the file at a fixed commit, never at `main`
/// (docs/WRITING.md, "Links to the code").
const BLOB_ADDRESS: &str = "https://github.com/jefersondaniel/retro-mugen/blob";
/// The folder of this crate, from the repository's root.
const GENERATOR_FOLDER: &str = "crates/generate-reference-docs";

#[derive(Clone, Debug)]
pub struct Repository {
    root: PathBuf,
}

impl Repository {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// The repository this crate was built in: two folders up from its own.
    pub fn of_this_crate() -> Self {
        let crate_folder = Path::new(env!("CARGO_MANIFEST_DIR"));
        Self::new(crate_folder.join("../.."))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// A path from the repository's root, written with `/`.
    pub fn path(&self, from_root: &str) -> PathBuf {
        self.root.join(from_root)
    }

    /// A path from this crate's folder.
    pub fn generator_path(&self, from_crate: &str) -> PathBuf {
        self.root.join(GENERATOR_FOLDER).join(from_crate)
    }

    /// The commit checked out, as `git rev-parse HEAD` gives it.
    pub fn head_commit(&self) -> Result<String, String> {
        let output = Command::new("git")
            .arg("-C")
            .arg(&self.root)
            .args(["rev-parse", "HEAD"])
            .output()
            .map_err(|error| format!("git rev-parse HEAD: {error}"))?;
        if !output.status.success() {
            return Err(format!(
                "git rev-parse HEAD: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }
}

/// The link to `line` of `file`, from the repository's root, at `commit`.
pub fn source_link(commit: &str, file: &str, line: usize) -> String {
    format!("{BLOB_ADDRESS}/{commit}/{file}#L{line}")
}
