use super::*;
use crate::render::headless::render_scene_over_background;
use crate::render::{BlendMode, QuadBatch};
use image::Rgba;

const RED: Rgba<u8> = Rgba([200, 0, 0, 255]);
const BLUE: Rgba<u8> = Rgba([0, 0, 200, 255]);

fn render(background: Option<RgbaImage>, batch: &QuadBatch, width: u32, height: u32) -> RgbaImage {
    render_scene_over_background(
        batch,
        &mut crate::texture::TextureManager::new(),
        width,
        height,
        None,
        None,
        background.map(|image| Arc::new(WorldBackground::new(image))),
    )
    .expect("headless render")
}

#[test]
fn the_picture_covers_the_scene_and_keeps_its_shape() {
    assert_eq!(covering_part((200, 100), (100, 100)), [0.25, 0.0, 0.5, 1.0]);
    assert_eq!(covering_part((100, 200), (100, 100)), [0.0, 0.25, 1.0, 0.5]);
    assert_eq!(covering_part((300, 200), (150, 100)), [0.0, 0.0, 1.0, 1.0]);
    // The outer quarters of a wide picture fall outside a square scene.
    let wide = RgbaImage::from_fn(
        80,
        40,
        |x, _| if (20..60).contains(&x) { RED } else { BLUE },
    );
    let image = render(Some(wide), &QuadBatch::new(), 40, 40);
    assert!(
        image
            .enumerate_pixels()
            .all(|(x, _, pixel)| { x == 0 || x == 39 || *pixel == RED })
    );
}

#[test]
fn additive_art_adds_to_the_picture() {
    let mut batch = QuadBatch::new();
    batch.push_quad(
        iced::Rectangle::with_size(iced::Size::new(8.0, 16.0)),
        iced::Rectangle::with_size(iced::Size::new(1.0, 1.0)),
        [0.0, 0.4, 0.0, 1.0],
        -1,
        BlendMode::Additive,
    );
    let image = render(Some(RgbaImage::from_pixel(4, 4, RED)), &batch, 16, 16);
    assert_eq!(*image.get_pixel(4, 8), Rgba([200, 102, 0, 255]));
    assert_eq!(*image.get_pixel(12, 8), RED);
}

#[test]
fn without_a_picture_the_scene_is_as_before() {
    let batch = QuadBatch::new();
    let before = crate::render::headless::render_to_image(
        &batch,
        &mut crate::texture::TextureManager::new(),
        8,
        8,
        None,
    )
    .expect("headless render");
    assert_eq!(render(None, &batch, 8, 8), before);
}

#[test]
fn unreadable_files_give_a_message_with_their_path() {
    let directory = tempfile::tempdir().unwrap();
    let text = directory.path().join("text.png");
    std::fs::write(&text, "no picture").unwrap();
    for path in [
        directory.path().join("missing.png"),
        text,
        "relative.png".into(),
    ] {
        let error = WorldBackground::load(&path).unwrap_err();
        assert!(error.contains(&*path.to_string_lossy()), "{error}");
    }
}

#[test]
fn a_transparent_picture_shows_the_empty_scene_through() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("clear.png");
    RgbaImage::from_pixel(2, 2, Rgba([255, 255, 255, 0]))
        .save(&path)
        .unwrap();
    let background = WorldBackground::load(&path).unwrap();
    assert_eq!(*background.image.get_pixel(0, 0), Rgba([26, 28, 36, 255]));
}

#[test]
fn plain_black_needs_no_file() {
    let background = WorldBackground::load(Path::new("black")).unwrap();
    let image = render_scene_over_background(
        &QuadBatch::new(),
        &mut crate::texture::TextureManager::new(),
        8,
        8,
        None,
        None,
        Some(Arc::new(background)),
    )
    .expect("headless render");
    assert!(image.pixels().all(|pixel| *pixel == Rgba([0, 0, 0, 255])));
}
