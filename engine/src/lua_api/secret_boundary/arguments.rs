//! What the client's functions accept for each documented parameter, and how they read it.

use super::{script_objects, string_value};
use crate::api_manifest::{ApiManifest, ValueDoc};
use crate::lua_api::methods::{borrow_state, extract_frame_id};
use rilua::Val;
use rilua::table_security::host_secret_payload;
use rilua::vm::state::LuaState;

type Words = &'static [&'static str];

/// The option names of the client, in the documentation's own types. Source: wowless
/// (12.2.0.71569) and the XML schema of the interface.
const WORDS: &[(&str, Words)] = &[
    ("BlendMode", &["ADD", "ALPHAKEY", "BLEND", "DISABLE", "MOD"]),
    ("CurveType", &["NONE", "SMOOTH"]),
    (
        "DrawLayer",
        &["ARTWORK", "BACKGROUND", "BORDER", "HIGHLIGHT", "OVERLAY"],
    ),
    ("FilterMode", &["LINEAR", "NEAREST", "TRILINEAR"]),
    (
        "FontAlphabet",
        &[
            "KOREAN",
            "ROMAN",
            "RUSSIAN",
            "SIMPLIFIEDCHINESE",
            "TRADITIONALCHINESE",
        ],
    ),
    (
        "FramePoint",
        &[
            "BOTTOM",
            "BOTTOMLEFT",
            "BOTTOMRIGHT",
            "CENTER",
            "LEFT",
            "RIGHT",
            "TOP",
            "TOPLEFT",
            "TOPRIGHT",
        ],
    ),
    (
        "FrameStrata",
        &[
            "BACKGROUND",
            "BLIZZARD",
            "DIALOG",
            "FULLSCREEN",
            "FULLSCREEN_DIALOG",
            "HIGH",
            "LOW",
            "MEDIUM",
            "PARENT",
            "TOOLTIP",
            "WORLD",
        ],
    ),
    ("HTMLTextType", &["H1", "H2", "H3", "P"]),
    ("InsertMode", &["BOTTOM", "TOP"]),
    ("JustifyHorizontal", &["CENTER", "LEFT", "RIGHT"]),
    ("JustifyVertical", &["BOTTOM", "MIDDLE", "TOP"]),
    ("LoopType", &["BOUNCE", "NONE", "REPEAT"]),
    ("Orientation", &["HORIZONTAL", "VERTICAL"]),
    ("SimpleButtonStateToken", &["DISABLED", "NORMAL", "PUSHED"]),
    ("SmoothingType", &["IN", "IN_OUT", "NONE", "OUT", "OUT_IN"]),
];

