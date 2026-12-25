//! FlipBook animations show one cell of a sheet after the other.
//!
//! Not modelled: the size of a cell from `SetFlipBookFrameWidth` and `SetFlipBookFrameHeight`, which
//! is 0 in all of Blizzard's files.
use super::sampling::{Sample, deciding_animations};
use crate::lua_api::SimState;
use crate::lua_api::animation::AnimationType;
use crate::widget::{FlipbookSheet, Frame};

type TexCoords = (f32, f32, f32, f32);

/// INFERRED: the last cell stays when the group has ended.
pub(super) fn apply_group_flipbook_state(sim: &mut SimState, group_id: u64) {
    let Some(group) = sim.animation_groups.get(&group_id) else {
        return;
    };
    let cells: Vec<_> = deciding_animations(sim, group, AnimationType::FlipBook)
        .into_iter()
        .filter_map(|(target, sample)| {
            let sheet = sheet_of(sim.widgets.get(target)?);
            Some((target, sheet, cell(sheet, &sample?)?))
        })
        .collect();
    for (target, sheet, cell) in cells {
        let shown = (sim.widgets.get(target)).and_then(|texture| texture.tex_coords);
        if shown == Some(cell) {
            continue;
        }
        if let Some(texture) = sim.widgets.get_mut_visual(target) {
            texture.tex_coords = Some(cell);
            texture.tex_coords_quad = None;
            texture.flipbook = Some(Box::new(FlipbookSheet { sheet, cell }));
        }
    }
}

/// The part of the file that holds all the cells. The coordinates of an earlier cell are not it.
fn sheet_of(texture: &Frame) -> TexCoords {
    const WHOLE_FILE: TexCoords = (0.0, 1.0, 0.0, 1.0);
    let shown = texture.tex_coords;
    let earlier = (texture.flipbook.as_deref()).filter(|earlier| shown == Some(earlier.cell));
    texture
        .atlas_tex_coords
        .or(earlier.map(|earlier| earlier.sheet))
        .or(shown)
        .unwrap_or(WHOLE_FILE)
}

fn cell(sheet: TexCoords, sample: &Sample) -> Option<TexCoords> {
    let grid = sample.animation.flipbook;
    if grid.rows == 0 || grid.columns == 0 || grid.frames == 0 {
        return None;
    }
    let index = (sample.progress * f64::from(grid.frames)) as u32;
    let index = index.min(grid.frames - 1);
    let (column, row) = (index % grid.columns, index / grid.columns);
    if row >= grid.rows {
        return None;
    }
    let (left, right, top, bottom) = sheet;
    let width = (right - left) / grid.columns as f32;
    let height = (bottom - top) / grid.rows as f32;
    let left = left + column as f32 * width;
    let top = top + row as f32 * height;
    Some((left, left + width, top, top + height))
}
