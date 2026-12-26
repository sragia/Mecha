# ScrollFrame

A ScrollFrame moves one frame, its scroll child, cuts off what does not fit, and says how far it can scroll. The sources are measurements in the Retail client by [wowless](https://github.com/wowless/wowless) (`addon/Wowless/uiobjects.lua`), the client 3.3.5 as rebuilt by [whoa](https://github.com/whoahq/whoa) (`src/ui/simple/CSimpleScrollFrame.cpp`), and Blizzard's own Lua of 12.2.

## What it must do

Scroll child
- `SetScrollChild` takes a frame. Nil, no argument and the name of a frame are errors. MEASURED.
- The child gets the ScrollFrame as its parent, and one point instead of its own ones: its `TOPLEFT` at the `TOPLEFT` of the ScrollFrame. Its size stays. MEASURED. `<ScrollChild>` in XML does the same after the `<Anchors>` of the child.
- The child before it has no parent any more.

Offsets
- `SetHorizontalScroll(x)` and `SetVerticalScroll(y)` replace the points of the child again: `TOPLEFT` at `TOPLEFT` with `-x, y`, in the units of the child. So the content really is at another place, for `GetTop()`, `GetPoint()`, the mouse, and whatever is anchored to it. That is what 3.3.5 does, and what Blizzard's `MapCanvas_ScrollContainerMixin.lua` needs, which reads `self.Child:GetLeft()` of a panned map.
- What is in the content but anchored to something outside of it stays where it is.
- The ScrollFrame takes every number, also beyond the range ([recorded in the client](../wow-client-diff/README.md#section-1-behavior-divergences)).
- `OnHorizontalScroll(offset)` and `OnVerticalScroll(offset)` run at once, after the change. The same offset again does nothing.

Range
- `GetHorizontalScrollRange()` and `GetVerticalScrollRange()` say how much of the content does not fit, in the units of the ScrollFrame.
- The content is the scroll child, even a hidden one, and then every shown region and every shown frame in it. A ScrollFrame in the content counts without its own scroll child.
- `UpdateScrollChildRect()` measures at once, also a hidden ScrollFrame. `ItemTextFrame.lua` and `CampaignOverview.lua` of Blizzard read the range on the next line.
- Without that call, the client measures once per frame, after the `OnUpdate` scripts and the animations, and only if something has changed: the scroll child, the size of the ScrollFrame or of a frame in the content, a region in it, what of it shows, or the parent of a frame. A change concerns the nearest ScrollFrame only. A hidden one waits until it shows.
- `OnScrollRangeChanged(x, y)` runs when the range has changed by 0.001 or more.
- A ScrollFrame without a scroll child or without a point keeps its range.

Secrets
- After an offset that is a secret for an addon, the place of the child is a secret as well.

## How it works

- `src/lua_api/frame/methods/widget_scroll.rs` gives the child its parent and its place.
- `src/lua_api/frame/methods/widgets/slider.rs` has the Lua methods for the child and the offsets.
- `src/widget/registry/scroll_content.rs` notes what has changed, and finds the ScrollFrame around it.
- `src/lua_api/frame/methods/widgets/scroll_range.rs` measures, once per frame or on request.
- `src/lua_api/frame/methods/misc/bounds.rs` is the size of the content.

Drawing and the mouse need no rule of their own, except that they cut off the content at the edges of the ScrollFrame.

## Tests asserting this spec

- `27-scroll-frames.lua` in `tests/conformance/MechaConformance/tests` of the Mecha folder
- [scroll_range_update_pass.rs](../../tests/scroll_range_update_pass.rs), [scroll_widgets.rs](../../tests/scroll_widgets.rs)
- `render_hit_grid_tests.rs` in `crates/sim-gui/src/iced_app`
