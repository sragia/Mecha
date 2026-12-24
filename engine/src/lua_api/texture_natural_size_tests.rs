use crate::lua_api::WowLuaEnv;

/// A 200 by 30 box, and the image `Interface\AddOns\Test\strip` of 64 by 4.
fn box_with_strip() -> (WowLuaEnv, tempfile::TempDir) {
    let folder = tempfile::TempDir::new().unwrap();
    std::fs::create_dir(folder.path().join("Test")).unwrap();
    image::RgbaImage::new(64, 4)
        .save(folder.path().join("Test/strip.png"))
        .unwrap();
    let env = WowLuaEnv::new().unwrap();
    env.state().borrow_mut().addon_base_paths = vec![folder.path().to_path_buf()];
    env.exec(
        r#"STRIP = "Interface\\AddOns\\Test\\strip"
        box = CreateFrame("Frame", nil, UIParent)
        box:SetSize(200, 30)
        box:SetPoint("CENTER")
        function new(...)
            local texture = box:CreateTexture()
            for _, point in ipairs({...}) do texture:SetPoint(point) end
            return texture
        end
        function sizes(texture)
            local left, _, width, height = texture:GetRect()
            local w, h = texture:GetSize()
            return ("%g %g %s %s"):format(w, h, tostring(left and width), tostring(left and height))
        end"#,
    )
    .unwrap();
    (env, folder)
}

fn sizes(env: &WowLuaEnv, name: &str) -> String {
    env.eval(&format!("return sizes({name})")).unwrap()
}

/// The cases of `natural.*` and `natural-loaded.*` that the client has measured.
#[test]
fn a_texture_takes_the_missing_sizes_from_its_file() {
    let (env, _folder) = box_with_strip();
    env.exec(
        r#"center = new("CENTER") center:SetTexture(STRIP)
        loose = new() loose:SetTexture(STRIP)
        wide = new("LEFT", "RIGHT") wide:SetTexture(STRIP)
        narrow = new("CENTER") narrow:SetTexture(STRIP) narrow:SetWidth(20)
        cropped = new("CENTER") cropped:SetTexture(STRIP) cropped:SetTexCoord(0, 0.5, 0, 0.5)"#,
    )
    .unwrap();
    for (name, before) in [
        ("center", "0 0 nil nil"),
        ("loose", "0 0 nil nil"),
        ("wide", "0 0 nil nil"),
        ("narrow", "20 0 nil nil"),
        ("cropped", "0 0 nil nil"),
    ] {
        assert_eq!(
            sizes(&env, name),
            before,
            "{name} before its file is loaded"
        );
    }
    env.fire_on_update(0.01).unwrap();
    for (name, after) in [
        ("center", "64 4 64 4"),
        ("loose", "64 4 nil nil"),
        ("wide", "200 4 200 4"),
        ("narrow", "20 4 20 4"),
        ("cropped", "64 4 64 4"),
    ] {
        assert_eq!(sizes(&env, name), after, "{name}");
    }
}

/// Lua advances the frames of a manual clock itself, on another path than the host.
#[test]
fn a_frame_of_the_manual_clock_loads_files_too() {
    let (env, _folder) = box_with_strip();
    env.exec(
        r#"A_Admin.SetManualClock(1)
        texture = new("CENTER") texture:SetTexture(STRIP)
        before = sizes(texture)
        A_Admin.AdvanceTime(0.01)"#,
    )
    .unwrap();
    assert_eq!(env.eval::<String>("return before").unwrap(), "0 0 nil nil");
    assert_eq!(sizes(&env, "texture"), "64 4 64 4");
}

