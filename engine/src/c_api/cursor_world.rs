//! The world behind the UI as a place for the mouse: what is dropped there, its mouse scripts,
//! and the picture of what the cursor holds.

use crate::lua_api::WowLuaEnv;
use crate::lua_api::globals::inventory_verbs::cancel_cursor_payload;
use crate::lua_api::globals::state_backed_queries::dispatch_event_now;
use crate::lua_api::methods::{borrow_state, create_string};
use crate::lua_api::state::{CursorInfo, CursorItemOrigin, SimState};
use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult, Val};

impl WowLuaEnv {
    /// The left button let go of the held thing where no frame is.
    pub fn drop_cursor_on_world(&self) -> crate::Result<()> {
        drop_on_world(self.rilua_mut().state_mut())?;
        Ok(())
    }
}

/// An item of the player asks whether it shall be destroyed and stays on the cursor meanwhile.
/// Everything else goes: a spell from the action bar is gone, and an offer or copper goes back.
///
/// VERIFIED for the question: `DELETE_ITEM_CONFIRM` and its handler in Blizzard's
/// `EventImplementation.lua`. INFERRED: `questWarn` is 1 for an item of a quest.
pub(crate) fn drop_on_world(state: &mut LuaState) -> LuaResult<()> {
    let item_id = match &borrow_state(state)?.cursor_item {
        None => return Ok(()),
        Some(CursorInfo::Item {
            item_id,
            origin: CursorItemOrigin::Bag { .. } | CursorItemOrigin::Equipped { .. },
            ..
        }) => Some(*item_id),
        Some(_) => None,
    };
    let Some(item_id) = item_id else {
        cancel_cursor_payload(state)?;
        return Ok(());
    };
    let (name, quality, bonding, quest) = {
        let sim = borrow_state(state)?;
        let Some(item) = sim.item_info(item_id) else {
            return Ok(());
        };
        let quest = sim
            .container_item_quests
            .get(&item_id)
            .is_some_and(|quest| quest.is_quest_item || quest.quest_id.is_some());
        (item.name, item.quality, item.bonding, quest)
    };
    let name = create_string(state, name);
    dispatch_event_now(
        state,
        "DELETE_ITEM_CONFIRM",
        &[
            name,
            Val::Num(f64::from(quality)),
            Val::Num(f64::from(bonding)),
            Val::Num(f64::from(u8::from(quest))),
        ],
    )
}

/// `A_Admin.DropOnWorld()`: the mouse lets go of what the cursor holds where no frame is.
#[cfg(feature = "retail-12-2-0")]
pub(crate) fn drop_from_lua(state: &mut LuaState) -> LuaResult<u32> {
    use crate::lua_api::methods::borrow_state_mut;
    let set_over_world = |state: &LuaState, over: bool| {
        borrow_state_mut(state)
            .map(|mut sim| std::mem::replace(&mut sim.cursor_storage.over_world, over))
    };
    let before = set_over_world(state, true)?;
    let dropped = drop_on_world(state);
    set_over_world(state, before)?;
    dropped?;
    Ok(0)
}

pub use crate::lua_api::globals::real::cursor_presentation::pointer_texture;

/// The texture of the held thing; `None` for an empty cursor, or without a known picture.
pub fn held_icon(sim: &SimState) -> Option<String> {
    use crate::manifest_interface_data::get_texture_path;
    let of_file = |icon: u32| get_texture_path(icon).map(str::to_string);
    let of_spell = |spell: u32| of_file(crate::spells::get_spell(spell)?.icon_file_data_id);
    match sim.cursor_item.as_ref()? {
        CursorInfo::Action { spell_id, .. }
        | CursorInfo::Spell { spell_id }
        | CursorInfo::PetAction { spell_id, .. }
        | CursorInfo::Mount { spell_id, .. } => of_spell(*spell_id),
        CursorInfo::Talent { talent_id, .. } => {
            let selected = sim.talents.node_selections.get(talent_id).copied();
            of_spell(super::spell_id_for_talent(*talent_id, selected)?)
        }
        CursorInfo::Item { item_id, .. } | CursorInfo::ActionBar { item_id } => {
            of_file(sim.item_icon(*item_id)?)
        }
        CursorInfo::Macro { macro_index } => {
            let index = macro_index.checked_sub(1)? as usize;
            let icon = &sim.macros.get(index)?.icon;
            match crate::lua_api::globals::real::macro_getters::resolved_macro_icon(icon) {
                Some(file) => of_file(file),
                None => Some(icon.clone()).filter(|icon| !icon.is_empty()),
            }
        }
        CursorInfo::Money { copper } => {
            of_file(super::item_spell::coin_icon_for_amount(*copper as i64) as u32)
        }
        CursorInfo::EquipmentSet { set_id } => sim
            .equipment_manager
            .sets
            .iter()
            .find(|set| set.id == *set_id)
            .map(|set| set.icon.clone()),
        CursorInfo::Currency { currency_id } => {
            of_file(sim.currency_info.get(currency_id)?.icon_file_id)
        }
        CursorInfo::BattlePet { pet_id } => of_file(
            sim.world
                .pets
                .iter()
                .find(|pet| pet.pet_id == *pet_id)?
                .icon,
        ),
        CursorInfo::StablePet { .. } | CursorInfo::TransmogOutfit { .. } => None,
    }
}
