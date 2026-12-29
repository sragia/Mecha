//! Font management using cosmic-text.
//!
//! Loads WoW TTF fonts into a cosmic-text FontSystem for text shaping,
//! measurement, and glyph rasterization. Provides mapping from WoW font
//! paths (e.g. `Fonts\\FRIZQT__.TTF`) to fontdb family names.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use cosmic_text::fontdb;

use crate::render::indented_wrap::{Wrap, drawn_line_count, placed_runs, shape_tail, wrap_limit};
use crate::render::inline_layout::{InlineBlock, InlineLayoutSpec, InlineTextRun, lay_out_block};

/// WoW font path constants (as they appear in Lua/XML).
const WOW_FONT_FRIZ: &str = "Fonts\\FRIZQT__.TTF";

/// Default WoW font (Friz Quadrata).
pub const DEFAULT_WOW_FONT: &str = WOW_FONT_FRIZ;

/// Size of the glyph atlas texture in pixels.
pub(crate) const GLYPH_ATLAS_SIZE: u32 = 2048;

pub(crate) use sim_render::font::spaced_text_height;
pub use sim_render::font::{
    LineMetrics, LineRule, baseline_offset, ceil_to_pixel, line_height, line_height_for_font_size,
    line_metrics, message_slot_pitch,
};

/// A font file of the client, `Fonts\\<filename>`.
struct WowFontFile {
    filename: &'static str,
    #[cfg(feature = "casc")]
    file_id: u32,
    #[cfg(feature = "casc")]
    encoding_key_hex: &'static str,
}

/// The fonts of the game, the same in every client. The first [`STARTUP_FONTS`] are loaded
/// at the start, the others when a text uses them.
#[rustfmt::skip]
const WOW_FONT_FILES: &[WowFontFile] = &[
    client_font("FRIZQT__.TTF", 615960, "DB472FF5CA74465BAA066021CD837645"),
    client_font("ARIALN.TTF", 615958, "B118D76FD2E2BDA9AAB0118B508D0FB1"),
    client_font("FRIZQT___CYR.TTF", 615971, "78AEBA943ABCFF292438DA989CC1E728"),
    client_font("MORPHEUS.TTF", 615962, "81DFB1A8D2E8E5F88CC52B87184D1888"),
    client_font("MORPHEUS_CYR.TTF", 615976, "6F7F97CE27CC21B3CE3FB7DEC042EF6F"),
    client_font("SKURRI.TTF", 615961, "71642D3EFE9972983D3B4C5265402E93"),
    client_font("SKURRI_CYR.TTF", 615973, "39512C75D1D6190C4318EB73365190E4"),
    client_font("K_Pagetext.TTF", 615972, "68B4590641A67D22C60A9C764AA8F639"),
    client_font("K_Damage.TTF", 615975, "267124985FE8E273FE9954DD59C57E2E"),
    client_font("2002.TTF", 615966, "D578A1888E2E5A893FBC6E28439233C6"),
    client_font("2002B.TTF", 615968, "3483B67B7BD51D228DA40FDA2E54BBA2"),
    client_font("ARHei.ttf", 615964, "F622A11C55EE13A97DCEDD7D1E4CDBAD"),
    client_font("ARHeiUHK_BD.TTF", 2888293, "A3E48035D0EFADD3F0A7B3DC8A3AB503"),
    client_font("ARKai_C.ttf", 615970, "B06A317EAF8BD5166331CA2796015B73"),
    client_font("ARKai_T.ttf", 615974, "E2DFFF92C883E2A321CED396767E79DA"),
    client_font("bHEI00M.TTF", 615969, "6AD9B2C4A54D15683700CEB6263DFE05"),
    client_font("bHEI01B.TTF", 615977, "AEF77F819D6C1AB29C34B104BAFEC3AA"),
    client_font("bKAI00M.TTF", 615965, "1056AFA8FA4B3589FC2FD6869057D3AC"),
    client_font("bLEI00D.TTF", 615963, "C0558AB41E6E62016686CF61AE0EC207"),
    client_font("NIM_____.ttf", 615967, "9121A2106C56B6D2D4864B94C9E45204"),
];

const STARTUP_FONTS: usize = 3;

const fn client_font(
    filename: &'static str,
    #[cfg_attr(not(feature = "casc"), allow(unused))] file_id: u32,
    #[cfg_attr(not(feature = "casc"), allow(unused))] encoding_key_hex: &'static str,
) -> WowFontFile {
    WowFontFile {
        filename,
        #[cfg(feature = "casc")]
        file_id,
        #[cfg(feature = "casc")]
        encoding_key_hex,
    }
}

impl WowFontFile {
    fn wow_path(&self) -> String {
        format!("Fonts\\{}", self.filename)
    }
}

fn client_font_file(wow_path: &str) -> Option<&'static WowFontFile> {
    let key = normalize_wow_path(wow_path);
    WOW_FONT_FILES
        .iter()
        .find(|file| normalize_wow_path(&file.wow_path()) == key)
}

/// Manages WoW fonts via cosmic-text.
///
/// Holds a `FontSystem` with only the WoW TTF fonts loaded (no system fonts),
/// a `SwashCache` for glyph rasterization, and a mapping from WoW font paths
/// to fontdb family names.
pub struct WowFontSystem {
    pub font_system: cosmic_text::FontSystem,
    pub swash_cache: cosmic_text::SwashCache,
    pub(super) scale_context: swash::scale::ScaleContext,
    /// Map from normalized WoW font path (uppercase) to family name.
    font_map: HashMap<String, String>,
    /// Font paths without a readable font file.
    missing_fonts: HashSet<String>,
    /// Physical pixels per screen unit.
    raster_scale: f32,
    /// Advance widths and kerning, read once per font.
    advances: HashMap<cosmic_text::fontdb::ID, FontAdvances>,
}

/// FreeType's 26.6 fixed point.
fn to_26_6(pixels: f32) -> f32 {
    (pixels * 64.0).round() / 64.0
}

fn snapped_advance(pixels: f32) -> f32 {
    to_26_6(pixels).floor() + 1.0
}

/// Horizontal metrics of one font in em.
#[derive(Default)]
struct FontAdvances {
    glyphs: HashMap<char, Option<(u16, f32)>>,
    pairs: HashMap<(u16, u16), f32>,
}

impl FontAdvances {
    fn new(font: &cosmic_text::Font) -> Self {
        let font = font.as_swash();
        let em = f32::from(font.metrics(&[]).units_per_em);
        let pairs = font
            .table(u32::from_be_bytes(*b"kern"))
            .map(|table| kern_pairs(table, em))
            .unwrap_or_default();
        Self {
            glyphs: HashMap::new(),
            pairs,
        }
    }

    /// The character's glyph and advance width, or `None` when the font lacks it.
    fn glyph(&mut self, font: &cosmic_text::Font, character: char) -> Option<(u16, f32)> {
        *self.glyphs.entry(character).or_insert_with(|| {
            let font = font.as_swash();
            let glyph = font.charmap().map(character);
            let metrics = font.glyph_metrics(&[]);
            let em = f32::from(font.metrics(&[]).units_per_em);
            (glyph != 0).then(|| (glyph, metrics.advance_width(glyph) / em))
        })
    }

    fn kerning(&self, left: u16, right: u16) -> f32 {
        self.pairs.get(&(left, right)).copied().unwrap_or(0.0)
    }
}

