//! Which texture files are loaded, and the natural size of the textures that need it
//! (see `layout_natural_size`).
//!
//! The client loads files in the background. MEASURED on 12.2.0.71601: a new file has no
//! size in the frame that sets it, and one that is already loaded has its size at once. The
//! sheet of an atlas is such a file: the same atlas had no size in one session, and that of
//! its sheet in the next. Five seconds after login the client had not loaded an icon that
//! only hidden textures of its UI name. INFERRED: a new file is loaded when the next frame
//! starts, and those of the UI that loads with the client are loaded by `PLAYER_LOGIN`,
//! after the loading screen. A hidden texture has its size as well, although its file does
//! not count as loaded.

use crate::lua_api::frame::methods::widgets::resolve_texture_source_path;
use crate::lua_api::state::SimState;
use crate::texture::normalize_wow_path;
use crate::widget::Frame;
use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Debug, Default)]
pub struct TextureLoading {
    /// Normalized paths, in lower case.
    loaded: FxHashSet<String>,
    /// The hidden textures that name a file which is not loaded, by path.
    named_by_hidden: FxHashMap<String, FxHashSet<u64>>,
    /// Textures that wait for their file.
    waiting: Vec<u64>,
}

fn source_path(frame: &Frame) -> Option<String> {
    resolve_texture_source_path(frame.texture.clone(), frame.texture_file_data_id)
}

fn loaded_key(path: &str) -> String {
    normalize_wow_path(path).to_ascii_lowercase()
}

impl SimState {
    /// Load the files that textures wait for. Each simulated frame and each picture starts
    /// with this.
    pub fn load_texture_files(&mut self) {
        self.settle_texture_sizes();
        let waiting = std::mem::take(&mut self.texture_loading.waiting);
        for &id in &waiting {
            let Some(path) = self.widgets.get(id).and_then(source_path) else {
                continue;
            };
            let key = loaded_key(&path);
            if self.widgets.is_ancestor_visible(id) {
                self.texture_loading.loaded.insert(key);
            } else {
                let hidden = &mut self.texture_loading.named_by_hidden;
                hidden.entry(key).or_default().insert(id);
            }
        }
        for id in waiting {
            self.settle_texture_size(id);
        }
    }

    /// Give the textures that changed the size of their file, as far as it is loaded.
    pub(crate) fn settle_texture_sizes(&mut self) {
        for id in self.widgets.take_changed_textures() {
            self.settle_texture_size(id);
        }
    }

    fn knows_texture_file(&self, id: u64, key: &str) -> bool {
        let loading = &self.texture_loading;
        let hidden = loading.named_by_hidden.get(key);
        // Hundreds of hidden textures may name the same file: look for this one first.
        loading.loaded.contains(key)
            || hidden.is_some_and(|ids| {
                ids.contains(&id) || ids.iter().any(|&other| self.shows_file(other, key))
            })
    }

    /// Whether a texture that was hidden is visible by now and still names the file.
    fn shows_file(&self, id: u64, key: &str) -> bool {
        let path = self.widgets.get(id).and_then(source_path);
        self.widgets.is_ancestor_visible(id) && path.is_some_and(|path| loaded_key(&path) == key)
    }

    fn settle_texture_size(&mut self, id: u64) {
        let Some(frame) = self.widgets.get(id) else {
            return;
        };
        let size = match source_path(frame) {
            None => (0.0, 0.0),
            // Its size does not matter now, and it settles again when that changes. Whether
            // its file is loaded takes a look at all textures that name the file, which may
            // be thousands, so it only gets in line for the next frame.
            Some(path) if !crate::layout::depends_on_natural_size(frame) => {
                let key = loaded_key(&path);
                let loading = &mut self.texture_loading;
                let named = loading.named_by_hidden.get(&key);
                if !loading.loaded.contains(&key) && named.is_none_or(|ids| !ids.contains(&id)) {
                    loading.waiting.push(id);
                }
                return;
            }
            Some(path) if !self.knows_texture_file(id, &loaded_key(&path)) => {
                self.texture_loading.waiting.push(id);
                (0.0, 0.0)
            }
            Some(path) => {
                let textures = self.texture_manager();
                let size = textures.borrow_mut().get_or_load_texture_size(&path);
                let (width, height) = size.unwrap_or((0, 0));
                (width as f32, height as f32)
            }
        };
        if frame.texture_natural_size == size {
            return;
        }
        if let Some(frame) = self.widgets.get_mut(id) {
            frame.texture_natural_size = size;
        }
        self.widgets.queue_geometry_change(id);
    }
}

#[cfg(all(test, any(feature = "client-retail", feature = "client-ptr")))]
#[path = "texture_natural_size_tests.rs"]
mod tests;
