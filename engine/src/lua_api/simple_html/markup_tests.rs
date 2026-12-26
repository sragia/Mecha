use super::*;

const LINK: &str = "|H%s|h%s|h";

fn page(body: &str) -> Vec<Block> {
    read_page(&format!("<html><body>{body}</body></html>"), LINK).expect("a page")
}

fn text(text_type: HtmlTextType, align: Option<TextJustify>, text: &str) -> Block {
    Block::Text(Paragraph {
        text_type,
        align,
        text: text.to_string(),
    })
}

fn plain(content: &str) -> Block {
    text(HtmlTextType::P, None, content)
}

fn image(body: &str) -> Image {
    match page(body).pop() {
        Some(Block::Image(image)) => image,
        other => panic!("{body}: {other:?}"),
    }
}

#[test]
fn a_page_has_texts_of_four_kinds() {
    let blocks = page(
        "<H1>One</H1><h2 align=\"center\">Two</h2><H3 ALIGN='RIGHT'>Three</H3><p align=\"\">Four</p>",
    );
    assert_eq!(
        blocks,
        [
            text(HtmlTextType::H1, None, "One"),
            text(HtmlTextType::H2, Some(TextJustify::Center), "Two"),
            text(HtmlTextType::H3, Some(TextJustify::Right), "Three"),
            plain("Four"),
        ]
    );
}

#[test]
fn a_break_is_a_text_of_its_own_between_paragraphs_and_a_code_inside_of_them() {
    assert_eq!(page("<br/><p>a <br/> b</p>"), [plain("\n"), plain("a|nb")]);
}

#[test]
fn white_space_collapses() {
    assert_eq!(page("<p>  a \r\n\t b  </p>"), [plain("a b")]);
    assert_eq!(
        page("<p>a |n b |cffff0000 c|r </p>"),
        [plain("a|nb |cffff0000 c|r")]
    );
    assert_eq!(page("<p> <br/> </p>"), [plain("|n")]);
}

#[test]
fn links_follow_the_format_of_the_frame() {
    let link = "<p>See <a href=\"url:1\">this</a>.</p>";
    assert_eq!(page(link), [plain("See |Hurl:1|hthis|h.")]);
    let source = format!("<html><body>{link}</body></html>");
    assert_eq!(
        read_page(&source, "|cff00ff00|H%s|h[%s]|h|r 100%%"),
        Some(vec![plain("See |cff00ff00|Hurl:1|h[this]|h|r 100%.")])
    );
}

#[test]
fn a_link_needs_an_address_and_a_text() {
    assert_eq!(
        page("<p>a<a>b</a><a href=\"\">c</a><a href=\"d\"/>e</p>"),
        [plain("ae")]
    );
}

#[test]
fn unknown_elements_and_text_outside_of_paragraphs_are_left_out() {
    assert_eq!(
        page("lost <b><p>lost</p></b><p>a <b>lost <br/></b>b</p>"),
        [plain("a b")]
    );
}

#[test]
fn only_the_first_body_counts() {
    let source = "<html><head><p>x</p></head><body><p>a</p></body><body><p>b</p></body></html>";
    assert_eq!(read_page(source, LINK), Some(vec![plain("a")]));
    assert_eq!(read_page("<HTML><BODY/></HTML>", LINK), Some(vec![]));
}

#[test]
fn pictures_left_and_right_float() {
    let left =
        image("<img src=\"Interface/Icons/A\" width=\"64\" height=\"32px\" align=\"left\"/>");
    assert_eq!(left.source, "Interface/Icons/A");
    assert_eq!((left.width, left.height), (64.0, 32.0));
    assert_eq!(
        (left.point, left.floats),
        (Some(AnchorPoint::TopLeft), true)
    );
    let right = image("<img src=\"a\" align=\"RIGHT\"/>");
    assert_eq!(
        (right.point, right.floats),
        (Some(AnchorPoint::TopRight), true)
    );
    assert_eq!((right.width, right.height), (0.0, 0.0));
}

#[test]
fn other_pictures_have_a_place_of_their_own() {
    let centered = image("<img src=\"a\" align=\"center\"/>");
    assert_eq!(
        (centered.point, centered.floats),
        (Some(AnchorPoint::Top), false)
    );
    let plain = image("<img src=\"a\"/>");
    assert_eq!(
        (plain.point, plain.floats),
        (Some(AnchorPoint::TopLeft), false)
    );
    let vertical = image("<img src=\"a\" align=\"middle\"/>");
    assert_eq!((vertical.point, vertical.floats), (None, false));
}

#[test]
fn entities_are_those_of_xml() {
    assert_eq!(
        page("<p>&lt;a&gt; &amp; &quot;b&quot; &apos;c&apos; &#65;&#x42;</p>"),
        [plain("<a> & \"b\" 'c' AB")]
    );
    assert_eq!(
        page("<p><a href=\"a&amp;b\">c</a></p>"),
        [plain("|Ha&b|hc|h")]
    );
}

#[test]
fn comments_and_declarations_pass() {
    let source =
        "<?xml version=\"1.0\"?>\n<!-- a --><html><body><p>b<!-- c -->d</p></body></html>\n";
    assert_eq!(read_page(source, LINK), Some(vec![plain("bd")]));
    assert_eq!(page("<p><![CDATA[a < b]]></p>"), [plain("a < b")]);
}

#[test]
fn a_source_that_is_not_well_formed_is_no_page() {
    let sources = [
        "",
        "plain text",
        "<p>no html</p>",
        "<html><p>no body</p></html>",
        "<html><body><p>never closed</body></html>",
        "<html><body><p>a<br>b</p></body></html>",
        "<html><body><P>a</p></body></html>",
        "<html><body><p>a & b</p></body></html>",
        "<html><body><p>a&nbsp;b</p></body></html>",
        "<html><body><p>a < b</p></body></html>",
        "<html><body><p align=center>a</p></body></html>",
        "<html><body><p align=\"left\" align=\"right\">a</p></body></html>",
        "<html><body><img src=\"a\"width=\"5\"/></body></html>",
        "<html><body><p>a ]]> b &#1;</p></body></html>",
        "<html><body><p>a</p></body></html> after",
        "<html><body><p>a</p></body></html><html/>",
        "before <html><body><p>a</p></body></html>",
        "<html><body><p>a</p>",
    ];
    for source in sources {
        assert_eq!(read_page(source, LINK), None, "{source}");
    }
}
