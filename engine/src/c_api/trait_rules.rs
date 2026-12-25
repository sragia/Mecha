//! Rules of the trait trees: which nodes a build sees, may buy and has for free.
//!
//! The tables are the client's own (`sim_data::traits`, `sim_data::trait_rules`).
//! How the server combines them is INFERRED, but checked against two sources: with
//! these rules Blizzard's 40 starter builds (TraitTreeLoadout) and talent strings
//! exported from the live game spend exactly the points of a level 90 character
//! (34 class, 34 specialization, 13 per hero tree) without one invalid node.
use crate::lua_api::talent_state::TalentLoadoutState;
use crate::traits::{
    TRAIT_COND_DB, TRAIT_DEFINITION_DB, TRAIT_ENTRY_DB, TRAIT_NODE_DB, TRAIT_TREE_DB,
};
use crate::traits::{TraitCondInfo, TraitDefInfo, TraitEdgeInfo, TraitNodeInfo};
use sim_data::trait_rules::{
    CLASS_TREES, ENTRY_COSTS, LEVEL_SOURCES, NODE_COSTS, SPEC_SETS, STARTER_BUILDS,
};
use std::collections::HashMap;
use std::sync::LazyLock;

/// TraitConstantsDocumentation.lua `TraitNodeType`.
pub(crate) mod node_type {
    pub const TIERED: u32 = 1;
    pub const SELECTION: u32 = 2;
    pub const SUB_TREE_SELECTION: u32 = 3;
}

/// TraitConstantsDocumentation.lua `TraitConditionType`.
pub(crate) mod cond_type {
    pub const AVAILABLE: u32 = 0;
    pub const VISIBLE: u32 = 1;
    pub const GRANTED: u32 = 2;
    pub const DISPLAY_ERROR: u32 = 4;
    pub const RANKS_ALLOWED: u32 = 5;
}

/// TraitConstantsDocumentation.lua `TraitCondFlags`.
pub(crate) mod cond_flag {
    pub const IS_GATE: u32 = 1;
    pub const IS_ALWAYS_MET: u32 = 2;
    pub const IS_SUFFICIENT: u32 = 4;
}

/// TraitConstantsDocumentation.lua `TraitEdgeType`.
mod edge_type {
    pub const SUFFICIENT: u32 = 2;
    pub const REQUIRED: u32 = 3;
}

/// The player's level that opens hero talents: the first level with a hero point.
pub(crate) const HERO_TALENT_LEVEL: u32 = 71;

static GROUP_NODES: LazyLock<HashMap<u32, Vec<u32>>> = LazyLock::new(|| {
    let mut groups: HashMap<u32, Vec<u32>> = HashMap::new();
    for node in TRAIT_NODE_DB.values() {
        for &group in node.group_ids {
            groups.entry(group).or_default().push(node.id);
        }
    }
    groups
});

/// Entry to its node. No entry of the class trees belongs to two nodes.
static ENTRY_NODE: LazyLock<HashMap<u32, u32>> = LazyLock::new(|| {
    TRAIT_NODE_DB
        .values()
        .flat_map(|node| node.entry_ids.iter().map(|&entry| (entry, node.id)))
        .collect()
});

/// Outgoing edges: source node to (dependent node, edge).
static OUT_EDGES: LazyLock<HashMap<u32, Vec<(u32, &'static TraitEdgeInfo)>>> =
    LazyLock::new(|| {
        let mut out: HashMap<u32, Vec<_>> = HashMap::new();
        for node in TRAIT_NODE_DB.values() {
            for edge in node.edges {
                out.entry(edge.source_node_id)
                    .or_default()
                    .push((node.id, edge));
            }
        }
        out.values_mut()
            .for_each(|rows| rows.sort_by_key(|row| row.0));
        out
    });

pub(crate) fn class_tree(class: u32) -> Option<u32> {
    CLASS_TREES
        .iter()
        .find_map(|&(id, tree)| (id == class).then_some(tree))
}

pub(crate) fn spec_in_set(set: u32, spec: Option<u32>) -> bool {
    set == 0
        || spec.is_some_and(|spec| {
            SPEC_SETS
                .get(&set)
                .is_some_and(|specs| specs.contains(&spec))
        })
}

/// Points of a currency that a character of this level has in total.
pub(crate) fn budget(currency: u32, level: u32) -> u32 {
    LEVEL_SOURCES
        .get(&currency)
        .into_iter()
        .copied()
        .flatten()
        .filter(|(required, _)| *required <= level)
        .map(|(_, amount)| amount)
        .sum()
}

/// (currency, amount) of one rank of the node itself.
pub(crate) fn node_cost(node: u32) -> &'static [(u32, u32)] {
    NODE_COSTS.get(&node).copied().unwrap_or(&[])
}

