//! `UnitHealPredictionCalculator`: health, absorbs and incoming heals of a unit, limited to
//! what a health bar can show.
//!
//! The rules are the texts of `UnitHealPredictionCalculatorSharedDocumentation.lua`. The
//! object keeps plain numbers and remembers whether they were secret; the secret boundary
//! makes the results of its getters secret for addons.

use crate::c_api::c_curve_util::evaluate_curve_value;
use crate::c_api::luaobject::{allocate_object, prepare_type, rust_closure};
use crate::lua_api::methods::{create_table, table_get, table_set, table_set_static};
use crate::lua_bridge::stack_val;
use rilua::table_security::{host_secret_payload, is_secret_value};
use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult, RustFn, Val, runtime_error};

const TYPE_NAME: &str = "UnitHealPredictionCalculator";

/// The documented structure `UnitHealPredictionValues`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PredictedValues {
    pub health: f64,
    pub health_max: f64,
    pub incoming_heals: f64,
    pub incoming_heals_from_healer: f64,
    pub damage_absorbs: f64,
    pub heal_absorbs: f64,
    pub modified_max_health_percent: f64,
}

type Field = fn(&mut PredictedValues) -> &mut f64;

const FIELDS: &[(&str, Field)] = &[
    ("health", |values| &mut values.health),
    ("healthMax", |values| &mut values.health_max),
    ("totalIncomingHeals", |values| &mut values.incoming_heals),
    ("totalIncomingHealsFromHealer", |values| {
        &mut values.incoming_heals_from_healer
    }),
    ("totalDamageAbsorbs", |values| &mut values.damage_absorbs),
    ("totalHealAbsorbs", |values| &mut values.heal_absorbs),
    #[cfg(feature = "retail-12-2-0")]
    ("totalModifiedMaxHealthPercent", |values| {
        &mut values.modified_max_health_percent
    }),
];

/// MEASURED (12.2.0.71601, `heal-prediction.defaults`): 1.05 as a float32. 1 on the other
/// clients, which were not asked.
const DEFAULT_OVERFLOW_PERCENT: f64 = if cfg!(feature = "retail-12-2-0") {
    1.05_f32 as f64
} else {
    1.0
};

/// The number as the client keeps it: MEASURED on 12.2.0.71601 (`heal-prediction.*`), the overflow
/// and the percentages are float32.
fn client_float(value: f64) -> f64 {
    if cfg!(feature = "retail-12-2-0") {
        f64::from(value as f32)
    } else {
        value
    }
}

#[derive(Clone, Copy, Debug)]
struct Settings {
    damage_absorb_clamp_mode: f64,
    heal_absorb_clamp_mode: f64,
    heal_absorb_mode: f64,
    incoming_heal_clamp_mode: f64,
    incoming_heal_overflow_percent: f64,
    maximum_health_mode: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            damage_absorb_clamp_mode: 0.0,
            heal_absorb_clamp_mode: 0.0,
            heal_absorb_mode: 0.0,
            incoming_heal_clamp_mode: 0.0,
            incoming_heal_overflow_percent: DEFAULT_OVERFLOW_PERCENT,
            maximum_health_mode: 0.0,
        }
    }
}

#[derive(Debug, Default)]
struct Calculator {
    values: PredictedValues,
    settings: Settings,
    /// "Returns true if the object has been configured with any secret values." INFERRED
    /// from the texts of the three resets: only `SetToDefaults` clears it.
    has_secret_values: bool,
}

/// An amount and the boundary that limits it.
struct Limited {
    total: f64,
    boundary: f64,
}

impl Limited {
    fn amount(&self) -> f64 {
        self.total.min(self.boundary)
    }

    /// "If true, the value is in excess of the clamp boundary"; since 12.2 also by how much.
    fn push_excess(&self, state: &mut LuaState) -> u32 {
        state.push(Val::Bool(self.total > self.boundary));
        if cfg!(not(feature = "retail-12-2-0")) {
            return 1;
        }
        state.push(Val::Num(self.total - self.amount()));
        2
    }
}

impl Calculator {
    fn effective_health(&self) -> f64 {
        self.values.health + self.values.damage_absorbs
    }

    /// `UnitMaximumHealthMode`: Default, WithAbsorbs, ExpandToFitAbsorbs.
    fn maximum_health(&self) -> f64 {
        let maximum = self.values.health_max;
        match self.settings.maximum_health_mode as i32 {
            1 => maximum + self.values.damage_absorbs,
            2 => maximum.max(self.effective_health()),
            _ => maximum,
        }
    }

