# The mouse on the world

What the window does where no frame takes the mouse. Code: `crates/sim-gui/src/iced_app/mouse_world.rs`, `src/c_api/cursor_world.rs`. Evidence is Blizzard's own interface code and popular addons; what is not visible there is marked INFERRED.

## What it must do

- [x] A point is the world when no frame that takes the mouse is there and no nameplate. A frame counts even without a script for the mouse.
- [x] `GetMouseFoci()` names `WorldFrame` there, which addons compare with. It is not a frame of the hit test: it has no `OnEnter` or `OnLeave` (INFERRED).
- [x] `WorldFrame` hears `OnMouseDown(button)` and, for a button that went down there, `OnMouseUp(button, upInside)`.

## Dropping what the cursor holds

- [x] Only the end of a drag gives a frame `OnReceiveDrag` ([frame dragging](frame-dragging.md)). A click with something held is a click like any other: `SECURE_ACTIONS.target` and `ActionBarActionButtonMixin:OnClick` look at the cursor themselves, and AceGUI and LibActionButton handle both.
- [x] A drag that ends on the world, or a left click on it, empties the cursor. A frame without `OnReceiveDrag` keeps it full.
- [x] An item of the bags or of the equipment stays on the cursor and sends `DELETE_ITEM_CONFIRM(name, quality, bonding, questWarn)`. `DeleteCursorItem` destroys it, any other answer clears the cursor.
- [x] `UseAction` of a click places what the cursor holds instead of using the action. A key press uses it.
- [x] A right click empties the cursor and does nothing else.

Tests: `mouse_world_tests.rs`, `mouse_nameplate_tests.rs`.
