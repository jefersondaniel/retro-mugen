# generate-reference-docs

`generate-reference-docs` writes the documentation site's state controller and trigger pages from this repository's Rust doc comments.
Use it to preview a page after you change what a controller or trigger does.

A *state controller* is an action in a M.U.G.E.N character's state files, such as setting a velocity. A *trigger* is a value that the conditions in those files read, such as the time spent in a state. You write a `# Reference` section in the comment of the code that implements one. The command writes a Starlight `.mdx` page for each name.

## Run from the checkout

You need Rust's `cargo`. The command also uses `git` to find the commit checked out, unless you give it one. Run every command here from the repository's root.

The command deletes the `state-controllers/` and `triggers/` folders in its output folder, then writes them again. Without `--output`, that folder is the site's own `docs/src/content/docs/reference/`, where Git ignores both.

| Option | What it sets | Default |
|---|---|---|
| `--output FOLDER` | Where the two folders go. | `docs/src/content/docs/reference` |
| `--commit COMMIT` | The commit in each page's link to the code. | `REFERENCE_DOCS_COMMIT` when it is set, or else the commit checked out |

## First example

`VelSet` is the controller that sets a player's velocity. Its section is in [`controller_kind.rs`](../mugen-states/src/controller_kind.rs), above the `VelocitySet` variant, and starts like this:

```text
/// # Reference
///
/// - Names: `VelSet`
/// - Origin: 1.1
/// - Support: full
///
/// Sets the player's velocity: how far it moves on each tick. A part that isn't written
/// keeps its value. Velocities are in the character's own units, those of its `localcoord`.
```

Write the pages to a folder under `target/`, away from the site:

```sh
cargo run --locked -p generate-reference-docs -- --output target/readme-reference
```

The last line it prints gives the number of pages, the folder, and how many controllers and triggers have a section. Open `target/readme-reference/state-controllers/velset.mdx`. After its header it has the same text, with the origin and support as badges:

```text
<Badge text="1.1" variant="note" /> <Badge text="Full" variant="success" />

Sets the player's velocity: how far it moves on each tick. A part that isn't written
keeps its value. Velocities are in the character's own units, those of its `localcoord`.
```

The page ends with a **Source** link to the variant's line. Each folder also has an `index.mdx` that lists every name. `triggers/` has two more pages, `const-keys.mdx` and `gethitvar-keys.mdx`, for the keys that the `Const` and `GetHitVar` triggers read.

To change a page, edit its section and run the command again. Then run the check that every pull request runs:

```sh
cargo test --locked -p generate-reference-docs
```

It fails when a name the engine accepts has no section and isn't in [`not-documented/`](not-documented/), a section is out of format, or a state example on the site doesn't load.

## Limits

- When a name has no section and isn't in `not-documented/`, the command only warns, so the site can still be generated. The test fails. A section out of format stops both.
- Neither can tell whether a section still matches what the code does. Check that yourself.
- The folders it reads are fixed: `crates/mugen-states/src` and `crates/mugen-expressions/src`. For other Rust code, the library's `documented_items` reads the sections of any file you name, and `reference_blocks` those of one comment's text.

## Further reading

- Write a section. [Reference comment format](../../docs/REFERENCE-COMMENTS.md)
- Preview the whole site, which runs this command first. [Documentation site](../../docs/README.md)
- Read the published pages. [State controllers](https://jefersondaniel.com/retro-mugen/reference/state-controllers/) · [Triggers](https://jefersondaniel.com/retro-mugen/reference/triggers/)
- Open the Rust API with `cargo doc -p generate-reference-docs --open`. [Public exports](src/lib.rs)
- See the code the pages describe, or find another part of the engine. [mugen-states](../mugen-states/) · [mugen-expressions](../mugen-expressions/) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
