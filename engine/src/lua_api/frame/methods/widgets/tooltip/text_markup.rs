//! Presentation-only interpretation of copied tooltip color markup. The escapes
//! are read by [`read_color_escape`]; only the color of a name is found here.
use crate::client_profile::ACTIVE;
use crate::lua_api::global_colors::client_color_rgb;
use rilua::vm::state::LuaState;
use sim_render::wow_markup::{ColorToken, NamedColor, read_color_escape, read_named_color};

pub(super) fn presentation_segments(
    state: &mut LuaState,
    text: &str,
    color: (f32, f32, f32),
) -> Vec<crate::lua_api::tooltip::TooltipTextSegment> {
    parse_tooltip_color_segments(
        state,
        text,
        (f64::from(color.0), f64::from(color.1), f64::from(color.2)),
    )
    .1
    .into_iter()
    .map(|segment| crate::lua_api::tooltip::TooltipTextSegment {
        text: segment.text,
        color: (
            segment.color.0 as f32,
            segment.color.1 as f32,
            segment.color.2 as f32,
        ),
    })
    .collect()
}

pub(crate) struct ParsedTooltipText {
    pub(crate) text: String,
    pub(crate) color: Option<(f64, f64, f64)>,
    pub(crate) segments: Vec<TooltipColorSegment>,
}

pub(crate) struct TooltipColorSegment {
    pub(crate) text: String,
    pub(crate) color: (f64, f64, f64),
}

pub(crate) fn tooltip_line_text_and_color(
    state: &mut LuaState,
    text: &str,
    explicit_color: Option<(f64, f64, f64)>,
) -> ParsedTooltipText {
    let color = explicit_color.or_else(|| full_line_color_markup(state, text));
    let base_color = color
        .or_else(|| client_color_rgb(state, "NORMAL_FONT_COLOR"))
        .unwrap_or((1.0, 0.82, 0.0));
    let (text, segments) = parse_tooltip_color_segments(state, text, base_color);
    ParsedTooltipText {
        text,
        color,
        segments,
    }
}

fn full_line_color_markup(state: &mut LuaState, text: &str) -> Option<(f64, f64, f64)> {
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    if let Some(color) = full_line_named_color_markup(state, text) {
        return Some(color);
    }
    full_line_hex_color_markup(text)
}

fn full_line_named_color_markup(state: &mut LuaState, text: &str) -> Option<(f64, f64, f64)> {
    let rest = text.strip_prefix("|cn")?;
    let (color_name, colored_text) = rest.split_once(':')?;
    has_closing_color_reset(colored_text).then(|| global_color(state, color_name.as_bytes()))?
}

