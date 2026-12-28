//! XML element type definitions: layers, textures, fontstrings, etc.

use serde::{Deserialize, Deserializer};

use super::attributes;
use super::types::FrameXml;
use super::types_support::{
    AbsDimensionXml, AnchorsXml, AnimationsXml, ColorXml, KeyValuesXml, ScriptsXml, SizeXml,
};

/// Layers container (for textures and font strings).
#[derive(Debug, Deserialize, Clone)]
pub struct LayersXml {
    #[serde(rename = "Layer", default)]
    pub layers: Vec<LayerXml>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct LayerXml {
    #[serde(rename = "@level")]
    pub level: Option<String>,
    #[serde(rename = "@textureSubLevel", default)]
    pub texture_sub_level: Option<i32>,
    #[serde(rename = "$value", default)]
    pub elements: Vec<LayerElement>,
}

impl LayerXml {
    /// Get all Texture elements in this layer (includes MaskTextures — they
    /// need to exist as child widgets so Lua code can reference them via parentKey).
    /// Returns (texture, is_mask, is_line) triples.
    pub fn textures(&self) -> impl Iterator<Item = (&TextureXml, bool, bool)> {
        self.elements.iter().filter_map(|e| match e {
            LayerElement::Texture(t) => Some((t, false, false)),
            LayerElement::Line(t) => Some((t, false, true)),
            LayerElement::MaskTexture(t) => Some((t, true, false)),
            _ => None,
        })
    }

