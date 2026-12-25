//! Widget system implementing WoW's UI object hierarchy.

use sim_widget::widget::anchor;
pub mod clamp_geometry;
mod client_type;
pub(crate) mod editbox;
mod editbox_history;
mod filter_mode;
mod font_properties;
mod frame;
mod frame_id_cache;
pub mod motion;
mod wrap_mode;
pub(crate) use frame_id_cache::FrameIdCache;
use sim_widget::widget::frame_enums;
mod frame_size;
use sim_widget::widget::frame_types;
mod registry;
mod script_input;
mod vertex_color;

pub use crate::atlas::NineSliceAtlasInfo;
pub use anchor::{Anchor, AnchorPoint};
pub use clamp_geometry::{ClampGeometryAuxWord, ClampInsetAccessInput};
pub use editbox::{EditBoxLayoutInput, EditBoxLayoutSettings, EditBoxPresentation};
pub use filter_mode::FilterMode;
pub use font_properties::FontProperties;
pub use frame::{
    AlphaGradient, AttributeValue, Backdrop, Color, FontFlags, Frame, FrameCold, Gradient,
    LineAnchor, MinimapBlobLayerStyle, MinimapBlobRingStyle, StatusBarTimer, TextJustify,
    TextOutline,
};
pub use frame_enums::{DrawLayer, FrameStrata};
pub use frame_types::{
    FlipbookSheet, RadialProgress, TextSegment, texture_alpha_byte, texture_alpha_from_byte,
};
#[cfg(feature = "client-wrath")]
pub(crate) use registry::has_queryable_rect;
pub use registry::{AnchorCyclePath, RenderDirtyBatch, RenderDirtySource, WidgetRegistry};
pub use script_input::ScriptInput;
pub use vertex_color::VertexColor;
pub(crate) use vertex_color::decode_vertex_color_byte;
pub use wrap_mode::WrapMode;

pub use sim_widget::widget::{WidgetType, next_region_order, next_widget_id};
