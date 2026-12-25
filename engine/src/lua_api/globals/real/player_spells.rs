//! What follows from the spells of the player's character on Retail: powers, action bar, events.
//!
//! `character_spells` says which spells and powers the character has. This file gives them to
//! the player and tells the interface about it. What a host supplied instead stays: a pool with
//! a maximum of its own, another primary power (both until the class changes), an action bar
//! that is not the one given here.

use crate::c_api::character_spells::{self, CharacterSpells, Power};
use crate::c_api::charge_state;
use crate::lua_api::SimState;
use crate::lua_api::game_data::default_action_bars;
use crate::lua_api::globals::state_backed_queries::dispatch_event_now;
use crate::lua_api::methods::{borrow_state_mut, create_string};
use crate::lua_api::state::SecondaryPowerState;
use crate::spell_power::power_type_name;
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};
use std::collections::{BTreeSet, HashMap};

// Enum.PowerType.
const MANA: i32 = 0;
const RAGE: i32 = 1;
const ENERGY: i32 = 3;

/// The simulator's example character, whose action bar is made by hand.
const EXAMPLE_SPECIALIZATION: u32 = 66;

/// First slots of the action bars in the order in which they are filled: the main bar, then
/// Action Bar 2 to 5 (MultiActionBars.lua). The client puts a newly learned spell on an action
/// bar as well, on the main bar or on Action Bar 2 (IconIntroAnimation.lua). INFERRED: the order,
/// and that the further bars are filled.
const FILLED_BARS: [u32; 5] = [1, 61, 49, 25, 37];
const BUTTONS_PER_BAR: u32 = 12;

type ActionBars = HashMap<u32, u32>;
type Pools = HashMap<i32, SecondaryPowerState>;

/// What this file gave the player last.
#[derive(Default)]
pub(crate) struct GivenSpells {
    character: Option<&'static CharacterSpells>,
    specialization: u32,
    /// Maximum of each power.
    maxima: HashMap<i32, i32>,
    primary_power: i32,
    bars: ActionBars,
    /// Bars that the player arranged, by specialization.
    own_bars: HashMap<u32, ActionBars>,
    untold: Changes,
}

/// Changes that the interface has not been told yet.
#[derive(Default)]
struct Changes {
    spells: bool,
    bars: bool,
    primary_power: bool,
    maxima: BTreeSet<i32>,
}

impl SimState {
    /// Give the example character its action bar and powers.
    pub(crate) fn seed_player_spells(&mut self) {
        self.given_spells.bars = self.action_bars.clone();
        // The seeded pool stands for any maximum: its fill level stays. On 12.2 mana comes back by
        // itself, and a character that rests has all of it.
        if cfg!(feature = "retail-12-2-0") {
            self.player.power = self.player.power_max;
        }
        self.given_spells.maxima = HashMap::from([(MANA, self.player.power_max)]);
        self.sync_spells();
        self.forget_spell_changes();
    }

    /// Let powers and action bar follow the character's class, race, level, specialization and
    /// talents. `sync_talents` does this as well.
    pub(crate) fn sync_spells(&mut self) {
        let now = character_spells::of(self);
        let before = self.given_spells.character.replace(now);
        if before.is_some_and(|before| std::ptr::eq(before, now)) {
            return;
        }
        self.given_spells.untold.spells = true;
        if let Some(before) = before {
            charge_state::follow_talents(self, before, now);
        }
        self.sync_powers(before, now);
        self.sync_action_bars(before, now);
    }

    /// Changes up to now are part of the start of the session.
    pub(crate) fn forget_spell_changes(&mut self) {
        self.given_spells.untold = Changes::default();
    }

