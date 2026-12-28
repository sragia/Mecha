//! Misc unit globals that do not fit the core group-query bucket.

#[cfg(not(all(
    feature = "retail-12-0-5",
    any(feature = "profile-retail", feature = "client-ptr")
)))]
use crate::lua_api::globals::security::secret_values::mark_secret_value;
use crate::lua_api::methods::{borrow_state, create_string, create_string_static, create_table};
use crate::lua_api::state::SEEDED_LOCAL_CHARACTER_GUID;
use crate::lua_api::state_types::DEFAULT_REALM_NAME;
use crate::lua_bridge::FromStack;
use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult, Val};

const UNKNOWN_CREATURE_GUID: &str = "Creature-0000-00000000";

fn unit_name_for(state: &mut LuaState, unit: &str) -> String {
    let Ok(sim) = borrow_state(state) else {
        return "Unknown".to_string();
    };
    match super::unit_api::canonical_unit(&sim, unit) {
        "player" | "vehicle" => sim.player.name.clone(),
        "pet" => super::unit_api::pet_name(&sim),
        "npc" => sim.merchant_npc_name(),
        other => {
            if let Some(unit) = super::unit_api::unit_record(&sim, other) {
                unit.name.clone()
            } else if let Some(idx) = super::unit_api::active_group_member_index(&sim, other)
                .or_else(|| super::unit_api::parse_party_index(other))
            {
                sim.party_members
                    .get(idx)
                    .map(|member| member.name.clone())
                    .unwrap_or_else(|| "Unknown".to_string())
            } else {
                "Unknown".to_string()
            }
        }
    }
}

#[cfg(all(
    feature = "retail-12-0-5",
    any(feature = "profile-retail", feature = "client-ptr")
))]
pub(crate) fn unit_identity_is_secret(state: &mut LuaState, unit: &str) -> LuaResult<bool> {
    let sim = borrow_state(state)?;
    Ok(unit_identity_is_secret_in_state(&sim, unit))
}

#[cfg(not(all(
    feature = "retail-12-0-5",
    any(feature = "profile-retail", feature = "client-ptr")
)))]
pub(crate) fn unit_identity_is_secret(state: &mut LuaState, unit: &str) -> LuaResult<bool> {
    let sim = borrow_state(state)?;
    let unit = super::unit_api::resolve_mouseover(&sim, unit);
    // WM91: ordinary Forever party tokens bypass explicit identity secrecy.
    Ok(
        crate::client_profile::ACTIVE != crate::client_profile::ClientProfile::WowForever
            && crate::lua_api::globals::unit_api::parse_party_index(unit).is_some(),
    )
}

pub(crate) fn identity_output(state: &mut LuaState, text: &str, secret: bool) -> Val {
    #[cfg(all(
        feature = "retail-12-0-5",
        any(feature = "profile-retail", feature = "client-ptr")
    ))]
    if secret {
        return rilua::table_security::wrap_host_secret_string(state, text);
    }
    let value = create_string(state, text);
    #[cfg(not(all(
        feature = "retail-12-0-5",
        any(feature = "profile-retail", feature = "client-ptr")
    )))]
    if secret {
        mark_secret_value(state, value);
    }
    value
}

/// Unit identity lookups accept case-insensitive unit tokens (inferred native behavior).
pub(crate) fn read_unit_name_token(state: &LuaState) -> LuaResult<String> {
    let token = Option::<String>::from_stack(state, 1)?.unwrap_or_default();
    let token = normalize_unit_token(&token);
    let sim = borrow_state(state)?;
    Ok(super::unit_api::resolve_mouseover(&sim, &token).to_owned())
}

pub(crate) fn normalize_unit_token(unit: &str) -> std::borrow::Cow<'_, str> {
    if unit.bytes().any(|byte| byte.is_ascii_uppercase()) {
        unit.to_ascii_lowercase().into()
    } else {
        unit.into()
    }
}

