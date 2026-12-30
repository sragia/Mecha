use wow_ui_sim::lua_api::WowLuaEnv;

#[test]
fn get_totem_info_defaults_to_no_active_totem() {
    let env = WowLuaEnv::new().expect("Failed to create Lua environment");
    if cfg!(feature = "retail-12-2-0") {
        env.exec("EMPTY_NAME = ''").unwrap();
    }
    let result: String = env
        .eval(
            r#"
            local haveTotem, name, startTime, duration, icon = GetTotemInfo(1)
            if haveTotem ~= false then return "active" end
            -- 12.2 gives an empty name for an empty slot (measured), the other clients nil.
            if name ~= EMPTY_NAME then return "name" end
            if startTime ~= 0 then return "start" end
            if duration ~= 0 then return "duration" end
            if icon ~= nil then return "icon" end
            return "ok"
            "#,
        )
        .unwrap();
    assert_eq!(result, "ok");
}
