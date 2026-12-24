local _, ns = ...
MechaFailingButton = CreateFrame("Button", "MechaFailingButton", UIParent, "SecureActionButtonTemplate")

function ns.Outer()
	return ns.Inner()
end

function ns.Inner()
	local missing
	return missing.field
end

function ns.Forbidden()
	TargetUnit("player")
end
