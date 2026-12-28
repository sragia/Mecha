//! Private helpers shared between party/target admin setters in
//! `admin.rs`. Split out of `admin.rs` to keep that file under the
//! 750-line cap without disturbing the public `A_Admin.*` surface.

use crate::lua_api::game_data::{PartyMember, ROT_DAMAGE_LEVELS};
use crate::lua_api::methods::borrow_state_mut;
use crate::lua_api::state::SimState;
use crate::lua_api::world_units;
use crate::lua_bridge::FromStack;
use rilua::vm::state::LuaState;
use rilua::{LuaResult, runtime_error};
use sim_input::TargetInfo;

/// Build a `TargetInfo` with default stats from admin-supplied unit
/// parameters. GUIDs are counted, so repeated admin calls produce
/// distinguishable GUIDs without requiring the caller to supply one,
/// and a run of the same steps produces the same ones.
pub(super) fn make_target_info(
    unit_id: &str,
    name: &str,
    level: i32,
    class_index: i32,
    is_enemy: bool,
    guid_number: u32,
) -> TargetInfo {
    let guid = if is_enemy {
        format!("Creature-0-0-0-0-0-{guid_number}")
    } else {
        format!("Player-0000-{guid_number:08}")
    };
    TargetInfo {
        unit_id: unit_id.to_string(),
        name: name.to_string(),
        class_index,
        level,
        health: 100_000,
        health_max: 100_000,
        power: 50_000,
        power_max: 100_000,
        power_type: 0,
        power_type_name: "MANA".to_string(),
        is_player: !is_enemy,
        is_enemy,
        guid,
        classification: "normal".to_string(),
        creature_type: "Humanoid".to_string(),
        reaction: if is_enemy { 2 } else { 5 },
        has_vehicle_ui: false,
        interaction: Default::default(),
    }
}

pub(super) fn next_unit_guid(sim: &mut SimState) -> u32 {
    sim.made_unit_guids += 1;
    sim.made_unit_guids
}

