//! Render invalidation for animations: a pulse the player can see marks its texture dirty, one
//! under a fully transparent parent does not, and a move marks all that moves along.

use super::*;

fn pulse_setup(parent_alpha: f32) -> String {
    format!(
        r#"
        PulseParent = CreateFrame("Frame", "PulseParent", UIParent)
        PulseParent:SetSize(100, 100)
        PulseParent:SetPoint("CENTER")
        PulseParent:SetAlpha({parent_alpha})
        PulseGlow = PulseParent:CreateTexture("PulseGlow", "ARTWORK")
        PulseGlow:SetAllPoints()
        local group = PulseGlow:CreateAnimationGroup()
        group:SetLooping("BOUNCE")
        local fade = group:CreateAnimation("Alpha")
        fade:SetFromAlpha(0.25)
        fade:SetToAlpha(0.5)
        fade:SetDuration(0.75)
        group:Play()
    "#
    )
}

struct PulseTick {
    dirtied: Vec<String>,
    alpha_before: f64,
    alpha_after: f64,
}

/// Advances animations one frame and reports which pulse frames it dirtied
/// and the glow alpha on either side of that frame.
fn advance_pulse_one_tick(t: &TestCtx) -> PulseTick {
    t.env.fire_on_update(0.016).unwrap();
    let alpha_before: f64 = t.env.eval("return PulseGlow:GetAlpha()").unwrap();
    let dirtied = dirtied_by_a_tick(t);
    let alpha_after: f64 = t.env.eval("return PulseGlow:GetAlpha()").unwrap();
    PulseTick {
        dirtied,
        alpha_before,
        alpha_after,
    }
}

/// The names of the pulse frames that have to be drawn again after a tenth of a second.
fn dirtied_by_a_tick(t: &TestCtx) -> Vec<String> {
    let _ = t.env.state().borrow().widgets.take_render_dirty_with_ids();
    t.env.fire_on_update(0.1).unwrap();
    let state = t.env.state().borrow();
    let (_, ids) = state.widgets.take_render_dirty_with_ids();
    let mut names: Vec<String> = ids
        .unwrap_or_default()
        .into_iter()
        .filter_map(|id| state.widgets.get(id).and_then(|f| f.name.clone()))
        .filter(|name| name.starts_with("Pulse"))
        .collect();
    names.sort();
    names
}

#[test]
fn visible_alpha_animation_marks_its_texture_dirty() {
    let (t, _) = load_test_lua("anim-dirty-visible", &pulse_setup(1.0));
    let tick = advance_pulse_one_tick(&t);

    assert_eq!(tick.dirtied, vec!["PulseGlow"]);
    assert!(
        tick.alpha_after > tick.alpha_before,
        "{} -> {}",
        tick.alpha_before,
        tick.alpha_after
    );
}

#[test]
fn alpha_animation_under_transparent_parent_stays_clean() {
    let (t, _) = load_test_lua("anim-dirty-hidden", &pulse_setup(0.0));
    let tick = advance_pulse_one_tick(&t);

    assert_eq!(tick.dirtied, Vec::<String>::new());
    // The animation still runs; only the invisible redraw is skipped.
    assert!(
        tick.alpha_after > tick.alpha_before,
        "{} -> {}",
        tick.alpha_before,
        tick.alpha_after
    );
}

#[test]
fn a_move_marks_what_moves_along_in_other_strata_until_it_stands_still() {
    let (t, _) = load_test_lua(
        "anim-dirty-move",
        r#"
        local frame = CreateFrame("Frame", "PulseFrame", UIParent)
        frame:SetSize(100, 100)
        frame:SetPoint("CENTER")
        local dialog = CreateFrame("Frame", "PulseDialog", frame)
        dialog:SetAllPoints()
        dialog:SetFrameStrata("DIALOG")
        local mask = dialog:CreateMaskTexture("PulseMask")
        mask:SetAllPoints()
        local masked = UIParent:CreateTexture("PulseMasked")
        masked:SetAllPoints(frame)
        masked:AddMaskTexture(mask)
        local group = frame:CreateAnimationGroup()
        local move = group:CreateAnimation("Translation")
        move:SetOffset(10, 0)
        move:SetDuration(1)
        move:SetEndDelay(5)
        group:Play()
    "#,
    );

    // The masked texture stays and looks different.
    let moving = ["PulseDialog", "PulseFrame", "PulseMask", "PulseMasked"];
    assert_eq!(dirtied_by_a_tick(&t), moving);
    t.env.fire_on_update(1.0).unwrap();
    assert_eq!(dirtied_by_a_tick(&t), Vec::<String>::new());
}
