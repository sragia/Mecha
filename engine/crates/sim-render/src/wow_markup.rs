//! Normalize visible text and optional inline paint with the same escape scan.

use std::cell::RefCell;
use std::collections::HashMap;
use std::iter::Peekable;
use std::str::Chars;

use crate::escapes::{Piece, read_escape};

/// What `|KB<COMMAND>|k` shows: the key of a command, or that it has none.
struct KeyNames {
    by_command: HashMap<String, String>,
    unbound: String,
}

thread_local! {
    static KEY_NAMES: RefCell<KeyNames> = RefCell::new(KeyNames {
        by_command: HashMap::new(),
        unbound: "Not Bound".to_string(),
    });
}

/// The names of the keys that are bound now. A text shows the names of the time when it was set.
pub fn set_key_names(by_command: HashMap<String, String>, unbound: Option<String>) {
    KEY_NAMES.with_borrow_mut(|names| {
        names.by_command = by_command;
        if let Some(unbound) = unbound {
            names.unbound = unbound;
        }
    });
}

/// Replace `KB<COMMAND>|k` after a `|` by the name of the key. Other text stays as it is.
pub(crate) fn consume_key_name(chars: &mut Peekable<Chars>, result: &mut String) -> bool {
    let mut rest = chars.clone();
    if rest.next() != Some('K') || rest.next() != Some('B') {
        return false;
    }
    let command: String = rest.by_ref().take_while(|ch| *ch != '|').collect();
    if rest.next() != Some('k') {
        return false;
    }
    KEY_NAMES.with_borrow(|names| {
        result.push_str(names.by_command.get(&command).unwrap_or(&names.unbound));
    });
    *chars = rest;
    true
}

#[derive(Clone, Copy)]
pub struct InlineColorChange {
    pub scalar_position: usize,
    /// None for the text's own color.
    pub rgb: Option<[u8; 3]>,
}

pub fn strip_markup_with_colors(text: &str) -> (String, Vec<InlineColorChange>) {
    let mut paint = InlinePaint::default();
    let visible = strip_markup(text, Some(&mut paint));
    (visible, paint.changes)
}

pub(crate) fn strip_markup(text: &str, mut paint: Option<&mut InlinePaint>) -> String {
    let mut shown = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(bar) = rest.find('|') {
        shown.push_str(&rest[..bar]);
        rest = &rest[bar..];
        let (piece, bytes) = read_escape(rest, &mut shown);
        if let Some(paint) = paint.as_deref_mut() {
            paint.read_color_change(piece, rest, &shown);
        }
        rest = &rest[bytes..];
    }
    shown.push_str(rest);
    shown
}

#[derive(Default)]
pub(crate) struct InlinePaint {
    /// How much of the shown text is counted, in bytes and in letters.
    counted: (usize, usize),
    colors: Vec<Option<[u8; 3]>>,
    changes: Vec<InlineColorChange>,
}

impl InlinePaint {
    fn read_color_change(&mut self, piece: Piece, code: &str, shown: &str) {
        match piece {
            Piece::Color => self.colors.push(read_color(code[2..].chars())),
            Piece::ColorEnd => {
                self.colors.pop();
            }
            _ => return,
        }
        let (bytes, letters) = self.counted;
        self.counted = (shown.len(), letters + shown[bytes..].chars().count());
        self.changes.push(InlineColorChange {
            scalar_position: self.counted.1,
            rgb: self.colors.last().copied().flatten(),
        });
    }
}

/// `AARRGGBB`. The client ignores the first pair: its feedback addon writes with `|c0042b1fe`.
fn read_color(mut digits: impl Iterator<Item = char>) -> Option<[u8; 3]> {
    let mut byte = || {
        let high = digits.next()?.to_digit(16)?;
        let low = digits.next()?.to_digit(16)?;
        Some(((high << 4) | low) as u8)
    };
    byte()?;
    Some([byte()?, byte()?, byte()?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_codes_can_be_in_capitals() {
        let (text, colors) = strip_markup_with_colors("|CFFFF2020Red|R, |c0020FF20green|r");
        assert_eq!(text, "Red, green");
        let colors = colors.iter().map(|change| change.rgb);
        let (red, green) = ([255, 32, 32], [32, 255, 32]);
        assert!(colors.eq([Some(red), None, Some(green), None]));
    }

    #[test]
    fn a_text_shows_the_key_of_a_command() {
        let names = HashMap::from([("JUMP".to_string(), "Spacebar".to_string())]);
        set_key_names(names, Some("Nothing".to_string()));
        let text = "|cffffd200(|KBJUMP|k)|r |KBFLY|k |KBJUMP |Kq1|k";
        let shown = strip_markup(text, None);
        assert_eq!(shown, "(Spacebar) Nothing |KBJUMP |Kq1|k");
    }
}