    /// Get all FontString elements in this layer.
    pub fn font_strings(&self) -> impl Iterator<Item = &FontStringXml> {
        self.elements.iter().filter_map(|e| match e {
            LayerElement::FontString(f) => Some(f),
            _ => None,
        })
    }
}

/// Elements that can appear inside a Layer.
#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "PascalCase")]
pub enum LayerElement {
    Texture(TextureXml),
    #[serde(alias = "Fontstring")]
    FontString(FontStringXml),
    Line(TextureXml),
    MaskTexture(TextureXml),
    VectorGraphics(VectorGraphicsXml),
}

#[derive(Debug, Deserialize, Clone)]
pub struct VectorGraphicsXml {
    #[serde(rename = "@name")]
    pub name: Option<String>,
    #[serde(rename = "@inherits")]
    pub inherits: Option<String>,
    #[serde(rename = "@parentKey", alias = "@parentkey")]
    pub parent_key: Option<String>,
    #[serde(rename = "@parentArray")]
    pub parent_array: Option<String>,
    #[serde(rename = "@setAllPoints")]
    pub set_all_points: Option<bool>,
    #[serde(rename = "@hidden")]
    pub hidden: Option<bool>,
    #[serde(rename = "@alpha")]
    pub alpha: Option<f32>,
    #[serde(rename = "Size")]
    pub size: Option<SizeXml>,
    #[serde(rename = "Anchors")]
    pub anchors: Option<AnchorsXml>,
    #[serde(rename = "Color", default)]
    pub colors: Vec<ColorXml>,
    #[serde(skip)]
    pub inherited_node_prefix: Option<String>,
}

#[derive(Debug, Deserialize, Default, Clone)]
pub struct TextureXml {
    #[serde(rename = "@name")]
    pub name: Option<String>,
    #[serde(rename = "@inherits")]
    pub inherits: Option<String>,
    #[serde(skip)]
    pub inherited_node_prefix: Option<String>,
    #[serde(rename = "@parentKey", alias = "@parentkey")]
    pub parent_key: Option<String>,
    /// `forbidden` keeps the key out of the parent's public table (12.2).
    #[serde(rename = "@parentPartition")]
    pub parent_partition: Option<String>,
    #[serde(rename = "@file")]
    pub file: Option<String>,
    #[serde(rename = "@atlas")]
    pub atlas: Option<String>,
    #[serde(rename = "@useAtlasSize")]
    pub use_atlas_size: Option<bool>,
    #[serde(rename = "@virtual")]
    pub is_virtual: Option<bool>,
    #[serde(rename = "@mixin")]
    pub mixin: Option<String>,
    #[serde(rename = "@texelSnappingBias")]
    pub texel_snapping_bias: Option<String>,
    #[serde(rename = "@snapToPixelGrid")]
    pub snap_to_pixel_grid: Option<String>,
    #[serde(rename = "@horizTile")]
    pub horiz_tile: Option<bool>,
    #[serde(rename = "@vertTile")]
    pub vert_tile: Option<bool>,
    #[serde(rename = "@hWrapMode")]
    pub h_wrap_mode: Option<String>,
    #[serde(rename = "@vWrapMode")]
    pub v_wrap_mode: Option<String>,
    #[serde(rename = "@thickness")]
    pub thickness: Option<f32>,
    #[serde(rename = "@hidden")]
    pub hidden: Option<bool>,
    #[serde(rename = "@alpha")]
    pub alpha: Option<f32>,
    #[serde(rename = "@scale")]
    pub scale: Option<f32>,
    #[serde(rename = "@alphaMode", alias = "@alphamode")]
    pub alpha_mode: Option<String>,
    #[serde(rename = "@blendMode", alias = "@blendmode")]
    pub blend_mode: Option<String>,
    #[serde(rename = "@setAllPoints")]
    pub set_all_points: Option<bool>,
    #[serde(rename = "@parentArray")]
    pub parent_array: Option<String>,
    #[serde(
        rename = "@collapsesLayout",
        default,
        deserialize_with = "attributes::boolean"
    )]
    pub collapses_layout: Option<bool>,
    #[serde(
        rename = "@ignoreParentAlpha",
        default,
        deserialize_with = "attributes::boolean"
    )]
    pub ignore_parent_alpha: Option<bool>,
    #[serde(
        rename = "@ignoreParentScale",
        default,
        deserialize_with = "attributes::boolean"
    )]
    pub ignore_parent_scale: Option<bool>,
    #[serde(
        rename = "@roundLayoutToNearestPixel",
        default,
        deserialize_with = "attributes::boolean"
    )]
    pub round_layout_to_nearest_pixel: Option<bool>,
    #[serde(
        rename = "@desaturated",
        default,
        deserialize_with = "attributes::boolean"
    )]
    pub desaturated: Option<bool>,
    /// In degrees.
    #[serde(
        rename = "@rotation",
        default,
        deserialize_with = "attributes::number"
    )]
    pub rotation: Option<f64>,
    #[serde(rename = "Size")]
    pub size: Option<SizeXml>,
    #[serde(rename = "Anchors")]
    pub anchors: Option<AnchorsXml>,
    /// The ends of a `<Line>`.
    #[serde(rename = "StartAnchor")]
    pub start_anchor: Option<crate::AnchorXml>,
    #[serde(rename = "EndAnchor")]
    pub end_anchor: Option<crate::AnchorXml>,
    #[serde(rename = "Color")]
    pub color: Option<ColorXml>,
    #[serde(rename = "Gradient")]
    pub gradient: Option<crate::GradientXml>,
    #[serde(rename = "TextureSliceMargins")]
    pub texture_slice_margins: Option<TextureSliceMarginsXml>,
    #[serde(rename = "TextureSliceMode")]
    pub texture_slice_mode: Option<TextureSliceModeXml>,
    #[serde(rename = "TextureSliceShrinkMode")]
    pub texture_slice_shrink_mode: Option<TextureSliceModeXml>,
    #[serde(rename = "RadialProgressBar")]
    pub radial_progress_bar: Option<RadialProgressBarXml>,
    #[serde(rename = "Animations")]
    pub animations: Option<AnimationsXml>,
    #[serde(rename = "Scripts")]
    pub scripts: Option<ScriptsXml>,
    /// The `<Scripts>` of the templates, base first; see `resolve_texture_inheritance`.
    #[serde(skip)]
    pub inherited_scripts: Vec<ScriptsXml>,
    #[serde(rename = "KeyValues")]
    pub key_values: Option<KeyValuesXml>,
    /// Texture coordinates (left, right, top, bottom) for UV mapping.
    #[serde(rename = "TexCoords")]
    pub tex_coords: Option<TexCoordsXml>,
    /// MaskedTextures — declares which sibling textures this mask applies to.
    #[serde(rename = "MaskedTextures")]
    pub masked_textures: Option<MaskedTexturesXml>,
}

/// `<TextureSliceMargins left= right= top= bottom=/>`, in texels.
#[derive(Debug, Deserialize, Default, Clone)]
pub struct TextureSliceMarginsXml {
    #[serde(rename = "@left", default)]
    pub left: f32,
    #[serde(rename = "@right", default)]
    pub right: f32,
    #[serde(rename = "@top", default)]
    pub top: f32,
    #[serde(rename = "@bottom", default)]
    pub bottom: f32,
}

