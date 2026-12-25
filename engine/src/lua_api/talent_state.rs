//! Talent tree interactive state (ranks purchased, selections, currency mappings).

use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Copy, Debug)]
pub struct SeededTalentConfig {
    pub id: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TalentLoadoutState {
    pub node_ranks: HashMap<u32, u32>,
    pub node_selections: HashMap<u32, u32>,
}

// INFERRED: class-local config IDs are derived from the stable spec IDs.
const CAMELOT_CONFIGS: &[SeededTalentConfig] = &[
    SeededTalentConfig { id: 1482 },
    SeededTalentConfig { id: 1484 },
    SeededTalentConfig { id: 1485 },
    SeededTalentConfig { id: 1486 },
    SeededTalentConfig { id: 1487 },
    SeededTalentConfig { id: 1488 },
    SeededTalentConfig { id: 1489 },
    SeededTalentConfig { id: 1490 },
    SeededTalentConfig { id: 1491 },
];

/// Loadouts that every specialization starts with. Made up: a character of the real
/// game has the loadouts that its player saved.
const SEEDED_LOADOUT_NAMES: [&str; 2] = ["Raid", "Mythic+"];

/// Config IDs are local to the class: 101 and 102 for its first specialization, and so on.
pub fn seeded_class_talent_configs(spec_id: u32) -> Vec<SeededTalentConfig> {
    if cfg!(feature = "client-wowforever") {
        return CAMELOT_CONFIGS
            .iter()
            .copied()
            .filter(|config| config.id as u32 == spec_id)
            .collect();
    }
    let Some(spec) = crate::specializations::spec_by_id(spec_id) else {
        return Vec::new();
    };
    let first = (spec.order_index as i32 + 1) * 100 + 1;
    (first..)
        .take(SEEDED_LOADOUT_NAMES.len())
        .map(|id| SeededTalentConfig { id })
        .collect()
}

pub fn default_class_talent_config_id(spec_id: u32) -> Option<i32> {
    seeded_class_talent_configs(spec_id)
        .first()
        .map(|config| config.id)
}

/// Specialization and place of a seeded config, within the class of `active_spec_id`.
fn seeded_config(active_spec_id: u32, config_id: i32) -> Option<(u32, usize)> {
    let class = crate::specializations::spec_by_id(active_spec_id)?.class_id;
    crate::specializations::specs_for_class(class).find_map(|spec| {
        let index = seeded_class_talent_configs(spec.id)
            .iter()
            .position(|config| config.id == config_id)?;
        Some((spec.id, index))
    })
}

fn build_currency_maps() -> (HashMap<u32, u32>, HashMap<u32, u32>) {
    let groups = build_group_currency_map();
    let nodes = build_node_currency_map(&groups);
    (groups, nodes)
}

fn initial_config_selection(active_spec_id: u32) -> (HashMap<u32, i32>, i32) {
    let selected = default_last_selected_config_ids(active_spec_id);
    let active = selected.get(&active_spec_id).copied().unwrap_or(1);
    (selected, active)
}

fn build_group_currency_map() -> HashMap<u32, u32> {
    use crate::traits::TRAIT_COND_DB;
    let mut map = HashMap::new();
    for (_, cond) in TRAIT_COND_DB.entries() {
        if cond.cond_type == 0 && cond.group_id != 0 && cond.currency_id != 0 {
            map.insert(cond.group_id, cond.currency_id);
        }
    }
    map
}

fn build_node_currency_map(group_currency_map: &HashMap<u32, u32>) -> HashMap<u32, u32> {
    use crate::traits::{TRAIT_NODE_DB, TRAIT_TREE_DB};
    let mut map = HashMap::new();
    for (&node_id, node) in TRAIT_NODE_DB.entries() {
        if !cfg!(feature = "client-wowforever") {
            if let Some(&(currency, _)) = crate::c_api::trait_rules::node_cost(node_id).first() {
                map.insert(node_id, currency);
            }
            continue;
        }
        if let Some(tree) = TRAIT_TREE_DB.get(&node.tree_id)
            && let [currency] = tree.currency_ids
        {
            map.insert(node_id, *currency);
            continue;
        }
        for &gid in node.group_ids {
            if let Some(&cid) = group_currency_map.get(&gid) {
                map.insert(node_id, cid);
                break;
            }
        }
    }
    map
}

pub(crate) fn tally_currency_spent(
    node_ranks: &HashMap<u32, u32>,
    node_currency_map: &HashMap<u32, u32>,
) -> HashMap<u32, u32> {
    let mut spent = HashMap::new();
    for (&node_id, &ranks) in node_ranks {
        if let Some(&currency_id) = node_currency_map.get(&node_id) {
            *spent.entry(currency_id).or_insert(0) += ranks;
        }
    }
    spent
}

pub(crate) fn detect_active_hero_subtree(node_selections: &HashMap<u32, u32>) -> Option<u32> {
    node_selections.values().find_map(|entry_id| {
        crate::traits::TRAIT_ENTRY_DB
            .get(entry_id)
            .and_then(|entry| (entry.sub_tree_id != 0).then_some(entry.sub_tree_id))
    })
}

fn default_last_selected_config_ids(active_spec_id: u32) -> HashMap<u32, i32> {
    if cfg!(feature = "client-wowforever") {
        return CAMELOT_CONFIGS
            .iter()
            .map(|config| (config.id as u32, config.id))
            .collect();
    }
    let class = crate::specializations::spec_by_id(active_spec_id).map(|spec| spec.class_id);
    class
        .into_iter()
        .flat_map(crate::specializations::specs_for_class)
        .filter_map(|spec| Some((spec.id, default_class_talent_config_id(spec.id)?)))
        .collect()
}

/// The build of a specialization's nth seeded loadout; the second one has the other hero tree.
fn default_loadout_state(spec_id: u32, level: u32, index: usize) -> TalentLoadoutState {
    if cfg!(feature = "client-wowforever") {
        return TalentLoadoutState::default();
    }
    crate::c_api::trait_rules::default_build(spec_id, level, index)
}

fn default_loadout_states_for_spec(
    active_spec_id: u32,
    level: u32,
) -> HashMap<i32, TalentLoadoutState> {
    seeded_class_talent_configs(active_spec_id)
        .iter()
        .enumerate()
        .map(|(index, config)| {
            (
                config.id,
                default_loadout_state(active_spec_id, level, index),
            )
        })
        .collect()
}

/// Talent tree interactive state.
pub struct TalentState {
    /// EMULATED Forever legacy grid inputs, separate from Retail trait data.
    pub forever: crate::c_api::forever_talents::ForeverTalentState,
    /// Supplied lifetime talent-award history; false means empty host history.
    /// Native acquisition and its relationship to level/current ranks are unknown.
    pub has_earned_talent_point: bool,
    /// Scenario input, not a native specialization eligibility rule.
    pub spec_selection_enabled: bool,
    /// Active spec ID for the current loadout state.
    pub active_spec_id: u32,
    /// Character level that the default builds were made for.
    pub level: u32,
    /// Spec currently loaded into the talent viewer surface.
    pub view_spec_id: Option<u32>,
    /// Talents of the view config (`Constants.TraitConsts.VIEW_TRAIT_CONFIG_ID`).
    pub view_loadout: TalentLoadoutState,
    /// Level that the view config was opened for.
    pub view_level: u32,
    /// Per-node purchased ranks: node_id → ranks_purchased (default 0).
    pub node_ranks: HashMap<u32, u32>,
    /// Per-node selected entry (for choice nodes): node_id → entry_id.
    pub node_selections: HashMap<u32, u32>,
    /// Group → currency mapping (built at init from cond_type=0 conditions).
    pub group_currency_map: HashMap<u32, u32>,
    /// Node → currency mapping (built at init from group membership).
    pub node_currency_map: HashMap<u32, u32>,
    /// Cached spent totals by currency for fast talent condition checks.
    pub currency_spent: HashMap<u32, u32>,
    /// Cached currently selected hero subtree, if any.
    pub active_hero_subtree_id: Option<u32>,
    /// Currently active seeded config for the active specialization.
    pub active_config_id: i32,
    /// Last selected seeded config per specialization.
    pub last_selected_config_id_by_spec_id: HashMap<u32, i32>,
    /// Whether the player can currently change talents. Drives
    /// `C_ClassTalents.CanChangeTalents`. Seeded true (out of combat,
    /// not in arena preparation). Flip off before firing combat enter
    /// events in tests.
    pub can_change_talents: bool,
    /// Whether the active specialization has a starter build. Drives
    /// `C_ClassTalents.GetHasStarterBuild`. Seeded from TraitTreeLoadout.
    pub has_starter_build: bool,
    /// Whether the active talent config is the starter build. Drives
    /// `C_ClassTalents.IsStarterBuildActive`. Seeded false.
    pub is_starter_build_active: bool,
    /// Working loadout state per config ID.
    pub config_states: HashMap<i32, TalentLoadoutState>,
    /// Committed loadout state per config ID.
    pub committed_config_states: HashMap<i32, TalentLoadoutState>,
    #[cfg(any(feature = "retail-12-1-5", feature = "client-wowforever"))]
    pub(crate) saved_loadouts: crate::c_api::class_talent_configs::SavedLoadouts,
}

impl TalentState {
    /// Build talent state with currency mappings derived from the trait databases.
    pub fn new() -> Self {
        Self::for_spec_id(if cfg!(feature = "client-wowforever") {
            1486
        } else {
            66
        })
    }

