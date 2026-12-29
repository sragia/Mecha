//! Attributes of `UI.xsd` that set one property of a widget, and the textures of a Cooldown,
//! which are no regions of it.
//!
//! Every attribute names the setter method that has the same effect. The loader calls
//! that method, so an attribute cannot behave differently from its method.

use super::types::{FrameChildElement, FrameXml};
use super::types_elements::{FontStringXml, TextureXml, xml_bool};
use super::types_support::ColorXml;
use serde::{Deserialize, Deserializer};

/// `1` and `true` in any case are true, every other value is false.
pub(crate) fn boolean<'de, D: Deserializer<'de>>(source: D) -> Result<Option<bool>, D::Error> {
    let text = Option::<String>::deserialize(source)?;
    Ok(text.map(|text| xml_bool(text.trim())))
}

/// A value that is not a number counts as a missing attribute.
pub(crate) fn number<'de, D: Deserializer<'de>>(source: D) -> Result<Option<f64>, D::Error> {
    let text = Option::<String>::deserialize(source)?;
    Ok(text.and_then(|text| text.trim().parse().ok()))
}

#[derive(Debug, Clone, PartialEq)]
pub enum AttributeArgs {
    Boolean(bool),
    Number(f64),
    Text(String),
    /// A comma-separated list, passed as several arguments.
    List(Vec<String>),
    /// A file, `""` for a plain colour, and the four values of a colour.
    Texture(String, Option<ColorXml>),
    /// The four values of a colour.
    Color(ColorXml),
    /// The name of a Font object.
    Font(String),
    None,
}

/// A setter method and its arguments.
#[derive(Debug, Clone, PartialEq)]
pub struct AttributeCall {
    pub method: &'static str,
    pub args: AttributeArgs,
}

#[derive(Default)]
struct Calls(Vec<AttributeCall>);

/// The Lua arguments of a colour element. The loader of the engine resolves names.
pub type ColorArgs = fn(&ColorXml) -> String;

impl Calls {
    fn push(&mut self, method: &'static str, args: AttributeArgs) {
        self.0.push(AttributeCall { method, args });
    }

