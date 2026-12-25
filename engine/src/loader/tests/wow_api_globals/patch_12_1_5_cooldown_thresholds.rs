use crate::lua_api::WowLuaEnv;

/// The 12.2 client starts with two minutes (wowless).
#[test]
fn cooldown_threshold_abbrev_default_and_round_trip() {
    let env = WowLuaEnv::new().unwrap();
    let is_12_2 = crate::client_profile::is_active_retail_12_2_0();
    env.exec(&format!("default = {}", if is_12_2 { 120 } else { 0 }))
        .unwrap();
    env.exec(
        r#"
        local cd = CreateFrame("Cooldown")
        assert(type(cd.GetCountdownAbbrevThreshold) == "function")
        assert(cd:GetCountdownAbbrevThreshold() == default)
        cd:SetCountdownAbbrevThreshold(5.25)
        assert(cd:GetCountdownAbbrevThreshold() == 5.25)
        cd:SetCountdownAbbrevThreshold(0)
        assert(cd:GetCountdownAbbrevThreshold() == 0)
    "#,
    )
    .unwrap();
}

#[test]
fn cooldown_threshold_milliseconds_default_and_round_trip() {
    let env = WowLuaEnv::new().unwrap();
    env.exec(
        r#"
        local cd = CreateFrame("Cooldown")
        local other = CreateFrame("Cooldown")
        assert(type(cd.SetCountdownMillisecondsThreshold) == "function")
        assert(type(cd.GetCountdownMillisecondsThreshold) == "function")
        assert(cd:GetCountdownMillisecondsThreshold() == 0)
        cd:SetCountdownAbbrevThreshold(5.25)
        cd:SetCountdownMillisecondsThreshold(1.5)
        assert(cd:GetCountdownMillisecondsThreshold() == 1.5)
        assert(cd:GetCountdownAbbrevThreshold() == 5.25)
        assert(other:GetCountdownMillisecondsThreshold() == 0)
        cd:SetCountdownMillisecondsThreshold(0)
        assert(cd:GetCountdownMillisecondsThreshold() == 0)
    "#,
    )
    .unwrap();
}
