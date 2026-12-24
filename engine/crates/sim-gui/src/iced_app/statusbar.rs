//! What the texture of a StatusBar shows. The layout already places it on the filled part.

use std::collections::HashMap;
use wow_ui_sim::widget::{Color, WidgetType};

/// The part of its file that the texture of a bar shows.
///
/// A radial bar shows its value as a sector of the whole picture. For the others, MEASURED on
/// 12.2.0.71601 (tests/render/reference): as much of the file as of the bar is filled, always
/// counted from the file's left end (its bottom on a vertical bar), wherever the fill is.
pub(super) struct StatusBarFill {
    pub fraction: f32,
    pub radial: bool,
    pub vertical: bool,
    pub color: Option<Color>,
}

/// Collect fill info for StatusBar bar textures visible in the render list.
///
/// Only scans the render list (visible frames), not the entire registry.
pub(super) fn collect_statusbar_fills(
    render_list: &[(
        u64,
        wow_ui_sim::LayoutRect,
        Option<wow_ui_sim::LayoutRect>,
        f32,
    )],
    registry: &wow_ui_sim::widget::WidgetRegistry,
) -> HashMap<u64, StatusBarFill> {
    let mut fills = HashMap::new();
    for &(id, rect, _, _) in render_list {
        let Some(frame) = registry.get(id) else {
            continue;
        };
        if frame.widget_type != WidgetType::StatusBar {
            continue;
        }
        let Some(bar_id) = frame.statusbar_bar_id else {
            continue;
        };
        fills.insert(
            bar_id,
            StatusBarFill {
                fraction: if frame.statusbar_radial {
                    wow_ui_sim::layout::status_bar_value_fraction(frame)
                } else {
                    wow_ui_sim::layout::status_bar_fill_fraction(frame, rect)
                },
                radial: frame.statusbar_radial,
                vertical: frame.is_vertical_bar(),
                color: frame.statusbar_color,
            },
        );
    }
    fills
}

#[cfg(test)]
mod tests {
    use super::collect_statusbar_fills;
    use wow_ui_sim::LayoutRect;
    use wow_ui_sim::lua_api::WowLuaEnv;

    #[test]
    fn lua_statusbar_orientation_reaches_collected_fill() {
        let env = WowLuaEnv::new().unwrap();
        env.eval::<()>(
            r#"
            local bar = CreateFrame("StatusBar", "CollectedVerticalBar", UIParent)
            bar:SetOrientation("VERTICAL")
            bar:SetMinMaxValues(0, 100)
            bar:SetValue(25)
            bar:SetStatusBarTexture("Interface\\Buttons\\WHITE8X8")
        "#,
        )
        .unwrap();
        let state = env.state().borrow();
        let id = state
            .widgets
            .get_id_by_name("CollectedVerticalBar")
            .unwrap();
        let fills = collect_statusbar_fills(
            &[(
                id,
                LayoutRect {
                    x: 0.0,
                    y: 0.0,
                    width: 30.0,
                    height: 80.0,
                },
                None,
                1.0,
            )],
            &state.widgets,
        );
        let fill = fills
            .values()
            .next()
            .expect("Lua StatusBar texture has a collected fill");
        assert!(fill.vertical);
        assert_eq!(fill.fraction, 0.25);
    }
}
