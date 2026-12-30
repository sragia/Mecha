//! The frames that the client keeps over the units of the world. What was measured and what is
//! still inferred is listed in src/lua_api/nameplates.rs.
#![cfg(feature = "retail-12-2-0")]

use wow_ui_sim::lua_api::WowLuaEnv;

const PRELUDE: &str = r#"
    A_Admin.SetManualClock(0)
    A_Admin.SetWorldUnitCasts(false)
    -- As Blizzard's interface has it.
    WorldFrame:SetPoint("TOPLEFT"); WorldFrame:SetPoint("BOTTOMRIGHT")
    C_NamePlate.SetNamePlateSize(190, 45)
    local log = {}
    -- "NAME_PLATE_UNIT_ADDED" is noted as "ADDED", the forbidden one as "FORBIDDEN ADDED".
    local watcher = CreateFrame("Frame")
    for _, prefix in ipairs({ "", "FORBIDDEN_" }) do
        for _, event in ipairs({ "CREATED", "UNIT_ADDED", "UNIT_REMOVED" }) do
            watcher:RegisterEvent(prefix .. "NAME_PLATE_" .. event)
        end
    end
    watcher:SetScript("OnEvent", function(_, event, what)
        local name = type(what) == "table" and what:GetName() or what
        log[#log + 1] = event:gsub("NAME_PLATE_", ""):gsub("UNIT_", ""):gsub("_", " ") .. " " .. name
    end)
    local function events()
        local text = table.concat(log, ", ")
        log = {}
        return text
    end
    local function same(actual, expected, what)
        if actual ~= expected then
            error(("%s: expected\n%s\ngot\n%s"):format(what or "value", tostring(expected), tostring(actual)), 2)
        end
    end
    local function near(actual, expected, what)
        if math.abs(actual - expected) > 0.01 then same(actual, expected, what) end
    end
    local function add(def)
        def = def or {}
        def.name = def.name or "Training Creature"
        return A_Admin.AddWorldUnit(def)
    end
    local function fight(enemies)
        for _ = 1, enemies or 0 do add() end
        A_Admin.SetInCombat(true)
    end
    local function addon(f, ...)
        debug.setobjecttaint(f, "TestAddon")
        return pcall(f, ...)
    end
    local function plate(unit, all) return (C_NamePlate.GetNamePlateForUnit(unit, all)) end
"#;

fn run_in(env: &WowLuaEnv, script: &str) {
    env.eval::<()>(&format!("{PRELUDE}{script}"))
        .expect("nameplates");
}

fn env() -> WowLuaEnv {
    let env = WowLuaEnv::new().expect("create Lua environment");
    env.set_logged_in(true);
    env
}

fn run(script: &str) {
    run_in(&env(), script);
}

#[test]
fn plates_come_and_go_with_the_fight_and_are_used_again() {
    run(r#"
        add(); add()
        same(events(), "", "out of combat")
        A_Admin.SetInCombat(true)
        same(events(), "CREATED NamePlate1, ADDED nameplate1, CREATED NamePlate2, ADDED nameplate2")
        A_Admin.SetInCombat(false)
        same(events(), "REMOVED nameplate1, REMOVED nameplate2")
        same(#C_NamePlate.GetNamePlates(), 0)
        A_Admin.SetInCombat(true)
        same(events(), "ADDED nameplate1, ADDED nameplate2", "the frames are there already")
        local third = add()
        same(events(), "CREATED NamePlate3, ADDED nameplate3")
        A_Admin.RemoveWorldUnit("nameplate1")
        same(events(), "REMOVED nameplate1")
        same(UnitGUID("nameplate3"), third, "the others keep their tokens")
        add()
        same(events(), "ADDED nameplate1", "the free token")
        same(plate("nameplate1"), NamePlate2, "the frame that was freed last")
    "#);
}

#[test]
fn a_plate_answers_during_its_events() {
    run(r#"
        local seen = {}
        local frame = CreateFrame("Frame")
        for _, event in ipairs({ "NAME_PLATE_CREATED", "NAME_PLATE_UNIT_ADDED", "NAME_PLATE_UNIT_REMOVED" }) do
            frame:RegisterEvent(event)
        end
        frame:SetScript("OnEvent", function(_, event, what)
            local own = type(what) == "table" and what or plate(what)
            local unit = type(what) == "string" and tostring(UnitExists(what)) or "-"
            seen[#seen + 1] = ("%s %s %s %s"):format(event:match("[^_]+$"), own:GetName(), tostring(own:IsShown()), unit)
        end)
        fight(1)
        A_Admin.SetInCombat(false)
        same(table.concat(seen, ", "), "CREATED NamePlate1 true -, ADDED NamePlate1 true true, REMOVED NamePlate1 true true")
        same(NamePlate1:IsShown(), false, "afterwards")
        same(plate("nameplate1"), nil, "afterwards")
    "#);
}

#[test]
fn a_plate_is_a_frame_of_the_world() {
    run(r#"
        fight(1)
        same(NamePlate1:GetObjectType(), "NamePlate"); same(NamePlate1:IsObjectType("Frame"), true)
        same(NamePlate1:IsObjectType("NamePlate"), true)
        same(NamePlate1:GetParent(), WorldFrame); same(NamePlate1:IsForbidden(), false)
        same(NamePlate1:IsProtected(), true); same(select(2, NamePlate1:IsProtected()), true)
        same(WorldFrame:IsProtected(), false, "a plate does not protect the world")
        same(issecurevariable(_G, "NamePlate1"), true, "made by the client")
        for _, method in ipairs({ "CanChangeHitTestPoints", "ClearAllHitTestPoints", "GetHitTestPoints",
            "SetAllHitTestPoints", "SetHitTestPoints", "SetStackingBoundsFrame" }) do
            same(type(NamePlate1[method]), "function", method)
            same(CreateFrame("Frame")[method], nil, method .. " of another frame")
        end
        same(pcall(CreateFrame, "NamePlate"), false, "addons cannot make one")
    "#);
}

#[test]
fn plates_have_the_levels_from_100_and_the_target_the_highest() {
    run(r#"
        add({ distance = 30 }); add({ distance = 5 }); add({ distance = 20 })
        A_Admin.SetInCombat(true)
        local function levels()
            local list = {}
            for i = 1, 3 do list[i] = plate("nameplate" .. i):GetFrameLevel() end
            return table.concat(list, " ")
        end
        same(levels(), "100 102 101", "the nearer the higher")
        local child = CreateFrame("Frame", nil, NamePlate1)
        local moved = CreateFrame("Frame")
        moved:SetParent(NamePlate1)
        same(child:GetFrameStrata(), "MEDIUM"); same(moved:GetFrameStrata(), "MEDIUM")
        same(child:GetFrameLevel(), 101); same(moved:GetFrameLevel(), 101)
        A_Admin.TargetWorldUnit("nameplate1")
        A_Admin.AdvanceTime(0.1)
        same(levels(), "102 101 100", "the target")
        same(child:GetFrameLevel(), 103, "a child follows its plate"); same(moved:GetFrameLevel(), 103)
        local unit_frame = NamePlate1.UnitFrame
        if unit_frame then
            same(unit_frame:GetFrameStrata(), "MEDIUM"); same(unit_frame:GetFrameLevel(), 2)
        end
        same(NamePlate1:GetFrameStrata(), "WORLD")
    "#);
}

#[test]
fn only_secure_code_reads_the_hit_test_points() {
    run(r#"
        fight(1)
        same(#NamePlate1:GetHitTestPoints(), 0)
        local ok, message = addon(function() return NamePlate1:GetHitTestPoints() end)
        same(ok, false)
        same(message, "NamePlate1:GetHitTestPoints(): Action[FrameMeasurement] failed because[Can't measure restricted regions]:"
            .. " attempted from: Frame:GetHitTestPoints().\nLua Taint: TestAddon")
    "#);
}

#[test]
fn an_addon_works_on_and_beside_a_protected_plate_in_combat() {
    run(r#"
        fight(1)
        local ok, message = addon(function()
            local beside = CreateFrame("Frame", nil, UIParent)
            beside:SetPoint("BOTTOM", NamePlate1, "TOP")
            local inside = CreateFrame("Frame", nil, NamePlate1)
            inside:SetPoint("CENTER")
            inside:Hide(); inside:Show()
        end)
        same(ok, true, message)
        same(WorldFrame:IsProtected(), false)
    "#);
}

#[test]
fn the_cvars_say_whose_plate_is_shown() {
    run(r#"
        add({ name = "Enemy" }); add({ name = "Minor", classification = "minus" }); add({ name = "Far", distance = 90 })
        add({ name = "Dead", health = 0 }); add({ name = "Friend", hostile = false })
        add({ name = "Ally", hostile = false, player = true })
        local function names()
            local list = {}
            for i = 1, 40 do
                if plate("nameplate" .. i) then list[#list + 1] = UnitName("nameplate" .. i) end
            end
            same(#C_NamePlate.GetNamePlates(), #list, "GetNamePlates")
            table.sort(list)
            return table.concat(list, " ")
        end
        local function with(cvar, value)
            local before = GetCVar(cvar)
            SetCVar(cvar, value)
            A_Admin.AdvanceTime(0.1)
            local shown = names()
            SetCVar(cvar, before)
            A_Admin.AdvanceTime(0.1)
            return shown
        end
        same(names(), "", "out of combat")
        same(with("nameplateShowAll", 1), "Enemy Minor", "always")
        TargetUnit("Enemy")
        same(names(), "Enemy", "the target")
        ClearTarget()
        A_Admin.SetInCombat(true)
        same(names(), "Enemy Minor", "in combat")
        same(with("nameplateShowEnemyMinus", 0), "Enemy", "without minor ones")
        same(with("nameplateShowEnemies", 0), "", "without enemies")
        same(with("nameplateShowFriendlyNpcs", 1), "Enemy Friend Minor", "with friendly creatures")
        same(with("nameplateShowFriendlyPlayers", 1), "Ally Enemy Minor", "with friendly players")
        same(with("nameplateMaxDistance", 100), "Enemy Far Minor", "farther")
    "#);
}

#[test]
fn friendly_plates_in_an_instance_are_forbidden() {
    run(r#"
        SetCVar("nameplateShowFriendlyPlayers", 1)
        A_Admin.SetPartySize(3)
        A_Admin.SetInstanceInfo("Training Dungeon", "party", 1, 5)
        fight(1)
        local text = events()
        assert(text:find("CREATED NamePlate1, ADDED nameplate1", 1, true), text)
        assert(text:find("FORBIDDEN CREATED ForbiddenNamePlate1, FORBIDDEN ADDED nameplate2", 1, true), text)
        same(#C_NamePlate.GetNamePlates(), 1, "for addons")
        local all = C_NamePlate.GetNamePlates(true)
        assert(#all > 1, "with the forbidden ones")
        same(all[2]:IsForbidden(), true)
        same(plate("nameplate2"), nil); same(plate("nameplate2", true), all[2])
        same(UnitGUID("nameplate2"), UnitGUID("party1"), "the token works")
        local ok, message = addon(function() return all[2]:GetName() end)
        same(ok, false, "an addon cannot touch it")
        assert(message:find("Attempt to access forbidden object from code tainted by an AddOn", 1, true), message)
    "#);
}

#[test]
fn twenty_plates_do_not_overlap() {
    run(r#"
        -- Scale and plate size of Blizzard's interface on this screen of 1024 x 768.
        UIParent:SetScale(0.64); C_NamePlate.SetNamePlateSize(172.5, 50.75)
        fight(20)
        local rects = {}
        for i, frame in ipairs(C_NamePlate.GetNamePlates()) do
            local left, bottom, width, height = frame:GetScaledRect()
            rects[i] = { left, bottom, left + width, bottom + height }
            assert(left >= 0 and left + width <= GetScreenWidth() * UIParent:GetEffectiveScale(), "beside the screen: " .. i)
        end
        same(#rects, 20)
        for i = 1, 20 do
            for k = i + 1, 20 do
                local a, b = rects[i], rects[k]
                assert(a[3] <= b[1] or b[3] <= a[1] or a[4] <= b[2] or b[4] <= a[2], ("plates %d and %d overlap"):format(i, k))
            end
        end
    "#);
}

#[test]
fn the_target_has_a_larger_plate_and_the_others_can_be_dimmed() {
    run(r#"
        fight(2)
        local scale = UIParent:GetEffectiveScale()
        local function settle() A_Admin.AdvanceTime(0.1) end
        A_Admin.TargetWorldUnit("nameplate1")
        near(NamePlate1:GetEffectiveScale(), scale * 1.2, "the target")
        local other = NamePlate2:GetEffectiveScale()
        assert(other > scale * 0.9 and other <= scale, "not the target: " .. other / scale)
        near(NamePlate2:GetAlpha(), 1, "nameplateNotSelectedAlpha is off")
        SetCVar("nameplateNotSelectedAlpha", 0.5); SetCVar("nameplateSelectedScale", 1.5)
        settle()
        near(NamePlate2:GetAlpha(), 0.5); near(NamePlate1:GetAlpha(), 1)
        near(NamePlate1:GetEffectiveScale(), scale * 1.5)
        ClearTarget()
        near(NamePlate2:GetAlpha(), 1, "without a target")
        near(NamePlate1:GetEffectiveScale(), other, "without a target")

        C_NamePlate.SetNamePlateSize(120, 40)
        same(select(1, NamePlate1:GetSize()), 120, "width"); same(select(2, NamePlate2:GetSize()), 40, "height")
        NamePlate2:SetAlpha(0.3)
        settle()
        near(NamePlate2:GetAlpha(), 0.3, "an addon that dims a plate is not overruled")
    "#);
}

#[test]
fn plates_move_while_the_player_moves() {
    run(r#"
        fight(1)
        local function place() return (NamePlate1:GetCenter()) end
        local x = place()
        A_Admin.AdvanceTime(1)
        same(place(), x, "standing")
        A_Admin.SetMoving(true)
        local far = 0
        for _ = 1, 50 do
            local before = place()
            A_Admin.AdvanceTime(0.1)
            far = math.max(far, math.abs(place() - before))
        end
        assert(far > 0.1 and far < 20, "steps of " .. far)
        A_Admin.SetMoving(false)
        x = place()
        A_Admin.AdvanceTime(1)
        same(place(), x, "standing again")
    "#);
}

#[test]
fn tainted_code_changes_hit_test_points_only_when_it_may() {
    run(r#"
        local results = {}
        local frame = CreateFrame("Frame")
        frame:RegisterEvent("NAME_PLATE_UNIT_ADDED")
        frame:SetScript("OnEvent", function(_, _, unit)
            local own = plate(unit)
            results[1] = select(2, addon(function() return own:CanChangeHitTestPoints() end))
            results[2] = addon(function() own:ClearAllHitTestPoints(); own:SetAllHitTestPoints(own) end)
        end)
        fight(1)
        same(results[1], true, "while the unit is assigned"); same(results[2], true, "while the unit is assigned")
        same(#NamePlate1:GetHitTestPoints(), 2)
        A_Admin.AdvanceTime(0.1)
        same(select(2, addon(function() return NamePlate1:CanChangeHitTestPoints() end)), false, "later in combat")
        for _, method in ipairs({ "ClearAllHitTestPoints", "SetAllHitTestPoints", "SetHitTestPoints" }) do
            local ok, message = addon(function() NamePlate1[method](NamePlate1, UIParent) end)
            same(ok, false, method)
            assert(message:find(method, 1, true), message)
        end
        same(#NamePlate1:GetHitTestPoints(), 2, "unchanged")
        NamePlate1:ClearAllHitTestPoints()
        same(select(2, addon(function() return NamePlate1:CanChangeHitTestPoints() end)), true, "after secure code did")
        A_Admin.SetInCombat(false)
        SetCVar("nameplateShowAll", 1)
        A_Admin.AdvanceTime(0.1)
        same(addon(function() NamePlate1:SetAllHitTestPoints(NamePlate1) end), true, "out of combat")
        local anchors = { { point = "TOPLEFT", relativeTo = NamePlate1, relativePoint = "LEFT", offsetX = 3, offsetY = -4 } }
        NamePlate1:SetHitTestPoints(anchors)
        local point = NamePlate1:GetHitTestPoints()[1]
        same(("%s %s %d %d"):format(point.point, point.relativePoint, point.offsetX, point.offsetY), "TOPLEFT LEFT 3 -4")
        same(point.relativeTo, NamePlate1)
        same(pcall(NamePlate1.SetHitTestPoints, NamePlate1, { { point = "TOPLEFT" } }), false, "an incomplete anchor")
    "#);
}

#[test]
fn addons_cannot_resize_plates_in_combat() {
    run(r#"
        local width = C_NamePlate.GetNamePlateSize()
        local blocked = {}
        local frame = CreateFrame("Frame")
        frame:RegisterEvent("ADDON_ACTION_BLOCKED")
        frame:SetScript("OnEvent", function(_, _, name, action) blocked[#blocked + 1] = name .. " " .. action end)
        local function resize() C_NamePlate.SetNamePlateSize(300, 60) end
        fight(1)
        addon(resize)
        same(blocked[1], "TestAddon C_NamePlate.SetNamePlateSize()")
        same((C_NamePlate.GetNamePlateSize()), width); same((NamePlate1:GetWidth()), width)
        A_Admin.SetInCombat(false)
        addon(resize)
        same(#blocked, 1, "out of combat")
        same((C_NamePlate.GetNamePlateSize()), 300)
    "#);
}

/// The middle of a frame, in the coordinates of the mouse.
fn middle(env: &WowLuaEnv, name: &str) -> (f32, f32) {
    env.state().borrow_mut().ensure_layout_rects();
    let state = env.state().borrow();
    let id = state.widgets.get_id_by_name(name).expect("frame");
    let frame = state.widgets.get(id).expect("frame");
    let rect = frame.layout_rect.expect("rect");
    (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
}

fn frame_id(env: &WowLuaEnv, name: &str) -> Option<u64> {
    env.state().borrow().widgets.get_id_by_name(name)
}

#[test]
fn the_mouse_finds_a_plate_by_its_hit_test_points() {
    let env = env();
    run_in(&env, "fight(2)");
    let (x, y) = middle(&env, "NamePlate2");
    let at = |x, y| env.state().borrow().nameplate_at(x, y);
    let second = frame_id(&env, "NamePlate2");
    assert_eq!(at(x, y), None, "without hit-test points");
    env.exec("NamePlate2:SetAllHitTestPoints(NamePlate2)")
        .unwrap();
    assert_eq!(at(x, y), second);
    assert_eq!(at(x + 400.0, y), None);
    env.exec("C_NamePlateManager.SetNamePlateHitTestInsets(Enum.NamePlateType.Enemy, 0, 0, 30, 0)")
        .unwrap();
    assert_eq!(at(x, y), None, "the upper part is cut off");
    assert_eq!(at(x, y + 12.0), second);
    env.exec("NamePlate2:ClearAllHitTestPoints()").unwrap();
    assert_eq!(at(x, y + 12.0), None);
}

#[test]
fn the_mouse_on_a_plate_makes_its_unit_the_mouseover_and_a_click_the_target() {
    let env = env();
    run_in(
        &env,
        r#"
        fight(2)
        for _, frame in ipairs(C_NamePlate.GetNamePlates()) do frame:SetAllHitTestPoints(frame) end
        local seen = {}
        local frame = CreateFrame("Frame")
        for _, event in ipairs({ "UPDATE_MOUSEOVER_UNIT", "WORLD_CURSOR_TOOLTIP_UPDATE", "PLAYER_TARGET_CHANGED" }) do
            frame:RegisterEvent(event)
        end
        frame:SetScript("OnEvent", function(_, event)
            seen[#seen + 1] = event:sub(1, 3) .. " " .. tostring(UnitExists("mouseover"))
        end)
        function expect(events)
            same(table.concat(seen, ", "), events)
            seen = {}
        end
    "#,
    );
    let [first, second] = ["NamePlate1", "NamePlate2"].map(|name| frame_id(&env, name));
    let check = |script: &str| env.exec(script).expect("mouse on a nameplate");
    let hover = |frame| {
        env.set_hovered_frames(frame, Vec::new()).expect("hover");
        env.update_mouseover_unit().expect("unit under the mouse");
    };
    hover(first);
    check(r#"assert(UnitIsUnit("mouseover", "nameplate1")) expect("UPD true, WOR true")"#);
    hover(first);
    check(r#"expect("")"#);
    hover(second);
    check(
        r#"
        assert(UnitIsUnit("mouseover", "nameplate2"))
        expect("WOR true, UPD true, WOR true")
        "#,
    );
    assert!(
        env.click_nameplate(second.expect("a plate"))
            .expect("click")
    );
    check(r#"assert(UnitIsUnit("target", "nameplate2")) expect("PLA true")"#);
    hover(None);
    check(r#"assert(not UnitExists("mouseover")) expect("WOR true, UPD false")"#);
    let other = frame_id(&env, "UIParent").expect("UIParent");
    assert!(
        !env.click_nameplate(other).expect("click"),
        "not a nameplate"
    );
}

#[test]
fn plates_wait_for_the_login() {
    let env = WowLuaEnv::new().expect("create Lua environment");
    run_in(&env, r#"fight(1) same(events(), "")"#);
    env.set_logged_in(true);
    env.exec("A_Admin.AdvanceTime(0.1) assert(UnitExists('nameplate1'))")
        .expect("a plate after the login");
}
