//! Profile-aware spell power lookup.
pub use sim_data::spell_power::SpellPowerCost;

pub fn get_spell_power(id: u32) -> Option<&'static [SpellPowerCost]> {
    if crate::client_profile::ACTIVE == crate::client_profile::ClientProfile::WowForever {
        if let Some(costs) = crate::forever_spell_runtime::power(id) {
            return Some(costs);
        }
    }
    // The client's own table; the shared catalog has only a part of an older one.
    #[cfg(feature = "retail-12-2-0")]
    if crate::spells::get_spell(id).is_some() {
        let spell = sim_data::client_spell_texts::get(id)?;
        return (!spell.costs.is_empty()).then_some(&*spell.costs);
    }
    sim_data::spell_power::get_spell_power(id)
}

/// The row of a power type in the client's table PowerType.
#[cfg(feature = "client-retail")]
fn power_base(power_type: i8) -> Option<&'static sim_data::class_spells::PowerBase> {
    let kind = u8::try_from(power_type).ok()?;
    let mut rows = sim_data::class_spells::POWERS.iter();
    rows.find(|row| row.power == kind)
}

/// Token of a power type, such as "ENERGY".
pub fn power_type_name(power_type: i8) -> &'static str {
    #[cfg(feature = "client-retail")]
    if let Some(row) = power_base(power_type) {
        return row.token;
    }
    sim_data::spell_power::power_type_name(power_type)
}

/// The client counts some powers in fractions of what the interface shows: 10 for a soul shard.
#[cfg(feature = "client-retail")]
pub(crate) fn units_per_point(power_type: i8) -> i32 {
    power_base(power_type).map_or(1, |row| row.divisor)
}

/// Not modelled for the older clients.
#[cfg(not(feature = "client-retail"))]
pub(crate) fn units_per_point(_: i8) -> i32 {
    1
}