    fn sync_powers(&mut self, before: Option<&CharacterSpells>, now: &CharacterSpells) {
        // The client shows these two apart from the powers of a class (UnitPowerMax: always 100).
        let powers = || {
            now.powers
                .iter()
                .filter(|power| power.maximum > 0 && power.kind < 20)
        };
        let mut pools = self.take_pools();
        let given = std::mem::take(&mut self.given_spells.maxima);
        let is_given = |kind: i32, pool: &SecondaryPowerState| given.get(&kind) == Some(&pool.max);
        if before.is_some_and(|before| before.class != now.class) {
            // What a host supplied belongs to the character of before.
            pools.retain(|&kind, pool| is_given(kind, pool));
            self.given_spells.primary_power = self.player.power_type;
        }
        pools.retain(|&kind, pool| {
            !is_given(kind, pool) || powers().any(|power| power.kind == kind)
        });
        for power in powers() {
            let old = pools.get(&power.kind).copied();
            let new = match old {
                Some(pool) if is_given(power.kind, &pool) => resized(pool, power),
                Some(host_supplied) => host_supplied,
                None => SecondaryPowerState {
                    current: power.start,
                    max: power.maximum,
                },
            };
            if old.is_none_or(|old| old.max != new.max) {
                self.given_spells.untold.maxima.insert(power.kind);
            }
            pools.insert(power.kind, new);
            self.given_spells.maxima.insert(power.kind, power.maximum);
        }
        self.given_spells.untold.primary_power |= self.put_pools(pools, now);
    }

    /// All pools of the player, the primary one included.
    fn take_pools(&mut self) -> Pools {
        let mut pools = std::mem::take(&mut self.player.secondary_powers);
        let primary = SecondaryPowerState {
            current: self.player.power,
            max: self.player.power_max,
        };
        pools.insert(self.player.power_type, primary);
        pools
    }

    /// Give the pools back with the primary power of the character's form or specialization.
    /// True if that power changed.
    fn put_pools(&mut self, mut pools: Pools, now: &CharacterSpells) -> bool {
        let primary = self.form_power().unwrap_or(now.primary_power);
        let changed = std::mem::replace(&mut self.given_spells.primary_power, primary) != primary;
        let player = &mut self.player;
        if changed {
            player.power_type = primary;
        }
        let pool = pools.remove(&player.power_type);
        player.power = pool.map_or(0, |pool| pool.current);
        player.power_max = pool.map_or(0, |pool| pool.max);
        player.secondary_powers = pools;
        changed
    }

    /// The primary power of a druid form. INFERRED from public server emulators: no client table
    /// has it.
    fn form_power(&self) -> Option<i32> {
        let form = self.shapeshift_forms.iter().find(|form| form.is_active)?;
        match form.spell_id {
            5487 | 9634 => Some(RAGE),
            768 => Some(ENERGY),
            783 => Some(MANA),
            _ => None,
        }
    }

    /// The player entered or left a form.
    pub(crate) fn select_form_power(&mut self) {
        let now = character_spells::of(self);
        let pools = self.take_pools();
        self.put_pools(pools, now);
    }

    /// Set one pool of the player; without a type the primary one. A type that the player lacks
    /// becomes the primary one, unless it is a secondary resource by nature.
    pub(crate) fn supply_player_power(&mut self, kind: Option<i32>, pool: SecondaryPowerState) {
        let player = &mut self.player;
        let kind = kind.unwrap_or(player.power_type);
        let is_secondary = kind > ENERGY || player.secondary_powers.contains_key(&kind);
        if kind != player.power_type && is_secondary {
            player.secondary_powers.insert(kind, pool);
            return;
        }
        if kind != player.power_type {
            let old = SecondaryPowerState {
                current: player.power,
                max: player.power_max,
            };
            player.secondary_powers.insert(player.power_type, old);
            player.power_type = kind;
        }
        player.power = pool.current;
        player.power_max = pool.max;
    }

