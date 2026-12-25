# Click binding dispatch

A key bound to the action `CLICK <button>:<mouseButton>` clicks the button with that global name. `SetBinding`, `SetOverrideBinding`, `SetBindingClick` and `SetOverrideBindingClick` make this action. The action format is VERIFIED by `Blizzard_ActionBar/Shared/ActionButton.lua:489`.

## What it must do

Clean-room answers 125 and 127 (Retail 70688, Mists 70631) VERIFY the edge, missing-button, colon, default-button, hidden and disabled rules. The other rules are **INFERRED**.

- [ ] The optional mouse button of both `SetBindingClick` functions defaults to `LeftButton`.
- [ ] Key down and key up click the button only when `RegisterForClicks` includes that edge, for any mouse button. Without a registration the button clicks on release. The mouse, unlike a binding, also needs the registered mouse button.
- [ ] `PreClick`, `OnClick` and `PostClick` receive the button, the mouse button and `down`; a `CheckButton` toggles. `SecureActionButton_OnClick` (`SecureTemplates.lua:805`) selects the edge it acts on.
- [ ] A hidden button clicks. A disabled button does not click or toggle. Direct `CheckButton:Click()` differs: it toggles a disabled CheckButton and runs no `OnClick`.
- [ ] The release clicks the target of the press, also when the binding changed while the key was held.
- [ ] A focused EditBox that accepts the key keeps it from the binding.
- [ ] An operating-system repeat of a held key runs no binding, normal or `CLICK` (INFERRED, clean-room answer 127). Scripts, text input and cursor movement still repeat. The GUI reads the repeat flag of the key event.
- [ ] A click binding that names no existing button, or has no `:`, is accepted and does nothing, and no lower binding is tried. A frame that is not a Button or CheckButton counts as no button (INFERRED).
- [ ] The frames that listen to the keyboard get a key before the bindings, and one that takes it keeps it from them (INFERRED: `KeybindListener` in `Blizzard_Keybindings.lua` runs the SCREENSHOT binding itself, and `BaseHouseEditorModeMixin:BaseOnKeyDown` says that its result blocks bindings).

## Tests asserting this spec

- [click_binding_dispatch.rs](../../tests/click_binding_dispatch.rs)

## Implementation inventory

- `src/lua_api/key_dispatch/routing.rs`: who gets a key: the focused edit box, the frames that listen, the bindings.
- `src/lua_api/globals/keybindings/press.rs`: what a bound key does at its press and its release, with the click.
- `src/widget/click_registration.rs`: the registered edges, shared with the mouse.