pub(crate) fn entry_cost(entry: u32) -> &'static [(u32, u32)] {
    ENTRY_COSTS.get(&entry).copied().unwrap_or(&[])
}

pub(crate) fn out_edges(node: u32) -> &'static [(u32, &'static TraitEdgeInfo)] {
    OUT_EDGES.get(&node).map(Vec::as_slice).unwrap_or(&[])
}

pub(crate) fn is_choice(node: &TraitNodeInfo) -> bool {
    matches!(
        node.node_type,
        node_type::SELECTION | node_type::SUB_TREE_SELECTION
    )
}

/// A tiered node counts the ranks of all its entries. Talent strings exported from
/// the game write such a node as "fully ranked" at that sum, so it is `maxRanks` too.
pub(crate) fn max_ranks(node: &TraitNodeInfo) -> u32 {
    let mut ranks = node
        .entry_ids
        .iter()
        .filter_map(|id| TRAIT_ENTRY_DB.get(id))
        .map(|entry| entry.max_ranks);
    if node.node_type == node_type::TIERED {
        ranks.sum()
    } else {
        ranks.next().unwrap_or(1)
    }
}

/// The entry of a tiered node that the given rank belongs to, and the rank within it.
pub(crate) fn tiered_entry(node: &TraitNodeInfo, rank: u32) -> Option<(u32, u32)> {
    let mut left = rank.max(1);
    for &id in node.entry_ids {
        let ranks = TRAIT_ENTRY_DB.get(&id)?.max_ranks;
        if left <= ranks {
            return Some((id, left));
        }
        left -= ranks;
    }
    None
}

/// Entry of a subtree selection node to the hero tree it activates.
pub(crate) fn entry_sub_tree(entry: u32) -> Option<u32> {
    TRAIT_ENTRY_DB
        .get(&entry)
        .map(|entry| entry.sub_tree_id)
        .filter(|&id| id != 0)
}

/// A talent that a build has.
pub(crate) struct Talent {
    pub definition: &'static TraitDefInfo,
    /// Rank within the entry, from 1.
    pub rank: u32,
    pub points: TalentPoints,
}

/// What pays for a talent.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TalentPoints {
    Class,
    Specialization,
    Hero,
}

/// One set of choices, seen as a character of a specialization and level.
#[derive(Clone, Copy)]
pub(crate) struct Build<'a> {
    pub spec: Option<u32>,
    pub level: u32,
    pub loadout: &'a TalentLoadoutState,
}

