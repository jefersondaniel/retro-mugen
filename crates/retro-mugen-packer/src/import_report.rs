//! [`ImportReport`]: what an import did and what is left, as a short summary for the terminal
//! and a full report for the output folder.

use std::collections::BTreeMap;
use std::fmt::Write;

use crate::case_repair::{Conflict, Outcome};
use crate::character_archives::UnpackingOutcome;
use crate::content_tree::StoredSpelling;
use crate::file_policy::{CopyDecision, SkipCause};
use crate::import_plan::ImportPlan;
use crate::manifest_step::ManifestOutcome;
use crate::references::{Reference, ReferencePlace};
use crate::select_cache_step::SelectCacheOutcome;

/// How many references each outcome has.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct OutcomeCounts {
    pub exact: usize,
    pub repaired: usize,
    pub conflicts: usize,
    pub missing: usize,
    pub names_no_file: usize,
    pub placeholders: usize,
    pub optional_absent: usize,
    pub absent_in_one_language: usize,
}

impl OutcomeCounts {
    fn of(outcomes: &[Outcome]) -> Self {
        let mut counts = Self::default();
        for outcome in outcomes {
            match outcome {
                Outcome::Exact => counts.exact += 1,
                Outcome::Repaired { .. } => counts.repaired += 1,
                Outcome::Conflict(_) => counts.conflicts += 1,
                Outcome::Missing { .. } => counts.missing += 1,
                Outcome::NamesNoFile => counts.names_no_file += 1,
                Outcome::Placeholder => counts.placeholders += 1,
                Outcome::OptionalAbsent => counts.optional_absent += 1,
                Outcome::AbsentInOneLanguage => counts.absent_in_one_language += 1,
            }
        }
        counts
    }
}

/// What the steps after the plan did, when the import wrote an output.
pub struct WrittenSteps {
    pub select_cache: SelectCacheOutcome,
    pub manifest: ManifestOutcome,
}

pub struct ImportReport<'a> {
    pub plan: &'a ImportPlan,
    pub input: String,
    pub steps: Option<WrittenSteps>,
}

