# Writing the documentation

How the pages under `src/content/docs/` are laid out and written. The map of everything to
document, with the code behind each item, is
[issue #3](https://github.com/jefersondaniel/retro-mugen/issues/3).

## Where pages go

| Folder | What it holds | Written |
|---|---|---|
| `guides/` | Two guides: running an existing M.U.G.E.N game, and online play | by hand |
| `reference/engine/` | `mugen.cfg`, command line and environment, input names, the packer, file syntax, saved settings, play logs, computer players | by hand |
| `reference/screens/` | The screenpack (`system.def`) screens, `select.def`, storyboards, fonts | by hand |
| `reference/fight-and-stages/` | `fight.def`, stages, the stage camera, backgrounds | by hand |
| `reference/characters/` | A character's `.def`, constants, state files, `.air`, `.cmd`; SFF, SND and music, ACT | by hand |
| `reference/expressions/` | Operators, redirection, trigger lines, types and the rest of the language | by hand |
| `reference/state-controllers/` | One page per controller | **generated** from the code |
| `reference/triggers/` | One page per trigger, plus `Const`, `GetHitVar` and the other key tables | **generated** from the code |
| `reference/online/` | Hosting a lobby, the lobby service, the protocol, the relay-provider contract, the test bot | by hand |
| `about/` | Credits and licences | by hand |

Each Reference group in the sidebar lists its folder by itself (`astro.config.mjs`), so a new page
only has to be put in its folder. Order pages with `sidebar.order` in their frontmatter. A folder's
`index.md` is its overview.

`reference/state-controllers/` and `reference/triggers/` are not committed: `generate-reference-docs`
writes them from the doc comments of the code that implements each controller and trigger, so a
change to a controller changes its page. Never edit them by hand. [REFERENCE-COMMENTS.md](REFERENCE-COMMENTS.md)
gives the format of those comments.

## Badges

Every reference item says where it comes from and how far it is supported, with Starlight's
`Badge` (in an `.mdx` page: `import { Badge } from '@astrojs/starlight/components';`). Use exactly
these:

| Meaning | Markup |
|---|---|
| From M.U.G.E.N 1.1 | `<Badge text="1.1" variant="note" />` |
| An Ikemen-GO extra the engine accepts | `<Badge text="Ikemen-GO" variant="caution" />` |
| retro-mugen's own | `<Badge text="retro-mugen" variant="tip" />` |
| Fully supported | `<Badge text="Full" variant="success" />` |
| Partly supported | `<Badge text="Partial" variant="caution" />` |
| Read but ignored | `<Badge text="Ignored" variant="danger" />` |

## Page shapes

**Key-table pages** (a file or a section of one): one or two sentences on what the file or
section is for and where it lives, then one table per section with the columns
Key | What it does | Default | Origin | Support. Keys the engine doesn't read go in a short
"Not read" list at the end.

**Item pages** (a controller, a trigger): what it does, its parameters or arguments as a table,
a short example in the M.U.G.E.N syntax, then **Differs from M.U.G.E.N 1.1** when it does, and a
**Source** line linking to the code.

Where the engine behaves differently from the M.U.G.E.N 1.1 documentation, describe what the
engine does, in an `:::note[Differs from M.U.G.E.N 1.1]` aside. Don't call it a bug or promise a
change.

## Links to the code

Link code at a fixed commit, never at `main`, so a link keeps pointing at what the page
describes: `https://github.com/jefersondaniel/retro-mugen/blob/<commit>/<path>#L10-L40`. Hand-written
pages use the commit they were checked against; generated pages use the commit they were
generated from.

## Writing

- Write for people making or running M.U.G.E.N content: what a key does and what they will see,
  not how the code does it.
- Short sentences, one idea each, present tense, common words. Explain a term the first time.
- One example per page, with real names.
- Never write the deployed online service's address. Use `wss://example.org`.
