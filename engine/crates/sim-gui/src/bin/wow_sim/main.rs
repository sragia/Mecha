mod addon_loading;
mod cache_texture;
mod class_spec;
#[cfg(test)]
mod exclusive_path_tests;
mod exec_lua;
#[cfg(feature = "gui")]
mod gui_commands;
mod saved_var_config;
mod startup;
mod startup_trace;
use cache_texture::run_cache_texture;
use clap::{Parser, Subcommand};
use startup::init_and_load;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;
use tracing_subscriber::EnvFilter;
use wow_ui_sim::edit_mode_store::EditModeStorage;
use wow_ui_sim::font::WowFontSystem;
use wow_ui_sim::logging;
use wow_ui_sim::lua_api::WowLuaEnv;
use wow_ui_sim::saved_variables::SavedVariablesManager;
use wow_ui_sim::screen::ScreenKind;

/// A load makes millions of small allocations, and the heap of Windows is slow at
/// those.
#[cfg(windows)]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[derive(Parser, Clone)]
#[command(name = "wow-sim", about = "WoW UI Simulator", version)]
struct Args {
    /// Skip loading WTF Lua SavedVariables (EditMode cache still loads)
    #[arg(long)]
    no_saved_vars: bool,

    /// Skip loading third-party addons
    #[arg(long)]
    no_addons: bool,

    /// Allow the installed UI version to differ from the configured source version
    #[arg(long, global = true)]
    allow_ui_version_mismatch: bool,

    /// Load third-party addons only from these roots (repeatable; replaces default discovery)
    #[arg(long, value_name = "DIR")]
    addons_path: Vec<PathBuf>,

    /// Writable session WTF directory for all simulator state (real WoW imports stay read-only)
    #[arg(long, value_name = "DIR", global = true)]
    session_wtf_path: Option<PathBuf>,

    /// Show debug borders and anchor points on all elements
    #[arg(long)]
    debug_elements: bool,

    /// Show red debug borders around all elements
    #[arg(long)]
    debug_borders: bool,

    /// Show green anchor points on all elements
    #[arg(long)]
    debug_anchors: bool,

    /// Milliseconds to simulate after firing startup events (for dump-tree/screenshot)
    #[arg(long, value_name = "MS")]
    delay: Option<u64>,

    /// Execute Lua code after startup (runs after first frame in GUI, after events in screenshot/dump-tree).
    /// Prefix with @ to load from file (e.g., --exec-lua @/tmp/debug.lua).
    #[arg(long, value_name = "CODE")]
    exec_lua: Option<String>,

    /// Select player class by name or one-based index before addons load.
    #[arg(long, value_name = "NAME|N")]
    class: Option<String>,

    /// Select specialization for the startup class by name or one-based index.
    #[arg(long, value_name = "NAME|N")]
    spec: Option<String>,

    /// Select player race by name or one-based simulator race-list index before addons load.
    #[arg(long, value_name = "NAME|N")]
    race: Option<String>,

    /// Run `--exec-lua` under secureenv (fenv retargeted via `mark_secure`).
    /// Handy for inspecting/setting secure-scope globals from an ad-hoc
    /// script without staging a TOC-annotated `.lua` file.
    #[arg(long)]
    exec_lua_secure: bool,

    /// Which top-level WoW screen to load.
    #[arg(long, value_enum, default_value_t = ScreenKind::Game, value_name = "SCREEN")]
    screen: ScreenKind,

    /// Compatibility alias for `--screen character-select`.
    #[arg(long, hide = true)]
    character_select: bool,

    /// Set the initial GUI client area and fixed game display in physical pixels.
    #[cfg(feature = "gui")]
    #[arg(long, value_name = "WIDTHxHEIGHT", value_parser = parse_window_size)]
    window_size: Option<(u32, u32)>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand, Clone)]
enum Commands {
    /// Load UI and dump frame tree (no GUI needed)
    DumpTree {
        #[arg(short, long)]
        filter: Option<String>,
        #[arg(long)]
        filter_key: Option<String>,
        #[arg(long)]
        visible_only: bool,
        #[arg(short, long)]
        verbose: bool,
        #[arg(long, default_value_t = 1600)]
        width: u32,
        #[arg(long, default_value_t = 1200)]
        height: u32,
    },

    /// Render UI to an image file (no GUI needed)
    #[cfg(feature = "gui")]
    Screenshot {
        #[arg(short, long, default_value = "screenshot.webp")]
        output: PathBuf,
        /// Save lossless PNG instead of lossy WebP
        #[arg(long)]
        png: bool,
        #[arg(long, default_value_t = 1600)]
        width: u32,
        #[arg(long, default_value_t = 1200)]
        height: u32,
        #[arg(short, long)]
        filter: Option<String>,
        #[arg(long, value_name = "WxH+X+Y")]
        crop: Option<String>,
        #[arg(long, value_name = "FILTER")]
        dump_tree: Option<Option<String>>,
        /// WebP quality, 1-100. Ignored with --png, which is written
        /// losslessly.
        #[arg(long, default_value_t = 15.0, value_name = "1-100")]
        quality: f32,
        /// UIParent scale, applied before the canvas size so the UI lays out
        /// for it the way the client does on a uiScale change. The client
        /// renders 1 UI unit as height/768 * uiScale pixels; 1440p at
        /// uiScale 0.9 is 1.6875. Above 1.0 the 2x atlas art is used, as the
        /// client does; WOW_SIM_HIRES_ATLASES=0/1 overrides that choice.
        #[arg(long, default_value_t = 1.0)]
        ui_scale: f32,
    },

