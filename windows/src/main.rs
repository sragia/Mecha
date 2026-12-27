//! The Windows home of the control window. The window itself is the page in panel/, the same as on
//! macOS. This app starts the backend, carries its messages, and does what a page cannot: its own
//! icon and place in the taskbar, folders dropped on it, the system's dialogs, and coming to the front.
#![windows_subsystem = "windows"]

mod backend;
mod instance;
mod system;

use std::borrow::Cow;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::time::Duration;

use serde_json::{Value, json};
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows, WindowExtWindows};
use tao::window::{Icon, Theme, Window, WindowBuilder};
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Deferral, ICoreWebView2ScriptDialogOpeningEventArgs};
use wry::http::Response;
use wry::{DragDropEvent, NewWindowResponse, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

use backend::Backend;

/// The page talks to the same object as in the macOS app. The menu of a browser is of use only for text.
const PAGE_SETUP: &str = r"
Object.defineProperty(window, 'webkit', { value: { messageHandlers: { mecha: {
  postMessage: (message) => window.ipc.postMessage(JSON.stringify(message)),
} } } });
addEventListener('contextmenu', (event) => {
  if (!event.target.closest?.('input, textarea') && !String(getSelection())) event.preventDefault();
});
";
const ORIGIN: &str = "http://mecha.localhost/";
const QUIT_LIMIT: Duration = Duration::from_secs(30);
/// The window appears with its content. When that takes this long, it appears without.
const SHOW_LIMIT: Duration = Duration::from_secs(3);

pub enum Message {
    /// A line from the backend.
    Line(String),
    /// The backend has ended.
    Lost,
    /// A message from the page.
    Page(String),
    Title(String),
    /// Another start of Mecha wants this one, with these folders. It waits for the answer.
    Open(Vec<PathBuf>, Sender<()>),
    /// Files that were dropped or chosen, for this function of the page.
    Files(&'static str, Vec<PathBuf>),
    /// The page asks with confirm(), and the answer.
    Ask,
    Answer(bool),
    Show,
    Finish,
}

type Question = Rc<RefCell<Option<(ICoreWebView2ScriptDialogOpeningEventArgs, ICoreWebView2Deferral)>>>;

fn main() {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let attached = arguments.iter().any(|argument| argument == "--attached");
    let folders: Vec<PathBuf> = arguments
        .iter()
        .filter(|argument| *argument != "--attached")
        .map(|argument| std::path::absolute(argument).unwrap_or_else(|_| argument.into()))
        .collect();
    let first = if attached { None } else { Some(instance::claim(&folders)) };

    let events: EventLoop<Message> = EventLoopBuilder::with_user_event().build();
    let proxy = events.create_proxy();
    if let Some(first) = first {
        first.listen(proxy.clone());
    }
    let mut app = match App::new(&events, attached, &folders) {
        Ok(app) => app,
        Err(problem) => {
            system::alert(&problem);
            std::process::exit(1);
        }
    };
    send_later(&proxy, SHOW_LIMIT, Message::Show);
    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => app.paint_caption(),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => app.close(),
            Event::WindowEvent { event: WindowEvent::ThemeChanged(_), .. } => app.paint_caption(),
            Event::UserEvent(message) => app.receive(message),
            _ => {}
        }
        if app.is_done {
            *flow = ControlFlow::Exit;
        }
    });
}

fn send_later(proxy: &EventLoopProxy<Message>, after: Duration, message: Message) {
    let proxy = proxy.clone();
    std::thread::spawn(move || {
        std::thread::sleep(after);
        let _ = proxy.send_event(message);
    });
}

struct App {
    web: WebView,
    window: Window,
    _context: WebContext,
    proxy: EventLoopProxy<Message>,
    backend: Backend,
    place: PathBuf,
    question: Question,
    /// The page listens from `ready` on; what arrives earlier waits here.
    early: Option<Vec<String>>,
    /// The process of the game window.
    game: u32,
    is_shown: bool,
    is_quitting: bool,
    is_done: bool,
    /// Starts of Mecha that came while this one was closing. They go on when it has ended.
    late: Vec<Sender<()>>,
}

