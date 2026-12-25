//! The size of a texture that has neither a size nor two anchors on an axis.
//!
//! MEASURED on 12.2.0.71601 (tests/conformance/client, `natural.*` and
//! `natural-loaded.*`): each such axis takes the size of the image file, whatever the
//! texture coordinates. An atlas counts with its whole sheet and a color with 1 by 1.
//! While one axis has no size, because the file is not loaded yet or there is none, the
//! texture has no rect at all, also where two anchors span the other axis.

use super::rounded_intrinsic_size;
use crate::widget::{Anchor, AnchorPoint, Frame, WidgetRegistry, WidgetType};

/// Whether the size of the source counts for this region.
pub(super) fn sizes_from_source(frame: &Frame) -> bool {
    frame.widget_type == WidgetType::Texture
        && crate::client_profile::ACTIVE.sizes_textures_from_their_source()
}

/// Width and height of the source in the texture's own units; 0 while unknown.
fn natural_size(frame: &Frame) -> (f32, f32) {
    if frame.texture.is_some() || frame.texture_file_data_id.is_some() {
        frame.texture_natural_size
    } else if frame.color_texture.is_some() {
        (1.0, 1.0)
    } else {
        (0.0, 0.0)
    }
}

/// `size` with the natural size on each axis that is 0.
pub(crate) fn or_natural_size(frame: &Frame, size: (f32, f32)) -> (f32, f32) {
    if (size.0 != 0.0 && size.1 != 0.0) || !sizes_from_source(frame) {
        return size;
    }
    let natural = natural_size(frame);
    (
        if size.0 == 0.0 { natural.0 } else { size.0 },
        if size.1 == 0.0 { natural.1 } else { size.1 },
    )
}

/// The size for the layout, with the natural size on each axis that has none.
pub(super) fn size_or_natural_size(registry: &WidgetRegistry, frame: &Frame) -> (f32, f32) {
    if frame.is_collapsed() {
        return (0.0, 0.0);
    }
    let (width, height) = or_natural_size(frame, rounded_intrinsic_size(registry, frame));
    (
        registry.round_layout_dimension(frame, width),
        registry.round_layout_dimension(frame, height),
    )
}

/// Whether the anchors span each axis: two edges, or an edge and the center.
fn spanned_axes(anchors: &[Anchor]) -> [bool; 2] {
    use AnchorPoint::*;
    let places = |points: [AnchorPoint; 3]| {
        usize::from(anchors.iter().any(|anchor| points.contains(&anchor.point)))
    };
    let horizontal = places([TopLeft, Left, BottomLeft])
        + places([Top, Center, Bottom])
        + places([TopRight, Right, BottomRight]);
    let vertical = places([TopLeft, Top, TopRight])
        + places([Left, Center, Right])
        + places([BottomLeft, Bottom, BottomRight]);
    [horizontal > 1, vertical > 1]
}

/// Whether the texture lacks a size that only its source can give.
pub(crate) fn depends_on_natural_size(frame: &Frame) -> bool {
    if !sizes_from_source(frame) || (frame.width != 0.0 && frame.height != 0.0) {
        return false;
    }
    let [horizontal, vertical] = spanned_axes(&frame.anchors);
    (frame.width == 0.0 && !horizontal) || (frame.height == 0.0 && !vertical)
}

/// Whether an axis of an anchored texture has no size from any source.
pub(super) fn lacks_an_extent(frame: &Frame, anchors: &[Anchor]) -> bool {
    if anchors.is_empty() {
        return false;
    }
    let natural = natural_size(frame);
    let [horizontal, vertical] = spanned_axes(anchors);
    (frame.width == 0.0 && natural.0 == 0.0 && !horizontal)
        || (frame.height == 0.0 && natural.1 == 0.0 && !vertical)
}