    /// Show unique Lua errors as JSON (suppresses other output)
    LuaErrors,

    /// Run simulator self-tests (Wowless test suite)
    SelfTest {
        #[arg(long, default_value_t = 10000)]
        max_ticks: u32,
        #[arg(long)]
        categories: Option<String>,
    },

    /// Run test Lua files from Interface/AddOns/<name>/tests/ or Interface/TestAddOns/<name>/tests/
    RunTests {
        addon_name: String,
        /// Run only this test file.
        #[arg(long, value_name = "NAME")]
        file: Option<String>,
        /// Load the client once and run each test file in its own copy of it. The output, exit
        /// code and session of `<name>.lua` go to `<name>.log`, `.exit` and `.wtf` in this folder.
        #[arg(long, value_name = "FOLDER")]
        copies: Option<PathBuf>,
        /// How many copies run at a time.
        #[arg(long, default_value_t = 4, requires = "copies")]
        jobs: usize,
        /// Stop a copy after this many seconds.
        #[arg(long, value_name = "SECONDS", requires = "copies")]
        copy_timeout: Option<u64>,
    },

    /// Dump textures used by frames to disk (for debugging atlas crops)
    #[cfg(feature = "gui")]
    DumpTexture {
        #[arg(short, long, default_value = "/tmp/claude/textures")]
        output: PathBuf,
        #[arg(short, long)]
        filter: Option<String>,
        #[arg(long)]
        frame_filter: Option<String>,
    },

    /// Hidden regression helper: boot the GUI App headlessly and click named frames.
    #[cfg(feature = "gui")]
    #[command(hide = true)]
    HeadlessClickProbe {
        #[arg(value_parser = ["achievements", "talents", "mounts", "micromenu"])]
        panel: String,
        #[arg(long, default_value_t = 1024)]
        width: u32,
        #[arg(long, default_value_t = 768)]
        height: u32,
    },

    /// Resolve a WoW texture path through the CASC pipeline and pre-cache it on disk.
    ///
    /// Skips addon loading. Useful to extract a single texture (or retry a previously
    /// failed extraction) without launching the full simulator.
    CacheTexture {
        /// WoW texture path (backslash or forward slash; extension optional)
        path: String,
        /// Delete any existing `.missing` sentinel before retrying extraction
        #[arg(long)]
        force: bool,
    },
}

impl Args {
    fn resolve_session_wtf_path(&self) -> std::io::Result<PathBuf> {
        let path = self
            .session_wtf_path
            .clone()
            .unwrap_or_else(wow_ui_sim::paths::default_session_wtf_path);
        std::path::absolute(path)
    }

    fn effective_screen(&self) -> ScreenKind {
        if self.character_select {
            ScreenKind::CharacterSelect
        } else {
            self.screen
        }
    }

    /// Only the GUI session saves Edit Mode changes; subcommands read the copies.
    fn edit_mode_storage(&self) -> EditModeStorage {
        if self.command.is_none() {
            EditModeStorage::ReadWrite
        } else {
            EditModeStorage::ReadOnly
        }
    }

    fn is_test_command(&self) -> bool {
        matches!(
            self.command,
            Some(Commands::SelfTest { .. }) | Some(Commands::RunTests { .. })
        )
    }

    fn run_tests_addon(&self) -> Option<&str> {
        match &self.command {
            Some(Commands::RunTests { addon_name, .. }) => Some(addon_name),
            _ => None,
        }
    }

    fn read_addon_paths(&self) -> Vec<PathBuf> {
        let mut paths = wow_ui_sim::paths::find_addons_paths(&self.addons_path);
        let exclusive =
            !self.addons_path.is_empty() || wow_ui_sim::paths::exclusive_addons_path_enabled();
        if self.is_test_command() && !exclusive {
            paths.push(PathBuf::from(addon_loading::TEST_ADDONS_PATH));
        }
        wow_ui_sim::render::font::set_addon_font_roots(paths.clone());
        paths
    }

    fn skip_addons(&self) -> bool {
        self.no_addons
            || std::env::var("WOW_SIM_NO_ADDONS")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false)
    }
}

#[cfg(feature = "gui")]
fn parse_window_size(value: &str) -> Result<(u32, u32), &'static str> {
    let error = "expected WIDTHxHEIGHT with positive integer dimensions";
    let (width, height) = value.split_once(['x', 'X']).ok_or(error)?;
    let width = width.parse::<u32>().map_err(|_| error)?;
    let height = height.parse::<u32>().map_err(|_| error)?;
    if width == 0 || height == 0 {
        return Err(error);
    }
    Ok((width, height))
}

