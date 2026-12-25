//! Secret-value rules of the documented API, compiled from the API manifest.
//!
//! Every function and widget method gets one [`Policy`]. A closure holds the number
//! of an [`Entry`]: one policy, or, because widget types share method closures, the
//! policies of all script objects with a method of that name.

use crate::api_manifest::{ApiManifest, FunctionDoc, ValueDoc, active};
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use super::usage;
use crate::c_api::secrecy::Predicate;
use crate::lua_api::globals::{lua_duration_object, real::heal_prediction};
use crate::lua_api::manifest_results::needs_completion;
use rilua::Val;
use rilua::vm::state::LuaState;

/// Widget methods whose engine code reads secret wrappers itself: it keeps each
/// input's origin, text segments or per-slot state. They get the wrappers and a
/// permit to read them; every other function gets the plain values.
const READS_SECRETS: &[&str] = &[
    "SetAtlas",
    "SetButtonState",
    "SetCooldown",
    "SetCooldownDuration",
    "SetCooldownFromDurationObject",
    "SetCooldownFromExpirationTime",
    "SetCooldownUNIX",
    "SetEnabled",
    "SetFont",
    "SetFormattedText",
    "SetHeight",
    "SetHorizontalScroll",
    "SetPoint",
    "SetShown",
    "SetSize",
    "SetText",
    "SetTextToFit",
    "SetTexture",
    "SetTimerDuration",
    "SetVerticalScroll",
    "SetWidth",
];

/// Results that hold secrets in their own state, so the implementation must see them.
const SECRET_HOLDERS: &[&str] = &["LuaDurationObject", "LuaCurveObject", "LuaColorCurveObject"];

/// Setters of curves, durations, formatters and heal prediction keep the secrets they are
/// given: the object's own methods, and Lua callbacks it calls, see them later.
fn stores_secrets(object: &str, name: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "Lua",
        "Abbreviat",
        "DurationText",
        "Numeric",
        "SecondsFormatter",
        "UnitHealPrediction",
    ];
    (name.starts_with("Set") || name.starts_with("Add"))
        && PREFIXES.iter().any(|prefix| object.starts_with(prefix))
}

const MAX_SHAPE_DEPTH: u32 = 6;

type HasSecrets = fn(&LuaState, Val) -> bool;

