//! The keys that a new character has.

use crate::lua_api::sim_substates::{KeyAssignment, NO_CONTEXT};

#[cfg(feature = "retail-12-2-0")]
const CLIENT_KEYS: &str = include_str!("default_keys_12_2.txt");

#[cfg(feature = "retail-12-2-0")]
pub(crate) fn default_keys() -> Vec<KeyAssignment> {
    let lines = CLIENT_KEYS.lines().filter(|line| !line.starts_with('#'));
    lines.filter_map(parse_line).collect()
}

/// `KEY COMMAND [context]`; no command of the list has a space in its name.
#[cfg(feature = "retail-12-2-0")]
fn parse_line(line: &str) -> Option<KeyAssignment> {
    let mut words = line.split_whitespace();
    let key = crate::key_names::KeyChord::parse(words.next()?).name();
    let action = words.next()?.to_string();
    let context = words
        .next()
        .map_or(Some(NO_CONTEXT), |id| id.parse().ok())?;
    Some(KeyAssignment {
        key,
        action,
        context,
    })
}

#[cfg(not(feature = "retail-12-2-0"))]
pub(crate) fn default_keys() -> Vec<KeyAssignment> {
    let keys = SIMULATOR_KEYS.iter().map(|(key, action)| KeyAssignment {
        key: key.to_string(),
        action: action.to_string(),
        context: NO_CONTEXT,
    });
    keys.collect()
}

/// The simulator's own choice for clients whose default keys are not known here.
#[cfg(not(feature = "retail-12-2-0"))]
const SIMULATOR_KEYS: &[(&str, &str)] = &[
    ("ENTER", "OPENCHAT"),
    ("ESCAPE", "TOGGLEGAMEMENU"),
    ("BACKSPACE", "TOGGLEBACKPACK"),
    ("F8", "TOGGLEBAG1"),
    ("F9", "TOGGLEBAG2"),
    ("F10", "TOGGLEBAG3"),
    ("F11", "TOGGLEBAG4"),
    ("B", "OPENALLBAGS"),
    ("C", "TOGGLECHARACTER0"),
    ("U", "TOGGLECHARACTER2"),
    ("S", "TOGGLESPELLBOOK"),
    ("N", "TOGGLETALENTS"),
    ("A", "TOGGLEACHIEVEMENT"),
    ("L", "TOGGLEGROUPFINDER"),
    ("O", "TOGGLESOCIAL"),
    ("J", "TOGGLEGUILDTAB"),
    ("M", "TOGGLEWORLDMAP"),
    ("F1", "TARGETSELF"),
    ("F2", "TARGETPARTYMEMBER1"),
    ("F3", "TARGETPARTYMEMBER2"),
    ("F4", "TARGETPARTYMEMBER3"),
    ("F5", "TARGETPARTYMEMBER4"),
    ("F6", "TARGETNEARESTENEMY"),
    ("TAB", "TARGETNEARESTENEMY"),
    ("1", "ACTIONBUTTON1"),
    ("2", "ACTIONBUTTON2"),
    ("3", "ACTIONBUTTON3"),
    ("4", "ACTIONBUTTON4"),
    ("5", "ACTIONBUTTON5"),
    ("6", "ACTIONBUTTON6"),
    ("7", "ACTIONBUTTON7"),
    ("8", "ACTIONBUTTON8"),
    ("9", "ACTIONBUTTON9"),
    ("0", "ACTIONBUTTON10"),
    ("-", "ACTIONBUTTON11"),
    ("=", "ACTIONBUTTON12"),
];

#[cfg(all(test, feature = "retail-12-2-0"))]
mod tests {
    use super::*;

    #[test]
    fn every_line_of_the_client_list_is_a_binding() {
        let keys = default_keys();
        let lines = CLIENT_KEYS.lines().filter(|line| !line.starts_with('#'));
        assert_eq!(keys.len(), lines.count());
        let of_key = |key: &str| {
            let of_key = keys.iter().filter(|entry| entry.key == key);
            of_key
                .map(|entry| (entry.action.as_str(), entry.context))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            of_key("1"),
            [
                ("HOUSING_TOGGLEBASICDECORMODE", 1),
                ("ACTIONBUTTON1", NO_CONTEXT)
            ]
        );
        assert_eq!(
            of_key("CTRL-SHIFT-PADFORWARD"),
            [("TOGGLESPELLBOOK", NO_CONTEXT)]
        );
    }
}