fn unit_name_string(state: &mut LuaState) -> LuaResult<u32> {
    let unit = read_unit_name_token(state)?;
    let name = unit_name_for(state, &unit);
    let secret = unit_identity_is_secret(state, &unit)?;
    let name = identity_output(state, &name, secret);
    state.push(name);
    Ok(1)
}

fn get_unit_name(state: &mut LuaState) -> LuaResult<u32> {
    unit_name_string(state)
}

fn unit_pvp_name(state: &mut LuaState) -> LuaResult<u32> {
    let unit = read_unit_name_token(state)?;
    if super::unit_api::is_absent(&*borrow_state(state)?, &unit) {
        state.push(Val::Nil);
        return Ok(1);
    }
    let mut name = unit_name_for(state, &unit);
    if unit == "player" {
        let sim = borrow_state(state)?;
        if let Some(format) = sim.title_display_formats.get(&sim.current_title) {
            // INFERRED R88h261: ordinary display without separate PvP rank.
            name = format.replace("%s", &name);
        }
    }
    let secret = unit_identity_is_secret(state, &unit)?;
    let name = identity_output(state, &name, secret);
    state.push(name);
    Ok(1)
}

fn unit_full_name(state: &mut LuaState) -> LuaResult<u32> {
    let unit = Option::<String>::from_stack(state, 1)?.unwrap_or_default();
    let forever = crate::client_profile::ACTIVE == crate::client_profile::ClientProfile::WowForever;
    let unit = if forever {
        unit.to_ascii_lowercase()
    } else {
        unit
    };
    if super::group_queries::names_nobody(&*borrow_state(state)?, &unit) {
        state.push(Val::Nil);
        state.push(Val::Nil);
        return Ok(2);
    }
    let name = unit_name_for(state, &unit);
    let second = if unit == "player" {
        let sim = borrow_state(state)?;
        if forever {
            sim.player
                .surname
                .clone()
                .or_else(|| sim.player.realm_name.clone())
        } else {
            sim.player.realm_name.clone()
        }
    } else {
        None
    };
    let secret = unit_identity_is_secret(state, &unit)?;
    let name = identity_output(state, &name, secret);
    state.push(name);
    let second = match second.as_deref() {
        Some(value) => identity_output(state, value, secret),
        None if forever && unit == "player" => identity_output(state, "", secret),
        None if forever => unresolved_forever_non_player_full_name_second(),
        None => identity_output(state, DEFAULT_REALM_NAME, secret),
    };
    state.push(second);
    Ok(2)
}

// WM91 leaves the same-realm party payload UNKNOWN. Preserve the existing
// absence until native evidence establishes which resolver branch supplies it.
fn unresolved_forever_non_player_full_name_second() -> Val {
    Val::Nil
}

fn unit_class_base(state: &mut LuaState) -> LuaResult<u32> {
    let unit = Option::<String>::from_stack(state, 1)?.unwrap_or_default();
    if super::unit_api::is_absent(&*borrow_state(state)?, &unit) {
        return Ok(0);
    }
    let class_index = {
        let Ok(sim) = borrow_state(state) else {
            state.push(Val::Nil);
            return Ok(1);
        };
        match super::unit_api::canonical_unit(&sim, &unit) {
            "player" | "pet" | "vehicle" => sim.player.class_index,
            other => match super::unit_api::unit_record(&sim, other) {
                Some(unit) => unit.class_index,
                None => super::group_queries::visible_party_member(&sim, other).map_or_else(
                    || i32::from(super::unit_api::parse_party_index(other).is_some()),
                    |member| member.class_index,
                ),
            },
        }
    };
    let (_, class_file, _) = crate::lua_api::game_data::class_info_by_index(class_index);
    let class_file = create_string_static(state, class_file);
    state.push(class_file);
    #[cfg(feature = "retail-12-2-0")]
    {
        state.push(Val::Num(f64::from(class_index)));
        super::real::unit_secret_predicates::finish_identity_restricted(state, &[&unit], 2)
    }
    #[cfg(not(feature = "retail-12-2-0"))]
    super::real::unit_secret_predicates::finish_identity_restricted(state, &[&unit], 1)
}

