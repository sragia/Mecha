//! Where and how regions are drawn while animations play.

use super::{RegistryQuadBatchParams, build_quad_batch_for_registry};
use wow_ui_sim::lua_api::WowLuaEnv;
use wow_ui_sim::render::font::WowFontSystem;
use wow_ui_sim::render::glyph::GlyphAtlas;
use wow_ui_sim::render::{QuadBatch, QuadVertex};

/// Everything in this colour belongs to `probe`.
const PROBED: [f32; 3] = [1.0, 0.0, 1.0];

/// `probe` fills the frame `owner`, which is 40 wide and 20 high at (100, 100). `animate` adds an
/// animation of two seconds to the group that plays.
fn scene(code: &str) -> WowLuaEnv {
    let env = WowLuaEnv::new().unwrap();
    env.set_screen_size(1024.0, 768.0);
    env.exec(
        "owner = CreateFrame('Frame', nil, UIParent)
        owner:SetSize(40, 20); owner:SetPoint('TOPLEFT', 100, -100)
        probe = owner:CreateTexture()
        probe:SetAllPoints(); probe:SetColorTexture(1, 0, 1)
        group = owner:CreateAnimationGroup()
        function animate(kind, target, by)
            local animation = (by or group):CreateAnimation(kind)
            animation:SetTarget(target); animation:SetDuration(2)
            return animation
        end",
    )
    .unwrap();
    env.exec(code).expect(code);
    env.exec("group:Play()").unwrap();
    env
}

fn batch(env: &WowLuaEnv, hovered: Option<u64>) -> QuadBatch {
    let buckets = {
        let mut state = env.state().borrow_mut();
        let _ = state.get_strata_buckets();
        state.strata_buckets.as_ref().unwrap().clone()
    };
    let state = env.state().borrow();
    let (mut fonts, mut glyphs) = (WowFontSystem::new_without_casc(), GlyphAtlas::new());
    let params = RegistryQuadBatchParams::new(&state.widgets, (1024.0, 768.0), &buckets)
        .hovered_frame(hovered)
        .text_ctx(Some((&mut fonts, &mut glyphs)));
    build_quad_batch_for_registry(params)
}

/// The vertices that show something of `probe`.
fn shown(env: &WowLuaEnv) -> Vec<QuadVertex> {
    shown_in(&batch(env, None))
}

fn shown_in(batch: &QuadBatch) -> Vec<QuadVertex> {
    let mut used = batch.indices.clone();
    used.sort_unstable();
    used.dedup();
    let vertices = used.into_iter().map(|index| batch.vertices[index as usize]);
    let belongs = |vertex: &QuadVertex| vertex.color[..3] == PROBED && vertex.color[3] > 0.0;
    vertices.filter(belongs).collect()
}

fn places(vertices: &[QuadVertex]) -> Vec<[f32; 2]> {
    let rounded = |value: f32| (value * 100.0).round() / 100.0;
    let place = |vertex: &QuadVertex| vertex.position.map(rounded);
    vertices.iter().map(place).collect()
}

fn corners(env: &WowLuaEnv) -> Vec<[f32; 2]> {
    places(&shown(env))
}

/// Left, top, right and bottom end of what is shown.
fn extent(env: &WowLuaEnv) -> [f32; 4] {
    let places = corners(env);
    let end = |axis: usize, best: fn(f32, f32) -> f32| {
        places.iter().map(|place| place[axis]).reduce(best).unwrap()
    };
    [
        end(0, f32::min),
        end(1, f32::min),
        end(0, f32::max),
        end(1, f32::max),
    ]
}

fn rect([left, top, right, bottom]: [f32; 4]) -> Vec<[f32; 2]> {
    vec![[left, top], [right, top], [right, bottom], [left, bottom]]
}

fn after(env: &WowLuaEnv, seconds: f64) -> Vec<[f32; 2]> {
    env.fire_on_update(seconds).unwrap();
    corners(env)
}

#[test]
fn a_translation_moves_up_in_the_scale_of_its_region_and_repeats() {
    let env = scene(
        "owner:SetScale(2)
        animate('Translation', owner):SetOffset(10, 20)
        group:SetLooping('REPEAT')",
    );
    assert_eq!(corners(&env), rect([200.0, 200.0, 280.0, 240.0]));
    assert_eq!(after(&env, 1.0), rect([210.0, 180.0, 290.0, 220.0]));
    assert_eq!(after(&env, 1.5), rect([205.0, 190.0, 285.0, 230.0]));
    // The layout does not know about it.
    assert_eq!(env.eval::<f64>("return owner:GetLeft()").unwrap(), 100.0);
    env.exec("group:Stop()").unwrap();
    assert_eq!(corners(&env), rect([200.0, 200.0, 280.0, 240.0]));
}

