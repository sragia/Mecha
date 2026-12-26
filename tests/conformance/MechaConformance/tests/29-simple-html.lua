-- The page of a SimpleHTML frame, which is made of texts and pictures that are regions of the frame.
local C = MechaConformance
-- The client of 3.3.5: github.com/whoahq/whoa, src/ui/simple/CSimpleHTML.cpp, and github.com/Onixaz/benilla-wotlk
local OLD_CLIENT = "client:3.3.5, whoa CSimpleHTML::"
local LIVE = "client:12.1.5, the regions of a page in github.com/Total-RP/Total-RP-3 issue 1458"
local DOC = "doc:SimpleHTMLAPIDocumentation.lua "
local WIKI = "wiki:UIOBJECT_SimpleHTML"
local PICTURE = '<img src="Interface\\Icons\\INV_Misc_QuestionMark" width="40" height="30" align="%s"/>'
local LONG = "<p>" .. ("some words "):rep(20) .. "</p>"

local function body(content)
	return "<html><body>" .. (content or "") .. "</body></html>"
end
-- A frame whose font puts the texts on the left, like the fonts of most pages.
local function page(content)
	local html = CreateFrame("SimpleHTML", nil, UIParent)
	html:SetSize(300, 200)
	html:SetPoint("TOP")
	html:SetFontObject("P", "GameFontNormal")
	html:SetJustifyH("P", "LEFT")
	html:SetText(body(content))
	return html
end
-- The kind, the side and the text of all texts of the page.
local function read(html)
	local all = {}
	for i, node in ipairs(html:GetTextData()) do
		all[i] = strjoin("/", node.type, node.align, node.text)
	end
	return table.concat(all, "; ")
end
-- "TOPLEFT BOTTOMLEFT 0 -6": how a region hangs on another one.
local function place(region, other)
	C.eq(region:GetNumPoints(), 1, "points")
	local point, to, toPoint, x, y = region:GetPoint(1)
	C.eq(to, other, "the region that it hangs on")
	return strjoin(" ", point, toPoint, Round(x), Round(y))
end
local function size(region)
	return Round(region:GetWidth()) .. " " .. Round(region:GetHeight())
end

C.documented("html.regions", LIVE, function()
	local html = page("<p></p>" .. PICTURE:format("left") .. "<p><br/></p>" .. PICTURE:format("left") .. "<p></p>")
	local all = {}
	for i, region in ipairs({ html:GetRegions() }) do
		C.eq(region:GetParent(), html, "the parent")
		C.eq(region:GetName(), nil, "the name")
		all[i] = strjoin(" ", region:GetObjectType(), size(region), region:GetDrawLayer())
	end
	local text, picture = "FontString 300 1 ARTWORK 0", "Texture 40 30 ARTWORK 0"
	C.eq(table.concat(all, ", "), table.concat({ text, picture, "FontString 300 24 ARTWORK 0", picture, text }, ", "), "the regions")
end)

C.inferred("html.texts", OLD_CLIENT .. "AddText", function()
	local html = page("<h1>One</h1><p>Two</p><br/><h3>Three</h3>")
	local one, two, gap, three = html:GetRegions()
	C.eq(place(one, html), "TOPLEFT TOPLEFT 0 0", "the first text")
	C.eq(place(two, one), "TOPLEFT BOTTOMLEFT 0 0", "the next one")
	C.eq(gap:GetText(), "\n", "a line break between two texts")
	C.eq(place(three, gap), "TOPLEFT BOTTOMLEFT 0 0", "the text after it")
	html:SetSpacing("P", 6)
	html:SetText(body("<p>One</p><p>Two</p>"))
	one, two = html:GetRegions()
	C.eq(place(two, one), "TOPLEFT BOTTOMLEFT 0 -6", "the spacing of the font is below each text")
end)

C.inferred("html.pictures", OLD_CLIENT .. "ParseIMG", function()
	local html = page("<p>One</p>" .. PICTURE:format("left") .. "<p>Two</p>" .. PICTURE:format("center") .. "<p>Three</p>" .. PICTURE:format("right") .. "<p>Four</p>" .. PICTURE:format("") .. "<p>Five</p>")
	local one, left, two, center, three, right, four, plain, five = html:GetRegions()
	C.eq(left:GetTexture(), 134400, "the file")
	C.eq(place(left, one), "TOPLEFT BOTTOMLEFT 0 0", "left")
	C.eq(place(two, one), "TOPLEFT BOTTOMLEFT 0 0", "a text beside it")
	C.eq(place(center, two), "TOP BOTTOM 0 0", "center")
	C.eq(place(three, two), "TOPLEFT BOTTOMLEFT 0 -30", "a text below it")
	C.eq(place(right, three), "TOPRIGHT BOTTOMRIGHT 0 0", "right")
	C.eq(place(four, three), "TOPLEFT BOTTOMLEFT 0 0", "a text beside that")
	C.eq(place(plain, four), "TOPLEFT BOTTOMLEFT 0 0", "without a side")
	C.eq(place(five, four), "TOPLEFT BOTTOMLEFT 0 -30", "a text below that")
	html:SetText(body(PICTURE:format("center") .. "<p>One</p>"))
	C.eq(place(select(2, html:GetRegions()), html), "TOPLEFT TOPLEFT 0 0", "the first text is at the top, also after a picture")
end)

