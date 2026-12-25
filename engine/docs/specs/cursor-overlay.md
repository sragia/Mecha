# Cursor overlay

- Talent cursor payloads render the ability icon before the pointer in the topmost GUI overlay.
- Tooltip queries and cursor icons share `src/c_api/talent_spell.rs` lookup, preventing divergent interpretation.
- Talent IDs may identify nodes, entries or definitions. Nodes use their selected entry, or their first entry when unselected. Definitions prefer visible, override, then base spell IDs; unresolved IDs emit no ability icon.
- Existing action, spell and pet-action icons remain unchanged. On 12.2 items, macros, coins, equipment sets, currencies and battle pets show their icon too (`held_icon`, `src/c_api/cursor_world.rs`); a held item of an unknown icon shows the question mark.
- The pointer over a held icon is `Interface\Cursor\Item`, a small gold corner. With nothing held it is what `SetCursor` asked for (`pointer_texture`, `real/cursor_presentation.rs`): `BUY_CURSOR` is `Interface\Cursor\Buy`, `X_ERROR_CURSOR` its grey `UnableX`, a texture path is that texture, and any other name the plain hand. `ResetCursor` takes it back, and over the world a request has no effect.
- Live IPC screenshots append the same overlay after UI quads. When canvas mouse position is absent, the simulator mouse position still renders the cursor for host-driven input.
- `cursor_overlay_uses_sim_mouse_position_when_app_position_is_empty` and `cursor_overlay_is_last_in_screenshot_batch` cover host-driven positioning and final screenshot geometry/order. Standalone screenshots without cursor state are unchanged.

Regression: `iced_app::render::tests::cursor_talent_icon_renders_in_overlay` observes icon and pointer texture requests for talent definition 137759. Before the port, only the pointer was emitted.