#[test]
fn a_rotation_turns_a_frame_with_its_content_counterclockwise() {
    let env = scene("animate('Rotation', owner):SetDegrees(180)");
    let about_the_middle = [[110.0, 130.0], [110.0, 90.0], [130.0, 90.0], [130.0, 130.0]];
    assert_eq!(after(&env, 1.0), about_the_middle);

    // An origin offset of 1 is 1280 units.
    let env = scene(
        "local turn = animate('Rotation', owner)
        turn:SetDegrees(180); turn:SetOrigin('BOTTOMLEFT', 10 / 1280, 5 / 1280)",
    );
    // About (110, 115).
    let about_the_origin = [[95.0, 125.0], [95.0, 85.0], [115.0, 85.0], [115.0, 125.0]];
    assert_eq!(after(&env, 1.0), about_the_origin);
}

#[test]
fn a_scale_grows_from_its_origin_and_starts_from_almost_nothing() {
    let env = scene(
        "probe:SetSnapToPixelGrid(false); probe:SetTexelSnappingBias(0)
        local grow = animate('Scale', owner)
        grow:SetScaleFrom(0, 0); grow:SetScaleTo(3, 4); grow:SetOrigin('BOTTOMLEFT', 0, 0)",
    );
    let is_small = |[x, y]: &[f32; 2]| (x - 100.0).abs() < 0.1 && (y - 120.0).abs() < 0.1;
    assert!(corners(&env).iter().all(is_small), "{:?}", corners(&env));
    // A factor of 0 is 0.001.
    assert_eq!(after(&env, 1.0), rect([100.0, 79.99, 160.02, 120.0]));
}

#[test]
fn a_region_moves_on_the_screen_and_changes_about_its_own_points() {
    let env = scene(
        "animate('Translation', probe):SetOffset(20, 0)
        animate('Rotation', probe):SetDegrees(180)
        animate('Scale', probe):SetScale(3, 3)",
    );
    // Twice as large and upright on its side, 10 to the right.
    let turned = [[110.0, 150.0], [110.0, 70.0], [150.0, 70.0], [150.0, 150.0]];
    assert_eq!(after(&env, 1.0), turned);

    let env = scene(
        "animate('Rotation', owner):SetDegrees(180)
        animate('Translation', probe):SetOffset(20, 0)",
    );
    // 10 to the right, also in a turned frame, which turns each region about itself.
    let turned = [[120.0, 130.0], [120.0, 90.0], [140.0, 90.0], [140.0, 130.0]];
    assert_eq!(after(&env, 1.0), turned);
}

#[test]
fn scales_multiply_and_groups_add_up() {
    let env = scene(
        "local small = animate('Scale', probe); small:SetScale(0.5, 0.5); small:SetDuration(0)
        animate('Scale', probe):SetScale(7, 7)
        local other = owner:CreateAnimationGroup()
        animate('Translation', probe, other):SetOffset(8, 0); other:Play()
        animate('Translation', probe):SetOffset(0, 8)",
    );
    // Half of four times the size, 4 to the right and 4 up.
    assert_eq!(after(&env, 1.0), rect([84.0, 86.0, 164.0, 126.0]));
}

#[test]
fn an_animation_changes_nothing_before_its_delay_and_holds_its_end() {
    let env = scene(
        "local move = animate('Translation', probe)
        move:SetOffset(10, 0); move:SetDuration(1); move:SetStartDelay(1); move:SetEndDelay(1)",
    );
    assert_eq!(after(&env, 0.9), rect([100.0, 100.0, 140.0, 120.0]));
    assert_eq!(after(&env, 0.6), rect([105.0, 100.0, 145.0, 120.0]));
    assert_eq!(after(&env, 1.0), rect([110.0, 100.0, 150.0, 120.0]));
    assert_eq!(after(&env, 1.0), rect([100.0, 100.0, 140.0, 120.0]));
}

#[test]
fn a_fade_starts_in_the_first_picture_after_play() {
    let env =
        scene("local fade = animate('Alpha', probe); fade:SetFromAlpha(0.4); fade:SetToAlpha(1)");
    assert_eq!(shown(&env)[0].color[3], 0.4);
}

