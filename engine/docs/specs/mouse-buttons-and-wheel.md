# Mouse buttons and wheel

What the buttons besides the left one do, and the wheel. Code: `crates/sim-gui/src/iced_app/mouse_buttons.rs`, `mouse_world.rs`, `src/lua_api/key_dispatch/routing.rs`, `src/lua_api/frame/methods/button_anchor_hierarchy/pushed.rs`. The left button and drags in general: `frame-dragging.md`.

## Buttons

- [x] `RightButton`, `MiddleButton`, `Button4` and `Button5` go to the frame under the pointer like the left button: `OnMouseDown`, `OnMouseUp`, then `OnClick` or `OnDoubleClick` for the clicks that it is registered for. The order is the same for every button (whoa, `CSimpleButton::OnLayerMouseDown` and `OnLayerMouseUp`).
- [x] MEASURED (`tests/conformance/client/12.2.0.71601-mousecard.txt`): a disabled button hears `OnMouseDown` and `OnMouseUp`, but no click. The click scripts get two arguments, button and `down`.
- [x] MEASURED: a release inside the rectangle of the pressed frame clicks it, also when another frame lies on top there. `OnMouseUp` says `true` for that.
- [x] MEASURED: the frame level decides who is hit, also between a parent and its child: a parent with the higher level gets the press.
- [x] MEASURED: `OnEditFocusGained` and `OnEditFocusLost` get `true` for a click.
- [x] Any click changes a `CheckButton` before its scripts run (whoa, `CSimpleCheckbox::OnClick`), except for the action buttons of the action bar, which show their own state.
- [x] Each can drag a frame that has it in `RegisterForDrag`. One drag at a time.
- [x] Where no frame takes the mouse, the scripts of `WorldFrame` run, then the key binding of the button: `BUTTON1` to `BUTTON5`, with the modifiers that are held, such as `SHIFT-BUTTON4`. A binding that `OnMouseDown` of the world sets runs with that same press (addons for fishing).
- [x] The release runs the binding that the press ran, wherever the pointer is then.
- [x] The default keys are those of the client: `MOVEANDSTEER` for the middle button, `TOGGLEAUTORUN` for the first side button, `CAMERAORSELECTORMOVE` and `TURNORACTION` for the left and the right one.
- [ ] In a window with the simulator's own controls the middle button opens the inspector. A bare window (`WOW_SIM_BARE_WINDOW=1`) does not have it.

## Pushed in

- [x] Every mouse button that is held on an enabled `Button` pushes it in, also one that it takes no clicks of. `GetButtonState()` is `PUSHED` from after the scripts of the press to after the click (whoa, as above). Blizzard's chat and model buttons repeat while that is so.
- [x] It stays pushed while the pointer is elsewhere. Leaving the window lets it go (simulator: the release may never arrive).
- [x] `SetButtonState(state, true)` locks the state: the mouse and keys do not change it, hiding does not either. The next `SetButtonState`, `Enable` or `Disable` ends the lock.
- [x] Hiding a pushed button that is not locked lets it go (whoa, `CSimpleButton::OnLayerHide`).
- [ ] A release does not click a button that a script has set to `NORMAL` meanwhile (whoa, 3.3.5). Not taken over: nothing shows that 12.2 still does it.

## Wheel

- [x] `OnMouseWheel(delta)` with 1 up and -1 down, once for each step: Blizzard's handlers go one full step for each call, whatever `delta` is.
- [x] The frame under the pointer that takes the wheel gets it, or its nearest parent. Without one, the binding of `MOUSEWHEELUP` or `MOUSEWHEELDOWN` runs, which moves the camera.
- [x] A trackpad scrolls by pixels: 40 points are one step (chosen by feel). What is left of a step counts for the next one in the same direction.
- [x] macOS accelerates the lines of a wheel, so there one event is one step.

## Keys of the mouse in tests

- [x] `Mecha.PressKey("BUTTON4")` and `Mecha.PressKey("MOUSEWHEELUP")` run the binding. Edit boxes and frames that listen to the keyboard hear nothing of it: Blizzard's `KeybindListener` turns the wheel into a key by itself.
- [x] `Mecha.Scroll(frame, steps)` turns the wheel over a frame.
- [x] `Mecha.Click(frame, button)` clicks for the press, the release or both, as `RegisterForClicks` says, and is an error for a button that the frame does not take.

Tests: `tests/conformance/MechaConformance/tests/22-wheel-and-mouse-keys.lua`, `mouse_button_tests.rs`, `mouse_wheel_tests.rs`.