impl ImportReport<'_> {
    pub fn counts(&self) -> OutcomeCounts {
        OutcomeCounts::of(&self.plan.repair.outcomes)
    }

    /// Problems left in the output: conflicts, missing files, files that couldn't be read, and a
    /// manifest that couldn't be written.
    pub fn problems(&self) -> usize {
        let counts = self.counts();
        let manifest_failed = self
            .steps
            .as_ref()
            .is_some_and(|steps| matches!(steps.manifest, ManifestOutcome::Failed(_)));
        counts.conflicts + counts.missing + self.plan.unread.len() + usize::from(manifest_failed)
    }

    /// The few lines printed when the import is done.
    pub fn summary(&self) -> String {
        let plan = self.plan;
        let counts = self.counts();
        let copied: Vec<_> = plan.copied().collect();
        let bytes: u64 = copied.iter().map(|copy| copy.size).sum();
        let not_copied = plan.copies.len() - copied.len();
        let mut text = String::new();
        let _ = writeln!(text, "game folder: {}", plan.root);
        let _ = writeln!(
            text,
            "references: {} — {} exact, {} repaired, {} conflicts, {} missing, {} naming no file, {} optional and absent, {} absent in one language",
            plan.repair.outcomes.len() - counts.placeholders,
            counts.exact,
            counts.repaired,
            counts.conflicts,
            counts.missing,
            counts.names_no_file,
            counts.optional_absent,
            counts.absent_in_one_language
        );
        if counts.placeholders > 0 {
            let _ = writeln!(
                text,
                "placeholders: {} select rows that name no character (empty cells) or music written `blank`",
                counts.placeholders
            );
        }
        let _ = writeln!(
            text,
            "changes: {} renamed, {} lines rewritten",
            plan.repair.renames.len(),
            plan.repair.rewrites.len()
        );
        let _ = writeln!(
            text,
            "files: {} copied ({} MB), {} not copied, {} entries skipped, {} outside the game folder",
            copied.len(),
            bytes / crate::archive_limits::BYTES_PER_MEGABYTE,
            not_copied,
            plan.skipped_entries.len(),
            plan.outside_root
        );
        if !plan.character_archives.is_empty() {
            let unpacked = plan
                .character_archives
                .iter()
                .filter(|archive| matches!(archive.outcome, UnpackingOutcome::Unpacked { .. }))
                .count();
            let _ = writeln!(
                text,
                "character archives: {unpacked} unpacked, {} left packed",
                plan.character_archives.len() - unpacked
            );
        }
        if !plan.unread.is_empty() {
            let _ = writeln!(text, "files that couldn't be read: {}", plan.unread.len());
        }
        if let Some(steps) = &self.steps {
            let _ = writeln!(text, "select cache: {}", steps.select_cache);
            let _ = writeln!(text, "online manifest: {}", steps.manifest);
        }
        text
    }

    /// Everything, for the report file.
    pub fn full(&self) -> String {
        let plan = self.plan;
        let mut text = String::new();
        let _ = writeln!(text, "retro-mugen-packer report");
        let _ = writeln!(text, "input: {}", self.input);
        let _ = writeln!(text);
        text.push_str(&self.summary());
        section(
            &mut text,
            "Character archives unpacked, each into the folder of its own name",
            plan.character_archives
                .iter()
                .filter(|archive| matches!(archive.outcome, UnpackingOutcome::Unpacked { .. }))
                .map(ToString::to_string),
        );
        section(
            &mut text,
            "Character archives left packed (their rows are missing files)",
            plan.character_archives
                .iter()
                .filter(|archive| matches!(archive.outcome, UnpackingOutcome::LeftPacked(_)))
                .map(ToString::to_string),
        );
        section(
            &mut text,
            "Renamed to lowercase",
            plan.repair
                .renames
                .iter()
                .map(|rename| format!("{} -> {}", rename.before, rename.after)),
        );
        section(
            &mut text,
            "Rewritten lines",
            plan.repair.rewrites.iter().map(|rewrite| {
                format!(
                    "{}:{}: {} -> {}",
                    plan.tree.path(rewrite.file, &plan.repair.final_names),
                    rewrite.line,
                    rewrite.before,
                    rewrite.after
                )
            }),
        );
        let listed = |wanted: fn(&Outcome) -> bool| {
            plan.repair
                .outcomes
                .iter()
                .zip(&plan.inventory.references)
                .filter(move |(outcome, _)| wanted(outcome))
        };
        section(
            &mut text,
            "Conflicts (rename or rewrite by hand, then import again)",
            listed(|outcome| matches!(outcome, Outcome::Conflict(_))).map(|(outcome, reference)| {
                let Outcome::Conflict(conflict) = outcome else {
                    unreachable!("filtered")
                };
                format!("{}: {}", self.place(reference), conflict_text(conflict))
            }),
        );
        section(
            &mut text,
            "Missing files (no file has this name, in any case, where it is looked for)",
            listed(|outcome| matches!(outcome, Outcome::Missing { .. })).map(|(outcome, reference)| {
                let Outcome::Missing { elsewhere } = outcome else {
                    unreachable!("filtered")
                };
                let mut line = self.place(reference);
                if !elsewhere.is_empty() {
                    let _ = write!(line, " (a file of that name is at {}; not moved)", elsewhere.join(", "));
                }
                line
            }),
        );
        section(
            &mut text,
            "Written to name no file (a row written as a folder, music such as `blank`)",
            listed(|outcome| *outcome == Outcome::NamesNoFile).map(|(_, reference)| self.place(reference)),
        );
        section(
            &mut text,
            "Optional files absent (the engine does without them: its own fonts, the debug start stage, TrueType fonts expected from Windows)",
            listed(|outcome| *outcome == Outcome::OptionalAbsent).map(|(_, reference)| self.place(reference)),
        );
        section(
            &mut text,
            "Absent in one language (named only in the section of another language than mugen.cfg's, such as `[ja.Files]`, read only when the player picks it)",
            listed(|outcome| *outcome == Outcome::AbsentInOneLanguage).map(|(_, reference)| self.place(reference)),
        );
        if let Some(SelectCacheOutcome::Written { left_out, .. }) = self.steps.as_ref().map(|steps| &steps.select_cache)
        {
            section(
                &mut text,
                "Left out of the select cache (read from their own files)",
                left_out.iter().cloned(),
            );
        }
        section(
            &mut text,
            "Files followed but not read",
            plan.unread.iter().map(|(path, why)| format!("{path}: {why}")),
        );
        section(
            &mut text,
            "Entries skipped while reading the input",
            plan.skipped_entries
                .iter()
                .map(|skipped| format!("{}: {}", skipped.name, skipped.reason)),
        );
        let mut not_copied: BTreeMap<SkipCause, Vec<String>> = BTreeMap::new();
        for copy in &plan.copies {
            if let CopyDecision::Skip(cause) = copy.decision {
                not_copied
                    .entry(cause)
                    .or_default()
                    .push(plan.tree.path(copy.node, &StoredSpelling));
            }
        }
        for (cause, paths) in not_copied {
            section(&mut text, &format!("Not copied: {cause}"), paths.into_iter());
        }
        section(
            &mut text,
            "Names that aren't ASCII (check they read as their maker meant)",
            plan.non_ascii_names.iter().cloned(),
        );
        text
    }

    /// Where a reference is written, what it names and how it is written.
    fn place(&self, reference: &Reference) -> String {
        let plan = self.plan;
        let at = match reference.place {
            ReferencePlace::Engine => "(the engine)".to_string(),
            ReferencePlace::Line { file, line, .. } => {
                format!("{}:{line}", plan.tree.path(file, &plan.repair.final_names))
            }
        };
        format!("{at}: {} `{}`", reference.kind, reference.written)
    }
}

fn conflict_text(conflict: &Conflict) -> String {
    match conflict {
        Conflict::NamesDifferOnlyInCase { folder, names } => {
            format!(
                "{} hold {}, which differ only in case",
                shown_folder(folder),
                names.join(", ")
            )
        }
        Conflict::RenameWouldCollide { path, names } => {
            format!(
                "{path} can't be renamed to lowercase: {} would share a name",
                names.join(", ")
            )
        }
        Conflict::CannotRewrite { reason } => format!("can't be rewritten: {reason}"),
        Conflict::ReachesAnotherFile { path, .. } => format!("spelled again, it would reach {path} first"),
        Conflict::RenameWouldRedirect { path } => {
            format!("renaming {path} to lowercase would make another reference read it instead of its own file")
        }
    }
}

fn shown_folder(folder: &str) -> String {
    if folder.is_empty() {
        "the game folder's top".to_string()
    } else {
        format!("{folder}/")
    }
}

/// A titled list, left out when it is empty.
fn section(text: &mut String, title: &str, lines: impl Iterator<Item = String>) {
    let lines: Vec<String> = lines.collect();
    if lines.is_empty() {
        return;
    }
    let _ = writeln!(text, "\n== {title} ({})", lines.len());
    for line in lines {
        let _ = writeln!(text, "  {line}");
    }
}
