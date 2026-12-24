//! Natural FontString width with glyph overhang (issue #89, item 53).
//!
//! `overhang.ttf` advances every glyph by half an em. At 20 px the ink of `f`
//! ends 18 px and that of `n` 9 px from its origin; `j` starts 6 px left of it.
//!
//! MEASURED on 12.2.0.71601 (tests/conformance/client/12.2.0.71601-probe1.json, font.*): a glyph
//! advances by the next whole pixel above its advance, so these advance by 11 px and not by 10.
//! Four of the measured widths have a glyph with a whole advance and tell the two apart:
//! FRIZQT__ 9, 10 and 14, and ARIALN 24. The ink of the last glyph counts with one pixel more.

use std::cell::RefCell;
use std::rc::Rc;
use wow_ui_sim::lua_api::WowLuaEnv;
use wow_ui_sim::render::font::WowFontSystem;

const FONT: &[u8] = include_bytes!("fixtures/overhang_font/overhang.ttf");

fn widths(text: &str) -> (f64, f64) {
    let mut fonts = WowFontSystem::new_without_casc();
    assert!(fonts.register_font("Fonts\\Overhang.ttf", FONT.to_vec()));
    let env = WowLuaEnv::new().unwrap();
    env.set_font_system(Rc::new(RefCell::new(fonts)));
    env.eval(&format!(
        r#"
        local text = UIParent:CreateFontString()
        text:SetFont("Fonts\\Overhang.ttf", 20, "")
        text:SetPoint("CENTER")
        text:SetText("{text}")
        return text:GetStringWidth(), text:GetWidth()
        "#
    ))
    .unwrap()
}

#[test]
fn only_the_last_glyph_adds_its_overhang() {
    for (text, expected) in [
        ("f", 19.0),
        ("nf", 30.0),
        ("fn", 22.0),
        ("n", 11.0),
        ("j", 11.0),
    ] {
        let (string_width, width) = widths(text);
        assert_eq!(string_width, expected, "{text}");
        assert_eq!(width, string_width, "{text}");
    }
}