/// The horizontal pairs of a `kern` table (version 0, subtable format 0).
fn kern_pairs(table: &[u8], em: f32) -> HashMap<(u16, u16), f32> {
    let word = |at: usize| Some(u16::from_be_bytes([*table.get(at)?, *table.get(at + 1)?]));
    let mut pairs = HashMap::new();
    let mut read = || {
        let mut start = 4;
        for _ in 0..word(2).filter(|_| word(0) == Some(0))? {
            let (length, coverage) = (word(start + 2)?, word(start + 4)?);
            if coverage == 1 {
                for pair in 0..usize::from(word(start + 6)?) {
                    let at = start + 14 + pair * 6;
                    let value = f32::from(word(at + 4)?.cast_signed());
                    pairs.insert((word(at)?, word(at + 2)?), value / em);
                }
            }
            start += usize::from(length);
        }
        Some(())
    };
    read();
    pairs
}

impl std::fmt::Debug for WowFontSystem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WowFontSystem")
            .field("fonts", &self.font_map.keys().collect::<Vec<_>>())
            .finish()
    }
}

#[cfg(feature = "casc")]
use std::sync::OnceLock;

#[cfg(feature = "casc")]
static FONT_CASC_INITIALIZED: OnceLock<bool> = OnceLock::new();
#[cfg(feature = "casc")]
static FONT_CASC_RESOLUTION_CACHE: OnceLock<
    Option<asset_resolver::casc_cache::CascResolutionCache>,
> = OnceLock::new();
#[cfg(feature = "casc")]
static FONT_CASC_READER: OnceLock<Option<cascette_client_storage::Installation>> = OnceLock::new();

#[cfg(feature = "casc")]
fn casc_enabled() -> bool {
    *FONT_CASC_INITIALIZED.get_or_init(|| {
        // Opt-out: WOW_SIM_CASC=0 disables. Anything else (or unset) enables.
        if std::env::var("WOW_SIM_CASC").ok().as_deref() == Some("0") {
            return false;
        }
        // Require a discoverable WoW install, otherwise no point trying.
        asset_resolver::wow_install_path().is_some()
    })
}

#[cfg(feature = "casc")]
fn try_casc_font_bytes(font_file: &WowFontFile) -> Option<Vec<u8>> {
    if !casc_enabled() {
        return None;
    }
    if let Some(bytes) = read_cached_font_bytes(font_file.filename) {
        return Some(bytes);
    }
    let by_file_id = || {
        casc_resolution_contains_fdid(font_file.file_id)
            .then(|| crate::asset_resolver_config::resolver().resolve_bytes(font_file.file_id))?
    };
    let bytes =
        by_file_id().or_else(|| try_casc_font_bytes_by_encoding_key(font_file.encoding_key_hex))?;
    write_cached_font_bytes(font_file.filename, &bytes);
    Some(bytes)
}

#[cfg(feature = "casc")]
fn read_cached_font_bytes(filename: &str) -> Option<Vec<u8>> {
    std::fs::read(font_cache_path(filename)?).ok()
}

#[cfg(feature = "casc")]
fn write_cached_font_bytes(filename: &str, bytes: &[u8]) {
    let Some(path) = font_cache_path(filename) else {
        return;
    };
    let Some(parent) = path.parent() else {
        return;
    };
    if std::fs::create_dir_all(parent).is_ok() {
        let _ = std::fs::write(path, bytes);
    }
}

#[cfg(feature = "casc")]
fn font_cache_path(filename: &str) -> Option<std::path::PathBuf> {
    Some(dirs::cache_dir()?.join("wow-ui-sim/fonts").join(filename))
}

#[cfg(feature = "casc")]
fn try_casc_font_bytes_by_encoding_key(encoding_key_hex: &str) -> Option<Vec<u8>> {
    let reader = FONT_CASC_READER
        .get_or_init(init_casc_font_reader)
        .as_ref()?;
    let encoding_key = encoding_key_from_hex(encoding_key_hex)?;
    run_font_casc_async(reader.read_file_by_encoding_key(&encoding_key)).ok()
}

#[cfg(feature = "casc")]
fn init_casc_font_reader() -> Option<cascette_client_storage::Installation> {
    let data_path = asset_resolver::wow_data_path()?;
    let install = timed_font_phase("font CASC installation opened", || {
        cascette_client_storage::Installation::open(data_path)
    })
    .ok()?;
    timed_font_phase("font CASC installation initialized", || {
        run_font_casc_async(install.initialize())
    })
    .ok()?;
    Some(install)
}

#[cfg(feature = "casc")]
fn run_font_casc_async<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("font CASC runtime")
        .block_on(future)
}

#[cfg(feature = "casc")]
fn encoding_key_from_hex(hex: &str) -> Option<cascette_crypto::EncodingKey> {
    let bytes = parse_hex_16(hex)?;
    Some(cascette_crypto::EncodingKey::from_bytes(bytes))
}

#[cfg(feature = "casc")]
fn parse_hex_16(hex: &str) -> Option<[u8; 16]> {
    if hex.len() != 32 {
        return None;
    }

    let mut bytes = [0u8; 16];
    for (index, byte) in bytes.iter_mut().enumerate() {
        let start = index * 2;
        *byte = u8::from_str_radix(&hex[start..start + 2], 16).ok()?;
    }
    Some(bytes)
}

#[cfg(feature = "casc")]
fn casc_resolution_contains_fdid(fdid: u32) -> bool {
    FONT_CASC_RESOLUTION_CACHE
        .get_or_init(|| {
            let install = asset_resolver::wow_install_path()?;
            asset_resolver::casc_resolver::open_resolution_cache_for_install(install).ok()
        })
        .as_ref()
        .is_some_and(|cache| cache.resolve_fdid(fdid).is_some())
}

#[cfg(not(feature = "casc"))]
fn try_casc_font_bytes(_font_file: &WowFontFile) -> Option<Vec<u8>> {
    None
}

fn extent_wrap(wrap_width: Option<f32>, glyph_wrap: bool) -> cosmic_text::Wrap {
    match wrap_width {
        Some(_) if glyph_wrap => cosmic_text::Wrap::WordOrGlyph,
        Some(_) => cosmic_text::Wrap::Word,
        None => cosmic_text::Wrap::None,
    }
}

impl WowFontSystem {
    /// Create a new font system with WoW fonts loaded from CASC (or system fallback).
    pub fn new() -> Self {
        Self::new_with_options(true)
    }

    /// Create a font system without opening CASC.
    ///
    /// Non-rendering commands use this to avoid paying CASC startup cost when
    /// they only need text metrics good enough for Lua-side layout.
    pub fn new_without_casc() -> Self {
        Self::new_with_options(false)
    }

    fn new_with_options(load_casc_fonts: bool) -> Self {
        crate::logging::eprintln_elapsed(&format!(
            "[Startup] WowFontSystem::new begin casc={load_casc_fonts}"
        ));
        let total_start = std::time::Instant::now();
        let mut db = fontdb::Database::new();
        let mut font_map = HashMap::new();

        if load_casc_fonts {
            load_startup_fonts(&mut db, &mut font_map);
        }
        if font_map.is_empty() {
            timed_font_phase("font system fallback loaded", || {
                let pinned = std::env::var_os("WOW_SIM_FALLBACK_FONT").map(PathBuf::from);
                load_system_font_fallback(&mut db, &mut font_map, pinned.as_deref())
            });
        }

        if font_map.is_empty() {
            timed_font_phase("system fonts loaded", || db.load_system_fonts());
        }

        let font_system = timed_font_phase("cosmic font system built", || {
            cosmic_text::FontSystem::new_with_locale_and_db("en-US".to_string(), db)
        });
        let swash_cache = timed_font_phase("swash cache created", cosmic_text::SwashCache::new);

        let result = Self {
            font_system,
            swash_cache,
            scale_context: swash::scale::ScaleContext::new(),
            font_map,
            missing_fonts: HashSet::new(),
            raster_scale: 1.0,
            advances: HashMap::new(),
        };
        crate::logging::eprintln_elapsed(&format!(
            "[Startup] WowFontSystem::new complete in {:.2?}",
            total_start.elapsed()
        ));
        result
    }

