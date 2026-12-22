//! Finds the `# Reference` sections in a source file's doc comments, with where each is.

use std::path::Path;

use syn::visit::Visit;

use crate::{reference_blocks, ReferenceBlock};

/// The `# Reference` sections of one documented item: an enum variant, a constant, a function…
#[derive(Clone, PartialEq, Debug)]
pub struct DocumentedItem {
    /// The source file, from the repository's root, with `/` between folders.
    pub file: String,
    /// The line of the item's name, from 1.
    pub line: usize,
    /// The item's name in the code: `ChangeState`, `CONST_KEYS`.
    pub item: String,
    pub blocks: Vec<ReferenceBlock>,
}

/// Every item of the Rust file at `path` with a `# Reference` section. `file` is how the pages
/// name it.
pub fn documented_items(path: &Path, file: &str) -> Result<Vec<DocumentedItem>, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let syntax = syn::parse_file(&text).map_err(|error| format!("{file}: {error}"))?;
    let mut finder = Finder {
        file,
        items: Vec::new(),
        errors: Vec::new(),
    };
    finder.visit_file(&syntax);
    if !finder.errors.is_empty() {
        return Err(finder.errors.join("\n"));
    }
    Ok(finder.items)
}

/// A doc comment's text, one line for each `///`, with the space after `///` taken off.
pub fn documentation(attributes: &[syn::Attribute]) -> String {
    let lines: Vec<String> = attributes
        .iter()
        .filter(|attribute| attribute.path().is_ident("doc"))
        .filter_map(|attribute| match &attribute.meta {
            syn::Meta::NameValue(syn::MetaNameValue {
                value:
                    syn::Expr::Lit(syn::ExprLit {
                        lit: syn::Lit::Str(text),
                        ..
                    }),
                ..
            }) => Some(text.value()),
            _ => None,
        })
        .collect();
    lines
        .iter()
        // `split`, not `lines`: an empty `///` is an empty line, which ends a paragraph.
        .flat_map(|line| line.split('\n'))
        .map(|line| line.strip_prefix(' ').unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n")
}

struct Finder<'a> {
    file: &'a str,
    items: Vec<DocumentedItem>,
    errors: Vec<String>,
}

impl Finder<'_> {
    fn note(&mut self, attributes: &[syn::Attribute], name: &syn::Ident) {
        let text = documentation(attributes);
        if !text.contains(crate::REFERENCE_HEADING) {
            return;
        }
        let line = name.span().start().line;
        match reference_blocks(&text) {
            Ok(blocks) if blocks.is_empty() => {}
            Ok(blocks) => self.items.push(DocumentedItem {
                file: self.file.to_string(),
                line,
                item: name.to_string(),
                blocks,
            }),
            Err(error) => self.errors.push(format!("{}:{line} ({name}): {error}", self.file)),
        }
    }
}

impl<'syntax> Visit<'syntax> for Finder<'_> {
    fn visit_variant(&mut self, variant: &'syntax syn::Variant) {
        self.note(&variant.attrs, &variant.ident);
        syn::visit::visit_variant(self, variant);
    }

    fn visit_item_const(&mut self, item: &'syntax syn::ItemConst) {
        self.note(&item.attrs, &item.ident);
        syn::visit::visit_item_const(self, item);
    }

    fn visit_item_fn(&mut self, item: &'syntax syn::ItemFn) {
        self.note(&item.attrs, &item.sig.ident);
        syn::visit::visit_item_fn(self, item);
    }

    fn visit_impl_item_fn(&mut self, item: &'syntax syn::ImplItemFn) {
        self.note(&item.attrs, &item.sig.ident);
        syn::visit::visit_impl_item_fn(self, item);
    }

    fn visit_item_struct(&mut self, item: &'syntax syn::ItemStruct) {
        self.note(&item.attrs, &item.ident);
        syn::visit::visit_item_struct(self, item);
    }

    fn visit_item_enum(&mut self, item: &'syntax syn::ItemEnum) {
        self.note(&item.attrs, &item.ident);
        syn::visit::visit_item_enum(self, item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variant_s_section_is_found_on_its_line() {
        let source = "\
pub enum Kind {
    /// For developers.
    ///
    /// # Reference
    ///
    /// - Names: `Turn`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Turns the player around.
    Turn,
    /// Not documented for users.
    Gravity,
}
";
        let syntax = syn::parse_file(source).unwrap();
        let mut finder = Finder {
            file: "kind.rs",
            items: Vec::new(),
            errors: Vec::new(),
        };
        finder.visit_file(&syntax);
        assert!(finder.errors.is_empty(), "{:?}", finder.errors);
        assert_eq!(finder.items.len(), 1);
        assert_eq!(finder.items[0].item, "Turn");
        assert_eq!(finder.items[0].line, 11);
        let [crate::ReferenceBlock::Item(section)] = finder.items[0].blocks.as_slice() else {
            panic!("{:?}", finder.items[0].blocks);
        };
        assert_eq!(section.summary, "Turns the player around.");
    }

    #[test]
    fn an_empty_doc_line_keeps_paragraphs_apart() {
        let syntax = syn::parse_file("/// One.\n///\n///  Two, indented.\nstruct Item;").unwrap();
        let syn::Item::Struct(item) = &syntax.items[0] else {
            panic!();
        };
        assert_eq!(documentation(&item.attrs), "One.\n\n Two, indented.");
    }
}
