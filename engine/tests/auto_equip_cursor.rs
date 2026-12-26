#![cfg(any(feature = "client-retail", feature = "client-wowforever"))]

use wow_ui_sim::lua_api::state::BagItem;

fn item(item_id: u32) -> BagItem {
    BagItem {
        owned_identity: None,
        item_id,
        stack_count: 1,
        hyperlink: None,
        durability: None,
        applied_transmog: None,
    }
}

#[test]
fn character_model_drag_auto_equips_compatible_items() {
    let ui = wow_ui_sim::blizzard_ui_sync::default_cache_addons_path().unwrap();
    let (env, _) = crate::common::blizzard_addon_harness::build_blizzard_addon_closure_env(
        &ui, &["Blizzard_SharedXML"], &[],
    );
    env.state().borrow_mut().player.equipped_items.clear();
    // On 12.2 the first two ask before they bind, so items that are bound already take their part.
    let bound = cfg!(feature = "retail-12-2-0");
    let items = if bound {
        [(204084, 16), (200155, 17)]
    } else {
        [(25, 16), (876, 17)]
    };
    for (item_id, expected_slot) in items {
        env.state().borrow_mut().bag_items.insert((0, 1), item(item_id));
        env.exec("C_Container.PickupContainerItem(0, 1); assert(C_PaperDollInfo.CanAutoEquipCursorItem()); CharacterModelSceneMixin:OnReceiveDrag(); assert(not CursorHasItem())").unwrap();
        assert_eq!(env.state().borrow().player.equipped_items.get(&expected_slot).unwrap().item_id, item_id);
    }
    env.state().borrow_mut().bag_items.insert((0, 1), item(6948));
    env.exec("C_Container.PickupContainerItem(0, 1); assert(not C_PaperDollInfo.CanAutoEquipCursorItem()); AutoEquipCursorItem()").unwrap();
    // On 12.2 a refused drop clears the cursor.
    let held: bool = env.eval("return CursorHasItem()").unwrap();
    assert_eq!(held, !bound);
}