/// `WOW_SIM_END_WITH_STDIN=1`: end when standard input closes. The program that started this one
/// holds the other end, which closes however that program ends, so no client is left behind.
fn end_with_stdin() {
    use std::io::{ErrorKind, Read};
    if !std::env::var("WOW_SIM_END_WITH_STDIN").is_ok_and(|value| value == "1") {
        return;
    }
    std::thread::spawn(|| {
        let mut input = std::io::stdin().lock();
        let mut ignored = [0; 64];
        loop {
            match input.read(&mut ignored) {
                Ok(0) => std::process::exit(1),
                Err(error) if error.kind() != ErrorKind::Interrupted => std::process::exit(1),
                _ => {}
            }
        }
    });
}

fn main() {
    wow_ui_sim::stack::ensure_large_stack();
    end_with_stdin();
    startup_trace::print_process_started();
    startup_trace::apply_resource_limits();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();
    if let Err(error) = run_main() {
        report_fatal_error(error.as_ref());
        std::process::exit(1);
    }
}

fn set_cwd_to_exe_dir_for_gui_launch() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(parent) = exe.parent() else {
        return;
    };
    let _ = std::env::set_current_dir(parent);
}

fn run_main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    #[cfg(feature = "gui")]
    if args.window_size.is_some() && args.command.is_some() {
        return Err("--window-size is only available when opening the GUI".into());
    }
    let session_wtf_path = args.resolve_session_wtf_path()?;
    wow_ui_sim::ui_source::validate()?;
    wow_ui_sim::api_manifest::validate()?;
    set_cwd_to_exe_dir_for_gui_launch();
    #[cfg(feature = "casc")]
    {
        let settings = wow_ui_sim::install_paths::SettingsFile::platform_default();
        wow_ui_sim::asset_resolver_config::configure_casc_install_env(settings.as_ref());
    }
    wow_ui_sim::blizzard_ui_sync::set_allow_ui_version_mismatch(args.allow_ui_version_mismatch);
    let selection = class_spec::parse_selection(
        args.class.as_deref(),
        args.spec.as_deref(),
        args.race.as_deref(),
    )?;
    if let Some(Commands::CacheTexture { ref path, force }) = args.command {
        return run_cache_texture(path, force);
    }
    let screen = args.effective_screen();
    let saved_stdout = redirect_if_quiet(&args);
    // Screenshots choose their art when they apply their size, and windows when they get one.
    wow_ui_sim::atlas::select_atlases_for(1.0);
    #[cfg(feature = "gui")]
    if args.command.is_none() {
        let window_size = args.window_size;
        return gui_commands::run_gui(
            move || load_session(args, screen, session_wtf_path, selection, saved_stdout),
            window_size,
        );
    }
    dispatch_command(load_session(
        args,
        screen,
        session_wtf_path,
        selection,
        saved_stdout,
    )?)
}

fn load_session(
    args: Args,
    screen: wow_ui_sim::screen::ScreenKind,
    session_wtf_path: std::path::PathBuf,
    selection: Option<class_spec::Selection>,
    saved_stdout: Option<i32>,
) -> Result<CommandDispatch, Box<dyn std::error::Error>> {
    let init = init_and_load(&args, screen, session_wtf_path)?;
    #[cfg(feature = "gui")]
    let (env, font_system, saved_vars) = init;
    #[cfg(not(feature = "gui"))]
    let (env, _font_system, saved_vars) = init;

    let mut exec_lua = resolve_exec_lua(&args.exec_lua);
    if let Some(selection) = selection {
        class_spec::schedule_selection(&env, selection);
        if exec_lua.is_none() {
            exec_lua = Some(String::new());
        }
    }

    Ok(CommandDispatch {
        command: args.command,
        env,
        #[cfg(feature = "gui")]
        font_system,
        delay: args.delay,
        exec_lua,
        exec_lua_secure: args.exec_lua_secure,
        saved_stdout,
        saved_vars,
        #[cfg(feature = "gui")]
        debug_borders: args.debug_borders,
        #[cfg(feature = "gui")]
        debug_anchors: args.debug_anchors,
        #[cfg(feature = "gui")]
        debug_elements: args.debug_elements,
    })
}

fn redirect_if_quiet(args: &Args) -> Option<i32> {
    let quiet = matches!(
        args.command,
        Some(Commands::LuaErrors) | Some(Commands::SelfTest { .. })
    );
    if quiet {
        wow_ui_sim::lua_errors::redirect_stdout_to_stderr()
    } else {
        None
    }
}

fn apply_post_load_workarounds(env: &WowLuaEnv) {
    wow_ui_sim::logging::println_elapsed("[Startup] applying post-load workarounds");
    let post_load_started = Instant::now();
    env.apply_post_load_workarounds();
    wow_ui_sim::logging::println_elapsed(&format!(
        "[Startup] post-load workarounds complete in {:.2?}",
        post_load_started.elapsed()
    ));
}

fn restart_gc_after_bootstrap(env: &WowLuaEnv) {
    wow_ui_sim::logging::println_elapsed("[Startup] restarting GC after bootstrap");
    let gc_restart_started = Instant::now();
    env.gc_restart_after_bootstrap()
        .expect("post-bootstrap full_gc failed");
    wow_ui_sim::logging::println_elapsed(&format!(
        "[Startup] GC restart complete in {:.2?}",
        gc_restart_started.elapsed()
    ));
}