    /// Physical pixels per screen unit. Font sizes and advances round to whole
    /// pixels, so text has to be measured at the scale it is drawn at.
    pub fn set_raster_scale(&mut self, raster_scale: f32) {
        assert!(raster_scale.is_finite() && raster_scale > 0.0);
        self.raster_scale = raster_scale;
    }

    pub fn raster_scale(&self) -> f32 {
        self.raster_scale
    }

    /// The line rule of text measured in screen units.
    fn pixel_rule(&self) -> LineRule {
        LineRule::Pixel {
            px_per_unit: self.raster_scale,
        }
    }

    /// The size and line height text of `font_size` is laid out with.
    ///
    /// MEASURED on 12.2.0.71601 (tests/conformance/client/12.2.0.71601-probe1.json): the client rounds the
    /// font height to whole pixels and puts lines that many pixels apart. Size
    /// 10, 11, 12 and 15 at 1.6367 pixels per unit draw 16, 18, 20 and 25 pixels.
    pub fn text_metrics(&self, font_size: f32, rule: LineRule) -> Option<cosmic_text::Metrics> {
        line_height(font_size, rule).map(|height| cosmic_text::Metrics::new(height, height))
    }

    /// Lays `text` out with metrics from `text_metrics` of the same rule.
    pub fn text_buffer(
        &mut self,
        text: &str,
        font_path: Option<&str>,
        metrics: cosmic_text::Metrics,
        rule: LineRule,
        size: (Option<f32>, Option<f32>),
    ) -> cosmic_text::Buffer {
        self.wrapped_buffer(text, font_path, (metrics, rule), size, None)
    }

    /// `text_buffer` with another way to wrap than at words and inside words.
    fn wrapped_buffer(
        &mut self,
        text: &str,
        font_path: Option<&str>,
        (metrics, rule): (cosmic_text::Metrics, LineRule),
        size: (Option<f32>, Option<f32>),
        wrap: Option<cosmic_text::Wrap>,
    ) -> cosmic_text::Buffer {
        let mut attrs = self.attrs_owned(font_path);
        attrs
            .font_features
            .disable(cosmic_text::FeatureTag::KERNING)
            .disable(cosmic_text::FeatureTag::STANDARD_LIGATURES)
            .disable(cosmic_text::FeatureTag::CONTEXTUAL_LIGATURES);
        let mut buffer = cosmic_text::Buffer::new(&mut self.font_system, metrics);
        if let Some(wrap) = wrap {
            buffer.set_wrap(&mut self.font_system, wrap);
        }
        // A region as wide as its text must not wrap it over a rounding error.
        buffer.set_size(&mut self.font_system, size.0.map(wrap_limit), size.1);
        let shaping = cosmic_text::Shaping::Advanced;
        buffer.set_text(
            &mut self.font_system,
            text,
            &attrs.as_attrs(),
            shaping,
            None,
        );
        if let LineRule::Pixel { px_per_unit } = rule {
            self.snap_advances(&mut buffer, &attrs, (metrics.font_size, px_per_unit));
        }
        buffer.shape_until_scroll(&mut self.font_system, true);
        buffer
    }

    /// MEASURED on 12.2.0.71601 (tests/conformance/client/12.2.0.71601-probe1.json): a glyph
    /// advances by the next whole pixel above its advance, which FreeType rounds
    /// to 1/64 pixel. Pairs of the font's `kern` table move by whole pixels,
    /// rounded towards zero. Kerning in GPOS is not used. One of the 24
    /// measured widths (ARIALN at 15 pixels) is a pixel wider than this rule.
    fn snap_advances(
        &mut self,
        buffer: &mut cosmic_text::Buffer,
        attrs: &cosmic_text::AttrsOwned,
        (font_size, px_per_unit): (f32, f32),
    ) {
        let query = cosmic_text::fontdb::Query {
            families: &[attrs.as_attrs().family],
            weight: attrs.weight,
            stretch: attrs.stretch,
            style: attrs.style,
        };
        let Some(font) = self.font_system.db().query(&query) else {
            return;
        };
        if !self.advances.contains_key(&font) {
            let advances = self
                .font_system
                .get_font(font, attrs.weight)
                .map(|font| FontAdvances::new(&font))
                .unwrap_or_default();
            self.advances.insert(font, advances);
        }
        let Some(advances) = self.advances.get_mut(&font) else {
            return;
        };
        let Some(font) = self.font_system.get_font(font, attrs.weight) else {
            return;
        };
        let pixels = font_size * px_per_unit;
        for line in &mut buffer.lines {
            let mut list = cosmic_text::AttrsList::new(&attrs.as_attrs());
            let mut characters = line.text().char_indices().peekable();
            while let Some((start, character)) = characters.next() {
                let Some((glyph, advance)) = advances.glyph(&font, character) else {
                    continue;
                };
                let kerning = characters
                    .peek()
                    .and_then(|(_, next)| advances.glyph(&font, *next))
                    .map_or(0.0, |(next, _)| advances.kerning(glyph, next));
                let snapped = snapped_advance(advance * pixels) + to_26_6(kerning * pixels).trunc();
                list.add_span(
                    start..start + character.len_utf8(),
                    &attrs.as_attrs().letter_spacing(snapped / pixels - advance),
                );
            }
            line.set_attrs_list(list);
        }
    }

    /// The part of a line that is above the baseline: the client divides the
    /// line between the font's ascent and descent.
    pub(crate) fn ascent_share(&mut self, run: &cosmic_text::LayoutRun<'_>) -> f32 {
        run.glyphs
            .first()
            .and_then(|glyph| self.font_system.get_font(glyph.font_id, glyph.font_weight))
            .map(|font| (font.metrics().ascent, -font.metrics().descent))
            .filter(|(ascent, descent)| ascent + descent > 0.0)
            .map_or(0.5, |(ascent, descent)| ascent / (ascent + descent))
    }

    /// Get the fontdb family name for a WoW font path.
    ///
    /// Falls back to the default WoW font (Friz Quadrata) if the path is
    /// unknown. Returns None only if no fonts were loaded at all.
    pub fn family_name(&self, wow_path: Option<&str>) -> Option<&str> {
        let family = |path| self.font_map.get(&normalize_wow_path(path));
        (wow_path.and_then(family))
            .or_else(|| family(DEFAULT_WOW_FONT))
            .map(String::as_str)
    }

