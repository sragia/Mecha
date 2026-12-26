-- Objects and lists that Blizzard's own windows need to open.
local C = MechaConformance
local DOC = "doc:"

C.documented("housing.catalog-switches", DOC .. "HousingCatalogSearcherAPIDocumentation.lua", function()
	local searcher = C_HousingCatalog.CreateCatalogSearcher()
	for _, name in ipairs({ "AllowedIndoors", "AllowedOutdoors", "BaseVariantOnly", "BuyFromUIOnly", "Collected",
		"CustomizableOnly", "FirstAcquisitionBonusOnly", "StoredOnly", "Uncollected" }) do
		local isActive = function() return searcher["Is" .. name .. "Active"](searcher) end
		searcher["Set" .. name](searcher, true)
		C.eq(isActive(), true, name .. " after Set")
		searcher["Toggle" .. name](searcher)
		C.eq(isActive(), false, name .. " after Toggle")
	end
end)

C.documented("housing.catalog-tags", DOC .. "HousingCatalogSearcherAPIDocumentation.lua SetAllInFilterTagGroup, ToggleFilterTag", function()
	local searcher = C_HousingCatalog.CreateCatalogSearcher()
	searcher:SetAllInFilterTagGroup(1, true)
	C.eq(searcher:GetFilterTagStatus(1, 7), true, "a tag of the group")
	searcher:ToggleFilterTag(1, 7)
	C.eq(searcher:GetFilterTagStatus(1, 7), false, "the tag after a toggle")
	C.eq(searcher:GetFilterTagStatus(1, 8), true, "another tag")
end)

-- Blizzard_EncounterJournal.lua hands the filter back to SetSlotFilter.
C.documented("journal.slot-filter-is-an-enum-value", DOC .. "EncounterJournalDocumentation.lua GetSlotFilter, SetSlotFilter", function()
	C.eq(C_EncounterJournal.GetSlotFilter(), Enum.ItemSlotFilterType.NoFilter, "at the start")
	C.allowed(function() C_EncounterJournal.SetSlotFilter(C_EncounterJournal.GetSlotFilter()) end, "SetSlotFilter")
end)

C.documented("scene.actors-are-no-child-frames", DOC .. "FrameAPIModelSceneFrameDocumentation.lua CreateActor", function()
	local scene = CreateFrame("ModelScene", nil, UIParent)
	local actor = scene:CreateActor()
	local child = CreateFrame("Frame", nil, scene)
	C.eq(scene:GetNumChildren(), 1, "child frames")
	C.eq(scene:GetChildren() == child, true, "the first child frame")
	C.eq(scene:GetNumActors(), 1, "actors")
	C.eq(scene:GetActorAtIndex(1) == actor, true, "the first actor")
end)

-- Speech -----------------------------------------------------------------------------------------