C.inferred("html.picture-size", OLD_CLIENT .. "ParseIMG", function()
	local html = page('<p>One</p><img src="Interface\\Icons\\INV_Misc_QuestionMark"/><p>Two</p>')
	Mecha.AdvanceTime(0.2)
	local one, picture, two = html:GetRegions()
	C.eq(size(picture), "64 64", "the size of the file")
	C.eq(place(two, one), "TOPLEFT BOTTOMLEFT 0 -64", "the text below it")
end)

C.inferred("html.height", DOC .. "GetContentHeight", function()
	local html = page("<p>One</p>" .. PICTURE:format("center") .. "<p>Two</p>")
	C.eq(Round(html:GetContentHeight()), 54, "two lines and a picture")
	html:SetText(body("<p>One</p>" .. PICTURE:format("left") .. "<p>Two</p>"))
	C.eq(Round(html:GetContentHeight()), 42, "a picture beside the last line")
	C.eq(html:GetHeight(), 200, "the frame keeps its height")
	html:SetText("")
	C.eq(html:GetContentHeight(), 0, "nothing")
end)

C.inferred("html.text-data", DOC .. "GetTextData", function()
	local html = page('<h1 align="center">Title</h1><p>One &amp; two<br/>three</p><br/><H2 ALIGN="RIGHT">Four</H2>' .. PICTURE:format("left"))
	C.eq(read(html), "H1/CENTER/Title; P/LEFT/One & two|nthree; P/LEFT/\n; H2/RIGHT/Four", "the texts")
end)

C.documented("html.markup", WIKI, function()
	local html = page()
	local function text(source, ignoreMarkup)
		html:SetText(source, ignoreMarkup)
		return read(html)
	end
	C.eq(text("<HTML><BODY><P>One</P></BODY></HTML>"), "P/LEFT/One", "tags in capitals")
	C.eq(text(body("lost<b>lost</b><p>One <i>lost</i>two</p><div><p>lost</p></div>")), "P/LEFT/One two", "unknown tags")
	C.eq(text(body("<p>\n  One\n\ttwo <br/> three </p>")), "P/LEFT/One two|nthree", "white space")
	C.eq(text(body('<p><img src="x"/>One</p><a href="x">lost</a>')), "P/LEFT/One", "a picture in a text and a link outside of one")
	C.eq(text("One  <b>two</b>"), "P/LEFT/One  <b>two</b>", "a text that is no page")
	C.eq(text("<html><body><p>One</body></html>"), "P/LEFT/<html><body><p>One</body></html>", "a page with a mistake")
	C.eq(text(body("<p>One</p>"), true), "P/LEFT/<html><body><p>One</p></body></html>", "a page that is to stay as it is")
end)

C.documented("html.links", WIKI, function()
	local LINK = '<p>One <a href="item:6948">link</a></p>'
	local html = page(LINK)
	C.eq(read(html), "P/LEFT/One |Hitem:6948|hlink|h", "the usual format")
	html:SetHyperlinkFormat("|cffff0000|H%s|h[%s]|h|r")
	C.eq(read(html), "P/LEFT/One |Hitem:6948|hlink|h", "another format does not change the page")
	html:SetText(body(LINK .. '<p><a>no address</a><a href="item:6948"></a></p>'))
	C.eq(read(html), "P/LEFT/One |cffff0000|Hitem:6948|h[link]|h|r; P/LEFT/", "but the next one")
	local on, clicked
	html:SetScript("OnHyperlinkEnter", function(_, link, _, region)
		on = link .. " " .. tostring(region == html:GetRegions())
	end)
	html:SetScript("OnHyperlinkClick", function(_, link, _, mouse)
		clicked = link .. " " .. mouse
	end)
	Mecha.HoverLink(html, "item:6948")
	Mecha.ClickLink(html, "item:6948")
	C.eq(on, "item:6948 true", "the mouse is on it")
	C.eq(clicked, "item:6948 LeftButton", "a click on it")
end)

