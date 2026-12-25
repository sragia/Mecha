//! What kind of effect a spell leaves behind, for the spells that remove such effects.

#[cfg(feature = "retail-12-2-0")]
use crate::lua_api::methods::create_string_static;
#[cfg(feature = "retail-12-2-0")]
use crate::lua_bridge::FromStack;
#[cfg(feature = "retail-12-2-0")]
use rilua::vm::state::LuaState;
#[cfg(feature = "retail-12-2-0")]
use rilua::{LuaResult, Val};

const NONE: &str = "- NONE -";

/// `SpellDispelType.db2` of 12.2.0.71601. The id of a type is its place in the list.
const NAMES: [&str; 12] = [
    NONE,
    "Magic",
    "Curse",
    "Disease",
    "Poison",
    "Stealth",
    "Invisibility",
    "All(M+C+D+P)",
    "Special - npc only",
    "Enrage",
    "ZG Trinkets",
    "Bleed",
];

/// The id of a type by the name that an aura has for it.
pub(crate) fn id(name: &str) -> Option<usize> {
    NAMES.iter().position(|known| *known == name)
}

/// `C_Spell.GetSpellDispelType(spellIdentifier)`
#[cfg(feature = "retail-12-2-0")]
pub(super) fn get_spell_dispel_type(state: &mut LuaState) -> LuaResult<u32> {
    let spell =
        super::c_spell::read_catalogue_spell_identifier(state, "C_Spell.GetSpellDispelType")?;
    let kind = spell.and_then(spells::kind);
    state.push(kind.map_or(Val::Nil, |kind| Val::Num(f64::from(kind))));
    Ok(1)
}

/// `C_Spell.GetSpellDispelTypeInfo(dispelTypeID)`: the name in the language of the client and
/// the internal one, which are the same in English. INFERRED: an unknown type has no names.
#[cfg(feature = "retail-12-2-0")]
pub(super) fn get_spell_dispel_type_info(state: &mut LuaState) -> LuaResult<u32> {
    let id = i32::from_stack(state, 1)?;
    let name = usize::try_from(id)
        .ok()
        .and_then(|id| NAMES.get(id))
        .copied()
        .unwrap_or_default();
    for name in [name, if name == NONE { "" } else { name }] {
        let name = create_string_static(state, name);
        state.push(name);
    }
    Ok(2)
}

#[cfg(feature = "retail-12-2-0")]
mod spells {
    use std::collections::HashMap;
    use std::sync::LazyLock;

    /// Written by tools/gen_spell_dispel_types.py. A line has a type, a spell and the distances
    /// to the next spells.
    const PACKED: &str = include_str!("../../data/db2/xptr-12.2.0.71601/SpellDispelTypeSpells.txt");

    static KINDS: LazyLock<HashMap<u32, u8>> =
        LazyLock::new(|| PACKED.lines().filter_map(unpack).flatten().collect());

    fn unpack(line: &str) -> Option<impl Iterator<Item = (u32, u8)>> {
        let (kind, distances) = line.split_once(' ')?;
        let kind = kind.parse().ok()?;
        let distances = distances
            .split(' ')
            .filter_map(|step| step.parse::<u32>().ok());
        Some(distances.scan(0, move |spell, step| {
            *spell += step;
            Some((*spell, kind))
        }))
    }

    pub(super) fn kind(spell: u32) -> Option<u8> {
        KINDS.get(&spell).copied()
    }

    #[cfg(test)]
    mod tests {
        use super::{KINDS, kind};

        #[test]
        fn spells_have_the_dispel_type_of_the_client() {
            assert_eq!(KINDS.len(), 14_677);
            assert_eq!(kind(589), Some(1), "Shadow Word: Pain is magic");
            assert_eq!(kind(980), Some(2), "Agony is a curse");
            assert_eq!(kind(1943), Some(11), "Rupture bleeds");
            assert_eq!(kind(8042), None, "Earth Shock leaves nothing behind");
        }
    }
}