impl App {
    fn new(events: &EventLoop<Message>, attached: bool, folders: &[PathBuf]) -> Result<Self, String> {
        let root = backend::root()?;
        let proxy = events.create_proxy();
        let cache = system::cache();
        let _ = std::fs::create_dir_all(&cache);
        let place = cache.join("window.json");
        let window = WindowBuilder::new()
            .with_title("Mecha")
            .with_inner_size(LogicalSize::new(960.0, 720.0))
            .with_min_inner_size(LogicalSize::new(380.0, 420.0))
            .with_window_icon(Icon::from_resource(1, None).ok())
            .with_taskbar_icon(Icon::from_resource(1, Some((256, 256).into())).ok())
            .with_visible(false)
            .build(events)
            .map_err(|error| format!("The window could not be opened.\n\n{error}"))?;
        system::restore_place(window.hwnd(), &place);

        let mut context = WebContext::new(Some(cache.join("webview")));
        let web = build_page(&window, &mut context, &proxy, root.join("panel"))
            .map_err(|error| format!("The window needs Microsoft Edge WebView2, which could not be started.\n\n{error}"))?;
        let question = Question::default();
        ask_with_system_dialog(&web, &proxy, &question).map_err(|error| error.to_string())?;

        let backend = if attached { Backend::attached(&proxy) } else { Backend::launch(&root, &cache, &proxy)? };
        let mut app = Self {
            web, window, _context: context, proxy, backend, place, question,
            early: Some(Vec::new()), game: 0, is_shown: false, is_quitting: false, is_done: false, late: Vec::new(),
        };
        app.give("mechaOpen", folders);
        Ok(app)
    }

    fn receive(&mut self, message: Message) {
        match message {
            Message::Line(line) if line.starts_with(r#"{"type":"bye""#) => self.is_done = true,
            Message::Line(line) if line.starts_with(r#"{"type":"front""#) => self.come_to_front(),
            Message::Line(line) => self.tell("mechaReceive", &line),
            Message::Lost if self.is_quitting => self.is_done = true,
            Message::Lost => self.tell("mechaLost", ""),
            Message::Page(text) => self.page_says(&text),
            Message::Title(title) => self.window.set_title(&title),
            Message::Open(_, answer) if self.is_quitting => self.late.push(answer),
            Message::Open(folders, answer) => {
                self.come_to_front();
                self.give("mechaOpen", &folders);
                let _ = answer.send(());
            }
            Message::Files(function, files) => self.give(function, &files),
            Message::Ask => self.ask(),
            Message::Answer(yes) => self.answer(yes),
            Message::Show => self.show(),
            Message::Finish => self.is_done = true,
        }
    }

    /// Calls a function of the page. `json` is valid JSON, which is also a JavaScript expression.
    fn tell(&mut self, function: &str, json: &str) {
        let call = format!("{function}({json})");
        match &mut self.early {
            Some(early) => early.push(call),
            None => drop(self.web.evaluate_script(&call)),
        }
    }

    fn give(&mut self, function: &str, files: &[PathBuf]) {
        if !files.is_empty() {
            let names: Vec<_> = files.iter().map(|file| file.to_string_lossy()).collect();
            self.tell(function, &json!(names).to_string());
        }
    }

    fn page_says(&mut self, text: &str) {
        let Ok(message) = serde_json::from_str::<Value>(text) else { return };
        let value = &message["value"];
        match message["native"].as_str() {
            None => self.backend.send(text),
            Some("ready") => {
                for call in self.early.take().unwrap_or_default() {
                    let _ = self.web.evaluate_script(&call);
                }
                self.show();
            }
            Some("copy") => system::copy(self.window.hwnd(), value.as_str().unwrap_or_default()),
            Some("chooseFolder") => {
                let function = if value == "mechaAdd" { "mechaAdd" } else { "mechaOpen" };
                self.choose(function, |dialog| dialog.set_title("Choose an addon folder").pick_folders());
            }
            Some("chooseImage") => self.choose("mechaBackground", |dialog| {
                dialog.set_title("Choose a background for the game window").add_filter("Pictures", &["png", "jpg", "jpeg"]).pick_file().map(|file| vec![file])
            }),
            Some("game") => self.game = value.as_u64().and_then(|pid| u32::try_from(pid).ok()).unwrap_or(0),
            Some("showGame") => system::allow_to_front(self.game),
            Some(_) => {}
        }
    }

    /// Dialogs run beside the window, so that it goes on showing what the game says.
    fn choose(&self, function: &'static str, pick: impl FnOnce(rfd::FileDialog) -> Option<Vec<PathBuf>> + Send + 'static) {
        let dialog = rfd::FileDialog::new().set_parent(&self.window);
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            if let Some(files) = pick(dialog) {
                let _ = proxy.send_event(Message::Files(function, files));
            }
        });
    }

