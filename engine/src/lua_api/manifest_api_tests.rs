use crate::lua_api::WowLuaEnv;

#[test]
fn a_stub_returns_documented_types_and_records_the_call() {
    let env = WowLuaEnv::new().unwrap();
    let (kind, count): (String, f64) = env
        .eval(
            "local points = C_LegacySystem.GetCurrentLegacyPoints()
             return type(points),
                 A_Admin.GetUnmodelledCalls()['C_LegacySystem.GetCurrentLegacyPoints'].count",
        )
        .unwrap();
    assert_eq!((kind.as_str(), count), ("number", 1.0));
}

#[test]
fn functions_with_a_model_are_not_listed_as_unmodelled() {
    let env = WowLuaEnv::new().unwrap();
    let listed: String = env
        .eval(
            "local unmodelled, listed = A_Admin.GetUnmodelledFunctions(), {}
             for _, name in ipairs({
                 'C_LegacySystem.GetCurrentLegacyPoints', 'AttackTarget', 'CastSpellByName',
                 'SetBinding', 'TargetUnit', 'UseAction', 'date', 'debuglocals', 'debugstack',
                 'xpcall',
             }) do
                 if unmodelled[name] then
                     listed[#listed + 1] = name
                 end
             end
             return table.concat(listed, ',')",
        )
        .unwrap();
    assert_eq!(listed, "C_LegacySystem.GetCurrentLegacyPoints");
}

#[test]
fn undocumented_names_stay_absent() {
    let env = WowLuaEnv::new().unwrap();
    let absent: bool = env
        .eval("return C_MechaNoSuchNamespace == nil and C_Spell.MechaNoSuchFunction == nil")
        .unwrap();
    assert!(absent);
}

#[test]
fn hooksecurefunc_refuses_functions_without_secure_hooks() {
    let env = WowLuaEnv::new().unwrap();
    let hooked: String = env
        .eval(
            "local accepted = {}
             for _, name in ipairs({ 'pcall', 'select', 'issecretvalue', 'Mixin' }) do
                 if pcall(hooksecurefunc, name, function() end) then
                     accepted[#accepted + 1] = name
                 end
             end
             if pcall(hooksecurefunc, C_RestrictedActions, 'CheckAllowProtectedFunctions', print) then
                 accepted[#accepted + 1] = 'CheckAllowProtectedFunctions'
             end
             if not pcall(hooksecurefunc, 'GetTime', function() end) then
                 accepted[#accepted + 1] = 'GetTime refused'
             end
             return table.concat(accepted, ',')",
        )
        .unwrap();
    assert_eq!(hooked, "");
}

#[test]
fn setfenv_refuses_a_hooked_function_and_keeps_its_levels() {
    let env = WowLuaEnv::new().unwrap();
    let (refused, value): (bool, f64) = env
        .eval(
            "function Hooked() end
             hooksecurefunc('Hooked', function() end)
             local refused = not pcall(setfenv, Hooked, {})
             local function read() setfenv(1, { x = 7 }) return x end
             return refused, read()",
        )
        .unwrap();
    assert!(refused);
    assert_eq!(value, 7.0);
}
