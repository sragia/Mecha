//! App struct definition and core initialization.

use iced::{Point, Size, Task, window};
#[cfg(test)]
use rilua::LuaApiMut;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use tokio::sync::mpsc;
use tokio::sync::oneshot;

use debug_server::ScreenshotData;
#[cfg(target_os = "linux")]
use iced_layout_inspector::server as debug_server;
#[cfg(not(target_os = "linux"))]
use wow_ui_sim::inspector_server_stub as debug_server;
use wow_ui_sim::lua_api::WowLuaEnv;
use wow_ui_sim::lua_api::globals::spellbook_data::{SkillLineData, player_catalogue};
use wow_ui_sim::lua_api::hyperlinks::LinkArea;
use wow_ui_sim::lua_server;
use wow_ui_sim::render::{GlyphAtlas, WowFontSystem};
use wow_ui_sim::saved_variables::SavedVariablesManager;
use wow_ui_sim::texture::TextureManager;
use wow_ui_sim::widget::Frame;

use super::Message;
use super::game_menu::GameMenu;
use super::loading_overlay::LoadingOverlay;
use super::mouse_links::PressedLink;
use super::state::InspectorState;

/// Active cooldown widgets and, in Unix mode, the elapsed step that was drawn.
type ActiveCooldownSteps = FxHashMap<u64, Option<u64>>;

type RenderResources = (
    Rc<RefCell<TextureManager>>,
    Rc<RefCell<WowFontSystem>>,
    Rc<RefCell<GlyphAtlas>>,
);

struct AppInitialSelections {
    xp_level: String,
    party_size: String,
    class: String,
    race: String,
    movement: wow_ui_sim::config::MovementConfig,
}

/// One frame at 60 Hz: the fastest tick rate, matching a 60 FPS client frame.
pub(super) const FRAME_INTERVAL: std::time::Duration = std::time::Duration::from_micros(16_667);
const GUI_STARTUP_ON_UPDATE_TICKS: usize = 16;
const GUI_STARTUP_TIMER_PASSES: usize = 10;

struct GuiStartupProgress {
    timer_passes_remaining: usize,
    on_update_ticks_remaining: usize,
}

impl GuiStartupProgress {
    fn new() -> Self {
        Self {
            timer_passes_remaining: GUI_STARTUP_TIMER_PASSES,
            on_update_ticks_remaining: GUI_STARTUP_ON_UPDATE_TICKS,
        }
    }

    /// Preserve the settling budget, but never consume two timer snapshots in one turn.
    fn advance(&mut self, env: &WowLuaEnv) -> bool {
        if self.timer_passes_remaining == 0 {
            wow_ui_sim::startup::fire_gui_startup_on_update_tick(env);
            if env.state().borrow().simulator_exit_requested {
                return false;
            }
            self.on_update_ticks_remaining -= 1;
            self.timer_passes_remaining = GUI_STARTUP_TIMER_PASSES;
        }
        self.timer_passes_remaining -= 1;
        match env.process_timers() {
            Ok(0) => self.timer_passes_remaining = 0,
            Ok(_) => {}
            Err(error) => {
                wow_ui_sim::logging::eprintln_elapsed(&format!(
                    "[GUI startup timers] error: {error}"
                ));
                self.timer_passes_remaining = 0;
            }
        }
        self.timer_passes_remaining == 0 && self.on_update_ticks_remaining == 0
    }
}

/// Debug visualization options.
#[derive(Default, Clone)]
pub struct DebugOptions {
    pub borders: bool,
    pub anchors: bool,
}

pub(super) type UiCompletion = Rc<RefCell<Option<Result<(), String>>>>;

// Thread-local storage for init params
thread_local! {
    pub static INIT_ENV: RefCell<Option<WowLuaEnv>> = const { RefCell::new(None) };
    pub static INIT_DEBUG: RefCell<Option<DebugOptions>> = const { RefCell::new(None) };
    pub static INIT_SAVED_VARS: RefCell<Option<SavedVariablesManager>> = const { RefCell::new(None) };
    pub static INIT_EXEC_LUA: RefCell<Option<(String, bool)>> = const { RefCell::new(None) };
    pub(super) static INIT_COMPLETION: RefCell<Option<UiCompletion>> = const { RefCell::new(None) };
}

/// Fire the standard WoW startup events.
pub fn fire_startup_events(env: &Rc<RefCell<WowLuaEnv>>) {
    let env = env.borrow();
    let screen = env.state().borrow().screen_kind;
    wow_ui_sim::logging::println_elapsed("[Startup] beginning startup event dispatch");
    wow_ui_sim::startup::fire_startup_events_for_screen(&env, screen);
    wow_ui_sim::logging::println_elapsed("[Startup] startup event dispatch complete");
}