    /// Build talent state seeded for a specific specialization.
    /// INFERRED (R88h110): Camelot's 70707 catalog has one primary config per
    /// class, not a selectable specialization. Host input can still enable it.
    pub fn for_spec_id(active_spec_id: u32) -> Self {
        Self::for_spec_at_level(
            active_spec_id,
            crate::client_profile::DEFAULT_MAX_PLAYER_LEVEL as u32,
        )
    }

    pub fn for_spec_at_level(active_spec_id: u32, level: u32) -> Self {
        let (group_currency_map, node_currency_map) = build_currency_maps();
        let mut talents = Self::empty_for_spec(active_spec_id, level);
        talents.group_currency_map = group_currency_map;
        talents.node_currency_map = node_currency_map;
        if let Some(state) = talents
            .config_states
            .get(&talents.active_config_id)
            .cloned()
        {
            talents.apply_loadout_state(&state);
        }
        talents
    }

    fn empty_for_spec(active_spec_id: u32, level: u32) -> Self {
        let (last_selected_config_id_by_spec_id, active_config_id) =
            initial_config_selection(active_spec_id);
        let config_states = default_loadout_states_for_spec(active_spec_id, level);
        Self {
            forever: crate::c_api::forever_talents::ForeverTalentState::default(),
            has_earned_talent_point: crate::client_profile::LIVE_CHARACTER,
            spec_selection_enabled: !cfg!(feature = "client-wowforever"),
            active_spec_id,
            level,
            view_spec_id: None,
            view_loadout: TalentLoadoutState::default(),
            view_level: level,
            node_ranks: HashMap::new(),
            node_selections: HashMap::new(),
            group_currency_map: HashMap::new(),
            node_currency_map: HashMap::new(),
            currency_spent: HashMap::new(),
            active_hero_subtree_id: None,
            active_config_id,
            last_selected_config_id_by_spec_id,
            can_change_talents: true,
            has_starter_build: cfg!(feature = "client-retail")
                && crate::c_api::trait_rules::has_starter_build(active_spec_id),
            is_starter_build_active: false,
            config_states: config_states.clone(),
            committed_config_states: config_states,
            #[cfg(any(feature = "retail-12-1-5", feature = "client-wowforever"))]
            saved_loadouts: Default::default(),
        }
    }

