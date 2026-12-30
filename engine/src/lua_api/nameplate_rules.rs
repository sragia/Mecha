//! What the widgets have to know about a nameplate. The plates themselves are in `nameplates`,
//! which only the profile of 12.2 has; for the other clients no frame is one.

use crate::widget::{Frame, FrameStrata};

/// `Frame::object_type_name` of a nameplate, and what `GetObjectType` answers (MEASURED).
pub(crate) const OBJECT_TYPE: &str = "NamePlate";
/// MEASURED: `UnitFrame:GetFrameLevel()` is 2 on every plate, new or used again. INFERRED that
/// this holds for every frame with `useParentLevel` that is put on a plate; the cause is UNKNOWN.
pub(crate) const PLATE_SHARED_CHILD_LEVEL: i32 = 2;

pub(crate) fn is_nameplate(frame: &Frame) -> bool {
    cfg!(feature = "retail-12-2-0") && frame.object_type_name.as_deref() == Some(OBJECT_TYPE)
}

/// The strata that a child frame takes from `parent`. MEASURED: an addon's child of a plate and
/// the plate's `UnitFrame` answer `MEDIUM`, while the plate is in `WORLD`.
pub(crate) fn child_strata(parent: &Frame) -> FrameStrata {
    if is_nameplate(parent) {
        FrameStrata::Medium
    } else {
        parent.frame_strata
    }
}
