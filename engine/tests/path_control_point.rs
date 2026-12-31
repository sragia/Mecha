//! The points of Path animations and the ways that NONE and SMOOTH take through them, measured in
//! 12.2.0.71601 with `/pathcard`. The way starts at the region's own place.
#![cfg(feature = "retail-12-0-0")]

use wow_ui_sim::LayoutRect;
use wow_ui_sim::layout::compute_frame_rect;
use wow_ui_sim::loader::load_addon;
use wow_ui_sim::lua_api::WowLuaEnv;

fn new_env() -> WowLuaEnv {
    let env = WowLuaEnv::new().unwrap();
    env.exec(
        r#"
        function near(actual, expected)
            assert(math.abs(actual - expected) < 0.00001,
                tostring(actual) .. " differs from " .. tostring(expected))
        end
        function point_offset(point, x, y)
            assert(select('#', point:GetOffset()) == 2)
            local actualX, actualY = point:GetOffset()
            near(actualX, x)
            near(actualY, y)
        end
        "#,
    )
    .unwrap();
    env
}

fn create_path_scene(env: &WowLuaEnv) {
    env.exec(
        r#"
        owner = CreateFrame('Frame', 'PathStageOwner', UIParent)
        owner:SetSize(120, 80)
        owner:SetPoint('TOPLEFT', UIParent, 'TOPLEFT', 100, -100)
        owner.Icon = owner:CreateTexture('PathStageIcon')
        owner.Icon:SetSize(20, 20)
        owner.Icon:SetPoint('TOPLEFT', owner, 'TOPLEFT', 40, -30)
        owner.Other = owner:CreateTexture('PathStageOther')
        owner.Other:SetSize(20, 20)
        owner.Other:SetPoint('TOPLEFT', owner, 'TOPLEFT', 70, -30)
        group = owner:CreateAnimationGroup()
        path = group:CreateAnimation('Path')
        path:SetChildKey('Icon')
        path:SetDuration(2)
        group:SetLooping('NONE')
        "#,
    )
    .unwrap();
}

fn frame_rect(env: &WowLuaEnv, name: &str) -> LayoutRect {
    let state = env.state().borrow();
    let id = state.widgets.get_id_by_name(name).unwrap();
    compute_frame_rect(&state.widgets, id, 1024.0, 768.0)
}

/// How far animations move a region, right and up. They change the picture only: the layout of the
/// region, and of what is anchored to it, stays.
fn moved(env: &WowLuaEnv, name: &str) -> [f32; 2] {
    let state = env.state().borrow();
    let id = state.widgets.get_id_by_name(name).unwrap();
    let [x, y] = state.widgets.drawn_offset(id);
    [x, -y]
}

fn assert_moved(env: &WowLuaEnv, name: &str, expected: [f32; 2]) {
    let actual = moved(env, name);
    let close = |axis: usize| (actual[axis] - expected[axis]).abs() < 0.0001;
    assert!(close(0) && close(1), "{name}: {actual:?} {expected:?}");
}

