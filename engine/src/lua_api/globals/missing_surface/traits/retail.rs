//! Retail answers of `C_Traits` and `C_ClassTalents` for the class talent trees.
//!
//! Registered over the shared surface, which still serves the other clients.
//! `trait_rules` decides what a build may do; this file only translates.
use super::*;
use crate::c_api::trait_rules::{self, Build, Editor, cond_flag, node_type};
use crate::lua_api::SimState;
use crate::lua_api::script_helpers::fire_named_event_state;
use crate::lua_api::talent_state::TalentLoadoutState;
use crate::traits::TraitNodeInfo;
use sim_data::trait_rules::{COND_TOOLTIPS, CURRENCY_DISPLAY, ENTRY_CONDS};

mod loadout_string;

pub(crate) use loadout_string::import_admin_loadout;

/// TraitConstantsDocumentation.lua `Constants.TraitConsts.VIEW_TRAIT_CONFIG_ID`.
const VIEW_CONFIG: i32 = -3;
/// `Enum.TraitConfigType.Combat`.
const COMBAT_CONFIG: i32 = 1;

pub(super) fn register_traits(state: &mut LuaState, ns: LuaTableRef) -> LuaResult<()> {
    let methods: &[(&'static str, rilua::RustFn)] = &[
        ("GetNodeInfo", get_node_info),
        ("GetEntryInfo", get_entry_info),
        ("GetConditionInfo", get_condition_info),
        ("GetTreeInfo", get_tree_info),
        ("GetTreeHash", get_tree_hash),
        ("GetTreeCurrencyInfo", get_tree_currency_info),
        ("GetTraitCurrencyInfo", get_trait_currency_info),
        ("GetTraitDescription", get_trait_description),
        ("GetNodeCost", get_node_cost),
        ("GetConfigsByType", get_configs_by_type),
        ("GenerateImportString", loadout_string::generate),
        ("CanPurchaseRank", can_purchase_rank),
        ("CanRefundRank", can_refund_rank),
        ("PurchaseRank", purchase_rank),
        ("PurchaseAllRanks", purchase_all_ranks),
        ("TryPurchaseAllRanks", purchase_all_ranks),
        ("RefundRank", refund_rank),
        ("SetSelection", set_selection),
        ("ResetTreeByCurrency", reset_tree_by_currency),
    ];
    for &(name, function) in methods {
        table_set_rust_fn_static(state, ns, name, function)?;
    }
    Ok(())
}

pub(super) fn register_class_talents(state: &mut LuaState, ns: LuaTableRef) -> LuaResult<()> {
    let methods: &[(&'static str, rilua::RustFn)] = &[
        ("GetHeroTalentSpecsForClassSpec", get_hero_talent_specs),
        ("HasUnspentTalentPoints", has_unspent_talent_points),
        ("HasUnspentHeroTalentPoints", has_unspent_hero_points),
        ("GetNextStarterBuildPurchase", next_starter_purchase),
        ("SetStarterBuildActive", set_starter_build_active),
        ("InitializeViewLoadout", initialize_view_loadout),
        ("SaveConfig", save_config),
        ("LoadConfig", load_config),
    ];
    for &(name, function) in methods {
        table_set_rust_fn_static(state, ns, name, function)?;
    }
    Ok(())
}

fn level(sim: &SimState) -> u32 {
    sim.player.level.max(0) as u32
}

/// The build behind a config ID. INFERRED: an ID the simulator does not know reads
/// the active talents, as before; the game returns nothing for it.
fn build_for(sim: &SimState, config: i32) -> Build<'_> {
    if let Some(loadout) = inspect_talents::loadout_for_config(sim, config) {
        return Build {
            spec: inspect_talents::inspected_spec(sim),
            level: level(sim),
            loadout,
        };
    }
    let talents = &sim.talents;
    if config == VIEW_CONFIG {
        return Build {
            spec: talents.view_spec_id,
            level: talents.view_level,
            loadout: &talents.view_loadout,
        };
    }
    let spec = talents
        .saved_loadouts
        .spec_for_id(config)
        .or_else(|| talents.seeded_config_spec(config))
        .or_else(|| player_spec_id(sim));
    let working = talents.active_working_state();
    Build {
        spec,
        level: level(sim),
        loadout: talents.working_loadout_state(config).unwrap_or(working),
    }
}

/// Hero tree that the config has chosen, also if it is not the active one.
pub(super) fn hero_tree_of_config(sim: &SimState, config: i32) -> Option<u32> {
    let build = build_for(sim, config);
    build.active_hero_tree(class_talent_tree_for_spec(build.spec?)?)
}

fn committed_build(sim: &SimState, config: i32) -> Build<'_> {
    let build = build_for(sim, config);
    let known = if sim.talents.working_loadout_state(config).is_some() {
        config
    } else {
        sim.talents.active_config_id
    };
    let loadout = match config {
        VIEW_CONFIG => build.loadout,
        _ if inspect_talents::is_inspect_config(config) => build.loadout,
        _ => sim
            .talents
            .committed_loadout_state(known)
            .unwrap_or(build.loadout),
    };
    Build { loadout, ..build }
}

