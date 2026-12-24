//! A region is drawn when `GetRect` gives it a place, with the alpha that its frames inherit.

use super::build_render_list;
use crate::iced_app::frame_collect::collect_hittable_frames;
use wow_ui_sim::lua_api::WowLuaEnv;

const SCREEN: (f32, f32) = (1024.0, 768.0);

const HELPERS: &str = r#"
    function place(region, relative)
        region:SetSize(20, 20)
        region:SetPoint("CENTER", relative or UIParent, "CENTER")
        return region
    end
    function frame(parent, relative)
        return place(CreateFrame("Button", nil, parent or UIParent), relative)
    end
    function fill(name, parent)
        local texture = parent:CreateTexture(name)
        texture:SetAllPoints()
        texture:SetColorTexture(1, 1, 1)
        return texture
    end
    -- A frame without points, as addons use to hold other frames.
    function loose(parent)
        return CreateFrame("Frame", nil, parent or UIParent)
    end
"#;

fn environment(code: &str) -> WowLuaEnv {
    let env = WowLuaEnv::new().unwrap();
    env.set_screen_size(SCREEN.0, SCREEN.1);
    env.exec(HELPERS).unwrap();
    env.exec(code).unwrap();
    env.state().borrow_mut().ensure_layout_rects();
    env
}

/// `name` is a region, or `Button.PushedTexture` for the texture of a button's state.
fn drawn_alpha(env: &WowLuaEnv, name: &str) -> Option<f32> {
    let state = env.state().borrow();
    let (owner, key) = name.split_once('.').unwrap_or((name, ""));
    let owner = state.widgets.get_id_by_name(owner).unwrap();
    let keys = &state.widgets.get(owner).unwrap().children_keys;
    let id = keys.get(key).copied().unwrap_or(owner);
    let list = build_render_list(&[id], &state.widgets, SCREEN);
    list.first().map(|entry| entry.3)
}

/// The client stores alpha as a byte, so 0.5 comes back as 128 / 255.
fn assert_alpha(env: &WowLuaEnv, name: &str, expected: Option<f32>) {
    let actual = drawn_alpha(env, name);
    let matches = match (actual, expected) {
        (Some(actual), Some(expected)) => (actual - expected).abs() < 1.0 / 255.0,
        (actual, expected) => actual == expected,
    };
    assert!(matches, "{name}: expected {expected:?}, got {actual:?}");
}

#[test]
fn frames_that_ignore_parent_alpha_are_drawn_with_their_own() {
    let env = environment(
        r#"
        local clear = frame() clear:SetAlpha(0)
        local dim = frame() dim:SetAlpha(0.5)
        local hidden = frame() hidden:Hide()

        fill("Inherits", frame(clear))
        local full = frame(clear) full:SetIgnoreParentAlpha(true)
        fill("Full", full)
        fill("BelowFull", frame(full)):SetAlpha(0.5)
        local own = frame(dim) own:SetIgnoreParentAlpha(true) own:SetAlpha(0.8)
        fill("Own", own)
        fill("Dim", frame(dim))
        fill("IgnoringTexture", clear):SetIgnoreParentAlpha(true)
        local gone = frame(hidden) gone:SetIgnoreParentAlpha(true)
        fill("InHiddenParent", gone)

        local button = place(CreateFrame("Button", "StateButton", clear))
        button:SetPushedTexture("Interface/Buttons/WHITE8X8")
        button:SetIgnoreParentAlpha(true)
        "#,
    );

    assert_alpha(&env, "Inherits", None);
    assert_alpha(&env, "Full", Some(1.0));
    assert_alpha(&env, "BelowFull", Some(0.5));
    assert_alpha(&env, "Own", Some(0.8));
    assert_alpha(&env, "Dim", Some(0.5));
    assert_alpha(&env, "IgnoringTexture", Some(1.0));
    assert_alpha(&env, "InHiddenParent", None);
    assert_alpha(&env, "StateButton.PushedTexture", Some(1.0));
}

#[test]
fn drawing_and_mouse_follow_the_points_and_not_the_parents() {
    let cases = [
        ("Placed", true),
        ("InLooseParent", true),
        ("InLooseGrandparent", true),
        ("OnPlacedSibling", true),
        ("OneUsablePoint", true),
        ("OnLooseParent", false),
        ("OnLooseSibling", false),
        ("OnFrameWithoutSize", false),
        ("WithoutPoints", false),
    ];
    let env = environment(
        r#"
        local function case(name, button)
            fill(name, button)
            return button
        end
        case("Placed", frame())
        case("InLooseParent", frame(loose()))
        case("InLooseGrandparent", frame(loose(loose())))
        local holder = loose()
        case("OnPlacedSibling", frame(holder, frame(holder)))
        case("OnLooseParent", frame(holder, holder))
        case("OnLooseSibling", frame(UIParent, loose(holder)))
        local sizeless = CreateFrame("Frame", nil, UIParent)
        sizeless:SetPoint("CENTER")
        case("OnFrameWithoutSize", frame(UIParent, sizeless))
        case("WithoutPoints", CreateFrame("Button", nil, UIParent)):SetSize(20, 20)
        local two = case("OneUsablePoint", CreateFrame("Button", nil, holder))
        two:SetSize(20, 20)
        two:SetPoint("LEFT", holder, "LEFT")
        two:SetPoint("TOP", UIParent, "TOP")
        "#,
    );

    for (name, placed) in cases {
        let has_rect: bool = env
            .eval(&format!("return {name}:GetRect() ~= nil"))
            .unwrap();
        assert_eq!(has_rect, placed, "{name}: GetRect");
        assert_eq!(drawn_alpha(&env, name).is_some(), placed, "{name}: drawing");

        let state = env.state().borrow();
        let texture = state.widgets.get_id_by_name(name).unwrap();
        let button = state.widgets.get(texture).unwrap().parent_id.unwrap();
        let found = collect_hittable_frames(&state.widgets, &[vec![button]]);
        assert_eq!(!found.hittable.is_empty(), placed, "{name}: mouse");
    }
}
