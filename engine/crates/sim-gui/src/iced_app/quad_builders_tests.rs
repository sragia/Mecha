use super::*;
use wow_ui_sim::render::glyph::GlyphAtlas;
use wow_ui_sim::render::shader::GLYPH_ATLAS_TEX_INDEX;
use wow_ui_sim::render::widget_text::letter_scale;
use wow_ui_sim::widget::{Frame, TextJustify, TextSegment, WidgetRegistry, WidgetType};

fn has_glyph_color(batch: &QuadBatch, color: [f32; 4]) -> bool {
    batch
        .vertices
        .iter()
        .any(|vertex| vertex.tex_index == GLYPH_ATLAS_TEX_INDEX && vertex.color == color)
}

fn max_glyph_x(batch: &QuadBatch) -> f32 {
    batch
        .vertices
        .iter()
        .filter(|vertex| vertex.tex_index == GLYPH_ATLAS_TEX_INDEX && vertex.color[3] > 0.0)
        .map(|vertex| vertex.position[0])
        .fold(0.0, f32::max)
}

#[test]
fn fixed_width_fontstring_clips_no_wrap_text_to_bounds() {
    let mut frame = Frame::new(wow_ui_sim::widget::WidgetType::FontString, None, None);
    frame.width = 60.0;
    frame.height = 20.0;
    frame.width_is_text_auto = false;
    frame.word_wrap = false;

    let mut batch = QuadBatch::new();
    let mut font_sys = WowFontSystem::new();
    let mut glyph_atlas = GlyphAtlas::new();
    let mut text_renderer = WidgetTextRenderer {
        batch: &mut batch,
        font_sys: &mut font_sys,
        glyph_atlas: &mut glyph_atlas,
    };
    let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(60.0, 20.0));

    emit_widget_text_quads(
        &mut text_renderer,
        &frame,
        WidgetTextLayout {
            text: "Open quest gossip with completed incomplete reward quests".into(),
            bounds,
            justify_h: TextJustify::Left,
            justify_v: TextJustify::Center,
            stretch: 1.0,
            word_wrap: frame.word_wrap,
            max_lines: 0,
            truncate: true,
            scale: 1.0,
            alpha: 1.0,
        },
    );

    assert!(
        max_glyph_x(&batch) <= bounds.x + bounds.width + 0.5,
        "glyph vertices should be clipped to the FontString right edge"
    );
}

/// The width of the glyphs of "HHHHHHHH" drawn at `text_scale`.
fn drawn_text_width(text_scale: f64) -> f32 {
    let mut frame = Frame::new(WidgetType::FontString, None, None);
    frame.text = Some("HHHHHHHH".to_string());
    frame.text_scale = text_scale;
    let mut batch = QuadBatch::new();
    let mut font_sys = WowFontSystem::new();
    let mut glyph_atlas = GlyphAtlas::new();
    let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(600.0, 100.0));
    let layout = WidgetTextLayout::of_font_string(&font_sys, &frame, bounds).unwrap();
    let mut text_renderer = WidgetTextRenderer {
        batch: &mut batch,
        font_sys: &mut font_sys,
        glyph_atlas: &mut glyph_atlas,
    };
    emit_widget_text_quads(&mut text_renderer, &frame, layout);
    max_glyph_x(&batch)
}

#[test]
fn text_scale_scales_the_drawn_glyphs() {
    let (plain, scaled) = (drawn_text_width(1.0), drawn_text_width(2.0));
    assert!(plain > 0.0 && scaled > plain * 1.8, "{plain} {scaled}");
}

/// A frame that only has a nine-slice layout registered (no active backdrop)
/// must not emit any quads from `build_frame_quads`. The real nine-slice
/// rendering happens through the child Texture pass.
#[test]
fn build_frame_quads_emits_nothing_for_nine_slice_only_frame() {
    let mut frame = Frame::new(wow_ui_sim::widget::WidgetType::Frame, None, None);
    frame.nine_slice_layout = Some("ChatBubble".into());
    let mut batch = QuadBatch::default();
    let before = batch.vertices.len();
    build_frame_quads(
        &mut batch,
        Rectangle::new(iced::Point::new(0.0, 0.0), iced::Size::new(100.0, 50.0)),
        &frame,
        1.0,
    );
    assert_eq!(
        batch.vertices.len(),
        before,
        "nine-slice-only frame must not emit any quads from build_frame_quads"
    );
}

