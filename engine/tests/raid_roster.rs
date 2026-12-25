//! `A_Admin.SetRaidSize` and the raid units: simulator behaviour, INFERRED where it stands for
//! the client's. No raid was measured.
#![cfg(feature = "client-retail")]

use wow_ui_sim::lua_api::WowLuaEnv;

fn run(code: &str) {
    let env = WowLuaEnv::new().unwrap();
    env.exec(code).unwrap();
}

#[test]
fn a_raid_has_unique_members_and_a_role_mix() {
    run(r#"
        for _, row in ipairs({ { 10, 2, 2 }, { 20, 2, 4 }, { 30, 2, 6 }, { 40, 2, 8 } }) do
            local size, tanks, healers = unpack(row)
            A_Admin.SetRaidSize(size)
            local names, roles, classes = {}, { TANK = 0, HEALER = 0, DAMAGER = 0, NONE = 0 }, {}
            for index = 1, size do
                local unit = "raid" .. index
                assert(UnitExists(unit) and UnitIsPlayer(unit), unit)
                local name, _, group, _, _, class, _, online, dead, _, _, role = GetRaidRosterInfo(index)
                assert(not names[name], "names are unique")
                assert(group == math.floor((index - 1) / 5) + 1)
                assert(role == UnitGroupRolesAssigned(unit))
                assert(online == UnitIsConnected(unit) and dead == UnitIsDead(unit))
                assert(select(2, UnitClass(unit)) == class)
                names[name], classes[class] = true, true
                roles[role] = roles[role] + 1
            end
            assert(roles.TANK == tanks and roles.HEALER == healers and roles.NONE == 0, size)
            assert(not UnitExists("raid" .. (size + 1)))
            assert(IsInRaid() and GetNumGroupMembers() == size and GetNumSubgroupMembers() == 4)
            local counts = GetGroupMemberCounts()
            assert(counts.TANK == tanks and counts.HEALER == healers)
        end
        assert(UnitIsDead("raid17") and not UnitIsConnected("raid19"))
    "#);
}

#[test]
fn the_same_size_gives_the_same_raid_from_any_size() {
    run(r#"
        local function list()
            local out = {}
            for index = 1, GetNumGroupMembers() do
                local unit = "raid" .. index
                out[index] = table.concat({ UnitName(unit), UnitHealth(unit), UnitPower(unit),
                    tostring(UnitInRange(unit)), tostring(UnitIsDead(unit)) }, " ")
            end
            return table.concat(out, "\n")
        end
        A_Admin.SetRaidSize(30)
        local direct = list()
        A_Admin.SetRaidSize(10)
        A_Admin.SetRaidSize(25)
        A_Admin.SetRaidSize(30)
        assert(list() == direct)
    "#);
}

#[test]
fn the_player_and_the_own_subgroup_have_several_tokens() {
    run(r#"
        A_Admin.SetRaidSize(20)
        assert(UnitIsUnit("raid1", "player") and UnitInRaid("player") == 1 and UnitInRaid("raid7") == 7)
        assert(UnitIsUnit("party1", "raid2") and UnitIsUnit("party4", "raid5") and not UnitExists("party5"))
        assert(UnitInParty("raid5") and not UnitInParty("raid6"))
        assert(UnitInSubgroup("raid5") and not UnitInSubgroup("raid6"))
        assert(UnitIsGroupLeader("raid1") and UnitIsGroupAssistant("raid3") and not UnitIsGroupAssistant("raid2"))
        assert(select(2, GetRaidRosterInfo(1)) == 2 and select(2, GetRaidRosterInfo(3)) == 1)
        for _, query in ipairs({ UnitName, UnitClassBase, UnitGUID, UnitHealthMax, UnitReaction, UnitPlayerControlled }) do
            assert(query("raid1") == query("player"))
            assert(query("raid3") == query("party2"))
        end
        assert(UnitIsFriend("player", "raid1") and UnitCanAssist("player", "raid1"))

        SetRaidSubgroup(1, 5)
        assert(not UnitExists("party1") and GetNumSubgroupMembers() == 0)
        SetRaidSubgroup(8, 5)
        assert(UnitIsUnit("party1", "raid8") and GetNumSubgroupMembers() == 1)
    "#);
}

#[test]
fn unit_events_name_every_token_of_a_raid_member() {
    run(r#"
        A_Admin.SetRaidSize(20)
        local seen = {}
        local function listen(...)
            local frame = CreateFrame("Frame")
            frame:RegisterUnitEvent("UNIT_HEALTH", ...)
            frame:SetScript("OnEvent", function(_, _, unit) seen[#seen + 1] = unit end)
        end
        listen("raid1", "raid9")
        listen("party2")
        A_Admin.SetPlayerHealth(5, 10)
        assert(table.concat(seen, " ") == "raid1", table.concat(seen, " "))
        A_Admin.SetPartyMemberHealth(2, 5, 10)
        A_Admin.SetPartyMemberHealth(8, 5, 10)
        assert(table.concat(seen, " ") == "raid1 party2 raid9", table.concat(seen, " "))

        A_Admin.SetPartySize(4)
        wipe(seen)
        A_Admin.SetPlayerHealth(6, 10)
        A_Admin.SetPartyMemberHealth(2, 6, 10)
        assert(table.concat(seen, " ") == "party2", table.concat(seen, " "))
    "#);
}

#[test]
fn leaving_the_raid_brings_the_party_back() {
    run(r#"
        A_Admin.SetPartySize(2)
        A_Admin.SetPartyMember(1, "Firstfriend", 5, 80)
        UnitSetRole("party2", "TANK")
        local role = UnitGroupRolesAssigned("party1")
        local events = 0
        local frame = CreateFrame("Frame")
        frame:RegisterEvent("GROUP_ROSTER_UPDATE")
        frame:SetScript("OnEvent", function() events = events + 1 end)
        A_Admin.SetRaidSize(30)
        assert(events == 1 and UnitName("party1") ~= "Firstfriend")
        A_Admin.SetPartySize(2)
        assert(events == 2 and not IsInRaid() and GetNumGroupMembers() == 3)
        assert(UnitName("party1") == "Firstfriend" and not UnitExists("raid1"))
        assert(UnitGroupRolesAssigned("party1") == role and UnitGroupRolesAssigned("party2") == "TANK")
        assert(UnitIsConnected("party2"))
        A_Admin.SetRaidSize(5)
        assert(IsInRaid() and GetNumGroupMembers() == 5)
        A_Admin.SetRaidSize(0)
        assert(not IsInGroup() and GetNumGroupMembers() == 0 and UnitGroupRolesAssigned("player") == "NONE")
        events = 0
        A_Admin.SetPartySize(2)
        assert(events == 1 and IsInGroup(), "the same members form a group again")
        for _, size in ipairs({ -1, 1, 41 }) do
            assert(not pcall(A_Admin.SetRaidSize, size))
        end
    "#);
}

#[test]
fn members_have_targets_and_macros_know_the_raid() {
    run(r#"
        A_Admin.SetRaidSize(10)
        A_Admin.SetTarget("Boss", 93, 1, true)
        A_Admin.SetUnitTarget("raid4", "target")
        A_Admin.SetUnitTarget("raid6", "raid7")
        assert(UnitName("raid4target") == "Boss" and UnitExists("party3target"))
        assert(UnitName("raid1target") == "Boss")
        assert(UnitName("raid6target") == UnitName("raid7") and not UnitExists("raid7target"))
        A_Admin.SetUnitTarget("raid4", nil)
        assert(not UnitExists("raid4target"))
        TargetUnit("raid7")
        assert(UnitIsUnit("target", "raid7") and UnitName("playertarget") == UnitName("raid7"))
        assert(SecureCmdOptionParse("[group:raid] raid; other") == "raid")
        assert(SecureCmdOptionParse("[@raid10,exists] yes; no") == "yes")
        assert(SecureCmdOptionParse("[@raid11,exists] yes; no") == "no")
        A_Admin.SetPartySize(4)
        assert(SecureCmdOptionParse("[group:raid] raid; other") == "other")
    "#);
}

#[test]
fn the_unit_frame_under_the_mouse_is_the_mouseover_unit() {
    run(r#"
        -- Stands in for the function of the vendor UI.
        function SecureButton_GetModifiedUnit(frame) return frame:GetAttribute("unit") end
        A_Admin.SetRaidSize(10)
        local frame = CreateFrame("Button", "RaidRosterHovered", UIParent)
        frame:SetSize(10, 10)
        frame:SetPoint("CENTER")
        frame:SetAttribute("unit", "raid7")
        A_Admin.SetMouseOverFrame(frame)
        assert(not UnitExists("mouseover"), "only a protected frame has a mouseover unit")

        A_Admin.SetFrameProtected("RaidRosterHovered", true)
        A_Admin.SetMouseOverFrame(frame)
        assert(UnitExists("mouseover") and UnitIsUnit("mouseover", "raid7"))
        assert(UnitName("mouseover") == UnitName("raid7"))
        assert(SecureCmdOptionParse("[@mouseover,help,nodead] yes; no") == "yes")
    "#);
}

#[test]
fn a_removed_member_takes_its_role_along() {
    run(r#"
        A_Admin.SetRaidSize(10)
        local healer = UnitName("raid7")
        assert(UnitGroupRolesAssigned("raid7") == "HEALER")
        C_PartyInfo.UninviteUnit(UnitName("raid2"))
        assert(GetNumGroupMembers() == 9 and UnitName("raid6") == healer)
        assert(UnitGroupRolesAssigned("raid6") == "HEALER")
        assert(not UnitInRange("raid8") and UnitInRange("raid9"))
    "#);
}

#[test]
fn a_regrown_party_has_different_members() {
    run(r#"
        A_Admin.SetPartySize(4)
        local before = UnitName("party4")
        A_Admin.SetPartySize(0)
        A_Admin.SetPartySize(4)
        assert(before and UnitName("party4") == before and UnitName("party1") ~= UnitName("party2"))
    "#);
}