impl Build<'_> {
    pub fn purchased(&self, node: u32) -> u32 {
        self.loadout.node_ranks.get(&node).copied().unwrap_or(0)
    }

    pub fn selection(&self, node: u32) -> Option<u32> {
        self.loadout.node_selections.get(&node).copied()
    }

    fn conds(node: &TraitNodeInfo, kind: u32) -> impl Iterator<Item = &'static TraitCondInfo> {
        node.cond_ids
            .iter()
            .chain(node.group_cond_ids)
            .filter_map(|id| TRAIT_COND_DB.get(id))
            .filter(move |cond| cond.cond_type == kind)
    }

    /// Points spent on the nodes of one node group.
    fn spent_in_group(&self, group: u32, currency: u32) -> u32 {
        GROUP_NODES
            .get(&group)
            .into_iter()
            .flatten()
            .map(|&node| self.spent_on(node, currency))
            .sum()
    }

    fn spent_on(&self, node: u32, currency: u32) -> u32 {
        let amount: u32 = node_cost(node)
            .iter()
            .filter(|(id, _)| currency == 0 || *id == currency)
            .map(|(_, amount)| amount)
            .sum();
        self.purchased(node) * amount
    }

    pub fn spent(&self, currency: u32) -> u32 {
        self.loadout
            .node_ranks
            .keys()
            .map(|&node| self.spent_on(node, currency))
            .sum()
    }

    /// How much a spending condition still lacks; None for other conditions.
    pub fn missing_points(&self, cond: &TraitCondInfo) -> Option<u32> {
        (cond.group_id != 0 && cond.spent_amount != 0).then(|| {
            cond.spent_amount
                .saturating_sub(self.spent_in_group(cond.group_id, cond.currency_id))
        })
    }

    pub fn is_met(&self, cond: &TraitCondInfo) -> bool {
        if cond.flags & cond_flag::IS_ALWAYS_MET != 0 {
            return true;
        }
        if !spec_in_set(cond.spec_set_id, self.spec) || cond.required_level > self.level {
            return false;
        }
        // INFERRED: the simulated character has finished none of these.
        if cond.quest_id != 0 || cond.achievement_id != 0 {
            return false;
        }
        if cond.group_id != 0 {
            return self.missing_points(cond).unwrap_or(0) == 0;
        }
        if cond.node_id != 0 {
            return TRAIT_NODE_DB
                .get(&cond.node_id)
                .is_some_and(|node| self.rank(node) >= cond.spent_amount.max(1));
        }
        if cond.entry_id != 0 {
            return self.has_entry(cond.entry_id);
        }
        cond.spent_amount == 0
    }

    /// The build has a rank in this entry of a node.
    fn has_entry(&self, entry: u32) -> bool {
        let Some(node) = ENTRY_NODE.get(&entry).and_then(|id| TRAIT_NODE_DB.get(id)) else {
            return false;
        };
        let rank = self.rank(node);
        if is_choice(node) {
            return rank > 0 && self.selection(node.id) == Some(entry);
        }
        // The ranks of a tiered node fill its entries in order.
        let before: u32 = node
            .entry_ids
            .iter()
            .take_while(|&&id| id != entry)
            .filter_map(|id| TRAIT_ENTRY_DB.get(id))
            .map(|entry| entry.max_ranks)
            .sum();
        rank > before
    }

    /// All conditions of the kind are met, or a sufficient one is; true without any.
    fn holds(&self, node: &TraitNodeInfo, kind: u32) -> bool {
        self.all_hold(Self::conds(node, kind))
    }

    fn all_hold<'c>(&self, conds: impl Iterator<Item = &'c TraitCondInfo>) -> bool {
        let (mut any, mut required, mut all_required_met) = (false, false, true);
        for cond in conds {
            any = true;
            let met = self.is_met(cond);
            if cond.flags & cond_flag::IS_SUFFICIENT != 0 {
                if met {
                    return true;
                }
            } else {
                required = true;
                all_required_met &= met;
            }
        }
        !any || (required && all_required_met)
    }

    pub fn is_visible(&self, node: &TraitNodeInfo) -> bool {
        self.holds(node, cond_type::VISIBLE)
    }

    pub fn is_available(&self, node: &TraitNodeInfo) -> bool {
        self.holds(node, cond_type::AVAILABLE)
    }

    /// A condition for other specs says nothing about this one: Moon Guardian (94598) has a
    /// condition for Guardian only, and Balance shares the node.
    pub fn is_display_error(&self, node: &TraitNodeInfo) -> bool {
        let mut own = Self::conds(node, cond_type::DISPLAY_ERROR)
            .filter(|cond| spec_in_set(cond.spec_set_id, self.spec))
            .peekable();
        own.peek().is_some() && !self.all_hold(own)
    }

    /// Ranks that the character has without paying.
    pub fn granted(&self, node: &TraitNodeInfo) -> u32 {
        let ranks = Self::conds(node, cond_type::GRANTED)
            .filter(|cond| self.is_met(cond))
            .map(|cond| cond.granted_ranks)
            .max()
            .unwrap_or(0);
        if ranks > 0 && self.is_visible(node) {
            ranks
        } else {
            0
        }
    }

    pub fn rank(&self, node: &TraitNodeInfo) -> u32 {
        (self.purchased(node.id) + self.granted(node)).min(max_ranks(node))
    }

    /// Entries of the node that the build has ranks in, with these ranks.
    pub fn entries(&self, node: &TraitNodeInfo) -> Vec<(u32, u32)> {
        let rank = self.rank(node);
        if rank == 0 {
            return Vec::new();
        }
        if node.node_type != node_type::TIERED {
            let entry = self.selection(node.id).or(node.entry_ids.first().copied());
            return entry.map(|entry| (entry, rank)).into_iter().collect();
        }
        // The ranks of a tiered node fill its entries in order.
        let mut left = rank;
        node.entry_ids
            .iter()
            .map_while(|&entry| {
                let ranks = TRAIT_ENTRY_DB.get(&entry)?.max_ranks.min(left);
                left -= ranks;
                (ranks > 0).then_some((entry, ranks))
            })
            .collect()
    }

    /// Every talent of the tree that the character has. Granted ranks count like bought ones.
    /// The first node of each hero tree has a granted rank, but only the chosen tree counts.
    pub fn talents(&self, tree: u32) -> Vec<Talent> {
        let Some(tree) = TRAIT_TREE_DB.get(&tree) else {
            return Vec::new();
        };
        let hero = self.active_hero_tree(tree.id);
        // A class tree lists the points of the class first, then those of the specialization.
        let class_points = tree.currency_ids.first();
        let points = |node: &TraitNodeInfo| match node_cost(node.id).first() {
            _ if node.sub_tree_id != 0 => TalentPoints::Hero,
            Some((currency, _)) if Some(currency) == class_points => TalentPoints::Class,
            _ => TalentPoints::Specialization,
        };
        tree.node_ids
            .iter()
            .filter_map(|id| TRAIT_NODE_DB.get(id))
            .filter(|node| node.sub_tree_id == 0 || Some(node.sub_tree_id) == hero)
            .filter(|node| self.is_visible(node))
            .flat_map(|node| {
                self.entries(node)
                    .into_iter()
                    .map(move |entry| (node, entry))
            })
            .filter_map(|(node, (entry, rank))| {
                let definition = TRAIT_ENTRY_DB.get(&entry)?.definition_id;
                Some(Talent {
                    definition: TRAIT_DEFINITION_DB.get(&definition)?,
                    rank,
                    points: points(node),
                })
            })
            .collect()
    }

    /// Ranks that the character's level opens, for nodes that open rank by rank.
    fn allowed_ranks(&self, node: &TraitNodeInfo) -> u32 {
        let mut limits = Self::conds(node, cond_type::RANKS_ALLOWED).peekable();
        if limits.peek().is_none() {
            return u32::MAX;
        }
        limits
            .filter(|cond| self.is_met(cond))
            .map(|cond| cond.granted_ranks)
            .max()
            .unwrap_or(0)
    }

    pub fn is_full(&self, node: &TraitNodeInfo) -> bool {
        self.rank(node) >= max_ranks(node)
    }

    fn source_is_full(&self, edge: &TraitEdgeInfo) -> bool {
        TRAIT_NODE_DB
            .get(&edge.source_node_id)
            .is_some_and(|source| self.is_full(source))
    }

    /// A node needs one fully ranked neighbour above it, and every required one.
    pub fn meets_edges(&self, node: &TraitNodeInfo) -> bool {
        let (mut choice, mut choice_met) = (false, false);
        for edge in node.edges {
            let relevant = matches!(edge.edge_type, edge_type::SUFFICIENT | edge_type::REQUIRED)
                && TRAIT_NODE_DB
                    .get(&edge.source_node_id)
                    .is_some_and(|source| self.is_visible(source));
            if !relevant {
                continue;
            }
            let met = self.source_is_full(edge);
            if edge.edge_type == edge_type::REQUIRED {
                if !met {
                    return false;
                }
            } else {
                choice = true;
                choice_met |= met;
            }
        }
        !choice || choice_met
    }

    pub fn can_afford(&self, node: u32) -> bool {
        node_cost(node).iter().all(|&(currency, amount)| {
            self.spent(currency) + amount <= budget(currency, self.level)
        })
    }

    pub fn can_purchase(&self, node: &TraitNodeInfo) -> bool {
        self.rank(node) < max_ranks(node).min(self.allowed_ranks(node))
            && self.is_visible(node)
            && self.is_available(node)
            && self.meets_edges(node)
            && self.can_afford(node.id)
    }

    /// Hero trees that the specialization can choose from, by ID.
    /// INFERRED: the order in which the client lists them is not known.
    /// Also below the level that opens them: Blizzard_HeroTalentsContainer.lua:143 and
    /// MainMenuBarMicroButtons.lua:800 compare the level themselves.
    pub fn hero_trees(&self, tree: u32) -> Vec<u32> {
        let unlocked = Build {
            spec: self.spec,
            level: u32::MAX,
            loadout: self.loadout,
        };
        let mut trees: Vec<_> = unlocked
            .hero_choice_node(tree)
            .into_iter()
            .flat_map(|node| node.entry_ids)
            .filter_map(|&entry| entry_sub_tree(entry))
            .collect();
        trees.sort_unstable();
        trees
    }

    fn hero_choice_node(&self, tree: u32) -> Option<&'static TraitNodeInfo> {
        TRAIT_TREE_DB
            .get(&tree)?
            .node_ids
            .iter()
            .filter_map(|id| TRAIT_NODE_DB.get(id))
            .find(|node| node.node_type == node_type::SUB_TREE_SELECTION && self.is_visible(node))
    }

    /// Hero tree chosen at the specialization's own selection node.
    pub fn active_hero_tree(&self, tree: u32) -> Option<u32> {
        let node = self.hero_choice_node(tree)?;
        self.selection(node.id).and_then(entry_sub_tree)
    }
}