local PLAYBACK = DOC .. "VoiceChatDocumentation.lua SpeakText, VOICE_CHAT_TTS_PLAYBACK_STARTED, VOICE_CHAT_TTS_PLAYBACK_FINISHED"
local heard = {}
local listener = CreateFrame("Frame")
listener:RegisterEvent("VOICE_CHAT_TTS_PLAYBACK_STARTED")
listener:RegisterEvent("VOICE_CHAT_TTS_PLAYBACK_FINISHED")
listener:SetScript("OnEvent", function(_, event, id)
	heard.first = heard.first or id
	heard[#heard + 1] = (event:match("STARTED") and "+" or "-") .. (id - heard.first)
end)
local function speech(fn, seconds)
	heard = {}
	fn()
	Mecha.AdvanceTime(seconds or 6)
	return table.concat(heard, " ")
end

-- TextToSpeechFrame.lua takes the first voice if the chosen one is missing, and fails without any.
C.documented("speech.the-computer-has-voices", "ui:Blizzard_ChatFrame/Shared/TextToSpeechFrame.lua TextToSpeech_GetSelectedVoice", function()
	local voices = C_VoiceChat.GetTtsVoices()
	C.eq(#voices > 0, true, "there are voices")
	C.eq(type(voices[1].voiceID) .. type(voices[1].name), "numberstring", "a voice")
	C.eq(C_TTSSettings.GetVoiceOptionID(Enum.TtsVoiceType.Standard), voices[1].voiceID, "the voice of a new character")
end)

C.documented("speech.one-text-after-the-other", PLAYBACK, function()
	C.eq(speech(function()
		C_VoiceChat.SpeakText(0, "Move out of the fire", 0, 100)
		C_VoiceChat.SpeakText(0, "Interrupt", 0, 100, false)
	end), "+0 -0 +1 -1", "the events")
end)

C.inferred("speech.overlapping-texts", PLAYBACK .. " overlap", function()
	C.eq(speech(function()
		C_VoiceChat.SpeakText(0, "Move out of the fire, now", 0, 100, true)
		C_VoiceChat.SpeakText(0, "Kick", 0, 100, true)
	end), "+0 +1 -1 -0", "the events")
end)

C.documented("speech.a-faster-voice-is-done-sooner", DOC .. "VoiceChatDocumentation.lua SpeakText rate", function()
	local text = ("Move out of the fire. "):rep(4)
	C.eq(speech(function() C_VoiceChat.SpeakText(0, text, 10, 100) end, 3), "+0 -0", "fast")
	C.eq(speech(function() C_VoiceChat.SpeakText(0, text, 0, 100) end, 3), "+0", "normal, after the same time")
	C_VoiceChat.StopSpeakingText()
end)

C.documented("speech.stopping-is-silent", "ui:Blizzard_ChatFrame/Shared/TextToSpeechFrame.lua TextToSpeech_StopAll", function()
	C.eq(speech(function()
		C_VoiceChat.SpeakText(0, "Move out of the fire", 0, 100)
		C_VoiceChat.SpeakText(0, "Interrupt", 0, 100)
		Mecha.AdvanceTime(0.2)
		C_VoiceChat.StopSpeakingText()
	end), "+0", "the events")
end)

C.documented("speech.secret-text", DOC .. "VoiceChatDocumentation.lua SpeakText SecretArguments=AllowedWhenTainted", function()
	C.eq(speech(function() C_VoiceChat.SpeakText(0, Mecha.Secret("Boss ability"), 0, 100) end), "+0 -0", "the events")
	C.raises(function() C_VoiceChat.SpeakText(Mecha.Secret(0), "Boss ability", 0, 100) end, "a secret voice")
end)

C.documented("speech.a-number-is-spoken-as-text", DOC .. "VoiceChatDocumentation.lua SpeakText text=cstring", function()
	C.eq(speech(function() C_VoiceChat.SpeakText(0, 321, 0, 100) end), "+0 -0", "the events")
end)

C.documented("names.parent", "client:wowless, Wowless/uiobjects.lua", function()
	local parent = CreateFrame("Frame", "MechaConfNameParent")
	local function name(given, of)
		return CreateFrame("Frame", given, of):GetName()
	end
	C.eq(name("$pArEnTOne", parent), "MechaConfNameParentOne", "upper and lower case")
	C.eq(name("$parentTwo", CreateFrame("Frame", nil, parent)), "MechaConfNameParentTwo", "a nameless parent")
	C.eq(name("$parentMechaConf$parentCow"), "TopMechaConf$parentCow", "no parent, and only at the start")
end)

C.inferred("names.uiparent", "client:wowless, Wowless/uiobjects.lua", function()
	local nameless = CreateFrame("Frame", nil, UIParent)
	C.eq(nameless:CreateTexture("$parentMechaConf"):GetName(), "UIParentMechaConf", "a region")
end)

C.documented("messageframe.no-SetMaxLines", DOC .. "SimpleMessageFrameAPIDocumentation.lua", function()
	C.eq(CreateFrame("MessageFrame").SetMaxLines, nil, "MessageFrame")
	C.eq(type(CreateFrame("ScrollingMessageFrame").SetMaxLines), "function", "ScrollingMessageFrame")
end)

C.done()