fn unit_guid(state: &mut LuaState) -> LuaResult<u32> {
    #[cfg(feature = "retail-12-0-7")]
    let unit = crate::lua_api::unsupported_unit_inputs::authenticate_unit_arguments(state)?;
    #[cfg(not(feature = "retail-12-0-7"))]
    let unit = Option::<String>::from_stack(state, 1)?.unwrap_or_default();
    #[cfg(feature = "retail-12-0-7")]
    if crate::lua_api::unsupported_unit_inputs::is_unsupported(state, &unit)? {
        state.push(Val::Nil);
        return Ok(1);
    }
    let guid = {
        let Ok(sim) = borrow_state(state) else {
            return Ok(0);
        };
        existing_guid_for_unit(&sim, &unit)
    };
    #[cfg(all(
        feature = "retail-12-0-5",
        any(feature = "profile-retail", feature = "client-ptr")
    ))]
    let secret = unit_identity_is_secret(state, &unit)?;
    #[cfg(not(all(
        feature = "retail-12-0-5",
        any(feature = "profile-retail", feature = "client-ptr")
    )))]
    let secret = false;
    let result = guid
        .map(|guid| identity_output(state, &guid, secret))
        .unwrap_or(Val::Nil);
    state.push(result);
    Ok(1)
}

fn unit_creature_id(state: &mut LuaState) -> LuaResult<u32> {
    let unit = Option::<String>::from_stack(state, 1)?.unwrap_or_default();
    #[cfg(feature = "retail-12-0-5")]
    if unit_identity_is_secret(state, &unit)? {
        state.push(Val::Nil);
        return Ok(1);
    }
    let creature_id = {
        let Ok(sim) = borrow_state(state) else {
            return Ok(0);
        };
        crate::c_api::c_creature_info::creature_id_from_guid(&guid_for_unit(&sim, &unit))
    };
    match creature_id {
        Some(id) => state.push(Val::Num(id as f64)),
        None => state.push(Val::Nil),
    }
    Ok(1)
}

#[cfg(feature = "client-wowforever")]
fn unit_battle_pet_species_id(state: &mut LuaState) -> LuaResult<u32> {
    let unit = Option::<String>::from_stack(state, 1)?.unwrap_or_default();
    let species = battle_pet_species_for_unit(state, &unit)?;
    match species {
        Some(species_id) => state.push(Val::Num(f64::from(species_id))),
        None => state.push(Val::Nil),
    }
    Ok(1)
}

#[cfg(feature = "client-wowforever")]
fn battle_pet_species_for_unit(state: &LuaState, unit: &str) -> LuaResult<Option<u32>> {
    let sim = borrow_state(state)?;
    if unit == "pet" {
        return Ok(summoned_battle_pet_species(&sim));
    }
    let guid = existing_guid_for_unit(&sim, unit).unwrap_or_default();
    if guid.is_empty() {
        return Ok(None);
    }
    if sim.pet.summoned_battle_pet_guid.as_deref() == Some(guid.as_str()) {
        return Ok(summoned_battle_pet_species(&sim));
    }
    let creature_id = crate::c_api::c_creature_info::creature_id_from_guid(&guid);
    Ok(creature_id.and_then(forever_species_for_creature))
}

#[cfg(feature = "client-wowforever")]
fn summoned_battle_pet_species(sim: &crate::lua_api::state::SimState) -> Option<u32> {
    let guid = sim.pet.summoned_battle_pet_guid.as_deref()?;
    sim.world
        .pets
        .iter()
        .find(|pet| pet.pet_id == guid)
        .map(|pet| pet.species_id)
}

// Forever 70707 BattlePetSpecies.CreatureID join (CompanionSpeciesNames.tsv).
#[cfg(feature = "client-wowforever")]
fn forever_species_for_creature(creature_id: i32) -> Option<u32> {
    const ROWS: &str =
        include_str!("../../../data/db2/wowforever-1.60.1.70707/CompanionSpeciesNames.tsv");
    let creature_id = u32::try_from(creature_id).ok()?;
    ROWS.lines().skip(2).find_map(|row| {
        let mut fields = row.splitn(3, '\t');
        let species = fields.next()?.parse::<u32>().ok()?;
        let creature = fields.next()?.parse::<u32>().ok()?;
        (creature == creature_id).then_some(species)
    })
}

