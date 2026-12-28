# AGENTS.md

retro-mugen is a M.U.G.E.N 1.1–compatible engine built as Rust crates.
[`README.md`](README.md) is for people who play or edit games, and
[`CONTRIBUTING.md`](CONTRIBUTING.md) for people who work with the code: how to
build and test it, and what each crate does. Read both first, and keep each to
its reader.

## Behaviour

The goal is what content made for M.U.G.E.N 1.1 expects. Its sources are the
1.1 documentation, what the community has published (tests by character
authors, guides, the wikis), and Ikemen-GO, an open-source engine that runs
M.U.G.E.N content and adds many features of its own. From Ikemen-GO we prefer
to take only what 1.1 content needs, together with its fixes: 1.1 has bugs, and
we don't copy them. An extra feature can still come in when the owner asks for
it. When the sources disagree, choose the one that best fits what 1.1 content
relies on, and say in a comment what the others say. With no source, write a
simple rule of our own and say so. Link every source other than the
documentation.

## The engine

The host engine, [retro-game-engine](https://github.com/jefersondaniel/retro-game-engine),
is the owner's. Fix host defects there, in a release of its own, then raise its
version here. Never patch it from Cargo's registry.

## Code

- **Reusable crates.** Crates that only process M.U.G.E.N data don't depend on
  the host engine or on project-specific crates.
- **Readable code.**
- **Full-word names.** Never abbreviate names of types, functions, variables,
  fields, modules or crates: `BackgroundDefinition`, not `BgDef`; `sound`, not
  `snd`; `position`, not `pos`. M.U.G.E.N file keys keep their spelling only
  inside strings (`section.get("sprpriority")` goes into `sprite_priority`).
- **Named types, not tuples.** Positions, sizes, rectangles, colours, sprite
  numbers and similar values get named types (`glam::Vec2`, `Size`,
  `Rectangle`, `SpriteId`…), never `(f32, f32)` or `(i32, i32)`.
- **`lib.rs` only exposes.** It holds docs, `mod` lines and re-exports; code
  lives in files named after concepts.
- **No magic numbers.** Name every meaningful number, or say in a comment where
  it comes from.
- **Strategies and readable parsing.** One strategy per format or kind; types
  read themselves through the `mugen-text` helpers.
- **No waste in the frame loop.** Per-frame and per-tick code doesn't allocate
  or redo work that can happen at load time; the target includes low-end
  devices.
- **Out of scope:** Lua scripting, and audio formats other than WAV, MP3 and
  OGG.

## Documentation

The documentation site is in [`docs/`](docs/README.md). A change to what
players or content authors see changes its page in the same pull request.

- **State controllers, triggers, and `Const` and `GetHitVar` keys.** Their pages
  are generated from the `# Reference` section of the code's `///` comments. When
  you change what one does, its parameters, its defaults or how much of it is
  supported, update that section, even when the change itself is in another file
  or crate. A new one needs a section.
  [`docs/REFERENCE-COMMENTS.md`](docs/REFERENCE-COMMENTS.md) says where each
  section goes and its format. Never edit the generated pages.
- **Everything else** is written by hand in `docs/src/content/docs/`: `play/` for
  players, `edit/` for lessons, `reference/` for files, settings and screens, and
  `host/` for online services. [`docs/WRITING.md`](docs/WRITING.md) says what goes
  where and how to write it.

Every crate has a README. A change to how a crate is used changes it in the same pull request, and a
new crate needs one. [`docs/CRATE-READMES.md`](docs/CRATE-READMES.md) says how to write it.
`cargo test --doc -p <crate>` compiles and runs its Rust examples.

`cargo test -p generate-reference-docs`, which also runs on every pull request,
fails when a name has no section, a section is out of format or a state example
doesn't load. It can't tell that a section no longer matches the code: check
that yourself.

## Checks

Test what the change touches. Tests that need real content read
`RETRO_MUGEN_CONTENT`. Say in the pull request what was run and what wasn't.

## Pull requests

One per unit of work, from a branch off `main`, squash-merged by the owner.
Titles and commits follow [Conventional Commits](https://www.conventionalcommits.org/):
release-please reads the titles to choose the next version and write `CHANGELOG.md`. `feat` raises
the minor version and `fix`, `perf`, `revert` and `docs` the patch version. The other types make no
release alone. Never change the version or `CHANGELOG.md` by hand.
Nothing private, no dates, no issue or commit references, and no paths outside
this repository.
