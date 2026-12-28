# SimpleHTML

A page is made of FontStrings and Textures, which are regions of the frame: [the page of a SimpleHTML frame](../../specs/simple-html.md) has the rules and their sources. So there is no drawing, hit testing or measuring for this widget alone. Until December 2026 the frame drew its page itself, from blocks in `simple_html/document.rs` and `layout.rs`, and `GetRegions` had nothing.

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
`Frame.simple_html` (`SimpleHtmlData`) knows the regions of the page, the hyperlink format and whether the frame is as high as its page. The Fonts of the four types are Lua objects in the registry table `__simple_html_fonts`.
=======
## Content

`Frame.text` retains source text; `text_stripped` supplies the existing flattened projection. Optional `Frame.simple_html` stores `SimpleHtmlData` styles and hyperlink options; the former separate `SimState.simple_htmls` map is removed.

`simple_html/document.rs` produces ordered p/h1/h2/h3 blocks and anchor byte ranges. `simple_html/layout.rs` shapes them with the configured font/width/spacing, returning block positions, content height and per-glyph link regions. Content-height queries, `simple_html_render.rs` and `hyperlink_input.rs` share that layout rather than reconstructing independent wrapping.

Direct XML FontString/header declarations configure roles, not child FontString widgets. Loader role application uses the actual resolved frame global name; an invented `__frame_ID` alias is not available at that phase.

Left-button release dispatches `OnHyperlinkClick(self,target,label,"LeftButton")` only when down/up share a current link region and hyperlinks are enabled. Normal mouse hit eligibility still applies: every ancestor needs layout anchors. Direct quad emission alone does not establish pointer eligibility. Disabled/replaced content cannot supply stale link regions.

## Sources

- [State/styles](../../../src/lua_api/simple_html.rs), [shared layout](../../../src/lua_api/simple_html/layout.rs), [XML roles](../../../src/loader/simple_html.rs)
- [Original-consumer tests](../../../src/iced_app/simple_html_tests.rs)
- [Bounded proof and remaining gates](../../baselines/approved-batch-2026-10-16.md)
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151

## See Also

- [[widget-system]] — frames and regions
- [[adventure-guide-simplehtml-markup]] — how texts with links came to the adventure guide