#[test]
fn a_loaded_file_and_a_color_have_their_size_at_once() {
    let (env, _folder) = box_with_strip();
    env.exec(r#"first = new() first:SetTexture(STRIP)"#)
        .unwrap();
    env.fire_on_update(0.01).unwrap();
    env.exec(
        r#"second = new("CENTER") second:SetTexture(STRIP)
        color = new("CENTER") color:SetColorTexture(1, 1, 1)"#,
    )
    .unwrap();
    assert_eq!(sizes(&env, "second"), "64 4 64 4");
    assert_eq!(sizes(&env, "color"), "1 1 1 1");
    env.exec("second:SetTexture(nil)").unwrap();
    assert_eq!(sizes(&env, "second"), "0 0 nil nil");
}

/// `natural.atlas` and `natural.left-right-atlas`: the size of the whole sheet, once it is
/// loaded.
#[test]
fn an_atlas_has_the_size_of_its_sheet() {
    let (env, _folder) = box_with_strip();
    let sheet = crate::texture::TextureData {
        width: 8,
        height: 4,
        pixels: vec![0; 8 * 4 * 4].into(),
    };
    let textures = env.state().borrow().texture_manager();
    textures
        .borrow_mut()
        .insert_test_texture(r"Interface\common\commonicons", sheet);
    env.exec(
        r#"center = new("CENTER") center:SetAtlas("common-icon-checkmark")
        wide = new("LEFT", "RIGHT") wide:SetAtlas("common-icon-checkmark")"#,
    )
    .unwrap();
    assert_eq!(sizes(&env, "center"), "0 0 nil nil");
    env.fire_on_update(0.01).unwrap();
    assert_eq!(sizes(&env, "center"), "8 4 8 4");
    assert_eq!(sizes(&env, "wide"), "200 4 200 4");
}

/// Five seconds after login the client had not loaded an icon that hidden textures name.
#[test]
fn a_file_loads_when_a_texture_shows_it() {
    let (env, _folder) = box_with_strip();
    env.exec(r#"hidden = new("CENTER") hidden:SetTexture(STRIP) hidden:Hide()"#)
        .unwrap();
    env.fire_on_update(0.01).unwrap();
    env.exec(r#"early = new("CENTER") early:SetTexture(STRIP) early:Hide()"#)
        .unwrap();
    assert_eq!(sizes(&env, "early"), "0 0 nil nil");
    env.exec(r#"hidden:Show() late = new("CENTER") late:SetTexture(STRIP)"#)
        .unwrap();
    assert_eq!(sizes(&env, "late"), "64 4 64 4");
}

#[test]
fn anchors_and_sizes_win_over_the_file() {
    let (env, _folder) = box_with_strip();
    env.exec(
        r#"full = new() full:SetTexture(STRIP) full:SetAllPoints()
        moved = new("CENTER") moved:SetTexture(STRIP)
        next = CreateFrame("Frame", nil, box)
        next:SetSize(5, 5)
        next:SetPoint("LEFT", moved, "RIGHT")"#,
    )
    .unwrap();
    env.fire_on_update(0.01).unwrap();
    assert_eq!(sizes(&env, "full"), "200 30 200 30");
    // What is anchored to the texture follows its size.
    let gap: f64 = env.eval("return next:GetLeft() - box:GetLeft()").unwrap();
    assert_eq!(gap, 132.0);
    env.exec("moved:SetSize(10, 10)").unwrap();
    assert_eq!(sizes(&env, "moved"), "10 10 10 10");
    env.exec("full:ClearAllPoints() full:SetPoint('LEFT')")
        .unwrap();
    assert_eq!(sizes(&env, "full"), "64 4 64 4");
}

/// XML does not fix the size that it finds in the file.
#[test]
fn a_texture_from_xml_follows_a_new_file() {
    let (env, folder) = box_with_strip();
    let addon = folder.path().join("Test");
    image::RgbaImage::new(8, 16)
        .save(addon.join("tall.png"))
        .unwrap();
    std::fs::write(addon.join("Test.toc"), "## Interface: 120200\ntest.xml\n").unwrap();
    std::fs::write(
        addon.join("test.xml"),
        r#"<Ui><Frame name="Owner" parent="UIParent">
            <Size x="200" y="30"/>
            <Anchors><Anchor point="CENTER"/></Anchors>
            <Layers><Layer><Texture name="Picture" file="Interface\AddOns\Test\strip">
                <Anchors><Anchor point="CENTER"/></Anchors>
            </Texture></Layer></Layers>
        </Frame></Ui>"#,
    )
    .unwrap();
    crate::loader::load_addon(&env.loader_env(), &addon.join("Test.toc")).unwrap();
    env.fire_on_update(0.01).unwrap();
    assert_eq!(sizes(&env, "Picture"), "64 4 64 4");
    env.exec(r#"Picture:SetTexture("Interface\\AddOns\\Test\\tall")"#)
        .unwrap();
    env.fire_on_update(0.01).unwrap();
    assert_eq!(sizes(&env, "Picture"), "8 16 8 16");
}
