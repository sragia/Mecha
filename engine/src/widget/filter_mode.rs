//! Texture filter modes of `SetTexture` and `SetAtlas`.

/// Per warcraft.wiki.gg (`TextureBase:SetTexture`): LINEAR is the default and
/// filters bilinearly, TRILINEAR also samples mipmaps, NEAREST does neither.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FilterMode {
    #[default]
    Linear,
    Trilinear,
    Nearest,
}

impl FilterMode {
    pub fn from_wow_str(name: &str) -> Option<Self> {
        Some(match name.to_ascii_uppercase().as_str() {
            "LINEAR" => Self::Linear,
            "TRILINEAR" => Self::Trilinear,
            "NEAREST" => Self::Nearest,
            _ => return None,
        })
    }
}