    fn missing_health(&self) -> f64 {
        (self.maximum_health() - self.values.health).max(0.0)
    }

    /// `UnitHealAbsorbMode`: heals and heal absorbs reduce each other, or neither changes.
    fn reduced(&self, amount: f64, by: f64) -> f64 {
        match self.settings.heal_absorb_mode as i32 {
            1 => amount,
            _ => (amount - by).max(0.0),
        }
    }

    /// `UnitIncomingHealClampMode`: MissingHealth, MaximumHealth. The overflow percentage
    /// raises the maximum health that heals may fill; on 12.2 in both modes (MEASURED).
    fn incoming_heals(&self) -> Limited {
        let overflow = self.settings.incoming_heal_overflow_percent;
        let filled = self.maximum_health() * overflow;
        let maximum_mode = if cfg!(feature = "retail-12-2-0") {
            filled
        } else {
            self.maximum_health()
        };
        Limited {
            total: self.reduced(self.values.incoming_heals, self.values.heal_absorbs),
            boundary: match self.settings.incoming_heal_clamp_mode as i32 {
                1 => maximum_mode,
                _ => (filled - self.values.health).max(0.0),
            },
        }
    }

    /// `UnitHealAbsorbClampMode`: CurrentHealth, MaximumHealth.
    fn heal_absorbs(&self) -> Limited {
        Limited {
            total: self.reduced(self.values.heal_absorbs, self.values.incoming_heals),
            boundary: match self.settings.heal_absorb_clamp_mode as i32 {
                1 => self.maximum_health(),
                _ => self.values.health,
            },
        }
    }

    /// `UnitDamageAbsorbClampMode`: MissingHealth, MissingHealthWithoutIncomingHeals,
    /// MaximumHealth.
    fn damage_absorbs(&self) -> Limited {
        Limited {
            total: self.values.damage_absorbs,
            boundary: match self.settings.damage_absorb_clamp_mode as i32 {
                1 => self.missing_health(),
                2 => self.maximum_health(),
                _ => (self.missing_health() - self.incoming_heals().amount()).max(0.0),
            },
        }
    }

    fn current_health_percent(&self) -> f64 {
        client_float(percent(self.values.health, self.maximum_health()))
    }

    /// MEASURED (12.2.0.71601): the rest of the current percentage in float32, so 1 without any
    /// health and 0.39999997615814 for 60 of 100.
    fn missing_health_percent(&self) -> f64 {
        if cfg!(feature = "retail-12-2-0") {
            client_float(1.0 - self.current_health_percent())
        } else {
            percent(self.missing_health(), self.maximum_health())
        }
    }

    #[cfg(feature = "retail-12-2-0")]
    fn effective_health_percent(&self) -> f64 {
        client_float(percent(self.effective_health(), self.values.health_max))
    }
}

/// INFERRED: a unit without health has zero percent of it.
fn percent(part: f64, whole: f64) -> f64 {
    if whole > 0.0 { part / whole } else { 0.0 }
}

// ── Lua methods ─────────────────────────────────────────────────────────────

