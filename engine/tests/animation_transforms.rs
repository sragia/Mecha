//! A1 supplied transform state and Translation presentation offsets.
//! Geometry, easing and restoration are simulator policy, not native parity.
use wow_ui_sim::loader::load_addon;
use wow_ui_sim::lua_api::WowLuaEnv;

fn new_env() -> WowLuaEnv {
    let env = WowLuaEnv::new().unwrap();
    env.exec(
        r#"
        function near(actual, expected)
            assert(type(actual) == 'number', 'expected numeric value, got ' .. tostring(actual))
            assert(math.abs(actual - expected) < 0.00001,
                tostring(actual) .. ' differs from ' .. tostring(expected))
        end
        function pair(x, y, expectedX, expectedY)
            near(x, expectedX)
            near(y, expectedY)
        end
        function origin(animation, point, x, y)
            assert(select('#', animation:GetOrigin()) == 3)
            local actualPoint, actualX, actualY = animation:GetOrigin()
            assert(actualPoint == point)
            pair(actualX, actualY, x, y)
        end
        owner = CreateFrame('Frame', 'A1Owner', UIParent)
        owner:SetSize(120, 80)
        owner:SetPoint('TOPLEFT', UIParent, 'TOPLEFT', 100, -100)
        owner.Icon = owner:CreateTexture('A1Icon')
        owner.Icon:SetSize(20, 30)
        owner.Icon:SetPoint('TOPLEFT', owner, 'TOPLEFT', 40, -30)
        owner.Other = owner:CreateTexture('A1Other')
        owner.Other:SetSize(10, 15)
        owner.Other:SetPoint('TOPLEFT', owner, 'TOPLEFT', 70, -30)
        group = owner:CreateAnimationGroup()
        group:SetLooping('NONE')
        "#,
    )
    .unwrap();
    env
}

fn left_and_top(env: &WowLuaEnv, name: &str) -> (f64, f64) {
    env.eval(&format!("return {name}:GetLeft(), {name}:GetTop()"))
        .unwrap()
}

/// How far animations move a region, right and up. They change the picture only: the layout of the
/// region, and of what is anchored to it, stays.
fn moved(env: &WowLuaEnv, name: &str) -> [f32; 2] {
    let state = env.state().borrow();
    let id = state.widgets.get_id_by_name(name).unwrap();
    let motions = state.widgets.motions_of(id);
    motions.fold([0.0; 2], |[x, y], motion| {
        [x + motion.offset[0], y + motion.offset[1]]
    })
}

fn assert_moved(env: &WowLuaEnv, name: &str, expected: [f32; 2]) {
    let actual = moved(env, name);
    let close = |axis: usize| (actual[axis] - expected[axis]).abs() < 0.0001;
    assert!(close(0) && close(1), "{name}: {actual:?} {expected:?}");
}

fn load_xml(env: &WowLuaEnv, xml: &str) {
    let addon = tempfile::tempdir().unwrap();
    std::fs::write(
        addon.path().join("A1Stage.toc"),
        "## Title: A1Stage\nA1Stage.xml\n",
    )
    .unwrap();
    std::fs::write(addon.path().join("A1Stage.xml"), xml).unwrap();
    load_addon(&env.loader_env(), &addon.path().join("A1Stage.toc")).unwrap();
}

#[test]
fn a1_translation_offset_round_trips() {
    let env = new_env();
    env.exec(
        r#"
        local move = group:CreateAnimation('Translation')
        local other = group:CreateAnimation('Translation')
        move:SetOffset(-350, 12)
        other:SetOffset(9, -4)
        assert(select('#', move:GetOffset()) == 2)
        local x, y = move:GetOffset()
        pair(x, y, -350, 12)
        move:SetOffset(7.5, -18.25)
        x, y = move:GetOffset()
        pair(x, y, 7.5, -18.25)
        x, y = other:GetOffset()
        pair(x, y, 9, -4)
        "#,
    )
    .unwrap();
}

