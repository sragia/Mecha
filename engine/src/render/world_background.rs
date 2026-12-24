//! The picture behind the UI, where the game shows the 3D world.
//!
//! It belongs to the display, not to the UI: it has no frame, takes no mouse and
//! stays when the UI is hidden.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use image::{ImageDecoder, ImageReader, RgbaImage};

/// Path of the picture to show from the start, or `PLAIN_BLACK`.
pub const ENVIRONMENT_VARIABLE: &str = "MECHA_BACKGROUND";

/// Stands for a black picture in place of a path.
const PLAIN_BLACK: &str = "black";

/// Largest side of the picture on the GPU. Every wgpu device takes 8192.
const MAX_SIDE: u32 = 8192;

/// An opaque picture in sRGB display values.
pub struct WorldBackground {
    pub image: RgbaImage,
    /// Tells pictures apart, so that each is uploaded once.
    pub id: u64,
}

impl std::fmt::Debug for WorldBackground {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WorldBackground")
            .field("size", &self.image.dimensions())
            .field("id", &self.id)
            .finish()
    }
}

impl WorldBackground {
    pub fn new(image: RgbaImage) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        Self {
            image,
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// Read a png or jpg. The kind follows from the contents, not from the name.
    pub fn load(path: &Path) -> Result<Self, String> {
        if path == Path::new(PLAIN_BLACK) {
            let black = image::Rgba([0, 0, 0, 255]);
            return Ok(Self::new(RgbaImage::from_pixel(1, 1, black)));
        }
        let failed = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
        if !path.is_absolute() {
            return Err(failed(&"the path must be absolute"));
        }
        let mut decoder = ImageReader::open(path)
            .and_then(ImageReader::with_guessed_format)
            .map_err(|error| failed(&error))?
            .into_decoder()
            .map_err(|error| failed(&error))?;
        let profile = decoder.icc_profile().ok().flatten();
        let orientation = decoder.orientation();
        let mut picture =
            image::DynamicImage::from_decoder(decoder).map_err(|error| failed(&error))?;
        if let Ok(orientation) = orientation {
            picture.apply_orientation(orientation);
        }
        if picture.width().max(picture.height()) > MAX_SIDE {
            picture = picture.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Triangle);
        }
        let mut image = picture.into_rgba8();
        if let Some(converted) = profile.and_then(|profile| to_srgb(&image, &profile)) {
            image = converted;
        }
        cover_clear_color(&mut image);
        Ok(Self::new(image))
    }

    /// The picture that the environment asks for. Without one there is none.
    pub fn from_environment() -> Option<Arc<Self>> {
        let path = std::env::var_os(ENVIRONMENT_VARIABLE).filter(|path| !path.is_empty())?;
        match Self::load(Path::new(&path)) {
            Ok(background) => Some(Arc::new(background)),
            Err(error) => {
                eprintln!("{ENVIRONMENT_VARIABLE}: {error}");
                None
            }
        }
    }
}

/// Screenshots carry the profile of the monitor, for example Display P3.
fn to_srgb(image: &RgbaImage, profile: &[u8]) -> Option<RgbaImage> {
    use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
    let source = ColorProfile::new_from_slice(profile).ok()?;
    if source.color_space != DataColorSpace::Rgb {
        return None;
    }
    let transform = source
        .create_transform_8bit(
            Layout::Rgba,
            &ColorProfile::new_srgb(),
            Layout::Rgba,
            TransformOptions::default(),
        )
        .ok()?;
    let mut converted = RgbaImage::new(image.width(), image.height());
    transform
        .transform(image.as_raw(), &mut converted)
        .ok()
        .map(|()| converted)
}

/// Transparent parts show what an empty scene shows.
fn cover_clear_color(image: &mut RgbaImage) {
    for pixel in image.pixels_mut().filter(|pixel| pixel.0[3] != 255) {
        let alpha = f32::from(pixel.0[3]) / 255.0;
        for channel in 0..3 {
            let below = super::shader::SCENE_CLEAR_COLOR[channel] * 255.0;
            let above = f32::from(pixel.0[channel]);
            pixel.0[channel] = (above * alpha + below * (1.0 - alpha)).round() as u8;
        }
        pixel.0[3] = 255;
    }
}

/// The part of a picture that covers `target` with its aspect ratio kept, as left,
/// top, width and height between 0 and 1.
pub(super) fn covering_part(picture: (u32, u32), target: (u32, u32)) -> [f32; 4] {
    let ratio =
        (picture.0 as f32 / picture.1 as f32) / (target.0.max(1) as f32 / target.1.max(1) as f32);
    let (width, height) = if ratio > 1.0 {
        (1.0 / ratio, 1.0)
    } else {
        (1.0, ratio)
    };
    [(1.0 - width) / 2.0, (1.0 - height) / 2.0, width, height]
}

/// The picture and its halves down to one pixel, each the mean of four pixels.
pub(super) fn mip_levels(image: &RgbaImage) -> Vec<RgbaImage> {
    let mut levels = vec![image.clone()];
    while let Some(last) = levels
        .last()
        .filter(|last| last.width().max(last.height()) > 1)
    {
        let (width, height) = last.dimensions();
        let half = RgbaImage::from_fn((width / 2).max(1), (height / 2).max(1), |x, y| {
            let mut sum = [2u32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let from =
                    last.get_pixel((2 * x + dx).min(width - 1), (2 * y + dy).min(height - 1));
                for (sum, value) in sum.iter_mut().zip(from.0) {
                    *sum += u32::from(value);
                }
            }
            image::Rgba(sum.map(|sum| (sum / 4) as u8))
        });
        levels.push(half);
    }
    levels
}

#[cfg(test)]
#[path = "world_background_tests.rs"]
mod tests;