const METHODS: &[(&str, RustFn)] = &[
    ("GetCurrentHealth", |state| {
        number(state, |object| object.values.health)
    }),
    ("GetMaximumHealth", |state| {
        number(state, Calculator::maximum_health)
    }),
    ("GetIncomingHeals", get_incoming_heals),
    ("GetDamageAbsorbs", |state| {
        limited(state, Calculator::damage_absorbs)
    }),
    ("GetHealAbsorbs", |state| {
        limited(state, Calculator::heal_absorbs)
    }),
    ("GetPredictedValues", get_predicted_values),
    ("SetPredictedValues", set_predicted_values),
    ("HasSecretValues", |state| {
        let secret = receiver(state)?.has_secret_values;
        state.push(Val::Bool(secret));
        Ok(1)
    }),
    ("GetDamageAbsorbClampMode", |state| {
        number(state, |object| object.settings.damage_absorb_clamp_mode)
    }),
    ("SetDamageAbsorbClampMode", |state| {
        configure(state, |settings| &mut settings.damage_absorb_clamp_mode)
    }),
    ("GetHealAbsorbClampMode", |state| {
        number(state, |object| object.settings.heal_absorb_clamp_mode)
    }),
    ("SetHealAbsorbClampMode", |state| {
        configure(state, |settings| &mut settings.heal_absorb_clamp_mode)
    }),
    ("GetHealAbsorbMode", |state| {
        number(state, |object| object.settings.heal_absorb_mode)
    }),
    ("SetHealAbsorbMode", |state| {
        configure(state, |settings| &mut settings.heal_absorb_mode)
    }),
    ("GetIncomingHealClampMode", |state| {
        number(state, |object| object.settings.incoming_heal_clamp_mode)
    }),
    ("SetIncomingHealClampMode", |state| {
        configure(state, |settings| &mut settings.incoming_heal_clamp_mode)
    }),
    ("GetIncomingHealOverflowPercent", |state| {
        number(state, |object| {
            object.settings.incoming_heal_overflow_percent
        })
    }),
    ("SetIncomingHealOverflowPercent", |state| {
        configure(state, |settings| {
            &mut settings.incoming_heal_overflow_percent
        })?;
        let settings = &mut receiver(state)?.settings;
        settings.incoming_heal_overflow_percent =
            client_float(settings.incoming_heal_overflow_percent);
        Ok(0)
    }),
    ("GetMaximumHealthMode", |state| {
        number(state, |object| object.settings.maximum_health_mode)
    }),
    ("SetMaximumHealthMode", |state| {
        configure(state, |settings| &mut settings.maximum_health_mode)
    }),
    ("ResetPredictedValues", |state| {
        receiver(state)?.values = PredictedValues::default();
        Ok(0)
    }),
    ("Reset", |state| {
        let object = receiver(state)?;
        object.values = PredictedValues::default();
        object.settings = Settings::default();
        Ok(0)
    }),
    ("SetToDefaults", |state| {
        *receiver(state)? = Calculator::default();
        Ok(0)
    }),
];

#[cfg(any(
    feature = "retail-12-0-5",
    feature = "client-wowforever",
    feature = "client-mists",
    feature = "client-era",
    feature = "client-anniversary"
))]
const METHODS_12_0_1: &[(&str, RustFn)] = &[
    ("GetMissingHealth", |state| {
        number(state, Calculator::missing_health)
    }),
    ("GetCurrentHealthPercent", |state| {
        number(state, Calculator::current_health_percent)
    }),
    ("GetMissingHealthPercent", |state| {
        number(state, Calculator::missing_health_percent)
    }),
    ("EvaluateCurrentHealthPercent", |state| {
        evaluate(state, Calculator::current_health_percent)
    }),
    ("EvaluateMissingHealthPercent", |state| {
        evaluate(state, Calculator::missing_health_percent)
    }),
    ("GetTotalDamageAbsorbs", |state| {
        number(state, |object| object.values.damage_absorbs)
    }),
    ("GetTotalHealAbsorbs", |state| {
        number(state, |object| object.values.heal_absorbs)
    }),
    ("GetTotalIncomingHeals", |state| {
        number(state, |object| object.values.incoming_heals)
    }),
    ("GetTotalIncomingHealsFromHealer", |state| {
        number(state, |object| object.values.incoming_heals_from_healer)
    }),
    ("GetMaximumDamageAbsorbs", |state| {
        number(state, |object| object.damage_absorbs().boundary)
    }),
    ("GetMaximumHealAbsorbs", |state| {
        number(state, |object| object.heal_absorbs().boundary)
    }),
    ("GetMaximumIncomingHeals", |state| {
        number(state, |object| object.incoming_heals().boundary)
    }),
];

#[cfg(feature = "retail-12-2-0")]
const METHODS_12_2_0: &[(&str, RustFn)] = &[
    ("GetEffectiveHealth", |state| {
        number(state, Calculator::effective_health)
    }),
    ("GetEffectiveHealthPercent", |state| {
        number(state, Calculator::effective_health_percent)
    }),
    ("EvaluateEffectiveHealthPercent", |state| {
        evaluate(state, Calculator::effective_health_percent)
    }),
    ("GetTotalModifiedMaxHealthPercent", |state| {
        number(state, |object| object.values.modified_max_health_percent)
    }),
];

pub(crate) fn register(lua: &mut rilua::Lua) -> crate::Result<()> {
    let state = lua.state_mut();
    if let Some(prepared) = prepare_type(state, TYPE_NAME)? {
        let methods = Val::Table(prepared.methods);
        install(state, methods, METHODS);
        #[cfg(any(
            feature = "retail-12-0-5",
            feature = "client-wowforever",
            feature = "client-mists",
            feature = "client-era",
            feature = "client-anniversary"
        ))]
        install(state, methods, METHODS_12_0_1);
        #[cfg(feature = "retail-12-2-0")]
        install(state, methods, METHODS_12_2_0);
    }
    LuaApiMut::register_function(lua, "CreateUnitHealPredictionCalculator", |state| {
        let object = allocate_object(state, TYPE_NAME, Calculator::default())?;
        state.push(object);
        Ok(1)
    })?;
    Ok(())
}