    /// Create cosmic-text `Attrs` for a WoW font path.
    ///
    /// The returned `Attrs` borrows the family name from `self`, so it cannot
    /// be held across a `&mut self` call. For use with `Buffer::set_text`,
    /// prefer `attrs_owned()` which returns an `AttrsOwned`.
    pub fn attrs(&self, wow_path: Option<&str>) -> cosmic_text::Attrs<'_> {
        let attrs = cosmic_text::Attrs::new();
        match self.family_name(wow_path) {
            Some(name) => attrs.family(cosmic_text::Family::Name(name)),
            None => attrs,
        }
    }

    /// Create an owned `AttrsOwned` for a WoW font path.
    ///
    /// Use this when you need to pass attrs to functions that also take
    /// `&mut font_system`, since `AttrsOwned` doesn't borrow from self.
    ///
    /// The font file is loaded on first use: one of the client that is not loaded at the
    /// start, or one that an addon ships (`Interface\\AddOns\\...`).
    pub fn attrs_owned(&mut self, wow_path: Option<&str>) -> cosmic_text::AttrsOwned {
        if let Some(path) = wow_path {
            self.ensure_font_in(addon_font_roots(), path);
        }
        cosmic_text::AttrsOwned::new(&self.attrs(wow_path))
    }

    /// Load the font file that a path names; `roots` are the AddOns directories to search.
    fn ensure_font_in(&mut self, roots: &[PathBuf], wow_path: &str) {
        let key = normalize_wow_path(wow_path);
        if self.font_map.contains_key(&key) || self.missing_fonts.contains(&key) {
            return;
        }
        let data = match client_font_file(wow_path) {
            Some(file) => try_casc_font_bytes(file),
            None => addon_font_file_in(roots, wow_path).and_then(|file| std::fs::read(file).ok()),
        };
        if !data.is_some_and(|data| self.register_font(wow_path, data)) {
            tracing::warn!("Font {wow_path} not found, using the default font");
            self.missing_fonts.insert(key);
        }
    }

    /// Use font file bytes for a WoW font path. Returns false for unreadable data.
    pub fn register_font(&mut self, wow_path: &str, data: Vec<u8>) -> bool {
        add_font_file(
            self.font_system.db_mut(),
            &mut self.font_map,
            wow_path,
            data,
        )
    }

    /// Natural width of the first line, as `GetStringWidth` reports it: the
    /// advances, or the right edge of the last glyph's bitmap when that is
    /// farther right.
    ///
    /// `font_path` is the WoW font path (e.g. `Fonts\\FRIZQT__.TTF`).
    pub fn measure_text_width(
        &mut self,
        text: &str,
        font_path: Option<&str>,
        font_size: f32,
    ) -> f32 {
        self.measure_first_line(text, font_path, font_size, Self::natural_line_width)
    }

    /// Advance width of the first line. Text that continues on the same line
    /// starts here.
    pub fn measure_text_advance(
        &mut self,
        text: &str,
        font_path: Option<&str>,
        font_size: f32,
    ) -> f32 {
        self.measure_first_line(text, font_path, font_size, |_, run| run.line_w)
    }

    /// VERIFIED (Retail 70688, Forever 70707): only the last glyph of a line
    /// adds its overhang to the width. MEASURED on 12.2.0.71601
    /// (tests/conformance/client/12.2.0.71601-probe1.json): one pixel beyond it.
    pub(crate) fn natural_line_width(&mut self, run: &cosmic_text::LayoutRun<'_>) -> f32 {
        run.line_w
            .max(self.aligned_line_width(run) / self.raster_scale)
    }

    /// The right edge of the last glyph's bitmap and one more, in pixels.
    pub(crate) fn aligned_line_width(&mut self, run: &cosmic_text::LayoutRun<'_>) -> f32 {
        let line = (run.line_w * self.raster_scale).ceil();
        let Some(glyph) = run.glyphs.last() else {
            return line;
        };
        let physical = glyph.physical((0.0, 0.0), self.raster_scale);
        self.glyph_right(physical.cache_key)
            .map_or(line, |right| (physical.x + right + 1) as f32)
    }

    fn measure_first_line(
        &mut self,
        text: &str,
        font_path: Option<&str>,
        font_size: f32,
        width: impl Fn(&mut Self, &cosmic_text::LayoutRun<'_>) -> f32,
    ) -> f32 {
        let Some(metrics) = self.text_metrics(font_size, self.pixel_rule()) else {
            return 0.0;
        };
        if text.is_empty() {
            return 0.0;
        }
        let size = (None, Some(metrics.line_height));
        let buffer = self.text_buffer(text, font_path, metrics, self.pixel_rule(), size);
        buffer
            .layout_runs()
            .next()
            .map_or(0.0, |run| width(self, &run))
    }

    /// Width of the first line of text that may hold WoW escapes: colors and
    /// hyperlinks take no room, inline `|T`/`|A` icons take their width, as
    /// the client's `GetStringWidth` reports it.
    pub fn measure_markup_width(
        &mut self,
        text: &str,
        font_path: Option<&str>,
        font_size: f32,
    ) -> f32 {
        use crate::render::inline_markup::{first_line_width, has_inline_icons};
        if !has_inline_icons(text) {
            let stripped = crate::render::strip_wow_markup(text);
            return self.measure_text_width(&stripped, font_path, font_size);
        }
        let line_height = line_height(font_size, self.pixel_rule()).unwrap_or(font_size);
        first_line_width(text, line_height, |piece| {
            self.measure_text_advance(piece, font_path, font_size)
        })
    }

    /// Height of text that may hold WoW escapes. Text with inline `|T`/`|A`
    /// icons has the height of the lines it is drawn in.
    pub fn measure_markup_height(
        &mut self,
        text: &str,
        font_path: Option<&str>,
        font_size: f32,
        wrap: impl Into<Wrap>,
        spacing: f32,
        rule: LineRule,
    ) -> f32 {
        if crate::render::inline_markup::has_inline_icons(text) {
            let lines = self.lay_out_markup(text, font_path, font_size, wrap, rule);
            let spacing = line_metrics(font_size, spacing, rule).map_or(0.0, |line| line.spacing);
            return lines.map_or(0.0, |block| block.total_height(spacing));
        }
        let stripped = crate::render::strip_wow_markup(text);
        self.measure_text_height(&stripped, font_path, font_size, wrap, spacing, rule)
    }

    /// The lines of text with inline icons, broken where drawing breaks them.
    pub(crate) fn lay_out_markup(
        &mut self,
        text: &str,
        font_path: Option<&str>,
        font_size: f32,
        wrap: impl Into<Wrap>,
        rule: LineRule,
    ) -> Option<InlineBlock> {
        let wrap = wrap.into();
        let width = wrap.width.filter(|width| *width > 0.0);
        let runs = [InlineTextRun {
            text,
            color: [1.0; 4],
        }];
        let spec = InlineLayoutSpec {
            runs: &runs,
            font_path,
            font_size,
            icon_scale: 1.0,
            wrap_width: width.unwrap_or(0.0),
            word_wrap: width.is_some(),
            max_lines: wrap.max_lines,
            rule,
            indent: wrap.indent,
            truncate: None,
            snap_icon_edge: false,
            outline: crate::widget::TextOutline::None,
            pixel: 1.0 / self.raster_scale,
        };
        lay_out_block(self, &Default::default(), &spec)
    }

    /// Measure the pixel height of text, accounting for word wrapping.
    ///
    /// If the wrap width is Some and > 0, text wraps at that width.
    /// Returns the total height of all layout lines.
    pub fn measure_text_height(
        &mut self,
        text: &str,
        font_path: Option<&str>,
        font_size: f32,
        wrap: impl Into<Wrap>,
        spacing: f32,
        rule: LineRule,
    ) -> f32 {
        self.measure_text_layout(text, font_path, font_size, wrap, spacing, rule)
            .0
    }

    /// Width of the widest line when `text` breaks only between words at
    /// `wrap_width`, or only at its newlines without one. A word wider than
    /// `wrap_width` stays whole.
    pub(crate) fn widest_line_width(
        &mut self,
        text: &str,
        font_path: Option<&str>,
        font_size: f32,
        wrap_width: Option<f32>,
    ) -> f32 {
        self.line_extent(text, font_path, font_size, (wrap_width, false))
            .0
    }

    /// The widest line and the line count of `text` wrapped at `wrap_width`.
    /// With `glyph_wrap` a word wider than a line continues on the next one.
    pub(crate) fn line_extent(
        &mut self,
        text: &str,
        font_path: Option<&str>,
        font_size: f32,
        (wrap_width, glyph_wrap): (Option<f32>, bool),
    ) -> (f32, usize) {
        let rule = self.pixel_rule();
        let Some(metrics) = self.text_metrics(font_size, rule) else {
            return (0.0, 0);
        };
        let wrap = Some(extent_wrap(wrap_width, glyph_wrap));
        let size = (wrap_width, None);
        let buffer = self.wrapped_buffer(text, font_path, (metrics, rule), size, wrap);
        buffer.layout_runs().fold((0.0, 0), |(widest, count), run| {
            (run.line_w.max(widest), count + 1)
        })
    }

    /// Width of the widest shaped run at the supplied wrapping width.
    pub(crate) fn measure_fitted_text_width(
        &mut self,
        text: &str,
        font_path: Option<&str>,
        font_size: f32,
        width: f32,
    ) -> f32 {
        let Some(metrics) = self.text_metrics(font_size, self.pixel_rule()) else {
            return 0.0;
        };
        if text.is_empty() || width <= 0.0 {
            return 0.0;
        }
        let size = (Some(width), None);
        let buffer = self.text_buffer(text, font_path, metrics, self.pixel_rule(), size);
        buffer
            .layout_runs()
            .map(|run| self.natural_line_width(&run))
            .fold(0.0, f32::max)
    }

    /// Byte starts of wrapped runs, for consumers that measure the resulting ranges.
    pub(crate) fn measure_wrap_starts(
        &mut self,
        text: &str,
        font_size: f32,
        width: f32,
    ) -> Vec<usize> {
        let Some(metrics) = self.text_metrics(font_size, self.pixel_rule()) else {
            return Vec::new();
        };
        let size = (Some(width), None);
        let buffer = self.text_buffer(text, None, metrics, self.pixel_rule(), size);
        let paragraph_starts: Vec<usize> = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(offset, _)| offset + 1))
            .collect();
        buffer
            .layout_runs()
            .map(|run| {
                let start = run
                    .glyphs
                    .iter()
                    .map(|glyph| glyph.start)
                    .min()
                    .unwrap_or(0);
                paragraph_starts[run.line_i] + start
            })
            .collect()
    }

    /// The height of the lines `wrap` permits, and the number of wrapped lines.
    pub(crate) fn measure_text_layout(
        &mut self,
        text: &str,
        font_path: Option<&str>,
        font_size: f32,
        wrap: impl Into<Wrap>,
        spacing: f32,
        rule: LineRule,
    ) -> (f32, usize) {
        let (Some(line), Some(metrics)) = (
            line_metrics(font_size, spacing, rule),
            self.text_metrics(font_size, rule),
        ) else {
            return (0.0, 0);
        };
        if text.is_empty() {
            return (0.0, 0);
        }
        let wrap = wrap.into();
        let num_lines = self
            .shaped_line_ys(text, font_path, metrics, rule, wrap)
            .len();
        let drawn = drawn_line_count(num_lines, wrap.max_lines);
        // Not from the baselines: that of an empty line is elsewhere.
        let base_height = drawn.max(1) as f32 * line.height;
        (
            spaced_text_height(base_height, drawn, line.spacing),
            num_lines,
        )
    }

    /// Baselines of the lines `text` draws with this wrap.
    fn shaped_line_ys(
        &mut self,
        text: &str,
        font_path: Option<&str>,
        metrics: cosmic_text::Metrics,
        rule: LineRule,
        wrap: Wrap,
    ) -> Vec<f32> {
        let attrs = self.attrs_owned(font_path);
        let size = (wrap.width.filter(|width| *width > 0.0), None);
        let buffer = self.text_buffer(text, font_path, metrics, rule, size);
        let fonts = &mut self.font_system;
        let tail = shape_tail(fonts, &buffer, text, &attrs.as_attrs(), wrap.indent);
        let runs = placed_runs(&buffer, tail.as_ref());
        runs.iter().map(|&(_, line_y, _)| line_y).collect()
    }
}

