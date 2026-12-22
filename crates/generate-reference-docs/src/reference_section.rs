//! Reads the `# Reference` sections of a doc comment: the user-facing text of a controller, a
//! trigger or a key, in the format docs/REFERENCE-COMMENTS.md gives.

use crate::{Origin, Support};

/// The heading that starts a section. Another level-one heading ends it.
pub const REFERENCE_HEADING: &str = "# Reference";
/// The subsection shown as an aside rather than under a heading (docs/WRITING.md).
pub const DIFFERS_HEADING: &str = "Differs from M.U.G.E.N 1.1";
/// The columns of a key table, as a `# Reference` section of a table of keys writes them.
pub const KEY_TABLE_COLUMNS: [&str; 4] = ["Key", "What it answers", "Origin", "Support"];

/// A section that documents one item, which may answer to several names.
#[derive(Clone, PartialEq, Debug)]
pub struct ReferenceSection {
    /// As written, in the case the pages show: `ChangeState`.
    pub names: Vec<String>,
    pub origin: Origin,
    pub support: Support,
    /// What it does: the text before the first subsection.
    pub summary: String,
    /// Every `## ` subsection but [`DIFFERS_HEADING`], in the order written.
    pub parts: Vec<SectionPart>,
    /// The text under [`DIFFERS_HEADING`], when there is one.
    pub differs: Option<String>,
}

/// A `## ` subsection: `Parameters`, `Arguments`, `Example` or another.
#[derive(Clone, PartialEq, Debug)]
pub struct SectionPart {
    pub heading: String,
    pub body: String,
}

/// One row of a key table.
#[derive(Clone, PartialEq, Debug)]
pub struct KeyTableRow {
    pub names: Vec<String>,
    pub what_it_answers: String,
    pub origin: Origin,
    pub support: Support,
}

/// What a `# Reference` section holds: one item, or a table of keys.
#[derive(Clone, PartialEq, Debug)]
pub enum ReferenceBlock {
    Item(ReferenceSection),
    KeyTable(Vec<KeyTableRow>),
}

/// Every `# Reference` section of `documentation`, a doc comment's text with one leading space
/// taken off each line. A comment can hold several, each ended by the next level-one heading.
pub fn reference_blocks(documentation: &str) -> Result<Vec<ReferenceBlock>, String> {
    let mut blocks = Vec::new();
    let mut current: Option<Vec<&str>> = None;
    for (line, in_code) in lines_with_fences(documentation) {
        let is_level_one_heading = !in_code && line.starts_with("# ");
        if is_level_one_heading {
            if let Some(lines) = current.take() {
                blocks.push(reference_block(&lines)?);
            }
            if line.trim_end() == REFERENCE_HEADING {
                current = Some(Vec::new());
            }
            continue;
        }
        if let Some(lines) = current.as_mut() {
            lines.push(line);
        }
    }
    if let Some(lines) = current {
        blocks.push(reference_block(&lines)?);
    }
    Ok(blocks)
}

/// Each line with whether it is inside a fenced code block, fence lines counting as inside.
fn lines_with_fences(text: &str) -> impl Iterator<Item = (&str, bool)> {
    let mut in_code = false;
    text.lines().map(move |line| {
        let is_fence = line.trim_start().starts_with("```");
        if is_fence {
            in_code = !in_code;
            return (line, true);
        }
        (line, in_code)
    })
}

fn reference_block(lines: &[&str]) -> Result<ReferenceBlock, String> {
    let first = lines.iter().position(|line| !line.trim().is_empty());
    let Some(first) = first else {
        return Err("a # Reference section is empty".to_string());
    };
    if lines[first].trim_start().starts_with('|') {
        return key_table(&lines[first..]).map(ReferenceBlock::KeyTable);
    }
    item_section(&lines[first..]).map(ReferenceBlock::Item)
}

