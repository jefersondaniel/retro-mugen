# Writing the documentation

How the pages under `src/content/docs/` are laid out and written. The map of everything to document,
with the code behind each item, is [issue
#3](https://github.com/jefersondaniel/retro-mugen/issues/3).

## Where pages go

The site has three doors, and the header links to them: **Play** for people who have a game,
**Edit** for people changing one for the first time, and **Reference** for people who know what they
need to look up.

| Folder | What it holds | Written |
|---|---|---|
| `play/`, `demo.mdx` | Downloading and running a game in RetroArch and on each platform, the demo, online play, controls, game options, what is supported | by hand |
| `edit/` | How a game's files fit together, and lessons that each make one visible change | by hand |
| `reference/game-files/` | `mugen.cfg`, `select.def`, file syntax, input names, computer players | by hand |
| `reference/screenpacks/` | `system.def` and its screens | by hand |
| `reference/fight-screen/` | `fight.def` | by hand |
| `reference/stages/` | A stage's `.def`, the stage camera | by hand |
| `reference/characters/` | A character's `.def`, constants, commands, states, palettes | by hand |
| `reference/formats/` | Files that several parts share: sprites, animations, audio, fonts, storyboards, backgrounds | by hand |
| `reference/expressions/` | The language of conditions and calculations | by hand |
| `reference/state-controllers/` | One page per controller | **generated** from the code |
| `reference/triggers/` | One page per trigger, plus `Const`, `GetHitVar` and the other key tables | **generated** from the code |
| `reference/tools/` | The packer, starting the engine | by hand |
| `host/` | Publishing a game as a web page or an app, how online play works, hosting a lobby, the services and the protocol, the test bot, play logs | by hand |
| `credits.md` | Credits and licences | by hand |

`astro.config.mjs` lists every hand-written page in reading order, so a new page must be added
there. The sidebar shows each page's own title. A folder's `index` page is its overview.

Add a page only when its reader arrives with a different question. A subject that someone needs
together with another belongs on the same page, below the common case.

**Titles** name the task the reader wants to complete, or the single subject they want to
understand. Add the filename in parentheses when it helps: "Add a character", "Screen layout",
"Roster (select.def)". Don't list a page's contents in its title. Use sentence case.

**A lesson** in `edit/` teaches one skill with one example, in this order: what will change, the
numbered steps, how to check it, what to look at if nothing changed, and what to change next. It
leaves the complete list of settings to the reference.

`reference/state-controllers/` and `reference/triggers/` are not committed:
`generate-reference-docs` writes them from the doc comments of the code that implements each
controller and trigger, so a change to a controller changes its page. Never edit them by hand.
[REFERENCE-COMMENTS.md](REFERENCE-COMMENTS.md) gives the format of those comments.

## The player's pages

`play/` is for someone who has a game and wants to play it now. They may never have used a terminal and
don't have Rust.

- **Use only what a release has.** Whatever must be compiled goes in `host/` or in
  [CONTRIBUTING.md](../CONTRIBUTING.md).
- **Link to the file itself**, with `src/components/Download.astro`. Don't send the reader to a release to
  look for a name. The component finds the newest release that has the file.
- **Computers and RetroArch weigh the same.** A page that lists where to play names both.
- **A device's page is complete.** It has every step from the download to the game, and its own problems. It
  links to `play/pack` for the packer.

## Badges

Every reference item says where it comes from and how far it is supported, with Starlight's `Badge`
(in an `.mdx` page: `import { Badge } from '@astrojs/starlight/components';`). Use exactly these:

| Meaning | Markup |
|---|---|
| From M.U.G.E.N 1.1 | `<Badge text="1.1" variant="note" />` |
| An Ikemen-GO extra the engine accepts | `<Badge text="Ikemen-GO" variant="caution" />` |
| retro-mugen's own | `<Badge text="retro-mugen" variant="tip" />` |
| Fully supported | `<Badge text="Full" variant="success" />` |
| Partly supported | `<Badge text="Partial" variant="caution" />` |
| Read but ignored | `<Badge text="Ignored" variant="danger" />` |

In a hand-written table, don't repeat the badges on every row. Say the usual case once, above the
table, and put a badge beside the name of each key that differs. The row of a Partial key says what
is missing.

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
learns the file reads from the top, and someone who looks up a key jumps to its table. Put these in
this order, and leave out what a short page doesn't need:

1. **Title**: the subject, with the file's name in parentheses when it helps.
2. **Opening**: when to open the file, where it is, and which file points to it.
3. **What is required**, if anything is.
4. **A small example**: one ordinary change with real names, and what the reader will see. Say
   whether it is a whole file or a part of one, which files the reader must supply, and whether to
   **change or add** a key in a section that exists, **add a line** or **add a section**.
5. **Sections and keys**: complete tables in file order, with the columns Key | What it does |
   Default.
6. **Rules and exceptions**: search order, duplicates, limits, unusual values. An exception that can
   make the change fail stays beside its key.
7. **If the change doesn't work**: what the reader sees, and what to check.
8. **Language sections**, **Differs from M.U.G.E.N 1.1** and **Not read**, the list of keys the
   engine doesn't read.
9. **Source**.

`reference/characters/def-file.mdx` is a page in this shape: copy it.

**Item pages** (a controller, a trigger): what it does, its parameters or arguments as a table, a
short example in the M.U.G.E.N syntax, then **Differs from M.U.G.E.N 1.1** when it does, and a
**Source** line linking to the code. The generator writes their badges.

Where the engine behaves differently from the M.U.G.E.N 1.1 documentation, describe what the engine
does, in an `:::note[Differs from M.U.G.E.N 1.1]` aside. Don't call it a bug or promise a change.

## Links to the code

Link code at a fixed commit, never at `main`, so a link keeps pointing at what the page describes:
`https://github.com/jefersondaniel/retro-mugen/blob/<commit>/<path>#L10-L40`. Hand-written pages use
the commit they were checked against; generated pages use the commit they were generated from.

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
7. **Explain a term at its first use, then keep to one word for it.** Use *game folder*, *platform*
   (desktop, web, Android, libretro, Allwinner H133,
   PlayStation Vita) and *screenpack* (also called a *motif*).
8. **Number the steps that happen in order.** Use bullets for choices and separate facts.
9. **Split a table cell that holds several rules.** Keep the main effect in the table and explain
   the rest in a short section below it.
10. **Write headings that make sense alone** in the page's contents list.
    - No: "What only warns". Yes: "When a character loads with warnings".

Keep every fact when you rewrite: move a rare detail lower, don't delete it. Keep the headings other
pages link to, or change those links too.

Never write the deployed online service's address. Use `wss://example.org`.
