# Dragging frames

Which frame hears of a drag with the mouse, and how `StartMoving` and `StartSizing` let a frame follow the pointer. Code: `src/lua_api/mouse_drag.rs`, `mouse_drag/movement.rs`, `frame/methods/misc/drag_input.rs`; the window calls it from `crates/sim-gui/src/iced_app/mouse.rs`, tests through `A_Admin.StartDrag`, `MovePointer`, `FinishDrag` and `DropOnWorld`.

## The drag

- [x] It starts five pixels from the press, on the frame that was pressed and only for a button of its `RegisterForDrag`. Parents hear nothing of it (INFERRED: `ScrollBoxDragBehavior` registers each child), unless the frame passes its clicks on.
- [x] `OnDragStart(button)`, then on release `OnDragStop()` and `OnReceiveDrag()` of the frame under the pointer. The dragged frame gets no `OnMouseUp` and no `OnClick` (`Blizzard_TimeManager.lua`: "OnMouseUp won't fire if OnDragStart fired after OnMouseDown").
- [x] `IsDragging` is true for the pressed frame, also while it moves another one: `EditModeSystemMixin:IsEditModeDragging` asks the selection, not the system. `InterceptStartDrag` hands the drag to a delegate, `AbortDrag` ends it.
- [x] MEASURED (`tests/conformance/client/12.2.0.71601-mousecard.txt`): the button is no longer pushed in when `OnDragStart` runs. Frames above that passed the press on get `OnMouseUp(button, false)` before `OnDragStop`. A disabled frame gets `OnDragStop` without `OnDragStart`.
- [x] Hiding the frame ends the drag without `OnDragStop`, and a pressed frame that is hidden gets no `OnMouseUp` (INFERRED from the notes in `FloatingChatFrame.xml` and `ScrollUtil.lua`).

## The frame that follows the pointer

- [x] It need not be the dragged one: title bars such as `PanelDragBarMixin` move their window.
- [x] `X:StartMoving(): Frame is not movable` is an error (wiki, `StartMoving`); so is `Frame is not resizable` (INFERRED).
- [x] One frame at a time (wiki, "Making draggable frames"). A second start is ignored while the first frame moves, and `StopMovingOrSizing` of another frame stops nothing (reconstruction of the client, `docs/wowdecomp-audit/additional-controls-text-and-tooltip.md`, F2).
- [x] It follows until `StopMovingOrSizing`, with or without a button, or until it or a parent is hidden (wiki). Then it hangs on the nearest point of the screen and counts as placed by the user.
- [x] No other frame gets `OnEnter` or `OnLeave` meanwhile, and no drag starts (INFERRED from the wiki: `OnMouseDown` that moves a frame and `OnDragStart` do not go together).

## The events of every press

- [x] `GLOBAL_MOUSE_DOWN(button)` and `GLOBAL_MOUSE_UP(button)` for every press and release, wherever the pointer is. MEASURED (`12.2.0.71601-probe9.json`, `click.order`): the event of the press comes before the scripts of the frame, that of the release after them. Blizzard's menus close on it.

Tests: `tests/conformance/MechaConformance/tests/20-dragging.lua`, `mouse_drag_scaled_tests.rs`, `mouse_tests.rs`.