/// `mode` of `<TextureSliceMode>` and `<TextureSliceShrinkMode>`.
#[derive(Debug, Deserialize, Default, Clone)]
pub struct TextureSliceModeXml {
    #[serde(rename = "@mode")]
    pub mode: Option<String>,
}

/// `<RadialProgressBar>`: the texture shows a sector of its picture.
#[derive(Debug, Deserialize, Default, Clone)]
pub struct RadialProgressBarXml {
    #[serde(rename = "@barFillPercent")]
    pub bar_fill_percent: Option<f64>,
    #[serde(rename = "@startOffset")]
    pub start_offset: Option<f64>,
    #[serde(rename = "@endOffset")]
    pub end_offset: Option<f64>,
    #[serde(rename = "@reverse", default, deserialize_with = "attributes::boolean")]
    pub reverse: Option<bool>,
    #[serde(rename = "@feather")]
    pub feather: Option<f64>,
}

fn xml_mode_is(element: Option<&TextureSliceModeXml>, name: &str) -> bool {
    element
        .and_then(|element| element.mode.as_deref())
        .is_some_and(|mode| mode.eq_ignore_ascii_case(name))
}

pub(crate) fn xml_bool(value: &str) -> bool {
    value == "1" || value.eq_ignore_ascii_case("true")
}

/// Pixel snapping and slicing that a Texture element asks for.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TextureDrawOptions {
    pub snap_to_pixel_grid: Option<bool>,
    pub texel_snapping_bias: Option<f32>,
    /// Left, right, top, bottom.
    pub slice_margins: Option<(f32, f32, f32, f32)>,
    /// `Enum.UITextureSliceMode`.
    pub slice_mode: Option<i32>,
    /// `Enum.UITextureSliceShrinkMode`.
    pub slice_shrink_mode: Option<i32>,
}

impl TextureDrawOptions {
    /// Calls on the Lua variable `var` that apply the options.
    pub fn lua_calls(&self, var: &str) -> Vec<String> {
        let mut calls = Vec::new();
        if let Some(snap) = self.snap_to_pixel_grid {
            calls.push(format!("{var}:SetSnapToPixelGrid({snap})"));
        }
        if let Some(bias) = self.texel_snapping_bias {
            calls.push(format!("{var}:SetTexelSnappingBias({bias})"));
        }
        if let Some((left, right, top, bottom)) = self.slice_margins {
            calls.push(format!(
                "{var}:SetTextureSliceMargins({left}, {top}, {right}, {bottom})"
            ));
        }
        if let Some(mode) = self.slice_mode {
            calls.push(format!("{var}:SetTextureSliceMode({mode})"));
        }
        if let Some(mode) = self.slice_shrink_mode {
            calls.push(format!("{var}:SetTextureSliceShrinkMode({mode})"));
        }
        calls
    }
}

impl TextureXml {
    pub fn draw_options(&self) -> TextureDrawOptions {
        TextureDrawOptions {
            snap_to_pixel_grid: self.snap_to_pixel_grid.as_deref().map(xml_bool),
            texel_snapping_bias: self
                .texel_snapping_bias
                .as_deref()
                .and_then(|bias| bias.trim().parse().ok()),
            slice_margins: self
                .texture_slice_margins
                .as_ref()
                .map(|m| (m.left, m.right, m.top, m.bottom)),
            slice_mode: self
                .texture_slice_mode
                .as_ref()
                .map(|mode| i32::from(xml_mode_is(Some(mode), "Tiled"))),
            slice_shrink_mode: self
                .texture_slice_shrink_mode
                .as_ref()
                .map(|mode| i32::from(xml_mode_is(Some(mode), "Slice"))),
        }
    }

    /// Effective blend mode from either WoW XML spelling.
    pub fn effective_blend_mode(&self) -> Option<&str> {
        let mode = self.blend_mode.as_deref().or(self.alpha_mode.as_deref())?;
        Some(match mode.to_ascii_uppercase().as_str() {
            "ADD" => "ADD",
            "ALPHAKEY" => "ALPHAKEY",
            "DISABLE" => "DISABLE",
            "MOD" => "MOD",
            _ => "BLEND",
        })
    }

    pub fn wants_horiz_tile(&self) -> bool {
        self.horiz_tile == Some(true)
            || self
                .h_wrap_mode
                .as_deref()
                .is_some_and(|mode| mode.eq_ignore_ascii_case("REPEAT"))
    }

