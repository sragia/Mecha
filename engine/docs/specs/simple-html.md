# The page of a SimpleHTML frame

`SetText` of a SimpleHTML frame turns the source of a page into FontStrings and Textures, which are ordinary regions of the frame. Drawing, wrapping, links and secret texts are theirs; the frame itself draws nothing. Sources:

- REGIONS: the regions of a page in the Retail client 12.1.5, listed by an addon in [Total-RP-3 issue 1458](https://github.com/Total-RP/Total-RP-3/issues/1458).
- OLD CLIENT: 3.3.5 as rebuilt by [whoa](https://github.com/whoahq/whoa) (`src/ui/simple/CSimpleHTML.cpp`) and by [benilla-wotlk](https://github.com/Onixaz/benilla-wotlk), INFERRED for 12.2 where nothing newer contradicts it.
- PICTURE: Blizzard's [picture of the recruit a friend tab](https://news.blizzard.com/en-us/article/23127426/recruit-a-friend-is-now-live) in 8.2.5.
- ADDONS: what addons do about the frame, in DBM-GUI, Total RP 3, Lorekeeper, TomCats and MarkdownNotepad.
- The documentation of 12.2 (`SimpleHTMLAPIDocumentation.lua`) and the [wiki](https://warcraft.wiki.gg/wiki/UIOBJECT_SimpleHTML).

## What it must do

The source
- A page is well-formed XML with a `<body>` in a `<html>`; names count in any case. Everything else, and every source with `ignoreMarkup`, is one text of the type P that shows as it is. OLD CLIENT, wiki.
- The body has `<p>`, `<h1>`, `<h2>`, `<h3>`, `<br/>` and `<img>`. Other elements are left out with their content, and so is text outside of an element. OLD CLIENT, wiki.
- In a text, `<br/>` is `|n` and `<a href="…">` becomes a link in the hyperlink format of the frame, where the first `%s` is the address and the second one the text. White space becomes one space, and none at the ends of a line. OLD CLIENT.
- All 44 pages in the texts of 12.2 and 115 of 120 book pages of 3.3.5 are well-formed. The reader was compared with expat on them and on 24,000 damaged copies.

The regions
- They have no name, stand in the order of the source and in the layer ARTWORK 0. Texts are as wide as the frame, an empty one is 1 high and one with a line break two lines. REGIONS.
- A text hangs from the lower left corner of the text before it, below the spacing of that one's font. The first text is at the top left corner of the frame, also after a picture. OLD CLIENT.
- A picture hangs from the text before it, at the left, middle or right end. One at the left or right side leaves the next text beside it, all others move it down by their height. With `align` top, middle or bottom it takes the space, but does not show. Without `width` and `height` it has the size of its file. OLD CLIENT.
- A `<br/>` between two texts is a text of its own, with one line break. OLD CLIENT.

Fonts
- Each of the four types P, H1, H2 and H3 has a Font of its own, which starts without a file. The methods with a `textType` are those of this Font, and a change reaches the texts that show. ADDONS.
- A heading whose type has no file takes the Font of P. OLD CLIENT. Without a font nothing shows until it gets one (wiki).
- A text without `align` stands where its font puts it: PICTURE shows a centered text, and only the font of it is centered. The old client put it on the left. An `align` of the text stays when the font changes.
- `<FontString>` and `<FontStringHeader1>` to `3` in the XML set these Fonts and are no regions. The attribute `font` sets all four. OLD CLIENT.

Size
- The texts take the width that the frame has at `SetText`. A new width does nothing to them until the text is set again. ADDONS. INFERRED: a width that comes from two points counts too.
- `GetContentHeight` is the lowest end of a text or picture. INFERRED.
- With `resizeToFitContents` in the XML the frame is as high as its page, and a new width breaks the lines again. INFERRED from Blizzard's uses, for example `AccountSaveFrame.Text` and the options of the player choice.
- `GetTextData` lists the texts without the pictures: `text`, `type`, `align`. INFERRED from `CreditsFrame` and `NarrationHTMLMixin`, which go through all of them.

Not done: the attribute `file` of the element, which loads the page from a file. Nothing of Blizzard's uses it.

## How it works

- `src/lua_api/simple_html/markup.rs` reads the source.
- `src/lua_api/frame/methods/widgets/simple_html.rs` has the methods, `simple_html/page.rs` makes the regions, `simple_html/fonts.rs` has the Fonts.
- `src/widget/registry/spare_regions.rs`: a new page uses the regions of the old one again, because the ids of widgets are never reused otherwise.
- `src/loader/simple_html.rs` applies the XML.

## Tests asserting this spec

- `29-simple-html.lua` in `tests/conformance/MechaConformance/tests` of the Mecha folder
- `markup_tests.rs` next to the reader, [simple_html.rs](../../tests/simple_html.rs)
- `mouse_link_tests.rs` in `sim-gui`: the links of a page with the mouse
- [behavior_update_sizing.rs](../../tests/blizzard_ui/blizzard_accountsaveui/behavior_update_sizing.rs): a page that sizes its frame