fn resolve_exec_lua(arg: &Option<String>) -> Option<String> {
    arg.as_ref().map(|s| {
        if let Some(path) = s.strip_prefix('@') {
            std::fs::read_to_string(path).unwrap_or_else(|e| {
                eprintln!("[exec-lua] Failed to read {path}: {e}");
                String::new()
            })
        } else {
            s.clone()
        }
    })
}

fn init_sound(args: &Args, env: &WowLuaEnv) {
    let skip = std::env::var("WOW_SIM_NO_SOUND")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let mut state = env.state().borrow_mut();
    // Only a window makes sound. Muted, it opens the audio device when `SetSound` unmutes it.
    if skip || args.command.is_some() {
        logging::println_elapsed("Sound muted");
        state.host_sound.muted = true;
        state.host_sound.available = true;
        return;
    }
    state.sound_manager = wow_ui_sim::sound::SoundManager::new();
    state.host_sound.available = state.sound_manager.is_some();
    logging::println_elapsed(if state.host_sound.available {
        "Sound initialized"
    } else {
        "Sound: no audio device available"
    });
}

fn init_environment(
    args: &Args,
    env: &WowLuaEnv,
    font_system: &Rc<RefCell<WowFontSystem>>,
) -> Result<(), Box<dyn std::error::Error>> {
    logging::init_process_start_time(env.state().borrow().start_time);
    let has_window = args.command.is_none();
    env.state().borrow_mut().start_session_clock(has_window);
    env.set_font_system(Rc::clone(font_system));
    init_sound(args, env);
    {
        let mut state = env.state().borrow_mut();
        let mut addon_base_paths =
            vec![runtime_blizzard_ui_addons_path_with_setup().map_err(startup_blizzard_ui_help)?];
        addon_base_paths.extend(args.read_addon_paths());
        state.addon_base_paths = addon_base_paths;
    }
    wow_ui_sim::xml::register_intrinsic_templates();
    Ok(())
}

fn runtime_blizzard_ui_addons_path_with_setup() -> wow_ui_sim::Result<PathBuf> {
    if let Some(path) = wow_ui_sim::blizzard_ui_sync::cached_blizzard_ui_addons_path() {
        return Ok(path);
    }

    let path = wow_ui_sim::blizzard_ui_sync::default_cache_addons_path()?;
    recover_missing_blizzard_ui_addons_path(wow_ui_sim::Error::Other(format!(
        "missing or stale Blizzard UI cache for {:?} profile at {}",
        wow_ui_sim::client_profile::ACTIVE,
        path.display()
    )))
}

#[cfg(test)]
fn recover_missing_blizzard_ui_addons_path(
    missing_cache_error: wow_ui_sim::Error,
) -> wow_ui_sim::Result<PathBuf> {
    use wow_ui_sim::client_profile::{ACTIVE, ClientProfile};

    let index = match ACTIVE {
        ClientProfile::Retail => Some(include_str!(
            "../../../../../data/blizzard-ui-builds/retail.json"
        )),
        ClientProfile::Ptr => Some(include_str!(
            "../../../../../data/blizzard-ui-builds/ptr.json"
        )),
        _ => None,
    };
    let expected_pin = match index {
        Some(index) => {
            let index: serde_json::Value = serde_json::from_str(index).map_err(|cause| {
                wow_ui_sim::Error::Other(format!("read expected UI pin: {cause}"))
            })?;
            index["version"]
                .as_str()
                .ok_or_else(|| wow_ui_sim::Error::Other("UI pin has no version".into()))?
                .to_owned()
        }
        None => format!("{ACTIVE:?} profile manifest"),
    };
    Err(wow_ui_sim::Error::Other(format!(
        "{missing_cache_error}; expected pin {expected_pin}; automatic Blizzard UI sync is disabled in tests; prepare the cache with `wow-cli casc sync-blizzard-ui` before testing"
    )))
}

#[cfg(not(test))]
fn recover_missing_blizzard_ui_addons_path(
    _missing_cache_error: wow_ui_sim::Error,
) -> wow_ui_sim::Result<PathBuf> {
    logging::println_elapsed("Blizzard UI source missing; syncing Blizzard UI from CASC");
    // Preserve the typed sync error so startup_blizzard_ui_help can pick a
    // tailored message for WowInstallNotFound / BlizzardUiPartial.
    wow_ui_sim::blizzard_ui_sync::sync_blizzard_ui()?;
    wow_ui_sim::paths::default_blizzard_ui_addons_path()
}