/// Application state.
pub struct App {
    pub(super) completion: UiCompletion,
    pub(crate) env: Rc<RefCell<WowLuaEnv>>,
    pub(crate) log_messages: Vec<String>,
    pub(crate) command_input: String,
    pub(crate) texture_manager: Rc<RefCell<TextureManager>>,
    pub(crate) font_system: Rc<RefCell<WowFontSystem>>,
    pub(crate) glyph_atlas: Rc<RefCell<GlyphAtlas>>,
    pub(crate) hovered_frame: Option<u64>,
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    pub(super) hovered_link: Option<LinkArea>,
    pub(super) pressed_link: Option<PressedLink>,
=======
    /// The hyperlink under the pointer.
    pub(crate) hovered_link: Option<super::hyperlink_input::PointedLink>,
    /// The link each button went down on: left, right.
    pub(crate) pressed_links: [Option<super::hyperlink_input::ClickKey>; 2],
    pub(crate) html_layout: std::cell::RefCell<super::hyperlink_input::LastHtmlLayout>,
    /// Something drawn changed since the last test of the link under the pointer.
    pub(crate) links_stale: std::cell::Cell<bool>,
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    pub(crate) pressed_frame: Option<u64>,
    pub(crate) mouse_down_frame: Option<u64>,
    pub(super) other_presses: super::mouse_buttons::OtherPresses,
    pub(super) wheel_rest: super::mouse_buttons::WheelRest,
    pub(super) world_press: super::mouse_world::WorldPress,
    pub(super) last_button_click: Option<(u64, iced::advanced::mouse::Click)>,
    /// Position where mouse button was pressed (for drag threshold detection).
    pub(crate) mouse_down_pos: Option<Point>,
    pub(super) slider_thumb_grab_offset: Option<f32>,
    /// True once drag threshold is exceeded for the current press.
    pub(crate) dragging: bool,
    /// Canvas size in game layout coordinates.
    pub(crate) screen_size: std::cell::Cell<Size>,
    /// Bounds of the canvas in window points, as last drawn.
    canvas_bounds: std::cell::Cell<Option<Size>>,
    /// Physical pixels per window point.
    pub(super) window_scale: std::cell::Cell<f32>,
    fixed_display_size: Option<Size>,
    pub(super) simulator_controls_visible: bool,
    /// The front end asked for this window in front of the others.
    pub(super) show_window_requested: bool,
    /// True after startup events, deferred settling and cleanup have completed.
    pub(crate) gui_startup_complete: std::cell::Cell<bool>,
    /// Essential startup callbacks have returned; settling may still be pending.
    pub(super) gui_initialization_complete: std::cell::Cell<bool>,
    /// First real draw bounds; recording them must not execute Lua.
    first_canvas_size: std::cell::Cell<Option<Size>>,
    pub(super) initial_window_size_pending: bool,
    gui_startup_progress: Option<GuiStartupProgress>,
    loading_overlay: Option<LoadingOverlay>,
    /// Set when the UI that was loaded last has been drawn.
    pub(super) loaded_ui_drawn: std::cell::Cell<bool>,
    last_startup_completed: std::time::Instant,
    pub(crate) debug_rx: Option<mpsc::Receiver<debug_server::Command>>,
    pub(crate) pending_screenshot: Option<oneshot::Sender<Result<ScreenshotData, String>>>,
    pub(crate) lua_rx: Option<std::sync::mpsc::Receiver<lua_server::LuaCommand>>,
    /// Draw red debug borders around all frames when true.
    pub(crate) debug_borders: bool,
    /// Draw green anchor points on all frames when true.
    pub(crate) debug_anchors: bool,
    /// Cached merged quad batch (all strata combined), used by draw().
    pub(crate) cached_quads: RefCell<Option<(Size, std::sync::Arc<wow_ui_sim::render::QuadBatch>)>>,
    /// Per-strata cached quad batches. Index = FrameStrata::as_index().
    pub(crate) cached_strata_quads: RefCell<
        [Option<std::sync::Arc<wow_ui_sim::render::QuadBatch>>;
            wow_ui_sim::widget::FrameStrata::COUNT],
    >,
    /// Per-strata per-frame quad snapshots for incremental strata rebuild.
    pub(crate) cached_frame_snapshots: RefCell<
        [Option<std::collections::HashMap<u64, wow_ui_sim::render::FrameQuadSnapshot>>;
            wow_ui_sim::widget::FrameStrata::COUNT],
    >,
    /// Dirty frame IDs from the last timer tick. `None` means full rebuild needed.
    pub(crate) pending_dirty_ids: RefCell<Option<rustc_hash::FxHashSet<u64>>>,
    /// Cooldown widgets that were visually active on the previous timer tick.
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
=======
    pub(crate) previous_active_cooldowns: RefCell<ActiveCooldownSteps>,
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    /// Spatial grid for fast hit testing (rebuilt when layout changes).
    pub(crate) cached_hittable: RefCell<Option<super::hit_grid::HitGrid>>,
    /// Per-strata dirty bitmask — bit `i` means strata index `i` needs re-emit.
    pub(crate) strata_dirty: std::cell::Cell<u16>,
    /// True when texture loading was capped and more textures are pending.
    pub(crate) textures_pending: std::cell::Cell<bool>,
    /// Persistent queue of normalized pending texture paths (draw/tick shared).
    pub(crate) pending_texture_path_queue: RefCell<VecDeque<String>>,
    /// Membership set for `pending_texture_path_queue`.
    pub(crate) pending_texture_path_set: RefCell<FxHashSet<String>>,
    /// Per-strata pending requests keyed by normalized texture path.
    pub(crate) strata_pending_texture_requests: RefCell<
        [FxHashMap<String, Vec<wow_ui_sim::render::TextureRequest>>;
            wow_ui_sim::widget::FrameStrata::COUNT],
    >,
    /// Aggregated pending requests keyed by normalized texture path.
    pub(crate) pending_texture_requests_by_path:
        RefCell<FxHashMap<String, Vec<wow_ui_sim::render::TextureRequest>>>,
    /// Paths known-ready in GPU atlas from prior successful request handles.
    pub(crate) ready_texture_path_cache: RefCell<FxHashSet<String>>,
    /// Strata rebuilt or reset since an idle-tick texture warmup last found all
    /// their requests CPU-cached. CPU texture caches never evict, so only these
    /// strata can hold paths that still need a warmup check.
    pub(crate) texture_warmup_unsettled_strata: std::cell::Cell<u16>,
    /// Most recent main-thread phase that can block event handling.
    pub(crate) main_thread_phase: RefCell<(&'static str, std::time::Instant)>,
    /// Count of stale timer ticks dropped since the last key log.
    pub(crate) dropped_stale_timer_ticks: std::cell::Cell<u32>,
    /// When the last non-dropped timer tick was processed. Guarantees tick
    /// forward progress: under sustained main-thread saturation every tick
    /// arrives stale, and dropping all of them starves OnUpdate / C_Timer
    /// processing entirely.
    pub(crate) last_timer_tick_processed: std::cell::Cell<std::time::Instant>,
    /// Oldest age among dropped stale timer ticks since the last key log.
    pub(crate) oldest_dropped_timer_tick_age: std::cell::Cell<std::time::Duration>,
    /// FPS counter: frame count since last update (interior mutability for draw()).
    pub(crate) frame_count: std::cell::Cell<u32>,
    /// Total draw time accumulated since the last metrics refresh.
    pub(crate) draw_time_accum_ms: std::cell::Cell<f32>,
    /// Total timer tick time accumulated since the last metrics refresh.
    pub(crate) tick_time_accum_ms: std::cell::Cell<f32>,
    /// Count of timer ticks accumulated since the last metrics refresh.
    pub(crate) tick_count: std::cell::Cell<u32>,
    /// FPS counter: last FPS calculation time.
    pub(crate) fps_last_time: std::time::Instant,
    /// Current FPS value.
    pub(crate) fps: f32,
    /// Main-thread CPU time at `fps_last_time`, when the platform reports it.
    pub(crate) fps_last_main_thread_cpu: Option<std::time::Duration>,
    /// Title-bar frame metrics from the last one-second sample window.
    pub(crate) display_metrics: super::update::DisplayMetrics,
    /// Current mouse position in canvas coordinates.
    pub(crate) mouse_position: Option<Point>,
    /// Currently inspected frame ID.
    pub(crate) inspected_frame: Option<u64>,
    /// Whether the inspector panel is visible.
    pub(crate) inspector_visible: bool,
    /// Position of the inspector panel.
    pub(crate) inspector_position: Point,
    /// Inspector panel state (editable fields).
    pub(crate) inspector_state: InspectorState,
    /// Whether the frames panel is collapsed.
    pub(crate) frames_panel_collapsed: bool,
    /// Whether the window is in front. The client draws less often in the background.
    pub(crate) window_focused: std::cell::Cell<bool>,
    /// When the OnUpdate handlers last finished.
    pub(crate) last_on_update_time: std::time::Instant,
    /// `GetTime` of the last OnUpdate, if the UI has had one.
    pub(crate) last_on_update_clock: Option<std::time::Duration>,
    /// SavedVariables manager for persisting addon data on exit.
    pub(crate) saved_vars: Option<SavedVariablesManager>,
    /// Lua code to execute after first frame (from --exec-lua). Bool is
    /// `true` when `--exec-lua-secure` was passed (run under secureenv).
    pub(crate) pending_exec_lua: Option<(String, bool)>,
    /// Currently selected XP bar level label.
    pub(crate) selected_xp_level: String,
    /// Currently selected party size label.
    pub(crate) selected_party_size: String,
    /// Last time party health was ticked (random walk every 2 seconds).
    /// Currently selected player class name (for picker display).
    pub(crate) selected_class: String,
    /// Currently selected player race name (for picker display).
    pub(crate) selected_race: String,
    /// Currently selected rot damage level label.
    /// Whether the options modal is visible.
    pub(crate) options_modal_visible: bool,
    pub(super) game_menu: GameMenu,
    /// Movement state toggles (mirrors SimState.movement for UI display).
    pub(crate) movement: wow_ui_sim::config::MovementConfig,
}

pub(crate) struct AppInit {
    pub(crate) env: Rc<RefCell<WowLuaEnv>>,
    pub(crate) log_messages: Vec<String>,
    pub(crate) texture_manager: Rc<RefCell<TextureManager>>,
    pub(crate) font_system: Rc<RefCell<WowFontSystem>>,
    pub(crate) glyph_atlas: Rc<RefCell<GlyphAtlas>>,
    pub(crate) cmd_rx: mpsc::Receiver<debug_server::Command>,
    pub(crate) lua_rx: std::sync::mpsc::Receiver<lua_server::LuaCommand>,
    pub(crate) debug_borders: bool,
    pub(crate) debug_anchors: bool,
    pub(crate) saved_vars: Option<SavedVariablesManager>,
    pub(crate) config: wow_ui_sim::config::SimConfig,
}

impl AppInitialSelections {
    fn from_state_and_config(
        state: &wow_ui_sim::lua_api::SimState,
        config: &wow_ui_sim::config::SimConfig,
    ) -> Self {
        use wow_ui_sim::lua_api::state::{CLASS_LABELS, RACE_DATA};
        Self {
            xp_level: config.xp_level.clone(),
            party_size: config.party_size.to_string(),
            class: CLASS_LABELS
                .get((state.player.class_index - 1).max(0) as usize)
                .unwrap_or(&CLASS_LABELS[0])
                .to_string(),
            race: RACE_DATA
                .get(state.player.race_index)
                .unwrap_or(&RACE_DATA[0])
                .0
                .to_string(),
            movement: config.movement.clone(),
        }
    }
}

macro_rules! app_from_initial_state {
    ($init:ident, $selections:ident, $now:ident, $initial_screen_size:ident) => {
        App {
            completion: UiCompletion::default(),
            env: $init.env,
            log_messages: $init.log_messages,
            command_input: String::new(),
            texture_manager: $init.texture_manager,
            font_system: $init.font_system,
            glyph_atlas: $init.glyph_atlas,
            hovered_frame: None,
            hovered_link: None,
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
            pressed_link: None,
=======
            pressed_links: [None; 2],
            html_layout: Default::default(),
            links_stale: std::cell::Cell::new(false),
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
            pressed_frame: None,
            mouse_down_frame: None,
            other_presses: super::mouse_buttons::OtherPresses::default(),
            wheel_rest: super::mouse_buttons::WheelRest::default(),
            world_press: super::mouse_world::WorldPress::default(),
            last_button_click: None,
            mouse_down_pos: None,
            slider_thumb_grab_offset: None,
            dragging: false,
            screen_size: std::cell::Cell::new($initial_screen_size),
            canvas_bounds: std::cell::Cell::new(None),
            window_scale: std::cell::Cell::new(1.0),
            fixed_display_size: None,
            simulator_controls_visible: false,
            show_window_requested: false,
            gui_startup_complete: std::cell::Cell::new(false),
            gui_initialization_complete: std::cell::Cell::new(false),
            first_canvas_size: std::cell::Cell::new(None),
            initial_window_size_pending: false,
            gui_startup_progress: None,
            loading_overlay: None,
            loaded_ui_drawn: std::cell::Cell::new(false),
            last_startup_completed: $now,
            debug_rx: Some($init.cmd_rx),
            pending_screenshot: None,
            lua_rx: Some($init.lua_rx),
            debug_borders: $init.debug_borders,
            debug_anchors: $init.debug_anchors,
            cached_quads: RefCell::new(None),
            cached_strata_quads: RefCell::new(std::array::from_fn(|_| None)),
            cached_frame_snapshots: RefCell::new(std::array::from_fn(|_| None)),
            pending_dirty_ids: RefCell::new(None),
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
=======
            previous_active_cooldowns: RefCell::new(FxHashMap::default()),
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
            cached_hittable: RefCell::new(None),
            strata_dirty: std::cell::Cell::new(
                (1u16 << wow_ui_sim::widget::FrameStrata::COUNT) - 1,
            ),
            textures_pending: std::cell::Cell::new(false),
            pending_texture_path_queue: RefCell::new(VecDeque::new()),
            pending_texture_path_set: RefCell::new(FxHashSet::default()),
            strata_pending_texture_requests: RefCell::new(std::array::from_fn(|_| {
                FxHashMap::default()
            })),
            pending_texture_requests_by_path: RefCell::new(FxHashMap::default()),
            ready_texture_path_cache: RefCell::new(FxHashSet::default()),
            texture_warmup_unsettled_strata: std::cell::Cell::new(ALL_STRATA_MASK),
            main_thread_phase: RefCell::new(("boot", $now)),
            dropped_stale_timer_ticks: std::cell::Cell::new(0),
            last_timer_tick_processed: std::cell::Cell::new($now),
            oldest_dropped_timer_tick_age: std::cell::Cell::new(std::time::Duration::ZERO),
            frame_count: std::cell::Cell::new(0),
            draw_time_accum_ms: std::cell::Cell::new(0.0),
            tick_time_accum_ms: std::cell::Cell::new(0.0),
            tick_count: std::cell::Cell::new(0),
            fps_last_time: $now,
            fps: 0.0,
            fps_last_main_thread_cpu: super::update::main_thread_cpu_time(),
            display_metrics: super::update::DisplayMetrics::default(),
            mouse_position: None,
            inspected_frame: None,
            inspector_visible: false,
            inspector_position: Point::new(100.0, 100.0),
            inspector_state: InspectorState::default(),
            frames_panel_collapsed: true,
            window_focused: std::cell::Cell::new(true),
            last_on_update_time: $now,
            last_on_update_clock: None,
            saved_vars: $init.saved_vars,
            pending_exec_lua: INIT_EXEC_LUA.with(|cell| cell.borrow_mut().take()),
            selected_xp_level: $selections.xp_level,
            selected_party_size: $selections.party_size,
            selected_class: $selections.class,
            selected_race: $selections.race,
            options_modal_visible: false,
            game_menu: GameMenu::default(),
            movement: $selections.movement,
        }
    };
}

impl App {
    pub fn title(state: &Self) -> String {
        let mut title = "Mecha".to_string();
        if let Some(addon) = state.addon_under_test() {
            title.push_str(" - ");
            title.push_str(&addon);
        }
        if state.has_fixed_display_size() {
            title.push_str(" | Ctrl+Shift+F11 for controls");
        }
        title
    }