impl Default for WowFontSystem {
    fn default() -> Self {
        Self::new()
    }
}

fn load_startup_fonts(db: &mut fontdb::Database, font_map: &mut HashMap<String, String>) {
    for font_file in &WOW_FONT_FILES[..STARTUP_FONTS] {
        timed_font_phase(&format!("font {} loaded", font_file.filename), || {
            match try_casc_font_bytes(font_file) {
                Some(data) => {
                    add_font_file(db, font_map, &font_file.wow_path(), data);
                }
                None => tracing::warn!("Font {} not found in CASC, skipping", font_file.filename),
            }
        });
    }
}

/// Add the font of a file to the database. Returns false for unreadable data.
///
/// The text library finds a font by its family and style. Files of different addons, or two
/// weights of one font, often share these, so each file is a family of its own here.
fn add_font_file(
    db: &mut fontdb::Database,
    font_map: &mut HashMap<String, String>,
    wow_path: &str,
    data: Vec<u8>,
) -> bool {
    let family = normalize_wow_path(wow_path);
    if !add_font_family(db, &family, data) {
        return false;
    }
    font_map.insert(family.clone(), family);
    true
}

fn add_font_family(db: &mut fontdb::Database, family: &str, data: Vec<u8>) -> bool {
    let ids = db.load_font_source(fontdb::Source::Binary(std::sync::Arc::new(data)));
    let first = ids.first().and_then(|id| db.face(*id)).cloned();
    for id in ids {
        db.remove_face(id);
    }
    let Some(mut face) = first else {
        return false;
    };
    face.families = vec![(family.to_owned(), fontdb::Language::English_UnitedStates)];
    face.weight = fontdb::Weight::NORMAL;
    face.style = fontdb::Style::Normal;
    face.stretch = fontdb::Stretch::Normal;
    db.push_face_info(face);
    true
}

fn timed_font_phase<T>(label: &str, action: impl FnOnce() -> T) -> T {
    let phase_start = std::time::Instant::now();
    let result = action();
    crate::logging::eprintln_elapsed(&format!(
        "[Startup] {label} in {:.2?}",
        phase_start.elapsed()
    ));
    result
}

/// Register one family for every WoW font path. `pinned` (from
/// WOW_SIM_FALLBACK_FONT) names a font file to use, so text measures and
/// renders the same on every machine; otherwise a text font of the system is
/// used, see [`TEXT_FAMILIES`].
fn load_system_font_fallback(
    db: &mut fontdb::Database,
    font_map: &mut HashMap<String, String>,
    pinned: Option<&Path>,
) {
    let pinned = pinned.and_then(|path| load_pinned_fallback_font(db, path));
    if pinned.is_none() {
        db.load_system_fonts();
    }
    let Some(family_name) = pinned.clone().or_else(|| system_text_family(db)) else {
        tracing::warn!("No CASC or system fonts available for text shaping");
        return;
    };

    for font_file in WOW_FONT_FILES {
        font_map.insert(
            normalize_wow_path(&font_file.wow_path()),
            family_name.clone(),
        );
    }

    let source = if pinned.is_some() { "pinned" } else { "system" };
    tracing::warn!("Using {source} font '{family_name}' as WoW font fallback");
}

/// Load the font file WOW_SIM_FALLBACK_FONT names and return its family.
fn load_pinned_fallback_font(db: &mut fontdb::Database, path: &Path) -> Option<String> {
    const FAMILY: &str = "WOW_SIM_FALLBACK_FONT";
    let loaded = std::fs::read(path).is_ok_and(|data| add_font_family(db, FAMILY, data));
    if !loaded {
        tracing::warn!(
            "WOW_SIM_FALLBACK_FONT {} is not a readable font, using system fonts",
            path.display()
        );
    }
    loaded.then(|| FAMILY.to_owned())
}

/// The fonts that stand in for the game's, the best first. The first three have the same
/// widths, so a text is as wide on Windows, macOS and Linux.
const TEXT_FAMILIES: [&str; 9] = [
    "Arial",
    "Liberation Sans",
    "Arimo",
    "Helvetica",
    "Noto Sans",
    "Open Sans",
    "Roboto",
    "DejaVu Sans",
    "FreeSans",
];