#[cfg(all(
    feature = "retail-12-0-5",
    any(feature = "profile-retail", feature = "client-ptr")
))]
pub(crate) fn unit_identity_is_secret_in_state(
    sim: &crate::lua_api::state::SimState,
    unit: &str,
) -> bool {
    super::real::instanced_identity::identity_is_secret(sim, unit)
}

pub(crate) fn existing_guid_for_unit(
    sim: &crate::lua_api::state::SimState,
    unit: &str,
) -> Option<String> {
    let unit = super::unit_api::resolve_mouseover(sim, unit);
    let resolved = if super::group_queries::unit_exists_in_state(sim, unit) {
        let guid = if let Some(base) = unit.strip_suffix("target") {
            super::unit_api::supplied_target_guid(sim, base)
                .cloned()
                .unwrap_or_else(|| guid_for_unit(sim, unit))
        } else {
            guid_for_unit(sim, unit)
        };
        (guid != UNKNOWN_CREATURE_GUID && !guid.is_empty()).then_some(guid)
    } else {
        None
    };

    resolved.or_else(|| {
        sim.unit_guid_overrides
            .get(unit)
            .filter(|guid| !guid.is_empty())
            .cloned()
    })
}

pub(crate) fn guid_for_unit(sim: &crate::lua_api::state::SimState, unit: &str) -> String {
    let unit = super::unit_api::canonical_unit(sim, unit);
    if let Some(opponent) = sim.arena_opponents.get(unit) {
        return opponent.guid.clone();
    }
    match unit {
        "player" => SEEDED_LOCAL_CHARACTER_GUID.to_string(),
        "npc" => sim
            .active_merchant_npc()
            .map(|npc| format!("Creature-0-0-0-0-{}-0000000001", npc.creature_id))
            .unwrap_or_else(|| UNKNOWN_CREATURE_GUID.to_string()),
        other => (super::unit_api::unit_record(sim, other).map(|unit| unit.guid.clone()))
            .or_else(|| {
                super::unit_api::active_group_member_index(sim, other).map(party_guid_for_index)
            })
            .or_else(|| party_guid_for_unit(other))
            .unwrap_or_else(|| UNKNOWN_CREATURE_GUID.to_string()),
    }
}

pub(crate) fn party_guid_for_index(index: usize) -> String {
    format!("Player-0000-000000{:02}", index + 2)
}

fn party_guid_for_unit(unit: &str) -> Option<String> {
    crate::lua_api::globals::unit_api::parse_party_index(unit).map(party_guid_for_index)
}

fn target_or_focus_token_from_guid(
    sim: &crate::lua_api::state::SimState,
    guid: &str,
) -> Option<&'static str> {
    if sim
        .current_target
        .as_ref()
        .is_some_and(|target| target.guid == guid)
    {
        return Some("target");
    }
    if sim
        .current_focus
        .as_ref()
        .is_some_and(|target| target.guid == guid)
    {
        return Some("focus");
    }
    None
}

fn party_token_from_guid(sim: &crate::lua_api::state::SimState, guid: &str) -> Option<String> {
    if !sim.party_group_active {
        return None;
    }
    #[cfg(all(
        feature = "retail-12-0-5",
        any(feature = "profile-retail", feature = "client-ptr")
    ))]
    if sim.identity_secret_guids.contains(guid) {
        return None;
    }
    sim.party_members.iter().enumerate().find_map(|(idx, _)| {
        let party_guid = format!("Player-0000-000000{:02}", idx + 2);
        (party_guid == guid).then(|| super::unit_api::member_unit_token(sim, idx))
    })
}

pub(crate) fn unit_token_for_guid(
    sim: &crate::lua_api::state::SimState,
    guid: &str,
) -> Option<String> {
    if guid == SEEDED_LOCAL_CHARACTER_GUID {
        return Some("player".to_string());
    }
    // INFERRED: which token is answered for a unit with several of them.
    target_or_focus_token_from_guid(sim, guid)
        .map(str::to_string)
        .or_else(|| party_token_from_guid(sim, guid))
        .or_else(|| sim.world_units.tokens_of(guid).next())
}

