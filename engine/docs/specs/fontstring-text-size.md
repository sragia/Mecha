# FontString text size

How wide and high a FontString's text is, and when it ends with "...". Drawing and measuring use the same lines.

Sources: `[wiki]` warcraft.wiki.gg, `GetStringWidth` and `GetStringHeight`. `[3.3.5]` the code of the old client, whoa `CSimpleFontString::GetDisplayText`. `[UI]` Blizzard's own Lua code, which works only with this rule. The rules of the old client were not measured in the current one.

## What it must do

A FontString without a width of its own:

- [x] `[3.3.5]` Is measured whole. Its height and `SetMaxLines` count only in what is drawn.
- [x] `[UI]` Two points on opposite sides wrap the text like a width, but do not shorten what `GetStringHeight` tells. The spell book limits that height to `GetLineHeight() * GetMaxLines()` itself (`Blizzard_SpellBookItem.lua`, `TrimTextSpace`).

A FontString with a width of its own:

- [x] `[3.3.5]` The line limit decides how many lines there are. Only without a limit, the height does; one line always has room.
- [x] `[3.3.5]` Letters are dropped from the end until the rest and "..." fit. A space before the dots stays.

The functions:

| Function | Shortened | Wrapped |
| --- | --- | --- |
| `GetStringWidth` `[wiki]` | yes | no |
| `GetWrappedWidth` `[wiki]` | yes | yes |
| `GetUnboundedStringWidth` `[wiki]` | no | no |
| `GetStringHeight` `[wiki]` | yes | yes |
| `GetNumLines` `[UI]` `WhoFrameEditBoxMixin` | no | yes |

- [x] `IsTruncated` tells whether the text is drawn with "..." in the rectangle that the FontString has now.
- [x] `SetMaxLines` and `SetWordWrap` leave a height that was used already, until the text or the width changes. See [setter effects](rectangle-geometry-queries.md#fontstring-setter-effects-item-47).
- [x] INFERRED: texts with `|T` or `|A` pictures follow the same rules. A picture is never cut in two.

## How it works

- `src/render/widget_text.rs`: `TextRoom`, what limits a text.
- `src/render/glyph/text_emit.rs`, `inline_emit.rs`: the lines that are drawn, without and with pictures.
- `src/render/glyph/shown.rs`: the size of these lines.
- `src/lua_api/frame/methods/text_attribute_event/text/measure.rs`: the functions, and the size that a FontString takes over.

## Tests asserting this spec

- `tests/conformance/MechaConformance/tests/30-text-size.lua` in the Mecha folder.
- `src/render/glyph/inline_emit.rs`: lines with pictures.

## Unknown

- Whether a width set alone, with an automatic height, shortens `GetStringWidth`.
- What `GetNumLines` tells with a line limit.
- Whether a shadow makes the text wider.
- Where the client breaks a line without word wrap.
- Indented word wrap is stored, but not drawn.
