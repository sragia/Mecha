# The text and the textures of a button

What a Button or CheckButton shows are ordinary regions. The client remembers which region has which place (text, normal, pushed, disabled, highlight, checked texture) apart from the fields of the Lua object. The sources are measurements in the Retail client by [wowless](https://github.com/wowless/wowless) (`addon/Wowless/test.lua`, "button text" and "button textures"), and the client 3.3.5 as rebuilt by [whoa](https://github.com/whoahq/whoa) (`src/ui/simple/CSimpleButton.cpp`, `CSimpleCheckbox.cpp`) for the rest, which is INFERRED for 12.2.

## What it must do

Places
- No setter makes a field or a name: after `SetText` there is no `button.Text`, after `SetNormalTexture` no `button.NormalTexture`. `GetParentKey` is nil. Only `name` and `parentKey` in the XML do that. The same holds for the bar of a StatusBar, the thumb of a Slider, the textures of a ColorSelect and the child of a ScrollFrame. A new Slider has no regions.
- A field with such a name means nothing to the button: `SetText` does not touch `button.Text`.
- MEASURED: a region that gets another parent loses its places, also if it comes back.

Text
- MEASURED: a new button has no FontString. `SetText` makes one, `SetFontString` takes one.
- An empty text makes none, and a font object alone neither.
- The FontString comes to the layer ARTWORK. Without a point it gets one in the middle of the button, or on the side that the normal font of the button is justified to.
- It has the font for the state of the button: disabled, else highlight while the mouse is on the button or its highlight is locked, else normal.

Textures
- MEASURED: a texture fills the button unless it has points, a file goes into the texture that is there already, and two textures can have had the same place.
- MEASURED: the texture of the present state shows, the ones of the other states are hidden.
- A state without a texture of its own keeps the one that shows, except for the normal state. So a button that has only a normal texture looks the same when it is pushed or disabled.
- The button shows and hides its textures only when the state or a texture changes. An addon can hide the one that shows.
- Normal, pushed and disabled texture are in the layer ARTWORK, the checked ones in OVERLAY, the highlight in HIGHLIGHT.
- A checked button that is disabled shows its disabled checked texture, or the checked one if there is none.

Highlight
- The layer HIGHLIGHT of a frame shows while the mouse is on the frame or its highlight is locked, but not on a disabled button. Pushing a button does not change that. It is drawn in its place among the other regions.
- A script gets the blend mode "ADD" or the one it gives to `SetHighlightTexture(texture, blendMode)`. A `<HighlightTexture>` without `alphaMode` blends like every texture.

UNKNOWN: whether a texture that is replaced by another one stays visible. Here it does.

## How it works

- `src/widget/native_regions.rs` keeps the places.
- `src/lua_api/frame/methods/button_anchor_hierarchy/state_textures.rs` gives textures their places and switches them.
- `src/lua_api/frame/methods/button_anchor_hierarchy/font_strings.rs` makes and places the text, `buttons.rs` selects its font.
- `src/loader/button.rs` applies the XML.
- `crates/sim-gui/src/iced_app/button_vis.rs` decides about the layer HIGHLIGHT.

## Tests asserting this spec

- `28-buttons.lua` in `tests/conformance/MechaConformance/tests` of the Mecha folder
- [button_state_textures.rs](../../tests/button_state_textures.rs), [methods_button.rs](../../tests/methods_button.rs), [methods_button_textures.rs](../../tests/methods_button_textures.rs)

Related: [the font of a button's text](button-active-font-state.md), [pushed buttons](mouse-buttons-and-wheel.md).
