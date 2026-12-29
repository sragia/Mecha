//! Key bindings: the commands of the binding files, the keys bound to them and the overrides
//! that frames put on keys for a time.

use crate::key_names::{KeyChord, Modifier};
use std::collections::{HashMap, HashSet};

/// The names of `Enum.BindingContext`, by value.
pub const BINDING_CONTEXTS: [&str; 10] = [
    "None",
    "HousingEditor",
    "HousingEditorBasicDecorMode",
    "HousingEditorExpertDecorMode",
    "HousingEditorCustomizeMode",
    "HousingEditorCleanupMode",
    "HousingEditorLayoutMode",
    "HousingEditorBasicAndExpertDecorMode",
    "HousingEditorExteriorCustomizationMode",
    if cfg!(feature = "client-wowforever") {
        "GamepadModeInGameCore"
    } else {
        "ReservedFutureFeatureBinding01"
    },
];

/// `Enum.BindingContext.None`: bindings that work everywhere.
pub const NO_CONTEXT: i32 = 0;

/// The compiled body of a binding.
#[derive(Debug, Clone)]
pub struct BindingBody {
    pub function: rilua::Val,
    pub run_on_up: bool,
}

/// A command or a header (`HEADER_<name>`) of a binding file.
#[derive(Debug, Clone)]
pub struct BindingRow {
    pub name: String,
    pub category: Option<String>,
}

/// What a binding file says about a command beside its row and its body.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct BindingCommand {
    pub context: i32,
    pub search_tags: Vec<String>,
    /// `Enum.CustomBindingType`.
    pub custom_type: Option<i32>,
}

/// A key and the command that it runs in a context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyAssignment {
    pub key: String,
    pub action: String,
    pub context: i32,
}

/// A binding set by `SetOverrideBinding`. It is never saved and belongs to its owner.
#[derive(Debug, Clone)]
struct OverrideBinding {
    owner: Option<u64>,
    priority: bool,
    key: String,
    action: String,
}

/// What the release of a key still has to run.
#[derive(Debug, Clone)]
pub enum HeldBinding {
    Body(BindingBody),
    Click {
        frame: u64,
        button: String,
    },
    /// A `SPELL`, `ITEM` or `MACRO` command; it runs on the release only.
    Named(String),
}

/// A key between its press and its release.
#[derive(Debug, Default, Clone)]
pub struct HeldKey {
    /// The frame that took the press. Only this frame gets the release.
    pub receiver: Option<u64>,
    pub binding: Option<HeldBinding>,
    /// Modifiers that were pressed only for this key.
    pub modifiers: Vec<Modifier>,
}

#[derive(Debug, Default, Clone)]
pub struct Keybindings {
    pub bodies: HashMap<String, BindingBody>,
    /// Commands and headers of the loaded XML files, in XML order.
    pub declared_rows: Vec<BindingRow>,
    commands: HashMap<String, BindingCommand>,
    pub held_keys: HashMap<String, HeldKey>,
    pub active_contexts: HashSet<i32>,
    /// The working set, in the order in which the keys were bound.
    base: Vec<KeyAssignment>,
    /// Saved bindings of the account.
    account: Vec<KeyAssignment>,
    /// Saved bindings of the character. While they exist, they are the current set.
    character: Option<Vec<KeyAssignment>>,
    overrides: Vec<OverrideBinding>,
}

impl Keybindings {
    pub(crate) fn replace_base(&mut self, base: Vec<KeyAssignment>) {
        self.base = base;
    }

    pub fn base(&self) -> &[KeyAssignment] {
        &self.base
    }

    pub(crate) fn account(&self) -> &[KeyAssignment] {
        &self.account
    }

    pub(crate) fn character(&self) -> Option<&[KeyAssignment]> {
        self.character.as_deref()
    }

    pub(crate) fn has_character_set(&self) -> bool {
        self.character.is_some()
    }

    /// Save the working set for the account, which ends the character's own set.
    pub(crate) fn save_account(&mut self) {
        self.account.clone_from(&self.base);
        self.character = None;
    }

    pub(crate) fn save_character(&mut self) {
        self.character = Some(self.base.clone());
    }

    pub(crate) fn load_account(&mut self) {
        self.base.clone_from(&self.account);
    }

