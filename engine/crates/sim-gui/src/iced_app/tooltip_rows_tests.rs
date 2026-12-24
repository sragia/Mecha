//! The rows of a tooltip are drawn as what they are: FontStrings.

use wow_ui_sim::lua_api::WowLuaEnv;
use wow_ui_sim::render::QuadBatch;
use wow_ui_sim::render::font::WowFontSystem;
use wow_ui_sim::render::glyph::GlyphAtlas;
use wow_ui_sim::render::shader::GLYPH_ATLAS_TEX_INDEX;

/// The glyph quads of the UI as height and color, from top to bottom.
fn drawn_glyphs(env: &WowLuaEnv) -> Vec<(f32, [f32; 4])> {
    let batch = drawn_batch(env);
    let glyphs = batch.vertices.chunks_exact(4);
    glyphs
        .filter(|quad| quad[0].tex_index == GLYPH_ATLAS_TEX_INDEX)
        .map(|quad| (quad[2].position[1] - quad[0].position[1], quad[0].color))
        .collect()
}

fn drawn_batch(env: &WowLuaEnv) -> QuadBatch {
    let mut fonts = WowFontSystem::new_without_casc();
    let mut atlas = GlyphAtlas::new();
    let buckets = {
        let mut state = env.state().borrow_mut();
        super::prepare_tooltip_layout(&mut state, &mut fonts);
        let _ = state.get_strata_buckets();
        state.strata_buckets.as_ref().unwrap().clone()
    };
    let state = env.state().borrow();
    let tooltips = super::collect_tooltip_data(&state);
    let screen = (state.screen_width, state.screen_height);
    crate::iced_app::build_quad_batch_for_registry(
        crate::iced_app::RegistryQuadBatchParams::new(&state.widgets, screen, &buckets)
            .text_ctx(Some((&mut fonts, &mut atlas)))
            .tooltip_data(Some(&tooltips)),
    )
}

fn tooltip(rows: &str) -> WowLuaEnv {
    let env = WowLuaEnv::new().unwrap();
    env.set_screen_size(1024.0, 768.0);
    env.set_font_system(std::rc::Rc::new(std::cell::RefCell::new(
        WowFontSystem::new_without_casc(),
    )));
    env.exec(&format!(
        "RowTip = CreateFrame('GameTooltip', 'RowTip', UIParent)
        RowTip:SetOwner(UIParent, 'ANCHOR_CENTER')
        {rows}
        RowTip:Show()"
    ))
    .unwrap();
    env
}

#[test]
fn a_row_is_drawn_in_its_own_font() {
    let small = drawn_glyphs(&tooltip("RowTip:AddLine('H')"));
    let env = tooltip("RowTip:AddLine('H')");
    env.exec("RowTipTextLeft1:SetFont('Fonts\\\\FRIZQT__.TTF', 36, ''); RowTip:Show()")
        .unwrap();
    let large = drawn_glyphs(&env);
    assert_eq!(
        (small.len(), large.len()),
        (1, 1),
        "each glyph is drawn once"
    );
    assert!(large[0].0 > 2.0 * small[0].0, "{small:?} {large:?}");
}

#[test]
fn a_row_has_the_shadow_color_and_alpha_of_its_font_string() {
    let env = tooltip("RowTip:AddDoubleLine('H', 'H')");
    env.exec(
        "RowTip:SetAlpha(0.5)
        RowTipTextLeft1:SetTextColor(1, 0, 0)
        RowTipTextRight1:SetTextColor(0, 1, 0)
        RowTipTextRight1:SetShadowColor(0, 0, 1, 1)
        RowTipTextRight1:SetShadowOffset(1, -1)",
    )
    .unwrap();
    let colors: Vec<_> = drawn_glyphs(&env)
        .into_iter()
        .map(|glyph| glyph.1)
        .collect();
    assert_eq!(
        colors,
        [
            [1.0, 0.0, 0.0, 0.5],
            [0.0, 0.0, 1.0, 0.5],
            [0.0, 1.0, 0.0, 0.5]
        ]
    );
}

#[test]
fn named_colors_are_drawn_in_rows_and_other_font_strings() {
    let env = tooltip(
        "TEST_BLUE = { r = 0, g = 0, b = 1 }
        RowTip:AddLine('H|cnTEST_BLUE:H|r', 1, 0, 0)
        local other = UIParent:CreateFontString()
        other:SetFont('Fonts\\\\FRIZQT__.TTF', 12, '')
        other:SetPoint('TOP')
        other:SetText('|cnTEST_BLUE:H|r')",
    );
    let blue = drawn_glyphs(&env)
        .into_iter()
        .filter(|glyph| glyph.1 == [0.0, 0.0, 1.0, 1.0]);
    assert_eq!(blue.count(), 2);
}

