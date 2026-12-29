//! The record of a spell. See `docs/specs/client-spell-table.md`.

/// Values of the client. A spell without a value has an empty text or 0.
#[derive(Debug, Clone, Copy)]
pub struct SpellInfo {
    pub name: &'static str,
    pub subtext: &'static str,
    /// 0: the spell has no icon.
    pub icon_file_data_id: u32,
    pub school_mask: u32,
    /// The first target of the first effect: 1 is the caster, 6 an enemy, 21 an ally, 25 any unit.
    pub implicit_target: u8,
}

/// The spell of the Forever cache that the host supplies, else the row of the client table.
/// `None`: the client does not have the spell.
pub fn get_spell(id: u32) -> Option<SpellInfo> {
    supplied_spell(id).copied().or_else(|| client_spell(id))
}

fn supplied_spell(id: u32) -> Option<&'static SpellInfo> {
    if crate::client_profile::ACTIVE != crate::client_profile::ClientProfile::WowForever {
        return None;
    }
    crate::forever_spell_runtime::spell(id)
}

fn client_spell(id: u32) -> Option<SpellInfo> {
    // The client's own catalogue of 12.2; the table has only a part of its spells.
    #[cfg(feature = "retail-12-2-0")]
    if let Some(spell) = sim_data::client_catalog::spell(id) {
        return Some(SpellInfo {
            name: spell.name,
            subtext: spell.subtext,
            icon_file_data_id: spell.icon_file_data_id,
            school_mask: spell.school_mask,
            implicit_target: spell.implicit_target,
        });
    }
    let row = sim_data_profile::spell_table::client_table().row(id)?;
    Some(SpellInfo {
        name: row.name,
        subtext: row.subtext,
        icon_file_data_id: row.icon,
        school_mask: row.school_mask.into(),
        implicit_target: row.implicit_target,
    })
}
