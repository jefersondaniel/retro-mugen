//! Markdown written by hand, made safe for an `.mdx` page.
//!
//! MDX reads `{` as the start of a JavaScript expression and `<` as the start of a component, so
//! a sentence such as `Time < 10` would break the page. Outside code, both are escaped with a
//! backslash, which Markdown shows as the letter itself.

/// `markdown` with `{`, `}` and `<` escaped outside code blocks and code spans. A code span can
/// wrap onto the next line of its paragraph, so a paragraph is escaped as a whole.
pub fn escaped(markdown: &str) -> String {
    let mut in_code_block = false;
    let mut out = Vec::new();
    let mut paragraph: Vec<&str> = Vec::new();
    for line in markdown.lines() {
        let fence = line.trim_start().starts_with("```");
        if in_code_block || fence || line.trim().is_empty() {
            if !paragraph.is_empty() {
                out.push(escaped_line(&paragraph.join("\n")));
                paragraph.clear();
            }
            if fence {
                in_code_block = !in_code_block;
            }
            out.push(line.to_string());
        } else {
            paragraph.push(line);
        }
    }
    if !paragraph.is_empty() {
        out.push(escaped_line(&paragraph.join("\n")));
    }
    out.join("\n")
}

/// `text` for one cell of a Markdown table: escaped as [`escaped`] does, and with each `|` not
/// escaped yet (a `Const` key's cell comes from a table, where it already is) escaped so it
/// doesn't end the cell.
pub fn escaped_cell(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut previous = None;
    for letter in escaped(text).chars() {
        if letter == '|' && previous != Some('\\') {
            out.push('\\');
        }
        out.push(letter);
        previous = Some(letter);
    }
    out
}

/// One paragraph, its code spans left as they are. A span ends at a run of as many backticks as
/// opened it.
fn escaped_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find('`') {
        out.push_str(&escaped_text(&rest[..start]));
        let ticks = rest[start..].bytes().take_while(|byte| *byte == b'`').count();
        let fence = &rest[start..start + ticks];
        let after = &rest[start + ticks..];
        match after.find(fence) {
            Some(end) => {
                out.push_str(&rest[start..start + ticks + end + ticks]);
                rest = &after[end + ticks..];
            }
            None => {
                out.push_str(fence);
                rest = after;
            }
        }
    }
    out.push_str(&escaped_text(rest));
    out
}

fn escaped_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        if matches!(letter, '{' | '}' | '<') {
            out.push('\\');
        }
        out.push(letter);
    }
    out
}

/// A YAML text in double quotes, for a page's frontmatter.
pub fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The first sentence of `markdown`'s first paragraph as plain text, for a page's description
/// and an index's table: code marks dropped and links reduced to their text.
pub fn first_sentence(markdown: &str) -> String {
    let paragraph = markdown.split("\n\n").next().unwrap_or_default().replace('\n', " ");
    let plain = without_links(&paragraph).replace('`', "");
    let end = plain.find(". ").map_or(plain.len(), |end| end + 1);
    plain[..end].trim().to_string()
}

/// `[text](address)` as `text`. A `[` that doesn't open a link, as in `the [Info] section`,
/// stays as it is.
fn without_links(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let Some(close) = rest[open..].find(']').map(|close| open + close) else {
            break;
        };
        let address = &rest[close + 1..];
        match address.strip_prefix('(').and_then(|after| after.find(')')) {
            Some(end) => {
                out.push_str(&rest[..open]);
                out.push_str(&rest[open + 1..close]);
                rest = &address[end + 2..];
            }
            None => {
                out.push_str(&rest[..=close]);
                rest = address;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_span_can_wrap_onto_the_next_line() {
        assert_eq!(escaped("see `a <\nb` and {x}"), "see `a <\nb` and \\{x\\}");
        assert_eq!(escaped("`a\n\nb` <"), "`a\n\nb` \\<");
    }

    #[test]
    fn a_cell_escapes_its_bars() {
        assert_eq!(escaped_cell("`a || b` or c"), "`a \\|\\| b` or c");
        assert_eq!(escaped_cell("`a \\| b`"), "`a \\| b`");
    }

    #[test]
    fn a_bracket_that_is_no_link_stays() {
        assert_eq!(
            first_sentence("the [Info] section, like [StageVar](../stagevar/)."),
            "the [Info] section, like StageVar."
        );
    }

    #[test]
    fn braces_and_angles_are_escaped_outside_code() {
        assert_eq!(escaped("Time < 10 {x}"), "Time \\< 10 \\{x\\}");
        assert_eq!(escaped("`Time < 10` and <"), "`Time < 10` and \\<");
        assert_eq!(escaped("``a ` <`` <"), "``a ` <`` \\<");
        assert_eq!(escaped("```ini\nvalue = {1}\n```\n{"), "```ini\nvalue = {1}\n```\n\\{");
        assert_eq!(escaped("an odd ` <"), "an odd ` \\<");
    }

    #[test]
    fn a_description_is_the_first_sentence_in_plain_text() {
        assert_eq!(
            first_sentence("Sets `x`. See [VelAdd](../veladd/).\n\nMore."),
            "Sets x."
        );
        assert_eq!(
            first_sentence("Like [ChangeState](../changestate/), and more"),
            "Like ChangeState, and more"
        );
        assert_eq!(first_sentence("Gives 2.5 or\nless."), "Gives 2.5 or less.");
    }

    #[test]
    fn frontmatter_text_is_quoted() {
        assert_eq!(quoted(r#"a "b" \ c"#), r#""a \"b\" \\ c""#);
    }
}