/// A backdrop is drawn from its files; its color tints them.
#[test]
fn enabled_backdrop_emits_its_background_file() {
    let mut frame = Frame::new(wow_ui_sim::widget::WidgetType::Frame, None, None);
    frame.backdrop.enabled = true;
    frame.backdrop.bg_file = Some("Interface/Test/Background".to_string());
    frame.backdrop.bg_color = Some(wow_ui_sim::widget::Color {
        r: 0.1,
        g: 0.2,
        b: 0.3,
        a: 1.0,
    });
    let mut batch = QuadBatch::default();
    backdrop::emit_backdrop_quads(
        &mut batch,
        Rectangle::new(iced::Point::new(0.0, 0.0), iced::Size::new(100.0, 50.0)),
        &frame,
        1.0,
    );
    assert_eq!(batch.texture_requests.len(), 1);
    assert_eq!(batch.vertices[0].color, [0.1, 0.2, 0.3, 1.0]);
}

#[test]
fn emit_widget_text_quads_uses_text_segment_colors() {
    let mut frame = Frame::new(wow_ui_sim::widget::WidgetType::FontString, None, None);
    frame.text = Some("AB".to_string());
    frame.text_segments = vec![
        TextSegment {
            text: "A".to_string(),
            color: wow_ui_sim::widget::Color::new(1.0, 0.0, 0.0, 1.0),
        },
        TextSegment {
            text: "B".to_string(),
            color: wow_ui_sim::widget::Color::new(0.0, 1.0, 0.0, 1.0),
        },
    ];

    let mut batch = QuadBatch::new();
    let mut font_sys = WowFontSystem::new();
    let mut glyph_atlas = GlyphAtlas::new();
    let mut text_renderer = WidgetTextRenderer {
        batch: &mut batch,
        font_sys: &mut font_sys,
        glyph_atlas: &mut glyph_atlas,
    };

    emit_widget_text_quads(
        &mut text_renderer,
        &frame,
        WidgetTextLayout {
            text: "AB".into(),
            bounds: Rectangle::new(iced::Point::new(0.0, 0.0), iced::Size::new(80.0, 24.0)),
            justify_h: TextJustify::Left,
            justify_v: TextJustify::Center,
            stretch: 1.0,
            word_wrap: false,
            max_lines: 0,
            truncate: false,
            scale: 1.0,
            alpha: 1.0,
        },
    );

    assert!(has_glyph_color(&batch, [1.0, 0.0, 0.0, 1.0]));
    assert!(has_glyph_color(&batch, [0.0, 1.0, 0.0, 1.0]));
}

fn render_fontstring_spacing(frame: &Frame, text: &str, width: f32) -> QuadBatch {
    let mut font_sys = WowFontSystem::new_without_casc();
    let mut glyph_atlas = GlyphAtlas::new();
    render_fontstring_spacing_with(frame, text, width, &mut font_sys, &mut glyph_atlas)
}

fn render_fontstring_spacing_with(
    frame: &Frame,
    text: &str,
    width: f32,
    font_sys: &mut WowFontSystem,
    glyph_atlas: &mut GlyphAtlas,
) -> QuadBatch {
    let mut batch = QuadBatch::new();
    let mut renderer = WidgetTextRenderer {
        batch: &mut batch,
        font_sys,
        glyph_atlas,
    };
    emit_widget_text_quads(
        &mut renderer,
        frame,
        WidgetTextLayout {
            text: text.into(),
            bounds: Rectangle::new(iced::Point::ORIGIN, iced::Size::new(width, 160.0)),
            justify_h: TextJustify::Left,
            justify_v: TextJustify::Left,
            stretch: 1.0,
            word_wrap: frame.word_wrap,
            max_lines: 0,
            truncate: false,
            scale: letter_scale(frame),
            alpha: 1.0,
        },
    );
    batch
}

fn glyph_quad_tops(batch: &QuadBatch) -> Vec<f32> {
    batch
        .vertices
        .chunks_exact(4)
        .filter(|quad| quad[0].tex_index == GLYPH_ATLAS_TEX_INDEX)
        .map(|quad| quad[0].position[1])
        .collect()
}

#[test]
fn fontstring_spacing_moves_second_rendered_line_without_moving_first() {
    let mut frame = Frame::new(WidgetType::FontString, None, None);
    frame.font_size = 16.0;
    let mut font_sys = WowFontSystem::new_without_casc();
    let mut glyph_atlas = GlyphAtlas::new();
    let zero =
        render_fontstring_spacing_with(&frame, "H\nH", 200.0, &mut font_sys, &mut glyph_atlas);
    frame.text_line_spacing = 6.0;
    let spaced =
        render_fontstring_spacing_with(&frame, "H\nH", 200.0, &mut font_sys, &mut glyph_atlas);
    let zero_tops = glyph_quad_tops(&zero);
    let spaced_tops = glyph_quad_tops(&spaced);
    assert_eq!(zero_tops.len(), 2, "both lines must rasterize glyph quads");
    assert_eq!(
        spaced_tops.len(),
        2,
        "both spaced lines must rasterize glyph quads"
    );
    assert_eq!(spaced_tops[0], zero_tops[0]);
    assert!((spaced_tops[1] - zero_tops[1] - 6.0).abs() < 0.01);
}