    /// Specialization and place of one of the loadouts that every character starts with.
    pub(crate) fn seeded_config(&self, config_id: i32) -> Option<(u32, usize)> {
        if cfg!(feature = "client-wowforever") {
            return crate::specializations::spec_by_id(config_id as u32).map(|spec| (spec.id, 0));
        }
        seeded_config(self.active_spec_id, config_id)
    }

    pub(crate) fn seeded_config_spec(&self, config_id: i32) -> Option<u32> {
        self.seeded_config(config_id).map(|(spec, _)| spec)
    }

    pub(crate) fn seeded_config_name(&self, config_id: i32) -> Option<String> {
        let (spec, index) = self.seeded_config(config_id)?;
        let spec = crate::specializations::spec_by_id(spec)?;
        Some(format!("{} {}", spec.name, SEEDED_LOADOUT_NAMES[index]))
    }

    /// Working talents of the active config.
    pub(crate) fn active_working_state(&self) -> &TalentLoadoutState {
        static EMPTY: std::sync::LazyLock<TalentLoadoutState> =
            std::sync::LazyLock::new(TalentLoadoutState::default);
        self.config_states
            .get(&self.active_config_id)
            .unwrap_or(&EMPTY)
    }

    /// Replace the working talents of the active config.
    pub(crate) fn set_working_state(&mut self, state: &TalentLoadoutState) {
        self.apply_loadout_state(state);
        self.persist_active_loadout_state();
    }

