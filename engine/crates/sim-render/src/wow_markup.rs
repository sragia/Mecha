//! Normalize visible text and optional inline paint with the same escape scan.
//!
//! [`read_color_token`] is the one reader of `|c` and `|r` escapes. FontStrings,
//! the renderer, tooltip lines and the plain-text strip all use it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::iter::Peekable;
use std::str::Chars;

use sim_data_profile::global_color_rows::{
    CLIENT_HAS_COLOR_ROWS, QUALITY_COLOR_TAGS, global_color_word,
};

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

/// Packed override word of each item quality 0..=8, as the override provider
/// gives it for `|cnIQ<n>:`.
pub type QualityOverrides = [Option<u32>; 9];

/// One color escape.
pub enum ColorToken {
    /// `|cAARRGGBB` as RGBA; `None` for digits that are not a color.
    Literal(Option<[u8; 4]>),
    /// `|cnNAME:`. The caller resolves the name, or rejects the escape.
    Named(String),
    /// `|r`.
    Reset,
}

/// What the name of a `|cn` escape refers to.
pub enum NamedColor<'a> {
    Row(&'a str),
    Quality(u8),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InlineColorChange {
    pub scalar_position: usize,
    /// None for the text's own color.
    pub rgba: Option<[u8; 4]>,
}

/// Read the color escape at the start of `code`, the characters after a `|`.
/// Returns the number of characters it takes.
pub fn read_color_token(mut code: impl Iterator<Item = char>) -> Option<(usize, ColorToken)> {
    match code.next()? {
        'r' | 'R' => Some((1, ColorToken::Reset)),
        'c' | 'C' => {
            let first = code.next();
            if first == Some('n') {
                Some(read_named_token(code))
            } else {
                Some(read_literal_token(first.into_iter().chain(code)))
            }
        }
        _ => None,
    }
}

/// [`read_color_token`] for the escape at the start of `text`, with its length
/// in bytes.
pub fn read_color_escape(text: &str) -> Option<(usize, ColorToken)> {
    let code = text.strip_prefix('|')?;
    let (taken, token) = read_color_token(code.chars())?;
    let length = code
        .char_indices()
        .nth(taken)
        .map_or(code.len(), |(index, _)| index);
    Some(('|'.len_utf8() + length, token))
}

/// The part after `|cn`. A name ends at its colon and cannot hold a `|`: a code
/// with no colon costs the code only, and gives no color.
fn read_named_token(code: impl Iterator<Item = char>) -> (usize, ColorToken) {
    let mut name = String::new();
    for ch in code {
        match ch {
            ':' => return (name.chars().count() + 3, ColorToken::Named(name)),
            '|' => break,
            _ => name.push(ch),
        }
    }
    (name.chars().count() + 2, ColorToken::Literal(None))
}

/// The part after `|c`: eight hexadecimal digits.
fn read_literal_token(code: impl Iterator<Item = char>) -> (usize, ColorToken) {
    let digits: Vec<char> = code.take(8).collect();
    let word = (digits.len() == 8)
        .then(|| {
            digits
                .iter()
                .try_fold(0u32, |word, digit| Some((word << 4) | digit.to_digit(16)?))
        })
        .flatten();
    (
        digits.len() + 1,
        ColorToken::Literal(word.map(rgba_from_word)),
    )
}

/// `IQ<n>` names an item quality; every other name is a GlobalColor row. `None`
/// for an `IQ` name with no usable quality, which rejects the escape.
///
/// VERIFIED (answer 178, Retail and Mists): a nonempty suffix, converted in
/// decimal with the end ignored, and the low byte of the result at most 8.
pub fn read_named_color(name: &str) -> Option<NamedColor<'_>> {
    let Some(suffix) = name.strip_prefix("IQ") else {
        return Some(NamedColor::Row(name));
    };
    if suffix.is_empty() {
        return None;
    }
    let quality = read_decimal_prefix(suffix).to_le_bytes()[0];
    (usize::from(quality) < QUALITY_COLOR_TAGS.len()).then_some(NamedColor::Quality(quality))
}

/// `strtol` in base 10 with a 32-bit `long`: leading space, a sign, digits.
fn read_decimal_prefix(text: &str) -> i32 {
    let text = text.trim_start_matches(|ch: char| ch.is_ascii_whitespace() || ch == '\u{b}');
    let negative = text.starts_with('-');
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    digits
        .chars()
        .map_while(|ch| ch.to_digit(10))
        .fold(0i32, |value, digit| {
            let value = value.saturating_mul(10);
            if negative {
                value.saturating_sub(digit as i32)
            } else {
                value.saturating_add(digit as i32)
            }
        })
}

fn rgba_from_word(word: u32) -> [u8; 4] {
    let [alpha, red, green, blue] = word.to_be_bytes();
    [red, green, blue, alpha]
}