/// Measured in 12.2.0.71601, cell 9 of /animationcard.
#[test]
fn a_scale_has_its_first_size_during_its_delay() {
    let env = scene(
        "local grow = animate('Scale', probe); grow:SetStartDelay(1)
        grow:SetScaleFrom(0.5, 0.5); grow:SetScaleTo(2.5, 2.5)",
    );
    assert_eq!(extent(&env), [110.0, 105.0, 130.0, 115.0]);
    env.fire_on_update(0.5).unwrap();
    assert_eq!(extent(&env), [110.0, 105.0, 130.0, 115.0]);
    env.fire_on_update(1.5).unwrap();
    assert_eq!(extent(&env), [90.0, 95.0, 150.0, 125.0]);
}

#[test]
fn the_own_alpha_shows_until_the_animation_begins_and_after_it() {
    let fade = "probe:SetAlpha(0.8)
        local fade = animate('Alpha', probe)
        fade:SetFromAlpha(0); fade:SetToAlpha(1); fade:SetStartDelay(1)";
    let alpha_after = |env: &WowLuaEnv, seconds: f64| {
        env.fire_on_update(seconds).unwrap();
        (shown(env)[0].color[3] * 1000.0).round() / 1000.0
    };
    let env = scene(fade);
    assert_eq!(alpha_after(&env, 0.5), 0.8);
    assert_eq!(alpha_after(&env, 1.0), 0.25);
    assert_eq!(alpha_after(&env, 2.0), 0.8);

    let env = scene(&format!("{fade} group:SetToFinalAlpha(true)"));
    assert_eq!(alpha_after(&env, 4.0), 1.0);

    // Only the end of the animation is final.
    let env = scene(&format!("{fade} group:SetToFinalAlpha(true)"));
    assert_eq!(alpha_after(&env, 1.5), 0.25);
    env.exec("group:Stop()").unwrap();
    assert_eq!(alpha_after(&env, 0.0), 0.8);

    // What a script sets meanwhile is the own alpha afterwards.
    let env = scene(fade);
    assert_eq!(alpha_after(&env, 2.0), 0.5);
    env.exec("probe:SetAlpha(0.2)").unwrap();
    assert_eq!(alpha_after(&env, 0.5), 0.75);
    env.exec("group:Stop()").unwrap();
    assert_eq!(alpha_after(&env, 0.0), 0.2);
}

#[test]
fn a_mask_stays_where_it_is_when_only_its_texture_moves() {
    let masked = r"mask = owner:CreateMaskTexture()
        mask:SetTexture('Interface\\Buttons\\WHITE8X8', 'CLAMPTOBLACKADDITIVE', 'CLAMPTOBLACKADDITIVE')
        mask:SetAllPoints(); probe:AddMaskTexture(mask) ";
    let on_mask = |code: &str| {
        let env = scene(&format!("{masked} {code}"));
        env.fire_on_update(1.0).unwrap();
        let vertices = shown(&env);
        let uvs = |vertex: &QuadVertex| {
            (vertex.mask_tex_coords).map(|part| (part * 100.0).round() / 100.0)
        };
        let uvs: Vec<_> = vertices.iter().map(uvs).collect();
        (places(&vertices), uvs)
    };
    let still = rect([0.0, 0.0, 1.0, 1.0]);
    let moved = rect([110.0, 100.0, 150.0, 120.0]);
    assert_eq!(
        on_mask("animate('Translation', probe):SetOffset(20, 0)"),
        (moved.clone(), rect([0.25, 0.0, 1.25, 1.0]))
    );
    assert_eq!(
        on_mask("animate('Translation', owner):SetOffset(20, 0)"),
        (moved, still.clone())
    );
    // The texture stays and the mask turns below it.
    assert_eq!(
        on_mask("animate('Rotation', mask):SetDegrees(180)"),
        (
            rect([100.0, 100.0, 140.0, 120.0]),
            vec![[0.75, -0.5], [0.75, 1.5], [0.25, 1.5], [0.25, -0.5]]
        )
    );
    let (turned, uvs) = on_mask("animate('Rotation', owner):SetDegrees(180)");
    assert_eq!((turned[0], uvs), ([110.0, 130.0], still));
}

