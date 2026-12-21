# Test content

Content made for this repository to test what stock M.U.G.E.N content does
not exercise. It contains no M.U.G.E.N content: copy (or link) its `data/`
folders into a M.U.G.E.N content folder, next to the stock `data/` files they
draw with.

| Folder | Tests | Uses from the content folder |
|---|---|---|
| `data/retro-mugen-animated/` | A title screen with animated backgrounds (`type = anim`): per-frame blending, flips, loop start, offset and blend interpolation, sine motion, position links, tiling with spacing, and a front layer clipped to a window | `data/system.sff`, `data/system.snd`, `font/jg.fnt` (found through the motif's fallback folders) |

To run a motif, set `motif = data/retro-mugen-animated/system.def` in
`data/mugen.cfg`.