    fn booleans(&mut self, values: &[(&'static str, Option<bool>)]) {
        for (method, value) in values {
            if let Some(value) = value {
                self.push(method, AttributeArgs::Boolean(*value));
            }
        }
    }

    fn numbers(&mut self, values: &[(&'static str, Option<f64>)]) {
        for (method, value) in values {
            if let Some(value) = value {
                self.push(method, AttributeArgs::Number(*value));
            }
        }
    }

    fn list(&mut self, method: &'static str, value: Option<&str>) {
        let Some(value) = value else { return };
        let names = value.split(',').map(str::trim);
        let names = names.filter(|name| !name.is_empty()).map(str::to_string);
        self.push(method, AttributeArgs::List(names.collect()));
    }

    /// A method that only switches something on.
    fn switch(&mut self, method: &'static str, value: Option<bool>) {
        if value == Some(true) {
            self.push(method, AttributeArgs::None);
        }
    }
}

/// Names in the order of `Enum.StatusBarFillStyle`.
const FILL_STYLES: &[&str] = &["Standard", "StandardNoRangeFill", "Center", "Reverse"];
/// Names in the order of `Enum.StatusBarRenderMode`.
const RENDER_MODES: &[&str] = &["Linear", "Radial"];

/// The value of an enum member; an unknown name counts as a missing attribute.
fn enum_value(names: &[&str], name: Option<&str>) -> Option<f64> {
    let name = name?.trim();
    let position = names.iter().position(|known| known.eq_ignore_ascii_case(name))?;
    Some(position as f64)
}

impl FrameXml {
    /// The setter calls for the attributes of this element, without its templates.
    pub fn attribute_calls(&self) -> Vec<AttributeCall> {
        let mut calls = Calls::default();
        self.region_calls(&mut calls);
        self.window_calls(&mut calls);
        self.cooldown_calls(&mut calls);
        self.bar_calls(&mut calls);
        self.edit_box_calls(&mut calls);
        self.text_frame_calls(&mut calls);
        calls.0
    }

    fn region_calls(&self, calls: &mut Calls) {
        calls.booleans(&[
            ("SetCollapsesLayout", self.collapses_layout),
            ("SetIgnoreParentAlpha", self.ignore_parent_alpha),
            ("SetIgnoreParentScale", self.ignore_parent_scale),
            ("SetRoundLayoutToNearestPixel", self.round_layout_to_nearest_pixel),
        ]);
        calls.list("RegisterForDrag", self.register_for_drag.as_deref());
        calls.list("SetPassThroughButtons", self.pass_through_buttons.as_deref());
    }

    fn window_calls(&self, calls: &mut Calls) {
        calls.booleans(&[
            ("SetMovable", self.movable),
            ("SetResizable", self.resizable),
            ("SetDontSavePosition", self.dont_save_position),
            ("SetHyperlinksEnabled", self.hyperlinks_enabled),
            ("SetIsFrameBuffer", self.frame_buffer),
            ("SetIgnoringChildrenForBounds", self.ignore_children_for_bounds),
            ("SetFlattensRenderLayers", self.flatten_render_layers),
            ("SetChecked", self.checked),
        ]);
    }

    fn cooldown_calls(&self, calls: &mut Calls) {
        calls.booleans(&[
            ("SetReverse", self.reverse),
            ("SetHideCountdownNumbers", self.hide_countdown_numbers),
            ("SetDrawEdge", self.draw_edge),
            ("SetDrawBling", self.draw_bling),
            ("SetDrawSwipe", self.draw_swipe),
            ("SetUseCircularEdge", self.use_circular_edge),
        ]);
        calls.numbers(&[
            ("SetMinimumCountdownDuration", self.minimum_countdown_duration),
            ("SetRotation", self.rotation.map(f64::to_radians)),
        ]);
        for child in &self.children {
            let (method, texture) = match child {
                FrameChildElement::SwipeTexture(texture) => ("SetSwipeTexture", texture),
                FrameChildElement::EdgeTexture(texture) => ("SetEdgeTexture", texture),
                FrameChildElement::BlingTexture(texture) => ("SetBlingTexture", texture),
                _ => continue,
            };
            let file = texture.file.clone().unwrap_or_default();
            calls.push(method, AttributeArgs::Texture(file, texture.color.clone()));
        }
    }

    fn bar_calls(&self, calls: &mut Calls) {
        calls.booleans(&[
            ("SetObeyStepOnDrag", self.obey_step_on_drag),
            ("SetReverseFill", self.reverse_fill),
        ]);
        calls.numbers(&[
            ("SetValueStep", self.value_step),
            ("SetStepsPerPage", self.steps_per_page),
            ("SetFillStyle", enum_value(FILL_STYLES, self.fill_style.as_deref())),
            ("SetRenderMode", enum_value(RENDER_MODES, self.render_mode.as_deref())),
        ]);
    }

    fn edit_box_calls(&self, calls: &mut Calls) {
        calls.booleans(&[
            ("SetAutoFocus", self.auto_focus),
            ("SetNumeric", self.numeric),
            ("SetNumericFullRange", self.numeric_full_range),
            ("SetAlphabeticOnly", self.alphabetic_only),
            ("SetReadOnly", self.read_only),
            ("SetCountInvisibleLetters", self.count_invisible_letters),
            ("SetAltArrowKeyMode", self.ignore_arrows),
            ("SetPassword", self.password.as_deref().map(xml_bool)),
        ]);
        calls.numbers(&[
            ("SetBlinkSpeed", self.blink_speed),
            ("SetVisibleTextByteLimit", self.visible_bytes),
            ("SetHistoryLines", self.history_lines.map(f64::from)),
        ]);
        calls.switch("SetSecurityDisableSetText", self.security_disable_set_text);
        calls.switch("SetSecurityDisablePaste", self.security_disable_paste);
        if let Some(color) = self.highlight_color() {
            calls.push("SetHighlightColor", AttributeArgs::Color(color.clone()));
        }
    }

    fn text_frame_calls(&self, calls: &mut Calls) {
        if let Some(font) = &self.font {
            calls.push("SetFontObject", AttributeArgs::Font(font.clone()));
        }
        calls.booleans(&[("SetFading", self.fade)]);
        calls.numbers(&[
            ("SetFadeDuration", self.fade_duration),
            ("SetFadePower", self.fade_power),
            ("SetTimeVisible", self.display_duration),
            ("SetModelScale", self.model_scale),
            ("SetFogNear", self.fog_near),
            ("SetFogFar", self.fog_far),
        ]);
        if let Some(mode) = &self.insert_mode {
            calls.push("SetInsertMode", AttributeArgs::Text(mode.to_uppercase()));
        }
        if let Some(format) = &self.hyperlink_format {
            calls.push("SetHyperlinkFormat", AttributeArgs::Text(format.clone()));
        }
    }
}

/// Attributes that textures, lines and font strings share.
#[derive(Debug, Clone, Copy, Default)]
struct RegionFlags {
    collapses_layout: Option<bool>,
    ignore_parent_alpha: Option<bool>,
    ignore_parent_scale: Option<bool>,
    round_layout_to_nearest_pixel: Option<bool>,
}

impl RegionFlags {
    fn lua_calls(self, var: &str) -> Vec<String> {
        [
            ("SetCollapsesLayout", self.collapses_layout),
            ("SetIgnoreParentAlpha", self.ignore_parent_alpha),
            ("SetIgnoreParentScale", self.ignore_parent_scale),
            ("SetRoundLayoutToNearestPixel", self.round_layout_to_nearest_pixel),
        ]
        .into_iter()
        .filter_map(|(method, value)| Some(format!("{var}:{method}({})", value?)))
        .collect()
    }
}

impl TextureXml {
    /// Calls on the Lua variable `var` for the attributes that set one property.
    pub fn attribute_lua_calls(&self, var: &str) -> Vec<String> {
        let mut calls = RegionFlags {
            collapses_layout: self.collapses_layout,
            ignore_parent_alpha: self.ignore_parent_alpha,
            ignore_parent_scale: self.ignore_parent_scale,
            round_layout_to_nearest_pixel: self.round_layout_to_nearest_pixel,
        }
        .lua_calls(var);
        if let Some(desaturated) = self.desaturated {
            calls.push(format!("{var}:SetDesaturated({desaturated})"));
        }
        if let Some(degrees) = self.rotation {
            calls.push(format!("{var}:SetRotation({})", degrees.to_radians()));
        }
        if let Some(radial) = &self.radial_progress_bar {
            let values = [
                (
                    "Percent",
                    radial.bar_fill_percent.map(|value| value.to_string()),
                ),
                (
                    "StartOffset",
                    radial.start_offset.map(|value| value.to_string()),
                ),
                (
                    "EndOffset",
                    radial.end_offset.map(|value| value.to_string()),
                ),
                ("Reverse", radial.reverse.map(|value| value.to_string())),
                ("Feather", radial.feather.map(|value| value.to_string())),
            ];
            for (name, value) in values {
                let call = |value| format!("{var}:SetRadialProgressBar{name}({value})");
                calls.extend(value.map(call));
            }
        }
        calls
    }
}

impl FontStringXml {
    /// Calls on the Lua variable `var` for the attributes that set one property.
    pub fn attribute_lua_calls(&self, var: &str, color: ColorArgs) -> Vec<String> {
        let mut calls = RegionFlags {
            collapses_layout: self.collapses_layout,
            ignore_parent_alpha: self.ignore_parent_alpha,
            ignore_parent_scale: self.ignore_parent_scale,
            round_layout_to_nearest_pixel: self.round_layout_to_nearest_pixel,
        }
        .lua_calls(var);
        if let Some(wrap) = self.non_space_wrap {
            calls.push(format!("{var}:SetNonSpaceWrap({wrap})"));
        }
        if let Some(degrees) = self.degrees {
            calls.push(format!("{var}:SetRotation({})", degrees.to_radians()));
        }
        calls.extend(self.font_lua_calls(var, color));
        calls
    }

    /// The calls for spacing, indentation and shadow, which every text widget has.
    pub fn font_lua_calls(&self, var: &str, color: ColorArgs) -> Vec<String> {
        let mut calls = Vec::new();
        if let Some(spacing) = self.spacing {
            calls.push(format!("{var}:SetSpacing({spacing})"));
        }
        if let Some(indented) = self.indented {
            calls.push(format!("{var}:SetIndentedWordWrap({indented})"));
        }
        calls.extend(self.shadow_lua_calls(var, color));
        calls
    }

    fn shadow_lua_calls(&self, var: &str, color_args: ColorArgs) -> Vec<String> {
        let Some(shadow) = &self.shadow else {
            return Vec::new();
        };
        let mut calls = Vec::new();
        if let Some(offset) = &shadow.offset {
            calls.push(format!("{var}:SetShadowOffset({}, {})", offset.x(), offset.y()));
        }
        if let Some(color) = &shadow.color {
            calls.push(format!("{var}:SetShadowColor({})", color_args(color)));
        }
        calls
    }

    /// The font file, when `font` names a file.
    pub fn font_file(&self) -> Option<&str> {
        self.font.as_deref().filter(|font| is_font_file(font))
    }

    /// The Font object, when `font` names one.
    pub fn font_object_name(&self) -> Option<&str> {
        self.font.as_deref().filter(|font| !is_font_file(font))
    }

    /// The flags argument of `SetFont`, when the element names an outline.
    pub fn font_flags(&self) -> Option<String> {
        if self.outline.is_none() && self.monochrome.is_none() {
            return None;
        }
        let outline = self.outline.as_deref().unwrap_or_default();
        let mut flags = Vec::new();
        if outline.eq_ignore_ascii_case("NORMAL") {
            flags.push("OUTLINE");
        } else if outline.eq_ignore_ascii_case("THICK") {
            flags.push("THICKOUTLINE");
        }
        if self.monochrome == Some(true) {
            flags.push("MONOCHROME");
        }
        Some(flags.join(", "))
    }
}

fn is_font_file(font: &str) -> bool {
    font.contains(['\\', '/'])
}
