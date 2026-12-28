use super::*;

#[path = "mouse_test_support.rs"]
pub(in crate::iced_app) mod test_support;

#[path = "mouse_tests.rs"]
mod tests;

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
=======
#[path = "hyperlink_tests.rs"]
mod hyperlink_tests;

#[cfg(any(feature = "client-retail", feature = "client-wrath"))]
#[path = "simple_html_tests.rs"]
mod simple_html_tests;

>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
#[cfg(feature = "client-mists")]
#[path = "mouse_game_menu_tests.rs"]
mod game_menu_tests;

#[path = "mouse_drag_scaled_tests.rs"]
mod drag_scaled_tests;

#[path = "mouse_registration_tests.rs"]
mod registration_tests;

#[path = "mouse_party_tests.rs"]
mod party_tests;

#[path = "mouse_hover_tests.rs"]
mod hover_tests;

#[path = "mouse_hit_grid_tests.rs"]
mod hit_grid_tests;

#[path = "mouse_wheel_tests.rs"]
mod wheel_tests;

#[cfg(feature = "retail-12-2-0")]
#[path = "mouse_nameplate_tests.rs"]
mod nameplate_tests;

#[path = "mouse_link_tests.rs"]
mod link_tests;

#[path = "mouse_line_tests.rs"]
mod line_tests;

#[cfg(feature = "retail-12-2-0")]
#[path = "mouse_world_tests.rs"]
mod world_tests;