fn unit_token_from_guid(state: &mut LuaState) -> LuaResult<u32> {
    let guid = Option::<String>::from_stack(state, 1)?.unwrap_or_default();
    let token = {
        let Ok(sim) = borrow_state(state) else {
            state.push(Val::Nil);
            return Ok(1);
        };
        unit_token_for_guid(&sim, &guid)
    };
    match token {
        Some(token) => {
            let token = create_string(state, &token);
            state.push(token);
        }
        None => state.push(Val::Nil),
    }
    Ok(1)
}

fn unit_creature_family(state: &mut LuaState) -> LuaResult<u32> {
    let _ = Option::<String>::from_stack(state, 1)?;
    state.push(Val::Nil);
    Ok(1)
}

pub(crate) fn unit_is_player_controlled(sim: &crate::lua_api::state::SimState, unit: &str) -> bool {
    match super::unit_api::canonical_unit(sim, unit) {
        "player" | "pet" | "vehicle" => true,
        other => {
            super::unit_api::unit_record(sim, other).is_some_and(|unit| unit.is_player)
                || super::unit_api::parse_party_index(other).is_some()
                || super::unit_api::active_group_member_index(sim, other).is_some()
        }
    }
}

fn unit_is_boss_mob(state: &mut LuaState) -> LuaResult<u32> {
    let unit = Option::<String>::from_stack(state, 1)?.unwrap_or_default();
    let is_boss = super::unit_api::world_unit(&*borrow_state(state)?, &unit)
        .is_some_and(crate::lua_api::world_units::WorldUnit::is_boss);
    state.push(Val::Bool(is_boss));
    Ok(1)
}

#[cfg(feature = "retail-12-2-0")]
fn get_num_boss_tokens(state: &mut LuaState) -> LuaResult<u32> {
    state.push(Val::Num(f64::from(
        crate::lua_api::world_units::BOSS_TOKENS,
    )));
    Ok(1)
}

fn unit_player_controlled(state: &mut LuaState) -> LuaResult<u32> {
    let unit = Option::<String>::from_stack(state, 1)?.unwrap_or_default();
    let controlled = unit_is_player_controlled(&*borrow_state(state)?, &unit);
    state.push(Val::Bool(controlled));
    Ok(1)
}

fn unit_is_afk(state: &mut LuaState) -> LuaResult<u32> {
    let unit = Option::<String>::from_stack(state, 1)?;
    let sim = borrow_state(state)?;
    let local = unit.is_some_and(|unit| is_local_player_unit(&sim, &unit));
    let afk = local && sim.player.afk_message.is_some();
    drop(sim);
    state.push(Val::Bool(afk));
    Ok(1)
}

fn unit_is_dnd(state: &mut LuaState) -> LuaResult<u32> {
    let unit = Option::<String>::from_stack(state, 1)?;
    let sim = borrow_state(state)?;
    let local = unit.is_some_and(|unit| is_local_player_unit(&sim, &unit));
    let dnd = local && sim.player.dnd_message.is_some();
    drop(sim);
    state.push(Val::Bool(dnd));
    Ok(1)
}

pub(crate) fn is_local_player_unit(sim: &crate::lua_api::state::SimState, unit: &str) -> bool {
    let unit = unit.to_ascii_lowercase();
    existing_guid_for_unit(sim, &unit).as_deref() == Some(SEEDED_LOCAL_CHARACTER_GUID)
}