fn number(value: impl Into<f64>) -> Val {
    Val::Num(value.into())
}

fn optional(value: u32) -> Val {
    if value == 0 { Val::Nil } else { number(value) }
}

// ── Nodes and entries ──

/// Everything about a node that depends on the build.
#[derive(PartialEq)]
struct NodeState {
    purchased: u32,
    rank: u32,
    selection: Option<u32>,
    visible: bool,
    available: bool,
    display_error: bool,
    meets_edges: bool,
    can_purchase: bool,
    sub_tree_active: Option<bool>,
}

fn node_state(build: &Build<'_>, node: &TraitNodeInfo) -> NodeState {
    NodeState {
        purchased: build.purchased(node.id),
        rank: build.rank(node),
        selection: build.selection(node.id),
        visible: build.is_visible(node),
        available: build.is_available(node),
        display_error: build.is_display_error(node),
        meets_edges: build.meets_edges(node),
        can_purchase: build.can_purchase(node),
        sub_tree_active: (node.sub_tree_id != 0)
            .then(|| build.active_hero_tree(node.tree_id) == Some(node.sub_tree_id)),
    }
}

/// The entry whose rank the node shows, and that rank.
fn active_entry(node: &TraitNodeInfo, info: &NodeState) -> Option<(u32, u32)> {
    if trait_rules::is_choice(node) {
        return info.selection.map(|entry| (entry, info.rank.max(1)));
    }
    if node.node_type == node_type::TIERED {
        return trait_rules::tiered_entry(node, info.rank);
    }
    node.entry_ids
        .first()
        .map(|&entry| (entry, info.rank.max(1)))
}

fn next_entry(node: &TraitNodeInfo, info: &NodeState) -> Option<(u32, u32)> {
    if info.rank == 0 || info.rank >= trait_rules::max_ranks(node) {
        return None;
    }
    if node.node_type == node_type::TIERED {
        return trait_rules::tiered_entry(node, info.rank + 1);
    }
    let entry = info.selection.or(node.entry_ids.first().copied())?;
    Some((entry, info.rank + 1))
}

fn entries_with_ranks(node: &TraitNodeInfo, build: &Build<'_>) -> Vec<u32> {
    let rank = build.rank(node);
    if rank == 0 {
        return Vec::new();
    }
    if node.node_type != node_type::TIERED {
        let entry = build.selection(node.id);
        return entry
            .or(node.entry_ids.first().copied())
            .into_iter()
            .collect();
    }
    let last = trait_rules::tiered_entry(node, rank).map(|(entry, _)| entry);
    let count = node
        .entry_ids
        .iter()
        .position(|&entry| Some(entry) == last)
        .map_or(node.entry_ids.len(), |index| index + 1);
    node.entry_ids[..count].to_vec()
}

fn get_node_info(state: &mut LuaState) -> LuaResult<u32> {
    let config = i32::from_stack(state, 1)?;
    let id = i32::from_stack(state, 2)?;
    let Some(node) = u32::try_from(id).ok().and_then(|id| TRAIT_NODE_DB.get(&id)) else {
        let info = push_node_info(state, config, id);
        state.push(info);
        return Ok(1);
    };
    let (info, committed, edges) = {
        let sim = borrow_state(state)?;
        let build = build_for(&sim, config);
        let committed = entries_with_ranks(node, &committed_build(&sim, config));
        (
            node_state(&build, node),
            committed,
            visible_edges(&build, node),
        )
    };
    let table = create_table_with_capacity(state, NODE_INFO_HASH_FIELDS);
    push_node_data(state, table, node);
    push_node_ranks(state, table, node, &info, committed);
    push_node_state(state, table, node, &info);
    push_edges(state, table, &edges);
    state.push(table);
    Ok(1)
}