    pub fn boot() -> (Self, Task<Message>) {
        Self::boot_with_window_size(None)
    }

    pub(super) fn boot_with_window_size(window_size: Option<(u32, u32)>) -> (Self, Task<Message>) {
        let (env_rc, saved_vars) = Self::take_init_params();
        let session_wtf_path = env_rc.borrow().state().borrow().session_wtf_path.clone();
        let config = wow_ui_sim::config::SimConfig::load_from_session_wtf(&session_wtf_path);
        Self::apply_config_to_state(&env_rc, &config);

        let log_messages = Vec::new();

        let (texture_manager, font_system, glyph_atlas) = Self::init_rendering(&env_rc);
        let (cmd_rx, lua_rx) = Self::init_servers();
        let (debug_borders, debug_anchors) = Self::resolve_debug_flags();

        let mut app = Self::build_app(AppInit {
            env: env_rc,
            log_messages,
            texture_manager,
            font_system,
            glyph_atlas,
            cmd_rx,
            lua_rx,
            debug_borders,
            debug_anchors,
            saved_vars,
            config,
        });
        if let Some(completion) = INIT_COMPLETION.with(|cell| cell.borrow_mut().take()) {
            app.completion = completion;
        }

        // The UI starts only once the pixels of the window are known.
        app.initial_window_size_pending = true;
        let scale = window::oldest()
            .and_then(window::scale_factor)
            .map(Message::WindowScaleChanged);
        // A bare window is all UI, so it resizes like the client's window does.
        app.fixed_display_size = window_size
            .filter(|_| !super::view::bare_window())
            .map(|(width, height)| Size::new(width as f32, height as f32));

        (app, scale.chain(Task::done(Message::InitialWindowSized)))
    }