/// A family for ordinary text. A system may list a font of symbols or emoji first, and
/// these have digits of their own.
fn system_text_family(db: &fontdb::Database) -> Option<String> {
    let upright = |face: &&fontdb::FaceInfo| {
        face.style == fontdb::Style::Normal && face.weight == fontdb::Weight::NORMAL
    };
    let family = |face: &fontdb::FaceInfo| Some(face.families.first()?.0.clone());
    let known = TEXT_FAMILIES.iter().find(|name| {
        let named =
            |face: &fontdb::FaceInfo| face.families.iter().any(|(family, _)| family == *name);
        db.faces().any(named)
    });
    known
        .map(|name| (*name).to_owned())
        .or_else(|| {
            let text = db.faces().filter(upright).find(|face| {
                !face.monospaced && ['A', 'z', '0'].iter().all(|c| has_outline(db, face.id, *c))
            });
            text.and_then(family)
        })
        .or_else(|| db.faces().next().and_then(family))
}

/// Whether a face draws a character with an outline, not with a coloured picture.
fn has_outline(db: &fontdb::Database, id: fontdb::ID, character: char) -> bool {
    db.with_face_data(id, |data, index| {
        let font = swash::FontRef::from_index(data, index as usize)?;
        let glyph = font.charmap().map(character);
        let mut context = swash::scale::ScaleContext::new();
        let mut scaler = context.builder(font).build();
        (glyph != 0 && scaler.scale_outline(glyph).is_some()).then_some(())
    })
    .flatten()
    .is_some()
}

/// Whether two WoW font paths name one file: case and slashes do not count.
pub(crate) fn same_font_file(a: &str, b: &str) -> bool {
    normalize_wow_path(a) == normalize_wow_path(b)
}

/// One spelling for every way to write a WoW font path: uppercase, single backslashes.
fn normalize_wow_path(path: &str) -> String {
    let parts: Vec<&str> = path
        .split(['\\', '/'])
        .filter(|part| !part.is_empty())
        .collect();
    parts.join("\\").to_uppercase()
}

/// `Interface\\AddOns\\<Addon>\\...` as a path below the AddOns directory.
fn addon_relative_font_path(wow_path: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = wow_path
        .split(['\\', '/'])
        .filter(|part| !part.is_empty())
        .collect();
    let [interface, addons, rest @ ..] = parts.as_slice() else {
        return None;
    };
    if !interface.eq_ignore_ascii_case("interface")
        || !addons.eq_ignore_ascii_case("addons")
        || rest.is_empty()
        || rest.contains(&"..")
    {
        return None;
    }
    Some(rest.iter().collect())
}

/// Whether neither the client nor an addon has the font file of this path. The client's
/// `SetFont` refuses such a path. The client's own files are known by name, because the
/// simulator may lack a WoW install.
pub fn font_file_missing(wow_path: &str) -> bool {
    static FOUND: std::sync::Mutex<std::collections::BTreeSet<String>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    // As in the client, a file that was there stays; a missing one can still be added.
    if FOUND.lock().unwrap().contains(wow_path) {
        return false;
    }
    let missing = font_file_missing_in(addon_font_roots(), wow_path);
    if !missing {
        FOUND.lock().unwrap().insert(wow_path.to_owned());
    }
    missing
}

fn font_file_missing_in(roots: &[PathBuf], wow_path: &str) -> bool {
    client_font_file(wow_path).is_none() && addon_font_file_in(roots, wow_path).is_none()
}

/// The font file that a path below `Interface\\AddOns` names.
fn addon_font_file_in(roots: &[PathBuf], wow_path: &str) -> Option<PathBuf> {
    let relative = addon_relative_font_path(wow_path)?;
    roots
        .iter()
        .find_map(|root| resolve_case_insensitive(root, &relative))
}

static ADDON_FONT_ROOTS: std::sync::OnceLock<Vec<PathBuf>> = std::sync::OnceLock::new();

/// Look for addon fonts in the AddOns directories this session loads addons from.
/// Only the first call counts, and only before the first font lookup.
pub fn set_addon_font_roots(roots: Vec<PathBuf>) {
    let _ = ADDON_FONT_ROOTS.set(roots);
}

fn addon_font_roots() -> &'static [PathBuf] {
    ADDON_FONT_ROOTS.get_or_init(crate::paths::default_addons_paths)
}