    pub fn wants_vert_tile(&self) -> bool {
        self.vert_tile == Some(true)
            || self
                .v_wrap_mode
                .as_deref()
                .is_some_and(|mode| mode.eq_ignore_ascii_case("REPEAT"))
    }
}

/// TexCoords element with left/right/top/bottom UV coordinates.
#[derive(Debug, Deserialize, Default, Clone)]
pub struct TexCoordsXml {
    #[serde(rename = "@left")]
    pub left: Option<f32>,
    #[serde(rename = "@right")]
    pub right: Option<f32>,
    #[serde(rename = "@top")]
    pub top: Option<f32>,
    #[serde(rename = "@bottom")]
    pub bottom: Option<f32>,
    #[serde(rename = "Rect")]
    pub rect: Option<TexCoordsRectXml>,
}

/// Rect child for TexCoords — corner-based UV coordinates.
#[derive(Debug, Deserialize, Default, Clone)]
pub struct TexCoordsRectXml {
    #[serde(rename = "@ULx")]
    pub ul_x: Option<f32>,
    #[serde(rename = "@ULy")]
    pub ul_y: Option<f32>,
    #[serde(rename = "@LLx")]
    pub ll_x: Option<f32>,
    #[serde(rename = "@LLy")]
    pub ll_y: Option<f32>,
    #[serde(rename = "@URx")]
    pub ur_x: Option<f32>,
    #[serde(rename = "@URy")]
    pub ur_y: Option<f32>,
    #[serde(rename = "@LRx")]
    pub lr_x: Option<f32>,
    #[serde(rename = "@LRy")]
    pub lr_y: Option<f32>,
}

/// Container for MaskedTexture entries inside a MaskTexture element.
#[derive(Debug, Default, Clone)]
pub struct MaskedTexturesXml {
    pub entries: Vec<MaskedTextureEntryXml>,
}

impl<'de> Deserialize<'de> for MaskedTexturesXml {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct RawMaskedTexturesXml {
            #[serde(rename = "$value", default)]
            nodes: Vec<MaskedTextureNodeXml>,
        }

        let raw = RawMaskedTexturesXml::deserialize(deserializer)?;
        let entries = raw
            .nodes
            .into_iter()
            .filter_map(|node| match node {
                MaskedTextureNodeXml::MaskedTexture(entry) => Some(entry),
                MaskedTextureNodeXml::Text(text) => {
                    drop(text);
                    None
                }
            })
            .collect();

        Ok(Self { entries })
    }
}

#[derive(Debug, Deserialize, Clone)]
enum MaskedTextureNodeXml {
    #[serde(rename = "MaskedTexture")]
    MaskedTexture(MaskedTextureEntryXml),
    #[serde(rename = "$text")]
    Text(String),
}

/// A single MaskedTexture entry referencing a sibling texture by childKey.
#[derive(Debug, Deserialize, Default, Clone)]
pub struct MaskedTextureEntryXml {
    #[serde(rename = "@childKey")]
    pub child_key: Option<String>,
}

