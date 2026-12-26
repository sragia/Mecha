# SimpleHTML

A page is made of FontStrings and Textures, which are regions of the frame: [the page of a SimpleHTML frame](../../specs/simple-html.md) has the rules and their sources. So there is no drawing, hit testing or measuring for this widget alone. Until December 2026 the frame drew its page itself, from blocks in `simple_html/document.rs` and `layout.rs`, and `GetRegions` had nothing.

`Frame.simple_html` (`SimpleHtmlData`) knows the regions of the page, the hyperlink format and whether the frame is as high as its page. The Fonts of the four types are Lua objects in the registry table `__simple_html_fonts`.

## See Also

- [[widget-system]] — frames and regions
- [[adventure-guide-simplehtml-markup]] — how texts with links came to the adventure guide