fn push_node_data(state: &mut LuaState, table: Val, node: &TraitNodeInfo) {
    let max_ranks = number(trait_rules::max_ranks(node));
    for (key, value) in [
        ("ID", number(node.id)),
        ("id", number(node.id)),
        ("posX", number(node.pos_x)),
        ("posY", number(node.pos_y)),
        ("type", number(node.node_type)),
        ("flags", number(node.flags)),
        ("maxRanks", max_ranks),
        ("totalMaxRanks", max_ranks),
        ("subTreeID", optional(node.sub_tree_id)),
    ] {
        table_set(state, table, key, value);
    }
    let conditions = node.cond_ids.iter().chain(node.group_cond_ids).copied();
    let conditions = push_u32_array(state, conditions);
    table_set(state, table, "conditionIDs", conditions);
    for (key, ids) in [("entryIDs", node.entry_ids), ("groupIDs", node.group_ids)] {
        let ids = push_u32_array(state, ids.iter().copied());
        table_set(state, table, key, ids);
    }
}

fn push_node_ranks(
    state: &mut LuaState,
    table: Val,
    node: &TraitNodeInfo,
    info: &NodeState,
    committed: Vec<u32>,
) {
    for (key, value) in [
        ("ranksPurchased", info.purchased),
        ("currentRank", info.rank),
        // Counts the granted ranks: ClassTalentImportExport.lua reads them from the difference.
        ("activeRank", info.rank),
        ("ranksIncreased", 0),
    ] {
        table_set(state, table, key, number(value));
    }
    let increased = create_table(state);
    table_set(state, table, "entryIDToRanksIncreased", increased);
    let committed = push_u32_array(state, committed);
    table_set(state, table, "entryIDsWithCommittedRanks", committed);
    if let Some((entry, rank)) = active_entry(node, info) {
        push_entry_rank(state, table, "activeEntry", entry, rank);
    }
    if let Some((entry, rank)) = next_entry(node, info) {
        push_entry_rank(state, table, "nextEntry", entry, rank);
    }
}

fn push_node_state(state: &mut LuaState, table: Val, node: &TraitNodeInfo, info: &NodeState) {
    // INFERRED from TalentButtonUtil.GetRefundInvalidInfo: a bought node whose
    // conditions no longer hold can be bought again once they do.
    let lost_condition = info.purchased > 0 && !info.available;
    let lost_entry = active_entry(node, info).filter(|_| lost_condition);
    for (key, value) in [
        ("isVisible", info.visible),
        ("isAvailable", info.available),
        ("isDisplayError", info.display_error),
        ("canPurchaseRank", info.can_purchase),
        ("canRefundRank", info.purchased > 0),
        ("meetsEdgeRequirements", info.meets_edges),
        ("isCascadeRepurchasable", lost_condition),
    ] {
        table_set(state, table, key, Val::Bool(value));
    }
    if let Some((entry, _)) = lost_entry {
        table_set(state, table, "cascadeRepurchaseEntryID", number(entry));
    }
    if let Some(active) = info.sub_tree_active {
        table_set(state, table, "subTreeActive", Val::Bool(active));
    }
}

/// Edges to the nodes below that the build sees: (target, type, style, active).
/// INFERRED: an edge is active once its source is fully ranked.
fn visible_edges(build: &Build<'_>, node: &TraitNodeInfo) -> Vec<(u32, u32, u32, bool)> {
    let active = build.is_full(node);
    trait_rules::out_edges(node.id)
        .iter()
        .filter(|(target, _)| {
            TRAIT_NODE_DB
                .get(target)
                .is_some_and(|target| build.is_visible(target))
        })
        .map(|&(target, edge)| (target, edge.edge_type, edge.visual_style, active))
        .collect()
}

fn push_edges(state: &mut LuaState, table: Val, edges: &[(u32, u32, u32, bool)]) {
    let list = create_table(state);
    for (index, &(target, kind, style, active)) in edges.iter().enumerate() {
        let edge = create_table_with_capacity(state, VISIBLE_EDGE_HASH_FIELDS);
        table_set(state, edge, "targetNode", number(target));
        table_set(state, edge, "type", number(kind));
        table_set(state, edge, "visualStyle", number(style));
        table_set(state, edge, "isActive", Val::Bool(active));
        set_table_array(state, list, index as i64 + 1, edge);
    }
    table_set(state, table, "visibleEdges", list);
}

