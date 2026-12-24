# FontString font inheritance

A FontString keeps the properties that a script set on it when its linked Font changes.

## What it must do

- [x] VERIFIED (Retail 70688, Forever 70707): each setter makes its own property explicit: `SetFont`, `SetJustifyH`, `SetJustifyV`, `SetTextColor`, `SetSpacing`, `SetIndentedWordWrap`. `SetShadowColor` and `SetShadowOffset` share one property group.
- [x] VERIFIED: `SetFontObject(font)` and later changes of that Font update only properties that are not explicit.
- [x] VERIFIED: `SetFontObject(nil)` removes the link and keeps values and explicit properties. `GetFontObject` then returns nil.
- [ ] VERIFIED: `SetIndentedWordWrap` converts its argument. INFERRED: the conversion follows Lua, so nil and `false` disable it and other values enable it. UNKNOWN: the result for `0`.
- [x] Measured (probe6) for the font and text colour, INFERRED for the other properties: a Font with a source (`SetFontObject`, XML `inherits`) follows it live in the same way, for every property it does not set itself. From XML, the font file, height and flags count separately. `CopyFontObject` sets every property and makes no link.
- [x] An EditBox follows its font object too (measured, probe6), as do message frames (INFERRED).
- [ ] INFERRED: justification, height and colour from XML are explicit. No test covers this rule.

## How it works

- `src/widget/font_properties.rs` — the set of property groups.
- `src/lua_api/frame/methods/button_anchor_hierarchy/font_strings.rs` — links, unlinks and applies Font values.
- `src/lua_api/globals/font_strings_collection/fonts.rs` — the Font setters.
- `src/lua_api/globals/font_strings_collection/fonts/inheritance.rs` — links Fonts to their source and passes changes to the Fonts and FontStrings that follow.

## Tests asserting this spec

- `tests/fontstring_font_inheritance.rs`
- `crates/sim-gui/src/iced_app/issue89_render_tests.rs` — right-aligned pixels after `SetFontObject`.

## Out of scope

- UNKNOWN: whether `SetFontHeight` and `SetTextHeight` make the font explicit natively. In the simulator they do not, so a new Font replaces the height.
- UNKNOWN: the native alternate renderer path of a non-nil `SetFontObject`.
- `SimpleHTML` and buttons do not follow later changes of their Font in the simulator. Not measured.
