# Typing, selecting and pasting in an EditBox

The rules are those of the client 3.3.5 as rebuilt by [whoa](https://github.com/whoahq/whoa) (`src/ui/simple/CSimpleEditBox.cpp`, `src/gx/font/GxuFont.cpp`), unless marked otherwise. INFERRED: 12.2 still has them.

## What it must do

Text and cursor
- `SetText` with another text puts the cursor at its end, clears the selection and shows the start of the text again. The same text only clears the selection.
- `SetCursorPosition` does not touch the selection.
- A new edit box is `LEFT` and `MIDDLE`, and a font object changes neither. `SetMultiLine(true)` sets `TOP`, `SetMultiLine(false)` sets `MIDDLE`.

Steps of the cursor (`GetNumToLen`)
- A color code, a named color and an icon belong to the letter after them, `|r` to the letter before it. `||` and `|n` are one step.
- A link is one step, with the color around it. Nothing can be typed inside of a link, and deleting a part of one deletes all of it.
- A code that is not complete is plain text: fewer than eight digits after `|c`, a link without data or label, an icon without its end.

Keys
- An arrow left or right moves one step from the cursor and clears the selection, also when something was selected. With Shift it selects, with Ctrl it goes to the next word. INFERRED: letters, digits and `_` make up words, a link is one.
- Backspace and Delete delete the selection, else one step, with Ctrl one word.
- INFERRED: Home and End go to the ends of the line, with Ctrl to those of the text.
- INFERRED: Up and Down go to the nearest letter of the next line in a box with several lines, and select with Shift.
- Up and Down bring back the lines of `AddHistoryLine` in a box with one line. `SetHistoryLines` gives the number of lines, which is 0 for a new box.
- INFERRED: Ctrl or Cmd with A, C, X and V, Ctrl-Insert, Shift-Insert, Shift-Delete.

Typing (`Insert`)
- The selection goes first, then the letter goes in. In a numeric box, another letter than a digit only deletes the selection. INFERRED: the full numeric range has `-` and `.` as well.
- `OnChar` runs for every letter, then `OnSpacePressed` for a space. A bar goes in as `||`, a tab as four spaces, Enter in a box with several lines as a line break; `OnChar` gets what went in.
- The limits cut off the end of the text after that, so `OnChar` also gets the letters that do not fit: import windows of addons collect a long text this way. `SetMaxLetters` counts letters that show, all letters after `SetCountInvisibleLetters(true)`. `SetMaxBytes` counts the zero at the end of the text (`bytes - 1` in `LoadXML`).
- INFERRED: with `SetReadOnly(true)` keys move, select and copy, but change nothing.

Clipboard
- INFERRED: copying gives the text as it shows, without its codes. A password is not copied.
- Pasting types letter by letter. Line breaks only go into a box with several lines, other control characters nowhere. DEVIATION: from 1,000 letters on, the text goes in at once and `OnChar` runs after that.
- `CopyToClipboard` returns the length, INFERRED in bytes.
- The window shares the clipboard of the system. Without a window, or with a hidden one, the clipboard is the client's own: `A_Admin.SetClipboard`, `A_Admin.GetClipboard`.

## How it works

- `crates/sim-render/src/escapes.rs` recognizes the codes of a text, `cursor_stops.rs` lists the places for the cursor.
- `src/widget/editbox_editing.rs` changes text, cursor and selection of a frame and applies the limits.
- `src/lua_api/key_dispatch/edit_box.rs` maps keys to these changes and runs the scripts, `edit_box/clipboard.rs` pastes.
- `crates/sim-gui/src/iced_app/system_clipboard.rs` reads the system's clipboard before a key that pastes, and writes to it what the client copied.

## Tests asserting this spec

- `tests/conformance/MechaConformance/tests/25-edit-boxes.lua` in the Mecha folder
- [key_dispatch.rs](../../tests/key_dispatch.rs), [editbox_stub_family.rs](../../tests/editbox_stub_family.rs), [editbox_highlight_endpoints.rs](../../tests/editbox_highlight_endpoints.rs), [copy_to_clipboard.rs](../../tests/copy_to_clipboard.rs)