/// The script object that has the methods of a documented object type.
const OBJECTS: &[(&str, &str)] = &[
    ("CooldownFrame", "FrameAPICooldown"),
    ("CScriptObject", "SimpleFrameScriptObjectAPI"),
    ("FrameScriptObject", "SimpleFrameScriptObjectAPI"),
    ("ModelSceneFrame", "FrameAPIModelSceneFrame"),
    ("ModelSceneFrameActor", "FrameAPIModelSceneFrameActor"),
    ("ScriptRegion", "SimpleScriptRegionAPI"),
    ("SimpleAnimGroup", "SimpleAnimGroupAPI"),
    ("SimpleCheckbox", "SimpleCheckboxAPI"),
    ("SimpleFontString", "SimpleFontStringAPI"),
    ("SimpleFrame", "SimpleFrameAPI"),
    ("SimpleMaskTexture", "SimpleTextureBaseAPI"),
    ("SimplePathAnim", "SimpleAnimPathAPI"),
    ("SimpleTexture", "SimpleTextureBaseAPI"),
    ("Tooltip", "FrameAPITooltip"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Accepts {
    /// Every value; also for types that this file does not know.
    Any,
    /// Numbers and text that is a number, as Lua's own library does.
    Number(Reader),
    /// A member of an enumeration. MEASURED on 17 setters (12.2.0.71601, `range.*`): text that is no
    /// number counts as 0, 0.5 as 0, and the error for another number does not name the range.
    /// INFERRED: other values than text and numbers are refused.
    Member(f64, f64),
    /// VERIFIED for `math.clamp` (12.1.5.70688): it takes no numeric text.
    OnlyNumber,
    /// Text and numbers: also file IDs beside file paths, and IDs beside names and links.
    Text,
    /// One of the client's names for an option, in upper or lower case. VERIFIED for
    /// `SetJustifyV`; INFERRED for the others.
    OneOf(Words),
    /// A texture file, or a texture object.
    Texture,
    /// A function, or an object of `C_FunctionContainers`.
    Function,
    Table,
    /// An object with the methods of this script object, or the global name of one.
    Object(&'static str),
    /// As `Object`, but the client takes no name: since 10.0.0 for `SetParent`, MEASURED on Retail
    /// for `SetScrollChild` (wowless, `addon/Wowless/uiobjects.lua`).
    OnlyObject(&'static str),
    /// A font object or its global name.
    Font,
}

/// The client's reader of a number, which decides about the range and the error text.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Reader {
    Signed,
    /// An index that counts from 1.
    Index,
    Float,
    Enum(f64, f64),
}

/// How the client's function reads a parameter. The engine's function gets the value that way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reads {
    AsGiven,
    /// `lua_tonumber`: text that is a number counts.
    Number,
    /// `lua_toboolean`: 1 is true.
    Truth,
    /// `lua_tostring`: 5 is "5".
    Text,
    /// An option in capital letters, an object for its name.
    Found,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct TypeRule {
    accepts: Accepts,
    /// Neither `Nilable` nor with a default.
    required: bool,
    reads: Reads,
}

const NO_RULE: TypeRule = TypeRule {
    accepts: Accepts::Any,
    required: false,
    reads: Reads::AsGiven,
};

impl TypeRule {
    pub fn checks(&self) -> bool {
        self.required || self.accepts != Accepts::Any || self.reads != Reads::AsGiven
    }

    /// What the engine's function gets for `value`, or what the client says before the usage of
    /// the function if it refuses the value. A secret stays as it is.
    pub fn read(&self, state: &mut LuaState, value: Val, object: &str) -> Result<Val, String> {
        let plain = host_secret_payload(state, value);
        if plain == Val::Nil {
            return if self.required {
                Err(String::new())
            } else {
                Ok(value)
            };
        }
        let Some(found) = self.accepts.find(state, plain) else {
            // MEASURED on 12.2.0.71601 for a table as the unit of `UnitHealth`.
            if self.reads == Reads::Text {
                return Err("Expected a string. - ".to_owned());
            }
            return Err(self.accepts.refusal(plain, object));
        };
        if plain != value {
            return Ok(value);
        }
        Ok(match (self.reads, value) {
            (Reads::Found, _) => found,
            (Reads::Number, Val::Str(_)) => {
                rilua::stdlib::to_number(state, value).map_or(value, Val::Num)
            }
            (Reads::Truth, _) => Val::Bool(value != Val::Bool(false)),
            (Reads::Text, Val::Num(_)) => {
                let text = value.to_string();
                Val::Str(state.gc.intern_string(text.as_bytes()))
            }
            _ => value,
        })
    }
}

impl Accepts {
    /// The value that `value` stands for, if the client takes it.
    fn find(self, state: &mut LuaState, value: Val) -> Option<Val> {
        let accepted = match self {
            Self::Any => true,
            Self::Number(reader) => {
                rilua::stdlib::to_number(state, value).is_some_and(|number| reader.takes(number))
            }
            Self::Member(low, high) => {
                let number = match value {
                    Val::Num(number) => number,
                    Val::Str(_) => rilua::stdlib::to_number(state, value).unwrap_or(0.0),
                    _ => return None,
                };
                let member = number.trunc() + 0.0;
                return (low..=high).contains(&member).then_some(Val::Num(member));
            }
            Self::OnlyNumber => matches!(value, Val::Num(_)),
            Self::Text => matches!(value, Val::Str(_) | Val::Num(_)),
            Self::OneOf(words) => {
                let text = string_value(state, value)?;
                let word = words.iter().find(|word| word.eq_ignore_ascii_case(&text))?;
                return Some(Val::Str(state.gc.intern_string(word.as_bytes())));
            }
            Self::Texture => {
                matches!(value, Val::Str(_) | Val::Num(_))
                    || has_methods_of(state, value, "SimpleTextureBaseAPI")
            }
            Self::Function => matches!(value, Val::Function(_) | Val::Userdata(_)),
            Self::Table => matches!(value, Val::Table(_) | Val::Userdata(_)),
            Self::Object(object) => {
                let named = named_value(state, value);
                return has_methods_of(state, named, object).then_some(named);
            }
            Self::OnlyObject(object) => has_methods_of(state, value, object),
            Self::Font => {
                let named = named_value(state, value);
                return matches!(named, Val::Table(_)).then_some(named);
            }
        };
        accepted.then_some(value)
    }

    fn refusal(self, value: Val, object: &str) -> String {
        match self {
            // MEASURED on 12.2.0.71601 with `SetParent`, for text and numbers.
            Self::OnlyObject(_) if !matches!(value, Val::Table(_)) => {
                "Attempt to find 'this' in non-table object (used '.' instead of ':' ?) - "
                    .to_owned()
            }
            Self::Number(reader) => reader.refusal(value, object),
            _ => String::new(),
        }
    }
}

impl Reader {
    /// The engine's functions check the range of other whole numbers.
    fn takes(self, number: f64) -> bool {
        match self {
            Self::Signed | Self::Index => true,
            Self::Float => number.abs() <= f64::from(f32::MAX),
            Self::Enum(low, high) => (low..=high).contains(&number),
        }
    }

    /// VERIFIED: a table for a whole number (error report of 5 March 2026), a wrong value for the
    /// alpha of `GameTooltip:SetText` (28 January 2026, 12.0.0.65560), values that are not
    /// finite (docs/specs/glue-state-r88ad.md), an index of another type
    /// (docs/specs/tooltip-totem.md), one enumeration (`AzeriteEssenceSlot`).
    ///
    /// MEASURED on 12.2.0.71601: text is no finite number for `C_Timer.After`, and gets the usage
    /// alone from `SetAlpha` and `SetSize`. INFERRED: so it does from the other simple widgets.
    fn refusal(self, value: Val, object: &str) -> String {
        let text = matches!(value, Val::Str(_));
        if self == Self::Float && text && object.starts_with("Simple") {
            return String::new();
        }
        let not_finite = text || matches!(value, Val::Num(number) if !number.is_finite());
        let range = match self {
            Self::Index => return String::new(),
            Self::Float if not_finite => return "must be a finite number - ".to_owned(),
            Self::Signed => format!("{} to {}", i32::MIN, i32::MAX),
            Self::Float => "-3.402823e+38 to 3.402823e+38".to_owned(),
            Self::Enum(low, high) => format!("{low} to {high}"),
        };
        format!("outside of expected range {range} - ")
    }
}

/// The global of this name, or the value itself if it is no text.
fn named_value(state: &LuaState, value: Val) -> Val {
    if !matches!(value, Val::Str(_)) {
        return value;
    }
    let globals = state.gc.tables.get(state.global);
    globals.map_or(Val::Nil, |globals| {
        globals.get(value, &state.gc.string_arena)
    })
}

fn has_methods_of(state: &LuaState, value: Val, object: &str) -> bool {
    let Some(id) = extract_frame_id(state, value) else {
        return false;
    };
    let Ok(sim) = borrow_state(state) else {
        return false;
    };
    sim.widgets.get(id).is_some_and(|frame| {
        let (own, inherited) = script_objects(frame);
        own.contains(&object) || inherited.contains(&object)
    })
}

/// The rules for the parameters of a function (`object` is empty) or of an object's method.
///
/// The documentation of widget methods names their longest form only, so there is no rule for
/// the methods that take shorter or other lists of arguments in Blizzard's own interface
/// (12.2.0.71601) or in the client tests of wowless (12.2.0.71569), and for those that have an
/// error text of their own.
pub(super) fn type_rules(
    manifest: &ApiManifest,
    object: &str,
    full_name: &str,
    args: &[ValueDoc],
) -> Vec<TypeRule> {
    let widget = object.starts_with("Simple") || object.contains("FrameAPI");
    let own_rules = matches!(
        full_name,
        "CreateActor"
            | "GetAttribute"
            | "SetAllPoints"
            | "SetAtlas"
            | "SetAttribute"
            | "SetAttributeNoHandler"
            | "SetEndPoint"
            | "SetPoint"
            | "SetStartPoint"
    );
    if widget && own_rules {
        return Vec::new();
    }
    let rule = |(index, value): (usize, &ValueDoc)| {
        // SetTexture(path, true) is an old form. The client ignores wrap modes that it does
        // not know (wowless).
        if widget && full_name == "SetTexture" && index > 0 {
            return NO_RULE;
        }
        let mut rule = type_rule(manifest, value, is_optional(args, index));
        rule.accepts = match rule.accepts {
            Accepts::Number(_) if full_name.starts_with("math.") => Accepts::OnlyNumber,
            Accepts::Number(Reader::Signed) if widget && !is_whole(&value.name) => {
                Accepts::Number(Reader::Float)
            }
            // MEASURED on 12.2.0.71601 for `C_Timer.After`, which takes parts of a second.
            Accepts::Number(Reader::Signed) if value.name == "seconds" => {
                Accepts::Number(Reader::Float)
            }
            Accepts::Object(object) if matches!(full_name, "SetParent" | "SetScrollChild") => {
                Accepts::OnlyObject(object)
            }
            accepts => accepts,
        };
        rule
    };
    let rules: Vec<_> = args.iter().enumerate().map(rule).collect();
    if rules.iter().any(TypeRule::checks) {
        rules
    } else {
        Vec::new()
    }
}

fn type_rule(manifest: &ApiManifest, value: &ValueDoc, optional: bool) -> TypeRule {
    let accepts = accepts(manifest, &value.kind);
    let reads = match accepts {
        Accepts::Number(_) => Reads::Number,
        Accepts::OneOf(_) | Accepts::Object(_) | Accepts::Font | Accepts::Member(..) => {
            Reads::Found
        }
        _ if value.kind == "bool" => Reads::Truth,
        _ if value.kind.starts_with("UnitToken") => Reads::Text,
        _ => Reads::AsGiven,
    };
    let any = matches!(
        value.kind.as_str(),
        "any" | "LuaValueReference" | "LuaValueVariant"
    );
    TypeRule {
        accepts,
        required: !(any || optional || value.stride_index.is_some()),
        reads,
    }
}

fn accepts(manifest: &ApiManifest, kind: &str) -> Accepts {
    if let Some((_, words)) = WORDS.iter().find(|(name, _)| *name == kind) {
        return Accepts::OneOf(words);
    }
    if let Some((_, object)) = OBJECTS.iter().find(|(name, _)| *name == kind) {
        return Accepts::Object(object);
    }
    match kind {
        "number" | "WOWMONEY" | "fileID" | "AnimationDataEnum" | "VoiceChatID" => {
            Accepts::Number(Reader::Signed)
        }
        "luaIndex" => Accepts::Number(Reader::Index),
        "uiUnit" | "SingleColorValue" | "normalizedValue" | "Seconds" | "Milliseconds"
        | "FrameTime" | "uiFontHeight" => Accepts::Number(Reader::Float),
        "string" | "cstring" | "stringView" | "WOWGUID" | "textureAtlas" | "ScriptTypeName"
        | "TBFFlags" | "AuraFilters" | "BigUInteger" | "ChatType" | "ClubId" | "ClubStreamId"
        | "FileAsset" | "FontAsset" | "IDOrLink" | "ItemInfo" | "ModelAsset"
        | "SpellIdentifier" | "TextureAssetDisk" | "uiAddon" => Accepts::Text,
        _ if kind.starts_with("UnitToken") => Accepts::Text,
        "TextureAsset" => Accepts::Texture,
        "SimpleFont" => Accepts::Font,
        "LuaFunctionReference" => Accepts::Function,
        _ if kind.ends_with("Callback") || kind.ends_with("CallbackType") => Accepts::Function,
        "table" | "ItemLocation" => Accepts::Table,
        _ if !table_fields(kind).is_empty() || manifest.structures.contains_key(kind) => {
            Accepts::Table
        }
        _ if manifest.enums.contains_key(kind) => match enum_reader(manifest, kind) {
            // VERIFIED (docs/specs/tooltip-totem.md): the error of this one names its range.
            reader @ Reader::Enum(..) if kind == "AzeriteEssenceSlot" => Accepts::Number(reader),
            Reader::Enum(low, high) => Accepts::Member(low, high),
            reader => Accepts::Number(reader),
        },
        _ => Accepts::Any,
    }
}

/// INFERRED: a number that joins several flags has no range. The numbers of an enumeration that
/// is documented without its range may be incomplete.
fn enum_reader(manifest: &ApiManifest, kind: &str) -> Reader {
    let members = manifest.enums[kind].values();
    let values: Vec<_> = members.filter_map(serde_json::Value::as_f64).collect();
    let low = values.iter().copied().fold(f64::INFINITY, f64::min);
    let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let is_flag = |value: &f64| *value <= 0.0 || (*value as u64).is_power_of_two();
    let flags = high > 2.0 && values.iter().all(is_flag);
    if flags || !manifest.enums.contains_key(&format!("{kind}Meta")) {
        return Reader::Signed;
    }
    Reader::Enum(low, high)
}

/// INFERRED from its name: whether a parameter of a widget method is a whole number.
fn is_whole(name: &str) -> bool {
    let endings = ["ID", "ndex", "evel", "rder", "Slot"];
    name == "id"
        || endings.iter().any(|ending| name.ends_with(ending))
        || ["num", "max"].iter().any(|start| name.starts_with(start)) && name != "maxValue"
        || matches!(
            name,
            "columns" | "cursorPosition" | "frames" | "rows" | "slot"
        )
}

pub(super) fn table_fields(kind: &str) -> &'static [&'static str] {
    match kind {
        "colorRGB" => &["r", "g", "b"],
        "colorRGBA" => &["r", "g", "b", "a"],
        "vector2" => &["x", "y"],
        "vector3" => &["x", "y", "z"],
        _ => &[],
    }
}

/// Whether a caller may leave the parameter out. The documentation writes a color as three or
/// four numbers and calls them necessary. `GameTooltip:SetText(text [, color, alpha, wrap])` is
/// the client's own text (12.2.0.71601), `cooldown:SetSwipeTexture(texture)` is common.
/// INFERRED: a color after the first parameter is optional in every method.
pub(super) fn is_optional(args: &[ValueDoc], index: usize) -> bool {
    let value = &args[index];
    value.nilable || value.default.is_some() || color_start(args, index).is_some_and(|at| at > 0)
}

/// The place of the red component, if the parameter is a component of a color.
pub(super) fn color_start(args: &[ValueDoc], index: usize) -> Option<usize> {
    let part = |index: usize, suffix: char| args.get(index)?.name.strip_suffix(suffix);
    (0..=3)
        .filter_map(|back| index.checked_sub(back))
        .find(|&first| {
            let Some(name) = part(first, 'R').filter(|name| !name.is_empty()) else {
                return false;
            };
            let alpha = index == first + 3;
            part(first + 1, 'G') == Some(name)
                && part(first + 2, 'B') == Some(name)
                && (!alpha || part(index, 'A') == Some(name))
        })
}