/// What `/pathcard` and `/pathcard 2` showed in 12.2.0.71601: the orders that four points ask for
/// when they are created, those of a later `SetOrder`, and then `GetControlPoints` as
/// "point:order" with `GetMaxControlPointOrder`. A dash is no order.
const MEASURED_ORDERS: &[(&str, &str, &str)] = &[
    ("1 3 2 4", "- - - -", "4:4 3:2 1:1 2:3 max 3"),
    ("2 1 4 3", "- - - -", "1:2 2:3 3:4 4:5 max 5"),
    ("2 3 1 4", "- - - -", "1:2 2:3 3:4 4:5 max 5"),
    ("3 1 4 2", "- - - -", "1:3 2:4 3:5 4:6 max 6"),
    ("4 1 3 2", "- - - -", "1:4 2:5 3:6 4:7 max 7"),
    ("1 2 3 4", "- - - -", "4:4 3:3 1:1 2:2 max 2"),
    ("10 20 30 40", "- - - -", "4:40 3:30 1:10 2:20 max 20"),
    ("1 1 2 2", "- - - -", "1:1 2:2 3:3 4:4 max 4"),
    ("1 2 2 3", "- - - -", "1:1 2:2 3:3 4:4 max 4"),
    ("2 2 2 2", "- - - -", "1:2 2:3 3:4 4:5 max 5"),
    ("1 - 2 -", "- - - -", "1:1 2:2 3:3 4:4 max 4"),
    ("- - - -", "- - - -", "1:99 max 99"),
    ("- - - -", "4 3 2 1", "1:4 2:5 3:6 4:7 max 7"),
    ("- - - -", "2 1 4 3", "1:2 4:3 2:4 3:5 max 5"),
    ("- - - -", "1 1 2 2", "2:1 4:2 3:3 1:4 max 4"),
    ("- - - -", "- - - 1", "4:1 1:99 max 99"),
    ("1 2 3 4", "1 2 3 4", "4:4 3:3 1:1 2:2 max 2"),
    ("1 2 3 4", "4 3 2 1", "1:4 2:5 3:6 4:7 max 7"),
    ("4 3 2 1", "- - - -", "1:4 2:5 3:6 4:7 max 7"),
    ("0 1 2 3", "- - - -", "4:3 3:2 1:0 2:1 max 1"),
    // Page 1 showed only the way, without the orders.
    ("- - - -", "1 2 3 4", "1:1 2:2 3:3 4:4 max 4"),
];

