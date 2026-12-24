# Real client reference screenshots

Taken in the real 12.2.0.71601 PTR client on 24 December 2026, as the target for Mecha's rendering.

- macOS, Metal, full screen, 3024x1964 physical pixels. ExalityUI from the working copy; its General page shows UI scale 0.64
  (rounded for display), which is the client's automatic scale here as Use UI Scale is off; options window scale 1, replacement font DMSans.
- The originals in this folder are untouched macOS screenshots, tagged Display P3. Do not compare their raw values with Mecha.
- `srgb/` holds the same images converted with ColorSync (`sips -m "sRGB Profile.icc"`). Compare with these. Evidence that this
  gives the client's own values: the pure yellow power bar reads 198,198,64 in the original and 198,198,2 after conversion.
  Allow about 2 levels of rounding error from the conversion.

| File | Shows |
| --- | --- |
| `exui-options-general.png` | Options window: sliders, buttons, toggles, checkboxes, dropdowns, translucent panels |
| `exui-options-general-button-hover.png` | The same page, with the mouse over "Revert to Blizzard UI" |
| `exui-setup.png` | Setup window over bags and objective tracker |
| `world-hud.png` | Unit frames, action bars, minimap, chat, micro menu |
| `blizzard-modern-target.png` | Without ExalityUI: Edit Mode preset Modern, enemy target, tooltip, nameplate, cooldown viewers |
| `blizzard-modern-character-bags.png` | The same, with the character window and separate bags open |
| `blizzard-modern-graphics-options.png` | The same, with the graphics options open: UI scale off, Notch Mode "Shift UI Down", render scale 50% (world only) |

`render-card.png` is the test card of `tools/RenderCard`, for `node tools/render-card.mjs compare` (give it the original, not the `srgb/` copy).

The 3D world is behind everything, so compare opaque interface pixels, or shapes and text; translucent areas differ by background.
The images contain Blizzard artwork and a character name. Check that before publishing this folder.

Sampled sRGB values (x, y in the original pixels):

| Element | Where | Value |
| --- | --- | --- |
| Section line | exui-options-general 1200,449 | 255,68,0, one pixel high |
| Player health bar, left | world-hud 770,1270 | 0,208,124 |
| Player health bar, top to bottom | world-hud 1000,1262 to 1322 | 2,187,111 to 0,159,95 |
| Target power bar, top to bottom | world-hud 2100,1314 to 1326 | 198,198,2 to 164,164,0 |
| Button border / fill | exui-options-general 1500,469 / 1500,471 | 53,46,43 / 10,8,8 |
| Hovered button, top to bottom | button-hover 1700,730 to 772 | 201,43,69 to 220,46,76 |
| Bar border | world-hud 769,1270 | 0,0,0, one pixel wide |
