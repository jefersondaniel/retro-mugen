//! [`SelectOutcome`]: a file `select.def` names that a session couldn't use, summed up over
//! every line naming it, and [`ReportedSelectOutcomes`], which tells of each once for as long as
//! the content stays the same.
//!
//! A game can name one missing file on hundreds of lines, to leave cells of its grid empty, and
//! every visit to the select screen reads `select.def` again. Telling of each line, or of each
//! visit, would bury what is new.

use std::fmt;

use mugen_screens::{SelectFile, SelectFileLine};

/// Why a file `select.def` names couldn't be used.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SelectProblem {
    /// The host didn't find it.
    Missing,
    /// None of the places it is looked for has it: `select.def` itself, looked for in each.
    MissingFromEach(Vec<String>),
    /// Its fetch failed, for this reason. It may be there: a new session asks again.
    FetchFailed(String),
    /// It was read, but can't be used: a character's `.def` naming no `sprite`, for one.
    Unusable,
    /// It is written as a folder, such as `stages/` or a character's `kfm/`, so it isn't asked
    /// for.
    WrittenAsFolder,
}

/// What a line names a file as.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NamedAs {
    /// A character, whose cell is left empty without it.
    Character,
    /// A stage, left out without it.
    Stage,
}

/// The lines of `select.def` naming one file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NamingLines {
    pub named_as: NamedAs,
    pub first: SelectFileLine,
    /// How many lines name it: as many cells left empty, or stage lines left out.
    pub count: usize,
}

/// A file `select.def` names that couldn't be used, and the lines it leaves without it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SelectOutcome {
    /// The path asked for, or the stage as written when it is written as a folder.
    pub path: String,
    pub problem: SelectProblem,
    /// `None` for `select.def` itself.
    pub lines: Option<NamingLines>,
}

impl fmt::Display for SelectOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = &self.path;
        match &self.problem {
            SelectProblem::Missing => write!(formatter, "{path} is missing")?,
            SelectProblem::MissingFromEach(candidates) => {
                write!(formatter, "{path} is missing: looked for at {}", candidates.join(", "))?
            }
            SelectProblem::FetchFailed(reason) => write!(formatter, "{path} could not be fetched: {reason}")?,
            SelectProblem::Unusable => write!(formatter, "{path} can't be used")?,
            SelectProblem::WrittenAsFolder => {
                let owner = match self.lines.map(|lines| lines.named_as) {
                    Some(NamedAs::Character) => "a character's",
                    _ => "a stage's",
                };
                write!(formatter, "{path} is a folder, not {owner} .def file")?
            }
        }
        let Some(lines) = &self.lines else {
            return Ok(());
        };
        let what = match (lines.named_as, lines.count) {
            (NamedAs::Character, 1) => "cell left empty",
            (NamedAs::Character, _) => "cells left empty",
            (NamedAs::Stage, 1) => "stage line left out",
            (NamedAs::Stage, _) => "stage lines left out",
        };
        let first = if lines.count == 1 { "" } else { "the first " };
        write!(formatter, "; {} {what}, {first}at {}", lines.count, lines.first)
    }
}

/// The outcomes of one session, gathered line by line.
#[derive(Default, Debug)]
pub(crate) struct SelectOutcomes {
    outcomes: Vec<SelectOutcome>,
}

impl SelectOutcomes {
    /// `select.def` itself couldn't be used.
    pub(crate) fn add_select_file(&mut self, path: String, problem: SelectProblem) {
        self.outcomes.push(SelectOutcome {
            path,
            problem,
            lines: None,
        });
    }

    /// One more line naming `path` as `named_as` is left without it. Lines naming a file
    /// already told of count to its outcome; its first problem stays. Lines may come in any
    /// order, such as characters' lines before `[ExtraStages]` written above them: the first is
    /// the one highest in the file.
    pub(crate) fn add_line(&mut self, path: &str, problem: SelectProblem, named_as: NamedAs, line: SelectFileLine) {
        let same_file = self
            .outcomes
            .iter_mut()
            .find(|outcome| outcome.path == path && outcome.lines.is_some_and(|lines| lines.named_as == named_as));
        if let Some(lines) = same_file.and_then(|outcome| outcome.lines.as_mut()) {
            lines.count += 1;
            if line.location.line < lines.first.location.line {
                lines.first = line;
            }
            return;
        }
        self.outcomes.push(SelectOutcome {
            path: path.to_string(),
            problem,
            lines: Some(NamingLines {
                named_as,
                first: line,
                count: 1,
            }),
        });
    }

