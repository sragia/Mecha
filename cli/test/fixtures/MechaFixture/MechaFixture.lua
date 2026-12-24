local name, ns = ...
MechaFixtureDB = MechaFixtureDB or { logins = 0 }

local panel = CreateFrame("Frame", "MechaFixturePanel", UIParent)
panel:SetSize(200, 100)
panel:SetPoint("CENTER", 0, 150)
panel.colour = panel:CreateTexture(nil, "BACKGROUND")
panel.colour:SetAllPoints()
panel.colour:SetColorTexture(1, 0, 0)
panel.icon = panel:CreateTexture(nil, "ARTWORK")
panel.icon:SetSize(50, 50)
panel.icon:SetPoint("LEFT", 10, 0)
panel.icon:SetTexture("Interface\\AddOns\\MechaFixture\\Art\\icon.png")
panel:RegisterEvent("PLAYER_LOGIN")
panel:SetScript("OnEvent", function()
	MechaFixtureDB.logins = MechaFixtureDB.logins + 1
	ns.loggedIn = true
end)

function ns.Add(a, b)
	return a + b
end

function ns.Explode()
	local missing
	return missing.field
end
