//! Protected-call policy based on the community API tags; native membership is unknown.

use crate::lua_api::callstack::{Level, ThreadStack};
use crate::lua_api::globals::state_backed_queries::dispatch_event_now;
use crate::lua_api::methods::{
    borrow_state, borrow_state_mut, continue_as, create_string, registry_get, registry_set,
    registry_table_or_create, running_native_name, table_get, table_set,
};
use rilua::vm::closure::{Closure, RustClosure};
use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult, RustFn, Val};

const SET_TABLE_SECURITY_USAGE: &str = "Usage: SetTableSecurityOption(table, option)";

const PROTECTED: &[&str] = &[
    "AssistUnit",
    "AttackTarget",
    "C_CharacterServices.AssignPCTDistribution",
    "C_CharacterServices.AssignUpgradeDistribution",
    "C_CharacterServices.GetActiveCharacterUpgradeBoostType",
    "C_CharacterServices.GetActiveClassTrialBoostType",
    "C_CharacterServices.GetAutomaticBoost",
    "C_CharacterServices.GetAutomaticBoostCharacter",
    #[cfg(not(feature = "retail-12-1-5"))]
    "C_CharacterServices.GetCharacterServiceDisplayData",
    #[cfg(not(feature = "retail-12-1-5"))]
    "C_CharacterServices.GetCharacterServiceDisplayDataByVASType",
    #[cfg(not(feature = "retail-12-1-5"))]
    "C_CharacterServices.GetCharacterServiceDisplayInfo",
    #[cfg(not(feature = "retail-12-1-5"))]
    "C_CharacterServices.GetVASDistributions",
    #[cfg(not(feature = "retail-12-1-5"))]
    "C_CharacterServices.HasRequiredBoostForClassTrial",
    "C_CharacterServices.HasRequiredBoostForUnrevoke",
    "C_CharacterServices.SetAutomaticBoost",
    "C_CharacterServices.SetAutomaticBoostCharacter",
    "C_Club.CreateClub",
    "C_Club.KickMember",
    "C_Club.SetClubMemberNote",
    #[cfg(not(any(feature = "retail-12-1-5", feature = "client-wowforever")))]
    "C_CovenantSanctumUI.DepositAnima",
    "C_Debug.DashboardIsEnabled",
    "C_Debug.GetAllPortLocsForMap",
    "C_Debug.GetMapDebugObjects",
    "C_Debug.TeleportToMapDebugObject",
    "C_Debug.TeleportToMapLocation",
    "C_GuildInfo.Demote",
    "C_GuildInfo.Disband",
    "C_GuildInfo.Leave",
    "C_GuildInfo.Promote",
    "C_GuildInfo.SetLeader",
    "C_GuildInfo.SetNote",
    "C_GuildInfo.Uninvite",
    "C_Item.ConfirmBindOnUse",
    "C_Item.ConfirmNoRefundOnUse",
    "C_Item.UseItemByName",
    "C_ItemUpgrade.UpgradeItem",
    #[cfg(any(
        feature = "client-wrath",
        feature = "client-mists",
        feature = "client-era",
        feature = "client-anniversary"
    ))]
    "C_Macro.RunMacroText",
    #[cfg(not(feature = "retail-12-1-5"))]
    "C_MountJournal.ApplyMountEquipment",
    #[cfg(not(any(feature = "retail-12-1-5", feature = "client-wowforever")))]
    "C_Ping.SendMacroPing",
    #[cfg(not(feature = "client-wowforever"))]
    "C_Ping.TogglePingListener",
    "C_ReportSystem.SendReport",
    "CameraOrSelectOrMoveStart",
    "CameraOrSelectOrMoveStop",
    "CancelShapeshiftForm",
    "CastPetAction",
    "CastShapeshiftForm",
    "CastSpell",
    "CastSpellByID",
    "CastSpellByName",
    "ClearFocus",
    "ClearTarget",
    "CopyToClipboard",
    "DeleteGMTicket",
    "DestroyTotem",
    "FocusUnit",
    "ForceLogout",
    "ForceQuit",
    "GuildControlSetRank",
    "GuildControlSetRankFlag",
    "JoinRatedBattlefield",
    "LaunchURL",
    "Logout",
    "PetAggressiveMode",
    "PetAttack",
    "PetDefensiveMode",
    "PetFollow",
    "PetMoveTo",
    "PetPassiveMode",
    "PetWait",
    "PitchDownStart",
    "PitchDownStop",
    "PitchUpStart",
    "PitchUpStop",
    "PlaceRaidMarker",
    "PortGraveyard",
    "Quit",
    // Classic checks after the macro lookup, in `spell_macro_verbs::run_macro`.
    #[cfg(not(any(
        feature = "client-wrath",
        feature = "client-mists",
        feature = "client-era",
        feature = "client-anniversary"
    )))]
    "RunMacro",
    "RunMacroText",
    "SetMoveEnabled",
    "SetMultiCastSpell",
    "SetPartyAssignment",
    "SetRaidTarget",
    "SetSendMailCOD",
    "SetSendMailMoney",
    "SetTurnEnabled",
    "SpellStopCasting",
    "SpellStopTargeting",
    "SpellTargetItem",
    "SpellTargetUnit",
    "StartAttack",
    "StopMacro",
    "Stuck",
    "TargetDirectionEnemy",
    "TargetDirectionFinished",
    "TargetDirectionFriend",
    "TargetLastEnemy",
    "TargetLastFriend",
    "TargetLastTarget",
    "TargetNearest",
    "TargetNearestEnemy",
    "TargetNearestEnemyPlayer",
    "TargetNearestFriend",
    "TargetNearestFriendPlayer",
    "TargetNearestPartyMember",
    "TargetNearestRaidMember",
    "TargetPriorityHighlightEnd",
    "TargetPriorityHighlightStart",
    "TargetUnit",
    "TogglePetAutocast",
    "UseAction",
    "UseInventoryItem",
    // INFERRED from `C_Item.UseItemByName`. Only Wrath registers this global; the
    // other clients alias the member, which is in this list.
    #[cfg(feature = "client-wrath")]
    "UseItemByName",
];