    /// Replace the active config's talents as if the change had been applied already.
    pub(crate) fn set_applied_state(&mut self, state: &TalentLoadoutState) {
        self.set_working_state(state);
        self.committed_config_states
            .insert(self.active_config_id, state.clone());
    }

    /// Make the talents those of the character's class, specialization and level.
    /// Keeps what was changed in the loadouts of the class; true if anything changed.
    pub(crate) fn follow_character(&mut self, spec_id: u32, level: u32) -> bool {
        let class_of = |id| crate::specializations::spec_by_id(id).map(|spec| spec.class_id);
        let same_class = class_of(spec_id) == class_of(self.active_spec_id);
        if same_class && level == self.level {
            if spec_id == self.active_spec_id {
                return false;
            }
            self.switch_to_spec(spec_id);
            return true;
        }
        // Points depend on the level, and config IDs mean something else for another class,
        // so saved loadouts do not survive either change.
        let can_change = self.can_change_talents;
        *self = Self::for_spec_at_level(spec_id, level);
        self.can_change_talents = can_change;
        true
    }

    fn active_loadout_state(&self) -> TalentLoadoutState {
        TalentLoadoutState {
            node_ranks: self.node_ranks.clone(),
            node_selections: self.node_selections.clone(),
        }
    }

    fn apply_loadout_state(&mut self, state: &TalentLoadoutState) {
        self.node_ranks = state.node_ranks.clone();
        self.node_selections = state.node_selections.clone();
        self.currency_spent = tally_currency_spent(&self.node_ranks, &self.node_currency_map);
        self.active_hero_subtree_id = detect_active_hero_subtree(&self.node_selections);
    }

    fn persist_active_loadout_state(&mut self) {
        self.config_states
            .insert(self.active_config_id, self.active_loadout_state());
    }

    pub(crate) fn ensure_config_state(&mut self, config_id: i32) {
        if self.config_states.contains_key(&config_id) {
            return;
        }
        let (spec, index) = self
            .seeded_config(config_id)
            .unwrap_or((self.active_spec_id, 0));
        let default_state = default_loadout_state(spec, self.level, index);
        self.config_states.insert(config_id, default_state.clone());
        self.committed_config_states
            .insert(config_id, default_state);
    }

    /// Total points spent for a given currency across all nodes.
    pub fn spent_for_currency(&self, currency_id: u32) -> u32 {
        self.currency_spent.get(&currency_id).copied().unwrap_or(0)
    }

    /// Set a node's purchased rank and update cached currency totals.
    pub fn set_node_rank(&mut self, node_id: u32, new_rank: u32) {
        let old_rank = self.node_ranks.get(&node_id).copied().unwrap_or(0);
        if old_rank == new_rank {
            return;
        }

        if new_rank == 0 {
            self.node_ranks.remove(&node_id);
        } else {
            self.node_ranks.insert(node_id, new_rank);
        }

        if let Some(&currency_id) = self.node_currency_map.get(&node_id) {
            let entry = self.currency_spent.entry(currency_id).or_insert(0);
            if new_rank >= old_rank {
                *entry += new_rank - old_rank;
            } else {
                *entry -= old_rank - new_rank;
            }
            if *entry == 0 {
                self.currency_spent.remove(&currency_id);
            }
        }
        self.persist_active_loadout_state();
    }

    #[cfg(feature = "client-wowforever")]
    pub(crate) fn wipe_active_loadout(&mut self) {
        let empty = TalentLoadoutState::default();
        self.apply_loadout_state(&empty);
        self.persist_active_loadout_state();
        self.committed_config_states
            .insert(self.active_config_id, empty);
        if let Some(group) = self.forever.groups.get_mut(self.forever.current_group) {
            group.selected_ids.clear();
            group.tier_mask = 0;
        }
    }

    /// Clear all purchased ranks and cached spent totals.
    pub fn clear_ranks(&mut self) {
        self.node_ranks.clear();
        self.currency_spent.clear();
        self.persist_active_loadout_state();
    }

