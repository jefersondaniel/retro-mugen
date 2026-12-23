//! The guard: every controller, trigger and key the engine accepts has a `# Reference` section,
//! or is on this crate's list of names not documented yet, and nothing else is.
//!
//! The lists in `not-documented/` only shrink. A name that gets a section has to come off its
//! list, and a name the engine starts to accept needs a section, not a place on a list.

use generate_reference_docs::{reference_pages, Catalog, Repository};

fn catalog() -> Catalog {
    Catalog::read(&Repository::of_this_crate()).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn every_name_the_engine_accepts_is_documented_or_listed_and_nothing_else_is() {
    let problems = catalog().problems();
    assert!(problems.is_empty(), "\n{}\n", problems.join("\n"));
}

/// The names come from reading the code's `match` arms; this checks that reading against the
/// expression parser itself.
#[test]
fn every_trigger_name_read_from_the_code_is_one_the_parser_knows() {
    for name in catalog().triggers.accepted {
        assert!(mugen_expressions::is_trigger_name(&name), "{name}");
    }
}

/// Every family of names is read: a change to how the code is written that hides them from
/// the reading would otherwise pass the guard with nothing to check.
#[test]
fn the_names_read_from_the_code_include_each_kind_of_arm() {
    let catalog = catalog();
    let has = |names: &[String], name: &str| names.iter().any(|accepted| accepted == name);
    for name in ["changestate", "hitdef", "reversaldef", "nothitby", "null"] {
        assert!(has(&catalog.state_controllers.accepted, name), "{name}");
    }
    for name in [
        "time",
        "statetime",
        "animelemtime",
        "projhit",
        "ifelse",
        "abs",
        "e",
        "const",
        "gethitvar",
    ] {
        assert!(has(&catalog.triggers.accepted, name), "{name}");
    }
    let keys: Vec<String> = catalog
        .hit_var_keys
        .accepted
        .iter()
        .map(|key| key.name.clone())
        .collect();
    for name in ["chainid", "hitid", "fall.envshake.dir"] {
        assert!(has(&keys, name), "{name}");
    }
    assert!(catalog.const_keys.accepted.len() == mugen_expressions::CONST_KEYS.len());
}

#[test]
fn every_documented_name_gets_a_page() {
    let catalog = catalog();
    let pages = reference_pages(&catalog, "0000000");
    for entry in catalog.state_controllers.documented.iter() {
        let path = format!("state-controllers/{}.mdx", entry.name.to_ascii_lowercase());
        assert!(pages.iter().any(|page| page.path == path), "{path}");
    }
    for entry in catalog.triggers.documented.iter() {
        let path = format!("triggers/{}.mdx", entry.name.to_ascii_lowercase());
        assert!(pages.iter().any(|page| page.path == path), "{path}");
    }
}
