//! Saved key bindings: `bindings-cache.wtf` of the client and of the simulator's session.
//!
//! A line is `bind KEY COMMAND`. The command `NONE` takes a default key away, in the binding
//! context whose number can follow. The files have only what differs from the default keys.

use crate::lua_api::globals::keybindings::default_keys;
use crate::lua_api::sim_substates::{KeyAssignment, Keybindings, NO_CONTEXT};
use crate::saved_variables::WtfConfig;
use std::fmt::Write;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
struct BindingCacheEntry {
    key: String,
    action: Option<String>,
    context: Option<i32>,
}

/// The files of the account and of the character.
fn session_files(session: &Path) -> [PathBuf; 2] {
    ["bindings-cache.wtf", "bindings-cache-character.wtf"].map(|name| session.join(name))
}

/// Whether the session has saved bindings.
pub fn has_session(session: &Path) -> bool {
    session_files(session).iter().any(|file| file.exists())
}

/// Load what the session saved, if anything.
pub(crate) fn load_session(bindings: &mut Keybindings, session: &Path) -> io::Result<()> {
    load_files(bindings, &session_files(session)).map(|_| ())
}

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
/// Load the bindings of a character of the client. Returns the number of lines.
pub fn import_wtf(bindings: &mut Keybindings, config: &WtfConfig) -> io::Result<usize> {
    let files = [
        config.account_bindings_cache_file(),
        config.character_bindings_cache_file(),
    ];
    load_files(bindings, &files)
}

