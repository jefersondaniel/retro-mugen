---
title: Credits and licences
description: Who made the engine, the demo's game and this site, and under which licences.
---

This page says who made each part of retro-mugen, of the demo and of this site, and under which
licence. The licence texts of the engine's and the site's parts are in
[`THIRD-PARTY-NOTICES.md`](https://github.com/jefersondaniel/retro-mugen/blob/main/THIRD-PARTY-NOTICES.md).
What is known of the demo's game is [below](#the-demos-game).

## The engine

retro-mugen is written by the retro-mugen contributors and is under the [MIT
licence](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/LICENSE).

| Part | Made by | Licence |
|---|---|---|
| retro-mugen | The retro-mugen contributors | MIT |
| [retro-game-engine](https://github.com/jefersondaniel/retro-game-engine), the host engine (the `rge-*` crates) | The retro-game-engine contributors | MIT or Apache-2.0 |
| Game logic that follows [Ikemen-GO](https://github.com/ikemen-engine/Ikemen-GO), written again in Rust | The Ikemen GO contributors | MIT |
| The Rust crates the programs use, about 480 of them | Their authors, crate by crate | Each crate's own, most of them MIT or Apache-2.0 |
| [pthread-embedded](https://github.com/vitasdk/pthread-embedded), a thread library, only in the PlayStation Vita app | Its authors | LGPL, version 2 or later. The text is in the app's `THIRD-PARTY-NOTICES.txt` |
| The dojo of the stage lesson, [`dojo.sff`](../examples/dojo.sff) | Made for retro-mugen | MIT |
| The two pictures in the game's own messages (a tapping finger, a controller) | Made for retro-mugen | MIT |

The notices file lists every crate with its licence and copyright, and holds each licence's text
once.

### Fonts in the game

When a game asks for a TrueType font it doesn't ship, the engine draws the text with a font of its
own. Both are under the SIL Open Font License 1.1, with their licences in
[`crates/retro-mugen-engine-host/fonts/`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-engine-host/fonts/README.md).

| Font | Stands in for | Made by | Licence |
|---|---|---|---|
| Liberation Sans 2.1.5 | `arial.ttf`, and any name the engine doesn't know | Google Corporation (digitized data), Red Hat | SIL Open Font License 1.1 |
| BIZ UDGothic 1.050 | `msgothic.ttc`, and Japanese letters another font lacks | Morisawa, The BIZ UDGothic Project Authors | SIL Open Font License 1.1 |

## The demo's game

The [demo](../demo/) runs the engine on
[godot-mugen-data](https://github.com/jefersondaniel/godot-mugen-data), at commit `0cc44f3`. It is
the base game of M.U.G.E.N 1.0 with the Kung Fu Man character, made by
[Elecbyte](https://www.elecbyte.com/) (© 2009 Elecbyte).

Only Kung Fu Man states a licence. Its `readme.txt` says it is under "the Creative Commons
Noncommercial License", without naming a version: you may use it and build on it for non-commercial
purposes, and attribution is optional. The other files state no licence.

| Content | Folder | Made by | Licence |
|---|---|---|---|
| Kung Fu Man | `chars/kfm/` | Elecbyte | Creative Commons Noncommercial (version not stated), attribution optional |
| Kung Fu Man, 720p version | `chars/kfm720/` | Elecbyte | Creative Commons Noncommercial (version not stated), attribution optional |
| Stage: Mountainside Temple | `stages/kfm.def` | Elecbyte | Licence not stated |
| Stages: Training Room and Training Room 720 | `stages/stage0.def`, `stages/stage0-720.def` | Elecbyte | Licence not stated |
| Screenpacks: MUGEN1 (the one the demo uses), Default, KFM and the large select screen | `data/mugen1/`, `data/`, `data/kfm/`, `data/big/` | Elecbyte | Licence not stated |
| Fight screen, common states and sounds | `data/` | Elecbyte | Licence not stated |
| Fonts | `font/` | Elecbyte | Licence not stated |

## This site

| Part | Used for | Made by | Licence |
|---|---|---|---|
| [Astro](https://astro.build/) | Building the pages | Fred K. Schott and the Astro contributors | MIT |
| [Starlight](https://starlight.astro.build/) | The site's layout and navigation | The Astro contributors | MIT |
| [Expressive Code](https://expressive-code.com/) | The code blocks | Tibor Schiemann | MIT |
| [Pagefind](https://pagefind.app/) | Search | Pagefind | MIT |

| Font | Used for | Made by | Licence |
|---|---|---|---|
| Chakra Petch, from the [Fontsource](https://fontsource.org/fonts/chakra-petch) package | Headings and buttons | The Chakra Petch Project Authors | SIL Open Font License 1.1 |
| Inter, from the [Fontsource](https://fontsource.org/fonts/inter) package | All other text | The Inter Project Authors | SIL Open Font License 1.1 |

The map behind the home page's title is drawn from [Natural
Earth](https://www.naturalearthdata.com/), which is in the public domain.

## Trademark

M.U.G.E.N is a trademark of Elecbyte. retro-mugen is an independent project.
