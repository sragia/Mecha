#![cfg(any(feature = "client-retail", feature = "client-wowforever"))]

use wow_ui_sim::lua_api::WowLuaEnv;

const TARGET_ARGUMENTS: &str = r#"
    local owner = CreateFrame('Frame')
    local group = owner:CreateAnimationGroup()
    local anim = group:CreateAnimation('Alpha')
    local frame = CreateFrame('Frame', 'AnimationTargetProbe')
    local texture = frame:CreateTexture()
    assert(anim:GetTarget() == owner)
    local function assigned(...)
        assert(select('#', ...) == 1 and (...) == true)
    end
    assigned(anim:SetTarget(frame))
    assert(anim:GetTarget() == frame)
    assigned(anim:SetTarget(texture))
    assert(anim:GetTarget() == texture)
    local function reject(reason, ...)
        local ok, message = pcall(anim.SetTarget, anim, ...)
        local expected = "bad argument #1 to 'SetTarget' (" .. reason .. "Usage: local success = self:SetTarget(target))"
        assert(not ok and message:sub(-#expected) == expected, tostring(message))
        assert(anim:GetTarget() == texture, 'rejection must preserve the target')
    end
    reject('')
    reject('', nil)
    for _, invalid in ipairs({'AnimationTargetProbe', 3, false}) do
        reject("Attempt to find 'this' in non-table object (used '.' instead of ':' ?) - ", invalid)
    end
    reject('Wrong object type for function - ', {})
    reject('Wrong object type for function - ', group)
    assigned(anim:SetTargetKey('MissingTarget'))
    local function absent(...) assert(select('#', ...) == 1 and (...) == nil) end
    absent(anim:GetTarget())
"#;

#[test]
fn animation_target_arguments_and_effective_identity() {
    WowLuaEnv::new().unwrap().exec(TARGET_ARGUMENTS).unwrap();
}

#[test]
fn alpha_animation_applies_to_the_explicit_target_not_its_owner() {
    let env = WowLuaEnv::new().unwrap();
    env.exec(
        r#"
        Owner = CreateFrame('Frame')
        Target = CreateFrame('Frame')
        local group = Owner:CreateAnimationGroup()
        local anim = group:CreateAnimation('Alpha')
        anim:SetDuration(1)
        anim:SetFromAlpha(0)
        anim:SetToAlpha(1)
        assert(anim:SetTarget(Target))
        group:Play()
    "#,
    )
    .unwrap();
    env.fire_on_update(0.5).unwrap();
    env.exec("assert(Owner:GetAlpha() == 1 and Target:GetAlpha() == 0.5)")
        .unwrap();
}

#[test]
fn animations_find_their_target_by_name_and_by_a_path_of_keys() {
    let env = WowLuaEnv::new().unwrap();
    env.exec(
        r#"
        local toast = CreateFrame('Frame', 'TargetToast')
        toast.Text = toast:CreateTexture('TargetToastText')
        toast.Box = CreateFrame('Frame', nil, toast)
        toast.Box.Glow = toast.Box:CreateTexture()
        local function targets(owner, method, name, expected)
            local animation = owner:CreateAnimationGroup():CreateAnimation('Alpha')
            local found = animation[method](animation, name)
            assert(animation:GetTarget() == expected, method .. ' ' .. name)
            return found, animation
        end
        targets(toast, 'SetChildKey', 'Box.Glow', toast.Box.Glow)
        targets(toast.Box, 'SetChildKey', '$parent.Text', toast.Text)
        assert(targets(toast, 'SetTargetName', '$parentText', toast.Text) == true)
        assert(targets(toast, 'SetTargetKey', '$parent.$parent.Box.Glow', toast.Box.Glow) == true)
        assert(targets(toast, 'SetTargetKey', '$parent.$parent', toast) == true)
        local found, animation = targets(toast, 'SetTargetName', 'TargetLater', nil)
        assert(found == false)
        assert(animation:GetTarget() == nil)
        local later = toast:CreateTexture('TargetLater')
        assert(animation:GetTarget() == later)
    "#,
    )
    .unwrap();
}