fn get_entry_info(state: &mut LuaState) -> LuaResult<u32> {
    let config = i32::from_stack(state, 1)?;
    let id = u32::from_stack(state, 2)?;
    let Some(entry) = TRAIT_ENTRY_DB.get(&id) else {
        state.push(Val::Nil);
        return Ok(1);
    };
    let conds = ENTRY_CONDS.get(&id).copied().unwrap_or(&[]);
    let available = {
        let sim = borrow_state(state)?;
        let build = build_for(&sim, config);
        conds
            .iter()
            .filter_map(|cond| TRAIT_COND_DB.get(cond))
            .filter(|cond| cond.cond_type == trait_rules::cond_type::AVAILABLE)
            .all(|cond| build.is_met(cond))
    };
    let info = create_table(state);
    for (key, value) in [
        ("entryID", number(id)),
        ("definitionID", optional(entry.definition_id)),
        ("subTreeID", optional(entry.sub_tree_id)),
        ("type", number(entry.entry_type)),
        ("maxRanks", number(entry.max_ranks)),
        ("isAvailable", Val::Bool(available)),
        ("isDisplayError", Val::Bool(false)),
    ] {
        table_set(state, info, key, value);
    }
    let conds = push_u32_array(state, conds.iter().copied());
    table_set(state, info, "conditionIDs", conds);
    let costs = push_costs(state, trait_rules::entry_cost(id));
    table_set(state, info, "entryCost", costs);
    state.push(info);
    Ok(1)
}

fn push_costs(state: &mut LuaState, costs: &[(u32, u32)]) -> Val {
    let list = create_table(state);
    for (index, &(currency, amount)) in costs.iter().enumerate() {
        let cost = create_table(state);
        table_set(state, cost, "ID", number(currency));
        table_set(state, cost, "amount", number(amount));
        set_table_array(state, list, index as i64 + 1, cost);
    }
    list
}

fn get_node_cost(state: &mut LuaState) -> LuaResult<u32> {
    let node = u32::from_stack(state, 2)?;
    let costs = push_costs(state, trait_rules::node_cost(node));
    state.push(costs);
    Ok(1)
}

/// The spell's text with its numbers filled in, as in the spell's own tooltip.
/// INFERRED: the text does not follow the rank; TraitDefinitionEffectPoints is not used.
fn get_trait_description(state: &mut LuaState) -> LuaResult<u32> {
    let entry = u32::from_stack(state, 1)?;
    let definition = TRAIT_ENTRY_DB
        .get(&entry)
        .and_then(|entry| TRAIT_DEFINITION_DB.get(&entry.definition_id));
    let text = match definition {
        Some(definition) if definition.override_description.is_empty() => {
            let sim = borrow_state(state)?;
            crate::spell_description_resolver::resolve_spell_description_or_empty(
                &sim,
                definition.spell_id,
            )
        }
        Some(definition) => definition.override_description.to_string(),
        None => String::new(),
    };
    let text = create_string(state, &text);
    state.push(text);
    Ok(1)
}

// ── Conditions, currencies and trees ──

fn get_condition_info(state: &mut LuaState) -> LuaResult<u32> {
    let config = i32::from_stack(state, 1)?;
    let id = u32::from_stack(state, 2)?;
    let Some(cond) = TRAIT_COND_DB.get(&id) else {
        state.push(Val::Nil);
        return Ok(1);
    };
    let (met, missing) = {
        let sim = borrow_state(state)?;
        let build = build_for(&sim, config);
        (build.is_met(cond), build.missing_points(cond))
    };
    let flag = |flag| Val::Bool(cond.flags & flag != 0);
    // INFERRED from "Spend %d more points to unlock this talent", which the interface
    // fills with this value: it is what is still missing, not the total.
    let spent_required = missing.unwrap_or(cond.spent_amount);
    let info = create_table(state);
    for (key, value) in [
        ("condID", number(id)),
        ("ranksGranted", optional(cond.granted_ranks)),
        ("isAlwaysMet", flag(cond_flag::IS_ALWAYS_MET)),
        ("isMet", Val::Bool(met)),
        ("isGate", flag(cond_flag::IS_GATE)),
        ("isSufficient", flag(cond_flag::IS_SUFFICIENT)),
        ("type", number(cond.cond_type)),
        ("questID", optional(cond.quest_id)),
        ("achievementID", optional(cond.achievement_id)),
        ("specSetID", optional(cond.spec_set_id)),
        ("playerLevel", optional(cond.required_level)),
        ("traitCurrencyID", optional(cond.currency_id)),
    ] {
        table_set(state, info, key, value);
    }
    if cond.spent_amount != 0 {
        table_set(state, info, "spentAmountRequired", number(spent_required));
    }
    if let Some(text) = COND_TOOLTIPS.get(&id) {
        let text = create_string(state, &with_spell_names(text));
        table_set(state, info, "tooltipFormat", text);
    }
    state.push(info);
    Ok(1)
}