const PROTECTED_MOVEMENT: &[&str] = &[
    "AscendStop",
    "DescendStop",
    "JumpOrAscendStart",
    "MoveAndSteerStart",
    "MoveAndSteerStop",
    "MoveBackwardStart",
    "MoveBackwardStop",
    "MoveForwardStart",
    "MoveForwardStop",
    "SitStandOrDescendStart",
    "StartAutoRun",
    "StopAutoRun",
    "StrafeLeftStart",
    "StrafeLeftStop",
    "StrafeRightStart",
    "StrafeRightStop",
    "ToggleAutoRun",
    "ToggleRun",
    "TurnLeftStart",
    "TurnLeftStop",
    "TurnOrActionStart",
    "TurnOrActionStop",
    "TurnRightStart",
    "TurnRightStop",
];

const NO_COMBAT: &[&str] = &[
    "C_EquipmentSet.UseEquipmentSet",
    "C_Item.IsItemInRange",
    // C_Map.OpenWorldMap applies this combat-only policy in its Rust handler.
    "C_PetJournal.SummonPetByGUID",
    "C_PetJournal.SummonRandomPet",
    "CancelSpellByName",
    "CancelUnitBuff",
    "CheckInteractDistance",
    "ClearOverrideBindings",
    "CreateMacro",
    "EditMacro",
    "LearnTalents",
    "PickupInventoryItem",
    "RemoveTalent",
    "SetBinding",
    "SetBindingClick",
    "SetBindingItem",
    "SetBindingMacro",
    "SetBindingSpell",
    "SetOverrideBinding",
    "SetOverrideBindingClick",
    "SetOverrideBindingItem",
    "SetOverrideBindingMacro",
    "SetOverrideBindingSpell",
    "SetRaidSubgroup",
    "SwapRaidSubgroup",
    "UnlearnSpecialization",
];

const SECURECALL_ORIGIN: &str = "__sim_protected_securecall_origin";
const ORIGINAL_SECURECALL: &str = "__sim_original_securecall";
const ORIGINAL_SECURECALLFUNCTION: &str = "__sim_original_securecallfunction";

