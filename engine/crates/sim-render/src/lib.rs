//! Reusable markup and GPU/canvas primitives, below runtime composition.
pub use sim_texture::{self as texture_data, logging};
pub mod cursor_stops;
pub mod escapes;
pub mod font;
pub mod inline_markup;
pub mod links;
pub mod wow_markup;
pub use crate as render;
#[cfg(feature = "gui")]
pub use shader::{QuadBatch, QuadVertex, TextureRequest};
pub use sim_widget::{BlendMode, widget};
#[cfg(feature = "gui")]
pub mod shader;
#[cfg(feature = "gui")]
pub mod texture;

/// Strip WoW markup from text: textures (`|T...|t`), atlases (`|A...|a`),
/// colors (`|cXXXXXXXX`/`|r`), and hyperlinks (`|H...|h`/`|h`).
/// Preserves plain text content visible to the player. A rejected `|cn` escape
/// stays.
pub fn strip_wow_markup(text: &str) -> String {
    wow_markup::strip_markup(text, &Default::default(), None)
}

/// Select English singular/plural grammar after `|` using the preceding visible number.
/// Malformed grammar or a missing number leaves the input untouched.
pub fn consume_plural_escape(
    chars: &mut std::iter::Peekable<std::str::Chars>,
    result: &mut String,
) -> bool {
    if chars.peek() != Some(&'4') {
        return false;
    }
    let Some((forms, remaining)) = read_plural_forms(chars) else {
        return false;
    };
    let Some((singular, plural)) = forms.split_once(':') else {
        return false;
    };
    let number = result
        .rsplit(|c: char| !c.is_ascii_digit() && c != '.' && c != '-')
        .find_map(|token| token.parse::<f64>().ok());
    let Some(number) = number else {
        return false;
    };
    result.push_str(if number == 1.0 { singular } else { plural });
    *chars = remaining;
    true
}

// INFERRED: a terminal selector without a semicolon occurs in the pinned
// WEEKLY_REWARDS_THRESHOLD_DUNGEONS and other localized strings. EOF is a
// boundary only for a complete pair of forms; another escape is not EOF.
fn read_plural_forms<'a>(
    chars: &std::iter::Peekable<std::str::Chars<'a>>,
) -> Option<(String, std::iter::Peekable<std::str::Chars<'a>>)> {
    let mut remaining = chars.clone();
    remaining.next();
    let mut forms = String::new();
    loop {
        match remaining.next() {
            Some(';') => break,
            Some('|') => return None,
            Some(ch) => forms.push(ch),
            None => {
                let (singular, plural) = forms.split_once(':')?;
                if singular.is_empty() || plural.is_empty() || plural.contains(':') {
                    return None;
                }
                break;
            }
        }
    }
    Some((forms, remaining))
}
