//! Mecha's app icon as RGBA pixels, for the runtime window icon.
//!
//! `../assets/icon` holds the artwork and the scripts that render every format.

pub const SIZE: u32 = 256;
pub const FREEDESKTOP_APP_ID: &str = "com.ossonet.WowUiSim";

static PIXELS: &[u8; (SIZE * SIZE * 4) as usize] = include_bytes!(concat!(
    env!("WOW_UI_SIM_SOURCE_ROOT"),
    "/../assets/icon/icon-256.rgba"
));

/// The icon with the margin that macOS expects around a Dock icon.
pub static DOCK_ICON_PNG: &[u8] = include_bytes!(concat!(
    env!("WOW_UI_SIM_SOURCE_ROOT"),
    "/../assets/icon/icon.png"
));

pub fn render_icon() -> Vec<u8> {
    PIXELS.to_vec()
}