    /// A character without its own set starts with the account's.
    pub(crate) fn load_character(&mut self) {
        let saved = self.character.as_ref().unwrap_or(&self.account);
        self.base.clone_from(saved);
    }

    /// Keep what a binding file says about a command. Keys that got the command before the
    /// file was read move to its context.
    pub(crate) fn declare(&mut self, name: &str, command: BindingCommand) {
        let assignments = self.base.iter_mut().chain(&mut self.account);
        for assignment in assignments.filter(|assignment| assignment.action == name) {
            assignment.context = command.context;
        }
        self.commands.insert(name.to_string(), command);
    }

    pub fn command(&self, name: &str) -> Option<&BindingCommand> {
        self.commands.get(name)
    }

    /// Bind the key that a binding file proposes, if the key and the command are both free.
    pub(crate) fn suggest_key(&mut self, key: &str, action: &str) {
        let key = KeyChord::parse(key).name();
        let context = self.context_of(action);
        for keys in [&mut self.base, &mut self.account] {
            let taken = keys.iter().any(|entry| {
                entry.action == action || (entry.key == key && entry.context == context)
            });
            if !taken {
                keys.push(KeyAssignment {
                    key: key.clone(),
                    action: action.to_string(),
                    context,
                });
            }
        }
    }

    /// The context of a command from its binding file or, while that is not loaded, from
    /// one of its keys.
    fn context_of(&self, action: &str) -> i32 {
        let declared = self.command(action).map(|command| command.context);
        let bound = || self.base.iter().find(|entry| entry.action == action);
        declared
            .or_else(|| Some(bound()?.context))
            .unwrap_or(NO_CONTEXT)
    }

    /// The keys of a command, in the order in which they were bound. Overrides do not count:
    /// action bar addons bind the keys of a command to their own buttons and ask again later.
    pub fn keys_for_action<'a>(&'a self, action: &'a str) -> impl Iterator<Item = &'a str> {
        let bound = self.base.iter().filter(move |entry| entry.action == action);
        bound.map(|entry| entry.key.as_str())
    }

    /// The command of a key without its overrides.
    pub fn base_action(&self, key: &str, context: i32) -> Option<&str> {
        let key = KeyChord::parse(key).name();
        let entry = (self.base.iter()).find(|entry| entry.key == key && entry.context == context);
        entry.map(|entry| entry.action.as_str())
    }

    /// The command that a key runs now. Without a context, the active contexts count.
    /// INFERRED: an override wins in every context, and an active context over none.
    pub fn effective_action(&self, key: &str, context: Option<i32>) -> Option<&str> {
        let key = KeyChord::parse(key).name();
        if let Some(action) = self.override_action(&key) {
            return Some(action);
        }
        if let Some(context) = context {
            return self.base_action(&key, context);
        }
        let mut active: Vec<_> = self.active_contexts.iter().copied().collect();
        active.sort_unstable();
        (active.into_iter().rev().chain([NO_CONTEXT]))
            .find_map(|context| self.base_action(&key, context))
    }

    fn override_action(&self, key: &str) -> Option<&str> {
        let newest_first = || self.overrides.iter().rev().filter(|entry| entry.key == key);
        (newest_first().find(|entry| entry.priority))
            .or_else(|| newest_first().next())
            .map(|entry| entry.action.as_str())
    }

    /// Like `effective_action`, but a key without a binding of its own runs the binding with
    /// fewer modifiers: SHIFT-W still moves forward.
    /// INFERRED: the modifiers fall away in the order of the key name.
    pub fn triggered_action(&self, key: &str, context: Option<i32>) -> Option<&str> {
        let mut chord = KeyChord::parse(key);
        loop {
            if let Some(action) = self.effective_action(&chord.name(), context) {
                return Some(action);
            }
            let modifier = chord.modifiers.held().next()?;
            chord.modifiers.set(modifier, false);
        }
    }

    /// Bind a key in a context, by default in the one of the command. A key has one command
    /// in each context. An empty command and `NONE` unbind the key.
    pub fn set(&mut self, key: &str, action: &str, context: Option<i32>) {
        let key = KeyChord::parse(key).name();
        let context = context.unwrap_or_else(|| self.context_of(action));
        (self.base).retain(|entry| entry.key != key || entry.context != context);
        if !matches!(action, "" | "NONE") {
            let action = action.to_string();
            self.base.push(KeyAssignment {
                key,
                action,
                context,
            });
        }
    }

