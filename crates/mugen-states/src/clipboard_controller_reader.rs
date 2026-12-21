//! Reads `DisplayToClipboard` and `AppendToClipboard`.

use mugen_expressions::parse_expression_list;

use crate::parameter_reader::ParameterReader;
use crate::parameter_tables;
use crate::{ClipboardParameters, ClipboardText, ControllerKind, StateError, MOST_CLIPBOARD_VALUES};

const TEXT_KEY: &str = "text";
const VALUES_KEY: &str = "params";

/// `DisplayToClipboard`, or `AppendToClipboard` when `appends`. It leaves the
/// controller out when `text` is missing or doesn't read (see [`ClipboardText`]), or when `params`
/// is written and doesn't give exactly one value for each conversion of the text.
pub(crate) fn clipboard(reader: &mut ParameterReader, appends: bool) -> Result<ControllerKind, StateError> {
    let Some(entry) = reader
        .section
        .entries()
        .find(|entry| entry.key.eq_ignore_ascii_case(TEXT_KEY))
    else {
        return Err(reader.error(format!("it needs a {TEXT_KEY}")));
    };
    // The text as written, quotes and escapes included: it reads them itself.
    let written = if entry.quoted {
        format!("\"{}\"", entry.value)
    } else {
        entry.value.to_string()
    };
    let text = ClipboardText::parse(&written).map_err(|message| reader.error(message))?;
    let mut values = [None; MOST_CLIPBOARD_VALUES];
    if let Some(list) = reader
        .section
        .entries()
        .find(|entry| entry.key.eq_ignore_ascii_case(VALUES_KEY))
    {
        let list = list.value.to_string();
        let nodes =
            parse_expression_list(&list, reader.names).map_err(|error| reader.error(format!("{list}: {error}")))?;
        if nodes.len() != text.value_count() || nodes.iter().any(Option::is_none) {
            return Err(reader.error(format!(
                "{list}: {} values for a text that writes {}",
                nodes.len(),
                text.value_count()
            )));
        }
        for (slot, node) in values.iter_mut().zip(nodes.iter().flatten()) {
            *slot = Some(
                reader
                    .program
                    .add_expression(node)
                    .map_err(|error| reader.error(format!("{list}: {error}")))?,
            );
        }
    }
    let index = parameter_tables::add(&mut reader.tables.clipboards, ClipboardParameters { text, values });
    Ok(if appends {
        ControllerKind::AppendToClipboard(index)
    } else {
        ControllerKind::DisplayToClipboard(index)
    })
}

#[cfg(test)]
mod tests {
    use mugen_commands::CommandList;
    use mugen_text::TextFile;

    use crate::{CharacterStates, ControllerKind, StateError, StateFileCursor, StatesBuilder};

    /// The states of `file`, or the first thing of it that couldn't be read.
    fn build(file: &str) -> Result<CharacterStates, StateError> {
        let mut builder = StatesBuilder::new(&CommandList::default());
        let mut cursor = StateFileCursor::new(TextFile::parse(file), true);
        while !builder.advance(&mut cursor, 1)? {}
        match builder.problems() {
            [] => Ok(builder.finish()),
            [first, ..] => Err(first.clone()),
        }
    }

    fn controller(kind: &str, parameters: &str) -> String {
        format!("[Statedef -2]\n[State -2, Clipboard]\ntype = {kind}\ntrigger1 = 1\n{parameters}\n")
    }

    #[test]
    fn display_and_append_keep_their_text_and_values() {
        let states = build(&controller(
            "DisplayToClipboard",
            "text = \"Life: %d, vel %f\\n\"\nparams = life, vel x\nignorehitpause = 1",
        ))
        .unwrap();
        let ControllerKind::DisplayToClipboard(index) = states.controller(0).kind else {
            panic!("{:?}", states.controller(0).kind);
        };
        let parameters = states.clipboard(index);
        assert_eq!(parameters.text.value_count(), 2);
        assert!(parameters.values[0].is_some() && parameters.values[1].is_some());
        assert!(parameters.values[2].is_none());

        let states = build(&controller("AppendToClipboard", "text = \"no values\"")).unwrap();
        assert!(matches!(
            states.controller(0).kind,
            ControllerKind::AppendToClipboard(_)
        ));
        let states = build(&controller("ClearClipboard", "")).unwrap();
        assert_eq!(states.controller(0).kind, ControllerKind::ClearClipboard);
    }

    #[test]
    fn a_text_or_values_that_dont_read_refuse_the_character() {
        for parameters in [
            "",
            "text = no quotes",
            "text = \"%d %d\"\nparams = 1",
            "text = \"none\"\nparams = 1",
            "text = \"%d\"\nparams = 1, 2",
            "text = \"%d %d %d %d %d %d %d\"",
        ] {
            assert!(
                build(&controller("DisplayToClipboard", parameters)).is_err(),
                "{parameters}"
            );
        }
    }

    /// A conversion letter it doesn't know refuses nothing: `%s` loads, and is text that takes no
    /// value. Follows Ikemen-GO, which refuses no letter.
    #[test]
    fn a_conversion_letter_it_doesnt_know_loads_as_text() {
        let states = build(&controller("DisplayToClipboard", "text = \"%s\"")).unwrap();
        let ControllerKind::DisplayToClipboard(index) = states.controller(0).kind else {
            panic!("{:?}", states.controller(0).kind);
        };
        let parameters = states.clipboard(index);
        assert_eq!(parameters.text.value_count(), 0);
        assert!(parameters.values.iter().all(Option::is_none));
        let mut shown = Vec::new();
        parameters
            .text
            .write(|_| crate::ClipboardValue::Integer(0), |byte| shown.push(byte));
        assert_eq!(shown, b"%s");
        assert!(build(&controller("DisplayToClipboard", "text = \"%s\"\nparams = 1")).is_err());
    }
}
