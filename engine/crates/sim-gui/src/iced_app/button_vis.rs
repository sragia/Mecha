//! Frame visibility resolution for rendering.
//!
//! Handles disabled draw layers and the HIGHLIGHT layer, whose regions are only visible while the
//! mouse is on their parent.

use rustc_hash::FxHashSet;

use wow_ui_sim::widget::{DrawLayer, WidgetRegistry, WidgetType, frame_is_button};

/// Decide whether a frame should be skipped during rendering.
///
/// Checks: subtree filter, zero alpha, disabled draw layers, the HIGHLIGHT layer and visibility.
/// The textures of a button need no rule of their own: the button shows and hides them itself.
pub fn should_skip_frame(
    f: &wow_ui_sim::widget::Frame,
    id: u64,
    eff_alpha: f32,
    visible_ids: &Option<FxHashSet<u64>>,
    registry: &WidgetRegistry,
    hovered_frame: Option<u64>,
) -> bool {
    if visible_ids.as_ref().is_some_and(|ids| !ids.contains(&id)) || eff_alpha <= 0.0 {
        return true;
    }
    parent_draw_layer_is_disabled(f, registry)
        || f.draw_layer == DrawLayer::Highlight && !shows_highlight(f, registry, hovered_frame)
        || !registry.is_ancestor_visible(id)
}

