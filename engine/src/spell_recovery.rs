//! Cooldowns of spells, in milliseconds, from the tables of each client
//! (`tools/gen_spell_recovery.py`). Anniversary uses the tables of Era.
//! See `docs/specs/spell-recovery.md`.

use crate::client_profile::{ACTIVE, ClientProfile};
use crate::lua_api::SimState;

// 12.2 reads its own class rows and takes only the row type from here.
#[cfg_attr(feature = "retail-12-2-0", expect(dead_code))]
mod table;

#[cfg(not(feature = "retail-12-2-0"))]
use table::{row, rows};

/// The spells of the classes of 12.2. `catalog_times` knows those of all other spells.
#[cfg(feature = "retail-12-2-0")]
use class_rows::{row, rows};

#[cfg(feature = "retail-12-2-0")]
mod class_rows {
    use super::table::RecoveryRow;

    /// (spell, own time, category, category time, global cooldown or -1, hasted,
    /// (charge category, maximum charges, recovery of one charge))
    type ClassRow = (u32, u32, u32, u32, i32, bool, (u32, u32, u32));

    static ROWS: &[ClassRow] = include!("../data/spell_recovery/retail_12_2.rs");

    fn values(row: &ClassRow) -> RecoveryRow {
        let &(_, own_ms, category, category_ms, global, is_hasted, charges) = row;
        let (charge_category, max_charges, charge_ms) = charges;
        RecoveryRow {
            own_ms,
            category,
            category_ms,
            global_ms: u32::try_from(global).ok(),
            is_hasted,
            charge_category,
            max_charges,
            charge_ms,
        }
    }

    pub(super) fn row(spell_id: u32) -> Option<RecoveryRow> {
        let found = ROWS.binary_search_by_key(&spell_id, |row| row.0);
        found.ok().map(|index| values(&ROWS[index]))
    }

    /// By ascending ID.
    pub(super) fn rows() -> impl Iterator<Item = (u32, RecoveryRow)> {
        ROWS.iter().map(|row| (row.0, values(row)))
    }
}

/// The cooldown and the global cooldown of a spell without a row, from the complete spell catalog
/// of 12.2, which does not name the categories.
#[cfg(feature = "retail-12-2-0")]
fn catalog_times(spell_id: u32) -> Option<(u32, u32)> {
    let times = sim_data::client_catalog::spell_times(spell_id)?;
    Some((times.cooldown_ms, times.global_cooldown_ms))
}

#[cfg(not(feature = "retail-12-2-0"))]
fn catalog_times(_spell_id: u32) -> Option<(u32, u32)> {
    None
}

/// The global cooldown that a cast starts, or nothing if the spell does not wait for it. A spell
/// can wait for the global cooldown and start none (0).
///
/// The start recovery category decides: VERIFIED for the queries on Wrath, Retail, Mists and
/// Forever (clean room answer 147, item 1). INFERRED on the other clients.
pub fn global_cooldown_ms(spell_id: u32) -> Option<u32> {
    match row(spell_id) {
        Some(row) => row.global_ms,
        None => {
            catalog_times(spell_id).and_then(|(_, global)| (global > 0).then_some(global))
        }
    }
}

/// The category of the spell and its start recovery category; 0 without one.
///
/// The tables hold only the start recovery category of the global cooldown.
pub fn cooldown_categories(spell_id: u32) -> (u32, u32) {
    const GLOBAL_RECOVERY_CATEGORY: u32 = 133;
    let category = row(spell_id).map_or(0, |row| row.category);
    let waits_for_global = global_cooldown_ms(spell_id).is_some();
    (
        category,
        if waits_for_global {
            GLOBAL_RECOVERY_CATEGORY
        } else {
            0
        },
    )
}

/// The time above which haste changes the global cooldown, and the limits of the result.
/// VERIFIED on Retail, Mists and Forever (clean room answer 147, item 2); INFERRED on PTR.
fn haste_limits() -> Option<(f64, f64, f64)> {
    match ACTIVE {
        ClientProfile::Retail | ClientProfile::Ptr => Some((750.0, 750.0, 2000.0)),
        ClientProfile::Mists | ClientProfile::WowForever => Some((1000.0, 1000.0, 1500.0)),
        _ => None,
    }
}

/// `global_cooldown_ms` with the spell haste of the player, in percent.
pub fn hasted_global_cooldown_ms(spell_id: u32, haste_pct: f64) -> Option<f64> {
    let base = f64::from(global_cooldown_ms(spell_id)?);
    let is_hasted = row(spell_id).is_some_and(|row| row.is_hasted);
    Some(match haste_limits() {
        Some((threshold, min, max)) if is_hasted && base > threshold => {
            (base / (1.0 + haste_pct / 100.0)).clamp(min, max)
        }
        _ => base,
    })
}

/// The charges of a spell. The spells of one category share them.
pub struct ChargeRecovery {
    pub category: u32,
    pub max_charges: u32,
    /// The recovery of one charge.
    pub seconds: f64,
}

pub fn charge_recovery(spell_id: u32) -> Option<ChargeRecovery> {
    let row = row(spell_id)?;
    (row.max_charges > 0).then(|| ChargeRecovery {
        category: row.charge_category,
        max_charges: row.max_charges,
        seconds: f64::from(row.charge_ms) / 1000.0,
    })
}