#[test]
fn a1_scale_pairs_and_origin_round_trip() {
    let env = new_env();
    env.exec(
        r#"
        local scale = group:CreateAnimation('Scale')
        local other = group:CreateAnimation('Scale')
        scale:SetScaleFrom(0.15, 1)
        scale:SetScaleTo(0.2, 2)
        scale:SetOrigin('LEFT', -3, 4)
        other:SetScaleFrom(3, 4)
        other:SetOrigin('RIGHT', 5, -6)
        assert(select('#', scale:GetScaleFrom()) == 2)
        local x, y = scale:GetScaleFrom()
        pair(x, y, 0.15, 1)
        assert(select('#', scale:GetScaleTo()) == 2)
        x, y = scale:GetScaleTo()
        pair(x, y, 0.2, 2)
        origin(scale, 'LEFT', -3, 4)
        scale:SetScaleFrom(0.5, 0.75)
        scale:SetScaleTo(1.25, 1.5)
        x, y = scale:GetScaleFrom()
        pair(x, y, 0.5, 0.75)
        x, y = scale:GetScaleTo()
        pair(x, y, 1.25, 1.5)
        x, y = other:GetScaleFrom()
        pair(x, y, 3, 4)
        origin(other, 'RIGHT', 5, -6)

        -- Legacy pair is independent supplied state for this simulator stage.
        -- It must not invoke the scalar Frame:SetScale on the animation wrapper.
        scale:SetScale(2, 3)
        assert(select('#', scale:GetScale()) == 2)
        x, y = scale:GetScale()
        pair(x, y, 2, 3)
        near(owner:GetScale(), 1)
        x, y = scale:GetScaleFrom()
        pair(x, y, 0.5, 0.75)
        x, y = scale:GetScaleTo()
        pair(x, y, 1.25, 1.5)
        "#,
    )
    .unwrap();
}

#[test]
fn a1_rotation_units_and_origin_round_trip() {
    let env = new_env();
    env.exec(
        r#"
        local turn = group:CreateAnimation('Rotation')
        local other = group:CreateAnimation('Rotation')
        turn:SetDegrees(-270)
        turn:SetOrigin('BOTTOMRIGHT', -8, 6)
        other:SetDegrees(45)
        other:SetOrigin('CENTER', 1, 2)
        near(turn:GetDegrees(), -270)
        near(turn:GetRadians(), -1.5 * math.pi)
        origin(turn, 'BOTTOMRIGHT', -8, 6)
        turn:SetRadians(2.5 * math.pi)
        near(turn:GetRadians(), 2.5 * math.pi)
        near(turn:GetDegrees(), 450)
        turn:SetOrigin('TOPLEFT', 3, -4)
        origin(turn, 'TOPLEFT', 3, -4)
        near(other:GetDegrees(), 45)
        near(other:GetRadians(), math.pi / 4)
        origin(other, 'CENTER', 1, 2)
        "#,
    )
    .unwrap();
}

#[test]
fn a1_xml_transform_values_reach_queries() {
    let env = new_env();
    load_xml(
        &env,
        r#"<Ui><Frame name="A1XmlOwner" parent="UIParent">
        <Animations><AnimationGroup parentKey="Motion">
            <Translation parentKey="Move" offsetX="-350" offsetY="12" duration="2"/>
            <Scale parentKey="Grow" scaleX="2" scaleY="3" fromScaleX="0.15"
                fromScaleY="1" toScaleX="0.2" toScaleY="2" duration="2">
                <Origin point="LEFT" x="-3" y="4"/>
            </Scale>
            <Rotation parentKey="Turn" degrees="-180" duration="2">
                <Origin point="BOTTOMRIGHT" x="5" y="-6"/>
            </Rotation>
        </AnimationGroup></Animations></Frame></Ui>"#,
    );
    env.exec(
        r#"
        local motion = A1XmlOwner.Motion
        local x, y = motion.Move:GetOffset()
        pair(x, y, -350, 12)
        x, y = motion.Grow:GetScaleFrom()
        pair(x, y, 0.15, 1)
        x, y = motion.Grow:GetScaleTo()
        pair(x, y, 0.2, 2)
        x, y = motion.Grow:GetScale()
        pair(x, y, 2, 3)
        origin(motion.Grow, 'LEFT', -3, 4)
        near(motion.Turn:GetDegrees(), -180)
        near(motion.Turn:GetRadians(), -math.pi)
        origin(motion.Turn, 'BOTTOMRIGHT', 5, -6)
        "#,
    )
    .unwrap();
}

#[test]
fn a1_translation_ticks_restore_and_replay() {
    let env = new_env();
    env.exec(
        r#"
        move = group:CreateAnimation('Translation')
        move:SetChildKey('Icon')
        move:SetOffset(-40, 20)
        move:SetDuration(2)
        move:SetSmoothing('NONE')
        group:SetToFinalAlpha(true) -- alpha-only flag, not retain-translation
        assert(move:GetTarget() == owner.Icon)
        "#,
    )
    .unwrap();
    let place = left_and_top(&env, "A1Icon");
    env.exec("group:Play()").unwrap();
    assert_moved(&env, "A1Icon", [0.0, 0.0]);
    env.fire_on_update(1.0).unwrap();
    assert_moved(&env, "A1Icon", [-20.0, 10.0]);
    assert_moved(&env, "A1Owner", [0.0, 0.0]);
    assert_moved(&env, "A1Other", [0.0, 0.0]);
    assert_eq!(left_and_top(&env, "A1Icon"), place);
    env.exec("group:Pause()").unwrap();
    env.fire_on_update(0.25).unwrap();
    assert_moved(&env, "A1Icon", [-20.0, 10.0]);
    env.exec("group:Play()").unwrap();
    env.fire_on_update(0.5).unwrap();
    assert_moved(&env, "A1Icon", [-30.0, 15.0]);
    env.exec("group:Stop()").unwrap();
    assert_moved(&env, "A1Icon", [0.0, 0.0]);
    env.exec("group:Play()").unwrap();
    env.fire_on_update(0.5).unwrap();
    assert_moved(&env, "A1Icon", [-10.0, 5.0]);
    env.fire_on_update(1.5).unwrap();
    env.exec("assert(group:IsDone())").unwrap();
    assert_moved(&env, "A1Icon", [0.0, 0.0]);
}

