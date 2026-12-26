# The regions of an EditBox

What an EditBox shows are ordinary regions, as in the client: addons find them with `GetRegions()`, color them, hide them or move them. The rules are those of the client 3.3.5 as rebuilt by [whoa](https://github.com/whoahq/whoa) (`src/ui/simple/CSimpleEditBox.cpp`), unless marked otherwise. INFERRED: 12.2 still has them; that the FontString is the first region is seen in addons of later versions (`editbox:GetRegions():SetNonSpaceWrap(false)`).

## What it must do

Regions, in this order and before those of the XML
- A FontString (ARTWORK) for the text, three hidden textures (ARTWORK) for the selection in the color 0x60, 0x60, 0x60, and a hidden white texture (OVERLAY) for the cursor. None of them has a name or a key: `box.Text` is nil.
- `SetHighlightColor` and `<HighlightColor>` change the color of the three textures.

Text
- The FontString starts at the text insets, and is as wide as the box without them. In a box with one line it is as high as well, and its text stands in the middle. It gets this place again when the size or the insets of the box change, so an addon may move it.
- A box with several lines is as high as its text and its insets, one line at least, whatever height an addon gives it. Its text wraps.
- A box with one line shows the letters that have room, and moves on only as far as the cursor needs. A new text starts at its first letter again. INFERRED: no room stays empty behind the last letter.
- A password shows a star for every byte.
- Colors of the text show, links in the color around them. DEVIATION: icons do not show.

Selection and cursor
- One texture covers a selection within a line. Over several lines, the first one reaches from the start to the right edge, the second one covers the lines between, the third one the rest.
- The cursor is 4 units wide and as high as a line. It shows with the focus and blinks every half second (`SetBlinkSpeed`); it shows again as soon as it moves.
- `OnCursorChanged(x, y, width, height)` counts from the upper left corner of the text. The `x` of a centered text counts from the middle. INFERRED: that of a text on the right counts from the right edge.

Update
- Before every frame, before a key that needs the lines, and after a call of the host: text, selection, cursor, `OnCursorChanged`, and `OnTextChanged(userInput)` at last. Only a visible box has updates.
- `SetCursorPosition` runs `OnCursorChanged` even if the cursor stays. A change of the selection alone does not.
- What `OnTextChanged` changes comes with the next update.

Keys and mouse
- INFERRED: Home and End go to the ends of the line, with Ctrl to those of the text; Up and Down go to the nearest letter of the next line.
- An EditBox takes the mouse unless `EnableMouse(false)` switches it off.
- A press of any button, after `OnMouseDown`, puts the cursor to the letter under the pointer, ends the selection and gives the box the focus. `OnEditFocusLost` of the old box comes first. A disabled box does not take the focus.
- Until the button goes up, the text between the pressed letter and the one under the pointer is selected. INFERRED: only another letter changes the selection, so that what `OnEditFocusGained` selects stays when the mouse keeps still.
- A press elsewhere does nothing by itself. Blizzard's own Lua takes the focus away on Retail (`ClearCurrentKeyboardFocus` in Blizzard_Game): with the left button, without Shift, Ctrl or Alt, and unless the box has the sticky focus. INFERRED: older clients do it without Lua.

XML
- Every `<FontString>` of the templates and of the box itself sets the font of the box: a Font object, or file, height, outline, color, shadow, spacing and justification. Its `bytes` is the limit of `SetMaxBytes`.
- `font` names a Font object. A missing one is no error.

## How it works

- `src/widget/editbox.rs` creates the regions, keeps what they show (`EditBoxPresentation`) and gives them their places.
- `src/render/editbox_layout.rs` breaks a text into lines and finds the letters in them, with the same shaping that draws it.
- `src/lua_api/editbox_update.rs` is the update.
- `src/widget/editbox_places.rs` finds the place for the cursor, for keys and for the mouse.
- `src/lua_api/edit_box_mouse.rs` is a press, the pointer while the button is down, and the release. The window and `A_Admin.PressEditBox` both use it.
- `src/loader/editbox_font.rs` applies the `<FontString>` elements.

## Tests asserting this spec

- `25-edit-boxes.lua` and `26-edit-box-regions-and-mouse.lua` in `tests/conformance/MechaConformance/tests` of the Mecha folder
- [editbox_cursor_layout.rs](../../tests/editbox_cursor_layout.rs), [mail_multiline_scroll_range.rs](../../tests/mail_multiline_scroll_range.rs)
