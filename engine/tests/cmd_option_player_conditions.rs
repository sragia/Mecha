//! The conditions of `SecureCmdOptionParse` about the player, the group and the extra bars.
#![cfg(feature = "client-retail")]

use wow_ui_sim::lua_api::{SimState, WowLuaEnv};

fn env() -> WowLuaEnv {
    WowLuaEnv::new().expect("create env")
}

#[track_caller]
fn check(env: &WowLuaEnv, conditions: &[(&str, bool)]) {
    for (condition, expected) in conditions {
        let lua = format!("return SecureCmdOptionParse('[{condition}]yes;no')");
        let actual: String = env.eval(&lua).expect("parse the option");
        assert_eq!(actual == "yes", *expected, "[{condition}]");
    }
}

/// The condition does not hold, then `change` makes it hold.
#[track_caller]
fn turns_on(condition: &str, change: fn(&mut SimState)) {
    let env = env();
    check(
        &env,
        &[(condition, false), (&format!("no{condition}"), true)],
    );
    change(&mut env.state().borrow_mut());
    check(
        &env,
        &[(condition, true), (&format!("no{condition}"), false)],
    );
}

#[test]
fn the_extra_bars_are_those_of_their_functions() {
    turns_on("overridebar", |sim| sim.has_override_action_bar = true);
    turns_on("possessbar", |sim| {
        sim.action_bar_state.possess_bar_visible = true
    });
    turns_on("extrabar", |sim| {
        sim.extra_action_button.spell_id = Some(6603)
    });
    turns_on("canexitvehicle", |sim| sim.player.on_taxi = true);
}

#[test]
fn a_pet_battle_ends_with_its_last_phase() {
    turns_on("petbattle", |sim| sim.pet_battles.battle_state = 3);
    let env = env();
    env.state().borrow_mut().pet_battles.battle_state = 6;
    check(&env, &[("petbattle", false)]);
}

#[test]
fn pvp_talents_need_a_match_or_war_mode() {
    let env = env();
    env.exec("A_Admin.SetPlayerLevel(90)").unwrap();
    check(&env, &[("pvpcombat", false)]);
    env.state().borrow_mut().war_mode.active = true;
    check(&env, &[("pvpcombat", true)]);
    {
        let mut sim = env.state().borrow_mut();
        sim.world.in_instance = true;
        sim.world.instance_type = "party".into();
    }
    check(&env, &[("pvpcombat", false)]);
    env.state().borrow_mut().world.instance_type = "arena".into();
    check(&env, &[("pvpcombat", true)]);
}

#[test]
fn a_pet_has_a_name() {
    let env = env();
    env.state().borrow_mut().pet.name = Some("Rex".into());
    check(
        &env,
        &[("pet", false), ("pet:Rex", false), ("nopet:Rex", true)],
    );
    env.state().borrow_mut().pet.icon = Some("Interface\\Icons\\X".into());
    check(
        &env,
        &[
            ("pet", true),
            ("pet:rex", true),
            ("pet:Fluffy/Rex", true),
            ("pet:Fluffy", false),
        ],
    );
}

#[test]
fn the_party_is_the_others_and_the_raid_everybody() {
    let env = env();
    env.state().borrow_mut().party_group_active = false;
    check(
        &env,
        &[
            ("@player,party", false),
            ("@party1,party", false),
            ("@player,raid", false),
        ],
    );
    env.state().borrow_mut().party_group_active = true;
    env.exec("assert(UnitInParty('party1') and not UnitInRaid('party1'))")
        .unwrap();
    check(
        &env,
        &[
            ("@party1,party", true),
            ("@player,party", false),
            ("@party1,raid", false),
            ("party", false),
        ],
    );
}

#[test]
fn a_house_has_places() {
    let env = env();
    check(&env, &[("house", false), ("house:plot", false)]);
    env.state().borrow_mut().housing.inside_owned_plot = true;
    check(
        &env,
        &[
            ("house", true),
            ("house:plot", true),
            ("house:inside", false),
            ("house:editor/plot", true),
        ],
    );
}
