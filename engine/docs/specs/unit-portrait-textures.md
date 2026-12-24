# Unit portrait textures

Portrait setters apply art for a unit identity or a creature display ID. See [Lua API](../lua-api.md) for the simulator boundary.

## What it must do

- [ ] **INFERRED:** Retail and Forever use the supplied texture for the resolved unit GUID. A portrait refresh must replace the previous image when that observation changes.
- [ ] **INFERRED:** `SetPortraitTextureFromCreatureDisplayID` uses supplied art for the display ID, independently of unit identity. An unobserved display uses the existing question-mark art. The caller still controls whether to flip the texture.
- [ ] **INFERRED:** Without supplied unit art, a player shows a class icon and everything else a question mark. These are simulator placeholders for the client's picture of the 3D head, which Mecha does not render. The picture is a texture of its own (`MechaPortrait/<round|square>/<class>`), so coordinates 0 to 1 cover one icon and crops and masks work as on any texture. It is round, or square when `disableMasking` is true.
- [ ] VERIFIED (pinned source): a setter keeps the texture coordinates that are already set. Retail `PaperDollFrameConstants.lua` crops the pet tab in `OnLoad` and calls `SetPortraitTexture` on later events, and `MainMenuBarMicroButtons.xml` crops the character button; neither sets the crop again. As with `SetTexture`, coordinates that came from an atlas are dropped (`UnitFramePortrait_Update` relies on it).

## How it works

- [Lua API](../lua-api.md)

## Implementation inventory

- `src/texture/portrait.rs` makes the placeholder pictures from the `classicon-*` atlases.
- `src/lua_api/globals/real/portraits.rs` resolves the unit observation and updates the texture through the existing texture API.

## Tests asserting this spec

- `tests/workaround_consumer_models.rs`: the original Character micro button refreshes two supplied images on `UNIT_PORTRAIT_UPDATE`.
- The same test file checks two supplied creature display portraits through Retail's original Stable slot.

- `tests/client_facts_12_2.rs`: a new portrait keeps the crop.
- `src/texture/portrait.rs`: one cell of a sheet, and the round cut.

## Known gaps (current cycle)

- [ ] **UNKNOWN:** The native mask's exact edge, what `GetTexture` returns for a portrait, unresolved-unit or unobserved-display behavior, and portrait rendering for secret identities.

## Out of scope

- Generating 3D portrait images. The simulator consumes supplied texture file IDs.

**VERIFIED (pinned source):** Retail `Blizzard_MicroMenu_Mainline.toc:10` and Forever `Blizzard_MicroMenu.toc:6` select `Mainline/MainMenuBarMicroButtons.lua`. `CharacterMicroButtonMixin.OnEvent` calls `SetPortraitTexture` there (Retail 553–562; Forever 609–618). `UnitDocumentation.lua` declares the setter (Retail 563–572; Forever 572–581).

**VERIFIED (pinned source):** Retail `Blizzard_StableUI.toc:2–5` selects `Blizzard_StableUI.lua`; `StableActivePetButtonTemplateMixin.SetPet` at lines 600–610 sends `petData.displayID` to the helper at lines 84–87, which sets the portrait before flipping its coordinates. `UnitDocumentation.lua` declares the creature setter (Retail 575–583; Forever 584–592).