    /// Construct the App struct from initialized components.
    pub(crate) fn build_app(init: AppInit) -> Self {
        {
            let env = init.env.borrow();
            env.set_screenshot_host();
            let mut state = env.state().borrow_mut();
            state.addon_base_paths = init.texture_manager.borrow().source_roots().to_vec();
            state.texture_manager = init.texture_manager.clone();
        }
        let now = std::time::Instant::now();
        let selections = {
            let env = init.env.borrow();
            let state = env.state().borrow();
            AppInitialSelections::from_state_and_config(&state, &init.config)
        };
        let initial_screen_size = current_env_screen_size(&init.env);
        app_from_initial_state!(init, selections, now, initial_screen_size)
    }

    pub(super) fn service_pending_reload(&mut self) {
        if self.exit_requested() || !self.env.borrow().ui_transition_requested() {
            return;
        }
        self.loading_overlay = LoadingOverlay::show();
        let result = self
            .env
            .borrow_mut()
            .service_ui_transition(&mut self.saved_vars);
        match result {
            Ok(false) => {
                self.loading_overlay = None;
                return;
            }
            Ok(true) => self.reset_reloaded_ui(),
            Err(error) => {
                self.loading_overlay = None;
                let message = format!("UI transition failed: {error}");
                wow_ui_sim::logging::eprintln_elapsed(&message);
                self.log_messages.push(message);
                if !self.env.borrow().is_ui_environment_usable() {
                    self.reset_reloaded_ui();
                }
                return;
            }
        }
        self.log_messages
            .push("UI environment rebuilt.".to_string());
        self.complete_gui_startup();
    }

    /// Start the reloaded UI in one go. The window keeps the last image of the old one
    /// meanwhile; a frame drawn between two startup steps would be black.
    fn complete_gui_startup(&mut self) {
        while self.first_canvas_size.get().is_some()
            && !self.gui_startup_complete.get()
            && !self.exit_requested()
            && self.env.borrow().is_ui_environment_usable()
        {
            self.advance_gui_startup();
        }
        if !self.gui_startup_complete.get() {
            self.loading_overlay = None;
        }
    }

    /// The overlay of the load that made this app.
    pub(super) fn keep_overlay_until_drawn(&mut self, overlay: Option<LoadingOverlay>) {
        self.loading_overlay = overlay;
    }

    /// Uncover the UI once it is on the screen, or when nothing gets drawn because the
    /// window is hidden.
    pub(super) fn remove_loading_overlay(&mut self) {
        const HIDDEN_WINDOW_WAIT: std::time::Duration = std::time::Duration::from_secs(1);
        if self.gui_startup_complete.get()
            && (self.loaded_ui_drawn.get()
                || self.last_startup_completed.elapsed() >= HIDDEN_WINDOW_WAIT)
        {
            self.loading_overlay = None;
        }
    }

    fn reset_reloaded_ui(&mut self) {
        self.env.borrow().set_screenshot_host();
        self.clear_frame_input();
        self.clear_render_caches();
        self.clear_pending_textures();
        self.gui_startup_complete.set(false);
        self.gui_initialization_complete.set(false);
        self.gui_startup_progress = None;
        self.loaded_ui_drawn.set(false);
        self.first_canvas_size.set(self.canvas_bounds.get());
        self.last_on_update_time = std::time::Instant::now();
        self.last_on_update_clock = None;
        self.mark_all_strata_dirty();
    }

    fn clear_frame_input(&mut self) {
        self.hovered_frame = None;
        self.hovered_link = None;
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
        self.pressed_link = None;
=======
        self.pressed_links = [None; 2];
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        self.pressed_frame = None;
        self.mouse_down_frame = None;
        self.other_presses = super::mouse_buttons::OtherPresses::default();
        self.world_press = super::mouse_world::WorldPress::default();
        self.last_button_click = None;
        self.mouse_down_pos = None;
        self.slider_thumb_grab_offset = None;
        self.dragging = false;
        self.mouse_position = None;
        self.inspected_frame = None;
        self.inspector_visible = false;
        self.inspector_state = InspectorState::default();
    }