fn securecall_with_origin(state: &mut LuaState) -> LuaResult<u32> {
    let original = registry_get(state, ORIGINAL_SECURECALL);
    call_recording_origin(state, original)
}

fn securecallfunction_with_origin(state: &mut LuaState) -> LuaResult<u32> {
    let original = registry_get(state, ORIGINAL_SECURECALLFUNCTION);
    call_recording_origin(state, original)
}

/// `A_Admin.RunSecure(fn, ...)`: test tools call `fn` with no taint on the stack.
/// Its results and errors reach the caller, whose taint is restored.
pub(crate) fn run_secure(state: &mut LuaState) -> LuaResult<u32> {
    if !matches!(state.stack_get(state.base), Val::Function(_)) || state.top == state.base {
        return Err(rilua::runtime_error("Usage: A_Admin.RunSecure(fn, ...)"));
    }
    let origin = registry_get(state, SECURECALL_ORIGIN);
    registry_set(state, SECURECALL_ORIGIN, Val::Nil);
    let start = state.base;
    let result = rilua::stdlib::taint::call_with_stack_taint(
        state,
        start,
        rilua::vm::callinfo::LUA_MULTRET,
        None,
    );
    registry_set(state, SECURECALL_ORIGIN, origin);
    result?;
    Ok((state.top - start) as u32)
}

/// Runs the original secure-call primitive in the place of the running function and records
/// the outermost tainted caller for `read_caller_origin` while it runs.
fn call_recording_origin(state: &mut LuaState, original: Val) -> LuaResult<u32> {
    let previous = registry_get(state, SECURECALL_ORIGIN);
    if previous == Val::Nil
        && let Some(origin) = rilua::api::stack_taint_origin(state).map(str::to_owned)
    {
        let origin = create_string(state, &origin);
        registry_set(state, SECURECALL_ORIGIN, origin);
    }
    let result = continue_as(state, original);
    registry_set(state, SECURECALL_ORIGIN, previous);
    result
}

/// Replaces `securecall`/`securecallfunction` with Rust wrappers around the
/// registered primitives; the name-accepting lookup stays in the primitive.
fn install_securecall_origin_wrappers(lua: &mut rilua::Lua) -> crate::Result<()> {
    let wrappers: [(&str, &str, RustFn); 2] = [
        ("securecall", ORIGINAL_SECURECALL, securecall_with_origin),
        (
            "securecallfunction",
            ORIGINAL_SECURECALLFUNCTION,
            securecallfunction_with_origin,
        ),
    ];
    for (name, key, wrapper) in wrappers {
        let original = crate::c_api::global_val(lua.state_mut(), name);
        if matches!(original, Val::Function(_)) {
            registry_set(lua.state_mut(), key, original);
            LuaApiMut::register_function(lua, name, wrapper)?;
        }
    }
    Ok(())
}

/// Taint provenance of the active stack, or the origin recorded by securecall.
fn read_caller_origin(state: &mut LuaState) -> Val {
    let origin = state.call_stack[..=state.ci]
        .iter()
        .rev()
        .find_map(|frame| frame.taint.clone());
    match origin {
        Some(origin) => create_string(state, &origin),
        None => registry_get(state, SECURECALL_ORIGIN),
    }
}

/// Bytes the native diagnostic buffer keeps, including the `()` suffix (WM38F).
const MAX_FUNCTION_NAME_BYTES: usize = 1023;

/// WM38F reason-0 check shared by Retail 12.1.5 `C_PingSecure` and guild requests.
/// A tainted caller is refused; outside reporter re-entry it is reported as
/// `ADDON_ACTION_FORBIDDEN(source, liveDebugName .. "()")`.
pub(crate) fn refuse_tainted_caller(state: &mut LuaState) -> LuaResult<bool> {
    let origin = read_caller_origin(state);
    if origin == Val::Nil {
        return Ok(false);
    }
    let reentered = borrow_state(state)?.restriction_report_active;
    if !reentered {
        report_refused_call(state, "ADDON_ACTION_FORBIDDEN", origin)?;
    }
    Ok(true)
}

