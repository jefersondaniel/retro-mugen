//! The pages, as docs/WRITING.md lays them out: one for each documented controller and
//! trigger name, an index of each folder, and the key tables of `Const` and `GetHitVar`.

use std::path::Path;

use crate::catalog::{CONST_KEY_SOURCE, HIT_VAR_KEY_SOURCE};
use crate::mdx::{escaped, escaped_cell, first_sentence, quoted};
use crate::{source_link, Catalog, DocumentedName, ItemGroup, KeyGroup, DIFFERS_HEADING};

/// The folders the pages go in, under the site's `reference/`. They hold nothing else, and are
/// emptied before the pages are written.
pub const STATE_CONTROLLER_FOLDER: &str = "state-controllers";
pub const TRIGGER_FOLDER: &str = "triggers";
const CONST_KEY_PAGE: &str = "const-keys";
const HIT_VAR_KEY_PAGE: &str = "gethitvar-keys";
/// What an index says of an item without a `# Reference` section.
const NOT_DOCUMENTED: &str = "Not documented yet.";
/// Where each page says it comes from, so nobody edits it.
const GENERATED_NOTE: &str = "{/* Written by generate-reference-docs from the doc comments of the code (docs/REFERENCE-COMMENTS.md). Edit those, not this page. */}";
const BADGE_IMPORT: &str = "import { Badge } from '@astrojs/starlight/components';";

/// A page, its path from the site's `reference/` folder.
#[derive(Clone, PartialEq, Debug)]
pub struct Page {
    pub path: String,
    pub text: String,
}

/// What differs between the two folders of item pages.
struct Folder {
    name: &'static str,
    title: &'static str,
    index_label: &'static str,
    description: &'static str,
    column: &'static str,
    introduction: &'static str,
}

const STATE_CONTROLLERS: Folder = Folder {
    name: STATE_CONTROLLER_FOLDER,
    title: "State controllers",
    index_label: "All state controllers",
    description: "Every state controller retro-mugen reads from a character's state files.",
    column: "Controller",
    introduction: "A state controller is a `[State]` section of a character's state files: its `type` says \
                   what it does when its triggers pass. These are the types retro-mugen reads; the case \
                   of a type doesn't matter.",
};

const TRIGGERS: Folder = Folder {
    name: TRIGGER_FOLDER,
    title: "Triggers",
    index_label: "All triggers",
    description: "Every trigger and function retro-mugen's expressions can use.",
    column: "Trigger",
    introduction: "A trigger asks about a player or the game in an expression, as in \
                   `trigger1 = Time > 10`. These are the triggers and functions retro-mugen reads; the case \
                   of a name doesn't matter. The keys of `Const` and `GetHitVar` have pages of their own: \
                   [Const keys](const-keys/) and [GetHitVar keys](gethitvar-keys/).",
};

/// Every page of the catalog, links to the code at `commit`.
pub fn reference_pages(catalog: &Catalog, commit: &str) -> Vec<Page> {
    let mut pages = Vec::new();
    for (folder, group) in [
        (&STATE_CONTROLLERS, &catalog.state_controllers),
        (&TRIGGERS, &catalog.triggers),
    ] {
        pages.push(index_page(folder, group));
        pages.extend(group.documented.iter().map(|entry| item_page(folder, entry, commit)));
    }
    pages.push(key_page(
        &KeyPage {
            slug: CONST_KEY_PAGE,
            title: "Const keys",
            description: "The keys Const(...) reads: a character's constants.",
            introduction: "`Const(key)` reads one of the constants of a character's files, the `[Data]`, \
                           `[Size]`, `[Velocity]` and `[Movement]` sections, as in `Const(size.xscale)`. A \
                           key reads whatever its case. A length is answered in the coordinates of whoever \
                           asks, so a character reading another of a different size gets it in its own \
                           units.",
            source: CONST_KEY_SOURCE,
        },
        &catalog.const_keys,
        commit,
    ));
    pages.push(key_page(
        &KeyPage {
            slug: HIT_VAR_KEY_PAGE,
            title: "GetHitVar keys",
            description: "The keys GetHitVar(...) reads: what the last hit taken did.",
            introduction: "`GetHitVar(key)` reads what the last hit the player took did, as in \
                           `GetHitVar(hittime)`. A key is written in lower case or any other. A length or \
                           a velocity is answered in the coordinates of whoever asks.",
            source: HIT_VAR_KEY_SOURCE,
        },
        &catalog.hit_var_keys,
        commit,
    ));
    pages
}