#[test]
fn path_points_take_the_orders_that_the_client_gives_them() {
    let env = new_env();
    create_path_scene(&env);
    for (created, set, expected) in MEASURED_ORDERS {
        let answer: String = env
            .eval(&format!(
                r#"return (function()
                local path, made = group:CreateAnimation("Path"), {{}}
                for order in ("{created}"):gmatch("%S+") do
                    made[#made + 1] = path:CreateControlPoint(nil, nil, tonumber(order))
                    made[#made]:SetOffset(#made, 0)
                end
                local index = 0
                for order in ("{set}"):gmatch("%S+") do
                    index = index + 1
                    if tonumber(order) then made[index]:SetOrder(tonumber(order)) end
                end
                local all = {{}}
                for _, point in ipairs({{ path:GetControlPoints() }}) do
                    all[#all + 1] = point:GetOffset() .. ":" .. point:GetOrder()
                end
                return table.concat(all, " ") .. " max " .. path:GetMaxControlPointOrder()
                end)()"#
            ))
            .unwrap();
        assert_eq!(answer, *expected, "created {created}, set {set}");
    }
}

#[test]
fn path_xml_declared_points_reach_public_queries_and_none_playback() {
    let env = new_env();
    let addon = tempfile::tempdir().unwrap();
    std::fs::write(
        addon.path().join("PathStageXml.toc"),
        "## Title: PathStageXml\nPathStageXml.xml\n",
    )
    .unwrap();
    std::fs::write(
        addon.path().join("PathStageXml.xml"),
        r#"<Ui>
        <Frame name="PathStageXmlOwner" parent="UIParent">
            <Size x="20" y="20"/>
            <Anchors><Anchor point="TOPLEFT" relativeTo="UIParent"
                relativePoint="TOPLEFT" x="100" y="-100"/></Anchors>
            <Animations><AnimationGroup parentKey="Motion" looping="NONE">
                <Path parentKey="Route" curve="NONE" duration="2" order="1">
                    <ControlPoints>
                        <ControlPoint name="PathStageXmlFirst" offsetX="12" offsetY="-6"/>
                        <ControlPoint name="PathStageXmlSecond" offsetX="-20" offsetY="10"/>
                    </ControlPoints>
                </Path>
            </AnimationGroup></Animations>
        </Frame>
        </Ui>"#,
    )
    .unwrap();
    load_addon(&env.loader_env(), &addon.path().join("PathStageXml.toc")).unwrap();
    env.exec(
        r#"
        local route = PathStageXmlOwner.Motion.Route
        assert(route:GetCurveType() == 'NONE')
        assert(select('#', route:GetControlPoints()) == 2)
        local first, second = route:GetControlPoints()
        assert(first:GetName() == 'PathStageXmlFirst')
        assert(second:GetName() == 'PathStageXmlSecond')
        assert(first:GetOrder() == 0 and second:GetOrder() == 1)
        assert(route:GetMaxControlPointOrder() == 1)
        point_offset(first, 12, -6)
        point_offset(second, -20, 10)
        "#,
    )
    .unwrap();
    env.exec("PathStageXmlOwner.Motion:Play()").unwrap();
    assert_moved(&env, "PathStageXmlOwner", [0.0, 0.0]);
    env.fire_on_update(1.0).unwrap();
    assert_moved(&env, "PathStageXmlOwner", [12.0, -6.0]);
    env.fire_on_update(0.5).unwrap();
    assert_moved(&env, "PathStageXmlOwner", [-4.0, 2.0]);
    env.fire_on_update(1.0).unwrap();
    env.exec("assert(not PathStageXmlOwner.Motion:IsPlaying())")
        .unwrap();
    assert_moved(&env, "PathStageXmlOwner", [0.0, 0.0]);
}

#[test]
fn path_none_walks_supplied_points_without_moving_owner_or_sibling() {
    let env = new_env();
    create_path_scene(&env);
    env.exec(
        r#"
        path:SetCurveType('NONE')
        path:SetSmoothing('NONE')
        assert(path:GetCurveType() == 'NONE')
        assert(path:GetTarget() == owner.Icon)
        local first = path:CreateControlPoint(nil, nil, 1)
        first:SetOffset(10, -4)
        local middle = path:CreateControlPoint()
        middle:SetOffset(30, 8)
        local last = path:CreateControlPoint()
        last:SetOffset(-10, 20)
        "#,
    )
    .unwrap();
    let layout = frame_rect(&env, "PathStageIcon");
    env.exec("group:Play()").unwrap();
    assert_moved(&env, "PathStageIcon", [0.0, 0.0]);
    for expected in [[7.5, -3.0], [20.0, 2.0], [20.0, 11.0]] {
        env.fire_on_update(0.5).unwrap();
        env.exec("assert(group:IsPlaying())").unwrap();
        assert_moved(&env, "PathStageIcon", expected);
        assert_eq!(frame_rect(&env, "PathStageIcon"), layout);
        assert_moved(&env, "PathStageOwner", [0.0, 0.0]);
        assert_moved(&env, "PathStageOther", [0.0, 0.0]);
    }
}

#[test]
fn path_smooth_uses_declared_catmull_rom_geometry_through_supplied_points() {
    let env = new_env();
    create_path_scene(&env);
    env.exec(
        r#"
        path:SetCurveType('SMOOTH')
        assert(path:GetCurveType() == 'SMOOTH')
        for order, offset in ipairs({{10, 10}, {20, 0}}) do
            local point = path:CreateControlPoint(nil, nil, order)
            point:SetOffset(offset[1], offset[2])
        end
        "#,
    )
    .expect("SMOOTH configuration, not a NONE substitution");
    env.exec("group:Play()").unwrap();
    assert_moved(&env, "PathStageIcon", [0.0, 0.0]);
    for expected in [[5.0, 6.25], [10.0, 10.0], [15.0, 6.25]] {
        env.fire_on_update(0.5).unwrap();
        assert_moved(&env, "PathStageIcon", expected);
        assert_moved(&env, "PathStageOwner", [0.0, 0.0]);
        assert_moved(&env, "PathStageOther", [0.0, 0.0]);
    }
    env.exec("group:Stop()").unwrap();
    assert_moved(&env, "PathStageIcon", [0.0, 0.0]);
}

#[cfg(any(
    feature = "client-retail",
    feature = "client-ptr",
    feature = "client-wowforever"
))]
fn read_selected_template_source(addon_name: &str, template_name: &str) -> String {
    let ui_dir = wow_ui_sim::paths::default_blizzard_ui_addons_path()
        .expect("active profile cache required");
    let addon_dir = ui_dir.join(addon_name);
    let toc_path =
        wow_ui_sim::loader::find_toc_file(&addon_dir).expect("selected bag-button TOC required");
    let toc = wow_ui_sim::toc::TocFile::from_file(&toc_path)
        .expect("selected bag-button TOC should parse");
    let template_declaration = format!("<ItemButton name=\"{template_name}\"");

    for relative_path in &toc.files {
        if relative_path
            .extension()
            .and_then(|extension| extension.to_str())
            != Some("xml")
        {
            continue;
        }

        let source_path = toc.addon_dir.join(relative_path);
        let source = std::fs::read_to_string(&source_path).unwrap_or_else(|error| {
            panic!(
                "could not read selected TOC file {}: {error}",
                source_path.display()
            )
        });
        if source.contains(&template_declaration) {
            return source;
        }
    }

    panic!(
        "selected TOC {} has no XML declaration for {template_name}",
        toc_path.display()
    );
}

