//! Secret event payloads: the `Secret*` rules of the documented events.

use super::methods::val_to_string;
use crate::api_manifest::{EventDoc, active};
use crate::c_api::secrecy::{Predicate, Subject, is_secret};
use rilua::table_security::wrap_secret;
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

/// The payload as the listeners get it. New values are on the stack; the caller resets its top.
///
/// Unit tokens stay public: measured for `UNIT_SPELLCAST_START` of an enemy, INFERRED for the
/// other events. `UNIT_AURA` is wrapped where its payload is built, and encounter timeline
/// events are not covered.
pub(crate) fn payload(state: &mut LuaState, event: &str, args: &[Val]) -> LuaResult<Vec<Val>> {
    let mut payload = args.to_vec();
    let Some(doc) = active().and_then(|manifest| manifest.events.get(event)) else {
        return Ok(payload);
    };
    if !is_secret_event(state, doc, args)? {
        return Ok(payload);
    }
    for (value, rule) in payload.iter_mut().zip(&doc.payload) {
        if *value != Val::Nil && !rule.never_secret && !rule.kind.starts_with("UnitToken") {
            *value = wrap_secret(state, *value)?;
            state.push(*value);
        }
    }
    Ok(payload)
}

fn is_secret_event(state: &LuaState, doc: &EventDoc, args: &[Val]) -> LuaResult<bool> {
    if doc.secret_payloads {
        return Ok(true);
    }
    let predicates = [
        (
            doc.secret_in_chat_lockdown,
            Predicate::ChatMessagingLockdown,
        ),
        (
            doc.when_loss_of_control_info_restricted,
            Predicate::LossOfControl,
        ),
        (doc.when_unit_identity_restricted, Predicate::UnitIdentity),
        (doc.when_unit_power_restricted, Predicate::UnitPower),
        (
            doc.when_unit_spell_cast_restricted,
            Predicate::UnitSpellCast,
        ),
    ];
    if !predicates.iter().any(|(documented, _)| *documented) {
        return Ok(false);
    }
    let units = doc
        .payload
        .iter()
        .zip(args)
        .filter(|(rule, _)| rule.kind.starts_with("UnitToken") || rule.kind == "WOWGUID")
        .filter_map(|(_, value)| val_to_string(state, *value))
        .collect();
    let subject = Subject {
        units,
        ..Subject::default()
    };
    for (documented, predicate) in predicates {
        if documented && is_secret(state, predicate, &subject)? {
            return Ok(true);
        }
    }
    Ok(false)
}
