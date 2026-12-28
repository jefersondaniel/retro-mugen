# retro-mugen documentation

The documentation site: a [Starlight](https://starlight.astro.build) site, with a demo page that
runs the game in the browser on [godot-mugen-data](https://github.com/jefersondaniel/godot-mugen-data).

```
docs/
├── astro.config.mjs        the site, its sidebar and theme
├── WRITING.md              how the pages are laid out and written
├── REFERENCE-COMMENTS.md   the comment format the generated pages are written from
├── scripts/stage-demo.sh   copies the game and its content to public/demo/game/
├── scripts/draw-icons.mjs  draws the programs' icons from public/favicon.svg
└── src/
    ├── components/         PlayGame.astro, the demo page's game frame, Download.astro, a link to a file
    │                       of the latest release, and the header's and home's parts
    ├── content/docs/       the pages
    │   ├── demo.mdx        the game in the browser
    │   ├── play/           downloading and running a game, RetroArch, online play, controls, options
    │   ├── edit/           how a game's files fit together, and first lessons
    │   ├── reference/      every file, setting, state controller and trigger;
    │   │                   state-controllers/ and triggers/ are generated and not committed
    │   └── host/           publishing a game, how online play works, hosting a lobby, the protocol, play logs
    └── styles/theme.css    colours and the pixel face
```

## Previewing it

Needs a current Node (the workflow uses 24), pnpm and Rust's `cargo`, plus what
[`crates/retro-mugen/web/build.sh`](../crates/retro-mugen/web/build.sh) needs for the game. From the
repository's root:

```sh
crates/retro-mugen/web/build.sh
docs/scripts/stage-demo.sh /path/to/godot-mugen-data
pnpm --dir docs install
pnpm --dir docs dev
```

Then open `http://localhost:4321/retro-mugen/`. The published site is at
<https://jefersondaniel.com/retro-mugen/>. The pages work without the demo; only the demo page
needs it staged. Set `RETRO_MUGEN_ONLINE_SERVICE` to a `wss://` address before `stage-demo.sh` to name an
online service in the staged copy of the content's `mugen.cfg`, as the published site does.

`pnpm --dir docs run site` writes the finished site to `docs/dist/`; `pnpm --dir docs preview`
serves it.

## The pages written from the code

The state controller and trigger pages, and the key tables of `Const` and `GetHitVar`, are written
from the `# Reference` sections of the code's doc comments, so a change to a controller and to its
page are made in the same place. [REFERENCE-COMMENTS.md](REFERENCE-COMMENTS.md) gives the format.

`pnpm --dir docs run generate` runs [`generate-reference-docs`](../crates/generate-reference-docs),
which:

1. reads the names the engine accepts from the code that matches them (`read_kind` for
   controllers, `known_trigger` for triggers, `HitVarKey::from_name` and `CONST_KEYS` for keys);
2. reads every `# Reference` section in `crates/mugen-states/src` and `crates/mugen-expressions/src`;
3. empties `src/content/docs/reference/state-controllers/` and `.../triggers/`, then writes a page
   for each documented name, an index of each folder that lists every name, documented or not,
   and the two key tables.

`dev` and `site` run it first. The pages' links to the code point at the commit checked out, or at
`REFERENCE_DOCS_COMMIT` when it is set, as the workflow sets it. A name with no section that isn't
on the crate's list of names not documented yet is a warning here, and fails
`cargo test -p generate-reference-docs`, as the
[Check reference docs](../.github/workflows/check-reference-docs.yml) workflow does on every pull request.

## Publishing it

The [Publish docs](../.github/workflows/publish-docs.yml) workflow, started by hand, writes the
reference pages from the code, builds the game, stages the demo, generates the site and deploys it
to GitHub Pages. It reads the demo's
online service from the repository secret `RETRO_MUGEN_ONLINE_SERVICE`.
