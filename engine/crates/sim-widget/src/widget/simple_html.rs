//! What a SimpleHTML frame knows about its page. The texts and pictures of the page are regions
//! of the frame. See docs/specs/simple-html.md.

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
/// The kinds of text. Each has a font of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HtmlTextType {
    P,
    H1,
    H2,
    H3,
=======
use std::collections::HashMap;

/// Per-textType style (h1, h2, h3, p, etc.)
#[derive(Debug, Clone, PartialEq)]
pub struct TextStyle {
    pub font: Option<String>,
    pub font_size: f32,
    pub font_object: Option<String>,
    pub text_color: (f32, f32, f32, f32),
    pub shadow_color: (f32, f32, f32, f32),
    pub shadow_offset: (f32, f32),
    pub spacing: f32,
    pub justify_h: String,
    pub justify_v: String,
    pub indented_word_wrap: bool,
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

impl HtmlTextType {
    pub const ALL: [Self; 4] = [Self::P, Self::H1, Self::H2, Self::H3];

    /// In upper or lower case.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|text_type| text_type.name().eq_ignore_ascii_case(name))
    }

    /// As `GetTextData` gives it.
    pub fn name(self) -> &'static str {
        match self {
            Self::P => "P",
            Self::H1 => "H1",
            Self::H2 => "H2",
            Self::H3 => "H3",
        }
    }
}

/// A text or a picture of the page.
#[derive(Debug, Clone)]
pub struct HtmlBlock {
    /// The FontString or the Texture.
    pub region: u64,
    /// From the bottom of the text before it, or from the top of the frame.
    pub gap: f32,
    pub content: HtmlContent,
}

#[derive(Debug, Clone)]
pub enum HtmlContent {
    Text {
        text_type: HtmlTextType,
        /// What the FontString shows as soon as it has a font.
        waiting: Option<HtmlText>,
    },
    Image {
        height: f32,
    },
}

#[derive(Debug, Clone)]
pub struct HtmlText {
    pub text: String,
    pub secret: bool,
}

/// State of a SimpleHTML frame.
#[derive(Debug)]
pub struct SimpleHtmlData {
    pub hyperlink_format: String,
    pub resize_to_fit_contents: bool,
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    /// In the order of the page.
    pub blocks: Vec<HtmlBlock>,
    /// Regions of former pages, for the next one.
    pub spare_regions: Vec<u64>,
}

impl SimpleHtmlData {
    /// What a FontString of the page shows as soon as it has a font.
    pub fn take_waiting_text(&mut self, region: u64) -> Option<HtmlText> {
        let mut blocks = self.blocks.iter_mut();
        let block = blocks.find(|block| block.region == region)?;
        match &mut block.content {
            HtmlContent::Text { waiting, .. } => waiting.take(),
            HtmlContent::Image { .. } => None,
        }
    }
=======
    pub text_styles: HashMap<String, TextStyle>,
    /// FontString of each text block that a hyperlink script has named, by
    /// block index.
    pub block_regions: HashMap<usize, u64>,
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

impl Default for SimpleHtmlData {
    fn default() -> Self {
        Self {
            hyperlink_format: "|H%s|h%s|h".to_string(),
            resize_to_fit_contents: false,
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
            blocks: Vec::new(),
            spare_regions: Vec::new(),
=======
            text_styles: HashMap::new(),
            block_regions: HashMap::new(),
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        }
    }
}
