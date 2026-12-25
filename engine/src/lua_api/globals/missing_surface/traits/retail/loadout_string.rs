//! Talent strings: the format of ClassTalentImportExport.lua and ExportUtil.lua.
//!
//! Six bits per character, lowest bit first. Header: version (8), specialization (16),
//! tree hash (16 x 8). Then for each node of the tree by ascending ID: has ranks;
//! bought (not only granted); partly ranked (+6 bits ranks); choice (+2 bits entry).
use super::*;
use crate::traits::TraitTreeInfo;

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const BITS_PER_CHAR: usize = 6;
/// Strings exported from the game start with this; checked against 12.1.7 ones.
const VERSION: u32 = 2;
const VERSION_BITS: usize = 8;
const SPEC_BITS: usize = 16;
const HASH_BITS: usize = 128;
const RANK_BITS: usize = 6;
const CHOICE_BITS: usize = 2;

#[derive(Default)]
struct BitWriter(Vec<bool>);

impl BitWriter {
    fn put(&mut self, value: u32, width: usize) {
        self.0.extend((0..width).map(|bit| value >> bit & 1 == 1));
    }

    fn text(&self) -> String {
        self.0
            .chunks(BITS_PER_CHAR)
            .map(|bits| {
                let index = bits
                    .iter()
                    .enumerate()
                    .fold(0, |sum, (bit, &set)| sum | usize::from(set) << bit);
                ALPHABET[index] as char
            })
            .collect()
    }
}

struct BitReader {
    bits: Vec<bool>,
    at: usize,
}

impl BitReader {
    fn new(text: &str) -> Result<Self, String> {
        let mut bits = Vec::with_capacity(text.len() * BITS_PER_CHAR);
        for byte in text.trim().bytes() {
            let index = ALPHABET
                .iter()
                .position(|&letter| letter == byte)
                .ok_or("not a talent string: unknown character")?;
            bits.extend((0..BITS_PER_CHAR).map(|bit| index >> bit & 1 == 1));
        }
        Ok(Self { bits, at: 0 })
    }

    fn take(&mut self, width: usize) -> Result<u32, String> {
        let end = self.at + width;
        let bits = self
            .bits
            .get(self.at..end)
            .ok_or("the talent string is too short")?;
        self.at = end;
        Ok(bits
            .iter()
            .enumerate()
            .fold(0, |sum, (bit, &set)| sum | u32::from(set) << bit))
    }

    fn flag(&mut self) -> Result<bool, String> {
        Ok(self.take(1)? == 1)
    }

    /// Only padding may follow the last node.
    fn finish(self) -> Result<(), String> {
        let rest = &self.bits[self.at..];
        if rest.len() < BITS_PER_CHAR && !rest.contains(&true) {
            Ok(())
        } else {
            Err("the talent string does not fit this version of the talent tree".into())
        }
    }
}

fn encode(build: &Build<'_>, spec: u32, tree: &TraitTreeInfo) -> String {
    let mut out = BitWriter::default();
    out.put(VERSION, VERSION_BITS);
    out.put(spec, SPEC_BITS);
    (0..HASH_BITS / 8).for_each(|_| out.put(0, 8));
    for node in tree.node_ids.iter().filter_map(|id| TRAIT_NODE_DB.get(id)) {
        encode_node(&mut out, build, node);
    }
    out.text()
}

fn encode_node(out: &mut BitWriter, build: &Build<'_>, node: &TraitNodeInfo) {
    let purchased = build.purchased(node.id);
    let selected = build.rank(node) > 0;
    out.put(u32::from(selected), 1);
    if !selected {
        return;
    }
    out.put(u32::from(purchased > 0), 1);
    if purchased == 0 {
        return;
    }
    let partial = purchased != trait_rules::max_ranks(node);
    out.put(u32::from(partial), 1);
    if partial {
        out.put(purchased, RANK_BITS);
    }
    let choice = trait_rules::is_choice(node);
    out.put(u32::from(choice), 1);
    if choice {
        let entry = build.selection(node.id);
        let index = node.entry_ids.iter().position(|&id| Some(id) == entry);
        out.put(index.unwrap_or(0) as u32, CHOICE_BITS);
    }
}

