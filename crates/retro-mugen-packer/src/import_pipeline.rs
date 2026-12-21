//! The steps of `import` and `check`, in order, and `select-cache`:
//!
//! 1. open the input ([`SourceFormat`]) and check it against the limits;
//! 2. find the game folder, follow its references and plan the case repair
//!    ([`crate::import_plan::ImportPlan`]), unpacking the characters the select list names as
//!    archives and planning again ([`plan_import`]); `check` reports here;
//! 3. write the output folder ([`write_output`]);
//! 4. write the select cache ([`write_select_cache`]);
//! 5. work out `data/online.manifest` again
//!    ([`write_online_manifest`]), last, as every step before changes files;
//! 6. write the report.
//!
//! `select-cache <folder>` runs steps 4 and 5 on a folder already prepared: the one command that
//! writes into an existing folder.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::character_archives::plan_import;
use crate::command_line::{GameOptions, PackerCommand};
use crate::game_root::RootProblem;
use crate::import_plan::{Refusal, REPORT_FILE_NAME};
use crate::import_report::{ImportReport, WrittenSteps};
use crate::manifest_step::{write_online_manifest, ManifestOutcome};
use crate::output_writer::{write_output, DiskOutput};
use crate::resolved_path::resolved;
use crate::select_cache_step::{write_select_cache, SelectCacheOutcome};
use crate::source_format::SourceFormat;

/// The game is ready.
const READY: u8 = 0;
/// The output was written, or would be, but the report lists problems.
const PROBLEMS_REMAIN: u8 = 1;
/// The input can't be used, or the output can't be written.
const REFUSED: u8 = 2;

pub fn run(command: PackerCommand) -> ExitCode {
    let result = match command {
        PackerCommand::Import { game, output, options } => import(&game, &output, &options),
        PackerCommand::Check { game, options } => check(&game, &options),
        PackerCommand::SelectCache { folder } => select_cache(&folder),
    };
    match result {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("retro-mugen-packer: {message}");
            ExitCode::from(REFUSED)
        }
    }
}

fn check(game: &Path, options: &GameOptions) -> Result<u8, String> {
    let limits = options.limits();
    let source = SourceFormat::of(game)
        .and_then(|format| format.open(game, &limits))
        .map_err(|error| error.to_string())?;
    let (_, plan) = plan_import(source, options.root.as_deref(), &limits).map_err(refusal_text)?;
    let report = ImportReport {
        plan: &plan,
        input: game.display().to_string(),
        steps: None,
    };
    print!("{}", report.full());
    Ok(exit_code(&report))
}

fn import(game: &Path, output: &Path, options: &GameOptions) -> Result<u8, String> {
    // The folder the disk has at `output`, checked, made and written to alike.
    let output = check_output(game, output)?;
    let output = output.as_path();
    let limits = options.limits();
    let source = SourceFormat::of(game)
        .and_then(|format| format.open(game, &limits))
        .map_err(|error| error.to_string())?;
    let (mut source, plan) = plan_import(source, options.root.as_deref(), &limits).map_err(refusal_text)?;
    fs::create_dir_all(output).map_err(|error| format!("{} can't be made: {error}", output.display()))?;
    write_output(&plan, &mut *source, &mut DiskOutput::new(output), &limits)
        .map_err(|error| format!("the output is incomplete, {error}"))?;
    let select_cache = write_select_cache(output);
    let manifest = write_online_manifest(output);
    let report = ImportReport {
        plan: &plan,
        input: game.display().to_string(),
        steps: Some(WrittenSteps { select_cache, manifest }),
    };
    let report_path = output.join(REPORT_FILE_NAME);
    fs::write(&report_path, report.full())
        .map_err(|error| format!("{} can't be written: {error}", report_path.display()))?;
    print!("{}", report.summary());
    println!("report: {}", report_path.display());
    Ok(exit_code(&report))
}

/// Writes the select cache of a folder already prepared again, and its online manifest, since
/// the roster or the motif may have changed: a manifest left stale would be trusted as it is.
fn select_cache(folder: &Path) -> Result<u8, String> {
    if !folder.is_dir() {
        return Err(format!("{} is not a folder", folder.display()));
    }
    let outcome = write_select_cache(folder);
    println!("select cache: {outcome}");
    if let SelectCacheOutcome::Written { left_out, .. } = &outcome {
        for reason in left_out {
            println!("  left out: {reason}");
        }
    }
    let manifest = write_online_manifest(folder);
    println!("online manifest: {manifest}");
    let written = matches!(outcome, SelectCacheOutcome::Written { .. });
    let manifest_written = matches!(manifest, ManifestOutcome::Written { .. });
    Ok(if written && manifest_written {
        READY
    } else {
        PROBLEMS_REMAIN
    })
}

fn exit_code(report: &ImportReport) -> u8 {
    if report.problems() == 0 {
        READY
    } else {
        PROBLEMS_REMAIN
    }
}

/// Where `output` is on disk, links and `..` followed, refused when it isn't a new or empty
/// folder, or is inside the game folder.
fn check_output(game: &Path, output: &Path) -> Result<PathBuf, String> {
    let output = resolved(output);
    if output.exists() {
        let empty = fs::read_dir(&output)
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(false);
        if !empty {
            return Err(format!("{} exists and isn't an empty folder", output.display()));
        }
    }
    if output.starts_with(resolved(game)) {
        return Err(format!(
            "{} is inside the game folder, which is never changed",
            output.display()
        ));
    }
    Ok(output)
}

fn refusal_text(refusal: Refusal) -> String {
    match refusal {
        Refusal::Unreadable(error) => format!("the input can't be read: {error}"),
        Refusal::OverLimits(why) => format!("the input is refused: {why}"),
        Refusal::Root(RootProblem::NoGame { found }) => format!(
            "no folder of the input holds data/mugen.cfg; its top holds: {}",
            if found.is_empty() {
                "nothing".to_string()
            } else {
                found.join(", ")
            }
        ),
        Refusal::Root(RootProblem::SeveralGames { roots }) => format!(
            "several folders hold data/mugen.cfg; choose one with --root: {}",
            roots.join(", ")
        ),
        Refusal::Root(RootProblem::NotAGame { requested, roots }) => format!(
            "--root {requested} names no game folder; these hold data/mugen.cfg: {}",
            roots.join(", ")
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_output_under_a_link_to_the_game_is_inside_it() {
        // Beside the test program, in the build's own folder.
        let program = std::env::current_exe().unwrap();
        let runs = program.with_file_name("an_output_under_a_link_to_the_game");
        let _ = fs::remove_dir_all(&runs);
        let game = runs.join("game");
        fs::create_dir_all(&game).unwrap();
        let link = runs.join("link");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&game, &link).unwrap();
        #[cfg(unix)]
        assert!(check_output(&game, &link.join("prepared").join("game")).is_err());
        // A `..` after a folder not made yet climbs back into the game.
        let climbing = runs.join("not made").join("..").join("game").join("prepared");
        assert!(check_output(&game, &climbing).is_err());
        // A folder with files in it, reached through a folder not made yet.
        fs::create_dir_all(runs.join("populated")).unwrap();
        fs::write(runs.join("populated").join("kept"), b"kept").unwrap();
        let through_missing = runs.join("not made").join("..").join("populated");
        assert!(check_output(&game, &through_missing).is_err());
        assert!(check_output(&game, &runs.join("prepared")).is_ok());
        fs::remove_dir_all(&runs).unwrap();
    }
}
