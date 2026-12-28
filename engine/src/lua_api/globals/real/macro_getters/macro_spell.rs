//! `GetMacroSpell(macro)` of 12.2, Mists, Era and Anniversary: the spell that a macro
//! would cast now. See `docs/specs/macro-getters.md`.

use crate::c_api::action_macros::{MacroTarget, resolve_macro};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

pub(super) fn get_macro_spell(state: &mut LuaState) -> LuaResult<u32> {
    let spell = match super::macro_argument(state)? {
        Some(row) => match resolve_macro(state, &row.body)?.target() {
            Some(MacroTarget::Spell(spell)) => Some(spell),
            Some(MacroTarget::Item(_) | MacroTarget::EquipmentSet(_)) | None => None,
        },
        None => None,
    };
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    let spell = name.and_then(|name| spell_by_name(state, &name));
=======
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    state.push(spell.map_or(Val::Nil, |id| Val::Num(f64::from(id))));
    Ok(1)
}

/// The Classic clients find only known spells.
fn spell_by_name(state: &LuaState, name: &str) -> Option<u32> {
    let known = resolve_spell_id_by_name(state, name);
    if cfg!(feature = "retail-12-2-0") {
        known.or_else(|| crate::c_api::c_spell::spell_id_by_name(name, Some("")))
    } else {
        known
    }
}