/// Clean room request 100: a tainted `SetForbidden` has no effect and no returns.
/// Retail reports `ADDON_ACTION_FORBIDDEN` and Mists `ADDON_ACTION_BLOCKED`
/// (VERIFIED). PTR and Forever follow Retail, and the other Classic clients follow
/// Mists (INFERRED). Macro callers have no separate provenance here, so the
/// `MACRO_ACTION_*` events are not sent.
pub(crate) fn refuse_tainted_call(state: &mut LuaState) -> LuaResult<bool> {
    use crate::client_profile::{ACTIVE, ClientProfile};
    if rilua::api::state_is_secure(state) {
        return Ok(false);
    }
    let event = match ACTIVE {
        ClientProfile::Retail | ClientProfile::Ptr | ClientProfile::WowForever => {
            "ADDON_ACTION_FORBIDDEN"
        }
        _ => "ADDON_ACTION_BLOCKED",
    };
    if !borrow_state(state)?.restriction_report_active {
        let origin = read_caller_origin(state);
        report_refused_call(state, event, origin)?;
    }
    Ok(true)
}

fn report_refused_call(state: &mut LuaState, event: &str, origin: Val) -> LuaResult<()> {
    let function_name = read_live_function_name(state);
    let function_name = Val::Str(state.gc.intern_string(&function_name));
    borrow_state_mut(state)?.restriction_report_active = true;
    let dispatched = dispatch_event_now(state, event, &[origin, function_name]);
    borrow_state_mut(state)?.restriction_report_active = false;
    dispatched
}

/// The current function's Lua debug name plus `()`, or `UNKNOWN()`, cut to the buffer.
fn read_live_function_name(state: &LuaState) -> Vec<u8> {
    // A Lua function of Mecha can stand between the script and the running function.
    let stack = ThreadStack::running(state);
    let frame = match stack.levels_from(state.ci).first() {
        Some(Level::Native(frame)) => *frame,
        _ => state.ci,
    };
    let debug_name = stack
        .name_in_caller(frame)
        .map_or_else(|| "UNKNOWN".to_owned(), |(_, name)| name);
    let mut function_name = format!("{debug_name}()").into_bytes();
    function_name.truncate(MAX_FUNCTION_NAME_BYTES);
    function_name
}

pub(crate) fn protected_call_refused(
    state: &mut LuaState,
    name: &str,
    combat_only: bool,
) -> LuaResult<bool> {
    let origin = read_caller_origin(state);
    let refused = origin != Val::Nil && (!combat_only || borrow_state(state)?.in_combat_lockdown());
    if refused {
        let event = if combat_only {
            "ADDON_ACTION_BLOCKED"
        } else {
            "ADDON_ACTION_FORBIDDEN"
        };
        let function = create_string(state, &format!("{name}()"));
        dispatch_event_now(state, event, &[origin, function])?;
    }
    Ok(refused)
}

fn set_table_security(state: &mut LuaState) -> LuaResult<u32> {
    if refuse_tainted_caller(state)? {
        return Ok(0);
    }
    if let (Val::Table(_), Val::Num(option)) =
        (state.stack_get(state.base), state.stack_get(state.base + 1))
    {
        let is_integer = option.is_finite() && option.fract() == 0.0;
        let is_in_range = (0.0..=2.0).contains(&option);
        if is_integer && !is_in_range {
            return Err(rilua::runtime_error(SET_TABLE_SECURITY_USAGE));
        }
    }
    let original = registry_get(state, "__sim_original_settablesecurity");
    continue_as(state, original)
}

pub(crate) fn install(lua: &mut rilua::Lua) -> crate::Result<()> {
    install_table_security(lua)?;
    install_restrictions(lua.state_mut());
    install_securecall_origin_wrappers(lua)
}

fn install_table_security(lua: &mut rilua::Lua) -> LuaResult<()> {
    if crate::client_profile::ACTIVE.uses_secret_values() {
        let state = lua.state_mut();
        let key = state.gc.intern_string(b"settablesecurity");
        let original = state
            .gc
            .tables
            .get(state.global)
            .map(|table| table.get_str(key, &state.gc.string_arena))
            .unwrap_or(Val::Nil);
        if original != Val::Nil {
            registry_set(state, "__sim_original_settablesecurity", original);
            LuaApiMut::register_function(lua, "settablesecurity", set_table_security)?;
        }
    }
    Ok(())
}

