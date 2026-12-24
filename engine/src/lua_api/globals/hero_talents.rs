//! Class talent tree and hero tree lookups.

use crate::c_api::trait_rules;
use crate::lua_api::SimState;
use crate::traits::{TRAIT_ENTRY_DB, TRAIT_NODE_DB};
use std::collections::HashSet;

pub(crate) fn class_tree_for_spec(spec_id: u32) -> Option<u32> {
    let class_id = crate::specializations::spec_by_id(spec_id)?.class_id;
    class_tree_id_for_class(class_id)
}

fn class_tree_id_for_class(class_id: u32) -> Option<u32> {
    if cfg!(feature = "client-wowforever") {
        return camelot_class_tree(class_id);
    }
    trait_rules::class_tree(class_id)
}

// SkillLineXTraitTree.csv (70707), joined to each classic class's skill line.
fn camelot_class_tree(class_id: u32) -> Option<u32> {
    match class_id {
        1 => Some(1117),  // Arms
        2 => Some(1100),  // Retribution
        3 => Some(1091),  // Beast Mastery
        4 => Some(1111),  // Combat
        5 => Some(1114),  // Discipline
        7 => Some(1082),  // Enhancement
        8 => Some(1112),  // Arcane
        9 => Some(1116),  // Demonology
        11 => Some(1089), // Balance
        _ => None,
    }
}

pub fn selection_node_ids_for_subtree(sub_tree_id: u32) -> Vec<u32> {
    let mut node_ids = Vec::new();
    let mut seen_node_ids = HashSet::new();
    for node in TRAIT_NODE_DB.values() {
        if node.node_type != 3 {
            continue;
        }
        for &entry_id in node.entry_ids {
            let Some(entry) = TRAIT_ENTRY_DB.get(&entry_id) else {
                continue;
            };
            if entry.sub_tree_id == sub_tree_id && seen_node_ids.insert(node.id) {
                node_ids.push(node.id);
            }
        }
    }
    node_ids.sort_unstable();
    node_ids
}

/// Center X and top Y of a hero tree's nodes. INFERRED: the documentation does not say
/// how "center" is meant; the middle of the outermost nodes puts the tree in the middle.
pub fn subtree_position(sub_tree_id: u32) -> (i32, i32) {
    let nodes = || {
        TRAIT_NODE_DB
            .values()
            .filter(|node| node.sub_tree_id == sub_tree_id && node.node_type != 3)
    };
    let left = nodes().map(|node| node.pos_x).min().unwrap_or(0);
    let right = nodes().map(|node| node.pos_x).max().unwrap_or(0);
    let top = nodes().map(|node| node.pos_y).min().unwrap_or(0);
    ((left + right) / 2, top)
}

/// Hero tree chosen for the player's specialization.
pub fn get_active_hero_subtree(state: &SimState) -> Option<u32> {
    let spec = state.player_specialization()?;
    let build = trait_rules::Build {
        spec: Some(spec.id),
        level: state.player.level.max(0) as u32,
        loadout: state.talents.active_working_state(),
    };
    build.active_hero_tree(class_tree_for_spec(spec.id)?)
}
