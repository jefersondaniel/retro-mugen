# Bundled fonts

These draw a TrueType font whose file the content doesn't have, by the name
the content asks for. The table is in
`src/images/font_substitutes.rs`.

- `LiberationSans-Regular.ttf`: Liberation Sans 2.1.5, from
  <https://github.com/liberationfonts/liberation-fonts>, under the SIL Open Font
  License 1.1 (`LiberationSans-LICENSE.txt`). It stands in for `arial.ttf`, whose
  letters it matches in width, and for any name the table doesn't know.
- `BIZUDGothic-Regular-1.050.ttf`: BIZ UDGothic Regular 1.050 by Morisawa, from
  <https://github.com/google/fonts/tree/main/ofl/bizudgothic>, under the SIL Open
  Font License 1.1 (`BIZUDGothic-LICENSE.txt`). SHA-256
  `709fcd41e3209fb765da750472f55ccdf925653e9fa7e1eb007cb65c8f749c75`. It stands
  in for `msgothic.ttc`, and draws the Japanese characters of text written with
  any other TrueType font that lacks them. Native builds compile it in; the web
  build fetches it from `pkg/fonts/` only when a screen needs it, so players who
  never see Japanese text don't download it. The version in its name keeps a
  browser from pairing a cached older face with newer code.
