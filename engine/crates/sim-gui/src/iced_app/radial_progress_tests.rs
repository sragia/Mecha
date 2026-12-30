//! Textures, status bars and animations that show a sector of their picture.

use super::{RegistryQuadBatchParams, build_quad_batch_for_registry};
use wow_ui_sim::lua_api::WowLuaEnv;

const PROBED: [f32; 4] = [1.0, 0.0, 1.0, 1.0];

/// `probe` is a square of 40 in the corner of the screen, in the colour that `quarters` looks for.
fn texture(code: &str) -> WowLuaEnv {
    let env = environment();
    env.exec("probe = UIParent:CreateTexture(); probe:SetColorTexture(1, 0, 1)")
        .unwrap();
    place(&env, code);
    env
}

fn status_bar(code: &str) -> WowLuaEnv {
    let env = environment();
    env.exec(
        r"probe = CreateFrame('StatusBar', nil, UIParent)
        probe:SetStatusBarTexture('Interface\\Buttons\\WHITE8X8')
        probe:SetStatusBarColor(1, 0, 1)
        probe:SetMinMaxValues(0, 8)
        probe:SetRenderMode(Enum.StatusBarRenderMode.Radial)",
    )
    .unwrap();
    place(&env, code);
    env
}

fn environment() -> WowLuaEnv {
    let env = WowLuaEnv::new().unwrap();
    env.set_screen_size(1024.0, 768.0);
    env
}

fn place(env: &WowLuaEnv, code: &str) {
    env.exec("probe:SetSize(40, 40); probe:SetPoint('TOPLEFT')")
        .unwrap();
    env.exec(code).expect(code);
}

/// Which quarters of the square are covered, clockwise from the top.
fn quarters(env: &WowLuaEnv) -> [bool; 4] {
    let buckets = {
        let mut state = env.state().borrow_mut();
        let _ = state.get_strata_buckets();
        state.strata_buckets.as_ref().unwrap().clone()
    };
    let state = env.state().borrow();
    let batch = build_quad_batch_for_registry(RegistryQuadBatchParams::new(
        &state.widgets,
        (1024.0, 768.0),
        &buckets,
    ));
    [[30.0, 11.0], [30.0, 31.0], [11.0, 30.0], [11.0, 10.0]].map(|point| {
        batch.indices.as_chunks::<3>().0.iter().any(|triangle| {
            let corners = triangle.map(|index| batch.vertices[index as usize]);
            corners[0].color == PROBED && contains(corners.map(|corner| corner.position), point)
        })
    })
}

fn contains([a, b, c]: [[f32; 2]; 3], point: [f32; 2]) -> bool {
    let side = |from: [f32; 2], to: [f32; 2]| {
        (to[0] - from[0]) * (point[1] - from[1]) - (to[1] - from[1]) * (point[0] - from[0])
    };
    let sides = [side(a, b), side(b, c), side(c, a)];
    sides.iter().all(|&side| side > 0.0) || sides.iter().all(|&side| side < 0.0)
}

#[test]
fn a_percent_fills_the_circle_clockwise_from_the_bottom() {
    let env = texture("");
    assert_eq!(quarters(&env), [true; 4]);
    for (percent, expected) in [
        (0.0, [false; 4]),
        (0.25, [false, false, true, false]),
        (0.5, [false, false, true, true]),
        (0.75, [true, false, true, true]),
        (1.0, [true; 4]),
    ] {
        env.exec(&format!("probe:SetRadialProgressBarPercent({percent})"))
            .unwrap();
        assert_eq!(quarters(&env), expected, "{percent}");
    }
    env.exec("probe:SetRadialProgressBarPercent(0.25); probe:ClearRadialProgressBar()")
        .unwrap();
    assert_eq!(quarters(&env), [true; 4]);
}

