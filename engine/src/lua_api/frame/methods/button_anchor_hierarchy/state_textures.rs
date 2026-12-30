//! Which of its textures a button shows (3.3.5: whoa, `CSimpleButton` and `CSimpleCheckbox`). The
//! client shows and hides them only when the state or a texture changes, so an addon can hide the
//! one that shows. See docs/specs/button-regions.md.

use super::buttons::button_enabled;
use crate::BlendMode;
use crate::lua_api::SimState;
use crate::widget::{AttributeValue, DrawLayer, Frame, ShownState};

const CHECKED: &str = "CheckedTexture";
const DISABLED_CHECKED: &str = "DisabledCheckedTexture";
const HIGHLIGHT: &str = "HighlightTexture";

fn place_of_state(button: &Frame) -> &'static str {
    if !button_enabled(button) {
        "DisabledTexture"
    } else if button.button_state == 1 {
        "PushedTexture"
    } else {
        "NormalTexture"
    }
}

/// The state of a button may have changed. A state without a texture of its own keeps the one that
/// shows, except for the normal state.
pub(super) fn switch_state_texture(sim: &mut SimState, button: u64) {
    let Some(frame) = sim.widgets.get(button) else {
        return;
    };
    let (place, old) = (place_of_state(frame), frame.shown_state);
    if place == old.place {
        return;
    }
    let own = frame.native_regions.get(place);
    let keeps_old = own.is_none() && place != "NormalTexture";
    let texture = if keeps_old { old.texture } else { own };
    if let Some(frame) = sim.widgets.get_mut(button) {
        frame.shown_state = ShownState { place, texture };
    }
    if keeps_old {
        return;
    }
    if let Some(old) = old.texture.filter(|old| Some(*old) != texture) {
        sim.set_frame_visible(old, false);
    }
    if let Some(texture) = texture {
        sim.set_frame_visible(texture, true);
    }
}

/// Give a texture of the button its place, its layer and its visibility.
pub(crate) fn place_button_texture(
    sim: &mut SimState,
    button: u64,
    place: &'static str,
    texture: u64,
) {
    let Some(frame) = sim.widgets.get_mut_visual(button) else {
        return;
    };
    let old = frame.native_regions.put(place, texture);
    if old == Some(texture) {
        return;
    }
    let layer = match place {
        HIGHLIGHT => DrawLayer::Highlight,
        CHECKED | DISABLED_CHECKED => DrawLayer::Overlay,
        _ => DrawLayer::Artwork,
    };
    if let Some(texture) = sim.widgets.get_mut_visual(texture) {
        texture.draw_layer = layer;
        texture.draw_sub_layer = 0;
    }
    sim.invalidate_strata_buckets();
    match place {
        HIGHLIGHT => {
            set_highlight_blend(sim, texture, "ADD");
            sim.set_frame_visible(texture, true);
        }
        CHECKED | DISABLED_CHECKED => show_checked_texture(sim, button),
        _ => show_new_state_texture(sim, button, place, (old, texture)),
    }
}

/// The texture that showed is hidden when another one takes its place (measured in 12.2.0.71601,
/// `widget.button.replaced-texture`).
/// One that gets a second place shows only if that is the place of the present state: the normal
/// texture is hidden when it becomes the pushed one too (`widget.button.one-texture-for-two`).
fn show_new_state_texture(
    sim: &mut SimState,
    button: u64,
    place: &'static str,
    (old, texture): (Option<u64>, u64),
) {
    let Some(frame) = sim.widgets.get_mut(button) else {
        return;
    };
    let present = frame.native_regions.get(frame.shown_state.place);
    let shown = &mut frame.shown_state;
    let replaced = old.filter(|_| shown.texture == old && present != old);
    if shown.place == place {
        shown.texture = Some(texture);
    } else if replaced.is_some() {
        shown.texture = None;
    }
    let shows = shown.place == place;
    if let Some(replaced) = replaced {
        sim.set_frame_visible(replaced, false);
    }
    sim.set_frame_visible(texture, shows);
}

pub(crate) fn set_highlight_blend(sim: &mut SimState, texture: u64, blend: &str) {
    if let Some(texture) = sim.widgets.get_mut_visual(texture) {
        texture.blend_mode = BlendMode::from_token(blend);
        texture.alpha_mode = Some(blend.to_ascii_uppercase());
    }
}

pub(crate) fn is_checked(button: &Frame) -> bool {
    matches!(
        button.attributes.get("__checked"),
        Some(AttributeValue::Boolean(true))
    )
}

/// Check a CheckButton or clear it. The client does nothing if it is so already.
pub fn set_checked(sim: &mut SimState, button: u64, checked: bool) {
    let Some(frame) = sim.widgets.get_mut_visual(button) else {
        return;
    };
    if is_checked(frame) == checked {
        return;
    }
    let value = AttributeValue::Boolean(checked);
    frame.attributes.insert("__checked".to_string(), value);
    show_checked_texture(sim, button);
}

/// A disabled button without a texture of its own for it shows the usual one.
pub(super) fn show_checked_texture(sim: &mut SimState, button: u64) {
    let Some(frame) = sim.widgets.get(button) else {
        return;
    };
    let usual = frame.native_regions.get(CHECKED);
    let disabled = frame.native_regions.get(DISABLED_CHECKED);
    let shown = match (is_checked(frame), button_enabled(frame)) {
        (false, _) => None,
        (true, true) => usual,
        (true, false) => disabled.or(usual),
    };
    for texture in [usual, disabled].into_iter().flatten() {
        sim.set_frame_visible(texture, Some(texture) == shown);
    }
}