/// Build a default `PartyMember` for padding when admin grows the
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
/// party beyond the seeded roster.
pub(super) fn default_party_member(level: i32) -> PartyMember {
=======
/// party beyond the seeded roster. `slot` is the one-based party slot; it
/// gives each member its own name, because group code keys members by name
/// (Wrath `FrameXML/SecureTemplates.lua:938-939`).
fn default_party_member(slot: usize) -> PartyMember {
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    PartyMember {
        raid_subgroup: None,
        map_position: None,
        faction_group: None,
        #[cfg(feature = "retail-12-1-5")]
        pvp: None,
        name: format!("Member{slot}"),
        name_cached: true,
        connected: true,
        race_index: None,
        class_index: 1,
        level,
        health: 100_000,
        health_max: 100_000,
        power: 0,
        power_max: 100,
        power_type: 1,
        power_type_name: "RAGE".to_string(),
        is_leader: false,
        dead_since: None,
        buffs: vec![],
        debuffs: vec![],
    }
}

// ── Targeting ────────────────────────────────────────────────────────────────

pub(super) fn set_target(state: &mut LuaState) -> LuaResult<u32> {
    set_selected_unit(state, "target", |st, unit| {
        super::targeting_verbs::replace_target(st, Some(unit));
    })?;
    super::state_backed_queries::dispatch_event_now(state, "PLAYER_TARGET_CHANGED", &[])?;
    world_units::refresh(state)?;
    Ok(0)
}

pub(super) fn clear_target(state: &mut LuaState) -> LuaResult<u32> {
    super::targeting_verbs::replace_target(&mut *borrow_state_mut(state)?, None);
    super::state_backed_queries::dispatch_event_now(state, "PLAYER_TARGET_CHANGED", &[])?;
    world_units::refresh(state)?;
    Ok(0)
}

pub(super) fn set_focus(state: &mut LuaState) -> LuaResult<u32> {
    set_selected_unit(state, "focus", |st, unit| {
        st.current_focus = Some(unit);
    })?;
    super::state_backed_queries::dispatch_event_now(state, "PLAYER_FOCUS_CHANGED", &[])?;
    Ok(0)
}

fn set_selected_unit(
    state: &mut LuaState,
    unit_id: &'static str,
    assign_unit: impl FnOnce(&mut SimState, TargetInfo),
) -> LuaResult<u32> {
    let name = String::from_stack(state, 1)?;
    let level = i32::from_stack(state, 2)?;
    let class_index = i32::from_stack(state, 3)?;
    let is_enemy = bool::from_stack(state, 4)?;
    let mut st = borrow_state_mut(state)?;
    let guid_number = next_unit_guid(&mut st);
    let unit = make_target_info(unit_id, &name, level, class_index, is_enemy, guid_number);
    assign_unit(&mut st, unit);
    Ok(0)
}

pub(super) fn clear_focus(state: &mut LuaState) -> LuaResult<u32> {
    borrow_state_mut(state)?.current_focus = None;
    super::state_backed_queries::dispatch_event_now(state, "PLAYER_FOCUS_CHANGED", &[])?;
    Ok(0)
}

pub(super) fn set_target_interactable(state: &mut LuaState) -> LuaResult<u32> {
    let interactable = bool::from_stack(state, 1)?;
    update_selected(state, target, |unit| {
        unit.interaction.interactable = interactable
    })?;
    Ok(0)
}

type Selected = fn(&SimState) -> Option<&TargetInfo>;

fn target(sim: &SimState) -> Option<&TargetInfo> {
    sim.current_target.as_ref()
}

fn focus(sim: &SimState) -> Option<&TargetInfo> {
    sim.current_focus.as_ref()
}

/// Change the selected unit and every other copy of it. Returns how it was before.
fn update_selected(
    state: &mut LuaState,
    selected: Selected,
    change: impl Fn(&mut TargetInfo),
) -> LuaResult<Option<TargetInfo>> {
    let mut sim = borrow_state_mut(state)?;
    let before = selected(&sim).cloned();
    if let Some(unit) = &before {
        world_units::update_unit(&mut sim, &unit.guid, change);
    }
    Ok(before)
}

pub(super) fn set_target_power(state: &mut LuaState) -> LuaResult<u32> {
    set_selected_unit_power(state, "target", target)
}

pub(super) fn set_focus_power(state: &mut LuaState) -> LuaResult<u32> {
    set_selected_unit_power(state, "focus", focus)
}

fn set_selected_unit_power(
    state: &mut LuaState,
    token: &str,
    select_unit: Selected,
) -> LuaResult<u32> {
    if let Some((power_type, max_changed)) = update_selected_unit_power(state, select_unit)? {
        super::admin::dispatch_power_events(state, token, power_type, max_changed)?;
    }
    Ok(0)
}

fn update_selected_unit_power(
    state: &mut LuaState,
    select_unit: Selected,
) -> LuaResult<Option<(i32, bool)>> {
    let cur = i32::from_stack(state, 1)?;
    let max = i32::from_stack(state, 2)?;
    let power_type = Option::<i32>::from_stack(state, 3)?;
    let before = update_selected(state, select_unit, |unit| {
        unit.power = cur;
        unit.power_max = max;
        unit.power_type = power_type.unwrap_or(unit.power_type);
    })?;
    Ok(before.map(|unit| (power_type.unwrap_or(unit.power_type), unit.power_max != max)))
}

pub(super) fn set_target_type(state: &mut LuaState) -> LuaResult<u32> {
    let changed = update_selected_unit_type(state, target)?;
    let forever = crate::client_profile::ACTIVE == crate::client_profile::ClientProfile::WowForever;
    // INFERRED (R88h248): publish the supplied change without replacing the target.
    if forever && changed {
        let unit = crate::lua_api::methods::create_string(state, "target");
        super::state_backed_queries::dispatch_event_now(
            state,
            "UNIT_CLASSIFICATION_CHANGED",
            &[unit],
        )?;
    }
    Ok(0)
}

pub(super) fn set_focus_type(state: &mut LuaState) -> LuaResult<u32> {
    update_selected_unit_type(state, focus)?;
    Ok(0)
}

fn update_selected_unit_type(state: &mut LuaState, select_unit: Selected) -> LuaResult<bool> {
    let classification = Option::<String>::from_stack(state, 1)?;
    let creature_type = Option::<String>::from_stack(state, 2)?;
    let reaction = Option::<i32>::from_stack(state, 3)?;
    let before = update_selected(state, select_unit, |unit| {
        if let Some(creature_type) = &creature_type {
            unit.creature_type.clone_from(creature_type);
        }
        if let Some(classification) = &classification {
            unit.classification.clone_from(classification);
        }
        unit.reaction = reaction.unwrap_or(unit.reaction);
    })?;
    Ok(before
        .zip(classification)
        .is_some_and(|(unit, classification)| unit.classification != classification))
}

/// Returns whether the maximum changed, without the unit `None`.
fn set_selected_unit_health(state: &mut LuaState, unit: Selected) -> LuaResult<Option<bool>> {
    let cur = i32::from_stack(state, 1)?;
    let max = i32::from_stack(state, 2)?;
    let before = update_selected(state, unit, |unit| {
        unit.health = cur;
        unit.health_max = max;
    })?;
    Ok(before.map(|unit| unit.health_max != max))
}

pub(super) fn set_target_health(state: &mut LuaState) -> LuaResult<u32> {
    if let Some(max_changed) = set_selected_unit_health(state, target)? {
        super::admin::dispatch_health_events(state, "target", max_changed)?;
    }
    Ok(0)
}

pub(super) fn set_focus_health(state: &mut LuaState) -> LuaResult<u32> {
    let changed = set_selected_unit_health(state, focus)?;
    // INFERRED: Forever focus health uses the same supplied-health notifications as target.
    if crate::client_profile::ACTIVE == crate::client_profile::ClientProfile::WowForever
        && let Some(changed) = changed
    {
        super::admin::dispatch_health_events(state, "focus", changed)?;
    }
    Ok(0)
}

// ── Party ─────────────────────────────────────────────────────────────────────

pub(super) fn set_party_size(state: &mut LuaState) -> LuaResult<u32> {
    let n = i32::from_stack(state, 1)?;
    let size = n.max(0) as usize;
    let should_refresh = {
        let mut st = borrow_state_mut(state)?;
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
        let was_raid = super::unit_api::is_raid_group(&st);
        crate::lua_api::raid_roster::return_to_party(&mut st);
        let size_changed =
            was_raid || st.party_members.len() != size || st.party_group_active != (size > 0);
        // New slots get the demo member of that slot, so that a regrown party is not four clones.
        let (level, now) = (st.player.level, st.clock_elapsed().as_secs_f64());
        for slot in st.party_members.len()..size {
            let demo = crate::lua_api::game_data::default_party(level, now);
            let member = demo.into_iter().nth(slot);
            st.party_members
                .push(member.unwrap_or_else(|| default_party_member(level)));
=======
        let size_changed = st.party_members.len() != size;
        while st.party_members.len() < size {
            let slot = st.party_members.len() + 1;
            st.party_members.push(default_party_member(slot));
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        }
        st.party_members.truncate(size);
        crate::lua_api::raid_roster::forget_members(&mut st, size);
        if size == 0 {
            #[cfg(any(
                feature = "retail-12-1-5",
                feature = "client-wowforever",
                feature = "client-wrath"
            ))]
            st.raid_assignments.clear();
            st.party_is_raid = None;
            st.player_raid_subgroup = None;
        }
        st.party_group_active = size > 0;
        let next_leader = None;
        let leader_changed = st.party_leader_index != next_leader;
        st.party_leader_index = next_leader;
        size_changed || leader_changed
    };
    if should_refresh {
        super::real::unit_roles::publish_group(state)?;
    }
    Ok(0)
}

