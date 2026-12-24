//! The API manifest of the emulated client build.
//!
//! `tools/gen-api-manifest.mjs` in the Mecha root extracts the manifest from the
//! client's own API documentation. The 12.2 epoch reads it when it creates a Lua
//! environment, so a new build of the same epoch needs a new file, not a new binary.

use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

mod widgets;
pub use widgets::{ClientWidget, WidgetDoc, widget};

/// Manifest file of the build under test.
pub const MANIFEST_ENV: &str = "WOW_SIM_API_MANIFEST";

pub type Members = BTreeMap<String, Value>;

#[derive(Debug, Deserialize)]
pub struct ApiManifest {
    pub version: String,
    pub interface: u32,
    pub enums: BTreeMap<String, Members>,
    pub constants: BTreeMap<String, Members>,
    pub events: HashMap<String, EventDoc>,
    pub functions: BTreeMap<String, FunctionDoc>,
    #[serde(default)]
    pub methods: BTreeMap<String, BTreeMap<String, FunctionDoc>>,
    #[serde(default)]
    pub structures: HashMap<String, Vec<ValueDoc>>,
    #[serde(default)]
    pub removed: Removed,
    /// Functions a real client of this version has, but its documentation omits.
    /// Empty if the manifest was generated without observed client data.
    #[serde(default, rename = "undocumentedFunctions")]
    pub undocumented_functions: HashSet<String>,
    /// Those of `undocumented_functions` that only Blizzard's secure code can reach.
    #[serde(default, rename = "undocumentedSecureFunctions")]
    pub undocumented_secure_functions: HashSet<String>,
    /// Empty if the manifest was generated without observed client data.
    #[serde(default)]
    pub widgets: BTreeMap<String, WidgetDoc>,
}

impl ApiManifest {
    /// Whether the client has this function. `None`: the manifest cannot tell.
    pub fn has_function(&self, name: &str) -> Option<bool> {
        if self.functions.contains_key(name) || self.undocumented_functions.contains(name) {
            return Some(true);
        }
        (!self.undocumented_functions.is_empty()).then_some(false)
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct EventDoc {
    #[serde(rename = "CallbackEvent")]
    pub documented_callback: bool,
    pub callback: bool,
    pub noscript: bool,
    pub restricted: bool,
    pub payload: Vec<ValueDoc>,
    // Secret-value annotations; `lua_api::secret_events` enforces them.
    #[serde(rename = "SecretPayloads")]
    pub secret_payloads: bool,
    #[serde(rename = "SecretInChatMessagingLockdown")]
    pub secret_in_chat_lockdown: bool,
    #[serde(rename = "SecretWhenLossOfControlInfoRestricted")]
    pub when_loss_of_control_info_restricted: bool,
    #[serde(rename = "SecretWhenUnitIdentityRestricted")]
    pub when_unit_identity_restricted: bool,
    #[serde(rename = "SecretWhenUnitPowerRestricted")]
    pub when_unit_power_restricted: bool,
    #[serde(rename = "SecretWhenUnitSpellCastRestricted")]
    pub when_unit_spell_cast_restricted: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct FunctionDoc {
    pub args: Vec<ValueDoc>,
    pub returns: Vec<ValueDoc>,
    // Secret-value annotations; `lua_api::secret_boundary` enforces them.
    #[serde(rename = "SecretArguments")]
    pub secret_arguments: Option<String>,
    #[serde(rename = "SecretArgumentsRequiredCaps")]
    pub required_caps: Vec<String>,
    #[serde(rename = "SecretArgumentsAddAspect")]
    pub add_aspects: Vec<String>,
    #[serde(rename = "SecretReturnsForAspect")]
    pub return_aspects: Vec<String>,
    #[serde(rename = "SecretWhenAnchoringSecret")]
    pub when_anchoring_secret: bool,
    #[serde(rename = "SecretInActivePvPMatch")]
    pub secret_in_active_pvp_match: bool,
    #[serde(rename = "SecretInChatMessagingLockdown")]
    pub secret_in_chat_lockdown: bool,
    #[serde(rename = "SecretOnRestrictedMaps")]
    pub secret_on_restricted_maps: bool,
    #[serde(rename = "SecretWhenCooldownsRestricted")]
    pub when_cooldowns_restricted: bool,
    #[serde(rename = "SecretWhenInCombat")]
    pub when_in_combat: bool,
    #[serde(rename = "SecretWhenLossOfControlRestricted")]
    pub when_loss_of_control_restricted: bool,
    #[serde(rename = "SecretWhenLossOfControlInfoRestricted")]
    pub when_loss_of_control_info_restricted: bool,
    #[serde(rename = "SecretWhenTotemSlotSecret")]
    pub when_totem_slot_secret: bool,
    #[serde(rename = "SecretWhenUnitAuraRestricted")]
    pub when_unit_aura_restricted: bool,
    #[serde(rename = "SecretWhenUnitComparisonRestricted")]
    pub when_unit_comparison_restricted: bool,
    #[serde(rename = "SecretWhenUnitHealthMaxRestricted")]
    pub when_unit_health_max_restricted: bool,
    #[serde(rename = "SecretWhenUnitIdentityRestricted")]
    pub when_unit_identity_restricted: bool,
    #[serde(rename = "SecretWhenUnitNameIdentityRestricted")]
    pub when_unit_name_restricted: bool,
    #[serde(rename = "SecretWhenUnitPossessionRestricted")]
    pub when_unit_possession_restricted: bool,
    #[serde(rename = "SecretWhenUnitPowerRestricted")]
    pub when_unit_power_restricted: bool,
    #[serde(rename = "SecretWhenUnitPowerMaxRestricted")]
    pub when_unit_power_max_restricted: bool,
    #[serde(rename = "SecretWhenUnitPredictedPowerCostRestricted")]
    pub when_unit_predicted_power_cost_restricted: bool,
    #[serde(rename = "SecretWhenUnitSpellCastRestricted")]
    pub when_unit_spell_cast_restricted: bool,
    #[serde(rename = "SecretWhenUnitStatsRestricted")]
    pub when_unit_stats_restricted: bool,
    #[serde(rename = "SecretReturns")]
    pub secret_returns: bool,
    #[serde(rename = "ReturnsNeverSecret")]
    pub never_secret_returns: bool,
    #[serde(rename = "MayReturnNothing")]
    pub may_return_nothing: bool,
    #[serde(rename = "Environment")]
    pub environment: Option<String>,
    #[serde(rename = "SecureHooksAllowed", default = "allowed")]
    pub secure_hooks_allowed: bool,
}

fn allowed() -> bool {
    true
}

impl FunctionDoc {
    pub fn is_secure_only(&self) -> bool {
        self.environment.as_deref() == Some("SecureOnly")
    }
}

#[derive(Debug, Deserialize)]
pub struct ValueDoc {
    #[serde(default)]
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub nilable: bool,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(rename = "Mixin")]
    pub mixin: Option<String>,
    /// Set on the values of a variable-length return list.
    #[serde(rename = "StrideIndex")]
    pub stride_index: Option<u32>,
    #[serde(rename = "InnerType")]
    pub inner_type: Option<String>,
    #[serde(default, rename = "SecretRequiredCaps")]
    pub required_caps: Vec<String>,
    #[serde(default, rename = "SecretCaps")]
    pub secret_caps: Vec<String>,
    #[serde(rename = "SecretCapsPolicy")]
    pub secret_caps_policy: Option<String>,
    #[serde(default, rename = "NeverSecret")]
    pub never_secret: bool,
    #[serde(default, rename = "NeverSecretContents")]
    pub never_secret_contents: bool,
    #[serde(default, rename = "ConditionalSecret")]
    pub conditional_secret: bool,
    #[serde(default, rename = "SecretValue")]
    pub secret_value: bool,
}

/// Names the documentation of the previous client had and this one lacks.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Removed {
    pub enums: Vec<String>,
    pub constants: Vec<String>,
    pub events: HashSet<String>,
    pub functions: Vec<String>,
}

/// The manifest of the active client. `None` on every other profile, and on 12.2
/// only if no file exists, which is reported on stderr.
pub fn active() -> Option<&'static ApiManifest> {
    loaded()?.as_ref().ok()
}