    fn clear_render_caches(&self) {
        *self.cached_quads.borrow_mut() = None;
        *self.cached_strata_quads.borrow_mut() = std::array::from_fn(|_| None);
        *self.cached_frame_snapshots.borrow_mut() = std::array::from_fn(|_| None);
        *self.pending_dirty_ids.borrow_mut() = None;
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
=======
        self.previous_active_cooldowns.borrow_mut().clear();
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        *self.cached_hittable.borrow_mut() = None;
    }

    fn clear_pending_textures(&mut self) {
        self.pending_texture_path_queue.borrow_mut().clear();
        self.pending_texture_path_set.borrow_mut().clear();
        *self.strata_pending_texture_requests.borrow_mut() =
            std::array::from_fn(|_| FxHashMap::default());
        self.pending_texture_requests_by_path.borrow_mut().clear();
        self.ready_texture_path_cache.borrow_mut().clear();
        self.texture_warmup_unsettled_strata.set(ALL_STRATA_MASK);
        self.textures_pending.set(false);
    }

    /// Apply GUI preferences without replacing the player resolved at startup.
    fn apply_config_to_state(
        env_rc: &Rc<RefCell<WowLuaEnv>>,
        config: &wow_ui_sim::config::SimConfig,
    ) {
        use wow_ui_sim::lua_api::state::ROT_DAMAGE_LEVELS;
        let env = env_rc.borrow();
        let mut state = env.state().borrow_mut();
        state.rot_damage_level = ROT_DAMAGE_LEVELS
            .iter()
            .position(|(l, _)| *l == config.rot_damage_level)
            .unwrap_or(0);
        state.player.movement = wow_ui_sim::lua_api::state::MovementState {
            moving: config.movement.moving,
            manual_moving: config.movement.moving,
            mounted: config.movement.mounted,
            flying: config.movement.flying,
            falling: config.movement.falling,
            swimming: config.movement.swimming,
            ..Default::default()
        };
        wow_ui_sim::startup::resize_party_state(&mut state, usize::from(config.party_size.min(4)));
    }

    pub(super) fn fixed_display_size(&self) -> Option<Size> {
        self.fixed_display_size
    }

    pub(super) fn has_fixed_display_size(&self) -> bool {
        self.fixed_display_size.is_some()
    }

    /// The canvas in UI units, 768 high like the client's. It fills the drawn canvas.
    pub(super) fn scene_size(&self) -> Option<Size> {
        Some(self.screen_size.get())
    }

    /// The display the client would report: the pixels that the canvas covers.
    pub(super) fn display_pixels(&self) -> Option<Size> {
        self.fixed_display_size.or_else(|| {
            let bounds = self.canvas_bounds.get()?;
            let scale = self.window_scale.get();
            let pixels = Size::new(
                (bounds.width * scale).round(),
                (bounds.height * scale).round(),
            );
            (pixels.width >= 1.0 && pixels.height >= 1.0).then_some(pixels)
        })
    }

    pub(super) fn points_per_unit(&self) -> f32 {
        self.canvas_bounds
            .get()
            .map_or(1.0, |bounds| bounds.height / self.screen_size.get().height)
    }

    /// The one loaded addon that is neither Blizzard's nor needed by another addon.
    fn addon_under_test(&self) -> Option<String> {
        let env = self.env.try_borrow().ok()?;
        let state = env.state().try_borrow().ok()?;
        let loaded = || {
            state
                .addons
                .iter()
                .filter(|addon| addon.loaded && !addon.folder_name.starts_with("Blizzard_"))
        };
        let mut candidates = loaded().filter(|addon| {
            !loaded().any(|other| {
                other
                    .dependencies
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(&addon.folder_name))
            })
        });
        let addon = candidates.next()?;
        candidates
            .next()
            .is_none()
            .then(|| addon.folder_name.clone())
    }

    /// Record draw bounds only. Startup and resize callbacks run on the update path.
    pub(crate) fn record_canvas_size(&self, size: Size) {
        self.canvas_bounds.set(Some(size));
        if !self.initial_window_size_pending && self.first_canvas_size.get().is_none() {
            self.first_canvas_size.set(Some(size));
        }
    }

    pub(super) fn advance_gui_startup(&mut self) {
        if self.gui_startup_progress.is_none() {
            if self.first_canvas_size.get().is_none() {
                return;
            }
            let Some(display) = self.display_pixels() else {
                return;
            };
            if self.loading_overlay.is_none() {
                self.loading_overlay = LoadingOverlay::show();
            }
            self.begin_gui_startup(display);
            if self.exit_requested() || !self.env.borrow().is_ui_environment_usable() {
                self.loading_overlay = None;
                return;
            }
            self.gui_startup_progress = Some(GuiStartupProgress::new());
        }
        let finished = {
            let progress = self.gui_startup_progress.as_mut().unwrap();
            let env = self.env.borrow();
            progress.advance(&env)
        };
        if finished && !self.exit_requested() {
            self.finish_gui_startup();
            self.gui_startup_progress = None;
        }
    }

    /// Give the client this display. Layout, drawing and hit testing share the canvas it gets.
    pub(super) fn apply_display_size(&self, display: Size) {
        self.env
            .borrow()
            .set_display_size(display.width, display.height)
            .expect("display dimensions are positive");
        self.screen_size.set(current_env_screen_size(&self.env));
        self.match_raster_to_display();
        self.clear_render_caches();
        self.mark_all_strata_dirty();
    }

    /// Glyphs and atlas art are chosen for the final pixel size, not scaled up afterwards.
    fn match_raster_to_display(&self) {
        let (raster_scale, pixels_per_unit) = {
            let env = self.env.borrow();
            let state = env.state().borrow();
            let raster_scale = state.physical_screen_height / state.screen_height;
            let ui_scale = state
                .widgets
                .get_id_by_name("UIParent")
                .and_then(|id| state.widgets.get(id))
                .map_or(1.0, |frame| frame.effective_scale);
            (raster_scale, raster_scale * ui_scale)
        };
        wow_ui_sim::atlas::select_atlases_for(pixels_per_unit);
        if self.glyph_atlas.borrow().raster_scale() != raster_scale {
            *self.glyph_atlas.borrow_mut() = GlyphAtlas::with_raster_scale(raster_scale);
        }
    }

    fn begin_gui_startup(&self, display: Size) {
        self.apply_display_size(display);
        let first_error = self.env.borrow().state().borrow().lua_error_records.len();
        fire_startup_events(&self.env);
        let env = self.env.borrow();
        env.record_addon_initialization_errors_since(first_error);
        self.gui_initialization_complete.set(true);
        wow_ui_sim::termination::accept_requests();
        #[cfg(target_os = "macos")]
        super::app_icon::configure_application();
        if self.exit_requested() || !env.is_ui_environment_usable() {
            return;
        }
        env.apply_post_event_workarounds();
        wow_ui_sim::startup::settle_startup_animation_groups(&env);
    }

