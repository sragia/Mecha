//! The track of a slider whose thumb is dragged.

pub(super) struct SliderDragTrack {
    vertical: bool,
    start: f32,
    travel: f32,
}

impl SliderDragTrack {
    pub(super) fn new(
        widgets: &wow_ui_sim::widget::WidgetRegistry,
        slider: &wow_ui_sim::widget::Frame,
    ) -> Option<Self> {
        let track =
            wow_ui_sim::layout::apply_scroll_offsets(widgets, slider.id, slider.layout_rect?);
        let thumb = slider
            .children_keys
            .get("ThumbTexture")
            .and_then(|id| widgets.get(*id))
            .and_then(|thumb| thumb.layout_rect);
        let vertical = slider.slider_orientation == "VERTICAL";
        let (origin, track_extent, thumb_extent) = if vertical {
            (track.y, track.height, thumb.map_or(0.0, |rect| rect.height))
        } else {
            (track.x, track.width, thumb.map_or(0.0, |rect| rect.width))
        };
        let scale = wow_ui_sim::render::texture::UI_SCALE;
        let start = (origin + thumb_extent * 0.5) * scale;
        let travel = (track_extent - thumb_extent) * scale;
        (start.is_finite() && travel.is_finite() && travel > 0.0).then_some(Self {
            vertical,
            start,
            travel,
        })
    }

    fn cursor_axis(&self, pos: iced::Point) -> f32 {
        if self.vertical { pos.y } else { pos.x }
    }

    pub(super) fn grab_offset(
        &self,
        slider: &wow_ui_sim::widget::Frame,
        pos: iced::Point,
    ) -> Option<f32> {
        let span = slider.slider_max - slider.slider_min;
        if !span.is_finite() || span <= 0.0 {
            return None;
        }
        let fraction = ((slider.slider_value - slider.slider_min) / span).clamp(0.0, 1.0);
        let offset = self.cursor_axis(pos) - (self.start + fraction as f32 * self.travel);
        offset.is_finite().then_some(offset)
    }

    pub(super) fn value_at(
        &self,
        slider: &wow_ui_sim::widget::Frame,
        pos: iced::Point,
        grab_offset: f32,
    ) -> Option<f64> {
        let span = slider.slider_max - slider.slider_min;
        let fraction = (self.cursor_axis(pos) - grab_offset - self.start) / self.travel;
        if !span.is_finite() || span <= 0.0 || !fraction.is_finite() {
            return None;
        }
        Some(slider.slider_min + span * f64::from(fraction.clamp(0.0, 1.0)))
    }
}
