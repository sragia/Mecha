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

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
/// Rows of `ChrClasses` (12.2.0.71601) that no player can choose. Their names have no list to
/// come from, and the file name of the first really has small letters.
const OTHER_CLASSES: [(&str, &str, i32); 2] = [
    ("Adventurer", "Adventurer", 14),
    ("Traveler", "TRAVELER", 15),
];

pub(crate) fn by_enumeration(index: i32) -> Option<(&'static str, &'static str, i32)> {
    if matches!(ACTIVE, ClientProfile::Era | ClientProfile::Anniversary) {
        let offset = usize::try_from(index.checked_sub(1)?).ok()?;
        let id = *selected_ids().get(offset)?;
        return Some(class_info_by_index(id));
=======
const IDS_HAVE_GAPS: bool = matches!(
    ACTIVE,
    ClientProfile::Era | ClientProfile::Anniversary | ClientProfile::Wrath
);

pub(crate) fn by_enumeration(index: i32) -> Option<(&'static str, &'static str, i32)> {
    if !IDS_HAVE_GAPS {
        return Some(class_info_by_index(index));
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    }
    by_id(index)
}

pub(crate) fn by_id(id: i32) -> Option<(&'static str, &'static str, i32)> {
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    if selected_ids().contains(&id) {
=======
    if !IDS_HAVE_GAPS {
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        return Some(class_info_by_index(id));
    }
    if crate::client_profile::is_active_retail_12_2_0() {
        return OTHER_CLASSES.into_iter().find(|class| class.2 == id);
    }
    // Other profiles keep the "Unknown" class of the engine this is built on.
    (!matches!(ACTIVE, ClientProfile::Era | ClientProfile::Anniversary))
        .then(|| class_info_by_index(id))
}