fn startup_blizzard_ui_help(error: wow_ui_sim::Error) -> Box<dyn std::error::Error> {
    let message = match &error {
        wow_ui_sim::Error::WowInstallNotFound => format!(
            "Could not find a World of Warcraft installation.\n\n\
             wow-ui-sim needs a local WoW install to load Blizzard UI files via CASC.\n\n\
             Fix:\n  \
             - Install WoW via the Battle.net launcher, OR\n  \
             - Set WOW_INSTALL_PATH to your WoW directory before launching wow-ui-sim, OR\n  \
             - Add the WoW directory to {}.\n\n\
             wow-ui-sim stores the resolved path there, so later launches do not need the variable.\n\n\
             On Windows, the Battle.net Agent product.db is consulted before default paths.\n\n\
             Default search paths include /Applications/World of Warcraft (macOS), \
             C:\\Program Files (x86)\\World of Warcraft (Windows), and common Wine/Lutris locations on Linux.",
            install_path_settings_hint()
        ),
        wow_ui_sim::Error::BlizzardUiPartial {
            missing,
            total,
            last_error,
        } => format!(
            "Your WoW install appears incomplete: {missing} of {total} required files could not be extracted from CASC.\n\
             First missing entry: {last_error}\n\n\
             This usually means your WoW install is partially downloaded or stuck on an older build.\n\n\
             Fix:\n  \
             1. Open Battle.net\n  \
             2. Click the gear icon next to 'Play' on World of Warcraft\n  \
             3. Choose 'Scan and Repair'\n  \
             4. Re-launch wow-ui-sim after the repair completes."
        ),
        _ => format!(
            "{error}\n\nThe simulator stores Blizzard UI source in ~/.cache/wow-ui-sim/blizzard-ui/<profile>/AddOns and syncs the profile's configured source automatically. Wrath uses its pinned Gethe source; CASC-backed profiles require a WoW install or WOW_INSTALL_PATH/WOW_DATA_PATH. Run `wow-cli casc sync-blizzard-ui` to populate the active profile cache."
        ),
    };
    Box::<dyn std::error::Error>::from(message)
}

fn install_path_settings_hint() -> String {
    #[cfg(feature = "casc")]
    let product = wow_ui_sim::asset_resolver_config::active_profile_casc_product();
    #[cfg(not(feature = "casc"))]
    let product = "wow";
    wow_ui_sim::install_paths::settings_hint(product)
}

fn report_fatal_error(error: &dyn std::error::Error) {
    eprintln!("{error}");
    if std::env::var_os("WOW_SIM_NO_ERROR_DIALOG").is_some() {
        return;
    }
    #[cfg(all(windows, feature = "gui"))]
    show_windows_error_message(&error.to_string());
    #[cfg(all(target_os = "macos", feature = "gui"))]
    show_macos_error_message(&error.to_string());
    #[cfg(all(target_os = "linux", feature = "gui"))]
    show_linux_error_message(&error.to_string());
}

#[cfg(all(target_os = "macos", feature = "gui"))]
fn show_macos_error_message(message: &str) {
    // osascript is preinstalled on every macOS. Escape backslashes and
    // double quotes so the AppleScript string literal stays well-formed.
    let escaped = message.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!(
        "display alert \"wow-ui-sim startup error\" message \"{escaped}\" as critical buttons {{\"OK\"}}"
    );
    let _ = std::process::Command::new("osascript")
        .arg("-e")
        .arg(&script)
        .status();
}

#[cfg(all(target_os = "linux", feature = "gui"))]
fn show_linux_error_message(message: &str) {
    // Try zenity (GNOME), then kdialog (KDE), then xmessage. Any of these
    // may be missing on a minimal install; failing silently is fine because
    // stderr already carries the message.
    let title = "wow-ui-sim startup error";
    let attempts: &[(&str, &[&str])] = &[
        (
            "zenity",
            &[
                "--error",
                "--no-markup",
                "--title",
                title,
                "--text",
                message,
            ],
        ),
        ("kdialog", &["--error", message, "--title", title]),
        ("xmessage", &["-center", message]),
    ];
    for (cmd, args) in attempts {
        if std::process::Command::new(cmd)
            .args(*args)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            return;
        }
    }
}