/// The clients give out the FontString of a row; what Lua changes on it stays.
#[test]
fn a_row_keeps_what_lua_changes_on_it() {
    let env = tooltip("RowTip:AddLine('H', 1, 1, 1)");
    env.exec(
        "RowTip:GetLeftLine(1):SetText('HH')
        RowTip:GetLeftLine(1):SetTextColor(1, 0, 0)
        RowTip:Show()
        assert(RowTip:GetLeftLine(1):GetText() == 'HH')
        RowTip:AppendText('H')",
    )
    .unwrap();
    let colors: Vec<_> = drawn_glyphs(&env)
        .into_iter()
        .map(|glyph| glyph.1)
        .collect();
    assert_eq!(colors, [[1.0, 0.0, 0.0, 1.0]; 3]);
}

#[test]
fn rows_that_are_replaced_at_once_are_drawn() {
    let env = tooltip("RowTip:AddLine('one') RowTip:AddLine('two') RowTip:AddLine('three')");
    env.exec(
        "local frame = CreateFrame('Frame', 'HH', UIParent)
        frame:SetSize(10, 10)
        A_Admin.SetMouseOverFrame(frame)
        RowTip:SetFrameStack(true, true)
        assert(RowTipTextLeft1:GetText() == 'HH')
        assert(RowTipTextLeft2:GetText() == 'Parent: UIParent')
        assert(not RowTipTextLeft3:IsShown())",
    )
    .unwrap();
    assert_eq!(drawn_glyphs(&env).len(), "HHParent:UIParent".len());
}

/// The rows that the data has no longer are not drawn, whatever replaced it.
#[test]
fn rows_that_the_data_lost_are_not_drawn() {
    let rows = "RowTip:AddDoubleLine('one', 'two') RowTip:AddLine('three')";
    for replace in [
        "RowTip:SetText('H')",
        "RowTip:Show() RowTip:SetText('H')",
        "RowTip:SetOwner(UIParent, 'ANCHOR_CENTER') RowTip:AddLine('H')",
        "RowTip:ClearLines() RowTip:AddLine('H')",
        "A_Admin.SetMouseOverFrame(nil) RowTip:SetFrameStack() RowTip:AddLine('H')",
    ] {
        let env = tooltip(&format!("{rows} {replace}"));
        assert_eq!(drawn_glyphs(&env).len(), 1, "{replace}");
    }
}

#[test]
fn copied_rows_are_drawn_in_both_tooltips() {
    let env = tooltip("RowTip:AddDoubleLine('HH', 'H')");
    env.exec(
        "CopyTip = CreateFrame('GameTooltip', 'CopyTip', UIParent)
        CopyTip:SetOwner(UIParent, 'ANCHOR_CENTER')
        CopyTip:CopyTooltip(RowTip)
        CopyTip:Show()
        assert(CopyTipTextLeft1:GetText() == 'HH' and RowTipTextLeft1:GetText() == 'HH')",
    )
    .unwrap();
    assert_eq!(drawn_glyphs(&env).len(), 6);
}

/// Its background and border come with the template, so nothing covers the rows.
#[test]
fn a_tooltip_without_a_template_draws_only_its_rows() {
    let env = tooltip("RowTip:AddLine('one') RowTip:AddDoubleLine('two', 'right')");
    let quads = |env: &WowLuaEnv| drawn_batch(env).vertices.len() / 4;
    let with_rows = quads(&env);
    env.exec("RowTip:Hide()").unwrap();
    assert_eq!(with_rows - quads(&env), "onetworight".len());
}

/// Libraries that read tooltips create their own FontStrings for the rows.
#[test]
fn font_strings_of_the_addon_become_the_next_rows() {
    let env = tooltip(
        "RowTip:ClearLines()
        local font = CreateFont('RowFont')
        font:SetFont('Fonts\\\\FRIZQT__.TTF', 36, '')
        rows = {}
        for i = 1, 2 do
            rows[i] = { RowTip:CreateFontString(), RowTip:CreateFontString() }
            rows[i][1]:SetFontObject(font)
            RowTip:AddFontStrings(rows[i][1], rows[i][2])
        end
        RowTip:AddLine('one') RowTip:AddDoubleLine('two', 'right') RowTip:AddLine('three')",
    );
    env.exec(
        "assert(rows[1][1]:GetText() == 'one' and rows[1][1] == RowTip:GetLeftLine(1))
        assert(rows[2][1]:GetText() == 'two' and rows[2][2]:GetText() == 'right')
        assert(RowTip:GetLeftLine(3):GetFontObject() == RowFont)
        RowTip:SetText('new')
        assert(rows[1][1]:GetText() == 'new' and not rows[2][1]:IsShown())",
    )
    .unwrap();
}