#[test]
fn a1_translation_xml_out_moves_only_declared_child() {
    let env = new_env();
    // Literal public CatalogShop tag (Retail line335); only its surrounding scene
    // is reduced. This is not a claim that the full vendor template was executed.
    load_xml(
        &env,
        r#"<Ui><Frame name="A1GlowOwner" parent="UIParent">
        <Size x="120" y="80"/>
        <Anchors><Anchor point="TOPLEFT" relativeTo="UIParent" relativePoint="TOPLEFT" x="100" y="-100"/></Anchors>
        <Layers><Layer level="ARTWORK"><Texture name="A1Glow" parentKey="Glow1">
            <Size x="20" y="30"/>
            <Anchors><Anchor point="TOPLEFT" x="40" y="-30"/></Anchors>
        </Texture></Layer></Layers>
        <Animations><AnimationGroup parentKey="Motion" setToFinalAlpha="true">
            <Translation childKey="Glow1" duration="0.75" order="1" smoothing="OUT" offsetX="-350" offsetY="0"/>
        </AnimationGroup></Animations></Frame></Ui>"#,
    );
    env.exec("A1GlowOwner.Motion:Play()").unwrap();
    env.fire_on_update(0.375).unwrap();
    // Existing VertexColor OUT policy gives 0.75 progress at half time.
    assert_moved(&env, "A1Glow", [-262.5, 0.0]);
    assert_moved(&env, "A1GlowOwner", [0.0, 0.0]);
    env.fire_on_update(0.375).unwrap();
    env.exec("assert(A1GlowOwner.Motion:IsDone())").unwrap();
    assert_moved(&env, "A1Glow", [0.0, 0.0]);
}

#[test]
fn a1_translation_owner_and_hidden_stop() {
    let env = new_env();
    env.exec(
        r#"
        move = group:CreateAnimation('Translation')
        move:SetOffset(24, -16)
        move:SetDuration(2)
        move:SetSmoothing('NONE')
        assert(move:GetTarget() == owner)
        "#,
    )
    .unwrap();
    env.exec("group:Play()").unwrap();
    env.fire_on_update(1.0).unwrap();
    assert_moved(&env, "A1Owner", [12.0, -8.0]);
    env.exec("owner:Hide(); assert(not group:IsPlaying())")
        .unwrap();
    assert_moved(&env, "A1Owner", [0.0, 0.0]);
}

/// Blizzard's Timer.xml and EncounterJournal.xml name the regions that they animate in this way.
#[test]
fn xml_targets_and_the_final_alpha_of_a_template_reach_the_group() {
    let env = new_env();
    load_xml(
        &env,
        r#"<Ui><AnimationGroup name="A1KeepsAlpha" virtual="true" setToFinalAlpha="true"/>
        <Frame name="A1Toast" parent="UIParent">
        <Layers><Layer level="ARTWORK">
            <Texture name="$parentText"/><Texture name="$parentGlow" parentKey="Glow"/>
        </Layer></Layers>
        <Animations>
            <AnimationGroup parentKey="Keeps" inherits="A1KeepsAlpha">
                <Alpha target="$parentText" fromAlpha="1" toAlpha="0" duration="1" order="1"/>
                <Alpha targetKey="$parent.Glow" fromAlpha="1" toAlpha="0" duration="1" order="1"/>
            </AnimationGroup>
            <AnimationGroup parentKey="Forgets" inherits="A1KeepsAlpha" setToFinalAlpha="false"/>
        </Animations></Frame></Ui>"#,
    );
    env.exec(
        "assert(A1Toast.Keeps:IsSetToFinalAlpha() and not A1Toast.Forgets:IsSetToFinalAlpha())
        A1Toast.Keeps:Play()",
    )
    .unwrap();
    env.fire_on_update(2.0).unwrap();
    env.exec(
        "assert(A1Toast:GetAlpha() == 1)
        assert(A1ToastText:GetAlpha() == 0 and A1ToastGlow:GetAlpha() == 0)",
    )
    .unwrap();
}