    /// Update a node's selected entry and refresh the cached hero subtree when relevant.
    pub fn set_node_selection(&mut self, node_id: u32, entry_id: Option<u32>) {
        let Some(entry_id) = entry_id else {
            self.deselect_node(node_id);
            return;
        };
        self.node_selections.insert(node_id, entry_id);
        if let Some(entry) = crate::traits::TRAIT_ENTRY_DB.get(&entry_id) {
            if entry.sub_tree_id != 0 {
                self.active_hero_subtree_id = Some(entry.sub_tree_id);
            }
        }
        self.persist_active_loadout_state();
    }

    fn deselect_node(&mut self, node_id: u32) {
        let removed_entry_id = self.node_selections.remove(&node_id);
        let removed_sub_tree = removed_entry_id
            .and_then(|eid| crate::traits::TRAIT_ENTRY_DB.get(&eid))
            .map(|entry| entry.sub_tree_id);
        let was_active = removed_sub_tree
            .zip(self.active_hero_subtree_id)
            .is_some_and(|(removed, active)| removed == active);
        if was_active {
            self.active_hero_subtree_id = detect_active_hero_subtree(&self.node_selections);
        }
        self.persist_active_loadout_state();
    }

    /// Return the currently selected hero subtree, if any.
    pub fn active_hero_subtree(&self) -> Option<u32> {
        self.active_hero_subtree_id
    }

    pub fn is_active_config(&self, config_id: i32) -> bool {
        config_id == self.active_config_id
    }

    pub fn has_staged_changes(&self, config_id: i32) -> bool {
        !self.staged_purchases(config_id).is_empty()
            || !self.staged_refunds(config_id).is_empty()
            || !self.staged_selection_swaps(config_id).is_empty()
    }

    pub fn staged_purchases(&self, config_id: i32) -> Vec<u32> {
        self.staged_rank_changes(config_id, |working, committed| working > committed)
    }

    pub fn staged_refunds(&self, config_id: i32) -> Vec<u32> {
        self.staged_rank_changes(config_id, |working, committed| working < committed)
    }

    pub fn staged_selection_swaps(&self, config_id: i32) -> Vec<u32> {
        let Some(working) = self.working_loadout_state(config_id) else {
            return Vec::new();
        };
        let Some(committed) = self.committed_loadout_state(config_id) else {
            return Vec::new();
        };

        selection_change_ids(working, committed)
            .into_iter()
            .filter(|node_id| {
                matches!(
                    (
                        working.node_selections.get(node_id),
                        committed.node_selections.get(node_id),
                    ),
                    (Some(working_entry), Some(committed_entry))
                        if working_entry != committed_entry
                )
            })
            .collect()
    }

    pub fn staged_cost_deltas(&self, config_id: i32) -> Vec<(u32, i32)> {
        let Some(working) = self.working_loadout_state(config_id) else {
            return Vec::new();
        };
        let Some(committed) = self.committed_loadout_state(config_id) else {
            return Vec::new();
        };

        let working_spent = tally_currency_spent(&working.node_ranks, &self.node_currency_map);
        let committed_spent = tally_currency_spent(&committed.node_ranks, &self.node_currency_map);

        currency_change_ids(&working_spent, &committed_spent)
            .into_iter()
            .filter_map(|currency_id| {
                let working_amount = working_spent.get(&currency_id).copied().unwrap_or(0) as i32;
                let committed_amount =
                    committed_spent.get(&currency_id).copied().unwrap_or(0) as i32;
                let delta = working_amount - committed_amount;
                (delta != 0).then_some((currency_id, delta))
            })
            .collect()
    }

    pub fn seed_camelot_primary_config(&mut self) {
        if self.forever.loaded_configs.is_empty() {
            self.forever
                .loaded_configs
                .push(crate::c_api::forever_talents::LoadedTraitConfig {
                    id: self.active_config_id,
                    is_combat: true,
                    combat_flags: 1,
                });
        }
    }