/// Resolve each component of `relative` below `root` ignoring case, as on the
/// file systems the client runs on.
fn resolve_case_insensitive(root: &Path, relative: &Path) -> Option<PathBuf> {
    let mut path = root.to_path_buf();
    // Developers link their addon folder into AddOns, so the folder itself may be
    // outside `root`; nothing below it may leave it.
    let mut addon = None;
    for part in relative.iter() {
        let candidate = path.join(part);
        path = if candidate.exists() {
            candidate
        } else {
            crate::paths::find_case_insensitive(&path, &part.to_string_lossy())?
        };
        if addon.is_none() {
            addon = Some(path.canonicalize().ok()?);
        }
    }
    let path = path.canonicalize().ok()?;
    (path.starts_with(addon?) && path.is_file()).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_wow_fonts() {
        let fs = WowFontSystem::new();
        // WoW UI font files come from CASC; without CASC the font_map is empty
        // and downstream shaping uses cosmic-text's default fonts.
        if asset_resolver_available() {
            assert!(
                !fs.font_map.is_empty(),
                "font_map should have CASC fonts: {:?}",
                fs.font_map.keys().collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn no_casc_constructor_registers_font_aliases() {
        let fs = WowFontSystem::new_without_casc();

        assert!(
            fs.family_name(Some(WOW_FONT_FRIZ)).is_some(),
            "non-rendering commands should get font aliases without opening CASC"
        );
    }

    fn asset_resolver_available() -> bool {
        #[cfg(feature = "casc")]
        {
            asset_resolver::wow_install_path().is_some()
        }
        #[cfg(not(feature = "casc"))]
        {
            false
        }
    }

    /// The name that a font file gives itself.
    fn face_name(data: Vec<u8>) -> Option<String> {
        let mut db = fontdb::Database::new();
        db.load_font_data(data);
        let face = db.faces().next()?;
        Some(face.families.first()?.0.clone())
    }

    #[cfg(feature = "casc")]
    #[test]
    fn loads_real_wow_fonts_from_casc() {
        if !asset_resolver_available() {
            return;
        }

        for font_file in WOW_FONT_FILES {
            let by_key = try_casc_font_bytes_by_encoding_key(font_file.encoding_key_hex);
            let data = try_casc_font_bytes(font_file);
            assert!(
                data.is_some() && data == by_key,
                "{} has other bytes by its file ID than by its key",
                font_file.filename
            );
            let name = face_name(data.unwrap());
            println!("{} is {name:?}", font_file.filename);
            assert!(name.is_some(), "{} is no font", font_file.filename);
        }

        let friz_data = try_casc_font_bytes(&WOW_FONT_FILES[0]).expect("FRIZQT__.TTF CASC bytes");
        let friz_name = face_name(friz_data).expect("FRIZQT__.TTF family name");
        assert!(
            friz_name.to_ascii_lowercase().contains("friz"),
            "expected Friz Quadrata family, got {friz_name}"
        );
    }

    #[test]
    fn resolves_friz_quadrata() {
        let fs = WowFontSystem::new();
        let name = fs.family_name(Some("Fonts\\FRIZQT__.TTF")).unwrap();
        assert!(!name.is_empty(), "Expected a font family fallback");
    }

    #[test]
    fn resolves_case_insensitive() {
        let fs = WowFontSystem::new();
        let upper = fs.family_name(Some("Fonts\\FRIZQT__.TTF"));
        let lower = fs.family_name(Some("Fonts\\frizqt__.ttf"));
        let mixed = fs.family_name(Some("fonts\\FrizQT__.TTF"));
        assert_eq!(upper, lower);
        assert_eq!(upper, mixed);
    }

    #[test]
    fn unknown_font_falls_back_to_default() {
        let fs = WowFontSystem::new();
        let name = fs.family_name(Some("Fonts\\NONEXISTENT.TTF")).unwrap();
        let default_name = fs.family_name(Some(DEFAULT_WOW_FONT)).unwrap();
        assert_eq!(name, default_name);
    }

    #[test]
    fn a_font_of_the_client_is_loaded_when_a_text_uses_it() {
        if !asset_resolver_available() {
            return;
        }

        let mut fs = WowFontSystem::new();
        let default = fs.family_name(None).map(str::to_string);
        for path in ["Fonts\\MORPHEUS.ttf", "fonts/skurri.ttf", "Fonts\\2002.TTF"] {
            assert_eq!(fs.family_name(Some(path)).map(str::to_string), default);
            fs.attrs_owned(Some(path));
            assert_eq!(
                fs.family_name(Some(path)),
                Some(normalize_wow_path(path).as_str()),
                "{path} should have its own font"
            );
        }
    }

    /// Every font file that the interface of 12.2.0.71601 names.
    #[test]
    fn the_client_has_the_fonts_of_its_interface() {
        for name in [
            "2002.TTF",
            "2002B.ttf",
            "ARHei.ttf",
            "ARHeiUHK_BD.TTF",
            "ARIALN.TTF",
            "ARKai_C.ttf",
            "ARKai_T.ttf",
            "bHEI00M.TTF",
            "bHEI01B.TTF",
            "bKAI00M.TTF",
            "blei00d.ttf",
            "FRIZQT___CYR.TTF",
            "FRIZQT__.TTF",
            "K_Damage.ttf",
            "K_Pagetext.ttf",
            "MORPHEUS_CYR.TTF",
            "MORPHEUS.ttf",
            "SKURRI_CYR.TTF",
            "skurri.ttf",
        ] {
            assert!(
                !font_file_missing_in(&[], &format!("Fonts\\{name}")),
                "{name}"
            );
        }
        assert!(font_file_missing_in(&[], "Fonts\\nope.ttf"));
        assert!(font_file_missing_in(&[], "FRIZQT__.TTF"));
        assert!(font_file_missing_in(&[], ""));
    }

    #[cfg(feature = "casc")]
    #[test]
    fn a_font_has_a_key_for_clients_whose_file_list_lacks_it() {
        if !asset_resolver_available() {
            return;
        }

        let bytes = try_casc_font_bytes_by_encoding_key(WOW_FONT_FILES[0].encoding_key_hex);
        assert!(bytes.is_some_and(|bytes| face_name(bytes).is_some()));
    }

    #[test]
    fn none_font_uses_default() {
        let fs = WowFontSystem::new();
        let name = fs.family_name(None).unwrap();
        let default_name = fs.family_name(Some(DEFAULT_WOW_FONT)).unwrap();
        assert_eq!(name, default_name);
    }

    /// A font file of the system to pin; the repository holds no font
    /// file of its own.
    fn pinned_system_font_file() -> Option<PathBuf> {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        db.faces().find_map(|face| match &face.source {
            fontdb::Source::File(path) if face.index == 0 => Some(path.clone()),
            _ => None,
        })
    }

    #[test]
    fn a_pinned_fallback_font_stands_in_for_every_wow_font() {
        let font =
            pinned_system_font_file().expect("font tests require an installed system font file");
        let pinned_data = std::fs::read(&font).unwrap();
        let mut db = fontdb::Database::new();
        let mut font_map = HashMap::new();

        load_system_font_fallback(&mut db, &mut font_map, Some(&font));

        let families: HashSet<_> = db.faces().map(|face| face.families[0].0.clone()).collect();
        for font_file in WOW_FONT_FILES {
            let family = &font_map[&normalize_wow_path(&font_file.wow_path())];
            assert!(families.contains(family), "{}", font_file.filename);
        }
        assert!(
            db.faces().all(|face| matches!(&face.source,
                fontdb::Source::Binary(data) if data.as_ref().as_ref() == pinned_data.as_slice())),
            "only the pinned font is loaded, no system font"
        );
    }

    /// A face without a file, as far as the choice of a family looks at it.
    fn named_face(family: &str) -> fontdb::FaceInfo {
        fontdb::FaceInfo {
            id: fontdb::ID::dummy(),
            source: fontdb::Source::Binary(std::sync::Arc::new(Vec::new())),
            index: 0,
            families: vec![(family.to_owned(), fontdb::Language::English_UnitedStates)],
            post_script_name: family.to_owned(),
            style: fontdb::Style::Normal,
            weight: fontdb::Weight::NORMAL,
            stretch: fontdb::Stretch::Normal,
            monospaced: false,
        }
    }

    #[test]
    fn a_text_font_stands_in_for_the_games_fonts() {
        let mut db = fontdb::Database::new();
        for family in ["Noto Color Emoji", "DejaVu Sans", "Liberation Sans"] {
            db.push_face_info(named_face(family));
        }
        assert_eq!(system_text_family(&db).as_deref(), Some("Liberation Sans"));

        let mut other = fontdb::Database::new();
        other.push_face_info(named_face("Some Symbols"));
        assert_eq!(system_text_family(&other).as_deref(), Some("Some Symbols"));
        other.load_system_fonts();
        let family = system_text_family(&other).expect("a font of the system");
        assert_ne!(family, "Some Symbols");
    }

    #[test]
    fn an_unreadable_pinned_fallback_font_leaves_the_system_fonts() {
        let dir = tempfile::tempdir().unwrap();
        let not_a_font = dir.path().join("font.ttf");
        std::fs::write(&not_a_font, b"x").unwrap();
        let mut db = fontdb::Database::new();

        assert_eq!(load_pinned_fallback_font(&mut db, &not_a_font), None);
        assert_eq!(
            load_pinned_fallback_font(&mut db, &dir.path().join("none.ttf")),
            None
        );
        assert_eq!(db.faces().count(), 0);
    }

    #[test]
    fn addon_font_paths_resolve_below_the_addons_directory() {
        assert_eq!(
            addon_relative_font_path(
                "Interface\\AddOns\\EllesmereUI\\media\\fonts\\Expressway.TTF"
            ),
            Some(PathBuf::from("EllesmereUI/media/fonts/Expressway.TTF"))
        );
        assert_eq!(
            addon_relative_font_path("interface/addons/MyAddon/font.ttf"),
            Some(PathBuf::from("MyAddon/font.ttf"))
        );
        assert_eq!(addon_relative_font_path("Fonts\\FRIZQT__.TTF"), None);
        assert_eq!(
            addon_relative_font_path("Interface\\AddOns\\..\\x.ttf"),
            None
        );
    }

    #[test]
    fn addon_font_files_resolve_ignoring_case() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("MyAddon/Media")).unwrap();
        std::fs::write(root.path().join("MyAddon/Media/Font.TTF"), b"x").unwrap();
        // Compared by content: on a case-insensitive file system the path
        // keeps the spelling it was asked for.
        let found = resolve_case_insensitive(root.path(), Path::new("myaddon/media/font.ttf"));
        assert_eq!(
            found.map(|path| std::fs::read(path).unwrap()),
            Some(b"x".to_vec())
        );
        assert_eq!(
            resolve_case_insensitive(root.path(), Path::new("MyAddon/none.ttf")),
            None
        );
    }

    #[cfg(unix)]
    #[test]
    fn addon_font_symlinks_stay_inside_the_addons_root() {
        use std::os::unix::fs::symlink;

        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("MyAddon")).unwrap();
        std::fs::write(outside.path().join("Font.ttf"), b"outside").unwrap();
        std::fs::write(root.path().join("MyAddon/Inside.ttf"), b"inside").unwrap();
        symlink(outside.path(), root.path().join("MyAddon/Escape")).unwrap();
        symlink(
            outside.path().join("Font.ttf"),
            root.path().join("MyAddon/File.ttf"),
        )
        .unwrap();
        symlink("Inside.ttf", root.path().join("MyAddon/Link.ttf")).unwrap();

        for relative in ["MyAddon/Escape/Font.ttf", "MyAddon/File.ttf"] {
            assert_eq!(
                resolve_case_insensitive(root.path(), Path::new(relative)),
                None
            );
        }
        let inside = resolve_case_insensitive(root.path(), Path::new("myaddon/link.ttf"))
            .expect("links within the root remain usable");
        assert_eq!(std::fs::read(inside).unwrap(), b"inside");
    }

    /// Two font files of the system, standing in for those of addons (the repository holds no
    /// font file of its own).
    fn system_font_files() -> [PathBuf; 2] {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        let mut files: Vec<_> = db
            .faces()
            .filter_map(|face| match &face.source {
                fontdb::Source::File(path) if face.index == 0 => Some(path.clone()),
                _ => None,
            })
            .collect();
        files.sort();
        files.dedup();
        let last = files.pop().expect("an installed font");
        let first = files.into_iter().next().expect("a second installed font");
        [first, last]
    }

    #[test]
    fn each_addon_font_file_is_a_font_of_its_own() {
        let mut fs = WowFontSystem::new_without_casc();
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("MyAddon/Media")).unwrap();
        let roots = [root.path().to_path_buf()];
        for (index, file) in system_font_files().iter().enumerate() {
            let copy = root.path().join(format!("MyAddon/Media/Font{index}.ttf"));
            std::fs::copy(file, copy).unwrap();
            let path = format!("Interface\\AddOns\\MyAddon\\media\\FONT{index}.TTF");

            fs.ensure_font_in(&roots, &path);

            let family = fs.family_name(Some(&path)).unwrap().to_owned();
            let data = std::fs::read(file).unwrap();
            let faces: Vec<_> = (fs.font_system.db().faces())
                .filter(|face| face.families[0].0 == family)
                .collect();
            assert!(
                matches!(faces.as_slice(), [face] if matches!(&face.source,
                    fontdb::Source::Binary(bytes) if bytes.as_ref().as_ref() == data.as_slice())),
                "{family} is the font of the file"
            );
        }
    }

    #[test]
    fn only_a_missing_addon_font_file_counts_as_missing() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("MyAddon/Media")).unwrap();
        std::fs::write(root.path().join("MyAddon/Media/Font.TTF"), b"x").unwrap();
        let roots = [root.path().to_path_buf()];
        for path in [
            "Interface\\AddOns\\MyAddon\\media\\font.ttf",
            "Interface\\\\AddOns\\\\MyAddon/media/font.ttf",
        ] {
            assert!(!font_file_missing_in(&roots, path), "{path}");
        }
        assert!(font_file_missing_in(
            &roots,
            "Interface\\AddOns\\MyAddon\\none.ttf"
        ));
    }

    #[test]
    fn a_missing_addon_font_is_drawn_in_the_default_font() {
        let root = tempfile::tempdir().unwrap();
        let roots = [root.path().to_path_buf()];
        let path = "Interface\\AddOns\\MyAddon\\none.ttf";

        let mut fs = WowFontSystem::new_without_casc();
        fs.ensure_font_in(&roots, path);

        assert_eq!(
            fs.family_name(Some(path)),
            fs.family_name(Some(DEFAULT_WOW_FONT))
        );
    }

    #[test]
    fn can_shape_text_with_loaded_font() {
        let mut fs = WowFontSystem::new();
        let attrs = fs.attrs_owned(Some("Fonts\\FRIZQT__.TTF"));
        let metrics = cosmic_text::Metrics::new(14.0, 18.0);
        let mut buffer = cosmic_text::Buffer::new(&mut fs.font_system, metrics);
        buffer.set_text(
            &mut fs.font_system,
            "Hello WoW",
            &attrs.as_attrs(),
            cosmic_text::Shaping::Advanced,
            None,
        );
        buffer.shape_until_scroll(&mut fs.font_system, true);

        // Should produce at least one layout run with glyphs
        let runs: Vec<_> = buffer.layout_runs().collect();
        assert!(!runs.is_empty(), "No layout runs produced");
        assert!(!runs[0].glyphs.is_empty(), "No glyphs in first run");
    }

    #[test]
    fn measure_text_width_returns_positive() {
        let mut fs = WowFontSystem::new();
        let w = fs.measure_text_width("Hello", Some(WOW_FONT_FRIZ), 14.0);
        assert!(w > 0.0, "Expected positive width, got {w}");
    }

    #[test]
    fn measure_text_width_empty_is_zero() {
        let mut fs = WowFontSystem::new();
        let w = fs.measure_text_width("", Some(WOW_FONT_FRIZ), 14.0);
        assert_eq!(w, 0.0);
    }

    #[test]
    fn zero_font_size_measures_as_empty_text() {
        let mut fs = WowFontSystem::new();

        assert_eq!(fs.measure_text_width("Collections", None, 0.0), 0.0);
        assert_eq!(
            fs.measure_text_height("Collections", None, 0.0, Some(100.0), 0.0, LineRule::Exact),
            0.0
        );
    }

    #[test]
    fn measure_text_width_scales_with_length() {
        let mut fs = WowFontSystem::new();
        let short = fs.measure_text_width("Hi", Some(WOW_FONT_FRIZ), 14.0);
        let long = fs.measure_text_width("Hello World", Some(WOW_FONT_FRIZ), 14.0);
        assert!(
            long > short,
            "Longer text should be wider: {long} > {short}"
        );
    }

    #[test]
    fn measure_text_height_single_line() {
        let mut fs = WowFontSystem::new();
        let rule = LineRule::Pixel { px_per_unit: 1.0 };
        let h = fs.measure_text_height("Hello", Some(WOW_FONT_FRIZ), 14.0, None, 0.0, rule);
        // MEASURED on 12.2.0.71601: a line is as high as the font size.
        assert_eq!(h, 14.0);
    }

    #[test]
    fn measure_text_height_wraps_with_narrow_width() {
        let mut fs = WowFontSystem::new();
        let long_text =
            "This is a fairly long sentence that should wrap when given a narrow width constraint";
        let rule = LineRule::Exact;
        let single = fs.measure_text_height(long_text, Some(WOW_FONT_FRIZ), 14.0, None, 0.0, rule);
        let wrapped =
            fs.measure_text_height(long_text, Some(WOW_FONT_FRIZ), 14.0, Some(100.0), 0.0, rule);
        assert!(
            wrapped > single,
            "Wrapped text should be taller: {wrapped} > {single}"
        );
    }

    #[test]
    fn an_empty_line_is_as_high_as_the_others() {
        let mut fonts = WowFontSystem::new();
        let mut height = |text| {
            fonts.measure_text_height(
                text,
                Some(WOW_FONT_FRIZ),
                12.0,
                None,
                0.0,
                LineRule::Pixel { px_per_unit: 1.0 },
            )
        };
        for (text, lines) in [("a", 1.0), ("a\n", 2.0), ("\na", 2.0), ("a\n\n", 3.0)] {
            assert_eq!(height(text), lines * 12.0, "{text:?}");
        }
    }

    #[test]
    fn measure_text_height_empty_is_zero() {
        let mut fs = WowFontSystem::new();
        let rule = LineRule::Exact;
        let h = fs.measure_text_height("", Some(WOW_FONT_FRIZ), 14.0, Some(200.0), 0.0, rule);
        assert_eq!(h, 0.0);
    }
}
