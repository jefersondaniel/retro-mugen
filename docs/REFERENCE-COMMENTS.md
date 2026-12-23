# Reference comments

The pages under `reference/state-controllers/` and `reference/triggers/` are written by
`generate-reference-docs` (`crates/generate-reference-docs`) from the doc comments of the code that
implements each controller, trigger and key. A change to a controller and to its page are made in
the same place. This file gives the comment format. [WRITING.md](WRITING.md) says how to write the
text itself.

## Where a section goes

Each item is documented by a `# Reference` section in the `///` comment of the code that implements
it. Text for developers stays above the section, as it is.

| Item | Where its section goes |
|---|---|
| A state controller | The `ControllerKind` variant `read_kind` makes for it (`crates/mugen-states/src/controller_kind.rs`; the names are matched in `controller_reader.rs`) |
| A trigger | The `Trigger` variant `known_trigger` makes for it (`crates/mugen-expressions/src/trigger.rs`; the names are matched in `tree_builder.rs`) |
| A math function (`Abs`, `Log`…) | Its `MathFunction` variant (`crates/mugen-expressions/src/node.rs`) |
| `IfElse`, `Cond` | Their `Node` variants (`node.rs`) |
| `E`, `Pi` | The comment of `known_trigger` (`tree_builder.rs`), which matches them |
| A `GetHitVar(...)` key | Its `HitVarKey` variant (`crates/mugen-expressions/src/hit_var_key.rs`) |
| A `Const(...)` key | A row of the key table in the comment of `CONST_KEYS` (`crates/mugen-expressions/src/const_key.rs`) |

The generator reads the `///` comments of enum variants, constants, functions, structs and enums
in `crates/mugen-states/src` for controllers and `crates/mugen-expressions/src` for triggers and
keys. A section anywhere else (a field, a module's `//!`) isn't read. Put it where the table says.

- **One page per name.** A section lists every name it documents; each gets a page with the same
  text. List several names when one variant serves them, as `HitBy` serves `HitBy` and
  `NotHitBy`, or `Time` serves `Time` and `StateTime`, and say in the text how they differ.
- **Separate variants, separate sections.** `ChangeState` and `SelfState`, or `VelSet`, `VelAdd`
  and `VelMul`, are variants of their own, so each has its own section. Link the other in the
  text: `[ChangeState](../changestate/)`.
- **Several sections in one comment.** When names under one variant differ in origin or support,
  write one `# Reference` section each, one after the other. A section ends at the next level-one
  heading (`# Panics`, another `# Reference`) or at the end of the comment.
- **A name two variants answer to** (`AILevel`) is documented once, on either.

## The format

````rust
/// For developers: anything, as before.
///
/// # Reference
///
/// - Names: `ChangeState`
/// - Origin: 1.1
/// - Support: full
///
/// Moves the player to another state of the states it runs. The controllers after it in
/// the state don't run, and the new state runs at once, on the same tick.
///
/// ## Parameters
///
/// | Parameter | What it does | Default |
/// |---|---|---|
/// | `value` | The number of the state to go to. A negative number goes to state 0. | Required: without it the controller is left out |
/// | `ctrl` | 0 takes control away from the player; a number above 0 gives it. A negative number leaves control as it is. | Control stays as it is |
///
/// ## Example
///
/// ```ini
/// [State 200, Back to standing]
/// type = ChangeState
/// trigger1 = AnimTime = 0
/// value = 0
/// ctrl = 1
/// ```
///
/// ## Differs from M.U.G.E.N 1.1
///
/// These follow Ikemen-GO, where the M.U.G.E.N 1.1 documentation says nothing: a negative
/// `value` goes to state 0, and a negative `ctrl` leaves control as it is.
ChangeState(StateChange),
````

The whole of `ChangeState`, `SelfState`, `VelSet` and `HitDef` is in `controller_kind.rs`, and
`AnimElemTime` in `trigger.rs`: copy them.

1. **`# Reference`**, alone on its line.
2. **Three list items**, one after the other, then a blank line:
   - `Names:` each name in backticks, split by commas, in the case the pages show
     (`ChangeState`, `AnimElemTime`; `GetHitVar` keys in lower case, as `fall.envshake.time`).
   - `Origin:` `1.1`, `Ikemen-GO` (an Ikemen-GO extra the engine accepts) or `retro-mugen` (the
     engine's own).
   - `Support:` `full`, `partial` (say in the text what is missing) or `ignored` (read, so the
     character loads, but it does nothing).
3. **The summary**: what it does, for people making characters. Its first sentence is the page's
   description and the index's "What it does", so keep that sentence short and whole.
4. **`## ` subsections**, in this order when they are there:
   - `## Parameters` for a controller, `## Arguments` for a trigger with any: a table, one row a
     line. A controller's table has the columns Parameter | What it does | Default; a trigger's,
     Argument | What it is. `### ` headings inside split a long table into groups, as `HitDef`
     does.
   - `## Example`: one short example in a ` ```ini ` block, with real names. It shows as M.U.G.E.N
     code on the page and isn't run as a Rust test.
   - `## Differs from M.U.G.E.N 1.1`, when it does: it shows as a note at the end of the page.
     Describe what the engine does; don't call it a bug or promise a change.
   - Any other `## ` heading shows as it is.

A key of `GetHitVar` has the three list items and a summary only, which goes in a table cell: no
subsections. `Const` keys are rows of one table in the comment of `CONST_KEYS`:

```rust
/// # Reference
///
/// | Key | What it answers | Origin | Support |
/// |---|---|---|---|
/// | `data.life` | The character's full life: `life` in the `[Data]` section of its constants, 1000 when it isn't written. | 1.1 | full |
```

What each key answers as (int or float, and whether it is a length) comes from the code, not the
comment.

### Writing it

- Check every sentence against the code: the reader (`controller_reader.rs`,
  `hit_controller_reader.rs`, `tree_builder.rs`…) for what is read and its defaults, and
  `crates/mugen-fight` for what it does. Comments there say where a behaviour follows Ikemen-GO.
- The page adds its own **Source** link, to the line of the variant at the commit it is built
  from. Don't add one.
- Link another page with a relative link, `[ChangeState](../changestate/)`. Don't write rustdoc
  links (`` [`Self::Turn`] ``) in a section: they don't work on the site.
- `{`, `}` and `<` are safe: the generator escapes them outside code.
- Never write the deployed online service's address.

## The list of names not documented yet

`crates/generate-reference-docs/not-documented/` lists, one a line, the names the engine accepts
that have no section yet: `state-controllers.txt`, `triggers.txt`, `const-keys.txt` and
`gethitvar-keys.txt`. The indexes show these names as "Not documented yet." The lists only shrink.

When you document a name, take it off its list in the same change. Then run:

```sh
cargo test -p generate-reference-docs
```

Its tests read the names `read_kind`, `known_trigger` and `HitVarKey::from_name` match, and the
keys of `CONST_KEYS`, and fail when:

- a name the engine accepts has no section and isn't on its list;
- a name has a section and is still on its list;
- a section, or a list, names something the engine doesn't accept (a misspelling);
- a name is documented twice;
- a section's list items, summary, subsections or key table are missing or out of shape (the
  message gives the file and the line of the item the comment is on);
- a `[State]` or `[Statedef]` example, here or on a handwritten page, doesn't load.

A new controller or trigger needs its section, not a place on the list. To see the pages, run
`pnpm --dir docs dev` ([README.md](README.md)).
