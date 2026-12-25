//! The client's usage text, e.g. `local info = C_Spell.GetSpellInfo(spellIdentifier)`.

use super::arguments::{color_start, is_optional};
use crate::api_manifest::{FunctionDoc, ValueDoc};

pub(super) fn usage(call: &str, doc: &FunctionDoc) -> String {
    let returns: Vec<_> = doc
        .returns
        .iter()
        .map(|value| value.name.as_str())
        .collect();
    let results = if returns.is_empty() {
        String::new()
    } else {
        format!("local {} = ", returns.join(", "))
    };
    format!("{results}{call}({})", parameters(&doc.args))
}

/// Each run of optional parameters is one bracket: `a [, b, c]`, `[a, b], c`. The client counts
/// the components of a color as one parameter: `SetVertexColor(color [, a])` for the documented
/// `colorR`, `colorG`, `colorB`.
fn parameters(args: &[ValueDoc]) -> String {
    let mut text = String::new();
    let mut open = false;
    for (index, arg) in args.iter().enumerate() {
        let name = match color_start(args, index) {
            Some(first) if first < index => continue,
            Some(_) => &arg.name[..arg.name.len() - 1],
            None => arg.name.as_str(),
        };
        let optional = is_optional(args, index);
        if open && !optional {
            text.push(']');
            open = false;
        }
        match (index > 0, optional && !open) {
            (true, true) => text.push_str(" [, "),
            (true, false) => text.push_str(", "),
            (false, true) => text.push('['),
            (false, false) => {}
        }
        open |= optional;
        text.push_str(name);
    }
    if open {
        text.push(']');
    }
    text
}
