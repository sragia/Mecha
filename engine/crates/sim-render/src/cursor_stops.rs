//! Where the text cursor of an edit box can stand. A color code belongs to the letter after it,
//! `|r` to the letter before it, and a link with its colors is one step, so a key never seems to
//! do nothing. The client walks through its text in the same way (whoa,
//! `CSimpleEditBox::GetNumToLen`).

use std::ops::Range;

use crate::escapes::{Piece, read_escape};

/// A place for the cursor, and the step that leads to it from the place before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorStop {
    /// In letters from the start of the text, with all its codes.
    pub position: usize,
    /// The same place in bytes of the text that shows.
    pub shown: usize,
    /// What the step passes: a letter, `|` for two bars, a line break for `|n`.
    pub letter: char,
    /// The step passes a whole link.
    pub is_link: bool,
}

/// The places of a text in their order. The first one is the start of the text.
pub fn cursor_stops(text: &str) -> Vec<CursorStop> {
    stops(text, true)
}

/// The same with a place after every letter of a link, to count letters.
pub fn letter_stops(text: &str) -> Vec<CursorStop> {
    stops(text, false)
}

fn stops(text: &str, links_are_one_step: bool) -> Vec<CursorStop> {
    let mut stops = Vec::with_capacity(text.len() + 1);
    stops.push(CursorStop {
        position: 0,
        shown: 0,
        letter: '\n',
        is_link: false,
    });
    let mut shown = String::with_capacity(text.len());
    let mut rest = text;
    let mut position = 0;
    let mut in_link = false;
    while let Some(first) = rest.chars().next() {
        let shown_before = shown.len();
        let (piece, bytes) = if first == '|' {
            read_escape(rest, &mut shown)
        } else {
            shown.push(first);
            (Piece::Shown, first.len_utf8())
        };
        position += rest[..bytes].chars().count();
        rest = &rest[bytes..];
        let mut step = |letter, is_link| {
            stops.push(CursorStop {
                position,
                shown: shown.len(),
                letter,
                is_link,
            });
        };
        match piece {
            Piece::LinkStart => in_link = links_are_one_step,
            Piece::LinkEnd if in_link => {
                in_link = false;
                step(']', true);
            }
            _ if in_link => {}
            Piece::Shown => step(shown[shown_before..].chars().next().unwrap_or(' '), false),
            Piece::Color | Piece::Icon => {}
            Piece::ColorEnd | Piece::LinkEnd => {
                if let Some(last) = stops.last_mut().filter(|last| last.position > 0) {
                    last.position = position;
                }
            }
        }
    }
    if stops.last().is_some_and(|last| last.position < position) {
        stops.push(CursorStop {
            position,
            shown: shown.len(),
            letter: ' ',
            is_link: in_link,
        });
    }
    stops
}

/// The place before a position, or after it.
pub fn neighbor(stops: &[CursorStop], position: usize, before: bool) -> usize {
    let index = if before {
        stops.partition_point(|stop| stop.position < position)
    } else {
        stops.partition_point(|stop| stop.position <= position) + 1
    };
    let index = index.saturating_sub(1).min(stops.len().saturating_sub(1));
    stops.get(index).map_or(0, |stop| stop.position)
}

/// The start of the word before a position, or the start of the one after it. INFERRED: letters
/// and digits make up a word, as in the text fields of the system.
pub fn neighbor_word(stops: &[CursorStop], position: usize, before: bool) -> usize {
    let in_word =
        |stop: &CursorStop| stop.is_link || stop.letter.is_alphanumeric() || stop.letter == '_';
    if before {
        let steps = stops.iter().skip(1).rev();
        let mut steps = steps
            .skip_while(|stop| stop.position > position)
            .skip_while(|stop| !in_word(stop))
            .skip_while(|stop| in_word(stop));
        return steps.next().map_or(0, |stop| stop.position);
    }
    let steps = stops.iter().skip_while(|stop| stop.position <= position);
    let mut target = position;
    let mut left_word = false;
    for stop in steps {
        if in_word(stop) {
            if left_word {
                break;
            }
        } else {
            left_word = true;
        }
        target = stop.position;
    }
    target
}

/// A range that has all of the links that it touches.
pub fn with_whole_links(stops: &[CursorStop], range: Range<usize>) -> Range<usize> {
    let start = link_around(stops, range.start).map_or(range.start, |link| link.start);
    let end = link_around(stops, range.end).map_or(range.end, |link| link.end);
    start..end
}

/// The link that a position is inside of.
pub fn link_around(stops: &[CursorStop], position: usize) -> Option<Range<usize>> {
    let index = stops.partition_point(|stop| stop.position <= position);
    let end = stops.get(index)?;
    let start = stops.get(index.checked_sub(1)?)?;
    (end.is_link && start.position < position).then_some(start.position..end.position)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn positions(text: &str) -> Vec<usize> {
        let stops = cursor_stops(text);
        stops.iter().map(|stop| stop.position).collect()
    }

    #[test]
    fn codes_belong_to_their_letters() {
        assert_eq!(positions(""), [0]);
        assert_eq!(positions("ab"), [0, 1, 2]);
        assert_eq!(positions("|cffff0000ab|rc"), [0, 11, 14, 15]);
        assert_eq!(positions("a||b|nc"), [0, 1, 3, 4, 6, 7]);
        assert_eq!(positions("a|cffff0000"), [0, 1, 11]);
        assert_eq!(positions("|cFFFFFF x"), (0..=10).collect::<Vec<_>>());
        assert_eq!(positions("|Ticon:0|tx"), [0, 11]);
        assert_eq!(positions("|cnRED_FONT_COLOR:x|r"), [0, 21]);
    }

    #[test]
    fn a_link_is_one_step() {
        let text = "é |cffa335ee|Hitem:19019|h[Thunderfury]|h|r!";
        let stops = cursor_stops(text);
        let end = text.chars().count() - 1;
        assert_eq!(positions(text), [0, 1, 2, end, end + 1]);
        assert_eq!(link_around(&stops, 2), None);
        assert_eq!(link_around(&stops, 20), Some(2..end));
        assert_eq!(link_around(&stops, end), None);
        assert_eq!(with_whole_links(&stops, 1..20), 1..end);
        assert_eq!(neighbor(&stops, end, true), 2);
        assert_eq!(neighbor(&stops, 2, false), end);
        assert_eq!(neighbor(&stops, 20, true), 2);
        assert_eq!(neighbor(&stops, 20, false), end);
        assert_eq!(neighbor(&stops, end + 1, false), end + 1);
        assert_eq!(neighbor(&stops, 0, true), 0);
    }

    #[test]
    fn letters_count_what_shows() {
        let text = "é|cffa335ee|Hitem:19019|h[Ab]|h|r||";
        let stops = letter_stops(text);
        let shown: Vec<_> = stops.iter().map(|stop| stop.shown).collect();
        assert_eq!(shown, [0, 2, 3, 4, 5, 6, 7]);
        let letters: String = stops.iter().skip(1).map(|stop| stop.letter).collect();
        assert_eq!(letters, "é[Ab]|");
    }

    #[test]
    fn words_end_at_spaces_and_signs() {
        let stops = cursor_stops("/run |cff00ff00print|r(1)");
        let word = |position, before| neighbor_word(&stops, position, before);
        assert_eq!(word(0, false), 1);
        assert_eq!(word(1, false), 5);
        assert_eq!(word(5, false), 23);
        assert_eq!(word(25, true), 23);
        assert_eq!(word(23, true), 5);
        assert_eq!(word(5, true), 1);
        assert_eq!(word(1, true), 0);
    }
}
