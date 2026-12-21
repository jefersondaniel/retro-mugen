//! Works out the engine version online play matches people on: the workspace's
//! release and the commit built, `<release>+<first 8 hexadecimal digits of the commit>`, however
//! the source was had, so two builds meet only when they are of the same commit.
//!
//! The commit comes from git when the source is a checkout of this repository, else from
//! `source-commit`, which `git archive` fills in (its `export-subst` attribute is in the root
//! `.gitattributes`). When neither says, the version is left empty: the build's identity is
//! unknown, and the game offers no online play. This never fails the build.

use std::path::{Path, PathBuf};
use std::process::Command;

/// What the game reads the version from, with `env!`. Empty when the commit is unknown.
const ENGINE_VERSION_VARIABLE: &str = "RETRO_MUGEN_ENGINE_VERSION";
/// How many hexadecimal digits of the commit a version carries.
const SHORT_COMMIT_DIGITS: usize = 8;
/// The file `git archive` writes the commit into, beside this script. A checkout holds its
/// placeholder, which is no commit.
const SOURCE_COMMIT_FILE: &str = "source-commit";
/// Where this crate is in the repository, to tell this repository's checkout from another one
/// the source may sit in.
const CRATE_IN_REPOSITORY: &str = "crates/retro-mugen-game";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let release = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let crate_folder = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let source_commit = crate_folder.join(SOURCE_COMMIT_FILE);
    println!("cargo:rerun-if-changed={}", source_commit.display());
    let commit = commit_from_git(&crate_folder).or_else(|| commit_from_file(&source_commit));
    let version = match commit {
        Some(commit) if !release.is_empty() => format!("{release}+{}", &commit[..SHORT_COMMIT_DIGITS]),
        _ => String::new(),
    };
    println!("cargo:rustc-env={ENGINE_VERSION_VARIABLE}={version}");
}

/// The commit checked out, when the crate is in a checkout of this repository.
fn commit_from_git(crate_folder: &Path) -> Option<String> {
    let top = PathBuf::from(git(crate_folder, &["rev-parse", "--show-toplevel"])?);
    let in_this_repository = match (
        top.join(CRATE_IN_REPOSITORY).canonicalize(),
        crate_folder.canonicalize(),
    ) {
        (Ok(expected), Ok(actual)) => expected == actual,
        _ => false,
    };
    if !in_this_repository {
        return None;
    }
    watch_the_repository(crate_folder);
    git(crate_folder, &["rev-parse", "HEAD"]).filter(|commit| is_commit(commit))
}

/// The commit `git archive` wrote into `path`, if it did.
fn commit_from_file(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let commit = text.trim();
    is_commit(commit).then(|| commit.to_string())
}

/// Whether `text` is a commit's name: hexadecimal, at least as long as a version carries.
/// `$Format:%H$`, the placeholder of a checkout, isn't.
fn is_commit(text: &str) -> bool {
    text.len() >= SHORT_COMMIT_DIGITS && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Has cargo run this again whenever the commit checked out may have changed: `HEAD`, the
/// branch it names, `packed-refs`, and `HEAD`'s log, which every commit and checkout adds to.
///
/// The branch's own file is watched even before it exists: a branch kept only in `packed-refs`
/// gets one at its next commit, while `HEAD` and `packed-refs` stay as they were. Cargo runs the
/// script on every build while a watched path is missing, which costs a few `git` calls, and
/// what it writes changes only with the commit.
fn watch_the_repository(folder: &Path) {
    let Some(own_folder) = git(folder, &["rev-parse", "--absolute-git-dir"]).map(PathBuf::from) else {
        return;
    };
    // A worktree's branches are kept with the repository it was made from; its `HEAD` and the
    // log of it are its own.
    let common_folder = git(folder, &["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .map_or_else(|| own_folder.clone(), PathBuf::from);
    let head = own_folder.join("HEAD");
    watch(&head);
    if let Ok(text) = std::fs::read_to_string(&head) {
        if let Some(branch) = text.trim().strip_prefix("ref: ") {
            watch(&common_folder.join(branch));
        }
    }
    watch(&common_folder.join("packed-refs"));
    let head_log = own_folder.join("logs/HEAD");
    if head_log.exists() {
        watch(&head_log);
    }
}

fn watch(path: &Path) {
    println!("cargo:rerun-if-changed={}", path.display());
}

/// What git writes for `arguments` run in `folder`, trimmed; `None` when git isn't there, fails
/// or writes nothing.
fn git(folder: &Path, arguments: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(arguments)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?.trim().to_string();
    (!text.is_empty()).then_some(text)
}