/// The list of names, origin and support, then the summary, then the subsections.
fn item_section(lines: &[&str]) -> Result<ReferenceSection, String> {
    let mut names = None;
    let mut origin = None;
    let mut support = None;
    let mut rest = lines;
    while let Some((line, after)) = rest.split_first() {
        let Some(entry) = line.trim().strip_prefix("- ") else {
            break;
        };
        let (key, value) = entry
            .split_once(':')
            .ok_or_else(|| format!("`{line}` isn't `- Key: value`"))?;
        match key.trim().to_ascii_lowercase().as_str() {
            "names" => names = Some(name_list(value)?),
            "origin" => {
                origin = Some(
                    Origin::from_text(value)
                        .ok_or_else(|| format!("origin `{}` isn't 1.1, Ikemen-GO or retro-mugen", value.trim()))?,
                )
            }
            "support" => {
                support = Some(
                    Support::from_text(value)
                        .ok_or_else(|| format!("support `{}` isn't full, partial or ignored", value.trim()))?,
                )
            }
            other => return Err(format!("`{other}` isn't Names, Origin or Support")),
        }
        rest = after;
    }
    let names = names.ok_or("a # Reference section needs `- Names:`")?;
    let origin = origin.ok_or_else(|| format!("{} needs `- Origin:`", names[0]))?;
    let support = support.ok_or_else(|| format!("{} needs `- Support:`", names[0]))?;

    let mut summary = Vec::new();
    let mut parts: Vec<(String, Vec<&str>)> = Vec::new();
    let rest = rest.join("\n");
    for (line, in_code) in lines_with_fences(&rest) {
        match line.strip_prefix("## ") {
            Some(heading) if !in_code => parts.push((heading.trim().to_string(), Vec::new())),
            _ => match parts.last_mut() {
                Some((_, body)) => body.push(line),
                None => summary.push(line),
            },
        }
    }
    let summary = summary.join("\n").trim().to_string();
    if summary.is_empty() {
        return Err(format!("{} needs a summary before its first subsection", names[0]));
    }
    let mut section = ReferenceSection {
        names,
        origin,
        support,
        summary,
        parts: Vec::new(),
        differs: None,
    };
    for (heading, body) in parts {
        let body = body.join("\n").trim().to_string();
        if body.is_empty() {
            return Err(format!("{}: `## {heading}` is empty", section.names[0]));
        }
        if heading.eq_ignore_ascii_case(DIFFERS_HEADING) {
            section.differs = Some(body);
        } else {
            section.parts.push(SectionPart { heading, body });
        }
    }
    Ok(section)
}

/// Names written as `` `ChangeState` ``, several split by commas.
fn name_list(written: &str) -> Result<Vec<String>, String> {
    let names: Vec<String> = written
        .split(',')
        .map(|name| name.trim().trim_matches('`').trim().to_string())
        .collect();
    for name in &names {
        let fits = !name.is_empty()
            && name
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || letter == '.' || letter == '_');
        if !fits {
            return Err(format!("`{}` isn't a list of names", written.trim()));
        }
    }
    Ok(names)
}

/// A header row of [`KEY_TABLE_COLUMNS`], its separator, then one row a key.
fn key_table(lines: &[&str]) -> Result<Vec<KeyTableRow>, String> {
    let mut rows = lines.iter().map(|line| line.trim()).filter(|line| !line.is_empty());
    let header = rows.next().map(table_cells).unwrap_or_default();
    if header != KEY_TABLE_COLUMNS {
        return Err(format!("a key table's columns are {}", KEY_TABLE_COLUMNS.join(" | ")));
    }
    rows.next();
    rows.map(|row| {
        let [key, what_it_answers, origin, support]: [String; 4] = table_cells(row)
            .try_into()
            .map_err(|_| format!("`{row}` doesn't have {} cells", KEY_TABLE_COLUMNS.len()))?;
        Ok(KeyTableRow {
            names: name_list(&key)?,
            what_it_answers,
            origin: Origin::from_text(&origin).ok_or_else(|| format!("{key}: origin `{origin}` isn't known"))?,
            support: Support::from_text(&support).ok_or_else(|| format!("{key}: support `{support}` isn't known"))?,
        })
    })
    .collect()
}