    fn sync_action_bars(&mut self, before: Option<&CharacterSpells>, now: &CharacterSpells) {
        let specialization = self.player_specialization().map_or(0, |spec| spec.id);
        let is_own = self.action_bars != self.given_spells.bars;
        let old = self.action_bars.clone();
        if self.given_spells.specialization != specialization {
            // Every specialization has action bars of its own.
            let given = &mut self.given_spells;
            if is_own {
                given.own_bars.insert(given.specialization, old.clone());
            }
            given.bars = given_bars(specialization, now);
            let own = given.own_bars.remove(&specialization);
            self.action_bars = own.unwrap_or_else(|| given.bars.clone());
            given.specialization = specialization;
        } else if let Some(before) = before.filter(|_| is_own || self.in_world) {
            self.action_bars = self.updated_bars(before, now);
            if !is_own {
                self.given_spells.bars = self.action_bars.clone();
            }
        } else {
            self.given_spells.bars = given_bars(specialization, now);
            self.action_bars = self.given_spells.bars.clone();
        }
        self.given_spells.untold.bars |= self.action_bars != old;
    }

    /// The action bars after a change of talents or level, as in the client: another spell in
    /// the same place takes over the slot, a spell that is gone frees it, and a new spell goes
    /// to the first free slot.
    fn updated_bars(&self, before: &CharacterSpells, now: &CharacterSpells) -> ActionBars {
        let follow = |(&slot, &spell)| Some((slot, now.successor(before, spell)?));
        let mut bars: ActionBars = self.action_bars.iter().filter_map(follow).collect();
        let is_new = |spell: &u32| {
            !before.castable().any(|old| old == *spell) && !bars.values().any(|old| old == spell)
        };
        let new: Vec<u32> = now.castable().filter(is_new).collect();
        let is_free = |slot: &u32| !bars.contains_key(slot) && !self.has_special_action(*slot);
        let free: Vec<u32> = bar_slots().filter(is_free).collect();
        bars.extend(free.into_iter().zip(new));
        bars
    }

    /// The slot has something else than a spell.
    fn has_special_action(&self, slot: u32) -> bool {
        self.action_outfits.contains_key(&slot)
            || self.action_macros.contains_key(&slot)
            || self.action_collections.contains_key(&slot)
            || self.action_flyout_ids.contains_key(&slot)
    }
}

/// A pool with a new maximum: one that is full at rest keeps its fill level, the others keep
/// their amount.
fn resized(pool: SecondaryPowerState, power: &Power) -> SecondaryPowerState {
    let current = if power.starts_full && pool.max > 0 {
        (i64::from(pool.current) * i64::from(power.maximum) / i64::from(pool.max)) as i32
    } else {
        pool.current.min(power.maximum)
    };
    SecondaryPowerState {
        current,
        max: power.maximum,
    }
}

fn bar_slots() -> impl Iterator<Item = u32> {
    FILLED_BARS
        .into_iter()
        .flat_map(|first| first..first + BUTTONS_PER_BAR)
}

fn given_bars(specialization: u32, now: &CharacterSpells) -> ActionBars {
    if specialization == EXAMPLE_SPECIALIZATION {
        return default_action_bars();
    }
    bar_slots().zip(now.castable()).collect()
}

/// Tell the interface what changed since the last call. INFERRED: the order of the events.
pub(crate) fn publish_spell_changes(state: &mut LuaState) -> LuaResult<()> {
    let changes = std::mem::take(&mut borrow_state_mut(state)?.given_spells.untold);
    if changes.spells {
        dispatch_event_now(state, "SPELLS_CHANGED", &[])?;
    }
    if changes.bars {
        // Slot 0 means all slots.
        dispatch_event_now(state, "ACTIONBAR_SLOT_CHANGED", &[Val::Num(0.0)])?;
    }
    if changes.primary_power {
        let player = create_string(state, "player");
        dispatch_event_now(state, "UNIT_DISPLAYPOWER", &[player])?;
    }
    for kind in changes.maxima {
        let player = create_string(state, "player");
        let token = create_string(state, power_type_name(kind as i8));
        dispatch_event_now(state, "UNIT_MAXPOWER", &[player, token])?;
    }
    Ok(())
}
