//! The links of a text: `|H<data>|h<label>|h`.

use std::ops::Range;

use crate::strip_wow_markup;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// What stands between `|H` and `|h`, such as `item:6948`.
    pub data: String,
    /// The link as it is written, with the color code right around it.
    pub text: String,
    /// Where the label stands in the text, in bytes.
    label: Range<usize>,
}

/// Part of a text, and the index of the link whose label it is.
pub struct Part<'a> {
    pub text: &'a str,
    pub link: Option<usize>,
}

pub fn has_links(text: &str) -> bool {
    text.contains("|H")
}

/// The links of a text in reading order. A link without its end is none.
pub fn links(text: &str) -> Vec<Link> {
    let mut links = Vec::new();
    let mut position = 0;
    while let Some(start) = escape(text, position, 'H') {
        let data = start + 2;
        // The data may hold other escapes, such as the protected name of a friend.
        let Some(data_end) = text[data..].find("|h").map(|end| data + end) else {
            break;
        };
        let label = data_end + 2;
        let Some(label_end) = escape(text, label, 'h') else {
            break;
        };
        position = label_end + 2;
        links.push(Link {
            data: text[data..data_end].to_string(),
            text: with_color(text, start..position).to_string(),
            label: label..label_end,
        });
    }
    links
}

/// The text cut at the labels of its links.
pub fn split<'a>(text: &'a str, links: &[Link]) -> Vec<Part<'a>> {
    let mut parts = Vec::new();
    let mut position = 0;
    for (index, link) in links.iter().enumerate() {
        parts.push(Part {
            text: &text[position..link.label.start],
            link: None,
        });
        parts.push(Part {
            text: &text[link.label.clone()],
            link: Some(index),
        });
        position = link.label.end;
    }
    parts.push(Part {
        text: &text[position..],
        link: None,
    });
    parts
}

/// Where the label of a link stands in the visible text, in letters.
pub fn visible_label(text: &str, link: &Link) -> Range<usize> {
    let letters_before = |end: usize| strip_wow_markup(&text[..end]).chars().count();
    letters_before(link.label.start)..letters_before(link.label.end)
}

/// The next `|<letter>` from a position on. Two bars are a visible bar.
fn escape(text: &str, from: usize, letter: char) -> Option<usize> {
    let mut position = from;
    while let Some(bar) = text[position..].find('|').map(|bar| position + bar) {
        let next = text[bar + 1..].chars().next()?;
        if next == letter {
            return Some(bar);
        }
        position = bar + 1 + if next == '|' { 1 } else { 0 };
    }
    None
}

/// INFERRED from the wiki's example, where `SetItemRef` gets the text
/// `|cff71d5ff|Hspell:139:0|h[Renew]|h|r`: a color code and its `|r` right around a link
/// belong to it.
fn with_color(text: &str, link: Range<usize>) -> &str {
    let color = text[..link.start].rfind("|c").filter(|&color| {
        let code = &text[color + 2..link.start];
        let is_name = code.starts_with('n') && code.find(':') == Some(code.len() - 1);
        is_name || code.len() == 8 && code.bytes().all(|digit| digit.is_ascii_hexdigit())
    });
    match color {
        Some(color) if text[link.end..].starts_with("|r") => &text[color..link.end + 2],
        _ => &text[link],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_has_data_a_text_and_a_label() {
        let text = "Got |cff9d9d9d|Hitem:7073|h[Broken Fang]|h|rx2, |Hx|hy|h";
        let found = links(text);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].data, "item:7073");
        assert_eq!(found[0].text, "|cff9d9d9d|Hitem:7073|h[Broken Fang]|h|r");
        assert_eq!(visible_label(text, &found[0]), 4..17);
        assert_eq!(
            (found[1].data.as_str(), found[1].text.as_str()),
            ("x", "|Hx|hy|h")
        );
        assert_eq!(visible_label(text, &found[1]), 21..22);
        let labels = split(text, &found);
        let labels = labels.iter().filter(|part| part.link.is_some());
        assert!(labels.map(|part| part.text).eq(["[Broken Fang]", "y"]));
    }

    #[test]
    fn colors_belong_to_a_link_only_right_around_it() {
        let texts = [
            ("|cnIQ4:|Hitem:1|h[A]|h|r", "|cnIQ4:|Hitem:1|h[A]|h|r"),
            ("|cffffffff|Hitem:1|h[A]|h and|r", "|Hitem:1|h[A]|h"),
            ("|cffffffffsee |Hitem:1|h[A]|h|r", "|Hitem:1|h[A]|h"),
            ("|Hitem:1|h|cffffffff[A]|r|h", "|Hitem:1|h|cffffffff[A]|r|h"),
        ];
        for (text, expected) in texts {
            assert_eq!(links(text)[0].text, expected);
        }
    }

    #[test]
    fn doubled_bars_and_unfinished_links_are_no_links() {
        for text in ["||Hitem:1||h[A]||h", "|Hitem:1", "|Hitem:1|h[A]", "|h[A]|h"] {
            assert!(links(text).is_empty(), "{text}");
        }
        let friend = "|HBNplayer:|Kq1|k:7|h[|Kq1|k||]|h";
        assert_eq!(links(friend)[0].data, "BNplayer:|Kq1|k:7");
        assert_eq!(links(friend)[0].text, friend);
    }
}
