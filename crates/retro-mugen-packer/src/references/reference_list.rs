//! [`ReferenceList`]: what a reader adds the references of one file to, so each reader says
//! which key names what, and nothing about where it is on the line.

use mugen_text::TextSection;

use crate::references::source_text::{entry_line, name_without_language, SpanAnchor};
use crate::references::{Necessity, Reference, ReferenceKind, ReferencePlace, SearchRule, SourceText, WrittenForm};

/// The references of one file, as its reader finds them.
pub struct ReferenceList<'a> {
    pub source: &'a SourceText,
    references: &'a mut Vec<Reference>,
    /// The language `mugen.cfg` runs the game in, whose sections the game always reads.
    language: &'a str,
}

impl<'a> ReferenceList<'a> {
    pub fn new(source: &'a SourceText, references: &'a mut Vec<Reference>, language: &'a str) -> Self {
        Self {
            source,
            references,
            language,
        }
    }

    /// The file `key` of `section` names, when it names one.
    pub fn key(&mut self, section: &TextSection, key: &str, kind: ReferenceKind, rule: SearchRule) {
        self.key_written(section, key, kind, WrittenForm::Path, rule);
    }

    /// The file `key` of `section` names, written in `form`, when it names one.
    pub fn key_written(
        &mut self,
        section: &TextSection,
        key: &str,
        kind: ReferenceKind,
        form: WrittenForm,
        rule: SearchRule,
    ) {
        if let Some((line, value)) = entry_line(section, key) {
            let mut reference = self.reference(line.location.line, SpanAnchor::AfterEquals, value, kind, form, rule);
            if self.in_another_language(section.name()) {
                reference.necessity = Necessity::OneLanguage;
            }
            self.push(reference);
        }
    }

    /// Whether section `name` is a language's, `[ja.Files]`, other than the one the game runs in.
    fn in_another_language(&self, name: &str) -> bool {
        if name_without_language(name).len() == name.len() {
            return false;
        }
        let language = name.split_once('.').map_or(name, |(language, _)| language);
        !language.eq_ignore_ascii_case(self.language)
    }

    /// A file the engine reads when the file says nothing, such as the default motif.
    pub fn engine_default(&mut self, path: &str, kind: ReferenceKind, rule: SearchRule, necessity: Necessity) {
        self.references.push(Reference {
            place: ReferencePlace::Engine,
            kind,
            written: path.to_string(),
            form: WrittenForm::Path,
            rule,
            necessity,
        });
    }

    /// The file `written` names on `line`, looked for on the line from `anchor`.
    pub fn add(
        &mut self,
        line: u32,
        anchor: SpanAnchor,
        written: &str,
        kind: ReferenceKind,
        form: WrittenForm,
        rule: SearchRule,
    ) {
        let reference = self.reference(line, anchor, written, kind, form, rule);
        self.push(reference);
    }

    /// The reference to the file `written` names on `line`, which the game needs.
    fn reference(
        &self,
        line: u32,
        anchor: SpanAnchor,
        written: &str,
        kind: ReferenceKind,
        form: WrittenForm,
        rule: SearchRule,
    ) -> Reference {
        let place = ReferencePlace::Line {
            file: self.source.node,
            line,
            span: self.source.span_of(line, anchor, written),
        };
        Reference {
            place,
            kind,
            written: written.to_string(),
            form,
            rule,
            necessity: Necessity::Required,
        }
    }

    fn push(&mut self, reference: Reference) {
        // A section read in several languages names the same line once.
        if !self.references.contains(&reference) {
            self.references.push(reference);
        }
    }
}