#[test]
fn segmented_fontstring_spacing_moves_colored_second_line() {
    let mut frame = Frame::new(WidgetType::FontString, None, None);
    frame.font_size = 16.0;
    frame.text_segments = vec![
        TextSegment {
            text: "H ".to_string(),
            color: wow_ui_sim::widget::Color::new(1.0, 0.0, 0.0, 1.0),
        },
        TextSegment {
            text: "H".to_string(),
            color: wow_ui_sim::widget::Color::new(0.0, 1.0, 0.0, 1.0),
        },
    ];
    let width = WowFontSystem::new_without_casc().measure_text_width("H ", None, 16.0) + 1.0;
    // Only a constrained FontString wraps (f244c4223e).
    frame.width = width;
    frame.width_is_text_auto = false;
    let zero = render_fontstring_spacing(&frame, "H H", width);
    frame.text_line_spacing = 6.0;
    let spaced = render_fontstring_spacing(&frame, "H H", width);
    let red_top = |batch: &QuadBatch| {
        batch
            .vertices
            .iter()
            .find(|v| v.color == [1.0, 0.0, 0.0, 1.0])
            .expect("red glyph")
            .position[1]
    };
    let green_top = |batch: &QuadBatch| {
        batch
            .vertices
            .iter()
            .find(|v| v.color == [0.0, 1.0, 0.0, 1.0])
            .expect("green glyph")
            .position[1]
    };
    assert_eq!(red_top(&zero), red_top(&spaced));
    assert!((green_top(&spaced) - green_top(&zero) - 6.0).abs() < 0.01);
}

/// Glyphs sit on physical pixels. Many of them per unit show the layout under
/// that rounding.
#[cfg(feature = "retail-12-0-5")]
const FINE_RASTER: f32 = 32.0;
/// `SetSmoothScaling` values and whether the line height is then exact: the
/// first `true` turns the pixel rounding off for good.
#[cfg(feature = "retail-12-0-5")]
const SMOOTH_FLIPS: [(bool, bool); 4] = [(false, false), (true, true), (false, true), (true, true)];

#[test]
#[cfg(feature = "retail-12-0-5")]
fn smooth_scaling_render_measure_and_cache_flips() {
    let env = wow_ui_sim::lua_api::WowLuaEnv::new().unwrap();
    env.exec(
        r#"
        fs = CreateFrame('Frame'):CreateFontString('SmoothRender')
        fs:SetFont('Fonts\\FRIZQT__.TTF', 12)
        fs:SetScale(1.1)
        fs:SetText('H\nH')
        fs:SetSmoothScaling(false)
    "#,
    )
    .unwrap();
    let mut font_sys = WowFontSystem::new_without_casc();
    env.set_font_system(std::rc::Rc::new(std::cell::RefCell::new(
        WowFontSystem::new_without_casc(),
    )));
    let mut atlas = GlyphAtlas::with_raster_scale(FINE_RASTER);
    let mut tops = Vec::new();
    for (smooth, exact) in SMOOTH_FLIPS {
        env.exec(&format!("fs:SetSmoothScaling({smooth})")).unwrap();
        let batch = {
            let mut state = env.state().borrow_mut();
            let id = state.widgets.get_id_by_name("SmoothRender").unwrap();
            let frame = state.widgets.get_mut(id).unwrap();
            frame.effective_scale = 1.1;
            render_fontstring_spacing_with(frame, "H\nH", 200.0, &mut font_sys, &mut atlas)
        };
        let positions = glyph_quad_tops(&batch);
        assert_eq!(positions.len(), 2);
        let separation = positions[1] - positions[0];
        // A line is as high as the font size, here 13.2.
        assert!((separation - 13.2).abs() < 2.0 / FINE_RASTER);
        if exact {
            let height: f64 = env
                .eval("fs:SetText('H'); return fs:GetStringHeight()")
                .unwrap();
            assert!((height as f32 * 1.1 - separation).abs() < 2.0 / FINE_RASTER);
            env.exec("fs:SetText('H\\nH')").unwrap();
        }
        tops.push(positions);
    }
    assert_ne!(tops[0], tops[1]);
    assert_eq!(tops[1], tops[2]);
    assert_eq!(tops[1], tops[3]);
}