#[test]
fn a_frame_that_clips_leaves_its_edges_in_place() {
    let clip = "owner:SetClipsChildren(true)
        probe:ClearAllPoints(); probe:SetSize(80, 20); probe:SetPoint('LEFT') ";
    let extent_with = |code: &str| {
        let env = scene(&format!("{clip} {code}"));
        env.fire_on_update(1.0).unwrap();
        extent(&env)
    };
    assert_eq!(
        extent_with("animate('Translation', owner):SetOffset(20, 0)"),
        [110.0, 100.0, 140.0, 120.0]
    );
    assert_eq!(
        extent_with("animate('Translation', probe):SetOffset(20, 0)"),
        [110.0, 100.0, 140.0, 120.0]
    );
    // The edges stay while the frame grows or turns, and its region does so.
    assert_eq!(
        extent_with("animate('Scale', owner):SetScale(3, 3)"),
        [100.0, 100.0, 140.0, 120.0]
    );
    // A turned region is cut along the same edges.
    assert_eq!(
        extent_with("animate('Rotation', probe):SetDegrees(180)"),
        [130.0, 100.0, 140.0, 120.0]
    );
    // It comes in from outside.
    assert_eq!(
        extent_with(
            "probe:SetPoint('LEFT', 60, 0); animate('Translation', probe):SetOffset(-60, 0)"
        ),
        [130.0, 100.0, 140.0, 120.0]
    );
}

#[test]
fn a_font_string_grows_by_its_font_or_by_its_letters() {
    let text = |mode: &str| {
        scene(&format!(
            r"probe:Hide()
            local text = owner:CreateFontString()
            text:SetFont('Fonts\\FRIZQT__.TTF', 20, ''); text:SetTextColor(1, 0, 1)
            text:SetPoint('CENTER'); text:SetText('H'); TEXT = text
            text:SetScaleAnimationMode(Enum.FontStringScaleAnimationMode.{mode})
            animate('Scale', text):SetScale(5, 5)"
        ))
    };
    // Height on the screen, and height of the picture of the letter.
    let heights = |env: &WowLuaEnv| {
        let vertices = shown(env);
        let height = |of: fn(&QuadVertex) -> f32| of(&vertices[2]) - of(&vertices[0]);
        [
            height(|vertex| vertex.position[1]),
            height(|vertex| vertex.tex_coords[1]),
        ]
    };
    for (mode, picture_grows) in [("FontSize", true), ("Vertex", false)] {
        let env = text(mode);
        let [height, picture] = heights(&env);
        let before = extent(&env);
        env.fire_on_update(1.0).unwrap();
        let [grown, grown_picture] = heights(&env);
        assert!(
            (grown / height - 3.0).abs() < 0.2,
            "{mode}: {height} {grown}"
        );
        assert_eq!(grown_picture > picture * 2.0, picture_grows, "{mode}");
        let [left, top, right, bottom] = extent(&env);
        let near = |[x, y]: [f32; 2], [to_x, to_y]: [f32; 2], within: f32| {
            assert!(
                (x - to_x).abs() < within && (y - to_y).abs() < within,
                "{mode}: {x} {y} instead of {to_x} {to_y}"
            );
        };
        // A font grows from the upper left corner of the text, letters from its middle (measured
        // in 12.2.0.71601, cells 38 and 40 of /animationcard).
        if mode == "FontSize" {
            // The margins of the letter to that corner grow with it. They are compared in the
            // size of the small letter, whose edges are rounded to pixels.
            let [width, height]: [f32; 2] = env
                .eval::<(f32, f32)>("return TEXT:GetStringWidth(), TEXT:GetStringHeight()")
                .unwrap()
                .into();
            let corner = [120.0 - width / 2.0, 110.0 - height / 2.0];
            near(
                [(left - corner[0]) / 3.0, (top - corner[1]) / 3.0],
                [before[0] - corner[0], before[1] - corner[1]],
                2.0,
            );
        } else {
            near(
                [(left + right) / 2.0, (top + bottom) / 2.0],
                [120.0, 110.0],
                5.0,
            );
        }
    }
}