/// "Requires $@spellname6343 talent" with the spell's name. INFERRED: the client fills it
/// in, because the interface code only formats numbers into this text.
fn with_spell_names(text: &str) -> String {
    let mut parts = text.split("$@spellname");
    let mut result = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let rest = part.trim_start_matches(|c: char| c.is_ascii_digit());
        let id = part[..part.len() - rest.len()].parse().ok();
        let spell = id.and_then(crate::spells::get_spell);
        result.push_str(spell.map_or("", |spell| spell.name));
        result.push_str(rest);
    }
    result
}

fn get_tree_currency_info(state: &mut LuaState) -> LuaResult<u32> {
    let config = i32::from_stack(state, 1)?;
    let tree = u32::from_stack(state, 2)?;
    let exclude_staged = bool::from_stack(state, 3)?;
    let currencies = TRAIT_TREE_DB
        .get(&tree)
        .map_or(&[][..], |tree| tree.currency_ids);
    let rows: Vec<_> = {
        let sim = borrow_state(state)?;
        let build = if exclude_staged {
            committed_build(&sim, config)
        } else {
            build_for(&sim, config)
        };
        currencies
            .iter()
            .map(|&id| (id, trait_rules::budget(id, build.level), build.spent(id)))
            .collect()
    };
    let list = create_table(state);
    for (index, (id, budget, spent)) in rows.into_iter().enumerate() {
        let info = create_table(state);
        let quantity = budget.saturating_sub(spent);
        table_set(state, info, "traitCurrencyID", number(id));
        table_set(state, info, "quantity", number(quantity));
        table_set(state, info, "maxQuantity", optional(budget));
        table_set(state, info, "spent", number(spent));
        set_table_array(state, list, index as i64 + 1, info);
    }
    state.push(list);
    Ok(1)
}

fn get_trait_currency_info(state: &mut LuaState) -> LuaResult<u32> {
    let id = u32::from_stack(state, 1)?;
    let (flags, kind) = TRAIT_CURRENCY_DB
        .get(&id)
        .map_or((0, 0), |currency| (currency.flags, currency.currency_type));
    let (currency_types_id, icon) = CURRENCY_DISPLAY.get(&id).copied().unwrap_or((0, 0));
    state.push(number(flags));
    state.push(number(kind));
    state.push(optional(currency_types_id));
    state.push(optional(icon));
    Ok(4)
}

fn get_tree_info(state: &mut LuaState) -> LuaResult<u32> {
    let (config, tree) = c_traits::tree_info_args(state)?;
    let Some(tree) = TRAIT_TREE_DB.get(&tree) else {
        state.push(Val::Nil);
        return Ok(1);
    };
    let gates = {
        let sim = borrow_state(state)?;
        trait_rules::gates(&build_for(&sim, config), tree.id)
    };
    let list = create_table(state);
    for (index, (node, cond)) in gates.into_iter().enumerate() {
        let gate = create_table(state);
        table_set(state, gate, "topLeftNodeID", number(node));
        table_set(state, gate, "conditionID", number(cond));
        set_table_array(state, list, index as i64 + 1, gate);
    }
    let info = create_table(state);
    for (key, value) in [
        ("ID", number(tree.id)),
        ("gates", list),
        ("hideSingleRankNumbers", Val::Bool(false)),
        ("cannotRefund", Val::Bool(false)),
        ("rootNodeID", optional(tree.first_node_id)),
    ] {
        table_set(state, info, key, value);
    }
    state.push(info);
    Ok(1)
}

/// The client's hash of a tree is not known, so this is the "no hash" that
/// ClassTalentImportExport.lua describes: 16 zeros. Strings exported here can
/// therefore be imported in the game, which does not check an empty hash.
fn get_tree_hash(state: &mut LuaState) -> LuaResult<u32> {
    let hash = push_u32_array(state, [0; 16]);
    state.push(hash);
    Ok(1)
}

fn get_configs_by_type(state: &mut LuaState) -> LuaResult<u32> {
    let kind = i32::from_stack(state, 1)?;
    let mut ids: Vec<_> = if kind == COMBAT_CONFIG {
        borrow_state(state)?
            .talents
            .config_states
            .keys()
            .copied()
            .collect()
    } else {
        Vec::new()
    };
    ids.sort_unstable();
    let ids = push_i32_array(state, ids);
    state.push(ids);
    Ok(1)
}

// ── Changes ──

