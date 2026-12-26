//! Reads the source of a page: `<html><body>` with texts and pictures in it.
//!
//! What counts and what is skipped is that of the 3.3.5 client (whoa and benilla-wotlk,
//! `CSimpleHTML`), which reads the source as XML. INFERRED: 12.2 does the same. All pages in its
//! own texts are well-formed.

use quick_xml::events::attributes::Attribute;
use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use super::HtmlTextType;
use crate::widget::{AnchorPoint, TextJustify};

#[derive(Debug, PartialEq)]
pub enum Block {
    Text(Paragraph),
    Image(Image),
}

#[derive(Debug, PartialEq)]
pub struct Paragraph {
    pub text_type: HtmlTextType,
    /// Without `align`, the font decides.
    pub align: Option<TextJustify>,
    pub text: String,
}

#[derive(Debug, PartialEq)]
pub struct Image {
    pub source: String,
    /// 0 for the size of the file.
    pub width: f32,
    pub height: f32,
    /// Where it hangs. A vertical `align` gives it no place, so that it does not show.
    pub point: Option<AnchorPoint>,
    /// The next text starts beside it instead of below it.
    pub floats: bool,
}

/// The blocks of a page, or none if the source is not a page: the frame then shows it as it is.
pub fn read_page(source: &str, link_format: &str) -> Option<Vec<Block>> {
    let root = read_tree(source).filter(|root| root.is("html"))?;
    let body = root.elements().find(|element| element.is("body"))?;
    let blocks = body.elements();
    Some(
        blocks
            .filter_map(|element| read_block(element, link_format))
            .collect(),
    )
}

/// Unknown elements are left out with all that they contain.
fn read_block(element: &Element, link_format: &str) -> Option<Block> {
    if element.is("img") {
        return Some(Block::Image(read_image(element)));
    }
    if element.is("br") {
        return Some(Block::Text(Paragraph {
            text_type: HtmlTextType::P,
            align: None,
            text: "\n".to_string(),
        }));
    }
    let text_type = HtmlTextType::from_name(&element.name)?;
    let align = element.attribute("align").and_then(read_justification);
    let text = collapse_space(&paragraph_text(element, link_format));
    Some(Block::Text(Paragraph {
        text_type,
        align,
        text,
    }))
}

fn read_justification(align: &str) -> Option<TextJustify> {
    let names = [
        ("left", TextJustify::Left),
        ("center", TextJustify::Center),
        ("right", TextJustify::Right),
    ];
    let mut names = names.into_iter();
    names
        .find(|(name, _)| align.eq_ignore_ascii_case(name))
        .map(|(_, justify)| justify)
}

fn read_image(element: &Element) -> Image {
    let align = element.attribute("align").unwrap_or_default();
    let is_vertical = ["top", "middle", "bottom"]
        .iter()
        .any(|name| align.eq_ignore_ascii_case(name));
    let justify = read_justification(align);
    let point = match justify {
        Some(TextJustify::Center) => AnchorPoint::Top,
        Some(TextJustify::Right) => AnchorPoint::TopRight,
        _ => AnchorPoint::TopLeft,
    };
    let size = |name| element.attribute(name).map_or(0.0, leading_number);
    Image {
        source: element.attribute("src").unwrap_or_default().to_string(),
        width: size("width"),
        height: size("height"),
        point: Some(point).filter(|_| !is_vertical),
        floats: !align.is_empty() && !is_vertical && justify != Some(TextJustify::Center),
    }
}

/// As C's `atof`: `512px` is 512.
fn leading_number(text: &str) -> f32 {
    let text = text.trim_start();
    let is_digit = |c: char| c.is_ascii_digit() || matches!(c, '.' | '+' | '-');
    let end = text.find(|c| !is_digit(c)).unwrap_or(text.len());
    text[..end].parse().unwrap_or(0.0)
}

fn paragraph_text(paragraph: &Element, link_format: &str) -> String {
    let mut text = String::new();
    for node in &paragraph.content {
        match node {
            Node::Text(piece) => text.push_str(piece),
            Node::Element(element) if element.is("br") => text.push_str("|n"),
            Node::Element(element) if element.is("a") => {
                text.push_str(&link_text(element, link_format));
            }
            Node::Element(_) => {}
        }
    }
    text
}

/// A link without an address or without a text leaves nothing.
fn link_text(element: &Element, link_format: &str) -> String {
    let address = element.attribute("href").unwrap_or_default();
    let label = element.own_text();
    if address.is_empty() || label.is_empty() {
        return String::new();
    }
    let mut values = [address, label.as_str()].into_iter();
    let mut text = String::new();
    let mut format = link_format.chars();
    while let Some(c) = format.next() {
        if c != '%' {
            text.push(c);
            continue;
        }
        match format.next() {
            Some('s') => text.push_str(values.next().unwrap_or_default()),
            other => text.extend(other),
        }
    }
    text
}

/// White space becomes one space, and none at the start, at the end and around `|n`.
fn collapse_space(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut line_is_empty = true;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("|n") {
            out.truncate(out.trim_end_matches(' ').len());
            out.push_str("|n");
            line_is_empty = true;
            rest = &rest[2..];
            continue;
        }
        if !matches!(c, ' ' | '\t' | '\n' | '\r') {
            out.push(c);
            line_is_empty = false;
        } else if !line_is_empty && !out.ends_with(' ') {
            out.push(' ');
        }
        rest = &rest[c.len_utf8()..];
    }
    out.truncate(out.trim_end_matches(' ').len());
    out
}

