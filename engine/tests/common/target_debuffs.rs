//! Two debuffs for a test to put on its target. The engine starts a target without auras.
use wow_ui_sim::lua_api::WowLuaEnv;
use wow_ui_sim::lua_api::state::{AuraIcon, AuraInfo};

/// Cast at 0 on the clock of `GetTime`.
pub fn target_debuffs() -> Vec<AuraInfo> {
    vec![
        debuff("Weakened Armor", 113746, 136039, 15.0, 1, None, 1),
        debuff("Expose Weakness", 53338, 132090, 12.0, 2, Some("Magic"), 2),
    ]
}

pub fn seed_target_debuffs(env: &WowLuaEnv) {
    env.state().borrow_mut().target_auras = target_debuffs();
}

fn debuff(
    name: &str,
    spell_id: i32,
    icon: i32,
    duration: f64,
    applications: i32,
    dispel_type: Option<&str>,
    aura_instance_id: i32,
) -> AuraInfo {
    AuraInfo {
        name: name.to_string(),
        spell_id,
        icon: AuraIcon::FileId(icon),
        duration,
        expiration_time: duration,
        applications,
        source_unit: "target".to_string(),
        is_helpful: false,
        is_raid: false,
        is_nameplate_only: false,
        is_stealable: false,
        can_apply_aura: false,
        is_from_player_or_player_pet: false,
        dispel_type: dispel_type.map(str::to_string),
        aura_instance_id,
    }
}
