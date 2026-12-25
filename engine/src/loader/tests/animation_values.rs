//! What a region shows while animation groups play, run backwards, overlap and stop.

use crate::lua_api::WowLuaEnv;

/// `fade` makes a group that changes the alpha of `region` in one second.
fn scene(code: &str) -> WowLuaEnv {
    let env = WowLuaEnv::new().unwrap();
    env.exec(
        "region = UIParent:CreateTexture('AnimatedRegion')
        region:SetAlpha(0.2)
        function fade(from, to)
            local group = region:CreateAnimationGroup()
            local animation = group:CreateAnimation('Alpha')
            animation:SetFromAlpha(from); animation:SetToAlpha(to); animation:SetDuration(1)
            return group, animation
        end",
    )
    .unwrap();
    env.exec(code).expect(code);
    env
}

/// The alpha of the region after some code and half a second.
fn alpha_after(env: &WowLuaEnv, code: &str) -> f64 {
    env.exec(code).expect(code);
    env.fire_on_update(0.5).unwrap();
    let alpha: f64 = env.eval("return region:GetAlpha()").unwrap();
    (alpha * 1000.0).round() / 1000.0
}

#[test]
fn of_two_groups_the_one_that_came_last_shows() {
    let env = scene(
        "first = fade(0.4, 0.4); second = fade(0.6, 0.6)
        first:SetLooping('REPEAT'); second:SetLooping('REPEAT')",
    );
    assert_eq!(alpha_after(&env, "second:Play()"), 0.6);
    assert_eq!(alpha_after(&env, "first:Play()"), 0.4);
    assert_eq!(alpha_after(&env, ""), 0.4);
    assert_eq!(alpha_after(&env, "first:Stop()"), 0.6);
    assert_eq!(alpha_after(&env, "UIParent:Hide()"), 0.2);
}

#[test]
fn a_group_that_runs_backwards_shows_the_first_value_until_its_end() {
    let env = scene("group, animation = fade(0.4, 0.8); animation:SetStartDelay(1)");
    assert_eq!(alpha_after(&env, "group:Play(true)"), 0.6);
    // The delay, now at the end.
    assert_eq!(alpha_after(&env, ""), 0.4);
    assert_eq!(alpha_after(&env, ""), 0.4);
    assert_eq!(alpha_after(&env, "assert(group:IsPlaying())"), 0.2);
    env.exec("assert(not group:IsPlaying())").unwrap();
}

#[test]
fn a_restart_takes_a_direction_and_a_place_to_start() {
    let env = scene("group = fade(0.4, 0.8); group:SetToFinalAlpha(true); group:Play()");
    assert_eq!(alpha_after(&env, "group:Restart(true)"), 0.6);
    assert_eq!(alpha_after(&env, "assert(group:IsPlaying())"), 0.4);
    env.exec("assert(not group:IsPlaying())").unwrap();
    // Blizzard's runes skip to the end of an animation in this way.
    assert_eq!(alpha_after(&env, "group:Restart(false, 0.5)"), 0.8);
    env.exec("assert(not group:IsPlaying())").unwrap();
}

#[test]
fn finish_does_not_start_a_group() {
    let env = scene("group = fade(0.4, 0.8); group:Finish()");
    assert_eq!(alpha_after(&env, "assert(not group:IsPlaying())"), 0.2);
}

#[test]
fn a_flipbook_shows_the_cells_of_its_sheet_and_stays_at_the_last_one() {
    let env = scene(
        "region:SetTexture('Interface/File'); region:SetTexCoord(0, 0.5, 0, 1)
        group = region:CreateAnimationGroup()
        local book = group:CreateAnimation('FlipBook'); book:SetDuration(1)
        book:SetFlipBookRows(2); book:SetFlipBookColumns(2); book:SetFlipBookFrames(3)",
    );
    let shown_after = |code: &str| {
        env.exec(code).unwrap();
        env.fire_on_update(0.5).unwrap();
        let state = env.state().borrow();
        let id = state.widgets.get_id_by_name("AnimatedRegion").unwrap();
        state.widgets.get(id).unwrap().tex_coords.unwrap()
    };
    // The cells are those of the whole file, whatever the region showed of it.
    assert_eq!(shown_after("group:Play()"), (0.5, 1.0, 0.0, 0.5));
    let last = (0.0, 0.5, 0.5, 1.0);
    assert_eq!(shown_after(""), last);
    assert_eq!(shown_after("assert(not group:IsPlaying())"), last);
    // The cell is not taken for the sheet.
    assert_eq!(shown_after("group:Play()"), (0.5, 1.0, 0.0, 0.5));
}