/// Change the active config within the rules and tell the interface what changed.
/// `edit` returns false to refuse; nothing is changed then.
pub(crate) fn edit_active_config(
    state: &mut LuaState,
    config: i32,
    edit: impl FnOnce(&mut Editor<'_>) -> bool,
) -> LuaResult<bool> {
    let changes = {
        let mut sim = borrow_state_mut(state)?;
        // INFERRED (kept from before): an unknown config ID means the active one.
        let other = config != sim.talents.active_config_id
            && (config < 0 || sim.talents.working_loadout_state(config).is_some());
        if other {
            return Ok(false);
        }
        let Some(spec) = sim.player_specialization() else {
            return Ok(false);
        };
        let level = level(&sim);
        let before = sim.talents.active_working_state().clone();
        let mut after = before.clone();
        let accepted = edit(&mut Editor {
            spec: Some(spec.id),
            level,
            loadout: &mut after,
        });
        if !accepted {
            return Ok(false);
        }
        sim.talents.set_working_state(&after);
        let build = |loadout| Build {
            spec: Some(spec.id),
            level,
            loadout,
        };
        changed_nodes(spec.id, &build(&before), &build(&after))
    };
    publish_changes(state, changes);
    Ok(true)
}

struct Changes {
    tree: u32,
    nodes: Vec<u32>,
    sub_trees: Vec<u32>,
}

fn changed_nodes(spec: u32, before: &Build<'_>, after: &Build<'_>) -> Changes {
    let tree = class_talent_tree_for_spec(spec).unwrap_or(0);
    let nodes = TRAIT_TREE_DB
        .get(&tree)
        .map_or(&[][..], |tree| tree.node_ids)
        .iter()
        .filter_map(|id| TRAIT_NODE_DB.get(id))
        .filter(|node| node_state(before, node) != node_state(after, node))
        .map(|node| node.id)
        .collect();
    let (old, new) = (before.active_hero_tree(tree), after.active_hero_tree(tree));
    let sub_trees = if old == new {
        Vec::new()
    } else {
        old.into_iter().chain(new).collect()
    };
    Changes {
        tree,
        nodes,
        sub_trees,
    }
}

fn publish_changes(state: &mut LuaState, changes: Changes) {
    for node in changes.nodes {
        fire_named_event_with_arg(state, "TRAIT_NODE_CHANGED", number(node));
    }
    for sub_tree in changes.sub_trees {
        fire_named_event_with_arg(state, "TRAIT_SUB_TREE_CHANGED", number(sub_tree));
    }
    fire_named_event_with_arg(
        state,
        "TRAIT_TREE_CURRENCY_INFO_UPDATED",
        number(changes.tree),
    );
}

/// The class, specialization, level or build changed as a whole.
/// INFERRED: the order of these events.
pub(crate) fn publish_talent_switch(state: &mut LuaState) {
    let Ok(config) = borrow_state(state).map(|sim| sim.talents.active_config_id) else {
        return;
    };
    fire_named_event_state(state, "TRAIT_CONFIG_LIST_UPDATED", &[]);
    fire_named_event_state(state, "ACTIVE_COMBAT_CONFIG_CHANGED", &[number(config)]);
    fire_named_event_state(state, "PLAYER_TALENT_UPDATE", &[]);
}

pub(crate) fn publish_specialization_switch(state: &mut LuaState) {
    fire_named_event_state(state, "ACTIVE_PLAYER_SPECIALIZATION_CHANGED", &[]);
    publish_talent_switch(state);
}

fn stack_node(state: &LuaState) -> LuaResult<Option<&'static TraitNodeInfo>> {
    Ok(TRAIT_NODE_DB.get(&u32::from_stack(state, 2)?))
}

/// Run one change of the node in argument 2 and return its success to Lua.
fn change_node(
    state: &mut LuaState,
    edit: impl FnOnce(&mut Editor<'_>, &'static TraitNodeInfo) -> bool,
) -> LuaResult<u32> {
    let config = i32::from_stack(state, 1)?;
    let success = match stack_node(state)? {
        Some(node) => edit_active_config(state, config, |editor| edit(editor, node))?,
        None => false,
    };
    state.push(Val::Bool(success));
    Ok(1)
}

fn can_purchase_rank(state: &mut LuaState) -> LuaResult<u32> {
    let config = i32::from_stack(state, 1)?;
    let entry = u32::from_stack(state, 3)?;
    let node = stack_node(state)?;
    let can = {
        let sim = borrow_state(state)?;
        sim.talents.is_active_config(config)
            && node.is_some_and(|node| {
                node.entry_ids.contains(&entry) && build_for(&sim, config).can_purchase(node)
            })
    };
    state.push(Val::Bool(can));
    Ok(1)
}