fn comparison_unit_token(state: &LuaState, index: i32) -> LuaResult<Option<String>> {
    #[cfg(feature = "retail-12-0-5")]
    {
        let input = crate::lua_bridge::stack_val(state, index);
        if rilua::table_security::is_secret_value(state, input) {
            // VM-owned wrappers only; unwrap_secret enforces an untainted caller.
            let payload = rilua::table_security::unwrap_secret(state, input)?;
            let Val::Str(reference) = payload else {
                return Err(rilua::runtime_error(
                    "UnitIsUnit requires a secret string token",
                ));
            };
            let bytes = state.gc.string_arena.get(reference).ok_or_else(|| {
                rilua::runtime_error(format!("string at argument {index} has been collected"))
            })?;
            let token = std::str::from_utf8(bytes.data()).map_err(|_| {
                rilua::runtime_error(format!("string at argument {index} is not valid UTF-8"))
            })?;
            return Ok(Some(token.to_owned()));
        }
    }
    Option::<String>::from_stack(state, index)
}

fn unit_is_unit(state: &mut LuaState) -> LuaResult<u32> {
    let lhs = comparison_unit_token(state, 1)?;
    let rhs = comparison_unit_token(state, 2)?;
    #[cfg(feature = "retail-12-0-5")]
    if !crate::c_api::unit_comparison::permitted(lhs.as_deref(), rhs.as_deref()) {
        return Ok(0);
    }
    let lhs = lhs.unwrap_or_default();
    let rhs = rhs.unwrap_or_default();
    let same_unit = {
        let sim = borrow_state(state)?;
        match (
            existing_guid_for_unit(&sim, &lhs),
            existing_guid_for_unit(&sim, &rhs),
        ) {
            (Some(lhs), Some(rhs)) => lhs == rhs,
            _ => false,
        }
    };
    state.push(Val::Bool(same_unit));
    Ok(1)
}

fn unit_affecting_combat(state: &mut LuaState) -> LuaResult<u32> {
    let unit = Option::<String>::from_stack(state, 1)?.unwrap_or_default();
    let in_combat = {
        let sim = borrow_state(state)?;
        sim.player.in_combat
            && match super::unit_api::canonical_unit(&sim, &unit) {
                "player" | "pet" | "vehicle" => true,
                // INFERRED: a raid fights together with the player.
                other => match super::group_queries::visible_party_member(&sim, other) {
                    Some(member) => {
                        super::unit_api::is_raid_group(&sim)
                            && member.connected
                            && member.dead_since.is_none()
                    }
                    None => (super::unit_api::world_unit(&sim, other))
                        .is_some_and(|unit| unit.target().is_some()),
                },
            }
    };
    state.push(Val::Bool(in_combat));
    Ok(1)
}

#[cfg(feature = "player-combat-query")]
fn player_is_in_combat(state: &mut LuaState) -> LuaResult<u32> {
    let in_combat = borrow_state(state)?.player.in_combat;
    state.push(Val::Bool(in_combat));
    Ok(1)
}

fn unit_is_feign_death(state: &mut LuaState) -> LuaResult<u32> {
    let unit = Option::<String>::from_stack(state, 1)?.unwrap_or_default();
    let feigning = unit == "player"
        && borrow_state(state)?
            .world
            .mirror_timers
            .iter()
            .any(|timer| timer.name.eq_ignore_ascii_case("FEIGNDEATH"));
    state.push(Val::Bool(feigning));
    Ok(1)
}

fn get_corruption(state: &mut LuaState) -> LuaResult<u32> {
    state.push(Val::Num(0.0));
    Ok(1)
}

fn get_corruption_resistance(state: &mut LuaState) -> LuaResult<u32> {
    state.push(Val::Num(0.0));
    Ok(1)
}

fn get_negative_corruption_effect_info(state: &mut LuaState) -> LuaResult<u32> {
    let effects = create_table(state);
    state.push(effects);
    Ok(1)
}

/// The highest `arenaN` that counts. INFERRED: the others keep their tokens when an opponent leaves,
/// and both counts are there to go through the tokens, so a gap does not make them smaller.
fn arena_size(
    sim: &crate::lua_api::state::SimState,
    counts: impl Fn(&crate::c_api::c_pvp::ArenaOpponent) -> bool,
) -> u32 {
    (1..=crate::lua_api::world_units::ARENA_TOKENS)
        .rev()
        .find(|number| (sim.arena_opponents.get(&format!("arena{number}"))).is_some_and(&counts))
        .unwrap_or_default()
}

