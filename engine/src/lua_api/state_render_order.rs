//! Order region commands and nested scroll-child groups in their enclosing list.

use rustc_hash::FxHashMap;
use std::ops::Range;

use super::state_render_buckets::{draws_frames_in_one_piece, is_region, is_strata_root_boundary};
use crate::widget::{DrawLayer, Frame, WidgetRegistry, WidgetType};

#[derive(Clone, Copy)]
enum RegionScope {
    Shared(Option<u64>),
    SpecialEmitter,
}

/// What a list puts in order.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Listing {
    /// What is drawn. The entries of frames keep their places in the tree.
    #[default]
    Regions,
    /// What the mouse can meet: the frames, and the regions that take it.
    Mouse,
}

#[derive(Default)]
struct ScopeCache {
    scopes: FxHashMap<u64, RegionScope>,
    listing: Listing,
}

impl ScopeCache {
    fn new(listing: Listing) -> Self {
        Self {
            listing,
            ..Self::default()
        }
    }
}

// Internal ordering classes, not native numeric draw-layer constants.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum CommandLayer {
    ScrollChild,
    Region(DrawLayer),
    ClippedGroup,
}

type DrawKey = (usize, i32, CommandLayer, i32);

/// A FontString lies above the textures of its layer, whose sublevels end at 7.
const TEXT_SUBLEVEL: i32 = 8;
/// Marks the entry at which a frame draws its own content, such as the lines of a chat window.
const OWN_CONTENT: u64 = 1 << 63;

/// The frame whose own content is drawn at this entry of a render bucket. Such an entry
/// follows the order of regions, while the frame's plain ID keeps its place in the tree.
pub fn own_content_frame(entry: u64) -> Option<u64> {
    (entry & OWN_CONTENT != 0).then_some(entry & !OWN_CONTENT)
}

#[derive(Default)]
struct RegionSlots {
    positions: Vec<Range<usize>>,
    commands: Vec<(DrawKey, Range<usize>)>,
}

/// R14 Q1–Q5 / R88h104: regions sort by owner strata/level, layer and
/// effective sublevel. A scroll child contributes a nested list keyed by
/// the child itself, with a layer sentinel below BACKGROUND. Keep that
/// list intact when comparing it with ordinary commands in its outer list.
/// Forever uses the same rule by inference from the matching native key.
pub(super) fn order_group_regions(tree: &[u64], widgets: &WidgetRegistry) -> Vec<u64> {
    let tree = insert_own_content(tree, widgets);
    let mut ordered = order_region_list(&tree, widgets, Listing::Regions, None);
    sink_map_pictures(&mut ordered, widgets, Listing::Regions);
    ordered
}

/// What the mouse can meet in the render buckets, in the order in which it lies above each other,
/// from the bottom up.
///
/// MEASURED on 12.2.0.71601 (click-higher-parent in
/// tests/conformance/client/12.2.0.71601-mousecard.txt): the frame level decides between a parent
/// and its child as well. The groups are those of the drawing, by inference.
pub fn mouse_order(buckets: &[Vec<u64>], widgets: &WidgetRegistry) -> Vec<u64> {
    let mut all = Vec::new();
    for bucket in buckets {
        let meets_mouse = |id: &u64| {
            widgets
                .get(*id)
                .is_some_and(|frame| !is_region(frame.widget_type) || frame.has_hit_grid_input())
        };
        let entries: Vec<u64> = bucket.iter().copied().filter(meets_mouse).collect();
        let mut ordered = order_region_list(&entries, widgets, Listing::Mouse, None);
        sink_map_pictures(&mut ordered, widgets, Listing::Mouse);
        all.extend(ordered);
    }
    all
}

fn insert_own_content(tree: &[u64], widgets: &WidgetRegistry) -> Vec<u64> {
    let mut entries = Vec::with_capacity(tree.len());
    for &id in tree {
        entries.push(id);
        if widgets.get(id).and_then(own_content_key).is_some() {
            entries.push(id | OWN_CONTENT);
        }
    }
    entries
}

/// Where the content that a frame draws itself lies among the regions.
/// INFERRED: its text lies like a FontString in its ARTWORK layer, and the dark part and
/// the numbers of a Cooldown cover that layer.
fn own_content_key(frame: &Frame) -> Option<DrawKey> {
    let sublevel = match frame.widget_type {
        _ if draws_frames_in_one_piece() => return None,
        WidgetType::MessageFrame => TEXT_SUBLEVEL,
        WidgetType::Cooldown => TEXT_SUBLEVEL + 1,
        _ => return None,
    };
    Some((
        frame.frame_strata.as_index(),
        frame.frame_level,
        CommandLayer::Region(DrawLayer::Artwork),
        sublevel,
    ))
}