// ── The check in front of protected functions ───────────────────────────────

/// The functions behind the check, by API name. The check cannot hold them itself: a copy for
/// the secure environment has no captured values.
const PROTECTED_ORIGINALS: &str = "__wow_protected_originals";

/// Put the check in front of every listed function that exists.
fn install_restrictions(state: &mut LuaState) {
    use crate::client_profile::{ACTIVE, ClientProfile, is_active_retail_12_1_5};
    let live_movement = is_active_retail_12_1_5() || ACTIVE == ClientProfile::WowForever;
    let movement = if live_movement {
        call_movement_function
    } else {
        call_protected_function
    };
    let groups: [(&[&str], RustFn); 3] = [
        (PROTECTED, call_protected_function),
        (NO_COMBAT, call_function_outside_combat),
        (PROTECTED_MOVEMENT, movement),
    ];
    for (names, checked) in groups {
        for name in names {
            // These Retail handlers parse required names before checking protection.
            let checks_itself = is_active_retail_12_1_5()
                && matches!(
                    *name,
                    "C_GuildInfo.Demote" | "C_GuildInfo.SetLeader" | "C_GuildInfo.Disband"
                );
            if !checks_itself {
                restrict(state, name, checked);
            }
        }
    }
}

fn restrict(state: &mut LuaState, name: &str, checked: RustFn) {
    let global = Val::Table(state.global);
    let (parent, member) = match name.split_once('.') {
        Some((namespace, member)) => (table_get(state, global, namespace), member),
        None => (global, name),
    };
    let original = table_get(state, parent, member);
    if !matches!(original, Val::Function(_)) {
        return;
    }
    let originals = registry_table_or_create(state, PROTECTED_ORIGINALS);
    table_set(state, originals, name, original);
    let closure = Closure::Rust(RustClosure::new(checked, name));
    let function = Val::Function(state.gc.alloc_closure(closure));
    table_set(state, parent, member, function);
}

/// The function behind the check, if `function` is such a check.
pub(crate) fn protected_original(state: &mut LuaState, function: Val) -> Option<Val> {
    let Val::Function(reference) = function else {
        return None;
    };
    let Some(Closure::Rust(closure)) = state.gc.closures.get(reference) else {
        return None;
    };
    let checks: [RustFn; 3] = [
        call_protected_function,
        call_function_outside_combat,
        call_movement_function,
    ];
    let is_check = checks
        .iter()
        .any(|check| std::ptr::fn_addr_eq(closure.func, *check));
    let name = is_check.then(|| closure.name.clone())?;
    let originals = registry_get(state, PROTECTED_ORIGINALS);
    Some(table_get(state, originals, &name))
}

fn call_protected_function(state: &mut LuaState) -> LuaResult<u32> {
    call_unless_refused(state, false)
}

fn call_function_outside_combat(state: &mut LuaState) -> LuaResult<u32> {
    call_unless_refused(state, true)
}

/// Clean-room 2026-12-20 item 14: the report has the name that the script calls it by.
fn call_movement_function(state: &mut LuaState) -> LuaResult<u32> {
    let origin = read_caller_origin(state);
    if origin == Val::Nil {
        return call_original(state);
    }
    let function = read_live_function_name(state);
    let function = Val::Str(state.gc.intern_string(&function));
    dispatch_event_now(state, "ADDON_ACTION_FORBIDDEN", &[origin, function])?;
    Ok(0)
}

fn call_unless_refused(state: &mut LuaState, combat_only: bool) -> LuaResult<u32> {
    let name = running_native_name(state);
    if protected_call_refused(state, &name, combat_only)? {
        return Ok(0);
    }
    call_original(state)
}

fn call_original(state: &mut LuaState) -> LuaResult<u32> {
    let name = running_native_name(state);
    let originals = registry_get(state, PROTECTED_ORIGINALS);
    let original = table_get(state, originals, &name);
    continue_as(state, original)
}
