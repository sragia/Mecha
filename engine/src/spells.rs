//! Profile-aware spell lookup.
pub use sim_data::spells::{SPELL_DB, SpellInfo};

pub fn get_spell(id: u32) -> Option<&'static SpellInfo> {
    #[cfg(any(
        feature = "client-wrath",
        feature = "client-era",
        feature = "client-anniversary"
    ))]
    if let Some(spell) = crate::c_api::classic_class_trainer::spell_info(id) {
        return Some(spell);
    }
    // Class and talent spells that are newer than the shared catalog.
    #[cfg(feature = "retail-12-2-0")]
    if let Some(spell) = sim_data::class_spells::SPELLS
        .get(&id)
        .or_else(|| sim_data::trait_rules::SPELLS.get(&id))
    {
        return Some(spell);
    }
    #[cfg(feature = "client-wowforever")]
    if let Some(spell) = crate::forever_starter_spells::spell(id) {
        return Some(spell);
    }
    #[cfg(feature = "client-wowforever")]
    if let Some(spell) = crate::c_api::forever_talents::spell_catalog::SPELLS.get(&id) {
        return Some(spell);
    }
    #[cfg(feature = "client-wrath")]
    if let Some(spell) = crate::lua_api::globals::real::wrath_spellbook::catalog::spell(id) {
        return Some(&spell.info);
    }
    if crate::client_profile::ACTIVE == crate::client_profile::ClientProfile::WowForever {
        if let Some(spell) = crate::forever_spell_runtime::spell(id) {
            return Some(spell);
        }
    }
    sim_data::spells::get_spell(id)
}