#[test]
fn reverse_offsets_and_rotation_move_the_sector() {
    let reverse = "probe:SetRadialProgressBarReverse(true)";
    let env = texture(&format!(
        "probe:SetRadialProgressBarPercent(0.25); {reverse}"
    ));
    assert_eq!(quarters(&env), [false, true, false, false]);
    // With these two, Blizzard's ActionButtonOverrides shows the time that is left.
    env.exec("probe:SetRadialProgressBarStartOffset(0.5); probe:SetRadialProgressBarPercent(0.75)")
        .unwrap();
    assert_eq!(quarters(&env), [false, true, true, true]);

    let env = texture("probe:SetRadialProgressBarEndOffset(0.5)");
    assert_eq!(quarters(&env), [false, false, true, true]);
    // The picture turns together with its sector.
    let env = texture("probe:SetRadialProgressBarPercent(0.25); probe:SetRotation(math.pi)");
    assert_eq!(quarters(&env), [true, false, false, false]);
}

#[test]
fn a_mask_and_a_scroll_frame_cut_the_sector() {
    let env = texture(
        r"probe:SetRadialProgressBarPercent(0.5)
        local mask = UIParent:CreateMaskTexture()
        mask:SetTexture('Interface\\Buttons\\WHITE8X8', 'CLAMPTOBLACKADDITIVE', 'CLAMPTOBLACKADDITIVE')
        mask:SetSize(20, 40); mask:SetPoint('TOPLEFT')
        probe:AddMaskTexture(mask)",
    );
    assert_eq!(quarters(&env), [false, false, true, true]);

    let env = environment();
    env.exec(
        "local clip = CreateFrame('Frame', nil, UIParent)
        clip:SetSize(40, 20); clip:SetPoint('TOPLEFT'); clip:SetClipsChildren(true)
        probe = clip:CreateTexture(); probe:SetColorTexture(1, 0, 1)
        probe:SetRadialProgressBarPercent(0.5)",
    )
    .unwrap();
    place(&env, "");
    assert_eq!(quarters(&env), [false, false, false, true]);
}

#[test]
fn a_radial_bar_shows_its_value_as_a_sector() {
    let env = status_bar("probe:SetValue(2)");
    assert_eq!(quarters(&env), [false, false, true, false]);
    let read = "return probe:GetStatusBarTexture():GetRadialProgressBarPercent()";
    assert_eq!(env.eval::<f64>(read).unwrap(), 0.25);
    env.exec("probe:SetValue(6)").unwrap();
    assert_eq!(quarters(&env), [true, false, true, true]);
    // The texture keeps its own start and direction.
    env.exec(
        "local texture = probe:GetStatusBarTexture()
        texture:SetRadialProgressBarStartOffset(0.5); texture:SetRadialProgressBarReverse(true)",
    )
    .unwrap();
    assert_eq!(quarters(&env), [false, true, true, true]);
    env.exec("probe:SetValue(0)").unwrap();
    assert_eq!(quarters(&env), [false; 4]);
}

#[test]
fn an_animation_sweeps_the_texture_until_it_ends() {
    let env = texture(
        "probe:SetRadialProgressBarPercent(0.5)
        group = UIParent:CreateAnimationGroup()
        local sweep = group:CreateAnimation('RadialProgress')
        sweep:SetTarget(probe); sweep:SetDuration(4)
        sweep:SetFromPercent(1); sweep:SetToPercent(0)
        group:Play()",
    );
    let after = |seconds: f64| {
        env.fire_on_update(seconds).unwrap();
        quarters(&env)
    };
    assert_eq!(after(0.0), [true; 4]);
    assert_eq!(after(1.0), [true, false, true, true]);
    assert_eq!(after(2.0), [false, false, true, false]);
    env.exec("group:Pause()").unwrap();
    assert_eq!(after(1.0), [false, false, true, false]);
    env.exec("group:Play()").unwrap();
    // Its own percent is back.
    assert_eq!(after(2.0), [false, false, true, true]);
}

/// MEASURED on 12.2.0.71601 (cells 8, 11 and 12 of /nextcard).
#[test]
fn a_whole_circle_has_no_soft_end() {
    let env = texture("probe:SetRadialProgressBarFeather(0.25)");
    env.exec("probe:SetRadialProgressBarPercent(1)").unwrap();
    assert_eq!(quarters(&env), [true; 4]);
    env.exec("probe:SetRadialProgressBarPercent(0.75)").unwrap();
    assert_eq!(quarters(&env), [false, false, true, true]);
}