/// MEASURED on 12.2.0.71601 (cells 17 to 19 of /nextcard).
#[test]
fn each_line_starts_in_its_usual_place_while_its_font_grows() {
    for side in ["LEFT", "CENTER", "RIGHT"] {
        let env = scene(&format!(
            r"probe:Hide()
            local text = owner:CreateFontString()
            text:SetFont('Fonts\\FRIZQT__.TTF', 20, ''); text:SetTextColor(1, 0, 1)
            text:SetPoint('CENTER'); text:SetSize(100, 60); text:SetJustifyH('{side}')
            text:SetText('HHHH\nH')
            animate('Scale', text):SetScale(2, 2)"
        ));
        let starts = |env: &WowLuaEnv| {
            let vertices = shown(env);
            assert_eq!(vertices.len(), 20, "five letters");
            [vertices[0].position[0], vertices[16].position[0]]
        };
        let usual = starts(&env);
        env.fire_on_update(1.0).unwrap();
        let grown = starts(&env);
        for (usual, grown) in usual.iter().zip(grown) {
            assert!((grown - usual).abs() < 3.0, "{side}: {usual} {grown}");
        }
    }
}

#[test]
fn a_texture_coordinate_translation_moves_the_picture_inside_its_region() {
    let wander = |modes: &str| {
        let env = scene(&format!(
            r"probe:SetTexture('Interface\\Buttons\\WHITE8X8' {modes})
            probe:SetVertexColor(1, 0, 1)
            animate('TextureCoordTranslation', probe):SetOffset(0.5, 0)"
        ));
        env.fire_on_update(1.0).unwrap();
        let vertices = shown(&env);
        let across = vertices.iter().map(|vertex| vertex.tex_coords[0]);
        let across: Vec<_> = across.collect();
        (places(&vertices), across)
    };
    let [first, second] =
        [[100.0, 130.0], [130.0, 140.0]].map(|[left, right]| rect([left, 100.0, right, 120.0]));
    let pieces = [first, second].concat();
    assert_eq!(
        wander(", 'REPEAT', 'REPEAT'"),
        (
            pieces.clone(),
            vec![0.25, 1.0, 1.0, 0.25, 0.0, 0.25, 0.25, 0.0]
        )
    );
    assert_eq!(
        wander(""),
        (pieces, vec![0.25, 1.0, 1.0, 0.25, 1.0, 1.0, 1.0, 1.0])
    );
}

#[test]
fn a_line_grows_along_itself_and_moves_like_other_regions() {
    let line = |code: &str| {
        let env = scene(&format!(
            "probe:Hide()
            line = owner:CreateLine(); line:SetColorTexture(1, 0, 1); line:SetThickness(4)
            line:SetStartPoint('TOPRIGHT', owner); line:SetEndPoint('TOPLEFT', owner)
            {code}"
        ));
        env.fire_on_update(1.0).unwrap();
        extent(&env)
    };
    // It runs to the left, so that its LEFT is on the right side. A factor of 0 is 0.001.
    assert_eq!(
        line(
            "local grow = animate('LineScale', line); grow:SetOrigin('LEFT', 0, 0)
            grow:SetScaleFrom(0, 1); grow:SetScaleTo(1, 3)"
        ),
        [119.98, 96.0, 140.0, 104.0]
    );
    assert_eq!(
        line("animate('LineTranslation', line):SetOffset(20, 0)"),
        [110.0, 98.0, 150.0, 102.0]
    );
    assert_eq!(
        line("animate('Translation', line):SetOffset(20, 0)"),
        [110.0, 98.0, 150.0, 102.0]
    );
    assert_eq!(
        line("animate('Rotation', line):SetDegrees(180)"),
        [118.0, 80.0, 122.0, 120.0]
    );
    // A frame that clips cuts it like everything else inside.
    assert_eq!(
        line(
            "owner:SetClipsChildren(true); line:SetStartPoint('LEFT', owner, -20, 0)
            line:SetEndPoint('RIGHT', owner, 20, 0)"
        ),
        [100.0, 108.0, 140.0, 112.0]
    );
}

#[test]
fn a_highlight_follows_its_moving_button() {
    let env = scene(
        "probe:Hide()
        button = CreateFrame('Button', 'HoveredProbe', owner); button:SetAllPoints()
        button:SetHighlightTexture('Interface/File')
        button:GetHighlightTexture():SetColorTexture(1, 0, 1)
        animate('Translation', owner):SetOffset(20, 0)",
    );
    env.fire_on_update(1.0).unwrap();
    let hovered = env.state().borrow().widgets.get_id_by_name("HoveredProbe");
    let highlight = shown_in(&batch(&env, hovered));
    assert_eq!(places(&highlight), rect([110.0, 100.0, 150.0, 120.0]));
}
