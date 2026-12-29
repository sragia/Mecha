-- What a <Color> element in XML means when it leaves something out.
local C = MechaConformance
local SCHEMA = "ui:Blizzard_SharedXML/UI.xsd ColorType"

local function colour(red, green, blue, alpha)
	return ("%.2f %.2f %.2f %.2f"):format(red, green, blue, alpha)
end

C.documented("xml-colour.defaults-are-black-and-opaque", SCHEMA .. " default=\"0.0\"", function()
	local set = MechaConfColors
	C.eq(colour(set.OnlyAlpha:GetTextColor()), "0.00 0.00 0.00 0.50", "a text with an alpha alone")
	C.eq(colour(set.Picture:GetVertexColor()), "0.00 0.00 1.00 1.00", "a texture with a blue alone")
	C.eq(colour(set.Shadow:GetShadowColor()), "1.00 0.00 0.00 1.00", "a shadow with a red alone")
end)

C.documented("xml-colour.of-a-template", SCHEMA .. " default=\"0.0\"", function()
	local text = MechaConfColors:CreateFontString(nil, "ARTWORK", "MechaConfColorTemplate")
	C.eq(colour(text:GetTextColor()), "0.00 1.00 0.00 1.00", "the text")
end)

-- wow-ui-sim asked clients of 12.1.5 and Mists: the loader looks a name up in the client's own table of colours, not in Lua.
local ANSWER = "client:clean-room answer 173, engine/docs/specs/xml-colors.md"
C.documented("xml-colour.names-a-colour-of-the-client", ANSWER, function()
	C.eq(colour(MechaConfColors.Named:GetTextColor()), "0.00 0.75 0.95 1.00", "the text")
end)

C.documented("xml-colour.does-not-see-a-global-of-an-addon", ANSWER, function()
	C.eq(type(MechaConfColor), "table", "the global")
	C.eq(colour(MechaConfColors.OwnGlobal:GetTextColor()), "0.00 0.00 0.00 1.00", "the text")
end)

-- Blizzard writes <Color color="BLACK_FONT_COLOR" a=".5"/> for a see-through black.
C.documented("xml-colour.own-alpha-with-a-name", "ui:Blizzard_Soulbinds/Blizzard_SoulbindsNode.xml:60", function()
	C.eq(colour(MechaConfColors.NamedAlpha:GetTextColor()), "0.00 0.75 0.95 0.50", "the text")
	C.eq(colour(MechaConfColors.PictureAlpha:GetVertexColor()), "0.00 0.75 0.95 0.50", "the texture")
end)

-- COLOR_BLACK is the word "Black". Blizzard's housing window names it for a black background, and opens.
C.inferred("xml-colour.a-name-that-is-no-colour", "ui:Blizzard_HousingDashboard/Blizzard_HousingShowcase.xml:179", function()
	C.eq(COLOR_BLACK, "Black", "the global")
	C.eq(colour(MechaConfColors.Unknown:GetTextColor()), "0.00 0.00 0.00 1.00", "the text")
	C.eq(type(MechaConfColors.Plain), "table", "a texture with such a name exists")
end)

C.done()