/// The set of a character is the current one while its file exists.
fn load_files(bindings: &mut Keybindings, files: &[PathBuf; 2]) -> io::Result<usize> {
    let [account, character] = files;
    let mut count = 0;
    let save: [(&Path, fn(&mut Keybindings)); 2] = [
        (account, Keybindings::save_account),
        (character, Keybindings::save_character),
    ];
    for (path, save) in save {
        let text = match std::fs::read(path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let entries = parse_entries(&text);
        bindings.replace_base(default_keys());
        for entry in &entries {
            let action = entry.action.as_deref().unwrap_or_default();
            bindings.set(&entry.key, action, entry.context);
        }
        save(bindings);
        count += entries.len();
    }
    Ok(count)
=======
/// Take `entries` as the lines of the account set and load it. The UI load that
/// follows a reload or a world entry loads it again.
pub fn apply_bindings_cache(bindings: &mut Keybindings, entries: &[BindingCacheEntry]) {
    let lines = entries
        .iter()
        .map(|entry| {
            let action = entry.action.clone().unwrap_or_else(|| "NONE".to_string());
            (entry.key.clone(), action)
        })
        .collect();
    bindings.import_account_lines(lines);
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

/// Write the saved sets. Without a set of its own, the character has no file.
pub(crate) fn save_session(bindings: &Keybindings, session: &Path) -> io::Result<()> {
    let [account, character] = session_files(session);
    let defaults = default_keys();
    crate::fs_atomic::write_atomic(
        &account,
        format_changes(&defaults, bindings.account()).as_bytes(),
    )?;
    if let Some(keys) = bindings.character() {
        return crate::fs_atomic::write_atomic(
            &character,
            format_changes(&defaults, keys).as_bytes(),
        );
    }
    match std::fs::remove_file(&character) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// The default keys that are free now, then every key of each command whose keys changed:
/// the order of its lines is the order of its keys.
fn format_changes(defaults: &[KeyAssignment], keys: &[KeyAssignment]) -> String {
    let mut text = String::new();
    let is_bound = |default: &KeyAssignment| {
        let mut keys = keys.iter();
        keys.any(|entry| entry.key == default.key && entry.context == default.context)
    };
    for default in defaults.iter().filter(|default| !is_bound(default)) {
        let _ = write!(text, "bind {} NONE", default.key);
        if default.context != NO_CONTEXT {
            let _ = write!(text, " {}", default.context);
        }
        text.push('\n');
    }
    for entry in keys {
        let same_command = |other: &&KeyAssignment| other.action == entry.action;
        let changed = !(keys.iter().filter(same_command)).eq(defaults.iter().filter(same_command));
        if changed {
            let _ = writeln!(text, "bind {} {}", entry.key, entry.action);
        }
    }
    text
}

fn parse_entries(text: &str) -> Vec<BindingCacheEntry> {
    text.lines().filter_map(parse_line).collect()
}

fn parse_line(line: &str) -> Option<BindingCacheEntry> {
    let binding = line.trim().strip_prefix("bind ")?;
    let (key, action) = binding.trim_start().split_once(' ')?;
    let action = action.trim_start();
    let (action, context) = match action.split_once(' ') {
        None if action == "NONE" => (None, None),
        Some(("NONE", context)) => (None, context.trim().parse().ok()),
        _ => (Some(action.to_string()), None),
    };
    Some(BindingCacheEntry {
        key: key.to_string(),
        action,
        context,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rest_of_a_line_is_the_command() {
        let entries = parse_entries(
            "bind F1 TARGETSELF\n\
             bind 1 NONE\n\
             bind 2 NONE 1\r\n\
             bind SHIFT-F MACRO two words\n\
             ignored F2 TARGETPARTYMEMBER1\n",
        );
        let entry = |key: &str, action: Option<&str>, context| BindingCacheEntry {
            key: key.to_string(),
            action: action.map(str::to_string),
            context,
        };
        assert_eq!(
            entries,
            [
                entry("F1", Some("TARGETSELF"), None),
                entry("1", None, None),
                entry("2", None, Some(1)),
                entry("SHIFT-F", Some("MACRO two words"), None),
            ]
        );
    }

    #[test]
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    fn a_session_keeps_the_saved_sets_apart() {
        let session = tempfile::tempdir().expect("session folder");
        let mut bindings = Keybindings::default();
        bindings.replace_base(default_keys());
        let first = bindings.base()[0].clone();
        bindings.set(&first.key, "NONE", Some(first.context));
        bindings.set("CTRL-ALT-F12", "CLICK TestButton:RightButton", None);
        bindings.save_account();
        bindings.set("CTRL-ALT-F12", "MACRO two words", None);
        bindings.save_character();
        save_session(&bindings, session.path()).expect("save the bindings");
=======
    fn apply_bindings_cache_imports_none_as_explicit_unbind() {
        let mut keybindings = Keybindings::default();
        keybindings.declare_command("TARGETPARTYMEMBER1");
        // Wrath runs only a command that has a body.
        keybindings.bodies.insert(
            "TARGETPARTYMEMBER1".into(),
            crate::lua_api::sim_substates::BindingBody {
                function: rilua::Val::Nil,
                run_on_up: false,
            },
        );
        let entries = parse_bindings_cache("bind F1 NONE\nbind F2 TARGETPARTYMEMBER1\n");
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151

        let mut loaded = Keybindings::default();
        assert!(has_session(session.path()));
        load_session(&mut loaded, session.path()).expect("load the bindings");
        assert!(loaded.has_character_set());
        let current = loaded.effective_action("ALT-CTRL-F12", None);
        assert_eq!(current, Some("MACRO two words"));
        loaded.load_account();
        let saved = loaded.effective_action("ALT-CTRL-F12", None);
        assert_eq!(saved, Some("CLICK TestButton:RightButton"));
        assert_eq!(loaded.base_action(&first.key, first.context), None);

        loaded.save_account();
        save_session(&loaded, session.path()).expect("save the account");
        let mut loaded = Keybindings::default();
        load_session(&mut loaded, session.path()).expect("load the account");
        assert!(!loaded.has_character_set());
    }

    #[test]
    fn default_keys_need_no_line() {
        assert_eq!(format_changes(&default_keys(), &default_keys()), "");
        let mut bindings = Keybindings::default();
        let session = tempfile::tempdir().expect("session folder");
        assert!(!has_session(session.path()));
        load_session(&mut bindings, session.path()).expect("no files");
        assert!(bindings.base().is_empty());
    }
}