    fn ask(&self) {
        let text = self.question.borrow().as_ref().map(|(question, _)| system::question_text(question)).unwrap_or_default();
        let dialog = rfd::MessageDialog::new()
            .set_parent(&self.window)
            .set_title("Mecha")
            .set_level(rfd::MessageLevel::Warning)
            .set_buttons(rfd::MessageButtons::OkCancel)
            .set_description(text);
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let _ = proxy.send_event(Message::Answer(dialog.show() == rfd::MessageDialogResult::Ok));
        });
    }

    fn answer(&self, yes: bool) {
        let Some((question, deferral)) = self.question.borrow_mut().take() else { return };
        // SAFETY: both belong to the question that the page still waits for, on the thread of the window.
        unsafe {
            if yes {
                let _ = question.Accept();
            }
            let _ = deferral.Complete();
        }
    }

    fn show(&mut self) {
        if self.is_shown || self.is_quitting {
            return;
        }
        self.is_shown = true;
        self.window.set_visible(true);
        if system::was_maximized(&self.place) {
            self.window.set_maximized(true);
        }
        self.window.set_focus();
        let _ = self.web.focus();
    }

    fn come_to_front(&mut self) {
        self.show();
        self.window.set_minimized(false);
        self.window.set_focus();
    }

    /// Goes away at once, and ends when the game has saved its settings: the backend says "bye", or ends.
    fn close(&mut self) {
        if self.is_quitting {
            return;
        }
        system::save_place(self.window.hwnd(), &self.place);
        self.is_quitting = true;
        self.window.set_visible(false);
        self.backend.send(r#"{"id":"quit","command":"quit"}"#);
        send_later(&self.proxy, QUIT_LIMIT, Message::Finish);
        if self.backend.is_gone() {
            self.is_done = true;
        }
    }

    /// The title bar in the colour of the page, --base in panel.css.
    fn paint_caption(&self) {
        let colour = if self.window.theme() == Theme::Dark { [0x1f, 0x21, 0x25] } else { [0xe3, 0xe8, 0xe6] };
        system::set_caption_colour(self.window.hwnd(), colour);
    }
}

fn build_page(window: &Window, context: &mut WebContext, proxy: &EventLoopProxy<Message>, folder: PathBuf) -> wry::Result<WebView> {
    let (page, title, files) = (proxy.clone(), proxy.clone(), proxy.clone());
    let base = if window.theme() == Theme::Dark { (0x1f, 0x21, 0x25, 0xff) } else { (0xe3, 0xe8, 0xe6, 0xff) };
    WebViewBuilder::new_with_web_context(context)
        .with_background_color(base)
        .with_initialization_script(PAGE_SETUP)
        .with_custom_protocol("mecha".into(), move |_, request| page_file(&folder, request.uri().path()))
        .with_url("mecha://localhost/index.html")
        .with_ipc_handler(move |request| drop(page.send_event(Message::Page(request.into_body()))))
        .with_document_title_changed_handler(move |text| drop(title.send_event(Message::Title(text))))
        .with_drag_drop_handler(move |event| {
            if let DragDropEvent::Drop { paths, .. } = event {
                let _ = files.send_event(Message::Files("mechaOpen", paths));
            }
            true
        })
        .with_navigation_handler(|url| url.starts_with(ORIGIN))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_clipboard(true)
        .with_hotkeys_zoom(false)
        .with_browser_accelerator_keys(false)
        .with_general_autofill_enabled(false)
        .with_devtools(cfg!(debug_assertions))
        .build(window)
}

/// Gives the page its files from the Mecha folder, so a change shows without building the app.
fn page_file(folder: &Path, path: &str) -> Response<Cow<'static, [u8]>> {
    let name = path.trim_start_matches('/');
    let kind = match name.rsplit_once('.') {
        Some((_, "html")) => "text/html",
        Some((_, "css")) => "text/css",
        Some((_, "js")) => "text/javascript",
        _ => "",
    };
    let is_plain = !kind.is_empty() && !name.contains(['/', '\\', ':', '%']);
    let content = if is_plain { std::fs::read(folder.join(name)).ok() } else { None };
    Response::builder()
        .status(if content.is_some() { 200 } else { 404 })
        .header("Content-Type", format!("{kind}; charset=utf-8"))
        .header("Cache-Control", "no-store")
        .header("Content-Security-Policy", "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'")
        .body(Cow::Owned(content.unwrap_or_default()))
        .expect("a valid response")
}

/// The page's confirm() without the title that a browser gives it.
fn ask_with_system_dialog(web: &WebView, proxy: &EventLoopProxy<Message>, question: &Question) -> windows::core::Result<()> {
    let (proxy, question) = (proxy.clone(), question.clone());
    let handler = webview2_com::ScriptDialogOpeningEventHandler::create(Box::new(move |_, arguments| {
        if let Some(arguments) = arguments {
            // SAFETY: called by WebView2 on the thread of the window.
            let deferral = unsafe { arguments.GetDeferral()? };
            question.replace(Some((arguments, deferral)));
            let _ = proxy.send_event(Message::Ask);
        }
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: the page was built on this thread and is alive.
    unsafe {
        let page = web.controller().CoreWebView2()?;
        page.Settings()?.SetAreDefaultScriptDialogsEnabled(false)?;
        page.add_ScriptDialogOpening(&handler, &mut token)
    }
}