/// The cells of a markdown table row, split at each `|` that isn't escaped.
fn table_cells(row: &str) -> Vec<String> {
    let inner = row.trim().trim_start_matches('|');
    let inner = inner
        .strip_suffix('|')
        .filter(|rest| !rest.ends_with('\\'))
        .unwrap_or(inner);
    let mut cells = vec![String::new()];
    let mut previous = None;
    for letter in inner.chars() {
        if letter == '|' && previous != Some('\\') {
            cells.push(String::new());
        } else if let Some(cell) = cells.last_mut() {
            cell.push(letter);
        }
        previous = Some(letter);
    }
    cells.into_iter().map(|cell| cell.trim().to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOCUMENTED: &str = "\
`VelSet`: what developers read.

# Reference

- Names: `VelSet`
- Origin: 1.1
- Support: full

Sets the player's velocity.

## Parameters

| Parameter | What it does | Default |
|---|---|---|
| `x` | Forward. | Unchanged |

## Example

```ini
# not a heading
type = VelSet
```

## Differs from M.U.G.E.N 1.1

It doesn't.

# Panics

Never.";

    #[test]
    fn a_section_reads_its_names_badges_summary_and_parts() {
        let blocks = reference_blocks(DOCUMENTED).unwrap();
        let [ReferenceBlock::Item(section)] = blocks.as_slice() else {
            panic!("{blocks:?}");
        };
        assert_eq!(section.names, ["VelSet"]);
        assert_eq!(section.origin, Origin::Mugen);
        assert_eq!(section.support, Support::Full);
        assert_eq!(section.summary, "Sets the player's velocity.");
        let headings: Vec<_> = section.parts.iter().map(|part| part.heading.as_str()).collect();
        assert_eq!(headings, ["Parameters", "Example"]);
        assert!(section.parts[1].body.contains("# not a heading"));
        assert_eq!(section.differs.as_deref(), Some("It doesn't."));
    }

    #[test]
    fn a_comment_without_a_section_has_none() {
        assert_eq!(
            reference_blocks("Just for developers.\n\n# Panics\n\nNever."),
            Ok(Vec::new())
        );
    }

    #[test]
    fn a_comment_can_hold_several_sections() {
        let text = "# Reference\n\n- Names: `E`\n- Origin: 1.1\n- Support: full\n\nEuler's number.\n\n\
                    # Reference\n\n- Names: `Pi`\n- Origin: 1.1\n- Support: full\n\nπ.";
        assert_eq!(reference_blocks(text).unwrap().len(), 2);
    }

    #[test]
    fn several_names_are_split_at_commas() {
        let text = "# Reference\n\n- Names: `HitBy`, `NotHitBy`\n- Origin: 1.1\n- Support: full\n\nText.";
        let blocks = reference_blocks(text).unwrap();
        let [ReferenceBlock::Item(section)] = blocks.as_slice() else {
            panic!();
        };
        assert_eq!(section.names, ["HitBy", "NotHitBy"]);
    }

    #[test]
    fn a_section_missing_what_it_needs_says_so() {
        let without_support = "# Reference\n\n- Names: `Turn`\n- Origin: 1.1\n\nTurns.";
        assert!(reference_blocks(without_support).unwrap_err().contains("Support"));
        let without_summary = "# Reference\n\n- Names: `Turn`\n- Origin: 1.1\n- Support: full\n\n## Example\n\nx";
        assert!(reference_blocks(without_summary).unwrap_err().contains("summary"));
        let unknown_origin = "# Reference\n\n- Names: `Turn`\n- Origin: 2002\n- Support: full\n\nTurns.";
        assert!(reference_blocks(unknown_origin).unwrap_err().contains("2002"));
    }

    #[test]
    fn a_key_table_reads_one_row_a_key() {
        let text = "# Reference\n\n| Key | What it answers | Origin | Support |\n|---|---|---|---|\n\
                    | `data.life` | Life, `a \\| b`. | 1.1 | full |\n";
        let blocks = reference_blocks(text).unwrap();
        let [ReferenceBlock::KeyTable(rows)] = blocks.as_slice() else {
            panic!();
        };
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].names, ["data.life"]);
        assert_eq!(rows[0].what_it_answers, "Life, `a \\| b`.");
        assert_eq!(rows[0].support, Support::Full);
    }
}