/// INFERRED from screenshots of the client: the picture of a Minimap lies below everything else
/// of its strata, also below frames with a lower level. Buttons at level 1 of the same strata
/// cover the edge of a Minimap at level 2 there. The rule stays inside the group of a top-level
/// frame. Mouse hits follow the same order, but the frames that hold the map stay below it.
fn sink_map_pictures(ordered: &mut Vec<u64>, widgets: &WidgetRegistry, listing: Listing) {
    let mut cache = ScopeCache::default();
    let mut index = 0;
    while index < ordered.len() {
        if let Some(map) = widgets.get(ordered[index])
            && map.widget_type == WidgetType::Minimap
            && let Some(group) = shared_scope(map, widgets, &mut cache)
            && let Some(bottom) = strata_bottom(
                &ordered[..index],
                map.frame_strata,
                |frame| shared_scope(frame, widgets, &mut cache) == Some(group),
                widgets,
            )
        {
            let holds_map = |&id: &u64| is_descendant_of(map.id, id, widgets);
            let above_holders = match listing {
                Listing::Regions => 0,
                Listing::Mouse => {
                    (ordered[..index].iter().rposition(holds_map)).map_or(0, |i| i + 1)
                }
            };
            ordered[bottom.max(above_holders)..=index].rotate_right(1);
        }
        index += 1;
    }
}

/// The first place that belongs to a frame of the group and at least this strata.
fn strata_bottom(
    ids: &[u64],
    strata: crate::widget::FrameStrata,
    mut in_group: impl FnMut(&Frame) -> bool,
    widgets: &WidgetRegistry,
) -> Option<usize> {
    ids.iter().position(|&entry| {
        let own_content = own_content_frame(entry);
        let Some(frame) = widgets.get(own_content.unwrap_or(entry)) else {
            return false;
        };
        let owner = if own_content.is_some() {
            Some(frame)
        } else if is_region(frame.widget_type) {
            frame.parent_id.and_then(|parent| widgets.get(parent))
        } else {
            // What a frame draws itself lies below its group.
            Some(frame).filter(|frame| {
                let parent = frame.parent_id.and_then(|parent| widgets.get(parent));
                !starts_render_group(frame, parent)
            })
        };
        owner.is_some_and(|owner| {
            owner.frame_strata.as_index() >= strata.as_index() && in_group(owner)
        })
    })
}

fn order_region_list(
    tree: &[u64],
    widgets: &WidgetRegistry,
    listing: Listing,
    enclosing_scroll_child: Option<u64>,
) -> Vec<u64> {
    let groups = collect_region_slots(tree, widgets, listing, enclosing_scroll_child);
    let mut ordered = Vec::with_capacity(tree.len());
    let mut cursor = 0;
    for mut slots in groups {
        slots.commands.sort_by_key(|(key, _)| *key);
        for (position, (_, command)) in slots.positions.into_iter().zip(slots.commands) {
            ordered.extend_from_slice(&tree[cursor..position.start]);
            let ids = &tree[command];
            if ids.len() > 1 {
                ordered.extend(order_region_list(ids, widgets, listing, Some(ids[0])));
            } else {
                ordered.extend_from_slice(ids);
            }
            cursor = position.end;
        }
    }
    ordered.extend_from_slice(&tree[cursor..]);
    ordered
}

fn collect_region_slots(
    tree: &[u64],
    widgets: &WidgetRegistry,
    listing: Listing,
    enclosing_scroll_child: Option<u64>,
) -> Vec<RegionSlots> {
    let mut groups = Vec::<RegionSlots>::new();
    let mut scope_cache = ScopeCache::new(listing);
    let mut previous_scope = None;
    let mut position = 0;
    while position < tree.len() {
        let (span, scope, key) = classify_command(
            tree,
            position,
            widgets,
            &mut scope_cache,
            enclosing_scroll_child,
        );
        if scope != previous_scope {
            previous_scope = scope;
            groups.push(RegionSlots::default());
        }
        position = span.end;
        if let (Some(_), Some(key)) = (scope, key) {
            let slots = groups.last_mut().expect("a shared scope has a segment");
            slots.positions.push(span.clone());
            slots.commands.push((key, span));
        }
    }
    groups
}

type CommandScope = Option<Option<u64>>;
type Command = (Range<usize>, CommandScope, Option<DrawKey>);

