//! Nameplates take the mouse where no frame does.

use super::test_support::*;
use super::*;
use wow_ui_sim::screen::ScreenKind;

fn center_of(app: &App, name: &str) -> (u64, Point) {
    let env = app.env.borrow();
    let mut state = env.state().borrow_mut();
    state.ensure_layout_rects();
    let id = state.widgets.get_id_by_name(name).expect("frame");
    let frame = state.widgets.get(id).expect("frame");
    let rect = frame.layout_rect.expect("rect");
    (
        id,
        Point::new(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0),
    )
}

fn check(app: &App, script: &str) {
    app.env.borrow().exec(script).expect(script);
}

#[test]
fn a_nameplate_takes_the_mouse_where_no_frame_does() {
    let mut app = build_test_app(ScreenKind::Game);
    app.env.borrow().set_logged_in(true);
    check(
        &app,
        r#"
        A_Admin.SetManualClock(0)
        -- As Blizzard's interface has it.
        WorldFrame:SetPoint("TOPLEFT"); WorldFrame:SetPoint("BOTTOMRIGHT")
        C_NamePlate.SetNamePlateSize(110, 45)
        A_Admin.AddWorldUnit({ name = "First" })
        A_Admin.AddWorldUnit({ name = "Second" })
        A_Admin.SetInCombat(true)
        for _, plate in ipairs(C_NamePlate.GetNamePlates()) do plate:SetAllHitTestPoints(plate) end
        Cover = CreateFrame("Button", "Cover", UIParent)
        Cover:SetAllPoints(NamePlate2)
        "#,
    );
    rebuild_hittable_cache(&app);
    let (first, on_first) = center_of(&app, "NamePlate1");
    let (cover, on_second) = center_of(&app, "Cover");

    app.handle_mouse_move(on_first);
    assert_eq!(app.hit_test(on_first), Some(first));
    check(&app, "assert(UnitName('mouseover') == 'First')");
    app.handle_mouse_down(on_first);
    check(
        &app,
        "assert(not UnitExists('target'), 'the button is still down')",
    );
    app.handle_mouse_up(on_first);
    check(&app, "assert(UnitName('target') == 'First')");

    app.handle_mouse_move(on_second);
    assert_eq!(app.hit_test(on_second), Some(cover));
    check(
        &app,
        "assert(not UnitExists('mouseover'), 'a frame is above the nameplate')",
    );
    app.handle_mouse_down(on_second);
    app.handle_mouse_up(on_second);
    check(
        &app,
        "assert(UnitName('target') == 'First', 'the frame took the click')",
    );
}
