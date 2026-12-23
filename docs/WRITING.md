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

In a hand-written table, don't repeat the badges on every row. Say the usual case once, above the
table, and put a badge beside the name of each key that differs. The row of a Partial key says
what is missing.

```mdx
Unless marked otherwise, these keys come from M.U.G.E.N <Badge text="1.1" variant="note" /> and
have <Badge text="Full" variant="success" /> support.

| Key | What it does | Default |
|---|---|---|
| `GameWidth` | Sets the game's width in pixels. | `1280` |
| `GameHeight` <Badge text="Partial" variant="caution" /> | The engine reads it, but the screenpack's proportions decide the height. | `720` |
```

## Page shapes

**A page about a file of the game**, or about a section of one, serves two visits: someone who
learns the file reads from the top, and someone who looks up a key jumps to its table. Put these
in this order, and leave out what a short page doesn't need:

1. **Title**: the file's name and what it controls.
2. **Opening**: when to open the file, where it is, and which file points to it.
3. **What is required**, if anything is.
4. **A small example**: one ordinary change with real names, and what the reader will see.
   Say whether it is a whole file or a part of one, which files the reader must supply, and
   whether to **change or add** a key in a section that exists, **add a line** or **add a section**.
5. **Sections and keys**: complete tables in file order, with the columns
   Key | What it does | Default.
6. **Rules and exceptions**: search order, duplicates, limits, unusual values. An exception that
   can make the change fail stays beside its key.
7. **If the change doesn't work**: what the reader sees, and what to check.
8. **Language sections**, **Differs from M.U.G.E.N 1.1** and **Not read**, the list of keys the
   engine doesn't read.
9. **Source**.

`reference/characters/def-file.mdx` is a page in this shape: copy it.

**Item pages** (a controller, a trigger): what it does, its parameters or arguments as a table,
a short example in the M.U.G.E.N syntax, then **Differs from M.U.G.E.N 1.1** when it does, and a
**Source** line linking to the code. The generator writes their badges.

Where the engine behaves differently from the M.U.G.E.N 1.1 documentation, describe what the
engine does, in an `:::note[Differs from M.U.G.E.N 1.1]` aside. Don't call it a bug or promise a
change.

## Links to the code

Link code at a fixed commit, never at `main`, so a link keeps pointing at what the page
describes: `https://github.com/jefersondaniel/retro-mugen/blob/<commit>/<path>#L10-L40`. Hand-written
pages use the commit they were checked against; generated pages use the commit they were
generated from.

## Writing

Write for people who run or make M.U.G.E.N games: what they can do and what they will see, not how
the code does it. Many of them read English as a second language.

1. **Start with the reader's task.** The first two sentences say what the reader can do here.
   - No: "These pages cover what the engine reads before any character or screen."
   - Yes: "Use these pages to change game settings or prepare a game for retro-mugen."
2. **Name the file and where it is before listing its keys.**
   - No: "`[Select Info]` lays it out."
   - Yes: "Edit `[Select Info]` in `system.def` to change the character selection screen."
3. **Say what is required before the first example.** Then the usual case, then the exceptions.
4. **Say what each example does.**
   - Yes: "With `GameWidth = 1280`, a 4:3 screenpack appears at 1280 × 960 pixels."
5. **Give each sentence a subject and a precise verb.** Files *contain*, keys *set*, the engine
   *reads*, *uses* or *skips*. A few more words are better than a compressed sentence.
   - No: "The host can name one in its place, and the host's wins."
   - Yes: "If the platform gives a service address, the engine uses it instead of the one in
     `mugen.cfg`."
6. **Say what happens when a value is missing, empty or invalid**, and keep the three apart.
   - No: "An unreadable parameter counts as not written."
   - Yes: "If the engine can't read a parameter, it treats it as missing and logs a warning."
7. **Explain a term at its first use, then keep to one word for it.** Use *game folder*,
   *platform* (desktop, web, Android, libretro) and *screenpack* (also called a *motif*).
8. **Number the steps that happen in order.** Use bullets for choices and separate facts.
9. **Split a table cell that holds several rules.** Keep the main effect in the table and explain
   the rest in a short section below it.
10. **Write headings that make sense alone** in the page's contents list.
    - No: "What only warns". Yes: "When a character loads with warnings".

Keep every fact when you rewrite: move a rare detail lower, don't delete it. Keep the headings
other pages link to, or change those links too.

Never write the deployed online service's address. Use `wss://example.org`.