    fn finish_gui_startup(&mut self) {
        {
            let env = self.env.borrow();
            wow_ui_sim::lua_api::workarounds::close_startup_special_windows_before_first_frame(
                &env,
            );
            let _ = wow_ui_sim::lua_api::hide_runtime_hidden_frames(env.lua());
            let mut state = env.state().borrow_mut();
            state.widgets.rebuild_anchor_index();
            state.initialize_render_state();
            state.ensure_layout_rects();
        }
        self.preload_visible_textures();
        self.preload_initial_texture_requests();
        self.last_on_update_time = std::time::Instant::now();
        self.last_startup_completed = self.last_on_update_time;
        self.gui_startup_complete.set(true);
    }

    fn take_init_params() -> (Rc<RefCell<WowLuaEnv>>, Option<SavedVariablesManager>) {
        let env = INIT_ENV
            .with(|cell| cell.borrow_mut().take())
            .expect("WowLuaEnv not initialized");
        let saved_vars = INIT_SAVED_VARS.with(|cell| cell.borrow_mut().take());
        (Rc::new(RefCell::new(env)), saved_vars)
    }

    /// Create texture manager, font system, and glyph atlas.
    fn init_rendering(env_rc: &Rc<RefCell<WowLuaEnv>>) -> RenderResources {
        let texture_manager = {
            let env = env_rc.borrow();
            env.state().borrow().texture_manager()
        };
        let mut tex_mgr = texture_manager.borrow_mut();
        if Self::eager_startup_texture_preloads_enabled() {
            let class_name = {
                let env = env_rc.borrow();
                let state = env.state().borrow();
                wow_ui_sim::lua_api::state::CLASS_LABELS
                    .get((state.player.class_index - 1).max(0) as usize)
                    .copied()
                    .unwrap_or("Warrior")
                    .to_string()
            };
            let is_glue_screen = {
                let env = env_rc.borrow();
                env.state().borrow().screen_kind.is_glue()
            };
            tex_mgr.preload_talent_textures(790);
            tex_mgr.preload_talent_panel_textures(&class_name);
            if !is_glue_screen {
                let env = env_rc.borrow();
                let skill_lines = player_catalogue(&env.state().borrow());
                Self::preload_non_glue_textures(&mut tex_mgr, &class_name, skill_lines);
            }
        }
        drop(tex_mgr);
        let font_system = Rc::new(RefCell::new(WowFontSystem::new()));
        env_rc.borrow().set_font_system(Rc::clone(&font_system));
        let glyph_atlas = Rc::new(RefCell::new(GlyphAtlas::new()));
        (texture_manager, font_system, glyph_atlas)
    }

    fn preload_non_glue_textures(
        tex_mgr: &mut TextureManager,
        class_name: &str,
        skill_lines: &[SkillLineData],
    ) {
        if let Some(skill_line) = skill_lines.get(1)
            && skill_line.name != class_name
        {
            tex_mgr.preload_talent_panel_textures(skill_line.name);
        }
        tex_mgr.preload_game_hud_textures();
        tex_mgr.preload_playerspells_runtime_textures();
        tex_mgr.preload_spellbook_icons(skill_lines);
    }

    fn eager_startup_texture_preloads_enabled() -> bool {
        std::env::var_os("WOW_SIM_EAGER_STARTUP_TEXTURES").is_some()
    }

    /// Start debug server and Lua REPL server.
    fn init_servers() -> (
        mpsc::Receiver<debug_server::Command>,
        std::sync::mpsc::Receiver<lua_server::LuaCommand>,
    ) {
        let (cmd_rx, _guard) = debug_server::init();
        #[cfg(target_os = "linux")]
        std::mem::forget(_guard);
        #[cfg(not(target_os = "linux"))]
        let _ = _guard;

        let lua_rx = lua_server::init();
        (cmd_rx, lua_rx)
    }

    /// Resolve debug border/anchor flags from CLI and env vars.
    fn resolve_debug_flags() -> (bool, bool) {
        let init_debug = INIT_DEBUG
            .with(|cell| cell.borrow_mut().take())
            .unwrap_or_default();
        let debug_elements = std::env::var("WOW_SIM_DEBUG_ELEMENTS").is_ok();
        let debug_borders =
            init_debug.borders || debug_elements || std::env::var("WOW_SIM_DEBUG_BORDERS").is_ok();
        let debug_anchors =
            init_debug.anchors || debug_elements || std::env::var("WOW_SIM_DEBUG_ANCHORS").is_ok();

        if debug_borders || debug_anchors {
            eprintln!(
                "[wow-sim] Debug mode: borders={} anchors={}",
                debug_borders, debug_anchors
            );
        }
        (debug_borders, debug_anchors)
    }

    pub(crate) fn set_main_thread_phase(&self, phase: &'static str) {
        wow_ui_sim::logging::set_blocking_phase(phase);
        *self.main_thread_phase.borrow_mut() = (phase, std::time::Instant::now());
    }
}

fn current_env_screen_size(env: &Rc<RefCell<WowLuaEnv>>) -> Size {
    let env = env.borrow();
    let state = env.state().borrow();
    Size::new(state.screen_width, state.screen_height)
}

pub(crate) const ALL_STRATA_MASK: u16 = (1 << wow_ui_sim::widget::FrameStrata::COUNT) - 1;

impl App {
    /// Mark specific strata as dirty (need quad re-emit + GPU re-upload).
    pub(crate) fn mark_strata_dirty(&self, mask: u16) {
        self.strata_dirty.set(self.strata_dirty.get() | mask);
        if mask != 0 {
            self.links_stale.set(true);
        }
    }

    /// Mark ALL strata as dirty (full rebuild).
    /// Also clears per-frame snapshot caches so the next rebuild is non-incremental.
    pub(crate) fn mark_all_strata_dirty(&self) {
        self.strata_dirty.set(ALL_STRATA_MASK);
        self.links_stale.set(true);
        *self.cached_frame_snapshots.borrow_mut() = std::array::from_fn(|_| None);
        *self.pending_dirty_ids.borrow_mut() = None;
    }

    pub(crate) fn mark_active_cooldown_widgets_dirty(&self) {
        let env = self.env.borrow();
        let state = env.state().borrow();
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
        for id in active_cooldown_widget_ids(&state) {
            state.widgets.mark_visual_dirty(id);
        }
=======
        let active = active_cooldown_steps(&state);
        let mut previous = self.previous_active_cooldowns.borrow_mut();
        for id in active.keys().chain(previous.keys()) {
            let same_step = matches!(
                (active.get(id), previous.get(id)),
                (Some(Some(step)), Some(Some(drawn))) if step == drawn
            );
            if !same_step {
                state.widgets.mark_visual_dirty(*id);
            }
        }
        *previous = active;
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    }

