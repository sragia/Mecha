#![cfg(all(
    feature = "retail-12-0-5",
    any(feature = "profile-retail", feature = "client-ptr")
))]

use wow_ui_sim::lua_api::WowLuaEnv;

fn create_named_unit_env() -> WowLuaEnv {
    let env = WowLuaEnv::new().expect("create UnitName test environment");
    env.exec(
        r#"
        A_Admin.SetPlayerName('UnitName Fixture Player')
        A_Admin.SetTarget('UnitName Fixture Target', 63, 1, true)
        assert(UnitExists('target'), 'fixture must create an actual target')
        "#,
    )
    .expect("populate test-local player and target");
    env
}

#[test]
fn unit_name_secret_tokens_public_names_and_provider_arity() {
    let env = create_named_unit_env();
    env.exec(
        r#"
        assert(UnitName('player') == 'UnitName Fixture Player')
        assert(UnitName('target') == 'UnitName Fixture Target')
        -- Name and realm, also in 12.2.0.71601.
        assert(select('#', UnitName('player')) == 2)
        assert(select('#', UnitName('target')) == 2)
        local playerName, playerServer = UnitName('player')
        local targetName, targetServer = UnitName('target')
        assert(playerName == 'UnitName Fixture Player' and playerServer == nil)
        assert(targetName == 'UnitName Fixture Target' and targetServer == nil)
        "#,
    )
    .expect("ordinary UnitName queries retain names and current provider arity");
}

#[test]
fn unit_name_secret_tokens_give_secret_names_to_secure_code() {
    let env = create_named_unit_env();
    env.exec(
        r#"
        assert(debug.getstacktaint() == nil, 'fixture must start secure')
        local playerToken = secretwrap('player')
        local targetToken = secretwrap('target')
        assert(issecretvalue(playerToken) and issecretvalue(targetToken))
        -- 12.2 documents UnitName as AllowedWhenTainted.
        for _, row in ipairs({{playerToken, 'UnitName Fixture Player'}, {targetToken, 'UnitName Fixture Target'}}) do
            local name = UnitName(row[1])
            assert(issecretvalue(name) and secretunwrap(name) == row[2])
            assert(debug.getstacktaint() == nil, 'the call must preserve the secure caller')
        end
        "#,
    )
    .expect("secure UnitName caller gets secret names for secret tokens");
}

#[test]
fn unit_name_secret_tokens_give_opaque_names_to_tainted_code() {
    let env = create_named_unit_env();
    env.exec(
        r#"
        local playerToken = secretwrap('player')
        local targetToken = secretwrap('target')
        assert(issecretvalue(playerToken) and issecretvalue(targetToken))
        local function addonCaller()
            assert(debug.getstacktaint() == 'UnitNameTokenFixtureAddon')
            for _, token in ipairs({playerToken, targetToken}) do
                local name = UnitName(token)
                assert(issecretvalue(name) and not pcall(secretunwrap, name))
                assert(debug.getstacktaint() == 'UnitNameTokenFixtureAddon')
            end

            local publicPlayerToken = 'player'
            local publicTargetToken = 'target'
            assert(not issecretvalue(publicPlayerToken) and not issecretvalue(publicTargetToken))
            local playerOk, playerName = pcall(UnitName, publicPlayerToken)
            local targetOk, targetName = pcall(UnitName, publicTargetToken)
            assert(playerOk and playerName == 'UnitName Fixture Player')
            assert(targetOk and targetName == 'UnitName Fixture Target')
            assert(debug.getstacktaint() == 'UnitNameTokenFixtureAddon')
        end
        debug.setobjecttaint(addonCaller, 'UnitNameTokenFixtureAddon')
        addonCaller()
        "#,
    )
    .expect("tainted UnitName caller retains taint and accepts public token controls");
}