/// The charges of the spell for the character of the player, whose talents can add charges and
/// shorten their recovery.
#[cfg(feature = "retail-12-1-5")]
pub(crate) fn charges_of(sim: &SimState, spell_id: u32) -> Option<ChargeRecovery> {
    use crate::c_api::character_spells;
    let Some((max_charges, seconds)) = character_spells::of(sim).charges(spell_id) else {
        return charge_recovery(spell_id);
    };
    Some(ChargeRecovery {
        category: character_spells::charge_category(spell_id),
        max_charges,
        seconds,
    })
}

#[cfg(not(feature = "retail-12-1-5"))]
pub(crate) fn charges_of(_sim: &SimState, spell_id: u32) -> Option<ChargeRecovery> {
    charge_recovery(spell_id)
}

/// The spells that share the charges of the spell, with the spell itself.
pub fn charge_category_spells(spell_id: u32) -> impl Iterator<Item = u32> {
    let category = charge_recovery(spell_id).map(|charges| charges.category);
    category.into_iter().flat_map(|category| {
        rows()
            .filter(move |(_, row)| row.charge_category == category)
            .map(|(spell, _)| spell)
    })
}

/// The values of `GetSpellBaseCooldown`: the greater of the own time and the category time, also
/// without a category (VERIFIED, clean room answer 147, item 3), then the global cooldown.
pub fn base_cooldown_ms(spell_id: u32) -> (u32, u32) {
    let of_row = row(spell_id).map(|row| {
        (
            row.own_ms.max(row.category_ms),
            row.global_ms.unwrap_or(0),
        )
    });
    of_row.or_else(|| catalog_times(spell_id)).unwrap_or((0, 0))
}

/// The cooldown of the spell alone; 0 without one.
pub fn own_cooldown_ms(spell_id: u32) -> u32 {
    match row(spell_id) {
        Some(row) => row.own_ms,
        None => catalog_times(spell_id).map_or(0, |(cooldown, _)| cooldown),
    }
}

/// The category of the spell and the cooldown that a cast starts for it; 0 without one.
///
/// A time without a category has no effect (INFERRED in clean room answer 147, item 3).
pub fn category_cooldown_ms(spell_id: u32) -> (u32, u32) {
    row(spell_id).map_or((0, 0), |row| (row.category, row.category_ms))
}

/// The spells that share the cooldown of the category.
pub fn category_spells(category: u32) -> impl Iterator<Item = u32> {
    rows()
        .filter(move |(_, row)| category != 0 && row.category == category)
        .map(|(spell, _)| spell)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_global_cooldown_follows_the_category() {
        assert_eq!(global_cooldown_ms(642), Some(1500), "Divine Shield");
        let shield_of_the_righteous = match ACTIVE {
            ClientProfile::Retail | ClientProfile::Ptr | ClientProfile::Mists => None,
            // The ID is Shield of Righteousness.
            ClientProfile::Wrath => Some(1500),
            _ => return,
        };
        assert_eq!(global_cooldown_ms(53600), shield_of_the_righteous);
    }

    #[test]
    fn haste_shortens_the_global_cooldown_to_a_minimum() {
        let (hasted, fastest) = match ACTIVE {
            ClientProfile::Retail | ClientProfile::Ptr => (1250.0, 750.0),
            ClientProfile::Mists | ClientProfile::WowForever => (1250.0, 1000.0),
            _ => (1500.0, 1500.0),
        };
        let flash_of_light = |haste| hasted_global_cooldown_ms(19750, haste);
        assert_eq!(flash_of_light(0.0), Some(1500.0));
        assert_eq!(flash_of_light(20.0), Some(hasted));
        assert_eq!(flash_of_light(200.0), Some(fastest));
    }

    /// Crusader Strike.
    #[cfg(any(feature = "client-retail", feature = "client-ptr"))]
    #[test]
    fn haste_does_not_change_the_global_cooldown_of_an_ability() {
        assert_eq!(hasted_global_cooldown_ms(35395, 100.0), Some(1500.0));
    }

    #[cfg(any(feature = "client-retail", feature = "client-ptr"))]
    #[test]
    fn charges_come_from_the_client_table() {
        let read = |spell| charge_recovery(spell).map(|row| (row.max_charges, row.seconds));
        assert_eq!(read(275779), Some((1, 11.0)), "Judgment");
        assert_eq!(read(35395), Some((2, 6.0)), "Crusader Strike");
        assert_eq!(read(642), None, "Divine Shield");
    }

    #[test]
    fn divine_shield_has_a_cooldown_of_five_minutes() {
        assert_eq!(base_cooldown_ms(642), (300_000, 1500));
        let (_, shared) = category_cooldown_ms(642);
        assert_eq!(own_cooldown_ms(642).max(shared), 300_000);
    }

    #[cfg(any(
        feature = "client-era",
        feature = "client-anniversary",
        feature = "client-wrath",
        feature = "client-mists"
    ))]
    #[test]
    fn earth_shock_and_flame_shock_share_a_cooldown() {
        let (category, millis) = category_cooldown_ms(8042);
        assert_eq!(millis, 6000);
        assert!(
            category_spells(category).any(|spell| spell == 8050),
            "Flame Shock"
        );
    }
}