struct Element {
    name: String,
    attributes: Vec<(String, String)>,
    content: Vec<Node>,
}

enum Node {
    Text(String),
    Element(Element),
}

impl Element {
    fn read(tag: &BytesStart<'_>) -> Option<Self> {
        let name = read_name(tag.name().as_ref())?;
        if !has_gaps_between_attributes(tag.attributes_raw()) {
            return None;
        }
        let mut attributes = Vec::new();
        for attribute in tag.attributes() {
            attributes.push(read_attribute(&attribute.ok()?)?);
        }
        Some(Self {
            name,
            attributes,
            content: Vec::new(),
        })
    }

    /// The client compares names without their case.
    fn is(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }

    fn attribute(&self, name: &str) -> Option<&str> {
        let mut attributes = self.attributes.iter();
        attributes
            .find(|(other, _)| other.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    fn elements(&self) -> impl Iterator<Item = &Self> {
        self.content.iter().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            Node::Text(_) => None,
        })
    }

    fn own_text(&self) -> String {
        let pieces = self.content.iter().filter_map(|node| match node {
            Node::Text(text) => Some(text.as_str()),
            Node::Element(_) => None,
        });
        pieces.collect()
    }
}

fn read_name(name: &[u8]) -> Option<String> {
    let name = std::str::from_utf8(name).ok()?;
    let is_start = |c: char| c.is_alphabetic() || matches!(c, '_' | ':');
    let is_part = |c: char| is_start(c) || c.is_numeric() || matches!(c, '-' | '.');
    let is_name = name.starts_with(is_start) && name.chars().all(is_part);
    is_name.then(|| name.to_string())
}

fn read_attribute(attribute: &Attribute<'_>) -> Option<(String, String)> {
    let name = read_name(attribute.key.as_ref())?;
    if attribute.value.contains(&b'<') {
        return None;
    }
    let value = attribute.normalized_value(XmlVersion::Implicit1_0).ok()?;
    is_allowed(&value).then(|| (name, value.into_owned()))
}

fn has_gaps_between_attributes(source: &[u8]) -> bool {
    let mut quote = None;
    let mut bytes = source.iter().copied().peekable();
    while let Some(byte) = bytes.next() {
        if quote == Some(byte) {
            quote = None;
            if bytes.peek().is_some_and(|next| !next.is_ascii_whitespace()) {
                return false;
            }
        } else if quote.is_none() && matches!(byte, b'"' | b'\'') {
            quote = Some(byte);
        }
    }
    true
}

/// XML has no control characters, not even as numbers.
fn is_allowed(text: &str) -> bool {
    !text.contains(|c: char| c < ' ' && !c.is_ascii_whitespace())
}

/// The document while it is read: the elements that are still open, and the root after its end.
#[derive(Default)]
struct Tree {
    open: Vec<Element>,
    root: Option<Element>,
}

impl Tree {
    fn start(&mut self, element: Element) -> Option<()> {
        if self.open.is_empty() && self.root.is_some() {
            return None;
        }
        self.open.push(element);
        Some(())
    }

    fn end(&mut self) -> Option<()> {
        let element = self.open.pop()?;
        match self.open.last_mut() {
            Some(parent) => parent.content.push(Node::Element(element)),
            None => self.root = Some(element),
        }
        Some(())
    }

    /// Only white space may stand outside of the root.
    fn add_text(&mut self, text: &str) -> Option<()> {
        if !is_allowed(text) {
            return None;
        }
        match self.open.last_mut() {
            Some(element) => element.content.push(Node::Text(text.to_string())),
            None if text.trim().is_empty() => {}
            None => return None,
        }
        Some(())
    }
}

/// The root element, if the whole source is well-formed.
fn read_tree(source: &str) -> Option<Element> {
    let mut reader = Reader::from_str(source);
    reader.config_mut().check_comments = true;
    let mut tree = Tree::default();
    loop {
        match reader.read_event().ok()? {
            Event::Start(tag) => tree.start(Element::read(&tag)?)?,
            Event::Empty(tag) => {
                tree.start(Element::read(&tag)?)?;
                tree.end()?;
            }
            Event::End(_) => tree.end()?,
            Event::Text(text) => {
                let text = text.decode().ok()?;
                tree.add_text(Some(&*text).filter(|text| !text.contains("]]>"))?)?;
            }
            Event::CData(text) => tree.add_text(&text.decode().ok()?)?,
            Event::GeneralRef(entity) => tree.add_text(&read_entity(&entity)?)?,
            Event::Comment(_) | Event::PI(_) | Event::Decl(_) | Event::DocType(_) => {}
            Event::Eof => return tree.root.filter(|_| tree.open.is_empty()),
        }
    }
}

/// XML knows five names and the numbers, but not `&nbsp;`.
fn read_entity(entity: &BytesRef<'_>) -> Option<String> {
    if let Some(c) = entity.resolve_char_ref().ok()? {
        return Some(c.to_string());
    }
    let name = entity.decode().ok()?;
    quick_xml::escape::resolve_predefined_entity(&name).map(str::to_string)
}

#[cfg(test)]
#[path = "markup_tests.rs"]
mod tests;