/// The token for events about the member with this 1-based index.
fn member_token(state: &LuaState, index: i32) -> LuaResult<String> {
    let index = usize::try_from(index - 1).unwrap_or(0);
    let sim = crate::lua_api::methods::borrow_state(state)?;
    Ok(super::unit_api::member_unit_token(&sim, index))
}

pub(super) fn set_party_leader(state: &mut LuaState) -> LuaResult<u32> {
    use crate::lua_api::globals::state_backed_queries::dispatch_event_now;

    let n = i32::from_stack(state, 1)?;
    let changed = {
        let mut st = borrow_state_mut(state)?;
        let next_leader = if n <= 0 {
            Some(None)
        } else {
            let idx = (n - 1) as usize;
            (idx < st.party_members.len()).then_some(Some(idx))
        };
        let Some(next_leader) = next_leader else {
            return Ok(0);
        };
        if st.party_leader_index == next_leader {
            false
        } else {
            st.party_leader_index = next_leader;
            true
        }
    };
    if changed {
        dispatch_event_now(state, "GROUP_ROSTER_UPDATE", &[])?;
    }
    Ok(0)
}

// INFERRED R88h121: class changes reseed the simulated class's primary resource.
// Preserve the existing scenario's mana capacity rather than inventing native levels.
fn reset_party_member_power(member: &mut PartyMember, class_index: i32) {
    let (power_type, token, maximum) =
        crate::lua_api::game_data::non_mana_class_power(class_index).unwrap_or((0, "MANA", 80_000));
    member.power_type = power_type;
    member.power_type_name = token.to_string();
    member.power_max = maximum;
    member.power = if power_type == 1 { 0 } else { maximum };
}

