//! Small addons that a test writes itself, and code that runs as an addon's.

use wow_ui_sim::loader::{LoadResult, load_addon};
use wow_ui_sim::lua_api::WowLuaEnv;

/// The name of the addon and of its folder.
pub const NAME: &str = "TestAddon";

/// Write an addon into a temporary folder and load it. `toc` lists its files.
#[track_caller]
pub fn load(env: &WowLuaEnv, toc: &str, files: &[(&str, &str)]) -> LoadResult {
    let root = tempfile::tempdir().expect("temporary folder");
    let folder = root.path().join(NAME);
    std::fs::create_dir(&folder).expect("addon folder");
    for (name, content) in files {
        std::fs::write(folder.join(name), content).expect("addon file");
    }
    let path = folder.join(format!("{NAME}.toc"));
    std::fs::write(&path, toc).expect("addon TOC");
    load_addon(&env.loader_env(), &path).expect("load the addon")
}

/// Load an XML file with these elements. Nothing may be wrong with it.
#[track_caller]
pub fn load_xml(env: &WowLuaEnv, elements: &str) {
    let xml = format!("<Ui>{elements}</Ui>");
    let result = load(env, "Test.xml\n", &[("Test.xml", &xml)]);
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

/// Run Lua code as the client. In it, `addon(f, ...)` calls `f` as code of the addon,
/// `join(...)` makes one text of its arguments and `expect(wanted, got)` compares two texts.
#[track_caller]
pub fn check(env: &WowLuaEnv, script: &str) {
    let helpers = r#"
        local function addon(f, ...)
            debug.setobjecttaint(f, "TestAddon")
            return f(...)
        end
        local function join(...)
            local parts = { ... }
            for index = 1, select('#', ...) do parts[index] = tostring(parts[index]) end
            return table.concat(parts, " ")
        end
        local function expect(wanted, got)
            if tostring(got) ~= wanted then
                error(("%s, not %s"):format(tostring(got), wanted), 2)
            end
        end
    "#;
    if let Err(error) = env.exec(&format!("{helpers}{script}")) {
        panic!("{error}");
    }
}