/// Writes `pages` under `reference`, the site's `reference/` folder, emptying the generated
/// folders first so a page whose item went away goes too.
pub fn write_pages(reference: &Path, pages: &[Page]) -> Result<(), String> {
    for folder in [STATE_CONTROLLER_FOLDER, TRIGGER_FOLDER] {
        let path = reference.join(folder);
        if path.exists() {
            std::fs::remove_dir_all(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        }
        std::fs::create_dir_all(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    for page in pages {
        let path = reference.join(&page.path);
        std::fs::write(&path, &page.text).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}

fn slug(name: &str) -> String {
    name.to_ascii_lowercase()
}

fn frontmatter(title: &str, description: &str, sidebar: Option<&str>) -> String {
    let mut text = format!("---\ntitle: {}\ndescription: {}\n", quoted(title), quoted(description));
    if let Some(label) = sidebar {
        text.push_str(&format!("sidebar:\n  label: {}\n  order: 0\n", quoted(label)));
    }
    text.push_str("---\n\n");
    text.push_str(BADGE_IMPORT);
    text.push_str("\n\n");
    text.push_str(GENERATED_NOTE);
    text.push_str("\n\n");
    text
}

fn item_page(folder: &Folder, entry: &DocumentedName, commit: &str) -> Page {
    let section = &entry.section;
    let mut text = frontmatter(&entry.name, &first_sentence(&section.summary), None);
    text.push_str(&format!("{} {}\n\n", section.origin.badge(), section.support.badge()));
    text.push_str(&escaped(&section.summary));
    text.push_str("\n\n");
    let others: Vec<String> = section
        .names
        .iter()
        .filter(|name| **name != entry.name)
        .map(|name| format!("[`{name}`](../{}/)", slug(name)))
        .collect();
    if !others.is_empty() {
        text.push_str(&format!("Documented together with {}.\n\n", others.join(", ")));
    }
    for part in &section.parts {
        text.push_str(&format!("## {}\n\n{}\n\n", escaped(&part.heading), escaped(&part.body)));
    }
    if let Some(differs) = &section.differs {
        text.push_str(&format!(":::note[{DIFFERS_HEADING}]\n{}\n:::\n\n", escaped(differs)));
    }
    text.push_str(&format!(
        "**Source:** [`{}`]({})\n",
        entry.file,
        source_link(commit, &entry.file, entry.line)
    ));
    Page {
        path: format!("{}/{}.mdx", folder.name, slug(&entry.name)),
        text,
    }
}

/// How many of the names have a page, between the introduction and the table.
fn count_sentence(documented_count: usize, accepted_count: usize) -> String {
    if documented_count == accepted_count {
        format!("\n\nAll {accepted_count} have a page.\n\n")
    } else {
        format!("\n\n{documented_count} of the {accepted_count} have a page so far.\n\n")
    }
}

fn index_page(folder: &Folder, group: &ItemGroup) -> Page {
    let mut text = frontmatter(folder.title, folder.description, Some(folder.index_label));
    text.push_str(folder.introduction);
    let documented_count = group
        .accepted
        .iter()
        .filter(|name| documented(group, name).is_some())
        .count();
    text.push_str(&count_sentence(documented_count, group.accepted.len()));
    text.push_str(&format!(
        "| {} | What it does | Origin | Support |\n|---|---|---|---|\n",
        folder.column
    ));
    let mut rows: Vec<(String, String)> = group
        .accepted
        .iter()
        .map(|name| match documented(group, name) {
            Some(entry) => (
                entry.name.clone(),
                format!(
                    "| [{}]({}/) | {} | {} | {} |\n",
                    entry.name,
                    slug(&entry.name),
                    escaped_cell(&first_sentence(&entry.section.summary)),
                    entry.section.origin.badge(),
                    entry.section.support.badge()
                ),
            ),
            None => {
                let shown = group
                    .not_documented
                    .iter()
                    .find(|listed| listed.eq_ignore_ascii_case(name))
                    .unwrap_or(name)
                    .clone();
                let row = format!("| {shown} | {NOT_DOCUMENTED} | | |\n");
                (shown, row)
            }
        })
        .collect();
    rows.sort_by_key(|(name, _)| name.to_ascii_lowercase());
    rows.iter().for_each(|(_, row)| text.push_str(row));
    Page {
        path: format!("{}/index.mdx", folder.name),
        text,
    }
}

fn documented<'a>(group: &'a ItemGroup, name: &str) -> Option<&'a DocumentedName> {
    group
        .documented
        .iter()
        .find(|entry| entry.name.eq_ignore_ascii_case(name))
}

struct KeyPage {
    slug: &'static str,
    title: &'static str,
    description: &'static str,
    introduction: &'static str,
    source: &'static str,
}

/// A key table: every key the engine accepts, in the order of its code, documented or not.
///
/// Its badges open the text of each key rather than having columns of their own, as
/// docs/WRITING.md's key tables do: keys such as
/// `movement.air.gethit.groundrecover.ground.threshold` don't break, so five columns would leave
/// the text a narrow strip and push the badges off the side of the page.
fn key_page(page: &KeyPage, group: &KeyGroup, commit: &str) -> Page {
    let mut text = frontmatter(page.title, page.description, None);
    text.push_str(page.introduction);
    text.push_str("\n\n| Key | Answers as | What it answers |\n|---|---|---|\n");
    let mut shown: Vec<&str> = Vec::new();
    for key in &group.accepted {
        if shown.contains(&key.name.as_str()) {
            continue;
        }
        let entry = group
            .documented
            .iter()
            .find(|entry| entry.names.iter().any(|name| name.eq_ignore_ascii_case(&key.name)));
        match entry {
            Some(entry) => {
                let names: Vec<String> = entry.names.iter().map(|name| format!("`{name}`")).collect();
                text.push_str(&format!(
                    "| {} | {} | {} {} {} |\n",
                    names.join(", "),
                    key.answers_as,
                    entry.origin.badge(),
                    entry.support.badge(),
                    escaped_cell(&entry.what_it_answers),
                ));
                for name in &entry.names {
                    if let Some(accepted) = group
                        .accepted
                        .iter()
                        .find(|accepted| accepted.name.eq_ignore_ascii_case(name))
                    {
                        shown.push(&accepted.name);
                    }
                }
            }
            None => text.push_str(&format!("| `{}` | {} | {NOT_DOCUMENTED} |\n", key.name, key.answers_as)),
        }
    }
    text.push_str(&format!(
        "\n**Source:** [`{}`]({})\n",
        page.source,
        source_link(commit, page.source, first_line(group))
    ));
    Page {
        path: format!("{TRIGGER_FOLDER}/{}.mdx", page.slug),
        text,
    }
}

/// The line of the first documented key, or the file's first.
fn first_line(group: &KeyGroup) -> usize {
    group.documented.first().map_or(1, |entry| entry.line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AcceptedKey, DocumentedKey, Origin, ReferenceSection, SectionPart, Support};

    fn section(names: &[&str]) -> ReferenceSection {
        ReferenceSection {
            names: names.iter().map(|name| name.to_string()).collect(),
            origin: Origin::Mugen,
            support: Support::Partial,
            summary: "Moves the player when `Time < 3`. More.".to_string(),
            parts: vec![SectionPart {
                heading: "Example".to_string(),
                body: "```ini\ntype = HitBy\n```".to_string(),
            }],
            differs: Some("It lasts {1} tick.".to_string()),
        }
    }

    fn group() -> ItemGroup {
        let shared = section(&["HitBy", "NotHitBy"]);
        ItemGroup {
            accepted: vec!["hitby".into(), "nothitby".into(), "turn".into()],
            documented: ["HitBy", "NotHitBy"]
                .iter()
                .map(|name| DocumentedName {
                    name: name.to_string(),
                    section: shared.clone(),
                    file: "crates/mugen-states/src/controller_kind.rs".into(),
                    line: 42,
                })
                .collect(),
            not_documented: vec!["Turn".into()],
        }
    }

    #[test]
    fn an_item_page_has_badges_text_parts_aside_and_source() {
        let group = group();
        let page = item_page(&STATE_CONTROLLERS, &group.documented[1], "abc123");
        assert_eq!(page.path, "state-controllers/nothitby.mdx");
        let expected = [
            "title: \"NotHitBy\"",
            "description: \"Moves the player when Time < 3.\"",
            r#"<Badge text="1.1" variant="note" /> <Badge text="Partial" variant="caution" />"#,
            "Moves the player when `Time < 3`. More.",
            "Documented together with [`HitBy`](../hitby/).",
            "## Example\n\n```ini\ntype = HitBy\n```",
            ":::note[Differs from M.U.G.E.N 1.1]\nIt lasts \\{1\\} tick.\n:::",
            "**Source:** [`crates/mugen-states/src/controller_kind.rs`](https://github.com/jefersondaniel/retro-mugen/blob/abc123/crates/mugen-states/src/controller_kind.rs#L42)",
        ];
        for text in expected {
            assert!(page.text.contains(text), "{text} in\n{}", page.text);
        }
    }

    #[test]
    fn the_count_says_all_once_every_name_has_a_page() {
        assert_eq!(count_sentence(3, 3), "\n\nAll 3 have a page.\n\n");
        assert_eq!(count_sentence(2, 3), "\n\n2 of the 3 have a page so far.\n\n");
    }

    #[test]
    fn an_index_lists_every_name_documented_or_not() {
        let page = index_page(&STATE_CONTROLLERS, &group());
        assert_eq!(page.path, "state-controllers/index.mdx");
        assert!(page.text.contains("2 of the 3 have a page so far."));
        assert!(page
            .text
            .contains("| [HitBy](hitby/) | Moves the player when Time \\< 3. |"));
        assert!(page.text.contains("| Turn | Not documented yet. | | |"));
        let hit_by = page.text.find("[HitBy]").unwrap();
        let turn = page.text.find("| Turn |").unwrap();
        assert!(hit_by < turn);
    }

    #[test]
    fn a_key_page_shows_every_key_and_what_it_answers_as() {
        let group = KeyGroup {
            accepted: ["chainid", "hitid", "damage"]
                .iter()
                .map(|name| AcceptedKey {
                    name: name.to_string(),
                    answers_as: "int".into(),
                })
                .collect(),
            documented: vec![DocumentedKey {
                names: vec!["chainid".into(), "hitid".into()],
                what_it_answers: "The hit's id.".into(),
                origin: Origin::Mugen,
                support: Support::Full,
                file: HIT_VAR_KEY_SOURCE.into(),
                line: 7,
            }],
            not_documented: vec!["damage".into()],
        };
        let page = key_page(
            &KeyPage {
                slug: "gethitvar-keys",
                title: "GetHitVar keys",
                description: "d",
                introduction: "i",
                source: HIT_VAR_KEY_SOURCE,
            },
            &group,
            "abc",
        );
        assert_eq!(page.text.matches("`hitid`").count(), 1, "{}", page.text);
        assert!(page.text.contains(
            r#"| `chainid`, `hitid` | int | <Badge text="1.1" variant="note" /> <Badge text="Full" variant="success" /> The hit's id. |"#
        ));
        assert!(page.text.contains("| `damage` | int | Not documented yet. |"));
        assert!(page.text.contains("hit_var_key.rs#L7)"));
    }
}