    /// Put a command on a key for an owner, or take the owner's override away without one.
    pub fn set_override(
        &mut self,
        owner: Option<u64>,
        priority: bool,
        key: &str,
        action: Option<String>,
    ) {
        let key = KeyChord::parse(key).name();
        (self.overrides).retain(|entry| entry.key != key || entry.owner != owner);
        if let Some(action) = action.filter(|action| !action.is_empty()) {
            self.overrides.push(OverrideBinding {
                owner,
                priority,
                key,
                action,
            });
        }
    }

    pub fn clear_overrides(&mut self, owner: Option<u64>) {
        self.overrides.retain(|entry| entry.owner != owner);
    }

    pub(crate) fn clear_all_overrides(&mut self) {
        self.overrides.clear();
    }

    /// The client resets its binding tables with the UI: the declarations of the old files
    /// go, the current saved set stays and an unsaved change is lost.
    /// VERIFIED (answer 189, Retail and Mists).
    pub(crate) fn reset_for_reload(&mut self) {
        self.bodies.clear();
        self.declared_rows.clear();
        self.commands.clear();
        self.load_character();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bindings(keys: &[(&str, &str)]) -> Keybindings {
        let mut bindings = Keybindings::default();
        for (key, action) in keys {
            bindings.set(key, action, None);
        }
        bindings
    }

    #[test]
    fn a_command_has_any_number_of_keys_and_a_key_one_command() {
        let mut bindings = bindings(&[("W", "MOVE"), ("UP", "MOVE"), ("SHIFT-CTRL-W", "MOVE")]);
        let keys: Vec<_> = bindings.keys_for_action("MOVE").collect();
        assert_eq!(keys, ["W", "UP", "CTRL-SHIFT-W"]);

        bindings.set("UP", "JUMP", None);
        bindings.set("W", "NONE", None);
        let keys: Vec<_> = bindings.keys_for_action("MOVE").collect();
        assert_eq!(keys, ["CTRL-SHIFT-W"]);
        assert_eq!(bindings.base_action("W", NO_CONTEXT), None);
    }

    #[test]
    fn an_override_changes_what_a_key_runs_but_not_the_keys_of_a_command() {
        let mut bindings = bindings(&[("1", "ACTIONBUTTON1")]);
        bindings.set_override(Some(7), true, "1", Some("CLICK First:LeftButton".into()));
        bindings.set_override(Some(8), false, "1", Some("CLICK Second:LeftButton".into()));
        let action = bindings.effective_action("1", None);
        assert_eq!(action, Some("CLICK First:LeftButton"));
        assert!(bindings.keys_for_action("ACTIONBUTTON1").eq(["1"]));

        bindings.clear_overrides(Some(7));
        let action = bindings.effective_action("1", None);
        assert_eq!(action, Some("CLICK Second:LeftButton"));
        bindings.set_override(Some(8), false, "1", None);
        assert_eq!(bindings.effective_action("1", None), Some("ACTIONBUTTON1"));
    }

    #[test]
    fn a_context_has_its_own_command_on_a_key() {
        let mut bindings = bindings(&[("1", "ACTIONBUTTON1")]);
        let command = BindingCommand {
            context: 1,
            ..BindingCommand::default()
        };
        bindings.declare("HOUSING", command);
        bindings.set("1", "HOUSING", None);
        assert_eq!(bindings.effective_action("1", None), Some("ACTIONBUTTON1"));
        bindings.active_contexts.insert(1);
        assert_eq!(bindings.effective_action("1", None), Some("HOUSING"));
        assert_eq!(
            bindings.effective_action("1", Some(NO_CONTEXT)),
            Some("ACTIONBUTTON1")
        );
    }

    #[test]
    fn a_key_without_a_binding_runs_the_one_with_fewer_modifiers() {
        let bindings = bindings(&[("W", "MOVE"), ("SHIFT-W", "WALK")]);
        assert_eq!(bindings.triggered_action("SHIFT-W", None), Some("WALK"));
        assert_eq!(
            bindings.triggered_action("CTRL-SHIFT-W", None),
            Some("WALK")
        );
        assert_eq!(bindings.triggered_action("ALT-W", None), Some("MOVE"));
        assert_eq!(bindings.triggered_action("ALT-X", None), None);
    }
}