#[cfg(all(windows, feature = "gui"))]
fn show_windows_error_message(message: &str) {
    use winapi::um::winuser::{MB_ICONERROR, MB_OK, MessageBoxW};

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let title = wide("wow-ui-sim startup error");
    let body = wide(message);
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            body.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

use wow_ui_sim::addon_tests::{Copies, TestRun, run_addon_tests};
use wow_ui_sim::startup::{apply_delay_with_tick, run_extra_update_ticks, settle_headless_startup};

struct CommandDispatch {
    command: Option<Commands>,
    env: WowLuaEnv,
    #[cfg(feature = "gui")]
    font_system: Rc<RefCell<WowFontSystem>>,
    delay: Option<u64>,
    exec_lua: Option<String>,
    exec_lua_secure: bool,
    saved_stdout: Option<i32>,
    saved_vars: Option<SavedVariablesManager>,
    #[cfg(feature = "gui")]
    debug_borders: bool,
    #[cfg(feature = "gui")]
    debug_anchors: bool,
    #[cfg(feature = "gui")]
    debug_elements: bool,
}

#[cfg(feature = "gui")]
impl CommandDispatch {
    fn debug_options(&self) -> sim_gui::iced_app::DebugOptions {
        sim_gui::iced_app::DebugOptions {
            borders: self.debug_borders || self.debug_elements,
            anchors: self.debug_anchors || self.debug_elements,
        }
    }
}

fn dispatch_command(mut dispatch: CommandDispatch) -> Result<(), Box<dyn std::error::Error>> {
    match dispatch.command {
        Some(Commands::DumpTree { .. }) => dispatch_dump_tree(dispatch),
        #[cfg(feature = "gui")]
        Some(Commands::Screenshot { .. }) => gui_commands::dispatch_screenshot(dispatch),
        Some(Commands::LuaErrors) => run_lua_errors(&mut dispatch),
        Some(Commands::SelfTest {
            max_ticks,
            ref categories,
        }) => run_self_test(&dispatch, max_ticks, categories.as_deref()),
        Some(Commands::RunTests {
            ref addon_name,
            ref file,
            ref copies,
            jobs,
            copy_timeout,
        }) => {
            settle_headless_startup(&dispatch.env);
            let copies = copies.as_ref().map(|folder| Copies {
                folder,
                jobs,
                timeout: copy_timeout.map(std::time::Duration::from_secs),
            });
            let run = TestRun {
                addon_name,
                only: file.as_deref(),
                exec_lua: dispatch.exec_lua.as_deref(),
                exec_lua_secure: dispatch.exec_lua_secure,
            };
            let code = run_addon_tests(&dispatch.env, &run, copies.as_ref())?;
            dispatch.env.exit_process(code);
        }
        #[cfg(feature = "gui")]
        Some(Commands::DumpTexture { .. }) => gui_commands::dispatch_dump_texture(dispatch),
        #[cfg(feature = "gui")]
        Some(Commands::HeadlessClickProbe { .. }) => {
            gui_commands::dispatch_headless_click_probe(dispatch)?
        }
        Some(Commands::CacheTexture { .. }) => {
            unreachable!("CacheTexture is handled before init_and_load");
        }
        #[cfg(feature = "gui")]
        None => unreachable!("the window is opened before its UI is loaded"),
        #[cfg(not(feature = "gui"))]
        None => {
            eprintln!("GUI not available (compiled without 'gui' feature).");
            std::process::exit(1);
        }
    }
    Ok(())
}

fn dispatch_dump_tree(mut dispatch: CommandDispatch) {
    let Some(Commands::DumpTree {
        filter,
        filter_key,
        visible_only,
        verbose,
        ..
    }) = dispatch.command
    else {
        unreachable!("dispatch_dump_tree only fires for Commands::DumpTree");
    };
    run_dump_tree(
        &mut dispatch.env,
        &mut dispatch.saved_vars,
        DumpTreeCommand {
            filter,
            filter_key,
            visible_only,
            verbose,
            delay: dispatch.delay,
            exec_lua: dispatch.exec_lua.as_deref(),
            exec_lua_secure: dispatch.exec_lua_secure,
        },
    );
    dispatch.env.exit_process(0);
}

fn run_lua_errors(dispatch: &mut CommandDispatch) {
    let clean = wow_ui_sim::lua_errors::run_lua_errors(
        &mut dispatch.env,
        &mut dispatch.saved_vars,
        dispatch.saved_stdout,
        dispatch.exec_lua.as_deref(),
        dispatch.exec_lua_secure,
    );
    if !clean {
        std::process::exit(1);
    }
}

fn run_self_test(dispatch: &CommandDispatch, max_ticks: u32, categories: Option<&str>) {
    if let Some(c) = categories {
        wow_ui_sim::self_test::inject_category_filter(&dispatch.env, c);
    }
    wow_ui_sim::self_test::run_startup(&dispatch.env);
    wow_ui_sim::self_test::run_test(
        &dispatch.env,
        max_ticks,
        dispatch.exec_lua.as_deref(),
        dispatch.exec_lua_secure,
        dispatch.saved_stdout,
    );
}

struct DumpTreeCommand<'a> {
    filter: Option<String>,
    filter_key: Option<String>,
    visible_only: bool,
    verbose: bool,
    delay: Option<u64>,
    exec_lua: Option<&'a str>,
    exec_lua_secure: bool,
}

fn run_dump_tree(
    env: &mut WowLuaEnv,
    saved_vars: &mut Option<SavedVariablesManager>,
    command: DumpTreeCommand<'_>,
) {
    settle_headless_startup(env);
    env.service_headless_ui_transition(saved_vars)
        .expect("dump-tree startup UI transition failed");
    apply_delay_with_tick(env, command.delay);
    env.service_headless_ui_transition(saved_vars)
        .expect("dump-tree delay UI transition failed");
    if let Some(code) = command.exec_lua {
        let code = exec_lua::wrap_headless_exec_lua(code);
        if let Err(e) = env.exec_maybe_secure(&code, command.exec_lua_secure) {
            eprintln!("[exec-lua] error: {e}");
        }
    }
    env.service_headless_ui_transition(saved_vars)
        .expect("dump-tree script UI transition failed");
    run_extra_update_ticks(env, 3);
    env.service_headless_ui_transition(saved_vars)
        .expect("dump-tree timer UI transition failed");
    update_dump_layout_rects(env);
    print_dump_tree(env, &command);
}

fn print_dump_tree(env: &WowLuaEnv, command: &DumpTreeCommand<'_>) {
    let state = env.state().borrow();
    let addon_names: Vec<String> = state.addons.iter().map(|a| a.folder_name.clone()).collect();
    wow_ui_sim::dump::print_frame_tree(
        &state.widgets,
        &addon_names,
        command.filter.as_deref(),
        command.filter_key.as_deref(),
        command.visible_only,
        command.verbose,
        state.screen_width,
        state.screen_height,
    );
}

