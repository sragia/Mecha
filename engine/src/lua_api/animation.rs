//! Minimal animation state used by the current rilua-side create methods.

use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationType {
    Alpha,
    Translation,
    Scale,
    Rotation,
    LineTranslation,
    LineScale,
    Path,
    FlipBook,
    VertexColor,
    TextureCoordTranslation,
    RadialProgress,
    Animation,
}

impl AnimationType {
    /// The type of that name, or the plain `Animation` for a name that is not an animation type.
    pub fn from_str(s: &str) -> Self {
        Self::of_name(s).unwrap_or(Self::Animation)
    }

    /// `None` for a name that is not an animation type of the client.
    pub fn of_name(s: &str) -> Option<Self> {
        Some(match s.to_ascii_uppercase().as_str() {
            "ALPHA" => Self::Alpha,
            "TRANSLATION" => Self::Translation,
            "SCALE" => Self::Scale,
            "ROTATION" => Self::Rotation,
            "LINETRANSLATION" => Self::LineTranslation,
            "LINESCALE" => Self::LineScale,
            "PATH" => Self::Path,
            "FLIPBOOK" => Self::FlipBook,
            "VERTEXCOLOR" => Self::VertexColor,
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
            "TEXTURECOORD" | "TEXTURECOORDTRANSLATION" => Self::TextureCoordTranslation,
            "RADIALPROGRESS" => Self::RadialProgress,
            _ => Self::Animation,
        }
=======
            "TEXTURECOORDTRANSLATION" => Self::TextureCoordTranslation,
            // The Classic clients do not have this type.
            "RADIALPROGRESS" if crate::client_profile::ACTIVE.shares_retail_12_api() => {
                Self::RadialProgress
            }
            "ANIMATION" => Self::Animation,
            _ => return None,
        })
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Alpha => "Alpha",
            Self::Translation => "Translation",
            Self::Scale => "Scale",
            Self::Rotation => "Rotation",
            Self::LineTranslation => "LineTranslation",
            Self::LineScale => "LineScale",
            Self::Path => "Path",
            Self::FlipBook => "FlipBook",
            Self::VertexColor => "VertexColor",
            Self::RadialProgress => "RadialProgress",
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
            Self::TextureCoordTranslation if crate::client_profile::is_active_retail_12_2_0() => {
                "TextureCoordTranslation"
            }
            Self::TextureCoordTranslation | Self::Animation => "Animation",
=======
            Self::TextureCoordTranslation => "TextureCoordTranslation",
            Self::Animation => "Animation",
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopType {
    None,
    Repeat,
    Bounce,
}

impl LoopType {
    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_uppercase().as_str() {
            "REPEAT" => Self::Repeat,
            "BOUNCE" => Self::Bounce,
            _ => Self::None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ControlPointState {
    pub frame_id: u64,
    pub order: u32,
    pub offset: [f64; 2],
}

#[derive(Debug, Clone)]
pub enum AnimationTarget {
    Owner,
    /// `childKey`: keys from the group owner on, such as `Toast.Text`.
    ChildKey(String),
    /// `targetKey`: a key path that starts at the animation, so
    /// `$parent.$parent` is the group owner.
    TargetKey {
        animation_id: u64,
        key: String,
    },
    /// `target`: a global name, which can belong to a region that is created later.
    Name(String),
    Object(u64),
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FlipbookGrid {
    pub rows: u32,
    pub columns: u32,
    pub frames: u32,
    pub frame_width: f64,
    pub frame_height: f64,
}

#[derive(Debug, Clone)]
pub struct AnimState {
    pub anim_type: AnimationType,
    pub name: Option<String>,
    pub target: AnimationTarget,
    /// The region of the last resolve at `Play`, `Restart` or a new order;
    /// playback of a key path uses it.
    pub path_target: Option<Option<u64>>,
    pub order: u32,
    pub duration: f64,
    pub start_delay: f64,
    pub end_delay: f64,
    pub elapsed: f64,
    pub from_alpha: f64,
    pub to_alpha: f64,
    /// RadialProgress sweep endpoints.
    pub from_percent: f64,
    pub to_percent: f64,
    /// INFERRED opaque-white defaults; endpoint aliasing/default parity is unknown.
    pub start_color: [f64; 4],
    pub end_color: [f64; 4],
    /// Supplied transform state; neutral defaults are simulator policy.
    pub translation_offset: [f64; 2],
    /// The pairs of `Scale` and `LineScale`. In plain mode (`SetScale`)
    /// `scale_from` is the identity and `scale_to` is the supplied factor.
    pub scale_from: [f64; 2],
    pub scale_to: [f64; 2],
    /// Set by `SetScaleFrom` and `SetScaleTo`, cleared by `SetScale`.
    pub scale_endpoints: bool,
    pub rotation_degrees: f64,
    pub origin_point: String,
    pub origin_offset: [f64; 2],
    pub smoothing: String,
    pub curve: String,
    pub control_points: Vec<ControlPointState>,
    pub flipbook: FlipbookGrid,
    pub scripts: HashMap<String, ()>,
}

/// The 12.2 client starts an animation created by Lua at zero. An XML element brings its own
/// defaults for `order` and `toAlpha` (UI.xsd: 1).
const LUA_DEFAULTS_ARE_ZERO: bool = crate::client_profile::is_active_retail_12_2_0();

impl AnimState {
    pub fn new(anim_type: AnimationType) -> Self {
        let endpoint = if LUA_DEFAULTS_ARE_ZERO { 0.0 } else { 1.0 };
        Self {
            anim_type,
            name: None,
            target: AnimationTarget::Owner,
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
            order: u32::from(!LUA_DEFAULTS_ARE_ZERO),
=======
            path_target: None,
            order: 1,
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
            duration: 0.0,
            start_delay: 0.0,
            end_delay: 0.0,
            elapsed: 0.0,
            from_alpha: 0.0,
            to_alpha: endpoint,
            from_percent: 0.0,
            to_percent: endpoint,
            start_color: [1.0; 4],
            end_color: [1.0; 4],
            translation_offset: [0.0; 2],
            scale_from: [1.0; 2],
            scale_to: [1.0; 2],
            scale_endpoints: false,
            rotation_degrees: 0.0,
            origin_point: "CENTER".to_string(),
            origin_offset: [0.0; 2],
            smoothing: "NONE".to_string(),
            curve: "NONE".to_string(),
            control_points: Vec::new(),
            flipbook: FlipbookGrid::default(),
            scripts: HashMap::new(),
        }
    }

    pub fn ordered_control_points(&self) -> Vec<&ControlPointState> {
        let mut points: Vec<_> = self.control_points.iter().collect();
        points.sort_by_key(|point| point.order);
        points
    }

    pub fn total_time(&self) -> f64 {
        self.start_delay + self.duration + self.end_delay
    }
}

#[derive(Debug, Clone)]
pub struct AnimGroupState {
    pub owner_frame_id: u64,
    pub frame_id: Option<u64>,
    pub name: Option<String>,
    pub playing: bool,
    pub paused: bool,
    pub done: bool,
    pub pending_finish: bool,
    pub reverse: bool,
    pub elapsed: f64,
    pub looping: LoopType,
    pub speed_multiplier: f64,
    pub set_to_final_alpha: bool,
    pub animations: Vec<AnimState>,
    pub scripts: HashMap<String, ()>,
}

impl AnimGroupState {
    pub fn new(owner_frame_id: u64) -> Self {
        Self {
            owner_frame_id,
            frame_id: None,
            name: None,
            playing: false,
            paused: false,
            done: false,
            pending_finish: false,
            reverse: false,
            elapsed: 0.0,
            looping: LoopType::None,
            speed_multiplier: 1.0,
            set_to_final_alpha: false,
            animations: Vec::new(),
            scripts: HashMap::new(),
        }
    }

    pub fn has_visual_effects(&self) -> bool {
        !self.animations.is_empty()
    }

    /// True when every animation is a plain `Animation`, which changes
    /// nothing on screen; addons use such groups as OnLoop/OnFinished timers.
    pub fn is_timer_only(&self) -> bool {
        self.animations
            .iter()
            .all(|animation| animation.anim_type == AnimationType::Animation)
    }

    /// Length of one pass: animations sharing an order run in parallel,
    /// orders run in sequence.
    pub fn total_duration(&self) -> f64 {
        self.duration_by_order().into_values().sum()
    }

    /// When the animations of each order start.
    pub fn order_starts(&self) -> BTreeMap<u32, f64> {
        let mut next = 0.0;
        let after_earlier_orders = |(order, duration): (u32, f64)| {
            let start = next;
            next += duration;
            (order, start)
        };
        let durations = self.duration_by_order();
        durations.into_iter().map(after_earlier_orders).collect()
    }

    fn duration_by_order(&self) -> BTreeMap<u32, f64> {
        let mut durations = BTreeMap::<u32, f64>::new();
        for animation in &self.animations {
            let duration = durations.entry(animation.order).or_default();
            *duration = duration.max(animation.total_time());
        }
        durations
    }

    /// Real time until playback reaches the next loop or finish boundary,
    /// where OnLoop/OnFinished fire. `None` when playback is frozen.
    pub fn time_to_next_boundary(&self) -> Option<std::time::Duration> {
        if self.speed_multiplier <= 0.0 {
            return None;
        }
        let remaining = if self.reverse {
            self.elapsed
        } else {
            self.total_duration() - self.elapsed
        };
        let real_seconds = remaining.max(0.0) / self.speed_multiplier;
        Some(std::time::Duration::from_secs_f64(real_seconds))
    }
}