fn full_line_hex_color_markup(text: &str) -> Option<(f64, f64, f64)> {
    let rest = after_color_code(text)?;
    let (hex, colored_text) = rest.split_at_checked(8)?;
    if !is_hex_color(hex) || !has_closing_color_reset(colored_text) {
=======
    let (length, token) = read_color_escape(text)?;
    if !has_closing_color_reset(&text[length..]) {
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        return None;
    }
    match token {
        ColorToken::Literal(rgba) => rgba.map(rgb_from_rgba),
        ColorToken::Named(name) => named_color(state, &name),
        ColorToken::Reset => None,
    }
}

/// The client's own texts have the code also in capitals.
fn after_color_code(text: &str) -> Option<&str> {
    text.strip_prefix("|c").or_else(|| text.strip_prefix("|C"))
}

fn has_closing_color_reset(text: &str) -> bool {
    text.ends_with("|r") || text.ends_with("|R")
}

pub(crate) fn parse_tooltip_color_segments(
    state: &mut LuaState,
    text: &str,
    base_color: (f64, f64, f64),
) -> (String, Vec<TooltipColorSegment>) {
    let mut stripped = String::with_capacity(text.len());
    let mut segments = Vec::new();
    let mut segment_text = String::new();
    let mut current_color = base_color;
    let mut color_stack = Vec::new();
    let mut saw_markup = false;
    let mut index = 0;

    while index < text.len() {
        let rest = &text[index..];
        if let Some(markup) = parse_color_markup(state, rest, base_color) {
            push_color_segment(&mut segments, &mut segment_text, current_color);
            match markup.action {
                ColorMarkupAction::Push(color) => {
                    color_stack.push(current_color);
                    current_color = color;
                }
                ColorMarkupAction::Pop => {
                    current_color = color_stack.pop().unwrap_or(base_color);
                }
            }
            saw_markup = true;
            index += markup.len;
            continue;
        }

        let ch = rest.chars().next().expect("index should be in bounds");
        stripped.push(ch);
        segment_text.push(ch);
        index += ch.len_utf8();
    }

    push_color_segment(&mut segments, &mut segment_text, current_color);
    if !saw_markup {
        segments.clear();
    }

    (stripped, segments)
}

struct ParsedColorMarkup {
    len: usize,
    action: ColorMarkupAction,
}

enum ColorMarkupAction {
    Push((f64, f64, f64)),
    Pop,
}

fn parse_color_markup(
    state: &mut LuaState,
    text: &str,
    base_color: (f64, f64, f64),
) -> Option<ParsedColorMarkup> {
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    if let Some(rest) = text.strip_prefix("|cn")
        && let Some(colon_index) = rest.find(':')
    {
        let name = &rest[..colon_index];
        let color = global_color(state, name.as_bytes())?;
        return Some(ParsedColorMarkup {
            len: "|cn".len() + colon_index + ":".len(),
            action: ColorMarkupAction::Push(color),
        });
    }
    if let Some(rest) = after_color_code(text) {
        let (hex, _) = rest.split_at_checked(8)?;
        if is_hex_color(hex) {
            let color = rgb_from_argb_hex(hex)?;
            return Some(ParsedColorMarkup {
                len: "|c".len() + hex.len(),
                action: ColorMarkupAction::Push(color),
            });
=======
    let (len, token) = read_color_escape(text)?;
    let action = match token {
        ColorToken::Literal(rgba) => {
            ColorMarkupAction::Push(rgba.map_or(base_color, rgb_from_rgba))
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        }
        ColorToken::Named(name) => ColorMarkupAction::Push(named_color(state, &name)?),
        ColorToken::Reset => ColorMarkupAction::Pop,
    };
    Some(ParsedColorMarkup { len, action })
}

fn push_color_segment(
    segments: &mut Vec<TooltipColorSegment>,
    segment_text: &mut String,
    color: (f64, f64, f64),
) {
    if segment_text.is_empty() {
        return;
    }
    segments.push(TooltipColorSegment {
        text: std::mem::take(segment_text),
        color,
    });
}

fn rgb_from_rgba([red, green, blue, _alpha]: [u8; 4]) -> (f64, f64, f64) {
    (
        f64::from(red) / 255.0,
        f64::from(green) / 255.0,
        f64::from(blue) / 255.0,
    )
}

/// Color of a `|cnNAME:` escape; `None` rejects the escape, which then stays as
/// text. The client rows resolve a name, never the Lua global (answer 178).
fn named_color(state: &mut LuaState, name: &str) -> Option<(f64, f64, f64)> {
    // UNKNOWN for Wrath 3.3.5a: no evidence for `|cn`. A tooltip line keeps the
    // constant that `client_color_rgb` reads there.
    if !ACTIVE.publishes_global_color_rows() {
        return client_color_rgb(state, name);
    }
    match read_named_color(name)? {
        NamedColor::Row(row) => client_color_rgb(state, row),
        NamedColor::Quality(quality) => Some(quality_color(state, quality)),
    }
}

/// The color that `GetItemQualityColor` gives.
fn quality_color(state: &mut LuaState, quality: u8) -> (f64, f64, f64) {
    let (word, _) = crate::c_api::item_quality_color::quality_record(state, i32::from(quality));
    let [red, green, blue, _] = crate::c_api::c_ui_color::channels_from_packed_color(word);
    (red, green, blue)
}