fn decode(text: &str) -> Result<(u32, TalentLoadoutState), String> {
    let mut input = BitReader::new(text)?;
    let version = input.take(VERSION_BITS)?;
    if version != VERSION {
        return Err(format!(
            "talent string version {version}, expected {VERSION}"
        ));
    }
    let spec = input.take(SPEC_BITS)?;
    let tree = class_talent_tree_for_spec(spec)
        .and_then(|tree| TRAIT_TREE_DB.get(&tree))
        .ok_or_else(|| format!("the talent string is for unknown specialization {spec}"))?;
    // The game's own hash cannot be checked, see `get_tree_hash`.
    (0..HASH_BITS / 8).try_for_each(|_| input.take(8).map(drop))?;
    let mut loadout = TalentLoadoutState::default();
    for node in tree.node_ids.iter().filter_map(|id| TRAIT_NODE_DB.get(id)) {
        decode_node(&mut input, node, &mut loadout)?;
    }
    input.finish()?;
    check_visible(spec, &loadout)?;
    Ok((spec, loadout))
}

fn decode_node(
    input: &mut BitReader,
    node: &TraitNodeInfo,
    loadout: &mut TalentLoadoutState,
) -> Result<(), String> {
    let mismatch = || {
        format!(
            "the talent string does not fit this version of the talent tree (node {})",
            node.id
        )
    };
    if !input.flag()? || !input.flag()? {
        return Ok(());
    }
    let max = trait_rules::max_ranks(node);
    let ranks = if input.flag()? {
        input.take(RANK_BITS)?
    } else {
        max
    };
    let choice = input.flag()?;
    if ranks == 0 || ranks > max || choice != trait_rules::is_choice(node) {
        return Err(mismatch());
    }
    if choice {
        let index = input.take(CHOICE_BITS)? as usize;
        let entry = *node.entry_ids.get(index).ok_or_else(mismatch)?;
        loadout.node_selections.insert(node.id, entry);
    }
    loadout.node_ranks.insert(node.id, ranks);
    Ok(())
}

/// A string of an older tree can still parse, but then gives nodes of other specializations.
fn check_visible(spec: u32, loadout: &TalentLoadoutState) -> Result<(), String> {
    let build = Build {
        spec: Some(spec),
        level: u32::MAX,
        loadout,
    };
    let hidden = loadout
        .node_ranks
        .keys()
        .filter_map(|id| TRAIT_NODE_DB.get(id))
        .find(|node| !build.is_visible(node));
    match hidden {
        Some(node) => Err(format!(
            "the talent string does not fit this version of the talent tree (node {} is not in it)",
            node.id
        )),
        None => Ok(()),
    }
}

pub(super) fn generate(state: &mut LuaState) -> LuaResult<u32> {
    let config = i32::from_stack(state, 1)?;
    let text = {
        let sim = borrow_state(state)?;
        let build = build_for(&sim, config);
        build
            .spec
            .and_then(|spec| Some((spec, TRAIT_TREE_DB.get(&class_talent_tree_for_spec(spec)?)?)))
            .map(|(spec, tree)| encode(&build, spec, tree))
            .unwrap_or_default()
    };
    let text = create_string(state, &text);
    state.push(text);
    Ok(1)
}

/// `A_Admin.ImportTalentLoadout(text)`: become the specialization of a talent string and
/// have its talents. Returns true, or false and the reason; nothing changes then.
pub(crate) fn import_admin_loadout(state: &mut LuaState) -> LuaResult<u32> {
    let text = String::from_stack(state, 1)?;
    let spec_and_loadout = decode(&text).and_then(|(spec, loadout)| {
        crate::specializations::spec_by_id(spec)
            .map(|spec| (spec, loadout))
            .ok_or_else(|| format!("unknown specialization {spec}"))
    });
    let (spec, loadout) = match spec_and_loadout {
        Ok(found) => found,
        Err(reason) => {
            let reason = create_string(state, &reason);
            state.push(Val::Bool(false));
            state.push(reason);
            return Ok(2);
        }
    };
    crate::lua_api::globals::admin::change_player_class(state, spec.class_id as i32)?;
    let index = spec.order_index as i32 + 1;
    crate::lua_api::globals::admin_spec::change_specialization(state, index)?;
    {
        let mut sim = borrow_state_mut(state)?;
        sim.talents.set_applied_state(&loadout);
        sim.sync_spells();
    }
    publish_talent_switch(state);
    state.push(Val::Bool(true));
    Ok(1)
}