fn object_has_secrets(object: &str) -> Option<HasSecrets> {
    match object {
        "LuaDurationObjectAPI" => Some(lua_duration_object::duration_has_secret_values),
        "UnitHealPredictionCalculatorAPI" => Some(heal_prediction::has_secret_values),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Arguments {
    /// The function has no parameters, so the documentation has no rule.
    Undocumented,
    NotAllowed,
    Untainted,
    Tainted,
}

/// The Lua types that a parameter accepts. Numbers and strings convert into each other
/// like in Lua's own library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Accepts {
    /// Every value; also for types that this table does not know.
    Any,
    Number,
    Text,
    Table,
}

/// How the client's function reads a parameter. The engine's function gets the value that way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reads {
    AsGiven,
    /// `lua_tonumber`: text that is a number counts.
    Number,
    /// `lua_toboolean`: 1 is true.
    Truth,
    /// `lua_tostring`: 5 is "5".
    Text,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct TypeRule {
    pub accepts: Accepts,
    /// Neither `Nilable` nor with a default.
    pub required: bool,
    pub reads: Reads,
}

#[derive(Debug)]
pub(super) struct ArgRule {
    /// The parameter is a reference to any value; the function handles secrets itself.
    pub reference: bool,
    pub never: bool,
    pub conditional: bool,
    /// Capabilities of its own; a value inside a table inherits those of the table.
    pub caps: u32,
    pub contents: Contents,
}

/// What the client reads from a table argument. A secret in there counts like a
/// secret argument.
#[derive(Debug)]
pub(super) enum Contents {
    None,
    /// `NeverSecretContents`: nobody may put a secret in the table.
    Never,
    /// Components of a color or vector.
    Fields(&'static [&'static str]),
    /// Index into `Policies::arg_structs`.
    Struct(usize),
    List(Box<ArgRule>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum CapsPolicy {
    #[default]
    RequiresNoSecretArgs,
    Unconditional,
    RequiresQualifiedArgs,
    ReducedBySecretArgs,
}

#[derive(Clone, Debug)]
pub(super) enum Shape {
    Scalar,
    /// A Lua value of any type. A table is an object of somebody and stays as it is.
    Value,
    /// A reference or script object, passed through unchanged.
    Opaque,
    Struct(usize),
    List(Box<ReturnRule>),
    /// A table with undocumented or uniform fields (colors, vectors, maps).
    Fields,
}

#[derive(Clone, Debug)]
pub(super) struct ReturnRule {
    pub never: bool,
    pub always: bool,
    pub caps: u32,
    pub caps_policy: CapsPolicy,
    pub shape: Shape,
}

#[derive(Debug)]
pub(super) struct Policy {
    pub name: &'static str,
    /// `C_Spell.GetSpellInfo` or `self:SetValue`.
    pub call: String,
    pub doc: &'static FunctionDoc,
    pub object: &'static str,
    pub arguments: Arguments,
    /// One for each parameter, or empty if every call passes.
    pub types: Vec<TypeRule>,
    args: Vec<ArgRule>,
    arg_stride: Option<usize>,
    returns: Vec<ReturnRule>,
    return_stride: Option<usize>,
    pub never_returns: bool,
    pub secret_returns: bool,
    pub any_always_secret: bool,
    /// Any of these makes the results secret.
    pub predicates: Vec<Predicate>,
    /// Positions of unit tokens and GUIDs, of the power type and of the spell.
    pub unit_args: Vec<usize>,
    pub power_arg: Option<usize>,
    pub spell_arg: Option<usize>,
    pub add_aspects: u32,
    pub return_aspects: u32,
    pub when_anchoring_secret: bool,
    /// A getter of a texture, whose asset has no aspect of its own.
    pub reads_texture: bool,
    pub sets_texture: bool,
    /// A getter of an object that knows whether it was given secrets.
    pub object_has_secrets: Option<HasSecrets>,
    pub keep_wrappers: bool,
    pub table_args: bool,
    pub inspect_tables: bool,
    /// Results that the engine can leave out are filled in.
    pub completes: bool,
    result_caps: bool,
}

impl Policy {
    pub fn is_method(&self) -> bool {
        !self.object.is_empty()
    }

    pub fn arg(&self, index: usize) -> Option<&ArgRule> {
        self.args
            .get(strided(index, self.args.len(), self.arg_stride)?)
    }

    pub fn result(&self, index: usize) -> Option<&ReturnRule> {
        self.returns
            .get(strided(index, self.returns.len(), self.return_stride)?)
    }

    pub fn usage(&self) -> String {
        usage::usage(&self.call, self.doc)
    }

    /// The result of a tainted call can be secret without a secret argument.
    pub fn has_secret_source(&self) -> bool {
        self.secret_returns
            || !self.predicates.is_empty()
            || self.any_always_secret
            || self.return_aspects != 0
            || self.when_anchoring_secret
            || self.reads_texture
            || self.object_has_secrets.is_some()
    }

    pub fn always_enter(&self) -> bool {
        self.has_secret_source()
            || self.table_args
            || self.inspect_tables
            || self.completes
            || !self.types.is_empty()
    }

    pub fn labels_results(&self) -> bool {
        self.result_caps
    }
}

/// Position in the documented list of the value at `index` of a call. Values of a
/// variable-length list repeat from `stride`; undocumented extras have none.
fn strided(index: usize, len: usize, stride: Option<usize>) -> Option<usize> {
    if index < len {
        return Some(index);
    }
    let start = stride?;
    Some(start + (index - start) % (len - start))
}

#[derive(Debug)]
pub(super) enum Entry {
    One(usize),
    /// `(script object, policy)`; the receiver decides.
    ByObject(Vec<(&'static str, usize)>),
}

#[derive(Debug, Default)]
pub(super) struct Policies {
    pub policies: Vec<Policy>,
    pub entries: Vec<Entry>,
    functions: HashMap<&'static str, usize>,
    methods: HashMap<&'static str, usize>,
    object_methods: HashMap<(&'static str, &'static str), usize>,
    pub structs: Vec<HashMap<&'static str, ReturnRule>>,
    struct_ids: HashMap<&'static str, usize>,
    pub arg_structs: Vec<HashMap<&'static str, ArgRule>>,
    arg_struct_ids: HashMap<&'static str, usize>,
}

pub(super) fn policies() -> &'static Policies {
    static POLICIES: OnceLock<Policies> = OnceLock::new();
    POLICIES.get_or_init(|| active().map(Policies::compile).unwrap_or_default())
}

impl Policies {
    fn compile(manifest: &'static ApiManifest) -> Self {
        let mut compiled = Self::default();
        for (name, doc) in &manifest.functions {
            let policy = compiled.policy(manifest, "", name, doc);
            let entry = compiled.entry(Entry::One(policy));
            compiled.functions.insert(name, entry);
        }
        let mut by_name: BTreeMap<&'static str, Vec<(&'static str, usize)>> = BTreeMap::new();
        for (object, methods) in &manifest.methods {
            for (name, doc) in methods {
                let policy = compiled.policy(manifest, object, name, doc);
                let entry = compiled.entry(Entry::One(policy));
                compiled.object_methods.insert((object, name), entry);
                by_name.entry(name).or_default().push((object, policy));
            }
        }
        for (name, objects) in by_name {
            let entry = compiled.entry(Entry::ByObject(objects));
            compiled.methods.insert(name, entry);
        }
        compiled
    }

    fn entry(&mut self, entry: Entry) -> usize {
        self.entries.push(entry);
        self.entries.len() - 1
    }

    fn policy(
        &mut self,
        manifest: &'static ApiManifest,
        object: &'static str,
        full_name: &'static str,
        doc: &'static FunctionDoc,
    ) -> usize {
        let name = full_name.rsplit('.').next().unwrap_or(full_name);
        let default_caps = caps_mask(manifest, &doc.required_caps);
        // The answer is about the wrapper. INFERRED: anyone may ask, like `issecretvalue`,
        // whose label is the same but whose parameter is a `LuaValueReference`.
        let queries_caps = matches!(name, "hasallsecretcaps" | "hasanysecretcaps");
        let mut args: Vec<_> = doc
            .args
            .iter()
            .map(|value| self.arg_rule(manifest, value, default_caps, 0))
            .collect();
        if queries_caps && let Some(value) = args.first_mut() {
            value.reference = true;
        }
        let returns: Vec<_> = split_result(manifest, object, name, &doc.returns)
            .into_iter()
            .map(|value| self.return_rule(manifest, value, 0))
            .collect();
        let types: Vec<_> = (doc.args.iter().enumerate())
            .map(|(index, value)| type_rule(manifest, object, name, index, value))
            .collect();
        let checks = |rule: &TypeRule| {
            rule.required || rule.accepts != Accepts::Any || rule.reads != Reads::AsGiven
        };
        let position = |kinds: &[&str]| {
            doc.args
                .iter()
                .position(|value| kinds.contains(&value.kind.as_str()))
        };
        let texture = object == "SimpleTextureBaseAPI";
        let policy = Policy {
            name,
            call: if object.is_empty() {
                full_name.to_owned()
            } else {
                format!("self:{name}")
            },
            doc,
            object,
            arguments: match doc.secret_arguments.as_deref() {
                Some("NotAllowed") => Arguments::NotAllowed,
                Some("AllowedWhenUntainted") => Arguments::Untainted,
                Some("AllowedWhenTainted") => Arguments::Tainted,
                _ => Arguments::Undocumented,
            },
            types: if types.iter().any(checks) {
                types
            } else {
                Vec::new()
            },
            // The documentation names only the format string of this variadic method.
            arg_stride: (name == "SetFormattedText")
                .then_some(0)
                .or_else(|| stride_start(&doc.args)),
            return_stride: stride_start(&doc.returns),
            never_returns: doc.never_secret_returns || queries_caps,
            secret_returns: doc.secret_returns,
            predicates: predicates(full_name, doc),
            unit_args: (0..doc.args.len())
                .filter(|index| {
                    let kind = &doc.args[*index].kind;
                    kind.starts_with("UnitToken") || kind == "WOWGUID"
                })
                .collect(),
            power_arg: position(&["PowerType"]),
            spell_arg: position(&["SpellIdentifier"]),
            any_always_secret: returns.iter().any(|rule| rule.always),
            add_aspects: aspect_mask(manifest, &doc.add_aspects),
            return_aspects: aspect_mask(manifest, &doc.return_aspects),
            when_anchoring_secret: doc.when_anchoring_secret,
            reads_texture: texture
                && doc.args.is_empty()
                && !doc.returns.is_empty()
                && doc.return_aspects.is_empty()
                && (name.contains("Texture") || name.contains("Atlas")),
            sets_texture: texture && name.starts_with("Set") && doc.add_aspects.is_empty(),
            object_has_secrets: object_has_secrets(object).filter(|_| !doc.returns.is_empty()),
            keep_wrappers: queries_caps
                || stores_secrets(object, name)
                || (!matches!(object, "" | "FrameAPITooltip") && READS_SECRETS.contains(&name))
                || doc
                    .returns
                    .iter()
                    .any(|value| SECRET_HOLDERS.contains(&value.kind.as_str())),
            table_args: args
                .iter()
                .any(|rule| !matches!(rule.contents, Contents::None)),
            inspect_tables: returns.iter().any(|rule| self.labels_contents(rule, 0)),
            result_caps: returns.iter().any(|rule| rule.caps != 0),
            completes: object.is_empty() && needs_completion(&doc.returns),
            args,
            returns,
        };
        self.policies.push(policy);
        self.policies.len() - 1
    }

    fn arg_rule(
        &mut self,
        manifest: &'static ApiManifest,
        value: &'static ValueDoc,
        default_caps: u32,
        depth: u32,
    ) -> ArgRule {
        ArgRule {
            reference: value.kind == "LuaValueReference",
            never: value.never_secret,
            conditional: value.conditional_secret,
            caps: if value.required_caps.is_empty() {
                default_caps
            } else {
                caps_mask(manifest, &value.required_caps)
            },
            contents: self.arg_contents(manifest, value, depth),
        }
    }

    fn arg_contents(
        &mut self,
        manifest: &'static ApiManifest,
        value: &'static ValueDoc,
        depth: u32,
    ) -> Contents {
        if value.never_secret_contents {
            return Contents::Never;
        }
        if depth > MAX_SHAPE_DEPTH {
            return Contents::None;
        }
        match value.inner_type.as_deref() {
            Some(inner) if value.kind == "table" => Contents::List(Box::new(ArgRule {
                reference: inner == "LuaValueReference",
                never: value.never_secret,
                conditional: value.conditional_secret,
                caps: 0,
                contents: self.kind_contents(manifest, inner, depth + 1),
            })),
            _ => self.kind_contents(manifest, &value.kind, depth),
        }
    }

    fn kind_contents(
        &mut self,
        manifest: &'static ApiManifest,
        kind: &str,
        depth: u32,
    ) -> Contents {
        let fields = table_fields(kind);
        if !fields.is_empty() {
            return Contents::Fields(fields);
        }
        if let Some(id) = self.arg_struct_ids.get(kind) {
            return Contents::Struct(*id);
        }
        let Some((name, fields)) = manifest.structures.get_key_value(kind) else {
            return Contents::None;
        };
        // Reserved before the fields are compiled, because structures can recurse.
        let id = self.arg_structs.len();
        self.arg_structs.push(HashMap::new());
        self.arg_struct_ids.insert(name, id);
        let rules = fields
            .iter()
            .map(|field| {
                let rule = self.arg_rule(manifest, field, 0, depth + 1);
                (field.name.as_str(), rule)
            })
            .collect();
        self.arg_structs[id] = rules;
        Contents::Struct(id)
    }

    fn return_rule(
        &mut self,
        manifest: &'static ApiManifest,
        value: &'static ValueDoc,
        depth: u32,
    ) -> ReturnRule {
        ReturnRule {
            never: value.never_secret,
            always: value.secret_value,
            caps: caps_mask(manifest, &value.secret_caps),
            caps_policy: match value.secret_caps_policy.as_deref() {
                Some("Unconditional") => CapsPolicy::Unconditional,
                Some("RequiresQualifiedArgs") => CapsPolicy::RequiresQualifiedArgs,
                Some("ReducedBySecretArgs") => CapsPolicy::ReducedBySecretArgs,
                _ => CapsPolicy::RequiresNoSecretArgs,
            },
            shape: self.shape(manifest, value, depth),
        }
    }

    fn shape(
        &mut self,
        manifest: &'static ApiManifest,
        value: &'static ValueDoc,
        depth: u32,
    ) -> Shape {
        if depth > MAX_SHAPE_DEPTH {
            return Shape::Opaque;
        }
        if value.kind == "table" {
            let Some(inner) = value.inner_type.as_deref() else {
                return Shape::Fields;
            };
            let shape = self.kind_shape(manifest, inner, depth + 1);
            return Shape::List(Box::new(ReturnRule {
                never: value.never_secret,
                always: value.secret_value,
                caps: 0,
                caps_policy: CapsPolicy::default(),
                shape,
            }));
        }
        if value.mixin.is_some() && !manifest.structures.contains_key(&value.kind) {
            return Shape::Fields;
        }
        self.kind_shape(manifest, &value.kind, depth)
    }

    fn kind_shape(&mut self, manifest: &'static ApiManifest, kind: &str, depth: u32) -> Shape {
        if kind == "LuaValueReference" || kind == "LuaFunctionReference" {
            return Shape::Opaque;
        }
        if kind == "LuaValueVariant" || kind == "any" {
            return Shape::Value;
        }
        // A number or a color, depending on the curve.
        if !table_fields(kind).is_empty() || kind == "LuaCurveEvaluatedResult" {
            return Shape::Fields;
        }
        if let Some(id) = self.struct_ids.get(kind) {
            return Shape::Struct(*id);
        }
        let Some((name, fields)) = manifest.structures.get_key_value(kind) else {
            return Shape::Scalar;
        };
        // Reserved before the fields are compiled, because structures can recurse.
        let id = self.structs.len();
        self.structs.push(HashMap::new());
        self.struct_ids.insert(name, id);
        let rules = fields
            .iter()
            .map(|field| {
                let rule = self.return_rule(manifest, field, depth + 1);
                (field.name.as_str(), rule)
            })
            .collect();
        self.structs[id] = rules;
        Shape::Struct(id)
    }

    /// The documentation gives capabilities to values inside the table of this result, or
    /// makes them always secret.
    fn labels_contents(&self, rule: &ReturnRule, depth: u32) -> bool {
        if depth > MAX_SHAPE_DEPTH {
            return false;
        }
        match &rule.shape {
            Shape::Scalar | Shape::Value | Shape::Opaque => false,
            Shape::Fields => rule.caps != 0,
            Shape::List(inner) => rule.caps != 0 || self.labels_contents(inner, depth + 1),
            Shape::Struct(id) => {
                rule.caps != 0
                    || self.structs[*id].values().any(|field| {
                        field.caps != 0 || field.always || self.labels_contents(field, depth + 1)
                    })
            }
        }
    }

    pub fn functions(&self) -> impl Iterator<Item = (&'static str, usize)> {
        self.functions.iter().map(|(name, entry)| (*name, *entry))
    }

    pub fn method_entry(&self, name: &str) -> Option<usize> {
        self.methods.get(name).copied()
    }

    pub fn object_entry(&self, object: &str, name: &str) -> Option<usize> {
        // The lookup key borrows static text; find it through the method name.
        let Entry::ByObject(objects) = &self.entries[self.method_entry(name)?] else {
            return None;
        };
        let (object, _) = objects.iter().find(|(known, _)| *known == object)?;
        let name = self.methods.get_key_value(name)?.0;
        self.object_methods.get(&(*object, *name)).copied()
    }

    pub fn entry_policies(&self, entry: usize) -> impl Iterator<Item = &Policy> {
        let ids: Vec<usize> = match &self.entries[entry] {
            Entry::One(policy) => vec![*policy],
            Entry::ByObject(objects) => objects.iter().map(|(_, policy)| *policy).collect(),
        };
        ids.into_iter().map(|id| &self.policies[id])
    }
}

/// The documentation of each result. INFERRED: a value that a function returns in parts has
/// the capabilities that are documented for it as one value. The parts are the fields of a
/// structure (`GetDamageAbsorbs` and `UnitDamageAbsorbInfo`) or the components of a color
/// (`EvaluateUnpacked` and `Evaluate`); their own documentation names no capabilities.
fn split_result(
    manifest: &'static ApiManifest,
    object: &str,
    name: &str,
    returns: &'static [ValueDoc],
) -> Vec<&'static ValueDoc> {
    let documented = returns.iter().collect();
    if returns.is_empty() || returns.iter().any(|value| !value.secret_caps.is_empty()) {
        return documented;
    }
    let color = name
        .strip_suffix("Unpacked")
        .and_then(|packed| manifest.methods.get(object)?.get(packed)?.returns.first())
        .filter(|value| !table_fields(&value.kind).is_empty());
    if let Some(color) = color {
        return vec![color; returns.len()];
    }
    let same = |field: &ValueDoc, value: &ValueDoc| {
        field.name == value.name && field.kind == value.kind && field.nilable == value.nilable
    };
    let structure = manifest.structures.values().find(|fields| {
        fields.len() == returns.len()
            && fields.iter().any(|field| !field.secret_caps.is_empty())
            && fields.iter().zip(returns).all(|(field, value)| same(field, value))
    });
    structure.map_or(documented, |fields| fields.iter().collect())
}

/// The documented predicates that the engine can answer. Not covered: threat and
/// encounter events, whose rules the documentation leaves open, and tables with secret keys, which `table_security` handles.
fn predicates(name: &str, doc: &FunctionDoc) -> Vec<Predicate> {
    // These check their own access and wrap single fields.
    let own_aura_rules = name.starts_with("C_UnitAuras.") || name.starts_with("C_TooltipInfo.");
    [
        (doc.secret_in_active_pvp_match, Predicate::ActivePvPMatch),
        (
            doc.secret_in_chat_lockdown,
            Predicate::ChatMessagingLockdown,
        ),
        (doc.secret_on_restricted_maps, Predicate::RestrictedMap),
        (doc.when_cooldowns_restricted, Predicate::Cooldowns),
        (doc.when_in_combat, Predicate::Combat),
        (
            doc.when_loss_of_control_restricted || doc.when_loss_of_control_info_restricted,
            Predicate::LossOfControl,
        ),
        (doc.when_totem_slot_secret, Predicate::TotemSlot),
        (
            doc.when_unit_aura_restricted && !own_aura_rules,
            Predicate::SpellAura,
        ),
        (
            doc.when_unit_comparison_restricted,
            Predicate::UnitComparison,
        ),
        (
            doc.when_unit_health_max_restricted,
            Predicate::UnitHealthMax,
        ),
        (doc.when_unit_identity_restricted, Predicate::UnitIdentity),
        (doc.when_unit_name_restricted, Predicate::UnitName),
        (
            doc.when_unit_possession_restricted,
            Predicate::UnitPossession,
        ),
        (doc.when_unit_power_restricted, Predicate::UnitPower),
        (doc.when_unit_power_max_restricted, Predicate::UnitPowerMax),
        (
            doc.when_unit_predicted_power_cost_restricted,
            Predicate::UnitPredictedPowerCost,
        ),
        (
            doc.when_unit_spell_cast_restricted,
            Predicate::UnitSpellCast,
        ),
        (doc.when_unit_stats_restricted, Predicate::UnitStats),
    ]
    .into_iter()
    .filter_map(|(documented, predicate)| documented.then_some(predicate))
    .chain(duration_predicate(name, doc))
    .collect()
}

/// INFERRED: a duration object hides its times where the function that gives the same times as
/// numbers returns secrets. The documentation says so (`SecretReturns`) for `UnitCastingDuration`
/// only. `C_UnitAuras.GetAuraDuration` needs access to the aura and so never has secrets.
fn duration_predicate(name: &str, doc: &FunctionDoc) -> Option<Predicate> {
    let is_duration = |value: &ValueDoc| {
        [Some(value.kind.as_str()), value.inner_type.as_deref()]
            .contains(&Some("LuaDurationObject"))
    };
    if !doc.returns.iter().any(is_duration) {
        return None;
    }
    let name = name.rsplit('.').next()?;
    if name.contains("LossOfControl") || name.contains("CrowdControl") {
        Some(Predicate::LossOfControl)
    } else if name.contains("Cooldown") || name.contains("Charge") {
        Some(Predicate::Cooldowns)
    } else if name.starts_with("UnitChannel") || name.starts_with("UnitEmpowered") {
        Some(Predicate::UnitSpellCast)
    } else if name.contains("Totem") {
        Some(Predicate::TotemSlot)
    } else {
        None
    }
}

/// What a client accepts for a parameter. The documentation of widget methods names their
/// longest form only (`cooldown:SetSwipeTexture(texture)`, `GameTooltip:SetText(text)` and
/// `region:SetPoint("TOP")` work too), so of these just the first parameter is checked, and
/// not where Blizzard's own interface (12.2.0.71601) or the client tests of wowless
/// (12.2.0.71569) leave it out or where the method has an error text of its own.
fn type_rule(
    manifest: &ApiManifest,
    object: &str,
    name: &str,
    index: usize,
    value: &ValueDoc,
) -> TypeRule {
    let widget = object.starts_with("Simple") || object.contains("FrameAPI");
    let own_rules = matches!(
        name,
        "CreateActor"
            | "GetAttribute"
            | "SetAllPoints"
            | "SetAtlas"
            | "SetAttribute"
            | "SetAttributeNoHandler"
            | "SetParent"
            | "SetPoint"
    );
    let kind = accepts(manifest, &value.kind);
    // Several methods take other lists of arguments than the documented one, such as
    // `SetPoint(point, x, y)`. Text at the place of a number is a number in all of them.
    let reads = match kind {
        _ if own_rules => Reads::AsGiven,
        Accepts::Number => Reads::Number,
        _ if value.kind == "bool" && !(widget && index > 0) => Reads::Truth,
        _ if value.kind.starts_with("UnitToken") => Reads::Text,
        _ => Reads::AsGiven,
    };
    if widget && (index > 0 || own_rules) {
        return TypeRule {
            accepts: Accepts::Any,
            required: false,
            reads,
        };
    }
    let optional = value.nilable
        || value.default.is_some()
        || value.stride_index.is_some()
        || matches!(
            value.kind.as_str(),
            "any" | "LuaValueReference" | "LuaValueVariant"
        );
    TypeRule {
        accepts: kind,
        required: !optional,
        reads,
    }
}

fn accepts(manifest: &ApiManifest, kind: &str) -> Accepts {
    match kind {
        "number" | "luaIndex" | "uiUnit" | "SingleColorValue" | "normalizedValue" | "Seconds"
        | "Milliseconds" | "FrameTime" | "WOWMONEY" | "uiFontHeight" | "fileID" => Accepts::Number,
        "string" | "cstring" | "stringView" | "WOWGUID" | "textureAtlas" | "FramePoint"
        | "DrawLayer" | "BlendMode" | "FrameStrata" | "JustifyHorizontal" | "JustifyVertical"
        | "Orientation" | "ScriptTypeName" | "TBFFlags" | "HTMLTextType" => Accepts::Text,
        _ if kind.starts_with("UnitToken") => Accepts::Text,
        "table" | "ItemLocation" => Accepts::Table,
        _ if !table_fields(kind).is_empty() || manifest.structures.contains_key(kind) => {
            Accepts::Table
        }
        _ if manifest.enums.contains_key(kind) => Accepts::Number,
        _ => Accepts::Any,
    }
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

fn stride_start(values: &[ValueDoc]) -> Option<usize> {
    values.iter().position(|value| value.stride_index.is_some())
}

fn caps_mask(manifest: &ApiManifest, names: &[String]) -> u32 {
    enum_mask(manifest, "SecretCapability", names)
}

fn aspect_mask(manifest: &ApiManifest, names: &[String]) -> u32 {
    enum_mask(manifest, "SecretAspect", names)
}

fn enum_mask(manifest: &ApiManifest, group: &str, names: &[String]) -> u32 {
    names
        .iter()
        .map(|name| {
            let member = name.rsplit('.').next().unwrap_or(name);
            manifest
                .enums
                .get(group)
                .and_then(|members| members.get(member))
                .and_then(serde_json::Value::as_u64)
                .and_then(|value| u32::try_from(value).ok())
                .unwrap_or_else(|| {
                    eprintln!(
                        "API manifest: Enum.{group}.{member} is not defined; \
                         its secret-value rule is not enforced"
                    );
                    0
                })
        })
        .fold(0, |mask, bit| mask | bit)
}