#[cfg(any(
    feature = "client-retail",
    feature = "client-ptr",
    feature = "client-wowforever"
))]
#[test]
fn path_actual_cached_smooth_xml_configures_points_and_restores_playback() {
    let env = new_env();
    let source = read_selected_template_source(
        "Blizzard_MainMenuBarBagButtons",
        "BaseBagSlotButtonTemplate",
    );
    // Preserve the actual first Path element unchanged; unrelated template dependencies
    // are not this failure boundary. Assertions below observe configuration/layout.
    let template = source
        .find("<ItemButton name=\"BaseBagSlotButtonTemplate\"")
        .expect("cached bag-slot template");
    let template_end = template + source[template..].find("</ItemButton>").unwrap();
    let path_start = source[template..template_end]
        .find("<Path ")
        .expect("bag-slot Path fixture");
    let start = template + path_start;
    let end = start
        + source[start..]
            .find("</Path>")
            .expect("closed Path element")
        + "</Path>".len();
    let path_xml = &source[start..end];
    let addon = tempfile::tempdir().unwrap();
    std::fs::write(
        addon.path().join("SmoothVendor.toc"),
        "## Title: SmoothVendor\nSmoothVendor.xml\n",
    )
    .unwrap();
    std::fs::write(
        addon.path().join("SmoothVendor.xml"),
        format!(r#"<Ui><Frame name="SmoothVendorOwner" parent="UIParent">
        <Size x="20" y="20"/>
        <Anchors><Anchor point="TOPLEFT" relativeTo="UIParent" relativePoint="TOPLEFT" x="100" y="-100"/></Anchors>
        <Layers><Layer level="ARTWORK"><Texture name="SmoothVendorIcon" parentKey="AnimIcon" setAllPoints="true"/></Layer></Layers>
        <Animations><AnimationGroup parentKey="Motion" looping="NONE">{path_xml}</AnimationGroup></Animations>
        </Frame></Ui>"#),
    ).unwrap();
    load_addon(&env.loader_env(), &addon.path().join("SmoothVendor.toc")).unwrap();
    env.exec(
        r#"
        local route = SmoothVendorOwner.Motion:GetAnimations()
        assert(route:GetCurveType() == 'SMOOTH', 'actual XML curve survives setup')
        assert(select('#', route:GetControlPoints()) == 2, 'setup reaches both points')
        local first, second = route:GetControlPoints()
        point_offset(first, -15, 30)
        point_offset(second, -75, 60)
        assert(first:GetOrder() == 0 and second:GetOrder() == 1)
        "#,
    )
    .expect("actual SMOOTH XML must not abort configuration before its points");
    env.exec("SmoothVendorOwner.Motion:Play()").unwrap();
    assert_moved(&env, "SmoothVendorIcon", [0.0, 0.0]);
    env.fire_on_update(0.25).unwrap();
    assert_moved(&env, "SmoothVendorIcon", [-4.6875, 15.0]);
    env.fire_on_update(0.25).unwrap();
    assert_moved(&env, "SmoothVendorIcon", [-15.0, 30.0]);
    env.fire_on_update(0.5).unwrap();
    assert_moved(&env, "SmoothVendorIcon", [0.0, 0.0]);
}

#[test]
fn path_stop_and_natural_finish_restore_the_own_place() {
    let env = new_env();
    create_path_scene(&env);
    env.exec(
        r#"
        path:SetCurveType('NONE')
        path:SetSmoothing('NONE')
        local first = path:CreateControlPoint(nil, nil, 1)
        first:SetOffset(10, -4)
        local last = path:CreateControlPoint(nil, nil, 2)
        last:SetOffset(30, 8)
        "#,
    )
    .unwrap();
    env.exec("group:Play()").unwrap();
    env.fire_on_update(1.0).unwrap();
    assert_moved(&env, "PathStageIcon", [10.0, -4.0]);
    env.exec("group:Stop(); assert(not group:IsDone() and not group:IsPlaying())")
        .unwrap();
    assert_moved(&env, "PathStageIcon", [0.0, 0.0]);

    env.exec("group:Play()").unwrap();
    env.fire_on_update(1.5).unwrap();
    assert_moved(&env, "PathStageIcon", [20.0, 2.0]);
    env.fire_on_update(0.5).unwrap();
    env.exec("assert(not group:IsDone() and not group:IsPlaying())")
        .unwrap();
    assert_moved(&env, "PathStageIcon", [0.0, 0.0]);
}

#[test]
fn path_hiding_owner_subtree_stops_playback_and_restores_the_own_place() {
    let env = new_env();
    create_path_scene(&env);
    env.exec(
        r#"
        path:SetCurveType('NONE')
        path:SetSmoothing('NONE')
        local first = path:CreateControlPoint(nil, nil, 1)
        first:SetOffset(10, -4)
        local last = path:CreateControlPoint(nil, nil, 2)
        last:SetOffset(30, 8)
        assert(owner:IsVisible() and owner.Icon:IsVisible())
        "#,
    )
    .unwrap();
    env.exec("group:Play()").unwrap();
    env.fire_on_update(1.0).unwrap();
    env.exec("assert(group:IsPlaying())").unwrap();
    assert_moved(&env, "PathStageIcon", [10.0, -4.0]);
    env.exec(
        r#"
        owner:Hide()
        assert(not owner:IsShown())
        assert(not owner:IsVisible() and not owner.Icon:IsVisible())
        assert(not group:IsDone() and not group:IsPlaying())
        "#,
    )
    .unwrap();
    assert_moved(&env, "PathStageIcon", [0.0, 0.0]);
    env.exec(
        r#"
        group:Stop()
        assert(not owner:IsVisible() and not owner.Icon:IsVisible())
        assert(not group:IsDone() and not group:IsPlaying())
        "#,
    )
    .unwrap();
    assert_moved(&env, "PathStageIcon", [0.0, 0.0]);
}

#[test]
fn path_unknown_curve_token_is_rejected_without_changing_curve() {
    let env = new_env();
    create_path_scene(&env);
    env.exec(
        r#"
        path:SetCurveType('SMOOTH')
        local prior = path:GetCurveType()
        assert(prior == 'SMOOTH')
        local ok = pcall(function()
            path:SetCurveType('UNSUPPORTED_CURVE')
        end)
        assert(ok == false)
        assert(path:GetCurveType() == prior)
        "#,
    )
    .unwrap();
}
