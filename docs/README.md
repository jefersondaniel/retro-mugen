# retro-mugen documentation

The documentation site: a [Starlight](https://starlight.astro.build) site, with a Play page that
runs the game in the browser on [godot-mugen-data](https://github.com/jefersondaniel/godot-mugen-data).

```
docs/
├── astro.config.mjs        the site, its sidebar and theme
├── scripts/stage-demo.sh   copies the game and its content to public/play/game/
└── src/
    ├── components/         PlayGame.astro, the Play page's game frame
    ├── content/docs/       the pages
    └── styles/theme.css    colours and the pixel face
```

## Previewing it

Needs a current Node (the workflow uses 24) and pnpm, plus what [`crates/retro-mugen/web/build.sh`](../crates/retro-mugen/web/build.sh)
needs for the game. From the repository's root:

```sh
crates/retro-mugen/web/build.sh
docs/scripts/stage-demo.sh /path/to/godot-mugen-data
pnpm --dir docs install
pnpm --dir docs dev
```

Then open `http://localhost:4321/retro-mugen/`. The published site is at
<https://jefersondaniel.com/retro-mugen/>. The pages work without the demo; only Play needs
it staged. Set `RETRO_MUGEN_ONLINE_SERVICE` to a `wss://` address before `stage-demo.sh` to name an
online service in the staged copy of the content's `mugen.cfg`, as the published site does.

`pnpm --dir docs run site` writes the finished site to `docs/dist/`; `pnpm --dir docs preview`
serves it.

## Publishing it

The [Publish docs](../.github/workflows/publish-docs.yml) workflow, started by hand, builds the
game, stages the demo, generates the site and deploys it to GitHub Pages. It reads the demo's
online service from the repository secret `RETRO_MUGEN_ONLINE_SERVICE`.
