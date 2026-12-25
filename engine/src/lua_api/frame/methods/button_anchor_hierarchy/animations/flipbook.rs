//! FlipBook animations show one cell of a sheet after the other.
//!
//! VERIFIED (clean-room 136): the sheet is the atlas, or without one the whole file and not the
//! `SetTexCoord` part of it. The last sampled cell stays after the end and after a stop.
//!
//! Not modelled: the size of a cell from `SetFlipBookFrameWidth` and `SetFlipBookFrameHeight`, which
//! is 0 in all of Blizzard's files.
use super::vertex_color::GroupTimeline;
use crate::lua_api::SimState;
use crate::lua_api::animation::{AnimationType, FlipbookGrid};

type TexCoords = (f32, f32, f32, f32);

pub(super) fn apply_group_flipbook_state(sim: &mut SimState, group_id: u64) {
    let Some(group) = sim.animation_groups.get(&group_id) else {
        return;
    };
    let timeline = GroupTimeline::new(group);
    let cells: Vec<_> = timeline
        .started_by_target(sim, AnimationType::FlipBook)
        .into_iter()
        .filter_map(|(target, started)| {
            let current = started.last()?;
            let atlas = sim.widgets.get(target)?.atlas_tex_coords;
            let sheet = atlas.unwrap_or((0.0, 1.0, 0.0, 1.0));
            let cell = cell(sheet, current.flipbook, timeline.progress(current))?;
            Some((target, cell))
        })
        .collect();
    for (target, cell) in cells {
        let is_shown = sim.widgets.get(target).is_some_and(|texture| {
            texture.tex_coords == Some(cell) && texture.tex_coords_quad.is_none()
        });
        if !is_shown && let Some(texture) = sim.widgets.get_mut_visual(target) {
            texture.tex_coords = Some(cell);
            texture.tex_coords_quad = None;
        }
    }
}

fn cell(sheet: TexCoords, grid: FlipbookGrid, progress: f64) -> Option<TexCoords> {
    if grid.rows == 0 || grid.columns == 0 || grid.frames == 0 {
        return None;
    }
    let index = (progress * f64::from(grid.frames)) as u32;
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
