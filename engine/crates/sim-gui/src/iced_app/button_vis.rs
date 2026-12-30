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

/// The layer HIGHLIGHT of a frame shows while the mouse is on the frame or its highlight is
/// locked, but not on a disabled button (3.3.5: whoa, `CSimpleFrame::LockHighlight`,
/// `CSimpleButton::Enable`).
fn shows_highlight(
    f: &wow_ui_sim::widget::Frame,
    registry: &WidgetRegistry,
    hovered_frame: Option<u64>,
) -> bool {
    let Some(parent) = f.parent_id.and_then(|id| registry.get(id)) else {
        return false;
    };
    let is_disabled = frame_is_button(parent) && !parent.is_enabled();
    let is_hovered =
        hovered_frame == Some(parent.id) || registry.hovered_beneath.contains(&parent.id);
    (parent.highlight_locked || is_hovered) && !is_disabled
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