fn can_refund_rank(state: &mut LuaState) -> LuaResult<u32> {
    let config = i32::from_stack(state, 1)?;
    let node = u32::from_stack(state, 2)?;
    let can = {
        let sim = borrow_state(state)?;
        sim.talents.is_active_config(config) && build_for(&sim, config).purchased(node) > 0
    };
    state.push(Val::Bool(can));
    Ok(1)
}

fn purchase_rank(state: &mut LuaState) -> LuaResult<u32> {
    change_node(state, |editor, node| editor.purchase(node))
}

fn purchase_all_ranks(state: &mut LuaState) -> LuaResult<u32> {
    change_node(state, |editor, node| {
        editor.purchase_up_to(node, trait_rules::max_ranks(node))
    })
}

fn refund_rank(state: &mut LuaState) -> LuaResult<u32> {
    let clear_edges = Option::<bool>::from_stack(state, 3)?.unwrap_or(false);
    change_node(state, |editor, node| {
        let refunded = editor.refund(node.id, 1);
        if refunded && clear_edges {
            editor.refund_disconnected();
        }
        refunded
    })
}

/// Called by the shared mass operations for a config without supplied test data.
pub(crate) fn refund_all_ranks(state: &mut LuaState) -> LuaResult<u32> {
    change_node(state, |editor, node| editor.refund(node.id, u32::MAX))
}

pub(crate) fn reset_tree(state: &mut LuaState) -> LuaResult<u32> {
    let config = i32::from_stack(state, 1)?;
    let tree = u32::from_stack(state, 2)?;
    reset_nodes(state, config, tree, |_| true)
}

fn reset_tree_by_currency(state: &mut LuaState) -> LuaResult<u32> {
    let config = i32::from_stack(state, 1)?;
    let tree = u32::from_stack(state, 2)?;
    let currency = u32::from_stack(state, 3)?;
    reset_nodes(state, config, tree, |node| {
        trait_rules::node_cost(node)
            .iter()
            .any(|&(id, _)| id == currency)
    })
}

fn reset_nodes(
    state: &mut LuaState,
    config: i32,
    tree: u32,
    affected: impl Fn(u32) -> bool,
) -> LuaResult<u32> {
    let own_tree = trait_tree_id_for_config(state, config) == Some(tree);
    let success = own_tree
        && edit_active_config(state, config, |editor| {
            let nodes: Vec<_> = editor.loadout.node_ranks.keys().copied().collect();
            for node in nodes.into_iter().filter(|&node| affected(node)) {
                editor.refund(node, u32::MAX);
            }
            true
        })?;
    state.push(Val::Bool(success));
    Ok(1)
}

fn set_selection(state: &mut LuaState) -> LuaResult<u32> {
    let entry = Option::<u32>::from_stack(state, 3)?;
    let clear_edges = Option::<bool>::from_stack(state, 4)?.unwrap_or(false);
    change_node(state, |editor, node| {
        let Some(entry) = entry else {
            let refunded = editor.refund(node.id, u32::MAX);
            if refunded && clear_edges {
                editor.refund_disconnected();
            }
            return refunded;
        };
        editor.select(node, entry)
    })
}

/// `C_Traits.RollbackConfig` for the active talents: drop what was not applied.
pub(crate) fn rollback_active_config(state: &mut LuaState, config: i32) -> LuaResult<u32> {
    let committed = borrow_state(state)?
        .talents
        .committed_loadout_state(config)
        .cloned();
    let success = match committed {
        Some(committed) => edit_active_config(state, config, |editor| {
            *editor.loadout = committed;
            true
        })?,
        None => false,
    };
    state.push(Val::Bool(success));
    Ok(1)
}

// ── Class talents ──

fn get_hero_talent_specs(state: &mut LuaState) -> LuaResult<u32> {
    let config = Option::<i32>::from_stack(state, 1)?;
    let spec = Option::<u32>::from_stack(state, 2)?;
    let trees = {
        let sim = borrow_state(state)?;
        let mut build = build_for(&sim, config.unwrap_or(sim.talents.active_config_id));
        build.spec = spec.or(build.spec);
        build
            .spec
            .and_then(class_talent_tree_for_spec)
            .map(|tree| build.hero_trees(tree))
            .unwrap_or_default()
    };
    if trees.is_empty() {
        return Ok(0);
    }
    let trees = push_u32_array(state, trees);
    state.push(trees);
    state.push(number(trait_rules::HERO_TALENT_LEVEL));
    Ok(2)
}