#[derive(Debug, Deserialize, Default, Clone)]
pub struct FontStringXml {
    #[serde(rename = "@spacing")]
    pub spacing: Option<f32>,
    #[serde(rename = "@name")]
    pub name: Option<String>,
    #[serde(rename = "@parentKey", alias = "@parentkey")]
    pub parent_key: Option<String>,
    /// `forbidden` keeps the key out of the parent's public table (12.2).
    #[serde(rename = "@parentPartition")]
    pub parent_partition: Option<String>,
    #[serde(rename = "@inherits")]
    pub inherits: Option<String>,
    #[serde(rename = "@font")]
    pub font: Option<String>,
    #[serde(rename = "@mixin")]
    pub mixin: Option<String>,
    #[serde(rename = "@virtual")]
    pub is_virtual: Option<bool>,
    #[serde(rename = "@hidden")]
    pub hidden: Option<bool>,
    #[serde(rename = "@alpha")]
    pub alpha: Option<f32>,
    #[serde(rename = "@text")]
    pub text: Option<String>,
    #[serde(rename = "@justifyH", alias = "@justifyh")]
    pub justify_h: Option<String>,
    #[serde(rename = "@justifyV", alias = "@justifyv")]
    pub justify_v: Option<String>,
    #[serde(rename = "Size", default)]
    pub size: Vec<SizeXml>,
    #[serde(rename = "Anchors")]
    pub anchors: Option<AnchorsXml>,
    #[serde(rename = "Color")]
    pub color: Option<ColorXml>,
    #[serde(rename = "Shadow")]
    pub shadow: Option<ShadowXml>,
    #[serde(rename = "Animations")]
    pub animations: Option<AnimationsXml>,
    #[serde(rename = "Scripts")]
    pub scripts: Option<ScriptsXml>,
    /// The `<Scripts>` of the templates, base first; see `resolve_font_string_inheritance`.
    #[serde(skip)]
    pub inherited_scripts: Vec<ScriptsXml>,
    #[serde(rename = "KeyValues")]
    pub key_values: Option<KeyValuesXml>,
    #[serde(rename = "@setAllPoints")]
    pub set_all_points: Option<bool>,
    #[serde(rename = "@parentArray")]
    pub parent_array: Option<String>,
    #[serde(
        rename = "@collapsesLayout",
        default,
        deserialize_with = "attributes::boolean"
    )]
    pub collapses_layout: Option<bool>,
    #[serde(
        rename = "@ignoreParentAlpha",
        default,
        deserialize_with = "attributes::boolean"
    )]
    pub ignore_parent_alpha: Option<bool>,
    #[serde(
        rename = "@ignoreParentScale",
        default,
        deserialize_with = "attributes::boolean"
    )]
    pub ignore_parent_scale: Option<bool>,
    #[serde(
        rename = "@roundLayoutToNearestPixel",
        default,
        deserialize_with = "attributes::boolean"
    )]
    pub round_layout_to_nearest_pixel: Option<bool>,
    #[serde(
        rename = "@nonspacewrap",
        alias = "@nonSpaceWrap",
        default,
        deserialize_with = "attributes::boolean"
    )]
    pub non_space_wrap: Option<bool>,
    #[serde(
        rename = "@indented",
        default,
        deserialize_with = "attributes::boolean"
    )]
    pub indented: Option<bool>,
    /// Rotation of the text in degrees.
    #[serde(rename = "@degrees", default, deserialize_with = "attributes::number")]
    pub degrees: Option<f64>,
    #[serde(rename = "@outline")]
    pub outline: Option<String>,
    #[serde(
        rename = "@monochrome",
        default,
        deserialize_with = "attributes::boolean"
    )]
    pub monochrome: Option<bool>,
    #[serde(rename = "@wordwrap", alias = "@wordWrap")]
    pub word_wrap: Option<bool>,
    #[serde(rename = "@maxLines")]
    pub max_lines: Option<u32>,
    #[serde(rename = "@indented")]
    pub indented: Option<bool>,
    #[serde(rename = "@smoothScaling")]
    pub smooth_scaling: Option<bool>,
    #[serde(rename = "@scaleAnimationMode", alias = "@scaleanimationmode")]
    pub scale_animation_mode: Option<String>,
    #[serde(rename = "FontHeight")]
    pub font_height: Option<FontHeightXml>,
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    /// The limit for the text of an EditBox, with the byte that ends it.
    #[serde(rename = "@bytes")]
    pub bytes: Option<i32>,
=======
    #[serde(rename = "@outline")]
    pub outline: Option<String>,
    #[serde(rename = "@monochrome")]
    pub monochrome: Option<bool>,
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

impl FontStringXml {
    /// `SetFont` flags that this element names.
    pub fn xml_font_flags(&self) -> Option<String> {
        crate::types_fonts::xml_font_flags(self.outline.as_deref(), self.monochrome)
    }

    pub fn xml_scale_animation_mode(&self) -> Option<u8> {
        let mode = self.scale_animation_mode.as_deref()?;
        // FontSize = 0 (also the default); Vertex = 1.
        Some(u8::from(mode.eq_ignore_ascii_case("Vertex")))
    }

    pub fn xml_justify_h(&self) -> Option<&'static str> {
        Some(
            match self.justify_h.as_deref()?.to_ascii_uppercase().as_str() {
                "LEFT" => "LEFT",
                "RIGHT" => "RIGHT",
                _ => "CENTER",
            },
        )
    }

    pub fn xml_justify_v(&self) -> Option<&'static str> {
        Some(
            match self.justify_v.as_deref()?.to_ascii_uppercase().as_str() {
                "TOP" => "TOP",
                "BOTTOM" => "BOTTOM",
                _ => "MIDDLE",
            },
        )
    }
}

#[derive(Debug, Deserialize, Default, Clone)]
pub struct FontHeightXml {
    #[serde(rename = "@val")]
    pub val: Option<f32>,
    #[serde(rename = "AbsValue")]
    pub abs_value: Option<AbsValueXml>,
}

