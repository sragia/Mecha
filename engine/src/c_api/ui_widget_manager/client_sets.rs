//! The widget sets of the client: how their widgets are laid out. Which widgets a set shows
//! comes from the server.

use super::WidgetSetRecord;
use std::collections::HashMap;
use std::sync::LazyLock;

/// VERIFIED: the client's table `UiWidgetSet`. Blizzard's containers read their set when they
/// load, and get their list of widgets only for a set that exists.
static SETS: LazyLock<HashMap<u32, (u32, f64)>> = LazyLock::new(|| {
    const TABLE: &str = include_str!("../../../data/db2/xptr-12.2.0.71601/UiWidgetSet.csv");
    let row = |line: &str| {
        let mut fields = line.split(',');
        let id = fields.next()?.parse().ok()?;
        let layout_direction = fields.next()?.parse().ok()?;
        let vertical_padding = fields.next()?.parse().ok()?;
        Some((id, (layout_direction, vertical_padding)))
    };
    TABLE.lines().skip(1).filter_map(row).collect()
});

/// A set without widgets.
pub(super) fn client_set(id: f64) -> Option<WidgetSetRecord> {
    let (layout_direction, vertical_padding) = *SETS.get(&(id as u32))?;
    Some(WidgetSetRecord {
        layout_direction,
        vertical_padding,
        widgets: Vec::new(),
    })
}