/// Points left of the class and of the specialization: a tree lists these two first.
fn unspent_points(sim: &SimState) -> [u32; 2] {
    let build = build_for(sim, sim.talents.active_config_id);
    let currencies = build
        .spec
        .and_then(class_talent_tree_for_spec)
        .and_then(|tree| TRAIT_TREE_DB.get(&tree))
        .map_or(&[][..], |tree| tree.currency_ids);
    [0, 1].map(|index| {
        currencies.get(index).map_or(0, |&currency| {
            trait_rules::budget(currency, build.level).saturating_sub(build.spent(currency))
        })
    })
}

fn has_unspent_talent_points(state: &mut LuaState) -> LuaResult<u32> {
    let [class, spec] = {
        let sim = borrow_state(state)?;
        unspent_points(&sim)
    };
    state.push(Val::Bool(class + spec > 0));
    state.push(number(class));
    state.push(number(spec));
    Ok(3)
}

fn has_unspent_hero_points(state: &mut LuaState) -> LuaResult<u32> {
    let points = {
        let sim = borrow_state(state)?;
        let build = build_for(&sim, sim.talents.active_config_id);
        build
            .spec
            .and_then(class_talent_tree_for_spec)
            .and_then(|tree| build.active_hero_tree(tree))
            .and_then(c_traits::subtree_trait_currency_id)
            .map_or(0, |currency| {
                trait_rules::budget(currency, build.level).saturating_sub(build.spent(currency))
            })
    };
    state.push(Val::Bool(points > 0));
    state.push(number(points));
    Ok(2)
}

fn next_starter_purchase(state: &mut LuaState) -> LuaResult<u32> {
    let next = {
        let sim = borrow_state(state)?;
        let build = build_for(&sim, sim.talents.active_config_id);
        (sim.talents.has_starter_build && sim.talents.is_starter_build_active)
            .then(|| trait_rules::next_starter_purchase(&build))
            .flatten()
    };
    match next {
        Some((node, entry)) => {
            state.push(number(node));
            state.push(number(entry));
        }
        None => {
            state.push(Val::Nil);
            state.push(Val::Nil);
        }
    }
    Ok(2)
}

/// `Enum.LoadConfigResult`.
mod load_result {
    pub const ERROR: f64 = 0.0;
    pub const NO_CHANGES_NECESSARY: f64 = 1.0;
}

/// INFERRED: turning the starter build on only marks it. The interface then
/// highlights its points one by one, and the player spends them.
fn set_starter_build_active(state: &mut LuaState) -> LuaResult<u32> {
    let active = bool::from_stack(state, 1)?;
    let result = {
        let mut sim = borrow_state_mut(state)?;
        if active && !sim.talents.has_starter_build {
            load_result::ERROR
        } else {
            sim.talents.is_starter_build_active = active;
            load_result::NO_CHANGES_NECESSARY
        }
    };
    state.push(Val::Num(result));
    Ok(1)
}

fn load_config(state: &mut LuaState) -> LuaResult<u32> {
    let config = i32::from_stack(state, 1)?;
    let before = borrow_state(state)?.talents.active_working_state().clone();
    let result = class_talents::load_talent_config(state, config)?;
    let learned: Vec<_> = {
        let sim = borrow_state(state)?;
        let after = sim.talents.active_working_state();
        let is_new = |id: &&u32| !before.node_ranks.contains_key(id);
        after.node_ranks.keys().filter(is_new).copied().collect()
    };
    let learned = push_u32_array(state, learned);
    state.push(Val::Num(result));
    state.push(Val::Nil);
    state.push(learned);
    Ok(3)
}

fn initialize_view_loadout(state: &mut LuaState) -> LuaResult<u32> {
    let spec = u32::from_stack(state, 1)?;
    let level = u32::from_stack(state, 2)?;
    let mut sim = borrow_state_mut(state)?;
    sim.talents.initialize_view_loadout(spec);
    sim.talents.view_level = level;
    sim.talents.view_loadout = TalentLoadoutState::default();
    Ok(0)
}

/// Copy the applied talents of the active config into a saved loadout.
fn save_config(state: &mut LuaState) -> LuaResult<u32> {
    let config = i32::from_stack(state, 1)?;
    let saved = {
        let mut sim = borrow_state_mut(state)?;
        let talents = &mut sim.talents;
        let known = talents.config_states.contains_key(&config);
        let active = talents
            .committed_loadout_state(talents.active_config_id)
            .cloned();
        match active.filter(|_| known) {
            Some(active) => {
                talents.config_states.insert(config, active.clone());
                talents.committed_config_states.insert(config, active);
                true
            }
            None => false,
        }
    };
    state.push(Val::Bool(saved));
    Ok(1)
}
