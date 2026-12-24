//! Stand-in pictures for unit portraits.
//!
//! The client renders the head of the unit's 3D model into a texture of its own. Mecha has no
//! models, so it shows the class icon, or a question mark for a creature. The picture is a
//! texture of its own too: coordinates 0 to 1 cover all of it, as they do in the client.

use super::{TextureData, TextureManager};

/// Not a path of the client; whether `GetTexture` names portraits there is not known.
const PREFIX: &str = "MechaPortrait/";
const UNKNOWN: &str = "Interface/ICONS/INV_Misc_QuestionMark";

/// The path of a portrait: `class` is a class token such as `WARRIOR`.
pub(crate) fn portrait_path(class: Option<&str>, round: bool) -> String {
    let shape = if round { "round" } else { "square" };
    format!("{PREFIX}{shape}/{}", class.unwrap_or("unknown"))
}

impl TextureManager {
    /// The picture for a path that `portrait_path` made.
    pub(super) fn load_portrait(&mut self, normalized: &str) -> Option<TextureData> {
        let (shape, class) = normalized.strip_prefix(PREFIX)?.split_once('/')?;
        let atlas = crate::atlas::get_atlas_info(&format!("classicon-{}", class.to_lowercase()));
        let mut picture = match atlas {
            Some(atlas) => {
                let info = atlas.info;
                let edges = [
                    info.left_tex_coord,
                    info.right_tex_coord,
                    info.top_tex_coord,
                    info.bottom_tex_coord,
                ];
                crop(self.load(info.file)?, edges)
            }
            None => self.load(UNKNOWN)?.clone(),
        };
        if shape == "round" {
            cut_circle(&mut picture);
        }
        Some(picture)
    }
}

fn crop(sheet: &TextureData, [left, right, top, bottom]: [f32; 4]) -> TextureData {
    let pixel = |edge: f32, size: u32| (edge * size as f32).round() as u32;
    let (x0, x1) = (pixel(left, sheet.width), pixel(right, sheet.width));
    let (y0, y1) = (pixel(top, sheet.height), pixel(bottom, sheet.height));
    let row = |y: u32| {
        let start = (y * sheet.width + x0) as usize * 4;
        &sheet.pixels[start..start + (x1 - x0) as usize * 4]
    };
    TextureData {
        width: x1 - x0,
        height: y1 - y0,
        pixels: (y0..y1).flat_map(row).copied().collect(),
    }
}

/// Make everything outside the largest centred circle transparent, with a smooth edge.
fn cut_circle(picture: &mut TextureData) {
    let (width, height) = (picture.width as f32, picture.height as f32);
    let radius = width.min(height) / 2.0;
    let columns = picture.width;
    let pixels = std::sync::Arc::make_mut(&mut picture.pixels);
    for (index, pixel) in pixels.chunks_exact_mut(4).enumerate() {
        let x = (index as u32 % columns) as f32 + 0.5 - width / 2.0;
        let y = (index as u32 / columns) as f32 + 0.5 - height / 2.0;
        let coverage = (radius - x.hypot(y) + 0.5).clamp(0.0, 1.0);
        pixel[3] = (f32::from(pixel[3]) * coverage).round() as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_portrait_is_one_cell_of_the_sheet_and_round_unless_unmasked() {
        let pixels = (0..=255u8).flat_map(|cell| [cell, 0, 0, 255]).collect();
        let sheet = TextureData {
            width: 16,
            height: 16,
            pixels,
        };
        let mut cell = crop(&sheet, [0.5, 1.0, 0.0, 0.5]);
        assert_eq!((cell.width, cell.height), (8, 8));
        assert_eq!((cell.pixels[0], cell.pixels[63 * 4]), (8, 127));
        cut_circle(&mut cell);
        assert_eq!(cell.pixels[3], 0, "corner");
        assert_eq!(cell.pixels[(4 * 8 + 4) * 4 + 3], 255, "middle");
    }
}