/// Color of a `|cn` name at glyph build. `None` rejects the escape, which then
/// stays as text. `Some(None)` takes the escape and gives no color.
fn client_named_color(name: &str, overrides: &QualityOverrides) -> Option<Option<[u8; 4]>> {
    // UNKNOWN for Wrath 3.3.5a: no evidence for `|cn`. Its text loses the escape.
    if !CLIENT_HAS_COLOR_ROWS {
        return Some(None);
    }
    let word = match read_named_color(name)? {
        NamedColor::Row(name) => global_color_word(name),
        NamedColor::Quality(quality) => {
            let quality = usize::from(quality);
            overrides[quality].or_else(|| global_color_word(QUALITY_COLOR_TAGS[quality]))
        }
    };
    word.map(|word| Some(rgba_from_word(word)))
}

pub fn strip_markup_with_colors(
    text: &str,
    overrides: &QualityOverrides,
) -> (String, Vec<InlineColorChange>) {
    let mut paint = InlinePaint::default();
    let visible = strip_markup(text, overrides, Some(&mut paint));
    (visible, paint.changes)
}

pub(crate) fn strip_markup(
    text: &str,
    overrides: &QualityOverrides,
    mut paint: Option<&mut InlinePaint>,
) -> String {
    let mut shown = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(bar) = rest.find('|') {
        shown.push_str(&rest[..bar]);
        rest = &rest[bar..];
        let (piece, mut bytes) = read_escape(rest, &mut shown);
        if matches!(piece, Piece::Color | Piece::ColorEnd) {
            match read_paint_step(rest, overrides) {
                Some(step) => {
                    if let Some(paint) = paint.as_deref_mut() {
                        paint.apply(step, &shown);
                    }
                }
                // A rejected `|cn` name: the escape stays as text.
                None => {
                    shown.push('|');
                    bytes = 1;
                }
            }
        }
        rest = &rest[bytes..];
    }
    shown.push_str(rest);
    if let Some(paint) = paint {
        paint.end_text(&shown);
    }
    shown
}

enum PaintStep {
    Push(Option<[u8; 4]>),
    Pop,
}

/// The accepted color escape at the start of `code`.
fn read_paint_step(code: &str, overrides: &QualityOverrides) -> Option<PaintStep> {
    let (_, token) = read_color_escape(code)?;
    Some(match token {
        // `AARRGGBB`. The client ignores the first pair: its feedback addon writes
        // with `|c0042b1fe`.
        ColorToken::Literal(rgba) => {
            PaintStep::Push(rgba.map(|[red, green, blue, _]| [red, green, blue, u8::MAX]))
        }
        ColorToken::Named(name) => PaintStep::Push(client_named_color(&name, overrides)?),
        ColorToken::Reset => PaintStep::Pop,
    })
}

/// The colors of a text that can be stripped in several parts, as around its icons.
#[derive(Default)]
pub(crate) struct InlinePaint {
    /// How many bytes of the part that is read now are counted.
    counted_bytes: usize,
    /// The letters counted over all parts.
    letters: usize,
    colors: Vec<Option<[u8; 4]>>,
    pub(crate) changes: Vec<InlineColorChange>,
}

impl InlinePaint {
    fn apply(&mut self, step: PaintStep, shown: &str) {
        match step {
            PaintStep::Push(rgba) => self.colors.push(rgba),
            PaintStep::Pop => {
                self.colors.pop();
            }
        }
        self.count(shown);
        self.changes.push(InlineColorChange {
            scalar_position: self.letters,
            rgba: self.colors.last().copied().flatten(),
        });
    }

    /// One part is complete; the next one starts its own shown text.
    fn end_text(&mut self, shown: &str) {
        self.count(shown);
        self.counted_bytes = 0;
    }

    fn count(&mut self, shown: &str) {
        self.letters += shown[self.counted_bytes..].chars().count();
        self.counted_bytes = shown.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_codes_can_be_in_capitals() {
        let text = "|CFFFF2020Red|R, |c0020FF20green|r";
        let (text, colors) = strip_markup_with_colors(text, &Default::default());
        assert_eq!(text, "Red, green");
        let colors = colors.iter().map(|change| change.rgba);
        let (red, green) = ([255, 32, 32, 255], [32, 255, 32, 255]);
        assert!(colors.eq([Some(red), None, Some(green), None]));
    }

    #[test]
    fn colors_count_the_letters_of_every_part_around_icons() {
        let text = "ab|cffff2020é|A:x:8:8|a|rf|A:x:8:8|a|TInterface\\x|t|cff20ff20g|r";
        let (_, colors) =
            crate::inline_markup::split_inline_markup_with_colors(text, &Default::default());
        let positions: Vec<_> = colors.iter().map(|change| change.scalar_position).collect();
        assert_eq!(positions, [2, 3, 4, 5]);
    }

    #[test]
    fn a_text_shows_the_key_of_a_command() {
        let names = HashMap::from([("JUMP".to_string(), "Spacebar".to_string())]);
        set_key_names(names, Some("Nothing".to_string()));
        let text = "|cffffd200(|KBJUMP|k)|r |KBFLY|k |KBJUMP |Kq1|k";
        let shown = strip_markup(text, &Default::default(), None);
        assert_eq!(shown, "(Spacebar) Nothing |KBJUMP |Kq1|k");
    }
}
