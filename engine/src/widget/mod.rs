//! Widget system implementing WoW's UI object hierarchy.

use sim_widget::widget::anchor;
mod affine;
pub mod clamp_geometry;
mod click_registration;
mod client_type;
pub(crate) mod editbox;
pub(crate) mod editbox_editing;
mod editbox_history;
mod editbox_places;
mod filter_mode;
mod font_properties;
mod frame;
mod frame_id_cache;
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
mod native_regions;
=======
mod hyperlinks;
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
mod wrap_mode;
pub(crate) use frame_id_cache::FrameIdCache;
use sim_widget::widget::frame_enums;
mod frame_size;
use sim_widget::widget::frame_types;
mod registry;
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
mod script_input;
=======
mod string_height;
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
mod vertex_color;

pub use crate::atlas::NineSliceAtlasInfo;
pub use affine::{Affine2, Quad, RAW_ORIGIN_UNIT};
pub use anchor::{Anchor, AnchorPoint};
pub use clamp_geometry::{ClampGeometryAuxWord, ClampInsetAccessInput};
pub use click_registration::{
    frame_click_registration_matches, frame_is_button, frame_key_click_registration_matches,
};
pub use editbox::{EditBoxPresentation, EditBoxRegions};
pub use filter_mode::FilterMode;
pub use font_properties::FontProperties;
pub(crate) use frame::MINIMUM_FONTSTRING_EXTENT;
pub use frame::{
    AlphaGradient, AttributeValue, Backdrop, Color, FontFlags, Frame, FrameCold, Gradient,
    LineAnchor, LinePresentation, MASK_TEXTURE_LIMIT, MinimapBlobLayerStyle, MinimapBlobRingStyle,
    StatusBarTimer, TextJustify, TextOutline,
};
pub use frame_enums::{DrawLayer, FrameStrata};
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
pub use frame_types::{RadialProgress, TextSegment, texture_alpha_byte, texture_alpha_from_byte};
pub use native_regions::{BUTTON_TEXT, NativeRegions, ShownState};
pub(crate) use registry::anchor_at;
=======
pub use frame_types::{TextSegment, texture_alpha_byte, texture_alpha_from_byte};
pub use hyperlinks::hyperlink_receiver;
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
#[cfg(feature = "client-wrath")]
pub(crate) use registry::has_queryable_rect;
pub use registry::{
    AnchorCyclePath, PivotChange, PivotTransform, RegionTransform, RenderDirtyBatch,
    RenderDirtySource, WidgetRegistry,
};
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
pub use script_input::ScriptInput;
=======
pub use string_height::{StoredStringHeight, TextScreen};
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
pub use vertex_color::VertexColor;
pub(crate) use vertex_color::decode_vertex_color_byte;
pub use wrap_mode::WrapMode;

pub use sim_widget::widget::{WidgetType, next_region_order, next_widget_id};
