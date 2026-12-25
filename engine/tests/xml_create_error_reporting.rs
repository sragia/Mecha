//! An error in the `OnLoad` of a nested template frame is reported once and stops nothing else.

use std::fs;

use wow_ui_sim::loader::load_addon;
use wow_ui_sim::lua_api::WowLuaEnv;
use wow_ui_sim::xml::clear_templates;

#[test]
fn an_on_load_error_of_a_nested_child_is_reported_and_the_frames_are_completed() {
    clear_templates();
    let directory = tempfile::tempdir().unwrap();
    let addon = directory.path().join("NestedCreateError");
    fs::create_dir(&addon).unwrap();
    fs::write(
        addon.join("NestedCreateError.lua"),
        r#"
        FailingChildMixin = {}
        function FailingChildMixin:OnLoad()
            error('Missing FileName or FilePath')
        end
        "#,
    )
    .unwrap();
    fs::write(
        addon.join("NestedCreateError.xml"),
        r#"<Ui>
            <Frame name="NestedErrorTemplate" virtual="true">
                <Frames>
                    <Frame parentKey="NestedChild" mixin="FailingChildMixin">
                        <Scripts><OnLoad method="OnLoad"/></Scripts>
                    </Frame>
                    <Frame parentKey="LaterChild"/>
                </Frames>
            </Frame>
            <Frame name="NestedErrorRoot" parent="UIParent">
                <Frames>
                    <Frame parentKey="Broken" parentArray="BrokenChildren"
                        inherits="NestedErrorTemplate"/>
                </Frames>
            </Frame>
        </Ui>"#,
    )
    .unwrap();
    let toc = addon.join("NestedCreateError.toc");
    fs::write(
        &toc,
        "## Title: Nested create error probe\nNestedCreateError.lua\nNestedCreateError.xml\n",
    )
    .unwrap();

    let env = WowLuaEnv::new().unwrap();
    let loaded = load_addon(&env.loader_env(), &toc).unwrap();
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let complete: bool = env
        .eval(
            r#"
            local broken = NestedErrorRoot.Broken
            return NestedErrorRoot.BrokenChildren[1] == broken
                and broken.NestedChild ~= nil and broken.LaterChild ~= nil
            "#,
        )
        .unwrap();
    assert!(
        complete,
        "the error must not stop the creation of the frames"
    );
    let state = env.state();
    let state = state.borrow();
    assert_eq!(state.lua_errors.len(), 1, "{:?}", state.lua_errors);
    assert!(state.lua_errors[0].contains("Missing FileName or FilePath"));
    let addon = state.lua_error_records[0].addon_name.as_deref();
    assert_eq!(addon, Some("NestedCreateError"));
}
