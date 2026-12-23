//! The names the engine accepts, read from the code that matches them: the controller types of
//! `read_kind`, the triggers of `known_trigger` and the keys of `HitVarKey::from_name`.

use std::path::Path;

use syn::visit::Visit;

/// Every name `function` in the Rust file at `path` matches, in lower case and in the order
/// written, each once: the text patterns of its `match` arms (`"changestate" =>`,
/// `"time" | "statetime" =>`), and the text that starts a tuple in it, as the prefixes of
/// `ProjHit1234` are written (`("projhit", ProjectileContact::Hit)`).
pub fn names_matched_in(path: &Path, function: &str) -> Result<Vec<String>, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let syntax = syn::parse_file(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut finder = FunctionFinder { function, names: None };
    finder.visit_file(&syntax);
    let names = finder
        .names
        .ok_or_else(|| format!("{} has no function {function}", path.display()))?;
    if names.is_empty() {
        return Err(format!("{function} in {} matches no names", path.display()));
    }
    Ok(names)
}

struct FunctionFinder<'a> {
    function: &'a str,
    names: Option<Vec<String>>,
}

impl FunctionFinder<'_> {
    fn collect(&mut self, block: &syn::Block) {
        let mut collector = NameCollector { names: Vec::new() };
        collector.visit_block(block);
        self.names = Some(collector.names);
    }
}

impl<'syntax> Visit<'syntax> for FunctionFinder<'_> {
    fn visit_item_fn(&mut self, item: &'syntax syn::ItemFn) {
        if item.sig.ident == self.function {
            self.collect(&item.block);
        }
    }

    fn visit_impl_item_fn(&mut self, item: &'syntax syn::ImplItemFn) {
        if item.sig.ident == self.function {
            self.collect(&item.block);
        }
    }
}

struct NameCollector {
    names: Vec<String>,
}

impl NameCollector {
    fn add(&mut self, name: String) {
        let name = name.to_ascii_lowercase();
        if !self.names.contains(&name) {
            self.names.push(name);
        }
    }

    fn add_pattern(&mut self, pattern: &syn::Pat) {
        match pattern {
            syn::Pat::Lit(syn::ExprLit {
                lit: syn::Lit::Str(text),
                ..
            }) => self.add(text.value()),
            syn::Pat::Or(either) => either.cases.iter().for_each(|case| self.add_pattern(case)),
            _ => {}
        }
    }
}

impl<'syntax> Visit<'syntax> for NameCollector {
    fn visit_arm(&mut self, arm: &'syntax syn::Arm) {
        self.add_pattern(&arm.pat);
        syn::visit::visit_arm(self, arm);
    }

    fn visit_expr_tuple(&mut self, tuple: &'syntax syn::ExprTuple) {
        if let Some(syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(text),
            ..
        })) = tuple.elems.first()
        {
            self.add(text.value());
        }
        syn::visit::visit_expr_tuple(self, tuple);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_of_arms_and_tuples_are_collected_once_each() {
        let source = r#"
            impl Builder {
                fn known(&mut self, name: &str) -> Option<u8> {
                    Some(match name {
                        "ailevel" if self.flag => 0,
                        "ailevel" => 1,
                        "time" | "StateTime" => 2,
                        other => [("projhit", 3)].into_iter().find(|(prefix, _)| other.starts_with(prefix))?.1,
                    })
                }
                fn other(&self) { match 1 { _ => "x" }; }
            }
        "#;
        let syntax = syn::parse_file(source).unwrap();
        let mut finder = FunctionFinder {
            function: "known",
            names: None,
        };
        finder.visit_file(&syntax);
        assert_eq!(finder.names.unwrap(), ["ailevel", "time", "statetime", "projhit"]);
    }
}