    /// How often the timer subscription ticks: as often as the UI needs it, but in the game
    /// not more often than the frame limit in the client's settings allows.
    pub(crate) fn compute_tick_interval(&self) -> Option<std::time::Duration> {
        let needed = self.needed_tick_interval()?;
        let loading = self.loading_overlay.is_some() || !self.gui_startup_complete.get();
        let limit = if loading { None } else { self.frame_limit() };
        Some(limit.map_or(needed, |limit| needed.max(limit)))
    }

    /// The shortest time between two frames. A window in the background has a limit of its own,
    /// and that one is on by default.
    fn frame_limit(&self) -> Option<std::time::Duration> {
        let (switch, frames) = if self.window_focused.get() {
            ("useMaxFPS", "maxFPS")
        } else {
            ("useMaxFPSBk", "maxFPSBk")
        };
        let env = self.env.borrow();
        let state = env.state().borrow();
        if !state.cvars.get_bool(switch) {
            return None;
        }
        let frames = state.cvars.get(frames)?.trim().parse::<f64>().ok()?;
        // 0 stands for no limit.
        (frames >= 1.0).then(|| std::time::Duration::from_secs_f64(1.0 / frames))
    }

    /// Determine how often the UI needs a tick.
    ///
    /// Returns `Some(interval)` when periodic work is needed (animations,
    /// casting, pending C_Timers, rot damage), or `None` when fully idle
    /// (only user input triggers redraws).
    ///
    /// OnUpdate handlers cause a 1-second tick when any frames have them
    /// registered (e.g., buff duration countdown text).
    fn needed_tick_interval(&self) -> Option<std::time::Duration> {
        if self.first_canvas_size.get().is_some() && !self.gui_startup_complete.get() {
            return Some(FRAME_INTERVAL);
        }
        if self.loading_overlay.is_some() {
            return Some(FRAME_INTERVAL);
        }
        let env = self.env.borrow();
        // A timer due within the smallest bucket already asks for the
        // fastest tick, and no fast-tick condition can ask for more; skip
        // the animation and cooldown scans. Blizzard's SmoothStatusBar keeps
        // a 0-interval ticker pending for the whole session.
        let timer_delay = env.next_timer_delay();
        let timer_wants_frame_rate =
            timer_delay.is_some_and(|delay| stable_timer_interval(delay) == FRAME_INTERVAL);
        if timer_wants_frame_rate && fast_tick_interval() == FRAME_INTERVAL {
            return Some(FRAME_INTERVAL);
        }
        let state = env.state().borrow();

        // Fast tick: playing visual animations, OnUpdate, active cast, or dirty quads.
        let animation_wake = next_animation_wake(&state);
        let has_animations = animation_wake == Some(std::time::Duration::ZERO);
        let has_casting = state.casting.is_some();
        let has_cooldowns = has_active_cooldowns(&state);
        let is_glue_screen = state.screen_kind.is_glue();
        // The client runs OnUpdate in every frame.
        let has_on_update = !is_glue_screen && state.has_running_on_update();
        if has_animations
            || has_on_update
            || state.status_bars_moved
            || has_casting
            || has_cooldowns
            || self.strata_dirty.get() != 0
            || self.textures_pending.get()
        {
            return Some(fast_tick_interval());
        }
        drop(state);

        // Timer tick: wake up when next C_Timer fires or an unseen animation
        // reaches a loop/finish boundary (at most one tick per 60 Hz frame)
        let wake_delay = [timer_delay, animation_wake].into_iter().flatten().min();
        if let Some(delay) = wake_delay {
            return Some(stable_timer_interval(delay));
        }
        drop(env);

        // Glue screens rely on interactive OnUpdate handlers for character
        // rotation and similar motion even when nothing else is animating.
        if is_glue_screen {
            return Some(std::time::Duration::from_millis(33));
        }

        // Idle heartbeat: nothing runs, but the state may still change.
        Some(std::time::Duration::from_secs(1))
    }
}

/// Quantize a pending-timer delay into one of a few fixed tick intervals.
///
/// iced keys `time::every` subscription identity by the interval value, and
/// the subscription set is re-evaluated after every `update()`. Returning the
/// raw remaining time produces a different interval on each update, which
/// tears down and recreates the tick stream — resetting its first-fire delay
/// — every time any message arrives. Under continuous input (mouse movement,
/// IPC commands) the stream is recreated before it ever fires and timer
/// ticks starve completely: pending `C_Timer.After` chains stall, the
/// FPS display freezes at its last value, and anything waiting on a timer
/// (e.g. CoreBehaviorProbe's blocker cleanup) never runs. Fixed buckets keep
/// the interval — and therefore the subscription — stable while a timer's
/// remaining time shrinks; the stream is recreated at most once per bucket
/// boundary, and each bucket interval is at most the remaining time, so
/// timers still fire within one tick of their deadline.
pub(crate) fn stable_timer_interval(delay: std::time::Duration) -> std::time::Duration {
    const BUCKETS_MS: &[u64] = &[1000, 250, 50];
    let delay_ms = delay.as_millis().min(u128::from(u64::MAX)) as u64;
    BUCKETS_MS
        .iter()
        .copied()
        .find(|&bucket| delay_ms >= bucket)
        .map_or(FRAME_INTERVAL, std::time::Duration::from_millis)
}

fn fast_tick_interval() -> std::time::Duration {
    static FAST_TICK: std::sync::OnceLock<std::time::Duration> = std::sync::OnceLock::new();
    *FAST_TICK.get_or_init(|| {
        std::env::var("WOW_SIM_TICK_MS")
            .ok()
            .as_deref()
            .and_then(parse_fast_tick_ms)
            .map_or(FRAME_INTERVAL, std::time::Duration::from_millis)
    })
}

fn parse_fast_tick_ms(value: &str) -> Option<u64> {
    let tick_ms = value.trim().parse::<u64>().ok()?;
    (tick_ms > 0).then_some(tick_ms)
}

/// Delay until a playing animation next needs a tick: zero when one is
/// visible or has an OnUpdate handler, otherwise the nearest loop/finish
/// boundary of unseen ones (timer-only groups or ones under a transparent
/// parent).
fn next_animation_wake(state: &wow_ui_sim::lua_api::SimState) -> Option<std::time::Duration> {
    let mut groups_with_on_update: Option<rustc_hash::FxHashSet<u64>> = None;
    state
        .active_animation_groups
        .iter()
        .filter_map(|&group_id| Some((group_id, state.animation_groups.get(&group_id)?)))
        .filter(|(_, g)| {
            g.playing
                && !g.paused
                && g.has_visual_effects()
                && state.widgets.is_ancestor_visible(g.owner_frame_id)
        })
        .filter_map(|(group_id, g)| {
            let draws_nothing = g.is_timer_only() || is_hidden_by_parent_alpha(&state.widgets, g);
            let is_unseen = draws_nothing
                && !groups_with_on_update
                    .get_or_insert_with(|| animation_groups_with_on_update(state))
                    .contains(&group_id);
            if is_unseen {
                g.time_to_next_boundary()
            } else {
                Some(std::time::Duration::ZERO)
            }
        })
        .min()
}