fn parent_draw_layer_is_disabled(f: &wow_ui_sim::widget::Frame, registry: &WidgetRegistry) -> bool {
    if !matches!(
        f.widget_type,
        WidgetType::Texture | WidgetType::FontString | WidgetType::Line
    ) {
        return false;
    }
    let Some(parent_id) = f.parent_id else {
        return false;
    };
    let Some(parent) = registry.get(parent_id) else {
        return false;
    };
    !parent.is_draw_layer_enabled(f.draw_layer)
}

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
/// The layer HIGHLIGHT of a frame shows while the mouse is on the frame or its highlight is
/// locked, but not on a disabled button (3.3.5: whoa, `CSimpleFrame::LockHighlight`,
/// `CSimpleButton::Enable`).
fn shows_highlight(
=======
pub(super) fn should_append_hover_highlight(
    registry: &WidgetRegistry,
    button: &wow_ui_sim::widget::Frame,
) -> bool {
    !button.highlight_locked && button.is_enabled() && registry.is_ancestor_visible(button.id)
}

fn locked_button_highlight_child(f: &wow_ui_sim::widget::Frame, registry: &WidgetRegistry) -> bool {
    f.parent_id
        .and_then(|id| registry.get(id))
        .is_some_and(|parent| {
            matches!(
                parent.widget_type,
                WidgetType::Button | WidgetType::CheckButton
            ) && parent.highlight_locked
                && parent.children_keys.get("HighlightTexture") == Some(&f.id)
        })
}

fn parent_allows_hover_highlight(f: &wow_ui_sim::widget::Frame, registry: &WidgetRegistry) -> bool {
    let Some(parent_id) = f.parent_id else {
        return false;
    };
    let Some(parent) = registry.get(parent_id) else {
        return false;
    };
    if matches!(
        parent.widget_type,
        WidgetType::Button | WidgetType::CheckButton
    ) {
        // Suppress the HighlightTexture slot child here — it is rendered exclusively
        // by append_hover_highlight, which controls timing and blend mode. Allowing
        // it through the regular draw loop produces double additive blending on hover.
        if parent.children_keys.get("HighlightTexture") == Some(&f.id) {
            return false;
        }
        return parent.is_enabled();
    }
    true
}

fn resolve_button_visibility(
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    f: &wow_ui_sim::widget::Frame,
    registry: &WidgetRegistry,
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    hovered_frame: Option<u64>,
) -> bool {
    let Some(parent) = f.parent_id.and_then(|id| registry.get(id)) else {
        return false;
    };
    let is_disabled = frame_is_button(parent) && !parent.is_enabled();
    (parent.highlight_locked || hovered_frame == Some(parent.id)) && !is_disabled
=======
    pressed_frame: Option<u64>,
) -> Option<bool> {
    if !matches!(f.widget_type, WidgetType::Texture) {
        return None;
    }
    let parent_id = f.parent_id?;
    let parent = registry.get(parent_id)?;
    let visibility = texture_visibility(parent, id, parent_id, pressed_frame)?;
    // Lock and mouse-over never show a highlight texture that Lua hid.
    let is_highlight = parent.children_keys.get("HighlightTexture") == Some(&id);
    Some(visibility && (f.visible || !is_highlight))
}

/// Determine if a Texture child of a Button should render based on button state.
///
/// Returns `Some(true)` if the texture should render (overrides frame.visible),
/// `Some(false)` if it should be hidden, or `None` if this is not a button
/// state texture (use normal visibility rules).
///
/// WoW button state texture rules:
/// - Disabled: DisabledTexture shown, all others hidden
/// - Pressed: PushedTexture shown, NormalTexture hidden
/// - Hovered or locked, not disabled (pushed too): a shown HighlightTexture overlays
/// - Normal: NormalTexture shown, all others hidden
fn texture_visibility(
    parent: &wow_ui_sim::widget::Frame,
    texture_id: u64,
    parent_id: u64,
    pressed_frame: Option<u64>,
) -> Option<bool> {
    if !matches!(
        parent.widget_type,
        WidgetType::Button | WidgetType::CheckButton
    ) {
        return None;
    }
    let is_disabled = !parent.is_enabled();
    let is_pressed = !is_disabled && (pressed_frame == Some(parent_id) || parent.button_state == 1);

    if parent.children_keys.get("DisabledTexture") == Some(&texture_id) {
        return Some(is_disabled);
    }
    if parent.children_keys.get("NormalTexture") == Some(&texture_id) {
        return Some(!is_disabled && !is_pressed);
    }
    if parent.children_keys.get("PushedTexture") == Some(&texture_id) {
        return Some(is_pressed);
    }
    if parent.children_keys.get("HighlightTexture") == Some(&texture_id) {
        // Locked renders in the regular pass, unlocked in the hover pass.
        return Some(parent.highlight_locked && !is_disabled);
    }
    None
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

#[cfg(test)]
mod tests {
    use super::should_skip_frame;
    use wow_ui_sim::widget::{AttributeValue, DrawLayer, Frame, WidgetRegistry, WidgetType};

    #[test]
    fn disabled_parent_draw_layer_hides_child_region() {
        let mut registry = WidgetRegistry::new();

        let mut parent = Frame::new(WidgetType::Frame, Some("Parent".to_string()), None);
        parent.set_draw_layer_enabled(DrawLayer::Border, false);
        let parent_id = parent.id;
        registry.register(parent);

        let mut child = Frame::new(
            WidgetType::Texture,
            Some("Child".to_string()),
            Some(parent_id),
        );
        child.draw_layer = DrawLayer::Border;
        let child_id = child.id;
        registry.register(child);
        registry.add_child(parent_id, child_id);

        let child = registry.get(child_id).unwrap();
        let skipped = should_skip_frame(child, child_id, 1.0, &None, &registry, None);
        assert!(
            skipped,
            "child region should be skipped when its parent draw layer is disabled",
        );
    }

    #[test]
    fn disabled_button_suppresses_hover_draw_layer_child() {
        let mut registry = WidgetRegistry::new();

        let mut parent = Frame::new(WidgetType::Button, Some("Parent".to_string()), None);
        parent
            .attributes
            .insert("__enabled".to_string(), AttributeValue::Boolean(false));
        let parent_id = parent.id;
        registry.register(parent);

        let mut child = Frame::new(
            WidgetType::Texture,
            Some("HighlightChild".to_string()),
            Some(parent_id),
        );
        child.draw_layer = DrawLayer::Highlight;
        let child_id = child.id;
        registry.register(child);
        registry.add_child(parent_id, child_id);

        let child = registry.get(child_id).unwrap();
        let skipped = should_skip_frame(child, child_id, 1.0, &None, &registry, Some(parent_id));
        assert!(
            skipped,
            "disabled button should not render HIGHLIGHT draw-layer children on hover",
        );
    }

    #[test]
    fn a_highlight_shows_under_the_mouse_or_while_it_is_locked() {
        let is_drawn = |locked: bool, enabled: bool, hovered: bool| {
            let mut registry = WidgetRegistry::new();
            let mut button = Frame::new(WidgetType::Button, None, None);
            button.highlight_locked = locked;
            let is_enabled = AttributeValue::Boolean(enabled);
            button
                .attributes
                .insert("__enabled".to_string(), is_enabled);
            let button_id = button.id;
            registry.register(button);
            let mut highlight = Frame::new(WidgetType::Texture, None, Some(button_id));
            highlight.draw_layer = DrawLayer::Highlight;
            let id = highlight.id;
            registry.register(highlight);
            registry.add_child(button_id, id);
            let hovered = hovered.then_some(button_id);
            let highlight = registry.get(id).unwrap();
            !should_skip_frame(highlight, id, 1.0, &None, &registry, hovered)
        };
        assert!(!is_drawn(false, true, false));
        assert!(is_drawn(false, true, true));
        assert!(is_drawn(true, true, false));
        assert!(!is_drawn(true, false, true), "a disabled button");
    }

    #[test]
    fn hidden_button_suppresses_state_texture_child() {
        let mut registry = WidgetRegistry::new();

        let mut parent = Frame::new(WidgetType::Button, Some("Parent".to_string()), None);
        parent.visible = false;
        let parent_id = parent.id;
        registry.register(parent);

        let child = Frame::new(
            WidgetType::Texture,
            Some("NormalTexture".to_string()),
            Some(parent_id),
        );
        let child_id = child.id;
        registry.register(child);
        registry.add_child(parent_id, child_id);
        registry
            .get_mut(parent_id)
            .unwrap()
            .native_regions
            .put("NormalTexture", child_id);

        let child = registry.get(child_id).unwrap();
        let skipped = should_skip_frame(child, child_id, 1.0, &None, &registry, None);
        assert!(
            skipped,
            "state texture child should stay hidden when its button parent is hidden",
        );
    }
}
