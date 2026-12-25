# Anchor families

What the 12.2 client allows an anchor to connect, and what an addon may measure. Shared by `SetPoint`, `SetAllPoints` and the ends of lines.

## What it must do

- [x] A target that is left out is the parent, or the screen for a region without a parent. An explicit `nil` is the screen. `GetPoint` returns `nil` for it. Offsets count only as a pair.
- [x] Regions that anchors connect form a family. A family hangs on the screen in one place only: at `UIParent`, at `WorldFrame`, at a nameplate, or at a region that is anchored to the screen itself, such as a window after a drag.
- [x] An anchor that would tie two such families together raises `Action[SetPoint] failed because[SetPoint would result in anchor family connection]: attempted from: <name or type>:<method>.` with file and line, and changes nothing. The point that the call replaces does not count; `SetAllPoints` replaces all of them.
- [x] A region without points that others hang on belongs to their family.
- [x] The client itself places nameplates whatever hangs on them, and the anchors of XML files are not checked.
- [x] `IsAnchoringRestricted` is true for a nameplate and for all whose anchors lead to one. The parents do not matter.
- [x] For addon code `GetPoint`, `GetPointByName`, `GetRect`, `GetScaledRect`, `GetBoundsRect`, `GetLeft`, `GetRight`, `GetTop`, `GetBottom`, `GetCenter` and `IsMouseOver` of such a region raise `<label>(): Action[FrameMeasurement] failed because[Can't measure restricted regions]: attempted from: <label>().` and the name of the addon. The size and the number of points can be read.
- [x] A moved or resized window keeps one point: the one that is nearest to the same point of the screen, anchored to the screen.

## Evidence

- The wiki on `SetPoint` (section "Anchor families"), `IsAnchoringRestricted`, `StartMoving` and `StopMovingOrSizing`.
- `Blizzard_CatalogShop.lua`: `SetPoint("CENTER", nil, "CENTER", 0, 20)` is "Intentionally not anchored to the top-level parent".
- About sixty error reports of 2021 to December 2026 quote the texts, for example ItemRack-SoD 6, conUI 20, EllesmereUI 2945 and oUF 755 on GitHub.
- INFERRED: `GetBoundsRect` and `GetPointByName` follow `GetRect` and `GetPoint`; a line with one end at a nameplate is refused like a point.

## Tests asserting this spec

- `tests/conformance/MechaConformance/tests/18-anchors.lua` in the Mecha folder, run as addon code.
- `tests/methods_anchor.rs`, `tests/screen_clamp_q3.rs`, `src/loader/tests/frame_state.rs`.

Related: [protected recipients](protected-anchor-targets.md), [offsets](protected-anchor-offsets.md).
