//! [`ParameterReader`]: a section's expressions, compiled as they are read.

use mugen_expressions::{
    is_trigger_name, parse_expression, parse_expression_list, ExpressionId, Names, ProgramBuilder,
};
use mugen_text::{TextSection, ValueSource};

use crate::parameter_tables::ParameterTables;
use crate::{ActionReference, ActionSource, NamedEffects, SoundReference, SparkReference, StateError};

/// What says a sound, an action or a spark is one of the fight's, in front of its numbers.
const FIGHT_PREFIX: u8 = b'f';
/// What says a sound, an action or a spark is one of the character's own, in front of its
/// numbers.
const CHARACTER_PREFIX: u8 = b's';

/// Where a leading letter says a sound, an action or a spark comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ResourcePrefix {
    /// `F`: the fight's own.
    Fight,
    /// `S`: the character's own.
    Character,
}

/// A leading `F` or `S` of a value that names an action, a sound or a spark, and the text after
/// it; no prefix when the letter begins the expression instead. Follows Ikemen-GO: the letter is
/// a prefix when the value is longer than it and the letters right after it are none
/// (`F60`, `f 60`, `S5,0`) or a name an expression reads (`Fvar(3)` is `F` and `var(3)`,
/// `Fifelse(1, 2, 3)` is `F` and `ifelse(1, 2, 3)`). Otherwise the whole value is the
/// expression, and its source is the default: `floor(2.5)`, `sin(0)`, `fvar` alone.
fn resource_prefix(text: &str) -> (Option<ResourcePrefix>, &str) {
    let bytes = text.as_bytes();
    let prefix = match bytes.first().map(u8::to_ascii_lowercase) {
        Some(FIGHT_PREFIX) => ResourcePrefix::Fight,
        Some(CHARACTER_PREFIX) => ResourcePrefix::Character,
        _ => return (None, text),
    };
    if bytes.len() <= 1 {
        return (None, text);
    }
    let rest = &text[1..];
    let letters_end = rest
        .bytes()
        .position(|byte| !byte.is_ascii_alphabetic())
        .unwrap_or(rest.len());
    let word = &rest[..letters_end];
    if word.is_empty() || is_trigger_name(word) {
        (Some(prefix), rest)
    } else {
        (None, text)
    }
}

/// Compiles the parameters of one section into the character's program.
pub(crate) struct ParameterReader<'a> {
    pub section: &'a TextSection,
    pub names: &'a mut Names,
    pub program: &'a mut ProgramBuilder,
    /// Where the parameters of controllers that have many go, as they don't fit in one.
    pub tables: &'a mut ParameterTables,
    /// The fight's actions the parameters read so far name.
    pub effects: &'a mut NamedEffects,
}

