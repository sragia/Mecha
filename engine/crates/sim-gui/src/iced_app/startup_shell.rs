//! The application that iced runs: it opens the window, loads the UI, then hands over to `App`.
//!
//! Loading takes seconds and blocks this thread, so the window comes first and shows the
//! loading overlay meanwhile.

use std::time::Duration;

use iced::{Element, Size, Subscription, Task, window};

use super::app::{self, App, UiCompletion};
use super::loading_overlay::LoadingOverlay;
use super::{Message, app_icon};
use wow_ui_sim::lua_api::WowLuaEnv;
use wow_ui_sim::saved_variables::SavedVariablesManager;

/// What the window needs from a loaded client.
pub struct LoadedUi {
    pub env: WowLuaEnv,
    pub debug: super::DebugOptions,
    pub saved_vars: Option<SavedVariablesManager>,
    /// Code to run after startup, and whether it runs as secure code.
    pub exec_lua: Option<(String, bool)>,
}

pub(super) type Loader = Box<dyn FnOnce() -> Result<LoadedUi, Box<dyn std::error::Error>>>;

/// Lets the system show the new window before loading blocks the thread.
const WINDOW_OPENS: Duration = Duration::from_millis(50);

pub(super) enum Shell {
    Opening {
        load: Option<Loader>,
        window_size: Option<(u32, u32)>,
        completion: UiCompletion,
    },
    Running(Box<App>),
}

impl Shell {
    pub(super) fn boot(
        load: Option<Loader>,
        window_size: Option<(u32, u32)>,
        completion: UiCompletion,
    ) -> (Self, Task<Message>) {
        let opened = Task::perform(async { tokio::time::sleep(WINDOW_OPENS).await }, |()| {
            Message::InitialWindowSized
        });
        let shell = Self::Opening {
            load,
            window_size,
            completion,
        };
        (shell, size_window(window_size).chain(opened))
    }

    pub(super) fn title(&self) -> String {
        match self {
            Self::Opening { .. } => "Mecha".to_string(),
            Self::Running(app) => App::title(app),
        }
    }

    pub(super) fn update(&mut self, message: Message) -> Task<Message> {
        match self {
            Self::Running(app) => app.update(message),
            Self::Opening { .. } if matches!(message, Message::InitialWindowSized) => self.load(),
            Self::Opening { completion, .. } if matches!(message, Message::CloseRequested) => {
                *completion.borrow_mut() = Some(Ok(()));
                iced_runtime::exit()
            }
            Self::Opening { .. } => Task::none(),
        }
    }

    fn load(&mut self) -> Task<Message> {
        let Self::Opening {
            load,
            window_size,
            completion,
        } = self
        else {
            return Task::none();
        };
        let Some(load) = load.take() else {
            return Task::none();
        };
        #[cfg(target_os = "macos")]
        app_icon::configure_application();
        let overlay = LoadingOverlay::show();
        match load() {
            Ok(ui) => {
                app::INIT_COMPLETION.with(|cell| *cell.borrow_mut() = Some(completion.clone()));
                app::INIT_ENV.with(|cell| *cell.borrow_mut() = Some(ui.env));
                app::INIT_DEBUG.with(|cell| *cell.borrow_mut() = Some(ui.debug));
                app::INIT_SAVED_VARS.with(|cell| *cell.borrow_mut() = ui.saved_vars);
                app::INIT_EXEC_LUA.with(|cell| *cell.borrow_mut() = ui.exec_lua);
                let (mut app, task) = App::boot_with_window_size(*window_size);
                app.keep_overlay_until_drawn(overlay);
                *self = Self::Running(Box::new(app));
                task
            }
            Err(error) => {
                *completion.borrow_mut() = Some(Err(error.to_string()));
                iced_runtime::exit()
            }
        }
    }

    pub(super) fn view(&self) -> Element<'_, Message> {
        match self {
            Self::Opening { .. } => iced::widget::space().into(),
            Self::Running(app) => app.view(),
        }
    }

    pub(super) fn subscription(&self) -> Subscription<Message> {
        match self {
            Self::Opening { .. } => {
                window::close_requests().map(|_| Message::CloseRequested)
            }
            Self::Running(app) => app.subscription(),
        }
    }
}

/// Give the window its size in pixels and show it. Iced runs boot tasks after opening the
/// window, when the scale of its display is known.
fn size_window(window_size: Option<(u32, u32)>) -> Task<Message> {
    let Some((width, height)) = window_size else {
        return Task::none();
    };
    window::oldest().and_then(move |id| {
        window::scale_factor(id).then(move |scale| {
            let logical_size = Size::new(width as f32 / scale, height as f32 / scale);
            let sized = window::resize(id, logical_size);
            if super::hidden_window::is_wanted() {
                return sized;
            }
            sized.chain(window::set_mode(id, window::Mode::Windowed))
        })
    })
}
