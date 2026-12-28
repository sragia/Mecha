//! EditBox XML attributes applied base-to-derived before lifecycle scripts.

use crate::lua_api::SimState;
use crate::widget::{Frame, WidgetType};
use crate::xml::FrameXml;
use std::cell::RefCell;
use std::rc::Rc;

pub fn apply_xml_editbox_attributes(
    state: &Rc<RefCell<SimState>>,
    frame_id: u64,
    frame: &FrameXml,
    inherits: &str,
) {
    let chain = crate::xml::get_template_chain(inherits);
    let mut sim = state.borrow_mut();
    let Some(widget) = sim.widgets.get_mut_visual(frame_id) else {
        return;
    };
    let declared = chain.iter().map(|entry| &entry.frame).chain([frame]);
    let mut multi_line = None;
    for frame in declared {
        apply_declared_editbox_attributes(widget, frame);
        multi_line = frame.multi_line.or(multi_line);
    }
    let is_editbox = widget.widget_type == WidgetType::EditBox;
    if let Some(multi_line) = multi_line.filter(|_| is_editbox) {
        sim.widgets.set_editbox_multi_line(frame_id, multi_line);
    }
}

fn apply_declared_editbox_attributes(widget: &mut Frame, frame: &FrameXml) {
    if let Some(value) = frame.letters {
        widget.editbox_max_letters = value;
    }
    // The limit counts the byte that ends the text (whoa, `CSimpleEditBox::LoadXML`).
    let in_text = frame.font_string_child().and_then(|text| text.bytes);
    if let Some(value) = in_text.or(frame.bytes) {
        widget.editbox_max_bytes = value;
    }
    if widget.widget_type == WidgetType::EditBox
        && let Some(reference) = &frame.secure_reference_key
    {
        widget.editbox_secure_reference_key = Some(reference.clone());
    }
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
=======
    if widget.widget_type == WidgetType::EditBox
        && let Some(value) = frame.multi_line
    {
        widget.editbox_multi_line = value;
    }
    if widget.widget_type == WidgetType::EditBox {
        apply_security_disable_attributes(widget, frame);
    }
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    if crate::client_profile::ACTIVE == crate::client_profile::ClientProfile::Wrath {
        apply_wrath_editbox_attributes(widget, frame);
    }
}

/// A true value sets the flag; false neither sets nor clears it (VERIFIED for
/// `securityDisableSetText`, clean-room 266; INFERRED for `securityDisablePaste`).
fn apply_security_disable_attributes(widget: &mut Frame, frame: &FrameXml) {
    widget.editbox_security_disable_set_text |= frame.security_disable_set_text == Some(true);
    widget.editbox_security_disable_paste |= frame.security_disable_paste == Some(true);
}

fn apply_wrath_editbox_attributes(widget: &mut Frame, frame: &FrameXml) {
    if let Some(value) = frame.password.as_deref() {
        widget.editbox_password = value == "1";
    }
    if widget.widget_type != WidgetType::EditBox {
        return;
    }
    if let Some(value) = frame.history_lines {
        widget.resize_editbox_history(value.max(0) as usize);
    }
    if let Some(value) = frame.ignore_arrows {
        widget.editbox_alt_arrow_key_mode = value;
    }
}