    pub fn switch_camelot_class(&mut self, spec_id: u32) {
        if self.active_spec_id == spec_id {
            self.seed_camelot_primary_config();
            return;
        }
        let legacy_ranks: Vec<_> = self
            .node_ranks
            .iter()
            .filter(|(id, _)| {
                crate::traits::TRAIT_NODE_DB
                    .get(id)
                    .is_some_and(|node| crate::c_api::forever_talents::legacy_tree(node.tree_id))
            })
            .map(|(&id, &rank)| (id, rank))
            .collect();
        let forever_state = std::mem::take(&mut self.forever);
        self.switch_to_spec(spec_id);
        self.forever = forever_state;
        self.forever.loaded_configs.clear();
        self.forever.current_group = 0;
        self.seed_camelot_primary_config();
        for (node, rank) in legacy_ranks {
            self.set_node_rank(node, rank);
        }
    }

    pub fn switch_to_spec(&mut self, spec_id: u32) {
        self.persist_active_loadout_state();
        let last_selected = self.last_selected_config_id_by_spec_id.clone();
        let can_change = self.can_change_talents;
        let config_states = self.config_states.clone();
        let committed_config_states = self.committed_config_states.clone();
        self.reseed_for_spec(spec_id);
        self.config_states.extend(config_states);
        self.committed_config_states.extend(committed_config_states);
        self.last_selected_config_id_by_spec_id
            .extend(last_selected);
        self.active_spec_id = spec_id;
        self.active_config_id = self
            .last_selected_config_id_by_spec_id
            .get(&spec_id)
            .copied()
            .or_else(|| default_class_talent_config_id(spec_id))
            .unwrap_or(self.active_config_id);
        if let Some(state) = self.config_states.get(&self.active_config_id).cloned() {
            self.apply_loadout_state(&state);
        }
        self.ensure_config_state(self.active_config_id);
        self.can_change_talents = can_change;
    }

    fn reseed_for_spec(&mut self, spec_id: u32) {
        #[cfg(any(feature = "retail-12-1-5", feature = "client-wowforever"))]
        let saved = std::mem::take(&mut self.saved_loadouts);
        *self = Self::for_spec_at_level(spec_id, self.level);
        #[cfg(any(feature = "retail-12-1-5", feature = "client-wowforever"))]
        {
            self.saved_loadouts = saved;
        }
    }

    pub fn initialize_view_loadout(&mut self, spec_id: u32) {
        self.view_spec_id = Some(spec_id);
    }

    pub fn switch_to_loadout(&mut self, spec_id: u32, config_id: i32) {
        self.persist_active_loadout_state();
        self.active_config_id = config_id;
        self.last_selected_config_id_by_spec_id
            .insert(spec_id, config_id);
        self.ensure_config_state(config_id);
        if let Some(state) = self.config_states.get(&config_id).cloned() {
            self.apply_loadout_state(&state);
        }
    }

    pub fn update_active_loadout_state(&mut self) {
        self.persist_active_loadout_state();
    }

    pub fn committed_loadout_state(&self, config_id: i32) -> Option<&TalentLoadoutState> {
        self.committed_config_states.get(&config_id)
    }

    pub fn working_loadout_state(&self, config_id: i32) -> Option<&TalentLoadoutState> {
        self.config_states.get(&config_id)
    }

    fn staged_rank_changes(
        &self,
        config_id: i32,
        include_node: impl Fn(u32, u32) -> bool,
    ) -> Vec<u32> {
        let Some(working) = self.working_loadout_state(config_id) else {
            return Vec::new();
        };
        let Some(committed) = self.committed_loadout_state(config_id) else {
            return Vec::new();
        };

        rank_change_ids(working, committed)
            .into_iter()
            .filter(|node_id| {
                let working_rank = working.node_ranks.get(node_id).copied().unwrap_or(0);
                let committed_rank = committed.node_ranks.get(node_id).copied().unwrap_or(0);
                include_node(working_rank, committed_rank)
            })
            .collect()
    }
}

fn rank_change_ids(working: &TalentLoadoutState, committed: &TalentLoadoutState) -> BTreeSet<u32> {
    working
        .node_ranks
        .keys()
        .chain(committed.node_ranks.keys())
        .copied()
        .collect()
}

fn selection_change_ids(
    working: &TalentLoadoutState,
    committed: &TalentLoadoutState,
) -> BTreeSet<u32> {
    working
        .node_selections
        .keys()
        .chain(committed.node_selections.keys())
        .copied()
        .collect()
}

fn currency_change_ids(
    working: &HashMap<u32, u32>,
    committed: &HashMap<u32, u32>,
) -> BTreeSet<u32> {
    working.keys().chain(committed.keys()).copied().collect()
}