/// A build that is being changed. Each step checks the rules first.
pub(crate) struct Editor<'a> {
    pub spec: Option<u32>,
    pub level: u32,
    pub loadout: &'a mut TalentLoadoutState,
}

impl Editor<'_> {
    pub fn build(&self) -> Build<'_> {
        Build {
            spec: self.spec,
            level: self.level,
            loadout: self.loadout,
        }
    }

    pub fn purchase(&mut self, node: &TraitNodeInfo) -> bool {
        // A choice node is bought by choosing one of its entries.
        if is_choice(node) && self.build().selection(node.id).is_none()
            || !self.build().can_purchase(node)
        {
            return false;
        }
        *self.loadout.node_ranks.entry(node.id).or_default() += 1;
        true
    }

    pub fn purchase_up_to(&mut self, node: &TraitNodeInfo, rank: u32) -> bool {
        let mut bought = false;
        while self.build().rank(node) < rank && self.purchase(node) {
            bought = true;
        }
        bought
    }

    /// Choose the entry, if one is given, and buy up to the rank as far as the rules allow.
    fn take(&mut self, node: &TraitNodeInfo, entry: Option<u32>, rank: u32) {
        if let Some(entry) = entry {
            self.select(node, entry);
        }
        self.purchase_up_to(node, rank);
    }

    pub fn select(&mut self, node: &TraitNodeInfo, entry: u32) -> bool {
        if !is_choice(node) || !node.entry_ids.contains(&entry) {
            return false;
        }
        let previous = self.loadout.node_selections.insert(node.id, entry);
        if self.build().rank(node) > 0 || self.purchase(node) {
            return true;
        }
        match previous {
            Some(previous) => self.loadout.node_selections.insert(node.id, previous),
            None => self.loadout.node_selections.remove(&node.id),
        };
        false
    }

    pub fn refund(&mut self, node: u32, ranks: u32) -> bool {
        let purchased = self.build().purchased(node);
        if purchased == 0 {
            return false;
        }
        if purchased <= ranks {
            self.loadout.node_ranks.remove(&node);
            self.loadout.node_selections.remove(&node);
        } else {
            self.loadout.node_ranks.insert(node, purchased - ranks);
        }
        true
    }

    /// Refund every node that lost its connection to the top of the tree.
    pub fn refund_disconnected(&mut self) {
        loop {
            let build = self.build();
            let lost: Vec<_> = self
                .loadout
                .node_ranks
                .keys()
                .copied()
                .filter(|id| {
                    TRAIT_NODE_DB
                        .get(id)
                        .is_some_and(|node| !build.meets_edges(node))
                })
                .collect();
            if lost.is_empty() {
                return;
            }
            for node in lost {
                self.refund(node, u32::MAX);
            }
        }
    }
}

