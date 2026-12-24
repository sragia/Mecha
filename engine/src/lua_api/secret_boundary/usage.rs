//! The client's usage text, e.g. `local info = C_Spell.GetSpellInfo(spellIdentifier)`.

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

/// The client counts three color components as one parameter: `SetVertexColor(color [, a])`
/// for the documented `colorR`, `colorG`, `colorB`.
fn parameter_name<'a>(args: &'a [ValueDoc], index: usize) -> Option<&'a str> {
    let part = |index: usize, suffix: char| args.get(index)?.name.strip_suffix(suffix);
    let color = |first: usize| {
        let name = part(first, 'R').filter(|name| !name.is_empty())?;
        (part(first + 1, 'G') == Some(name) && part(first + 2, 'B') == Some(name)).then_some(name)
    };
    if (1..=2).any(|back| index >= back && color(index - back).is_some()) {
        return None;
    }
    color(index).or(Some(args[index].name.as_str()))
}

/// Each run of optional parameters is one bracket: `a [, b, c]`, `[a, b], c`.
fn parameters(args: &[ValueDoc]) -> String {
    let mut text = String::new();
    let mut open = false;
    for (index, arg) in args.iter().enumerate() {
        let Some(name) = parameter_name(args, index) else {
            continue;
        };
        let optional = arg.nilable || arg.default.is_some();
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