#[cfg(feature = "gui")]
fn update_dump_layout_rects(env: &WowLuaEnv) {
    let mut font_system = wow_ui_sim::render::font::WowFontSystem::new();
    let mut state = env.state().borrow_mut();
    sim_gui::iced_app::tooltip::prepare_tooltip_layout(&mut state, &mut font_system);
}

#[cfg(not(feature = "gui"))]
fn update_dump_layout_rects(env: &WowLuaEnv) {
    let mut state = env.state().borrow_mut();
    state.load_texture_files();
    state.ensure_layout_rects();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_gui_session_saves_edit_mode_changes() {
        let storage = |argv: &[&str]| {
            Args::try_parse_from(argv)
                .expect("parse the command line")
                .edit_mode_storage()
        };
        assert_eq!(storage(&["wow-sim"]), EditModeStorage::ReadWrite);
        for argv in [
            ["wow-sim", "dump-tree"].as_slice(),
            &["wow-sim", "lua-errors"],
            &["wow-sim", "self-test"],
            &["wow-sim", "run-tests", "Probe"],
            #[cfg(feature = "gui")]
            &["wow-sim", "screenshot"],
        ] {
            assert_eq!(storage(argv), EditModeStorage::ReadOnly, "{argv:?}");
        }
    }

    #[test]
    fn session_wtf_path_is_optional_and_accepts_subcommand_placement() {
        let args = Args::try_parse_from(["wow-sim", "dump-tree"]).unwrap();
        assert!(args.session_wtf_path.is_none());
        for argv in [
            ["wow-sim", "--session-wtf-path", "session-data", "dump-tree"],
            ["wow-sim", "dump-tree", "--session-wtf-path", "session-data"],
        ] {
            let args = Args::try_parse_from(argv).unwrap();
            assert_eq!(args.session_wtf_path, Some(PathBuf::from("session-data")));
            assert!(matches!(args.command, Some(Commands::DumpTree { .. })));
        }
        assert!(Args::try_parse_from(["wow-sim", "--session-wtf-path"]).is_err());
    }

    #[test]
    fn session_wtf_path_resolves_against_the_launch_directory_without_creating_it() {
        let relative = format!("session-wtf-{}-not-created", std::process::id());
        let expected = std::env::current_dir().unwrap().join(&relative);
        let args = Args::try_parse_from(["wow-sim", "--session-wtf-path", &relative]).unwrap();
        assert_eq!(args.resolve_session_wtf_path().unwrap(), expected);
        assert!(!expected.exists());

        let args = Args::try_parse_from([
            std::ffi::OsStr::new("wow-sim"),
            std::ffi::OsStr::new("--session-wtf-path"),
            expected.as_os_str(),
        ])
        .unwrap();
        assert_eq!(args.resolve_session_wtf_path().unwrap(), expected);
    }

    #[test]
    fn session_wtf_path_defaults_to_platform_storage() {
        let args = Args::try_parse_from(["wow-sim", "dump-tree"]).unwrap();
        assert_eq!(
            args.resolve_session_wtf_path().unwrap(),
            std::path::absolute(wow_ui_sim::paths::default_session_wtf_path()).unwrap()
        );
    }
    use clap::Parser;

    #[test]
    fn ui_version_mismatch_requires_explicit_opt_out() {
        let strict = Args::try_parse_from(["wow-sim", "dump-tree"]).unwrap();
        assert!(!strict.allow_ui_version_mismatch);
        for argv in [
            ["wow-sim", "--allow-ui-version-mismatch", "dump-tree"],
            ["wow-sim", "dump-tree", "--allow-ui-version-mismatch"],
        ] {
            let opted_in = Args::try_parse_from(argv).unwrap();
            assert!(opted_in.allow_ui_version_mismatch);
        }
    }

    // Camelot exposes one class-level specialization per class (forever_talents/specializations.rs).
    #[cfg(feature = "client-wowforever")]
    const MAGE_SPEC: &str = "Mage";
    #[cfg(not(feature = "client-wowforever"))]
    const MAGE_SPEC: &str = "Fire";

    #[test]
    fn race_flag_parses_alone_and_with_class_and_spec() {
        let args = Args::try_parse_from(["wow-sim", "dump-tree"]).unwrap();
        assert!(args.race.is_none());
        let mut with_class = vec!["wow-sim", "--class", "Mage", "--race", "NightElf"];
        // Wrath, Era and Anniversary reject --spec.
        if class_spec::profile_supports_spec(wow_ui_sim::client_profile::ACTIVE) {
            with_class.extend(["--spec", MAGE_SPEC]);
        }
        with_class.push("dump-tree");
        for argv in [
            vec!["wow-sim", "--race", "Orc", "dump-tree"],
            with_class,
            vec!["wow-sim", "--race", "4", "dump-tree"],
        ] {
            let args = Args::try_parse_from(argv).unwrap();
            assert!(args.race.is_some());
            assert!(
                class_spec::parse_selection(
                    args.class.as_deref(),
                    args.spec.as_deref(),
                    args.race.as_deref(),
                )
                .unwrap()
                .is_some()
            );
        }
    }

    #[test]
    fn reload_ui_dump_owner_observes_fresh_environment() {
        let mut env = WowLuaEnv::new().unwrap();
        run_dump_tree(
            &mut env,
            &mut None,
            DumpTreeCommand {
                filter: Some("ReloadOldFrame".to_string()),
                filter_key: None,
                visible_only: false,
                verbose: false,
                delay: None,
                exec_lua: Some(
                    "reload_sentinel = true; CreateFrame('Frame', 'ReloadOldFrame'); ReloadUI()",
                ),
                exec_lua_secure: false,
            },
        );
        assert!(
            env.eval::<bool>("return reload_sentinel == nil and ReloadOldFrame == nil")
                .unwrap(),
            "dump-tree must service reload before observing the frame tree"
        );
    }

    #[test]
    fn reload_ui_lua_errors_owner_observes_fresh_environment() {
        let mut env = WowLuaEnv::new().unwrap();
        wow_ui_sim::lua_errors::run_lua_errors(
            &mut env,
            &mut None,
            None,
            Some("reload_sentinel = true; ReloadUI()"),
            false,
        );
        assert!(
            env.eval::<bool>("return reload_sentinel == nil").unwrap(),
            "lua-errors must service reload before collecting output"
        );
    }

    #[cfg(feature = "gui")]
    #[test]
    fn screenshot_png_selection_preserves_defaults() {
        for png in [false, true] {
            let mut argv = vec!["wow-sim", "screenshot"];
            if png {
                argv.push("--png");
            }
            let args = Args::try_parse_from(argv).unwrap();
            let Some(Commands::Screenshot {
                output,
                width,
                height,
                png: selected,
                ..
            }) = args.command
            else {
                panic!("expected screenshot command");
            };
            assert_eq!(selected, png);
            assert_eq!(output, PathBuf::from("screenshot.webp"));
            assert_eq!((width, height), (1600, 1200));
        }
    }

    #[test]
    fn legacy_character_select_flag_maps_to_character_select_screen() {
        let args = Args::try_parse_from(["wow-sim", "--character-select"])
            .expect("legacy character-select flag should parse");
        assert_eq!(args.effective_screen(), ScreenKind::CharacterSelect);
    }

    #[test]
    fn hires_atlases_follow_the_ui_scale_unless_overridden() {
        use wow_ui_sim::atlas::hires_atlases_wanted;
        assert!(!hires_atlases_wanted(1.0, None));
        assert!(hires_atlases_wanted(1.6875, None));
        assert!(!hires_atlases_wanted(1.6875, Some("0")));
        assert!(hires_atlases_wanted(1.0, Some("1")));
        assert!(hires_atlases_wanted(1.25, Some("garbage")));
    }

    #[cfg(feature = "gui")]
    #[test]
    fn screenshot_size_and_ui_scale_select_hires_atlases() {
        let mut env = WowLuaEnv::new().unwrap();
        // 1200 pixels at the client's automatic 0.64 is one pixel per unit.
        let cases = [
            ("768", "1", false),
            ("1200", "1", false),
            ("1080", "1", true),
        ];
        for (height, ui_scale, hires) in cases.into_iter().chain([("768", "1.6875", true)]) {
            gui_commands::prepare_display(
                &mut env,
                1600,
                height.parse().unwrap(),
                ui_scale.parse().unwrap(),
            );
            assert_eq!(
                wow_ui_sim::atlas::prefer_hires_atlases(),
                hires,
                "{height} at {ui_scale}"
            );
        }
    }

    #[cfg(feature = "gui")]
    #[test]
    fn screenshot_ui_scale_parses_and_defaults_to_one() {
        let args = Args::try_parse_from(["wow-sim", "screenshot", "--ui-scale", "1.6875"])
            .expect("screenshot --ui-scale should parse");
        let Some(Commands::Screenshot { ui_scale, .. }) = args.command else {
            panic!("expected the screenshot subcommand");
        };
        assert_eq!(ui_scale, 1.6875);

        let args =
            Args::try_parse_from(["wow-sim", "screenshot"]).expect("screenshot should parse");
        let Some(Commands::Screenshot { ui_scale, .. }) = args.command else {
            panic!("expected the screenshot subcommand");
        };
        assert_eq!(ui_scale, 1.0);
    }

    #[test]
    fn explicit_screen_still_parses_character_select() {
        let args = Args::try_parse_from(["wow-sim", "--screen", "character-select"])
            .expect("screen option should parse character-select");
        assert_eq!(args.effective_screen(), ScreenKind::CharacterSelect);
    }

    #[test]
    fn explicit_screen_parses_character_create() {
        let args = Args::try_parse_from(["wow-sim", "--screen", "character-create"])
            .expect("screen option should parse character-create");
        assert_eq!(args.effective_screen(), ScreenKind::CharacterCreate);
    }

    #[cfg(feature = "gui")]
    #[test]
    fn debug_elements_enable_borders_and_anchors() {
        let env = WowLuaEnv::new().expect("failed to create Lua env");
        let dispatch = CommandDispatch {
            command: None,
            env,
            font_system: Rc::new(RefCell::new(WowFontSystem::new())),
            delay: None,
            exec_lua: None,
            exec_lua_secure: false,
            saved_stdout: None,
            saved_vars: None,
            debug_borders: false,
            debug_anchors: false,
            debug_elements: true,
        };

        let debug = dispatch.debug_options();
        assert!(debug.borders);
        assert!(debug.anchors);
    }
}
