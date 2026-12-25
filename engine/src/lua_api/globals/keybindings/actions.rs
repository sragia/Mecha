//! Commands of the simulator, and stand-ins for the client's commands while the binding files
//! that declare them are not loaded.

use crate::client_profile::{ACTIVE, ClientProfile};
use crate::lua_api::script_helpers::{call_error_handler_state, run_script_state};
use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, Val};
use std::time::Instant;

/// A command, its category in the key binding panel and the Lua code that it runs.
pub(super) struct BindingAction {
    pub action: &'static str,
    pub category: &'static str,
    pub lua_code: &'static str,
}

/// Mists, Era and Anniversary load no vendor binding body, so this table calls the
/// functions of their `Bindings_Mists.xml` and `Bindings_Vanilla.xml`.
const CLASSIC_PANELS: bool = matches!(
    ACTIVE,
    ClientProfile::Mists | ClientProfile::Era | ClientProfile::Anniversary
);

const fn panel_code(classic: &'static str, modern: &'static str) -> &'static str {
    if CLASSIC_PANELS { classic } else { modern }
}

/// Keys of the simulator itself, for chords that have no binding of their own.
pub(super) fn simulator_command(state: &mut LuaState, chord: &str) -> Option<&'static str> {
    match chord {
        "CTRL-P" => {
            let commands = LuaApiMut::get_global_val(state, "SimCommands");
            matches!(commands, Val::Table(_)).then_some("TOGGLESIMCOMMANDS")
        }
        "CTRL-Q" => Some("QUIT"),
        _ => None,
    }
}

/// Run the stand-in of a command, if it has one.
pub(super) fn run(state: &mut LuaState, action: &str) {
    let Some(binding) = BINDING_ACTIONS.iter().find(|b| b.action == action) else {
        return;
    };
    let code = binding.lua_code;
    crate::logging::eprintln_elapsed(&format!("[keybind] {action} → {code}"));
    let started = Instant::now();
    match LuaApiMut::load_bytes(state, code.as_bytes(), action) {
        Ok(chunk) => {
            run_script_state(state, Val::Function(chunk.gc_ref()), &[]);
        }
        Err(error) => call_error_handler_state(state, &error.to_string()),
    }
    crate::logging::eprintln_elapsed(&format!(
        "[keybind] {action} executed in {:.1?}",
        started.elapsed()
    ));
}