impl ParameterReader<'_> {
    pub fn error(&self, message: impl Into<String>) -> StateError {
        StateError {
            section: self.section.name().to_string(),
            message: message.into(),
        }
    }

    /// Compiles `text` as one expression.
    pub fn compile(&mut self, text: &str) -> Result<ExpressionId, StateError> {
        let node = parse_expression(text, self.names).map_err(|error| self.error(format!("{text}: {error}")))?;
        self.program
            .add_expression(&node)
            .map_err(|error| self.error(format!("{text}: {error}")))
    }

    /// Compiles `text` as the number of one of the fight's actions, which it names.
    fn compile_effect(&mut self, text: &str) -> Result<ExpressionId, StateError> {
        let node = parse_expression(text, self.names).map_err(|error| self.error(format!("{text}: {error}")))?;
        self.effects.name(&node);
        self.program
            .add_expression(&node)
            .map_err(|error| self.error(format!("{text}: {error}")))
    }

    /// Like [`optional`](Self::optional), for the number of one of the fight's actions, which it
    /// names.
    pub fn optional_effect(&mut self, key: &str) -> Result<Option<ExpressionId>, StateError> {
        match self.section.text(key).map(str::to_string) {
            Some(text) if !text.trim().is_empty() => self.compile_effect(&text).map(Some),
            _ => Ok(None),
        }
    }

    /// The expression under `key`, when it is written. Empty counts as not written.
    pub fn optional(&mut self, key: &str) -> Result<Option<ExpressionId>, StateError> {
        let Some(text) = self.section.text(key) else {
            return Ok(None);
        };
        let text = text.to_string();
        self.compile(&text).map(Some)
    }

    /// Like [`optional`](Self::optional), but a value that doesn't compile counts as not
    /// written, so the default stays, instead of refusing the character. A few parameters are
    /// read this way.
    pub fn optional_or_ignored(&mut self, key: &str) -> Option<ExpressionId> {
        let text = self.section.text(key)?.to_string();
        self.compile(&text).ok()
    }

    /// The expression under `key`, which has to be there.
    pub fn required(&mut self, key: &str) -> Result<ExpressionId, StateError> {
        self.optional(key)?
            .ok_or_else(|| self.error(format!("it needs a {key}")))
    }

    /// An action's number under `key`, after an `F` that says it is one of the fight's or an `S`
    /// that says it is the character's, from `by_default` when neither is written.
    pub fn action(&mut self, key: &str, by_default: ActionSource) -> Result<ActionReference, StateError> {
        let Some(text) = self.section.text(key).map(str::to_string) else {
            return Ok(ActionReference {
                source: by_default,
                number: None,
            });
        };
        let (prefix, number) = resource_prefix(&text);
        let source = match prefix {
            Some(ResourcePrefix::Fight) => ActionSource::Fight,
            Some(ResourcePrefix::Character) => ActionSource::Character,
            None => by_default,
        };
        let number = match source {
            ActionSource::Fight => self.compile_effect(number)?,
            ActionSource::Character => self.compile(number)?,
        };
        Ok(ActionReference {
            source,
            number: Some(number),
        })
    }

    /// A word under `key` that `read` knows, or `None` when it isn't written or isn't known: a
    /// controller isn't left out for a word it misspells. Follows Ikemen-GO for `trans` (CNS), the
    /// only key read this way.
    pub fn word<T>(&self, key: &str, read: fn(&str) -> Option<T>) -> Result<Option<T>, StateError> {
        Ok(self.section.text(key).and_then(read))
    }

    /// A word under `key` that `read` knows, or `None` when it isn't written. Written blank, or
    /// as a word `read` doesn't know, it leaves the controller out. Follows Ikemen-GO (for state
    /// files) for `postype`, `helpertype`, `waveform`, `affectteam`, `animtype`, `air.animtype`,
    /// `fall.animtype`, `ground.type` and `air.type`.
    pub fn checked_word<T>(&self, key: &str, read: fn(&str) -> Option<T>) -> Result<Option<T>, StateError> {
        match self.word_not_blank(key, read)? {
            Some(Some(word)) => Ok(Some(word)),
            Some(None) => Err(self.error(format!(
                "{}: no {key} is called that",
                self.section.raw(key).unwrap_or_default().trim()
            ))),
            None => Ok(None),
        }
    }

    /// A word under `key` that `read` knows; one it doesn't know counts as not written, and is
    /// `None` as when it isn't. Written blank, it leaves the controller out. Follows Ikemen-GO (for
    /// state files) for an explod's `space`, where an unknown word only draws a warning and
    /// leaves the space to the `postype`, as an unwritten one does.
    pub fn known_word_or_unwritten<T>(&self, key: &str, read: fn(&str) -> Option<T>) -> Result<Option<T>, StateError> {
        Ok(self.word_not_blank(key, read)?.flatten())
    }

    /// What `read` makes of the word under `key`: `None` outside when it isn't written, and
    /// `None` inside when `read` doesn't know it. Blank, it leaves the controller out.
    fn word_not_blank<T>(&self, key: &str, read: fn(&str) -> Option<T>) -> Result<Option<Option<T>>, StateError> {
        let Some(written) = self.section.raw(key) else {
            return Ok(None);
        };
        let written = written.trim();
        if written.is_empty() {
            return Err(self.error(format!("{key} is written blank")));
        }
        Ok(Some(read(written)))
    }

    /// A sound's two numbers under `key`, after an `F` or `S` that says where it is from.
    pub fn sound(&mut self, key: &str, from_fight_by_default: bool) -> Result<SoundReference, StateError> {
        let Some(text) = self.section.text(key).map(str::to_string) else {
            return Ok(SoundReference {
                from_fight: from_fight_by_default,
                group: None,
                number: None,
            });
        };
        let (prefix, numbers) = resource_prefix(&text);
        let from_fight = match prefix {
            Some(prefix) => prefix == ResourcePrefix::Fight,
            None => from_fight_by_default,
        };
        let [group, number] = self.pair_of(numbers.to_string())?;
        Ok(SoundReference {
            from_fight,
            group,
            number,
        })
    }

    /// A spark's number under `key`, after an `S` that says it is the character's own.
    pub fn spark(&mut self, key: &str) -> Result<SparkReference, StateError> {
        let Some(text) = self.section.text(key).map(str::to_string) else {
            return Ok(SparkReference::default());
        };
        let (prefix, number) = resource_prefix(&text);
        let from_character = prefix == Some(ResourcePrefix::Character);
        let number = if from_character {
            self.compile(number)?
        } else {
            self.compile_effect(number)?
        };
        Ok(SparkReference {
            from_character,
            number: Some(number),
        })
    }

    /// The first `N` expressions under `key`, any of which may be left out.
    pub fn values<const N: usize>(&mut self, key: &str) -> Result<[Option<ExpressionId>; N], StateError> {
        let Some(text) = self.section.text(key).map(str::to_string) else {
            return Ok([None; N]);
        };
        let nodes = parse_expression_list(&text, self.names).map_err(|error| self.error(format!("{text}: {error}")))?;
        let mut values = [None; N];
        for (slot, node) in values.iter_mut().zip(nodes) {
            if let Some(node) = node {
                *slot = Some(
                    self.program
                        .add_expression(&node)
                        .map_err(|error| self.error(format!("{text}: {error}")))?,
                );
            }
        }
        Ok(values)
    }

    /// The first two expressions under `key`, of which either may be left out.
    pub fn pair(&mut self, key: &str) -> Result<[Option<ExpressionId>; 2], StateError> {
        let Some(text) = self.section.text(key) else {
            return Ok([None, None]);
        };
        self.pair_of(text.to_string())
    }

    /// Two expressions under `key`, then a word, as `BindToTarget` writes `pos = 10, 20, Head`.
    /// Gives the word when there is one.
    pub fn pair_and_word(&mut self, key: &str) -> Result<([Option<ExpressionId>; 2], Option<String>), StateError> {
        let Some(text) = self.section.text(key).map(str::to_string) else {
            return Ok(([None, None], None));
        };
        if let Some((values, word)) = text.rsplit_once(',') {
            let is_word = !word.trim().is_empty() && word.trim().chars().all(|letter| letter.is_ascii_alphabetic());
            let two_before = parse_expression_list(values, self.names).is_ok_and(|nodes| nodes.len() >= 2);
            if is_word && two_before {
                return Ok((self.pair_of(values.to_string())?, Some(word.trim().to_string())));
            }
        }
        Ok((self.pair_of(text)?, None))
    }

    fn pair_of(&mut self, text: String) -> Result<[Option<ExpressionId>; 2], StateError> {
        let nodes = parse_expression_list(&text, self.names).map_err(|error| self.error(format!("{text}: {error}")))?;
        let mut pair = [None, None];
        for (slot, node) in pair.iter_mut().zip(nodes) {
            if let Some(node) = node {
                *slot = Some(
                    self.program
                        .add_expression(&node)
                        .map_err(|error| self.error(format!("{text}: {error}")))?,
                );
            }
        }
        Ok(pair)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_leading_letter_is_a_prefix_before_a_number_or_a_name_an_expression_reads() {
        use ResourcePrefix::{Character, Fight};
        let cases = [
            ("F60", Some(Fight), "60"),
            ("f 60", Some(Fight), " 60"),
            ("S7000", Some(Character), "7000"),
            ("s5, 0", Some(Character), "5, 0"),
            ("F60 + 1", Some(Fight), "60 + 1"),
            ("fvar(3)", Some(Fight), "var(3)"),
            ("Fifelse(1, 2, 3)", Some(Fight), "ifelse(1, 2, 3)"),
            ("Stime", Some(Character), "time"),
            ("60", None, "60"),
            ("floor(2.5)", None, "floor(2.5)"),
            ("sin(0)", None, "sin(0)"),
            ("sysvar(1)", None, "sysvar(1)"),
            ("facing", None, "facing"),
            ("ifelse(1, 2, 3)", None, "ifelse(1, 2, 3)"),
            ("F", None, "F"),
        ];
        for (text, prefix, rest) in cases {
            assert_eq!(resource_prefix(text), (prefix, rest), "{text}");
        }
    }
}
