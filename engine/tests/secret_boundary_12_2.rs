//! Documented secret-value rules at the API boundary, driven by the 12.2 API manifest.
#![cfg(feature = "retail-12-2-0")]

use wow_ui_sim::lua_api::WowLuaEnv;

/// `addon(f, ...)` runs `f` as addon code and returns `pcall` results.
const PRELUDE: &str = r#"
    local Caps = Enum.SecretCapability
    local function addon(f, ...)
        debug.setobjecttaint(f, "TestAddon")
        return pcall(f, ...)
    end
    local function rejected(expected, f, ...)
        local ok, message = addon(f, ...)
        assert(not ok, "the call was accepted, not rejected with: " .. expected)
        assert(string.find(message, expected, 1, true), message)
    end
    local function accepted(f, ...)
        local ok, result = addon(f, ...)
        assert(ok, result)
        return result
    end
"#;

fn run(script: &str) {
    let env = WowLuaEnv::new().expect("create Lua environment");
    env.eval::<()>(&format!("{PRELUDE}{script}"))
        .expect("secret boundary behavior");
}

#[test]
fn wrapping_grants_only_the_requested_capabilities_a_type_can_have() {
    run(r#"
        local value = secretwrapwithcaps(bit.bor(Caps.Scalar, Caps.Format), 5)
        assert(issecretvalue(value) and secretunwrap(value) == 5)
        assert(hasallsecretcaps(value, bit.bor(Caps.Scalar, Caps.Format)))
        assert(not hasallsecretcaps(value, bit.bor(Caps.Scalar, Caps.Color)))
        assert(hasanysecretcaps(value, bit.bor(Caps.Scalar, Caps.Color)))
        assert(not hasanysecretcaps(secretwrap(5), 126))
        assert(not hasallsecretcaps(5, Caps.Scalar) and not hasanysecretcaps(5, Caps.Scalar))
        local a, b = secretwrapwithcaps(Caps.Scalar, 1, 2)
        assert(hasallsecretcaps(a, Caps.Scalar) and hasallsecretcaps(b, Caps.Scalar))
    "#);
}

#[test]
fn wrapping_a_secret_again_keeps_its_capabilities() {
    run(r#"
        local color = secretwrapwithcaps(Caps.Color, 0.5)
        local again = secretwrapwithcaps(Caps.Scalar, color)
        assert(hasallsecretcaps(again, Caps.Color) and not hasanysecretcaps(again, Caps.Scalar))
        assert(hasallsecretcaps(secretwrap(color), Caps.Color))
        local plain = secretwrapwithcaps(Caps.Scalar, secretwrap(5))
        assert(not hasanysecretcaps(plain, Caps.Scalar))
    "#);
}

#[test]
fn addon_code_may_query_the_capabilities_of_a_secret() {
    run(r#"
        local value = secretwrapwithcaps(Caps.Scalar, 1)
        for _, query in ipairs({ hasallsecretcaps, hasanysecretcaps }) do
            local has = accepted(function() return query(value, Caps.Scalar) end)
            local lacks = accepted(function() return query(value, Caps.Color) end)
            assert(not issecretvalue(has) and not issecretvalue(lacks))
            assert(has == true and lacks == false)
        end
        rejected("Secret values are only allowed during untainted execution for this argument.", function()
            return hasallsecretcaps(value, secretwrap(1))
        end)
    "#);
}

#[test]
fn a_secret_inside_a_structure_or_list_counts_as_a_secret_argument() {
    run(r#"
        local args = {
            unitToken = "player", auraIndex = secretwrap(1), parent = UIParent,
            showCountdownFrame = false, showCountdownNumbers = false,
            iconInfo = { iconWidth = secretwrap(20), iconHeight = 20, borderScale = 1,
                iconAnchor = { point = "CENTER", relativeTo = UIParent,
                    relativePoint = "CENTER", offsetX = 0, offsetY = 0 } },
        }
        rejected("only allowed during untainted execution", function()
            C_UnitAuras.AddPrivateAuraAnchor(args)
        end)
        assert(C_UnitAuras.AddPrivateAuraAnchor(args))
        assert(issecretvalue(args.auraIndex) and issecretvalue(args.iconInfo.iconWidth))
    "#);
}

#[test]
fn an_undocumented_extra_argument_may_be_secret() {
    run(r#"
        local frame = CreateFrame("Frame")
        -- MEASURED on 12.2.0.71601: `open.extra-argument` of MechaProbe.
        accepted(function() frame:SetScale(2, secretwrap(1)) end)
        assert(frame:GetScale() == 2)
        frame:SetScale(3, secretwrap(1))
        assert(frame:GetScale() == 3)
    "#);
}

#[test]
fn a_missing_capability_rejects_the_argument_before_the_widget_changes() {
    run(r#"
        local bar = CreateFrame("StatusBar")
        bar:SetMinMaxValues(0, 10)
        bar:SetValue(3)
        rejected("(Usage: self:SetValue(value [, interpolation]). Secret value does not have an allowed capability for tainted execution on this argument.)", function()
            bar:SetValue(secretwrapwithcaps(Caps.Color, 7))
        end)
        assert(not bar:HasAnySecretAspect() and bar:GetValue() == 3)
        accepted(function() bar:SetValue(secretwrapwithcaps(Caps.Scalar, 7)) end)
        assert(bar:HasSecretAspect(Enum.SecretAspect.BarValue))
        local value = accepted(function() return bar:GetValue() end)
        assert(issecretvalue(value) and secretunwrap(value) == 7)
    "#);
}

#[test]
fn an_untainted_caller_needs_no_capability() {
    run(r#"
        local bar = CreateFrame("StatusBar")
        bar:SetMinMaxValues(0, 10)
        bar:SetValue(secretwrap(7))
        assert(bar:HasSecretAspect(Enum.SecretAspect.BarValue))
    "#);
}

#[test]
fn an_untainted_only_argument_rejects_addon_code() {
    run(r#"
        local frame = CreateFrame("Frame")
        rejected(
            "Secret values are only allowed during untainted execution for this argument.",
            function() frame:SetScale(secretwrapwithcaps(126, 2)) end
        )
        assert(frame:GetScale() == 1)
        frame:SetScale(secretwrap(2))
    "#);
}

#[test]
fn a_not_allowed_argument_rejects_every_caller() {
    run(r#"
        local frame = CreateFrame("Frame")
        local ok, message = pcall(frame.CreateAnimationGroup, frame, secretwrap("name"))
        assert(not ok and string.find(message, "Secret values are not allowed", 1, true), message)
    "#);
}

#[test]
fn a_secret_reaches_the_font_string_through_every_text_setter() {
    run(r#"
        local text = CreateFrame("Frame"):CreateFontString(nil, "ARTWORK", "GameFontNormal")
        accepted(function() text:SetText(secretwrap("hidden")) end)
        assert(secretunwrap(accepted(function() return text:GetText() end)) == "hidden")
        accepted(function() text:SetFormattedText("%d%%", secretwrap(42)) end)
        assert(secretunwrap(accepted(function() return text:GetText() end)) == "42%")
        accepted(function() text:SetFormattedText("%d", secretwrap("x")) end)
        assert(secretunwrap(accepted(function() return text:GetText() end)) == "0")
        text:SetToDefaults()
        assert(not text:HasAnySecretAspect())
    "#);
}

#[test]
fn library_functions_reject_secrets_from_addon_code_only() {
    run(r#"
        rejected("attempt to perform numeric conversion on a secret number value (execution tainted by '", function() return math.floor(secretwrap(1.5)) end)
        rejected("attempt to perform string conversion on a secret string value", function() return strsub(secretwrap("abc"), 1) end)
        rejected("attempt to perform numeric conversion on a secret number value", function() return select(secretwrap(1), 1) end)
        rejected("invalid value (secret) at index 2 in table for 'concat'", function() return table.concat({ "a", secretwrap("b") }) end)
        assert(secretunwrap(table.concat({ "a", secretwrap("b") })) == "ab")
        assert(secretunwrap(select(secretwrap(2), "a", secretwrap("b"))) == "b")
        local value = math.floor(secretwrap(1.5))
        assert(issecretvalue(value) and secretunwrap(value) == 1)
        assert(issecretvalue(accepted(function() return strjoin(",", "a", secretwrap("b")) end)))
    "#);
}

#[test]
fn quoted_text_writes_line_breaks_like_the_client() {
    run(r#"assert(string.format("%q", "a\nb") == '"a\\\nb"')"#);
}

#[test]
fn a_secret_spell_does_not_show_in_the_tooltip_data() {
    run(r#"
        local data = accepted(function() return C_TooltipInfo.GetSpellByID(secretwrap(19750)) end)
        assert(not issecretvalue(data) and not issecretvalue(data.type))
        assert(issecretvalue(data.id) and issecretvalue(data.lines[1].leftText))
        assert(not issecretvalue(C_TooltipInfo.GetSpellByID(19750).lines[1].leftText))
        local tooltip = CreateFrame("GameTooltip", "SecretTooltip")
        tooltip:SetOwner(UIParent, "ANCHOR_NONE")
        tooltip:AddLine(secretwrap("a"))
        tooltip:AddDoubleLine("b", secretwrap("c"))
        accepted(function()
            assert(issecretvalue(tooltip:GetLeftLine(1):GetText()))
            assert(tooltip:GetLeftLine(2):GetText() == "b")
            assert(issecretvalue(tooltip:GetRightLine(2):GetText()))
        end)
    "#);
}

#[test]
fn addon_code_gets_secret_timing_from_a_duration() {
    run(r#"
        local duration = C_DurationUtil.CreateDuration()
        duration:SetTimeFromStart(secretwrap(13, 42, 3))
        assert(duration:GetTotalDuration() == 14)
        accepted(function()
            local total = duration:GetTotalDuration()
            assert(issecretvalue(total) and hasallsecretcaps(total, bit.bor(Caps.Scalar, Caps.Format)))
            assert(issecretvalue(duration:IsZero()) and duration:HasSecretValues() == true)
        end)
        rejected("untainted", function() duration:Reset() end)
        assert(duration:GetStartTime() == 13)
    "#);
}

/// The components of a color have the capabilities that are documented for the color.
#[test]
fn addon_code_may_use_a_color_that_depends_on_a_secret() {
    run(r#"
        local curve = C_CurveUtil.CreateColorCurve()
        curve:AddPoint(0, { r = 1, g = 0, b = 0, a = 1 })
        curve:AddPoint(1, { r = 0, g = 1, b = 0, a = 1 })
        local texture = UIParent:CreateTexture()
        accepted(function()
            local percent = UnitHealthPercent("player")
            local color = curve:Evaluate(percent)
            assert(not issecretvalue(color) and hasallsecretcaps(color.r, Caps.Color))
            texture:SetVertexColor(color.r, color.g, color.b)
            assert(hasallsecretcaps((curve:EvaluateUnpacked(percent)), Caps.Color))
            assert(hasallsecretcaps(C_ClassColor.GetClassColor(secretwrap("MAGE")).g, Caps.Color))
        end)
        -- The documentation of `UnitHealthPercent` names the capabilities of a number. A color
        -- channel has Color alone on 12.2 (measured), which is what the wiki's example needs.
        accepted(function()
            local red = UnitHealthPercent("player", true, curve).r
            assert(hasallsecretcaps(red, Caps.Color))
            texture:SetVertexColor(red, red, red)
        end)
    "#);
}

#[test]
fn table_functions_accept_a_secret_table_from_secure_code_only() {
    run(r#"
        local list = secretwrap({"a", "b"})
        assert(select('#', unpack(list)) == 2 and next(list) == 1)
        local count = 0
        for _ in pairs(list) do count = count + 1 end
        for _ in ipairs(list) do count = count + 1 end
        assert(count == 4)
        local plain = {}
        rawset(plain, "x", secretwrap(1))
        table.insert(plain, secretwrap(2))
        assert(issecretvalue(rawget(plain, "x")) and issecretvalue(plain[1]))
        rejected("table expected, got secret", function() return unpack(list) end)
        rejected("table expected, got secret", function() return next(list) end)
        accepted(function() rawset(plain, "y", secretwrap(3)) end)
    "#);
}

#[test]
fn run_secure_hides_the_caller_and_restores_it() {
    run(r#"
        local inside, after, sum, message
        local function probe(a, b) inside = issecure(); return a + b end
        local function fail() error("expected", 0) end
        accepted(function()
            sum = A_Admin.RunSecure(probe, 1, 2)
            local ok, err = pcall(A_Admin.RunSecure, fail)
            message = not ok and err
            after = issecure()
        end)
        assert(inside == true and after == false and sum == 3 and message == "expected")
    "#);
}

#[test]
fn numbers_in_secret_text_follow_the_client() {
    run(r#"
        local text = secretwrap("abc")
        assert(accepted(function() return tonumber(text) end) == nil)
        assert(accepted(function() return string.format("%d", text) end) == "0")
        local value = accepted(function() return string.format("%d", secretwrap(5)) end)
        assert(issecretvalue(value) and secretunwrap(value) == "5")
        local both = accepted(function() return string.format("%d %s", text, secretwrap("x")) end)
        assert(issecretvalue(both) and secretunwrap(both) == "0 x")
        -- Measured with "12" (probe5): nil, also for text that reads as a number.
        assert(accepted(function() return tonumber(secretwrap("5")) end) == nil)
        assert(secretunwrap(tonumber(secretwrap("5"))) == 5)
    "#);
}

#[test]
fn clear_text_makes_the_text_public_but_not_its_size() {
    run(r#"
        local parent = CreateFrame("Frame")
        local text = parent:CreateFontString(nil, "ARTWORK", "GameFontNormal")
        local other = CreateFrame("Frame", nil, parent)
        text:SetPoint("LEFT", UIParent)
        other:SetSize(5, 5)
        other:SetPoint("LEFT", text, "RIGHT")
        assert(not issecretvalue(accepted(function() return other:GetLeft() end)))
        accepted(function() text:SetText(secretwrap("abc")) text:SetText("abc") end)
        assert(issecretvalue(accepted(function() return text:GetText() end)))
        for _ = 1, 2 do
            assert(issecretvalue(accepted(function() return text:GetStringWidth() end)))
            assert(issecretvalue(accepted(function() return other:GetLeft() end)))
            assert(issecretvalue(accepted(function() return other:GetWidth() end)))
            accepted(function() text:ClearText() text:SetText("abc") end)
            assert(accepted(function() return text:GetText() end) == "abc")
        end
        text:SetToDefaults()
        assert(not issecretvalue(accepted(function() return text:GetStringWidth() end)))
    "#);
}

#[test]
fn set_texture_has_its_own_error_and_secret_tag_does_not_exist() {
    run(r#"
        assert(Enum.SecretTag == nil and Enum.SecretCapability.Scalar == 2)
        local texture = CreateFrame("Frame"):CreateTexture()
        rejected("Texture:SetTexture(): Cannot set texture to a secret value without Asset capability.",
            function() texture:SetTexture(secretwrap(136243)) end)
        assert(texture:GetTexture() == nil)
        rejected("(Usage: self:SetVertexColor(color [, a]).",
            function() texture:SetVertexColor(secretwrap(1), 1, 1) end)
    "#);
}

/// Measured in 12.2.0.71601 with `CallbackRegistryMixin`: what Blizzard's code writes for an
/// addon is tainted, unless it is a constant in its own code. The simulator's own Lua is not
/// Blizzard's code: a hook of an addon does not taint the hooked function.
#[test]
fn blizzard_code_writes_tainted_slots_for_an_addon() {
    let env = WowLuaEnv::new().unwrap();
    env.exec_named(
        "Registry = { list = {} }; function Registry:Add(key, value) self.list[key] = value end
         function Hooked() HookedIsSecure = issecure() end",
        "@Interface/AddOns/Blizzard_Test/Test.lua",
    )
    .unwrap();
    env.exec(
        r#"
        Registry:Add("secure", {})
        local function addon()
            Registry:Add("addon", {})
            hooksecurefunc("Hooked", function() end)
        end
        debug.setobjecttaint(addon, "Addon")
        securecallfunction(addon)
        assert(issecurevariable(Registry.list, "secure"))
        local secure, by = issecurevariable(Registry.list, "addon")
        assert(not secure and by == "Addon", tostring(by))
        Hooked()
        assert(HookedIsSecure and issecure(), "the hook does not taint")
        "#,
    )
    .unwrap();
}

/// A slot belongs to the code that last assigned it: Blizzard code repairs, by assigning
/// again, what an addon tainted. Party frames depend on it after an addon hid them.
#[test]
fn a_secure_assignment_clears_the_taint_of_a_slot() {
    let env = WowLuaEnv::new().unwrap();
    env.exec(
        r#"
        local slots = {}
        local function addon()
            slots.name, slots[1], slots.kept = 1, 1, 1
            table.insert(slots, 2)
        end
        debug.setobjecttaint(addon, "Addon")
        securecallfunction(addon)
        for _, key in ipairs({ "name", 1, 2, "kept" }) do
            assert(not issecurevariable(slots, key), tostring(key))
        end
        slots.name, slots[1] = 2, 2
        rawset(slots, 2, 3)
        for _, key in ipairs({ "name", 1, 2 }) do
            assert(issecurevariable(slots, key), tostring(key))
        end
        assert(not issecurevariable(slots, "kept"))
        "#,
    )
    .unwrap();
}

#[test]
fn the_presence_of_a_secret_table_is_public() {
    let env = WowLuaEnv::new().unwrap();
    env.exec(
        r#"
        local secret = secretwrap({})
        local function addon()
            assert(secret ~= nil and not (nil == secret))
            assert(not pcall(function() return secret == secret end))
        end
        debug.setobjecttaint(addon, "Addon")
        addon()
        "#,
    )
    .unwrap();
}