/// Rows of Blizzard's starter build as (node, entry to choose, rank to reach).
fn starter_steps(spec: u32) -> impl Iterator<Item = (&'static TraitNodeInfo, Option<u32>, u32)> {
    let mut tiers: HashMap<u32, HashMap<u32, u32>> = HashMap::new();
    STARTER_BUILDS
        .get(&spec)
        .into_iter()
        .copied()
        .flatten()
        .filter_map(move |&(id, entry, rank)| {
            let node = TRAIT_NODE_DB.get(&id)?;
            // The ranks of a tiered node are listed per entry.
            let target = if node.node_type == node_type::TIERED {
                let ranks = tiers.entry(id).or_default();
                ranks.insert(entry, rank);
                ranks.values().sum()
            } else {
                rank
            };
            // Blizzard's data leaves the choice of a few nodes open.
            let entry = is_choice(node).then(|| match entry {
                0 => node.entry_ids[0],
                entry => entry,
            });
            Some((node, entry, target))
        })
}

fn has_step(build: &Build<'_>, node: &TraitNodeInfo, entry: Option<u32>, rank: u32) -> bool {
    build.rank(node) >= rank && (entry.is_none() || build.selection(node.id).is_some())
}

/// The next point that Blizzard's starter build would spend.
pub(crate) fn next_starter_purchase(build: &Build<'_>) -> Option<(u32, u32)> {
    let spec = build.spec?;
    starter_steps(spec)
        .find(|&(node, entry, rank)| {
            !has_step(build, node, entry, rank) && build.can_purchase(node)
        })
        .and_then(|(node, entry, _)| {
            let next = build.rank(node) + 1;
            let entry = entry.or_else(|| tiered_or_first_entry(node, next))?;
            Some((node.id, entry))
        })
}

