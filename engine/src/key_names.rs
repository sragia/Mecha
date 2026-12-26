//! Names of keys and of the modifiers held with them.

use crate::lua_api::sim_substates::ModifierKeys;

pub fn ascii_control_key_to_letter(key: &str) -> Option<char> {
    let mut chars = key.chars();
    let key = chars.next()?;
    if chars.next().is_some() || !key.is_ascii_control() {
        return None;
    }

    let code = key as u32;
    (1..=26)
        .contains(&code)
        .then(|| char::from_u32((b'A' as u32) + code - 1))
        .flatten()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modifier {
    Alt,
    Ctrl,
    Shift,
    Meta,
}

impl Modifier {
    /// In the order of a key name (`GetBindingFullInput`, KeyCommand.lua).
    pub const ALL: [Self; 4] = [Self::Alt, Self::Ctrl, Self::Shift, Self::Meta];

    pub fn name(self) -> &'static str {
        match self {
            Self::Alt => "ALT",
            Self::Ctrl => "CTRL",
            Self::Shift => "SHIFT",
            Self::Meta => "META",
        }
    }

    /// The key itself. The simulator does not tell the two sides of the keyboard apart.
    pub fn key(self) -> &'static str {
        match self {
            Self::Alt => "LALT",
            Self::Ctrl => "LCTRL",
            Self::Shift => "LSHIFT",
            Self::Meta => "LMETA",
        }
    }

    /// The modifier that a key is, on either side of the keyboard.
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "ALT" | "LALT" | "RALT" => Some(Self::Alt),
            "CTRL" | "CONTROL" | "LCTRL" | "RCTRL" => Some(Self::Ctrl),
            "SHIFT" | "LSHIFT" | "RSHIFT" => Some(Self::Shift),
            "META" | "LMETA" | "RMETA" => Some(Self::Meta),
            _ => None,
        }
    }
}

/// A key and the modifiers held with it, such as `CTRL-SHIFT-1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyChord {
    pub modifiers: ModifierKeys,
    pub key: String,
}

impl KeyChord {
    pub fn parse(name: &str) -> Self {
        let mut modifiers = ModifierKeys::default();
        let mut key = name;
        while let Some((modifier, rest)) = split_modifier(key) {
            modifiers.set(modifier, true);
            key = rest;
        }
        Self {
            modifiers,
            key: key.to_string(),
        }
    }

    /// The name with the modifiers in the order of the client.
    pub fn name(&self) -> String {
        let mut name = String::new();
        for modifier in self.modifiers.held() {
            name.push_str(modifier.name());
            name.push('-');
        }
        name.push_str(&self.key);
        name
    }

    /// A button or the wheel of the mouse: `BUTTON4`, `MOUSEWHEELUP`.
    pub fn is_mouse(&self) -> bool {
        let button = self.key.strip_prefix("BUTTON");
        button.is_some_and(|number| number.parse::<u8>().is_ok())
            || matches!(self.key.as_str(), "MOUSEWHEELUP" | "MOUSEWHEELDOWN")
    }
}

/// The key may be `-` itself: `CTRL--` is Ctrl with the minus key.
fn split_modifier(name: &str) -> Option<(Modifier, &str)> {
    Modifier::ALL.into_iter().find_map(|modifier| {
        let rest = name.strip_prefix(modifier.name())?.strip_prefix('-')?;
        (!rest.is_empty()).then_some((modifier, rest))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chord_has_its_modifiers_in_the_order_of_the_client() {
        for (name, canonical, key) in [
            ("SHIFT-CTRL-X", "CTRL-SHIFT-X", "X"),
            ("META-SHIFT-ALT-CTRL-F1", "ALT-CTRL-SHIFT-META-F1", "F1"),
            ("CTRL--", "CTRL--", "-"),
            ("-", "-", "-"),
            (
                "PADLTRIGGER-PADDUP",
                "PADLTRIGGER-PADDUP",
                "PADLTRIGGER-PADDUP",
            ),
            ("SHIFT", "SHIFT", "SHIFT"),
        ] {
            let chord = KeyChord::parse(name);
            assert_eq!(
                (chord.name().as_str(), chord.key.as_str()),
                (canonical, key)
            );
        }
    }
}
