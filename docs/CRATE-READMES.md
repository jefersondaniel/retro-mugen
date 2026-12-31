# Writing crate READMEs

A developer should be able to open `crates/<package>/` on GitHub, decide whether the crate fits their project, and get one result. Assume they know Rust. Explain what a sprite bank, a trigger, or a fight tick is when they first need it.

Answer these questions in order:

1. What can I make, read, or run with this crate?
2. Can I use it in my application? What do I have to supply?
3. What do I add to `Cargo.toml`, or what do I need to run the program?
4. What is the smallest useful thing I can do? How do I know it worked?
5. What changes when I use this in a real game or on another platform?
6. Where do I go for the full Rust API, the M.U.G.E.N format, or the next crate?

The README teaches the first use. Rustdoc describes the public API. The documentation site explains what to put in a game’s files. Link to the page that answers the next question. [Site writing rules](WRITING.md)

## Headings and order

Use these headings exactly. Pick one setup heading. Omit optional sections when the example already answers their question.

| Heading | When | What belongs there |
|---|---|---|
| `# <package>` | Always | The `name` from `Cargo.toml`, with its original spelling. Follow it with the opening below. |
| `## Add the crate` | Rust library used as a dependency | The dependency snippet. Include any other crate that the example imports directly. |
| `## Run from the checkout` | Program, service or repository tool | The working directory, target, tools, features and input needed for the first command. For a package with both targets, choose the reader’s usual entry point. |
| `## First example` | Always | One task, its complete input or prerequisites, the code or command, and a result the reader can check. |
| `## Using it in a host` | When the caller owns part of the work | Who supplies files, time, input or services. What to keep after loading, what to do each tick or frame, and what to do with the result. |
| `## Limits` | When a limit changes the reader’s choice or result | Give the specific unsupported input, platform requirement or observable failure. Put a prerequisite that blocks the first example *before* the example as well. |
| `## Further reading` | Always | The Rust API or command reference, the relevant site page, and the workspace crate map. Add a sibling crate or a longer guide when it answers a distinct question. |

Aim for **150–350 words of prose**, plus the example. A small crate may need less. A service or host adapter may need about 500 words to get someone through setup. Let one useful example determine the length. Keep a long protocol description, operator’s manual or design explanation in a linked file when it serves a different visit. Preserve its facts, diagrams, source links and navigation when moving it.

### Opening lines

Use this form, with a blank line after the title:

```text
# <package>

`<package>` <present-tense verb> <specific input, action or result>.
Use it to <one task a developer can recognize>.

<Who supplies what, and what the crate gives back or requires.>
```

The first paragraph introduces the crate. The second gives the reader enough information to choose it. For `mugen-sprites`, say that the caller supplies the sprite file’s bytes and gets pixel data to draw. For `retro-mugen-engine-host`, name retro-game-engine in the opening. For a command, say what it reads or writes. A pure calculation may need only a sentence about its inputs.

Describe independence in terms a caller can act on. “Takes a `TextFile` from `mugen-text` and returns a stage definition” tells someone more than “standalone.” Name dependencies the caller must *use*. Leave the full dependency list in `Cargo.toml`.

### Dependency snippet

For an external Rust project, show the literal package name and repository URL. Use this exact form with the actual name substituted:

```toml
[dependencies]
mugen-expressions = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

If the reader already has a `[dependencies]` table, they add the entry to it. Use one entry per directly imported crate. Use the same Git URL for workspace siblings, and the manifest’s actual package name, rename and features for other dependencies. Cargo resolves the rest. Do not give a crates.io version, a docs.rs link for a workspace crate, or an external project a `workspace = true` entry.

Git is the default example. If working from a local clone is especially useful, give the layout first. For an application whose manifest sits beside a `retro-mugen/` checkout, the equivalent entry is:

```toml
[dependencies]
mugen-expressions = { path = "retro-mugen/crates/mugen-expressions" }
```

Put shared advice about selecting a release tag and keeping the application’s `Cargo.lock` in the crate map of [CONTRIBUTING.md](../CONTRIBUTING.md#explore-the-code). Only state an API stability guarantee if the project documents one.

## How the example changes by crate

| Kind | Lead with | First result |
|---|---|---|
| Foundation | The values, units or small operation the crate adds to Rust. | Convert a coordinate, read a key, repeat a seeded draw, or complete a file request. Check a value. |
| Format reader | The file extension, what a game keeps there, and whether the entry point takes bytes, text, a section or a cache. | Read the smallest meaningful input and inspect one field, image, sample or frame. Distinguish reading a reference from loading the file it names. |
| Running system | What is prepared once and what changes during play. Say who owns the clock and the state. | Give the system known input, advance it or evaluate it, and check the change. For a compiler or builder, inspect what it built and name the crate that runs it. |
| Online | The crate’s part in one match. Distinguish message types, match decisions, rollback, socket I/O and the lobby. | Prefer a message round trip or an in-memory exchange. For a transport, show where the host supplies time. Label any example that actually needs a service or peer. |
| Host adapter | The exact engine and the two interfaces it connects. | Follow one input, file request, sound or image across the boundary. Use a real host type or link to the caller that owns it. |
| Program or service | What to run, from which directory, with which input and target. | Show the report, generated file, local response, room code or screen. Say what the command writes and how it finishes. Give hardware-only steps their own prerequisites. |

Choose by the reader’s task. A crate that both reads animations and steps them can show one short action from text to frame. A service built as a Rust `cdylib` can teach its local HTTP interface. A game that runs without its host engine can still need a host to fetch files and draw.

## Writing and checking examples

1. **Start with a caller.** Read the manifest, crate root, implementation, and at least one test, example or program that uses the entry point. Check the import path, parameter order, return type, required trait imports, feature gates and target. A `pub` item inside a private module may be unreachable. A unit test using `super::*` can use things a downstream crate cannot.
2. **Give the input before the call.** Name the file and section or define the value in memory. Define each piece of state before the reader has to pass it. Use an ordinary successful case. For a changing system, show the initial state or first answer as well as the changed one.
3. **Keep the example copyable.** Aim for 8–25 lines of Rust for the main task. Include imports. Show `fn main() -> Result<…, …>` when using `?` in a program. An `expect` with a reason is fine for a fixed input whose validity the example establishes. Use the actual error type when it is simple. Show a required trait implementation even when it makes the example longer. Put supporting methods after the short path through `main`. GitHub displays rustdoc’s hidden `#` lines, so avoid relying on them.
4. **Make success observable.** Assert the returned value, show the field that changed, or name the exact output file or response field. A command that waits for a peer should say what appears *before* the wait. A second example earns its place by answering another question, such as how to handle a missing entry.
5. **Make the ordinary library example run offline after dependencies are available.** Prefer a short string, a small byte array, or a public writer. A repository fixture is suitable if the example identifies it, explains where to run, and needs only the checked-in files. A fixture using `env!("CARGO_MANIFEST_DIR")` in a crate doctest resolves from that crate’s manifest. Someone copying it into their own project must supply their own fixture path. The screenpack under `test-content/` can be parsed on its own. Showing the complete screen also needs the assets listed in [the test content guide](../test-content/README.md).
6. **Give Rust examples a test owner.** For a library with doctests enabled, one way to attach the README is this inner attribute at the crate root. It keeps the regular crate docs and requires no dummy type in `lib.rs`.

   ```rust
   #![cfg_attr(doctest, doc = include_str!("../README.md"))]
   ```

   Use a `rust` fence for a runnable example. Run `cargo test --locked -p <package> --doc` from the workspace root, with the advertised features if needed. Check that rustdoc found and ran the README block. A successful command with zero tests proves nothing about the example. A crate’s own doctest can also see dependencies that a downstream application did not declare. Check the shown manifest and imports together as an external consumer when adding a dependency or feature.