impl FontHeightXml {
    pub fn value(&self) -> Option<f32> {
        self.val.or_else(|| self.abs_value.as_ref()?.val)
    }
}

#[derive(Debug, Deserialize, Default, Clone)]
pub struct AbsValueXml {
    #[serde(rename = "@val")]
    pub val: Option<f32>,
}

/// Shadow element for FontStrings - contains offset and color.
#[derive(Debug, Deserialize, Clone, Default)]
pub struct ShadowXml {
    #[serde(rename = "Offset")]
    pub offset: Option<ShadowOffsetXml>,
    #[serde(rename = "Color")]
    pub color: Option<ColorXml>,
}

/// Shadow offset - can have direct x/y attributes or nested AbsDimension.
#[derive(Debug, Deserialize, Clone)]
pub struct ShadowOffsetXml {
    #[serde(rename = "@x")]
    pub x: Option<f32>,
    #[serde(rename = "@y")]
    pub y: Option<f32>,
    #[serde(rename = "AbsDimension")]
    pub abs_dimension: Option<AbsDimensionXml>,
}

impl ShadowOffsetXml {
    /// Get the x offset, preferring direct attribute over nested AbsDimension.
    pub fn x(&self) -> f32 {
        self.x
            .or_else(|| self.abs_dimension.as_ref().and_then(|d| d.x))
            .unwrap_or(0.0)
    }

    /// Get the y offset, preferring direct attribute over nested AbsDimension.
    pub fn y(&self) -> f32 {
        self.y
            .or_else(|| self.abs_dimension.as_ref().and_then(|d| d.y))
            .unwrap_or(0.0)
    }
}

/// Child frames container - can contain any frame-like element.
#[derive(Debug, Deserialize, Clone)]
pub struct FramesXml {
    #[serde(rename = "$value", default)]
    pub elements: Vec<FrameElement>,
}

/// Frame-like elements that can appear inside a <Frames> container.
#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "PascalCase")]
pub enum FrameElement {
    Frame(FrameXml),
    #[cfg(feature = "aura-xml-widgets")]
    AuraContainer(FrameXml),
    #[cfg(feature = "aura-xml-widgets")]
    ManagedAuraContainer(FrameXml),
    Button(FrameXml),
    #[cfg(feature = "aura-xml-widgets")]
    AuraButton(FrameXml),
    ItemButton(FrameXml),
    CheckButton(FrameXml),
    EditBox(FrameXml),
    ScrollFrame(FrameXml),
    Slider(FrameXml),
    StatusBar(FrameXml),
    GameTooltip(FrameXml),
    ColorSelect(FrameXml),
    Model(FrameXml),
    ModelScene(FrameXml),
    EventFrame(FrameXml),
    CinematicModel(FrameXml),
    PlayerModel(FrameXml),
    DressUpModel(FrameXml),
    Browser(FrameXml),
    Minimap(FrameXml),
    MessageFrame(FrameXml),
    MovieFrame(FrameXml),
    ScrollingMessageFrame(FrameXml),
    SimpleHTML(FrameXml),
    WorldFrame(FrameXml),
    DropDownToggleButton(FrameXml),
    DropdownButton(FrameXml),
    EventButton(FrameXml),
    EventEditBox(FrameXml),
    Cooldown(FrameXml),
    TaxiRouteFrame(FrameXml),
    ModelFFX(FrameXml),
    TabardModel(FrameXml),
    UiCamera(FrameXml),
    UnitPositionFrame(FrameXml),
    OffScreenFrame(FrameXml),
    Checkout(FrameXml),
    FogOfWarFrame(FrameXml),
    QuestPOIFrame(FrameXml),
    ArchaeologyDigSiteFrame(FrameXml),
    ScenarioPOIFrame(FrameXml),
    UIThemeContainerFrame(FrameXml),
    EventScrollFrame(FrameXml),
    ContainedAlertFrame(FrameXml),
    MapScene(FrameXml),
    ScopedModifier(super::types::ScopedModifierXml),
    Line(FrameXml),
    #[serde(other)]
    Unknown,
}

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
fn preserved_frame_alias_type(tag: &str) -> Option<&'static str> {
    match tag {
        "EventFrame" => Some("EventFrame"),
        "UnitPositionFrame" => Some("UnitPositionFrame"),
        "OffScreenFrame" => Some("OffScreenFrame"),
        "Checkout" => Some("Checkout"),
        "FogOfWarFrame" => Some("FogOfWarFrame"),
        "QuestPOIFrame" => Some("QuestPOIFrame"),
        "ArchaeologyDigSiteFrame" => Some("ArchaeologyDigSiteFrame"),
        "ScenarioPOIFrame" => Some("ScenarioPOIFrame"),
        "Browser" => Some("Browser"),
        "MovieFrame" => Some("MovieFrame"),
        "PlayerModel" => Some("PlayerModel"),
        "CinematicModel" => Some("CinematicModel"),
        "TabardModel" => Some("TabardModel"),
        "DressUpModel" => Some("DressUpModel"),
        _ => None,
    }
}