fn get_num_arena_opponents(state: &mut LuaState) -> LuaResult<u32> {
    let count = arena_size(&*borrow_state(state)?, |_| true);
    state.push(Val::Num(f64::from(count)));
    Ok(1)
}

fn get_num_arena_opponent_specs(state: &mut LuaState) -> LuaResult<u32> {
    let count = arena_size(&*borrow_state(state)?, |opponent| opponent.spec_id != 0);
    state.push(Val::Num(f64::from(count)));
    Ok(1)
}

/// 0 for an opponent whose spec is not known yet or who left. INFERRED: nothing for a slot behind
/// the last opponent, because oUF shows its arena frames for any value and they stay hidden in the
/// client.
fn get_arena_opponent_spec(state: &mut LuaState) -> LuaResult<u32> {
    let index = i32::from_stack(state, 1)?;
    let spec_id = {
        let sim = borrow_state(state)?;
        match sim.arena_opponents.get(&format!("arena{index}")) {
            Some(opponent) => opponent.spec_id,
            None if (1..=arena_size(&sim, |_| true) as i32).contains(&index) => 0,
            None => return Ok(0),
        }
    };
    state.push(Val::Num(f64::from(spec_id)));
    Ok(1)
}

pub fn register_all(lua: &mut rilua::Lua) -> crate::Result<()> {
    LuaApiMut::register_function(lua, "GetNumArenaOpponents", get_num_arena_opponents)?;
    LuaApiMut::register_function(
        lua,
        "GetNumArenaOpponentSpecs",
        get_num_arena_opponent_specs,
    )?;
    LuaApiMut::register_function(lua, "GetArenaOpponentSpec", get_arena_opponent_spec)?;
    LuaApiMut::register_function(lua, "GetUnitName", get_unit_name)?;
    LuaApiMut::register_function(lua, "UnitPVPName", unit_pvp_name)?;
    LuaApiMut::register_function(lua, "UnitFullName", unit_full_name)?;
    LuaApiMut::register_function(lua, "UnitClassBase", unit_class_base)?;
    LuaApiMut::register_function(lua, "UnitGUID", unit_guid)?;
    LuaApiMut::register_function(lua, "UnitCreatureID", unit_creature_id)?;
    #[cfg(feature = "client-wowforever")]
    LuaApiMut::register_function(lua, "UnitBattlePetSpeciesID", unit_battle_pet_species_id)?;
    LuaApiMut::register_function(lua, "UnitTokenFromGUID", unit_token_from_guid)?;
    LuaApiMut::register_function(lua, "UnitCreatureFamily", unit_creature_family)?;
    LuaApiMut::register_function(lua, "UnitPlayerControlled", unit_player_controlled)?;
    LuaApiMut::register_function(lua, "UnitIsAFK", unit_is_afk)?;
    LuaApiMut::register_function(lua, "UnitIsDND", unit_is_dnd)?;
    LuaApiMut::register_function(lua, "UnitIsBossMob", unit_is_boss_mob)?;
    #[cfg(feature = "retail-12-2-0")]
    LuaApiMut::register_function(lua, "GetNumBossTokens", get_num_boss_tokens)?;
    LuaApiMut::register_function(lua, "UnitIsUnit", unit_is_unit)?;
    super::real::unit_threat::register_api(lua)?;
    LuaApiMut::register_function(lua, "UnitAffectingCombat", unit_affecting_combat)?;
    #[cfg(feature = "player-combat-query")]
    LuaApiMut::register_function(lua, "PlayerIsInCombat", player_is_in_combat)?;
    LuaApiMut::register_function(lua, "UnitIsFeignDeath", unit_is_feign_death)?;
    LuaApiMut::register_function(lua, "GetCorruption", get_corruption)?;
    LuaApiMut::register_function(lua, "GetCorruptionResistance", get_corruption_resistance)?;
    LuaApiMut::register_function(
        lua,
        "GetNegativeCorruptionEffectInfo",
        get_negative_corruption_effect_info,
    )?;
    Ok(())
}