pub(super) fn set_party_member(state: &mut LuaState) -> LuaResult<u32> {
    use crate::lua_api::globals::state_backed_queries::dispatch_event_now;

    let idx = i32::from_stack(state, 1)?;
    let name = String::from_stack(state, 2)?;
    let class_index = i32::from_stack(state, 3)?;
    let level = i32::from_stack(state, 4)?;
    let changed = {
        let mut st = borrow_state_mut(state)?;
        st.party_members
            .get_mut((idx - 1) as usize)
            .is_some_and(|member| update_party_identity(member, name, class_index, level))
    };
    if changed {
        super::real::unit_roles::publish_group(state)?;
        let unit_token = member_token(state, idx)?;
        let info = crate::c_api::unit_aura_access::full_update_payload(state, &unit_token)?;
        let unit = crate::lua_api::methods::create_string(state, &unit_token);
        dispatch_event_now(state, "UNIT_AURA", &[unit, info])?;
    }
    Ok(0)
}

fn update_party_identity(
    member: &mut PartyMember,
    name: String,
    class_index: i32,
    level: i32,
) -> bool {
    let changed = member.name != name || member.class_index != class_index || member.level != level;
    if changed {
        member.buffs.clear();
        member.debuffs.clear();
    }
    if cfg!(feature = "client-wowforever") && member.class_index != class_index {
        reset_party_member_power(member, class_index);
    }
    member.name = name;
    member.class_index = class_index;
    member.level = level;
    changed
}

#[cfg(feature = "retail-12-1-5")]
pub(super) fn set_party_member_faction(state: &mut LuaState) -> LuaResult<u32> {
    let index = i32::from_stack(state, 1)?;
    let faction_group = String::from_stack(state, 2)?;
    if let Some(member) = borrow_state_mut(state)?
        .party_members
        .get_mut((index - 1) as usize)
    {
        member.faction_group = Some(faction_group);
    }
    Ok(0)
}