fn install(state: &mut LuaState, methods: Val, functions: &[(&'static str, RustFn)]) {
    for (name, function) in functions {
        let closure = rust_closure(state, *function, name, Vec::new());
        table_set_static(state, methods, name, closure);
    }
}

/// `UnitGetDetailedHealPrediction`: the unit's values go into the calculator.
pub(crate) fn store_unit_values(
    state: &mut LuaState,
    object: Val,
    values: PredictedValues,
) -> LuaResult<()> {
    let object = calculator(state, object)?;
    object.values = values;
    // `UnitHealth`, `UnitGetTotalAbsorbs` and the others with these values have `SecretReturns`.
    object.has_secret_values |= cfg!(feature = "secret-rules");
    Ok(())
}

#[cfg(feature = "secret-rules")]
pub(crate) fn has_secret_values(state: &LuaState, object: Val) -> bool {
    let Val::Userdata(reference) = object else {
        return false;
    };
    let object = state.gc.userdata.get(reference);
    object
        .and_then(|object| object.downcast_ref::<Calculator>())
        .is_some_and(|object| object.has_secret_values)
}

fn calculator(state: &mut LuaState, object: Val) -> LuaResult<&mut Calculator> {
    let object = match object {
        Val::Userdata(reference) => state.gc.userdata.get_mut(reference),
        _ => None,
    };
    object
        .and_then(|object| object.downcast_mut::<Calculator>())
        .ok_or_else(|| runtime_error("UnitHealPredictionCalculator expected"))
}

fn receiver(state: &mut LuaState) -> LuaResult<&mut Calculator> {
    let object = stack_val(state, 1);
    calculator(state, object)
}

fn number(state: &mut LuaState, read: impl Fn(&Calculator) -> f64) -> LuaResult<u32> {
    let value = read(receiver(state)?);
    state.push(Val::Num(value));
    Ok(1)
}

fn configure(state: &mut LuaState, setting: fn(&mut Settings) -> &mut f64) -> LuaResult<u32> {
    let value = stack_val(state, 2);
    let object = receiver(state)?;
    if let Val::Num(value) = value {
        *setting(&mut object.settings) = value;
    }
    Ok(0)
}

fn limited(state: &mut LuaState, read: fn(&Calculator) -> Limited) -> LuaResult<u32> {
    let limited = read(receiver(state)?);
    state.push(Val::Num(limited.amount()));
    Ok(1 + limited.push_excess(state))
}

fn get_incoming_heals(state: &mut LuaState) -> LuaResult<u32> {
    let object = receiver(state)?;
    let limited = object.incoming_heals();
    let amount = limited.amount();
    // "Will never exceed the all-units value."
    let from_healer = object.values.incoming_heals_from_healer.min(amount);
    for value in [amount, from_healer, amount - from_healer] {
        state.push(Val::Num(value));
    }
    Ok(3 + limited.push_excess(state))
}

fn evaluate(state: &mut LuaState, percent: fn(&Calculator) -> f64) -> LuaResult<u32> {
    let percent = percent(receiver(state)?);
    let curve = stack_val(state, 2);
    let result = evaluate_curve_value(state, curve, percent)?;
    state.push(result);
    Ok(1)
}

fn get_predicted_values(state: &mut LuaState) -> LuaResult<u32> {
    let mut values = receiver(state)?.values;
    let table = create_table(state);
    for (name, field) in FIELDS {
        table_set(state, table, name, Val::Num(*field(&mut values)));
    }
    state.push(table);
    Ok(1)
}

fn set_predicted_values(state: &mut LuaState) -> LuaResult<u32> {
    let table = host_secret_payload(state, stack_val(state, 2));
    let mut values = PredictedValues::default();
    let mut secret = false;
    for (name, field) in FIELDS {
        let value = table_get(state, table, name);
        secret |= is_secret_value(state, value);
        if let Val::Num(number) = host_secret_payload(state, value) {
            *field(&mut values) = number;
        }
    }
    let object = receiver(state)?;
    object.values = values;
    object.has_secret_values |= secret;
    Ok(0)
}
