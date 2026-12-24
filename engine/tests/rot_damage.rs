//! `A_Admin.SetRotDamage`: simulator behaviour, not the client's.

use wow_ui_sim::lua_api::WowLuaEnv;

const SETUP: &str = r#"
A_Admin.SetManualClock(0)
A_Admin.SetPartySize(2)
A_Admin.SetPlayerHealth(1000, 1000)
for index = 1, 2 do A_Admin.SetPartyMemberHealth(index, 1000, 1000) end
Seen = {}
local frame = CreateFrame("Frame")
for _, event in ipairs({ "UNIT_HEALTH", "UNIT_FLAGS", "PARTY_MEMBER_DISABLE", "PARTY_MEMBER_ENABLE" }) do
    frame:RegisterEvent(event)
end
frame:SetScript("OnEvent", function(_, event, unit)
    local key = event .. " " .. unit
    Seen[key] = (Seen[key] or 0) + 1
end)
function Advance(seconds)
    for _ = 1, seconds do A_Admin.AdvanceTime(1) end
end
"#;

fn env() -> WowLuaEnv {
    let env = WowLuaEnv::new().unwrap();
    env.exec(SETUP).unwrap();
    env
}

#[test]
fn each_tick_hits_the_player_and_the_party() {
    env()
        .exec(
            r#"
            A_Admin.SetRotDamage(3)
            Advance(1)
            assert(UnitHealth("player") == 1000)
            Advance(4)
            for _, unit in ipairs({ "player", "party1", "party2" }) do
                local health = UnitHealth(unit)
                assert(health < 1000 and health >= 900, unit .. " " .. health)
                assert(Seen["UNIT_HEALTH " .. unit] == 2, unit)
            end
            assert(not Seen["UNIT_FLAGS party1"])
            "#,
        )
        .unwrap();
}

#[test]
fn level_zero_changes_nothing() {
    env()
        .exec(
            r#"
            Advance(10)
            assert(UnitHealth("player") == 1000 and next(Seen) == nil)
            A_Admin.SetRotDamage(2)
            Advance(5)
            local health = UnitHealth("player")
            assert(health < 1000)
            A_Admin.SetRotDamage(0)
            Advance(10)
            assert(UnitHealth("player") == health)
            assert(not pcall(A_Admin.SetRotDamage, 5))
            "#,
        )
        .unwrap();
}

#[test]
fn the_player_survives_alone_and_heals() {
    env()
        .exec(
            r#"
            A_Admin.SetPartySize(0)
            A_Admin.SetRotDamage(4)
            local lowest, healed, previous = 1000, false, 1000
            for _ = 1, 200 do
                A_Admin.AdvanceTime(1)
                local health = UnitHealth("player")
                lowest = math.min(lowest, health)
                healed = healed or health > previous
                previous = health
            end
            assert(lowest >= 50 and lowest < 200, lowest)
            assert(healed and not UnitIsDead("player"))
            assert(not Seen["UNIT_HEALTH party1"])
            "#,
        )
        .unwrap();
}

#[test]
fn a_party_member_dies_and_comes_back() {
    env()
        .exec(
            r#"
            A_Admin.SetPartyMemberHealth(1, 10, 1000)
            A_Admin.SetRotDamage(4)
            Advance(3)
            assert(UnitIsDead("party1") and UnitHealth("party1") == 0)
            assert(Seen["UNIT_FLAGS party1"] == 1 and Seen["PARTY_MEMBER_DISABLE party1"] == 1)
            Advance(27)
            assert(UnitIsDead("party1"))
            Advance(3)
            assert(not UnitIsDead("party1"))
            assert(Seen["UNIT_FLAGS party1"] == 2 and Seen["PARTY_MEMBER_ENABLE party1"] == 1)
            "#,
        )
        .unwrap();
}

#[test]
fn a_run_repeats_exactly() {
    let run = || -> String {
        let env = env();
        env.exec("A_Admin.SetRotDamage(2) Advance(40)").unwrap();
        env.eval(r#"return UnitHealth("player") .. " " .. UnitHealth("party1")"#)
            .unwrap()
    };
    assert_eq!(run(), run());
}
