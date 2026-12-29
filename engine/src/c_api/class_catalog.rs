//! Selected-profile enumeration indexes versus canonical class identifiers.
//! Vanilla IDs skip Death Knight (6) and Monk (10), Wrath IDs skip Monk; Druid retains ID 11.

use crate::client_profile::{ACTIVE, ClientProfile};
use crate::lua_api::game_data::class_info_by_index;

pub(crate) fn selected_ids() -> &'static [i32] {
    match ACTIVE {
        ClientProfile::Era | ClientProfile::Anniversary => &[1, 2, 3, 4, 5, 7, 8, 9, 11],
        // `CLASS_SORT_ORDER` in FrameXML/Constants.lua:71-82.
        ClientProfile::Wrath => &[1, 2, 3, 4, 5, 6, 7, 8, 9, 11],
        ClientProfile::Mists => &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
        _ => &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13],
    }
}

/// Rows of `ChrClasses` (12.2.0.71601) that no player can choose. Their names have no list to
/// come from, and the file name of the first really has small letters.
const OTHER_CLASSES: [(&str, &str, i32); 2] = [
    ("Adventurer", "Adventurer", 14),
    ("Traveler", "TRAVELER", 15),
];

const IDS_HAVE_GAPS: bool = matches!(
    ACTIVE,
    ClientProfile::Era | ClientProfile::Anniversary | ClientProfile::Wrath
);

pub(crate) fn by_enumeration(index: i32) -> Option<(&'static str, &'static str, i32)> {
    if IDS_HAVE_GAPS {
        let offset = usize::try_from(index.checked_sub(1)?).ok()?;
        let id = *selected_ids().get(offset)?;
        return Some(class_info_by_index(id));
    }
    by_id(index)
}

pub(crate) fn by_id(id: i32) -> Option<(&'static str, &'static str, i32)> {
    if selected_ids().contains(&id) {
        return Some(class_info_by_index(id));
    }
    if crate::client_profile::is_active_retail_12_2_0() {
        return OTHER_CLASSES.into_iter().find(|class| class.2 == id);
    }
    // Other profiles keep the "Unknown" class of the engine this is built on.
    (!IDS_HAVE_GAPS).then(|| class_info_by_index(id))
}
