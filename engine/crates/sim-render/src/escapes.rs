//! The codes that start with a bar. One scan for what a text shows, for its colors and for the
//! cursor of an edit box.

use crate::consume_plural_escape;
use crate::wow_markup::consume_key_name;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Piece {
    /// Something that shows: a letter, two bars, a line break, the name of a key.
    Shown,
    Color,
    ColorEnd,
    LinkStart,
    LinkEnd,
    Icon,
}

/// The piece that starts with the bar at the start of a text, and its length in bytes. What it
/// shows is added to `shown`. A bar without a complete code after it shows itself, as in the
/// client (whoa, `GxuDetermineQuotedCode`).
pub(crate) fn read_escape(text: &str, shown: &mut String) -> (Piece, usize) {
    if let Some(piece) = code_without_text(text) {
        return piece;
    }
    let after_bar = &text[1..];
    let mut letters = after_bar.chars().peekable();
    let is_replaced = match letters.peek() {
        Some('|') => return show(shown, '|', 2),
        Some('n' | 'N') => return show(shown, '\n', 2),
        Some('4') => consume_plural_escape(&mut letters, shown),
        Some('K') => consume_key_name(&mut letters, shown),
        _ => false,
    };
    if is_replaced {
        let rest: usize = letters.map(char::len_utf8).sum();
        return (Piece::Shown, text.len() - rest);
    }
    show(shown, '|', 1)
}

fn show(shown: &mut String, letter: char, bytes: usize) -> (Piece, usize) {
    shown.push(letter);
    (Piece::Shown, bytes)
}

fn code_without_text(text: &str) -> Option<(Piece, usize)> {
    Some(match text[1..].chars().next()? {
        'c' | 'C' => (Piece::Color, color_length(text)?),
        'r' | 'R' => (Piece::ColorEnd, 2),
        'H' => (Piece::LinkStart, link_start_length(text)?),
        'h' => (Piece::LinkEnd, 2),
        'T' => (Piece::Icon, icon_length(text, "|t")?),
        'A' => (Piece::Icon, icon_length(text, "|a")?),
        _ => return None,
    })
}

/// `|cAARRGGBB`, or `|cn<name>:` with the name of a color. A name without its colon ends at the
/// next bar, as it can hold none.
fn color_length(text: &str) -> Option<usize> {
    if text[2..].starts_with('n') {
        let end = 3 + text[3..].find([':', '|'])?;
        return Some(end + usize::from(text[end..].starts_with(':')));
    }
    let digits = text.get(2..10)?;
    let is_color = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    is_color.then_some(10)
}

/// `|H<data>|h`, with a label after it. The data may hold the protected name of a friend.
fn link_start_length(text: &str) -> Option<usize> {
    let data = text[2..].find("|h")?;
    let label = &text[data + 4..];
    (data > 0 && !label.is_empty() && !label.starts_with("|h")).then_some(data + 4)
}

/// `|T<file>|t` and `|A<atlas>|a`.
fn icon_length(text: &str, end: &str) -> Option<usize> {
    let data = text[2..].find('|')?;
    let is_closed = data > 0 && text[2 + data..].starts_with(end);
    is_closed.then_some(data + 4)
}

/// How many letters show before a byte of a text.
pub(crate) fn shown_letters_before(text: &str, end: usize) -> usize {
    let mut shown = String::new();
    let mut position = 0;
    while position < end {
        let bar = text[position..end].find('|');
        let next = bar.map_or(end, |bar| position + bar);
        shown.push_str(&text[position..next]);
        position = next;
        if position < end {
            position += read_escape(&text[position..], &mut shown).1;
        }
    }
    shown.chars().count()
}

#[cfg(test)]
mod tests {
    use crate::strip_wow_markup;

    #[test]
    fn a_code_that_is_not_complete_shows_itself() {
        for text in [
            "|cffff",
            "|cXXYYZZ00x",
            "|cffffffé",
            "|cnBroken",
            "|H|hx|h",
            "|Hx|h",
            "|Hx",
            "|Tfoo",
            "|T|t",
            "|Afoo|t",
            "|K",
            "|4one",
            "a|",
        ] {
            let expected = text.replace("|h", "").replace("|r", "");
            assert_eq!(strip_wow_markup(text), expected, "{text}");
        }
    }

    #[test]
    fn complete_codes_do_not_show() {
        for (text, shown) in [
            ("|cff00ff00ok|r", "ok"),
            ("|CFFFFFFFFok|R", "ok"),
            ("|cnRED:ok|r", "ok"),
            ("|cffa335ee|Hitem:19019|h[A]|h|r", "[A]"),
            ("|HBNplayer:|Kq1|k:7|hx|h", "x"),
            ("|Ticon:16|tx|A:atlas:1:1|a", "x"),
            ("a||b|nc|Nd", "a|b\nc\nd"),
            ("2 |4day:days; left", "2 days left"),
        ] {
            assert_eq!(strip_wow_markup(text), shown, "{text}");
        }
    }
}
