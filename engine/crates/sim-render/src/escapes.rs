//! The codes that start with a bar. One scan for what a text shows, for its colors and for the
//! cursor of an edit box.

use std::ops::Range;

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

/// How many bytes show before a position in a text, which counts letters with all codes.
pub fn shown_bytes_before(text: &str, position: usize) -> usize {
    let mut shown = String::new();
    let mut rest = text;
    let mut letters_left = position;
    while letters_left > 0 && !rest.is_empty() {
        let plain = &rest[..rest.find('|').unwrap_or(rest.len())];
        if let Some((byte, _)) = plain.char_indices().nth(letters_left) {
            return shown.len() + byte;
        }
        shown.push_str(plain);
        letters_left -= plain.chars().count();
        rest = &rest[plain.len()..];
        if letters_left == 0 || rest.is_empty() {
            break;
        }
        let shown_before = shown.len();
        let (_, bytes) = read_escape(rest, &mut shown);
        let letters = rest[..bytes].chars().count();
        if letters > letters_left {
            return shown_before;
        }
        letters_left -= letters;
        rest = &rest[bytes..];
    }
    shown.len()
}

/// The part of a text that shows the given bytes, with its colors, but without links and icons.
pub fn part_with_colors(text: &str, range: Range<usize>) -> String {
    let mut part = String::new();
    let mut colors = Vec::new();
    let mut has_started = false;
    let mut shown = String::new();
    let mut rest = text;
    while !rest.is_empty() && shown.len() < range.end {
        let shown_before = shown.len();
        let bar = rest.find('|').unwrap_or(rest.len());
        let (piece, bytes) = if bar > 0 {
            shown.push_str(&rest[..bar]);
            (Piece::Shown, bar)
        } else {
            read_escape(rest, &mut shown)
        };
        let code = &rest[..bytes];
        rest = &rest[bytes..];
        match piece {
            Piece::Color => colors.push(code),
            Piece::ColorEnd => {
                colors.pop();
            }
            _ => {}
        }
        let start = range.start.max(shown_before);
        if piece == Piece::Shown && start < shown.len() {
            if !has_started {
                has_started = true;
                part.extend(colors.iter().copied());
            }
            let letters = &shown[start..range.end.min(shown.len())];
            part.push_str(&letters.replace('|', "||"));
        } else if has_started && matches!(piece, Piece::Color | Piece::ColorEnd) {
            part.push_str(code);
        }
    }
    part
}

#[cfg(test)]
mod tests {
    use super::{part_with_colors, shown_bytes_before};
    use crate::strip_wow_markup;

    #[test]
    fn a_position_counts_the_codes_before_it() {
        let text = "é|cffff0000b||c|r|Ticon|td";
        for (position, shown) in [
            (0, 0),
            (1, 2),
            (5, 2),
            (11, 2),
            (12, 3),
            (13, 3),
            (14, 4),
            (15, 5),
        ] {
            assert_eq!(shown_bytes_before(text, position), shown, "{position}");
        }
        assert_eq!(shown_bytes_before(text, 17), 5);
        assert_eq!(shown_bytes_before(text, 25), 5);
        assert_eq!(shown_bytes_before(text, 26), 6);
        assert_eq!(shown_bytes_before(text, 99), 6);
    }

    #[test]
    fn a_part_keeps_its_colors() {
        let text = "ab|cffff0000c|cnBLUE:d||e|rf|rg|Hitem:1|h[link]|h|Ticon|t2 |4day:days;";
        let shown = strip_wow_markup(text);
        assert_eq!(shown, "abcd|efg[link]2 days");
        for (range, part) in [
            (0..1, "a"),
            (1..3, "b|cffff0000c"),
            (2..3, "|cffff0000c"),
            (3..5, "|cffff0000|cnBLUE:d||"),
            (4..7, "|cffff0000|cnBLUE:||e|rf"),
            (7..9, "g["),
            (9..99, "link]2 days"),
        ] {
            assert_eq!(part_with_colors(text, range.clone()), part, "{range:?}");
            let shown_part = &shown[range.start..range.end.min(shown.len())];
            assert_eq!(strip_wow_markup(part), shown_part, "{range:?}");
        }
        assert_eq!(part_with_colors("a|cffff0000b", 1..1), "");
    }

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