pub(crate) fn tiered_or_first_entry(node: &TraitNodeInfo, rank: u32) -> Option<u32> {
    if node.node_type == node_type::TIERED {
        tiered_entry(node, rank)
            .map(|(entry, _)| entry)
            .or(node.entry_ids.last().copied())
    } else {
        node.entry_ids.first().copied()
    }
}

pub(crate) fn has_starter_build(spec: u32) -> bool {
    STARTER_BUILDS.contains_key(&spec)
}

/// A talent to have in a build: the node, and the entry if one is asked for.
type Wanted = (&'static TraitNodeInfo, Option<u32>);

/// The build that a new simulated character has: Blizzard's starter build of the
/// specialization, as far as the level's points go, and a hero tree.
/// Blizzard's data names no hero tree. INFERRED (made up): the `hero`th entry of the
/// selection node, with the first option at each of its choice nodes.
/// Some hero trees build on a talent that the starter build lacks, for example Fury's on
/// Thunder Clap or Bladestorm, and the game shows those hero talents in red. Such a talent
/// takes the place of the starter build's last point then (made up as well).
pub(crate) fn default_build(spec: u32, level: u32, hero: usize) -> TalentLoadoutState {
    let Some(tree) = crate::specializations::spec_by_id(spec)
        .and_then(|spec| class_tree(spec.class_id))
        .and_then(|tree| TRAIT_TREE_DB.get(&tree))
    else {
        return TalentLoadoutState::default();
    };
    let plain = starter_and_hero_build(spec, level, tree, hero, &[]);
    let build = Build {
        spec: Some(spec),
        level,
        loadout: &plain,
    };
    let required = missing_requirements(&build, tree);
    if required.is_empty() {
        plain
    } else {
        starter_and_hero_build(spec, level, tree, hero, &required)
    }
}

fn starter_and_hero_build(
    spec: u32,
    level: u32,
    tree: &'static crate::traits::TraitTreeInfo,
    hero: usize,
    required: &[Wanted],
) -> TalentLoadoutState {
    let mut loadout = TalentLoadoutState::default();
    let mut editor = Editor {
        spec: Some(spec),
        level,
        loadout: &mut loadout,
    };
    for (node, entry, rank) in starter_steps(spec) {
        // As soon as the build opens them; before that this does nothing.
        for &(node, entry) in required {
            editor.take(node, entry, 1);
        }
        let entry = required
            .iter()
            .find(|(other, _)| other.id == node.id)
            .and_then(|(_, entry)| *entry)
            .or(entry);
        editor.take(node, entry, rank);
    }
    if level >= HERO_TALENT_LEVEL {
        choose_hero_tree(&mut editor, tree, hero);
    }
    loadout
}

/// What the unmet requirements of the build's talents name. Only DisplayError conditions
/// can be unmet in a build that kept to the rules.
fn missing_requirements(
    build: &Build<'_>,
    tree: &'static crate::traits::TraitTreeInfo,
) -> Vec<Wanted> {
    let nodes = || {
        tree.node_ids
            .iter()
            .filter_map(|id| TRAIT_NODE_DB.get(id))
            .filter(|node| build.is_visible(node))
    };
    let mut wanted: Vec<Wanted> = Vec::new();
    let conds = nodes()
        .filter(|node| build.purchased(node.id) > 0 && build.is_display_error(node))
        .flat_map(|node| Build::conds(node, cond_type::DISPLAY_ERROR))
        .filter(|cond| spec_in_set(cond.spec_set_id, build.spec) && !build.is_met(cond));
    for cond in conds {
        let named = nodes().find_map(|node| {
            if cond.node_id != 0 {
                (node.id == cond.node_id).then_some((node, None))
            } else {
                node.entry_ids
                    .contains(&cond.entry_id)
                    .then_some((node, Some(cond.entry_id)))
            }
        });
        if let Some(named) = named
            && !wanted.iter().any(|(node, _)| node.id == named.0.id)
        {
            wanted.push(named);
        }
    }
    wanted
}

fn choose_hero_tree(
    editor: &mut Editor<'_>,
    tree: &'static crate::traits::TraitTreeInfo,
    hero: usize,
) {
    let Some(choice) = editor.build().hero_choice_node(tree.id) else {
        return;
    };
    let Some(&entry) = choice.entry_ids.get(hero).or(choice.entry_ids.first()) else {
        return;
    };
    editor.select(choice, entry);
    let mut nodes: Vec<_> = tree
        .node_ids
        .iter()
        .filter_map(|id| TRAIT_NODE_DB.get(id))
        .filter(|node| node.sub_tree_id != 0 && Some(node.sub_tree_id) == entry_sub_tree(entry))
        .collect();
    nodes.sort_by_key(|node| (node.pos_y, node.pos_x));
    // Repeat until nothing can be bought: a node may depend on a later one.
    loop {
        let mut bought = false;
        for node in &nodes {
            bought |= match (is_choice(node), node.entry_ids.first()) {
                (true, Some(&first)) if editor.build().rank(node) == 0 => {
                    editor.select(node, first)
                }
                _ => editor.purchase(node),
            };
        }
        if !bought {
            return;
        }
    }
}

/// Gates of a tree for this build: the unmet or met spending conditions that
/// lock whole rows, each at the first node (from the top left) it locks.
pub(crate) fn gates(build: &Build<'_>, tree: u32) -> Vec<(u32, u32)> {
    let mut first: HashMap<u32, &TraitNodeInfo> = HashMap::new();
    let nodes = TRAIT_TREE_DB
        .get(&tree)
        .map_or(&[][..], |tree| tree.node_ids);
    for node in nodes.iter().filter_map(|id| TRAIT_NODE_DB.get(id)) {
        if !build.is_visible(node) {
            continue;
        }
        let gates = Build::conds(node, cond_type::AVAILABLE)
            .filter(|cond| cond.flags & cond_flag::IS_GATE != 0);
        for cond in gates {
            let slot = first.entry(cond.id).or_insert(node);
            if (node.pos_y, node.pos_x) < (slot.pos_y, slot.pos_x) {
                *slot = node;
            }
        }
    }
    let mut gates: Vec<_> = first
        .into_iter()
        .map(|(cond, node)| (node.id, cond))
        .collect();
    gates.sort_unstable_by_key(|&(_, cond)| cond);
    gates
}