/// Groups whose own frame or one of whose animations has an OnUpdate
/// handler: those run every tick, so the group needs frame-rate ticks even
/// when nothing it animates can show.
fn animation_groups_with_on_update(
    state: &wow_ui_sim::lua_api::SimState,
) -> rustc_hash::FxHashSet<u64> {
    state
        .on_update_frames
        .iter()
        .filter_map(|frame_id| {
            state
                .anim_frame_to_group
                .get(frame_id)
                .copied()
                .or_else(|| state.anim_frame_to_anim.get(frame_id).map(|&(id, _)| id))
        })
        .collect()
}

/// True when nothing the group animates can show: the owner's parent has
/// effective alpha 0 and no animated frame escapes it via ignoreParentAlpha.
fn is_hidden_by_parent_alpha(
    widgets: &wow_ui_sim::widget::WidgetRegistry,
    group: &wow_ui_sim::lua_api::animation::AnimGroupState,
) -> bool {
    let targets_owner_only = group.animations.iter().all(|animation| {
        matches!(
            animation.target,
            wow_ui_sim::lua_api::animation::AnimationTarget::Owner
        )
    });
    let Some(owner) = widgets.get(group.owner_frame_id) else {
        return false;
    };
    let parent_alpha = owner
        .parent_id
        .and_then(|parent_id| widgets.get(parent_id))
        .map(|parent| parent.effective_alpha);
    let parent_is_transparent = parent_alpha.is_some_and(|alpha| alpha <= 0.0);
    targets_owner_only && parent_is_transparent && !subtree_ignores_parent_alpha(widgets, owner)
}

fn subtree_ignores_parent_alpha(
    widgets: &wow_ui_sim::widget::WidgetRegistry,
    frame: &wow_ui_sim::widget::Frame,
) -> bool {
    frame.ignore_parent_alpha
        || frame
            .children
            .iter()
            .filter_map(|&child_id| widgets.get(child_id))
            .any(|child| subtree_ignores_parent_alpha(widgets, child))
}

/// Check if any GCD, spell, or visible Cooldown widgets are still active.
fn has_active_cooldowns(state: &wow_ui_sim::lua_api::SimState) -> bool {
    let now = state.clock_elapsed().as_secs_f64();
    if let Some((start, dur)) = state.gcd {
        if now < start + dur {
            return true;
        }
    }
    if state
        .spell_cooldowns
        .values()
        .any(|cd| now < cd.start + cd.duration)
    {
        return true;
    }
    has_active_cooldown_widget(state, now)
}

pub(super) fn active_cooldown_widget_ids(state: &wow_ui_sim::lua_api::SimState) -> Vec<u64> {
    let now = state.clock_elapsed().as_secs_f64();
    state
        .widgets
        .cooldown_ids()
        .filter(|&id| is_visible_active_cooldown_widget(state, id, now))
        .collect()
}

/// Whether a cooldown needs the fast tick. Unix mode moves once per second,
/// so the idle heartbeat is enough for it.
fn has_active_cooldown_widget(state: &wow_ui_sim::lua_api::SimState, now: f64) -> bool {
    state.widgets.cooldown_ids().any(|id| {
        is_visible_active_cooldown_widget(state, id, now)
            && !state.widgets.get(id).is_some_and(|f| f.cooldown_unix)
    })
}

fn active_cooldown_steps(state: &wow_ui_sim::lua_api::SimState) -> ActiveCooldownSteps {
    let now = state.clock_elapsed().as_secs_f64();
    let step = |id| {
        let frame = state.widgets.get(id).filter(|f| f.cooldown_unix)?;
        Some(frame.cooldown_elapsed_since_start(now).to_bits())
    };
    let ids = active_cooldown_widget_ids(state).into_iter();
    ids.map(|id| (id, step(id))).collect()
}

fn is_visible_active_cooldown_widget(
    state: &wow_ui_sim::lua_api::SimState,
    id: u64,
    now: f64,
) -> bool {
    state
        .widgets
        .get(id)
        .is_some_and(|frame| is_active_cooldown_widget(frame, now))
        && state.widgets.is_ancestor_visible(id)
}

fn is_active_cooldown_widget(frame: &Frame, now: f64) -> bool {
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    // A paused one that is over still ends in the next tick.
    let changes = || frame.cooldown_paused_at.is_none() || frame.cooldown_progress(now).is_none();
    frame.cooldown_active && changes()
=======
    // A bling ends with a hide, so it needs the next update soon.
    if frame.cooldown_bling_end.is_some() {
        return true;
    }
    matches!(frame.widget_type, WidgetType::Cooldown)
        && !frame.cooldown_paused
        && frame.cooldown_duration > 0.0
        && frame.cooldown_elapsed_since_start(now) < frame.cooldown_duration
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

impl App {
    pub(super) fn is_finishing(&self) -> bool {
        self.completion.borrow().is_some()
    }

    pub(super) fn exit_requested(&self) -> bool {
        self.is_finishing() || self.env.borrow().state().borrow().simulator_exit_requested
    }

    pub(super) fn complete_session(&mut self) {
        if self.is_finishing() {
            return;
        }
        if !self.gui_initialization_complete.get()
            && self.env.borrow().is_ui_environment_usable()
            && self
                .saved_vars
                .as_ref()
                .is_some_and(|manager| !manager.registered_addons().is_empty())
        {
            self.record_completion(Err(
                "UI closed before startup initialization completed".into()
            ));
            return;
        }
        let result = self
            .env
            .borrow_mut()
            .finalize_session(&mut self.saved_vars)
            .map_err(|error| error.to_string());
        self.record_completion(result);
    }

    fn record_completion(&mut self, result: Result<(), String>) {
        match &result {
            Ok(()) => {
                wow_ui_sim::logging::eprintln_elapsed("[wow-sim] Session finalization succeeded")
            }
            Err(error) => wow_ui_sim::logging::eprintln_elapsed(&format!(
                "[wow-sim] Session finalization failed: {error}"
            )),
        }
        *self.completion.borrow_mut() = Some(result);
    }
}

#[cfg(test)]
#[path = "app_tests.rs"]
mod app_tests;

#[cfg(test)]
#[path = "app_session_tests.rs"]
mod app_session_tests;

#[cfg(test)]
#[path = "app_startup_proof_tests.rs"]
mod app_startup_proof_tests;