fn classify_command(
    tree: &[u64],
    position: usize,
    widgets: &WidgetRegistry,
    cache: &mut ScopeCache,
    enclosing_scroll_child: Option<u64>,
) -> Command {
    let span = position..position + 1;
    let own_content = own_content_frame(tree[position]);
    let Some(frame) = widgets.get(own_content.unwrap_or(tree[position])) else {
        return (span, None, None);
    };
    if own_content.is_some() {
        let scope = shared_scope(frame, widgets, cache);
        return (span, scope, own_content_key(frame));
    }
    let parent = frame.parent_id.and_then(|id| widgets.get(id));
    let is_region = is_region(frame.widget_type);
    if Some(frame.id) != enclosing_scroll_child
        && let Some(layer) = nested_group_layer(frame, parent, cache.listing)
    {
        let scope = parent.and_then(|owner| shared_scope(owner, widgets, cache));
        if scope.is_some() {
            let end = scroll_group_end(tree, position, widgets);
            let key = (frame.frame_strata.as_index(), frame.frame_level, layer, 0);
            return (position..end, scope, Some(key));
        }
    }
    let owner = if is_region { parent } else { Some(frame) };
    let scope = owner.and_then(|owner| shared_scope(owner, widgets, cache));
    let key = match owner {
        Some(owner) if cache.listing == Listing::Mouse => Some(mouse_key(owner)),
        Some(owner) if is_region => Some(draw_key(owner, frame)),
        _ => None,
    };
    (span, scope, key)
}

fn nested_group_layer(
    frame: &Frame,
    parent: Option<&Frame>,
    listing: Listing,
) -> Option<CommandLayer> {
    if is_scroll_child(frame, parent) {
        Some(CommandLayer::ScrollChild)
    } else if frame.clips_children && !is_special_emitter(frame, listing) {
        Some(CommandLayer::ClippedGroup)
    } else {
        None
    }
}

fn scroll_group_end(tree: &[u64], position: usize, widgets: &WidgetRegistry) -> usize {
    let root = tree[position];
    let members = tree[position + 1..]
        .iter()
        .take_while(|&&entry| match own_content_frame(entry) {
            Some(id) => id == root || is_descendant_of(id, root, widgets),
            None => is_descendant_of(entry, root, widgets),
        })
        .count();
    position + 1 + members
}

fn is_descendant_of(mut id: u64, root: u64, widgets: &WidgetRegistry) -> bool {
    while let Some(parent) = widgets.get(id).and_then(|frame| frame.parent_id) {
        if parent == root {
            return true;
        }
        id = parent;
    }
    false
}

fn shared_scope(
    owner: &Frame,
    widgets: &WidgetRegistry,
    cache: &mut ScopeCache,
) -> Option<Option<u64>> {
    if is_strata_root_boundary(owner) {
        return None;
    }
    match resolve_scope(owner, widgets, cache) {
        RegionScope::Shared(group) => Some(group),
        RegionScope::SpecialEmitter => None,
    }
}

fn resolve_scope(owner: &Frame, widgets: &WidgetRegistry, cache: &mut ScopeCache) -> RegionScope {
    if let Some(&scope) = cache.scopes.get(&owner.id) {
        return scope;
    }
    let parent = owner.parent_id.and_then(|id| widgets.get(id));
    let inherited = match parent {
        Some(frame) if !is_strata_root_boundary(frame) => resolve_scope(frame, widgets, cache),
        _ => RegionScope::Shared(None),
    };
    let scope = if matches!(inherited, RegionScope::SpecialEmitter)
        || is_special_emitter(owner, cache.listing)
    {
        RegionScope::SpecialEmitter
    } else if starts_render_group(owner, parent) {
        RegionScope::Shared(Some(owner.id))
    } else {
        inherited
    };
    cache.scopes.insert(owner.id, scope);
    scope
}

fn is_special_emitter(frame: &Frame, listing: Listing) -> bool {
    // These widgets emit internal text/skin commands in one frame slot.
    // Preserve their existing DFS placement, including tooltip NineSlice.
    listing == Listing::Regions
        && draws_frames_in_one_piece()
        && matches!(
            frame.widget_type,
            WidgetType::EditBox | WidgetType::GameTooltip
        )
}

fn starts_render_group(frame: &Frame, parent: Option<&Frame>) -> bool {
    frame.toplevel
        || frame.flattens_render_layers
        || frame.clips_children
        || is_scroll_child(frame, parent)
}

pub(super) fn is_scroll_child(frame: &Frame, parent: Option<&Frame>) -> bool {
    parent.is_some_and(|parent| parent.scroll_child_id == Some(frame.id))
}

fn draw_key(owner: &Frame, region: &Frame) -> DrawKey {
    let sublevel = match region.widget_type {
        WidgetType::FontString => TEXT_SUBLEVEL,
        _ => region.draw_sub_layer,
    };
    (
        owner.frame_strata.as_index(),
        owner.frame_level,
        CommandLayer::Region(region.draw_layer),
        sublevel,
    )
}

/// Only the level counts. Within one, the tree puts a child on its parent.
fn mouse_key(frame: &Frame) -> DrawKey {
    (
        frame.frame_strata.as_index(),
        frame.frame_level,
        CommandLayer::Region(DrawLayer::Background),
        i32::MIN,
    )
}