7. **Mark the check that is possible.** Use `rust,no_run` for real Rust that can compile but needs a host, device or running service to execute. State the missing runtime condition beside the fence. Reserve `ignore` for an exceptional block that rustdoc cannot compile, explain why, and point to the target-specific check. Use `sh`, `toml`, `text` or `ini` for those languages. For a binary or Worker, check the actual command, response or generated file through its normal entry point. A shell fence does not become a test when rustdoc includes it. Record any check that could not run and why.

## Writing choices

| Rule | No | Yes |
|---|---|---|
| Start with a task and an object. | “This crate provides sprite functionality.” | “Read an SFF sprite bank and decode the picture your screen needs.” |
| Introduce a format where it is used. | “Pass the AIR to the runtime.” | “An `.air` file lists animation actions. Read the text, then choose an action by number.” |
| Give the work a subject. | “Assets are resolved by the loading layer.” | “`FileCache` queues the request. Your host reads the file and returns a `FileAnswer`.” |
| Keep loading and ticking separate. | “Process the expression each frame.” | “Compile the expression when the character loads. Evaluate the same program on each fight tick.” |
| Distinguish absence from failure. | “The sound could not be loaded.” | “`SoundFile::sample` returns `None` for an absent sound number and `Some(Err(_))` when its WAV data cannot be decoded.” |
| Use full words in your own names. Keep actual API and file names exact. | “Store the bg def in `bg_def`.” | “Store the `BackgroundDefinition` in `background_definition`.” |
| State the integration work precisely. | “Godot-ready sprite support.” | “`Sprite::to_rgba` returns pixel bytes. A Godot extension would use those bytes to create a texture.” |
| Describe the result at the level the reader can check. | “The packer performs validation.” | “`check` prints the import report. `import` also writes the packed game and the report to the output folder.” |

Write short sentences in English. Use *you* for an action the reader takes and *your host* for code they must supply. Use *tick* for one simulation step and *frame* for a host update or presentation frame when the distinction matters. Define terms such as *screenpack* or *rollback* on first use. Keep protocol spellings and M.U.G.E.N keys exact in code.

Use relative links to files, folders and headings in this repository. For a library, link to `src/lib.rs` as the API entry point and give `cargo doc -p <package> --open` to open its rustdoc from the checkout. A GitHub source listing and rendered rustdoc are different destinations. Link directly to the relevant site page for file syntax, commands and support details. Use plain GitHub Markdown.

Use repository-relative sample paths. Leave out private information, dates, issue and commit references. Write a remote service address as `wss://example.org`. A local service example may use loopback. Link the repository’s MIT licence and third-party notices when discussing reuse. The notices credit Ikemen-GO for the parts of the game logic that follow it. Preserve more specific notices for assets a crate includes.

## Model README

Copy the shape of [mugen-expressions](../crates/mugen-expressions/README.md).

## Before finishing

- [ ] The opening names a task, an input or prerequisite, a result, and the caller’s share of the work.
- [ ] The setup works from the stated directory. Every directly imported crate and required feature appears in it.
- [ ] The first example uses the public entry point. All inputs exist, and the reader can check the result.
- [ ] The README doctest ran, or the command or target has an appropriate check. Any unverified step is identified.
- [ ] Links resolve from the crate folder. The README points to rustdoc or the command reference, the relevant site page, and the crate map.
- [ ] Existing material and incoming links still have a destination. Names, paths, service addresses and licence wording follow the repository rules.
