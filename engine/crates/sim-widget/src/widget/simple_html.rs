//! What a SimpleHTML frame knows about its page. The texts and pictures of the page are regions
//! of the frame. See docs/specs/simple-html.md.

/// The kinds of text. Each has a font of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HtmlTextType {
    P,
    H1,
    H2,
    H3,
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
}

impl Default for SimpleHtmlData {
    fn default() -> Self {
        Self {
            hyperlink_format: "|H%s|h%s|h".to_string(),
            resize_to_fit_contents: false,
            blocks: Vec::new(),
            spare_regions: Vec::new(),
        }
    }
}