#[test]
#[cfg(feature = "retail-12-0-5")]
fn smooth_scaling_wrapped_render_and_cached_measurement_agree() {
    let env = wow_ui_sim::lua_api::WowLuaEnv::new().unwrap();
    env.set_font_system(std::rc::Rc::new(std::cell::RefCell::new(
        WowFontSystem::new_without_casc(),
    )));
    env.exec(
        r#"
        fs = CreateFrame('Frame'):CreateFontString('SmoothWrappedRender')
        fs:SetFont('Fonts\\FRIZQT__.TTF', 12 * 1.1)
        fs:SetWidth(24)
        fs:SetText('H H H H')
    "#,
    )
    .unwrap();
    let mut fonts = WowFontSystem::new_without_casc();
    let mut atlas = GlyphAtlas::with_raster_scale(FINE_RASTER);
    let mut heights = Vec::new();
    for (smooth, exact) in SMOOTH_FLIPS {
        env.exec(&format!("fs:SetSmoothScaling({smooth})")).unwrap();
        let batch = {
            let state = env.state().borrow();
            let id = state.widgets.get_id_by_name("SmoothWrappedRender").unwrap();
            render_fontstring_spacing_with(
                state.widgets.get(id).unwrap(),
                "H H H H",
                24.0,
                &mut fonts,
                &mut atlas,
            )
        };
        let tops = glyph_quad_tops(&batch);
        assert_eq!(tops.len(), 4, "four real H glyphs");
        let first = tops.iter().copied().reduce(f32::min).unwrap();
        let last = tops.iter().copied().reduce(f32::max).unwrap();
        assert!(last > first, "fixture must actually wrap");
        let rendered_height = last - first + 13.2;
        let rule = wow_ui_sim::render::font::LineRule::new(exact, atlas.line_px_per_unit());
        let cached_height = wow_ui_sim::render::glyph::measure_text_height(
            &mut fonts,
            &mut atlas,
            wow_ui_sim::render::glyph::TextLayoutCacheRequest {
                text: "H H H H",
                bounds: Rectangle::new(iced::Point::ORIGIN, iced::Size::new(24.0, 0.0)),
                font_path: Some("Fonts\\FRIZQT__.TTF"),
                font_size: 12.0 * 1.1,
                word_wrap: true,
                max_lines: 0,
                spacing: 0.0,
                rule,
                indent: 0.0,
                truncate: None,
            },
        );
        // Four lines are each rounded to pixels in the picture.
        assert!((cached_height - rendered_height).abs() < 4.0 / FINE_RASTER);
        if exact {
            let measured: f64 = env.eval("return fs:GetStringHeight()").unwrap();
            assert!((measured as f32 - rendered_height).abs() < 4.0 / FINE_RASTER);
        }
        heights.push(cached_height);
    }
    assert!(heights[1] > heights[0]);
    assert_eq!(heights[1], heights[2]);
    assert_eq!(heights[1], heights[3]);
}

#[test]
fn tooltip_line_fontstrings_do_not_render_as_generic_fontstrings() {
    let mut registry = WidgetRegistry::new();
    let mut tooltip = Frame::new(
        WidgetType::GameTooltip,
        Some("GameTooltip".to_string()),
        None,
    );
    tooltip.id = 1;
    let mut line = Frame::new(
        WidgetType::FontString,
        Some("GameTooltipTextLeft1".to_string()),
        Some(1),
    );
    line.id = 2;
    line.parent_key = Some("TextLeft1".to_string());
    line.text = Some("Tooltip line backing text must not render twice".to_string());
    registry.register(tooltip);
    registry.register(line);

    let widget = registry
        .get(2)
        .expect("tooltip line fontstring should be registered");
    let frame = FrameQuadEmit {
        id: 2,
        widget,
        bounds: Rectangle::new(iced::Point::ORIGIN, iced::Size::new(0.0, 0.0)),
        clip_bounds: None,
        bar_fill: None,
        pressed_frame: None,
        hovered_frame: None,
        message_frames: None,
        tooltip_data: None,
        quest_blobs: None,
        registry: &registry,
        elapsed_secs: 0.0,
        eff_alpha: 1.0,
    };

    let mut batch = QuadBatch::new();
    let mut font_sys = WowFontSystem::new();
    let mut glyph_atlas = GlyphAtlas::new();
    let mut text_ctx = Some((&mut font_sys, &mut glyph_atlas));

    emit_frame_quads(&mut batch, &mut text_ctx, frame);

    assert!(
        batch
            .vertices
            .iter()
            .all(|vertex| vertex.tex_index != GLYPH_ATLAS_TEX_INDEX),
        "tooltip line backing FontStrings should not emit their own glyphs"
    );
}