pub(super) const BINDING_ACTIONS: &[BindingAction] = &[
    BindingAction {
        action: "OPENCHAT",
        category: "BINDING_HEADER_CHAT",
        lua_code: "ChatFrame_OpenChat(\"\")",
    },
    BindingAction {
        action: "ACTIONBUTTON1",
        category: "BINDING_HEADER_ACTIONBAR",
        lua_code: "ActionButtonDown(1) ActionButtonUp(1)",
    },
    BindingAction {
        action: "ACTIONBUTTON2",
        category: "BINDING_HEADER_ACTIONBAR",
        lua_code: "ActionButtonDown(2) ActionButtonUp(2)",
    },
    BindingAction {
        action: "ACTIONBUTTON3",
        category: "BINDING_HEADER_ACTIONBAR",
        lua_code: "ActionButtonDown(3) ActionButtonUp(3)",
    },
    BindingAction {
        action: "ACTIONBUTTON4",
        category: "BINDING_HEADER_ACTIONBAR",
        lua_code: "ActionButtonDown(4) ActionButtonUp(4)",
    },
    BindingAction {
        action: "ACTIONBUTTON5",
        category: "BINDING_HEADER_ACTIONBAR",
        lua_code: "ActionButtonDown(5) ActionButtonUp(5)",
    },
    BindingAction {
        action: "ACTIONBUTTON6",
        category: "BINDING_HEADER_ACTIONBAR",
        lua_code: "ActionButtonDown(6) ActionButtonUp(6)",
    },
    BindingAction {
        action: "ACTIONBUTTON7",
        category: "BINDING_HEADER_ACTIONBAR",
        lua_code: "ActionButtonDown(7) ActionButtonUp(7)",
    },
    BindingAction {
        action: "ACTIONBUTTON8",
        category: "BINDING_HEADER_ACTIONBAR",
        lua_code: "ActionButtonDown(8) ActionButtonUp(8)",
    },
    BindingAction {
        action: "ACTIONBUTTON9",
        category: "BINDING_HEADER_ACTIONBAR",
        lua_code: "ActionButtonDown(9) ActionButtonUp(9)",
    },
    BindingAction {
        action: "ACTIONBUTTON10",
        category: "BINDING_HEADER_ACTIONBAR",
        lua_code: "ActionButtonDown(10) ActionButtonUp(10)",
    },
    BindingAction {
        action: "ACTIONBUTTON11",
        category: "BINDING_HEADER_ACTIONBAR",
        lua_code: "ActionButtonDown(11) ActionButtonUp(11)",
    },
    BindingAction {
        action: "ACTIONBUTTON12",
        category: "BINDING_HEADER_ACTIONBAR",
        lua_code: "ActionButtonDown(12) ActionButtonUp(12)",
    },
    BindingAction {
        action: "TARGETNEARESTENEMY",
        category: "BINDING_HEADER_TARGETING",
        lua_code: "TargetUnit('enemy1')",
    },
    BindingAction {
        action: "TARGETSELF",
        category: "BINDING_HEADER_TARGETING",
        lua_code: "TargetUnit('player')",
    },
    BindingAction {
        action: "TARGETPARTYMEMBER1",
        category: "BINDING_HEADER_TARGETING",
        lua_code: "TargetUnit('party1')",
    },
    BindingAction {
        action: "TARGETPARTYMEMBER2",
        category: "BINDING_HEADER_TARGETING",
        lua_code: "TargetUnit('party2')",
    },
    BindingAction {
        action: "TARGETPARTYMEMBER3",
        category: "BINDING_HEADER_TARGETING",
        lua_code: "TargetUnit('party3')",
    },
    BindingAction {
        action: "TARGETPARTYMEMBER4",
        category: "BINDING_HEADER_TARGETING",
        lua_code: "TargetUnit('party4')",
    },
    BindingAction {
        action: "INTERACTTARGET",
        category: "BINDING_HEADER_TARGETING",
        lua_code: "",
    },
    BindingAction {
        action: "TOGGLEGAMEMENU",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: "ToggleGameMenu()",
    },
    BindingAction {
        action: "TOGGLEBACKPACK",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: "ToggleBackpack()",
    },
    BindingAction {
        action: "TOGGLEBAG1",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: "ToggleBag(4)",
    },
    BindingAction {
        action: "TOGGLEBAG2",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: "ToggleBag(3)",
    },
    BindingAction {
        action: "TOGGLEBAG3",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: "ToggleBag(2)",
    },
    BindingAction {
        action: "TOGGLEBAG4",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: "ToggleBag(1)",
    },
    BindingAction {
        action: "OPENALLBAGS",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: "ToggleAllBags()",
    },
    BindingAction {
        action: "TOGGLECHARACTER0",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: "ToggleCharacter(\"PaperDollFrame\")",
    },
    BindingAction {
        action: "TOGGLECHARACTER2",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: "ToggleCharacter(\"ReputationFrame\")",
    },
    BindingAction {
        action: "TOGGLESPELLBOOK",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: panel_code(
            "ToggleSpellBook(BOOKTYPE_SPELL)",
            "PlayerSpellsUtil.ToggleSpellBookFrame()",
        ),
    },
    // The Bindings XML of Wrath, Era and Anniversary has no such binding.
    #[cfg(not(any(
        feature = "client-wrath",
        feature = "client-era",
        feature = "client-anniversary"
    )))]
    BindingAction {
        action: "TOGGLEPROFESSIONBOOK",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: panel_code(
            "ToggleSpellBook(BOOKTYPE_PROFESSION)",
            "ToggleProfessionsBook()",
        ),
    },
    BindingAction {
        action: "TOGGLETALENTS",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: panel_code(
            "ToggleTalentFrame()",
            "PlayerSpellsUtil.ToggleClassTalentFrame()",
        ),
    },
    BindingAction {
        action: "TOGGLEACHIEVEMENT",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: "ToggleAchievementFrame()",
    },
    BindingAction {
        action: "TOGGLEQUESTLOG",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: "ToggleQuestLog()",
    },
    BindingAction {
        action: "TOGGLEWORLDMAP",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: "ToggleWorldMap()",
    },
    BindingAction {
        action: "TOGGLEGUILDTAB",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: "ToggleGuildFrame()",
    },
    BindingAction {
        action: "TOGGLESOCIAL",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: "if not FriendsFrame then C_AddOns.LoadAddOn('Blizzard_FriendsFrame') end if ToggleFriendsFrame then ToggleFriendsFrame() end",
    },
    BindingAction {
        action: "TOGGLEGROUPFINDER",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: "if not PVEFrame_ToggleFrame then C_AddOns.LoadAddOn('Blizzard_GroupFinder') end if PVEFrame_ToggleFrame then PVEFrame_ToggleFrame() end",
    },
    BindingAction {
        action: "TOGGLECOLLECTIONS",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: "ToggleCollectionsJournal()",
    },
    BindingAction {
        action: "TOGGLEENCOUNTERJOURNAL",
        category: "BINDING_HEADER_INTERFACE",
        lua_code: "ToggleEncounterJournal()",
    },
    BindingAction {
        action: "TOGGLESIMCOMMANDS",
        category: "BINDING_HEADER_OTHER",
        lua_code: "if SimCommands then SimCommands:Toggle() end",
    },
    BindingAction {
        action: "QUIT",
        category: "BINDING_HEADER_OTHER",
        lua_code: "Quit()",
    },
];