C.inferred("html.fonts", "addon:github.com/keyboardturner/Lorekeeper changes fonts and colors after SetText", function()
	local html = page('<h1>Title</h1><p>One</p><p align="center">Two</p>')
	local title, one, two = html:GetRegions()
	local function height(text)
		return Round((select(2, text:GetFont())))
	end
	C.eq(height(title), 12, "a heading without a font of its own")
	html:SetTextColor("P", 1, 0, 0)
	C.eq(strjoin(" ", one:GetTextColor()), "1 0 0 1", "a color")
	html:SetJustifyH("P", "RIGHT")
	C.eq(one:GetJustifyH() .. " " .. two:GetJustifyH(), "RIGHT CENTER", "a side, but not for a text with its own")
	html:SetFontObject("H1", "GameFontNormalLarge")
	html:SetText(body("<h1>Title</h1><p>One</p>"))
	title, one = html:GetRegions()
	C.eq(height(title) .. " " .. height(one), "16 12", "a heading with a font")
	html:SetFont("P", "Fonts\\FRIZQT__.TTF", 20, "")
	C.eq(height(one), 20, "a font")
	C.eq(Round(html:GetContentHeight()), 36, "the height of the page with it")
end)

C.inferred("html.no-font", WIKI, function()
	local html = CreateFrame("SimpleHTML", nil, UIParent)
	html:SetSize(300, 200)
	html:SetPoint("TOP")
	html:SetText(body("<h1>Title</h1><p>One</p>"))
	C.eq(html:GetContentHeight(), 0, "nothing shows without a font")
	html:SetFontObject("P", "GameFontNormal")
	local title, one = html:GetRegions()
	C.eq(title:GetText() .. " " .. one:GetText(), "Title One", "the texts with a font")
	C.eq(Round(html:GetContentHeight()), 24, "their height")
end)

C.documented("html.text-type", DOC, function()
	local html = page()
	C.raises(function() html:SetFont("Fonts\\FRIZQT__.TTF", 12, "") end, "a font without the kind of text")
	C.raises(function() html:SetFontObject("GameFontNormal") end, "a Font without the kind of text")
	C.raises(function() html:SetTextColor(1, 0, 0) end, "a color without the kind of text")
	C.raises(function() html:SetText() end, "no text")
	C.eq(html.GetText, nil, "GetText")
end)

C.inferred("html.width", "addon:DBM-GUI, Total RP 3 and Lorekeeper set the text again after a new width", function()
	local html = page(LONG)
	local height = html:GetContentHeight()
	html:SetWidth(150)
	C.eq(Round(html:GetRegions():GetWidth()), 300, "the text keeps its width")
	C.eq(html:GetContentHeight(), height, "and its lines")
	html:SetText(body(LONG))
	C.eq(Round(html:GetRegions():GetWidth()), 150, "until it is set again")
	C.eq(html:GetContentHeight() > height * 1.5, true, "with more lines")
	html:ClearAllPoints()
	html:SetPoint("TOPLEFT", UIParent, "TOP", -100, 0)
	html:SetPoint("TOPRIGHT", UIParent, "TOP", 100, 0)
	html:SetText(body(LONG))
	C.eq(Round(html:GetRegions():GetWidth()), 200, "a width between two points")
end)

C.documented("html.xml", "lua:Blizzard_RecruitAFriend/RecruitAFriendFrame.xml NoRecruitsDesc", function()
	for _, html in ipairs({ MechaConfPage, CreateFrame("SimpleHTML", nil, UIParent, "MechaConfPageTemplate") }) do
		C.eq(html:GetNumRegions(), 0, "its FontStrings are fonts and no regions")
		html:SetText(body('<h1>Title</h1><p>One <a href="x">link</a></p>'))
		local title, one = html:GetRegions()
		C.eq(strjoin(" ", Round((select(2, title:GetFont()))), title:GetTextColor()), "16 0 1 0 1", "the heading")
		C.eq(one:GetJustifyH() .. " " .. one:GetText(), "LEFT One |Hx|h[link]|h", "the paragraph")
		C.eq(place(one, title), "TOPLEFT BOTTOMLEFT 0 0", "below the heading")
	end
end)

C.inferred("html.fit", "lua:Blizzard_PlayerChoice/Blizzard_PlayerChoiceOptionBase.xml resizeToFitContents", function()
	local html = CreateFrame("SimpleHTML", nil, UIParent, "MechaConfPageTemplate")
	html:SetPoint("TOP")
	html:SetText(body(LONG))
	local height = html:GetHeight()
	C.eq(Round(height), Round(html:GetContentHeight()), "as high as its page")
	html:SetWidth(150)
	C.eq(html:GetHeight() > height * 1.5, true, "higher with half the width")
	C.eq(Round(html:GetHeight()), Round(html:GetContentHeight()), "as high as the page then")
end)

C.done()