=======
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
type WidgetMapping = (&'static str, Option<&'static str>);
type WidgetTagMapping = (&'static str, WidgetMapping);

/// Element tags and native type names, each with its widget type and its intrinsic template.
const WIDGET_TAGS: &[WidgetTagMapping] = &[
    ("Frame", ("Frame", None)),
    ("EventFrame", ("EventFrame", None)),
    ("UnitPositionFrame", ("UnitPositionFrame", None)),
    ("OffScreenFrame", ("OffScreenFrame", None)),
    ("Checkout", ("Checkout", None)),
    ("FogOfWarFrame", ("FogOfWarFrame", None)),
    ("QuestPOIFrame", ("QuestPOIFrame", None)),
    ("ArchaeologyDigSiteFrame", ("ArchaeologyDigSiteFrame", None)),
    ("ScenarioPOIFrame", ("ScenarioPOIFrame", None)),
    ("Browser", ("Browser", None)),
    ("MovieFrame", ("MovieFrame", None)),
    ("TaxiRouteFrame", ("TaxiRouteFrame", None)),
    ("ModelFFX", ("ModelFFX", None)),
    ("UiCamera", ("UiCamera", None)),
    ("UIThemeContainerFrame", ("Frame", None)),
    ("MapScene", ("MapScene", None)),
    ("Line", ("Frame", None)),
    ("WorldFrame", ("Frame", None)),
    #[cfg(feature = "aura-xml-widgets")]
    ("AuraContainer", ("Frame", Some("AuraContainer"))),
    #[cfg(feature = "aura-xml-widgets")]
    (
        "ManagedAuraContainer",
        ("Frame", Some("ManagedAuraContainer")),
    ),
    ("Button", ("Button", None)),
    #[cfg(feature = "aura-xml-widgets")]
    ("AuraButton", ("Button", Some("AuraButton"))),
    ("ItemButton", ("Button", Some("ItemButton"))),
    ("CheckButton", ("CheckButton", None)),
    ("EditBox", ("EditBox", None)),
    ("EventEditBox", ("EditBox", Some("EventEditBox"))),
    ("ScrollFrame", ("ScrollFrame", None)),
    (
        "EventScrollFrame",
        ("ScrollFrame", Some("EventScrollFrame")),
    ),
    ("Slider", ("Slider", None)),
    ("StatusBar", ("StatusBar", None)),
    ("Cooldown", ("Cooldown", None)),
    ("GameTooltip", ("GameTooltip", None)),
    ("ColorSelect", ("ColorSelect", None)),
    ("Model", ("Model", None)),
    ("PlayerModel", ("PlayerModel", None)),
    ("CinematicModel", ("CinematicModel", None)),
    ("DressUpModel", ("DressUpModel", None)),
    ("TabardModel", ("TabardModel", None)),
    ("ModelScene", ("ModelScene", None)),
    ("MessageFrame", ("MessageFrame", None)),
    (
        "ScrollingMessageFrame",
        ("MessageFrame", Some("ScrollingMessageFrame")),
    ),
    ("SimpleHTML", ("SimpleHTML", None)),
    ("Minimap", ("Minimap", None)),
    ("DropdownButton", ("Button", Some("DropdownButton"))),
    (
        "DropDownToggleButton",
        ("Button", Some("DropDownToggleButton")),
    ),
    ("EventButton", ("Button", Some("EventButton"))),
    (
        "ContainedAlertFrame",
        ("Button", Some("ContainedAlertFrame")),
    ),
];

/// Clean room answer 257: the client finds each type name without regard to ASCII case.
fn widget_tag(tag: &str) -> Option<&'static WidgetTagMapping> {
    WIDGET_TAGS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(tag))
}

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
fn is_frame_fallback_tag(tag: &str) -> bool {
    matches!(
        tag,
        "TaxiRouteFrame"
            | "ModelFFX"
            | "UiCamera"
            | "UIThemeContainerFrame"
            | "MapScene"
            | "Line"
            | "WorldFrame"
    )
=======
/// The native spelling of a type name.
pub fn native_type_spelling(name: &str) -> Option<&'static str> {
    widget_tag(name).map(|(name, _)| *name)
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

/// Shared mapping from XML element tag name to `(widget_type, intrinsic_name)`.
///
/// Covers the common mappings used by both `FrameElement` (inside `<Frames>`)
/// and `XmlElement` (top-level). Callers handle divergences before calling this.
pub fn widget_type_for_tag(tag: &str) -> Option<(&'static str, Option<&'static str>)> {
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    if let Some(widget_type) = preserved_frame_alias_type(tag)
        .or_else(|| is_frame_fallback_tag(tag).then_some("Frame"))
    {
        return Some((widget_type, None));
    }

    direct_widget_mapping(tag)
=======
    widget_tag(tag).map(|(_, mapping)| *mapping)
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

#[cfg(test)]
mod tests {
    use super::{native_type_spelling, widget_type_for_tag};

    #[test]
    fn widget_type_for_tag_preserves_alias_widgets() {
        assert_eq!(
            widget_type_for_tag("EventFrame"),
            Some(("EventFrame", None))
        );
        assert_eq!(
            widget_type_for_tag("FogOfWarFrame"),
            Some(("FogOfWarFrame", None))
        );
    }

    #[test]
    fn widget_type_for_tag_maps_intrinsic_widget_aliases() {
        assert_eq!(
            widget_type_for_tag("ItemButton"),
            Some(("Button", Some("ItemButton")))
        );
        assert_eq!(
            widget_type_for_tag("EventScrollFrame"),
            Some(("ScrollFrame", Some("EventScrollFrame")))
        );
        assert_eq!(
            widget_type_for_tag("ContainedAlertFrame"),
            Some(("Button", Some("ContainedAlertFrame")))
        );
        assert_eq!(
            widget_type_for_tag("DropDownToggleButton"),
            Some(("Button", Some("DropDownToggleButton")))
        );
        assert_eq!(
            widget_type_for_tag("EventButton"),
            Some(("Button", Some("EventButton")))
        );
    }

    #[test]
    fn widget_type_for_tag_maps_widget_families_and_fallbacks() {
        assert_eq!(
            widget_type_for_tag("DressUpModel"),
            Some(("DressUpModel", None))
        );
        assert_eq!(widget_type_for_tag("MapScene"), Some(("MapScene", None)));
        assert_eq!(widget_type_for_tag("UnknownTag"), None);
    }

    #[test]
    fn a_type_name_is_found_in_any_case() {
        assert_eq!(widget_type_for_tag("modelffx"), Some(("ModelFFX", None)));
        assert_eq!(native_type_spelling("modelffx"), Some("ModelFFX"));
        assert_eq!(native_type_spelling("QUESTPOIFRAME"), Some("QuestPOIFrame"));
        assert_eq!(native_type_spelling("UnknownTag"), None);
    }
}

/// Script include (file attribute is optional for inline scripts).
#[derive(Debug, Deserialize, Clone)]
pub struct ScriptXml {
    #[serde(rename = "@file")]
    pub file: Option<String>,
    #[serde(rename = "$text")]
    pub inline: Option<String>,
}

/// XML include.
#[derive(Debug, Deserialize, Clone)]
pub struct IncludeXml {
    #[serde(rename = "@file")]
    pub file: String,
}

/// Actors container for ModelScene.
#[derive(Debug, Deserialize, Default, Clone)]
pub struct ActorsXml {
    #[serde(rename = "Actor", default)]
    pub actors: Vec<ActorXml>,
}

/// Actor definition for ModelScene.
#[derive(Debug, Deserialize, Default, Clone)]
pub struct ActorXml {
    #[serde(rename = "@name")]
    pub name: Option<String>,
    #[serde(rename = "@parentKey", alias = "@parentkey")]
    pub parent_key: Option<String>,
    #[serde(rename = "@mixin")]
    pub mixin: Option<String>,
    #[serde(rename = "@virtual")]
    pub is_virtual: Option<bool>,
    #[serde(rename = "@inherits")]
    pub inherits: Option<String>,
    #[serde(rename = "Scripts", default)]
    pub scripts: Option<ScriptsXml>,
    #[serde(skip)]
    pub declaration_taint: Option<String>,
}
