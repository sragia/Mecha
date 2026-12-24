//! Profile-independent font measurement arithmetic.

/// Line height without a font system, which knows the pixel size: a line is as
/// high as its font (see `WowFontSystem::text_metrics`).
pub fn line_height_for_font_size(font_size: f32) -> Option<f32> {
    (font_size.is_finite() && font_size > 0.0).then_some(font_size)
}

pub fn spaced_text_height(base_height: f32, line_count: usize, spacing: f32) -> f32 {
    base_height + line_count.saturating_sub(1) as f32 * spacing
}