#[cfg(feature = "retail-12-1-5")]
pub(super) fn set_party_member_pvp(state: &mut LuaState) -> LuaResult<u32> {
    let index = i32::from_stack(state, 1)?;
    let is_pvp = bool::from_stack(state, 2)?;
    if let Some(member) = borrow_state_mut(state)?
        .party_members
        .get_mut((index - 1) as usize)
    {
        member.pvp = Some(is_pvp);
    }
    Ok(0)
}

pub(super) fn set_party_member_connected(state: &mut LuaState) -> LuaResult<u32> {
    use crate::lua_api::globals::state_backed_queries::dispatch_event_now;
    use crate::lua_api::methods::create_string;
    use rilua::Val;

    let index = i32::from_stack(state, 1)?;
    let connected = bool::from_stack(state, 2)?;
    if !store_party_member_connection(state, index, connected)? {
        return Ok(0);
    }
    let unit_target = member_token(state, index)?;
    let unit_target = create_string(state, &unit_target);
    dispatch_event_now(
        state,
        "UNIT_CONNECTION",
        &[unit_target, Val::Bool(connected)],
    )?;
    // INFERRED R88h236: the Forever roster refresh reaches the portrait painter.
    if cfg!(feature = "client-wowforever") {
        dispatch_event_now(state, "GROUP_ROSTER_UPDATE", &[])?;
    }
    Ok(0)
}

fn store_party_member_connection(state: &LuaState, index: i32, connected: bool) -> LuaResult<bool> {
    let mut sim = borrow_state_mut(state)?;
    if index <= 0 || !sim.party_group_active {
        return Ok(false);
    }
    let Some(member) = sim.party_members.get_mut((index - 1) as usize) else {
        return Ok(false);
    };
    Ok(std::mem::replace(&mut member.connected, connected) != connected)
}

pub(super) fn set_party_member_health(state: &mut LuaState) -> LuaResult<u32> {
    let idx = i32::from_stack(state, 1)?;
    let cur = i32::from_stack(state, 2)?;
    let max = i32::from_stack(state, 3)?;
    let changed = {
        let mut st = borrow_state_mut(state)?;
        st.party_members.get_mut((idx - 1) as usize).map(|member| {
            let changed = member.health_max != max;
            member.health = cur;
            member.health_max = max;
            changed
        })
    };
    if let Some(changed) = changed {
        let unit = member_token(state, idx)?;
        super::admin::dispatch_health_events(state, &unit, changed)?;
    }
    Ok(0)
}

pub(super) fn kill_party_member(state: &mut LuaState) -> LuaResult<u32> {
    let idx = i32::from_stack(state, 1)?;
    let present = {
        let mut st = borrow_state_mut(state)?;
        let now = st.clock_now();
        if let Some(member) = st.party_members.get_mut((idx - 1) as usize) {
            member.dead_since = Some(now);
            member.health = 0;
            true
        } else {
            false
        }
    };
    if present {
        let unit = member_token(state, idx)?;
        super::admin::dispatch_member_life_events(state, &unit)?;
    }
    Ok(0)
}

pub(super) fn res_party_member(state: &mut LuaState) -> LuaResult<u32> {
    let idx = i32::from_stack(state, 1)?;
    let present = {
        let mut st = borrow_state_mut(state)?;
        if let Some(member) = st.party_members.get_mut((idx - 1) as usize) {
            member.dead_since = None;
            member.health = member.health_max;
            true
        } else {
            false
        }
    };
    if present {
        let unit = member_token(state, idx)?;
        super::admin::dispatch_member_life_events(state, &unit)?;
    }
    Ok(0)
}

pub(super) fn set_rot_damage(state: &mut LuaState) -> LuaResult<u32> {
    let level = i32::from_stack(state, 1)?;
    if !(0..ROT_DAMAGE_LEVELS.len() as i32).contains(&level) {
        return Err(runtime_error("SetRotDamage: the level must be 0 to 4"));
    }
    borrow_state_mut(state)?.rot_damage_level = level as usize;
    Ok(0)
}
