use super::{FontProperties, Frame, FrameStrata, WidgetType};
use crate::api_manifest::{ClientWidget, widget};

/// Seconds below which the client counts a cooldown in seconds instead of minutes.
const COOLDOWN_ABBREV_THRESHOLD: f64 = 120.0;
const COOLDOWN_MINIMUM_COUNTDOWN_MS: f64 = 2000.0;
const LINE_THICKNESS: f32 = 4.0;
const SLIDER_VALUE_STEP: f64 = 0.001;

impl Frame {
    /// The type of this widget in the observed client, which decides its methods and
    /// script handlers. `None` on clients without an API manifest.
    pub fn client_type(&self) -> Option<&'static ClientWidget> {
        self.object_type_name
            .as_deref()
            .and_then(widget)
            .or_else(|| widget(self.widget_type.as_str()))
    }

    /// The values a new widget has in the 12.2 client, where they differ from the older
    /// defaults of `Frame::default`.
    pub(super) fn apply_client_defaults(&mut self) {
        if !crate::client_profile::is_active_retail_12_2_0() {
            return;
        }
        match self.widget_type {
            WidgetType::StatusBar => self.statusbar_max = 0.0,
            WidgetType::Slider => {
                self.slider_max = 0.0;
                self.slider_step = SLIDER_VALUE_STEP;
                self.slider_steps_per_page = 0;
                self.slider_orientation = "VERTICAL".to_string();
            }
            WidgetType::EditBox => {
                self.editbox_auto_focus = true;
                self.editbox_auto_focus_pending = true;
                // The client sets both in the constructor (whoa), so a font does not change them.
                self.own_font_property(FontProperties::JUSTIFY_H);
                self.own_font_property(FontProperties::JUSTIFY_V);
            }
            WidgetType::Cooldown => {
                self.cooldown_draw_edge = true;
                self.cooldown_edge_scale = std::f64::consts::SQRT_2;
                self.cooldown_countdown_abbrev_threshold_seconds = COOLDOWN_ABBREV_THRESHOLD;
                self.cooldown_min_countdown_duration_ms = COOLDOWN_MINIMUM_COUNTDOWN_MS;
            }
            WidgetType::Line => self.line_thickness = LINE_THICKNESS,
            WidgetType::ColorSelect => self.set_mouse_enabled(true),
            WidgetType::SimpleHTML => self.set_mouse_enabled(false),
            WidgetType::GameTooltip => {
                // `GameTooltipTemplate` brings the TOOLTIP strata.
                self.frame_strata = FrameStrata::Medium;
                self.has_fixed_frame_strata = false;
            }
            _ => {}
        }
    }

    /// Same for the types this simulator keeps as a name on a plain `Frame`.
    pub(crate) fn apply_client_type_name_defaults(&mut self) {
        if matches!(self.object_type_name.as_deref(), Some("Browser" | "Checkout")) {
            self.set_mouse_enabled(true);
            self.mouse_wheel_enabled = true;
            self.resizable = true;
        }
    }
}