    /// The stage at `path`, as [`SelectFile::stage_paths`] gives it, is left out of each line
    /// naming it.
    pub(crate) fn add_stage(&mut self, file: &SelectFile, path: &str, problem: SelectProblem) {
        for line in file.lines_naming_stage(path) {
            self.add_line(path, problem.clone(), NamedAs::Stage, line);
        }
    }

    /// The outcomes in file order, by the first line naming each: `select.def`'s own first.
    pub(crate) fn into_outcomes(mut self) -> Vec<SelectOutcome> {
        self.outcomes
            .sort_by_key(|outcome| outcome.lines.map(|lines| lines.first.location.line));
        self.outcomes
    }
}

/// What has been told of the content's `select.def`: the outcomes of the last session that
/// loaded, so a new session tells only of what changed. It holds one session's outcomes at most.
#[derive(Default, Debug)]
pub struct ReportedSelectOutcomes {
    last: Vec<SelectOutcome>,
}

impl ReportedSelectOutcomes {
    /// The messages of `outcomes` the last session didn't have, in order. `outcomes` are then the
    /// last: one gone and back, such as a fetch failing again after it worked, is told again.
    pub fn report(&mut self, outcomes: Vec<SelectOutcome>) -> Vec<String> {
        let new = outcomes
            .iter()
            .filter(|outcome| !self.last.contains(outcome))
            .map(ToString::to_string)
            .collect();
        self.last = outcomes;
        new
    }
}

#[cfg(test)]
mod tests {
    use mugen_screens::SelectFileSection;
    use mugen_text::SourceLocation;

    use super::*;

    fn line(section: SelectFileSection, line: u32) -> SelectFileLine {
        SelectFileLine {
            section,
            location: SourceLocation { line },
        }
    }

    #[test]
    fn lines_naming_one_file_are_counted_from_the_first() {
        let mut outcomes = SelectOutcomes::default();
        let characters = |number| line(SelectFileSection::Characters, number);
        outcomes.add_line(
            "chars/-/-.def",
            SelectProblem::Missing,
            NamedAs::Character,
            characters(3),
        );
        outcomes.add_line(
            "chars/b/b.def",
            SelectProblem::Unusable,
            NamedAs::Character,
            characters(4),
        );
        outcomes.add_line(
            "chars/-/-.def",
            SelectProblem::Missing,
            NamedAs::Character,
            characters(5),
        );
        let messages: Vec<String> = outcomes.into_outcomes().iter().map(ToString::to_string).collect();
        assert_eq!(
            messages,
            [
                "chars/-/-.def is missing; 2 cells left empty, the first at [Characters] line 3",
                "chars/b/b.def can't be used; 1 cell left empty, at [Characters] line 4",
            ]
        );
    }

    #[test]
    fn each_problem_says_what_it_is() {
        let stage = |problem, count| SelectOutcome {
            path: "stages/".to_string(),
            problem,
            lines: Some(NamingLines {
                named_as: NamedAs::Stage,
                first: line(SelectFileSection::ExtraStages, 7),
                count,
            }),
        };
        assert_eq!(
            stage(SelectProblem::WrittenAsFolder, 1).to_string(),
            "stages/ is a folder, not a stage's .def file; 1 stage line left out, at [ExtraStages] line 7"
        );
        assert_eq!(
            stage(SelectProblem::FetchFailed("timed out".to_string()), 2).to_string(),
            "stages/ could not be fetched: timed out; 2 stage lines left out, the first at [ExtraStages] line 7"
        );
        let select_file = SelectOutcome {
            path: "select.def".to_string(),
            problem: SelectProblem::MissingFromEach(vec![
                "data/skin/select.def".to_string(),
                "data/select.def".to_string(),
            ]),
            lines: None,
        };
        assert_eq!(
            select_file.to_string(),
            "select.def is missing: looked for at data/skin/select.def, data/select.def"
        );
    }

    #[test]
    fn an_outcome_is_told_once_until_it_changes() {
        let missing = |count| SelectOutcome {
            path: "chars/-/-.def".to_string(),
            problem: SelectProblem::Missing,
            lines: Some(NamingLines {
                named_as: NamedAs::Character,
                first: line(SelectFileSection::Characters, 3),
                count,
            }),
        };
        let mut reported = ReportedSelectOutcomes::default();
        assert_eq!(reported.report(vec![missing(2)]).len(), 1);
        assert!(reported.report(vec![missing(2)]).is_empty(), "the same content");
        assert_eq!(reported.report(vec![missing(3)]).len(), 1, "one more line names it");
        assert!(reported.report(Vec::new()).is_empty());
        assert_eq!(reported.report(vec![missing(3)]).len(), 1, "gone and back");
    }
}