fn loaded() -> Option<&'static Result<ApiManifest, String>> {
    static LOADED: OnceLock<Result<ApiManifest, String>> = OnceLock::new();
    crate::client_profile::is_active_retail_12_2_0().then(|| LOADED.get_or_init(load_active))
}

/// Load the manifest before startup, so a wrong `WOW_SIM_API_MANIFEST` fails the run.
pub fn validate() -> crate::Result<()> {
    match loaded() {
        Some(Err(error)) if std::env::var_os(MANIFEST_ENV).is_some() => {
            Err(crate::Error::Other(format!("API manifest: {error}")))
        }
        _ => Ok(()),
    }
}

fn load_active() -> Result<ApiManifest, String> {
    let path = manifest_path();
    let result = read(&path);
    match &result {
        Ok(manifest) => report_build_mismatch(manifest, &path),
        Err(error) => eprintln!(
            "API manifest: {error}. The enums, constants, events and stubs of 12.2 are \
             unavailable; set {MANIFEST_ENV}."
        ),
    }
    result
}

/// `$WOW_SIM_API_MANIFEST`, else the file of the UI build in the Mecha checkout.
fn manifest_path() -> PathBuf {
    if let Some(path) = std::env::var_os(MANIFEST_ENV) {
        return PathBuf::from(path);
    }
    Path::new(env!("WOW_UI_SIM_SOURCE_ROOT"))
        .join("../api")
        .join(format!("{}.json", crate::ui_source::build_label()))
}

fn read(path: &Path) -> Result<ApiManifest, String> {
    let fail = |cause: String| format!("{}: {cause}", path.display());
    let bytes = std::fs::read(path).map_err(|error| fail(error.to_string()))?;
    serde_json::from_slice(&bytes).map_err(|error| fail(error.to_string()))
}

fn report_build_mismatch(manifest: &ApiManifest, path: &Path) {
    let build = crate::ui_source::build_label();
    if manifest.version != build {
        eprintln!(
            "API manifest: {} describes {}, but the Blizzard UI is {build}",
            path.display(),
            manifest.version
        );
    }
}

/// How the client treats an event the manifest knows. `None`: not in the manifest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKnowledge {
    Known {
        registerable: bool,
        callback: bool,
        restricted: bool,
    },
    Removed,
}

pub fn event(name: &str) -> Option<EventKnowledge> {
    let manifest = active()?;
    if let Some(event) = manifest.events.get(name) {
        return Some(EventKnowledge::Known {
            registerable: !event.noscript,
            callback: event.callback || event.documented_callback,
            restricted: event.restricted,
        });
    }
    manifest
        .removed
        .events
        .contains(name)
        .then_some(EventKnowledge::Removed)
}

#[cfg(all(test, feature = "retail-12-2-0"))]
#[path = "api_manifest_tests.rs"]
mod tests;
