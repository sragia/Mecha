use std::mem::zeroed;
use std::ptr::null_mut;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use winapi::shared::minwindef::{BOOL, LPARAM, LRESULT, TRUE, UINT, WPARAM};
use winapi::shared::windef::{HWND, POINT, RECT};
use winapi::um::libloaderapi::GetModuleHandleW;
use winapi::um::wingdi::{
    CreateSolidBrush, DeleteObject, Ellipse, GetStockObject, NULL_PEN, RGB, SelectObject,
};
use winapi::um::winuser::*;

const DIM_ALPHA: u8 = 150;
const DOTS: usize = 12;
const RADIUS: f64 = 22.0;
const DOT: f64 = 3.5;
const FRAME: Duration = Duration::from_millis(33);

/// A window of its own thread over the client area. It has no owner, because Windows would
/// then join its input queue with that of the blocked main thread.
pub(super) struct Overlay {
    done: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Overlay {
    pub(super) fn show(delay: Duration) -> Option<Self> {
        // Windows would put a pale "not responding" copy over a window that loads for 5 s.
        // SAFETY: takes no arguments and only affects this process.
        unsafe { DisableProcessWindowsGhosting() };
        let area = client_area()?;
        let done = Arc::new(AtomicBool::new(false));
        let thread = std::thread::Builder::new()
            .name("loading-overlay".into())
            .spawn({
                let done = Arc::clone(&done);
                move || run(area, delay, &done)
            })
            .ok()?;
        Some(Self {
            done,
            thread: Some(thread),
        })
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.done.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

/// The client area of the visible window of this thread, on the screen, while it is in front.
fn client_area() -> Option<RECT> {
    // SAFETY: plain queries with valid pointers to locals.
    unsafe {
        let window = GetActiveWindow();
        if window.is_null() || IsWindowVisible(window) == 0 || GetForegroundWindow() != window {
            return None;
        }
        let mut area: RECT = zeroed();
        let mut origin = POINT { x: 0, y: 0 };
        if GetClientRect(window, &mut area) == 0 || ClientToScreen(window, &mut origin) == 0 {
            return None;
        }
        OffsetRect(&mut area, origin.x, origin.y);
        Some(area)
    }
}

fn run(area: RECT, delay: Duration, done: &AtomicBool) {
    let start = Instant::now();
    while start.elapsed() < delay {
        if done.load(Ordering::Acquire) {
            return;
        }
        std::thread::park_timeout(delay.saturating_sub(start.elapsed()));
    }
    let Some(window) = create_window(area) else {
        return;
    };
    // SAFETY: this thread owns the window and handles its messages.
    unsafe {
        while !done.load(Ordering::Acquire) {
            let mut message: MSG = zeroed();
            while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&message);
            }
            paint(window, start.elapsed());
            std::thread::park_timeout(FRAME);
        }
        DestroyWindow(window);
    }
}

fn create_window(area: RECT) -> Option<HWND> {
    let class: Vec<u16> = "MechaLoadingOverlay\0".encode_utf16().collect();
    // SAFETY: the class name outlives the calls, and the procedure has the required signature.
    unsafe {
        let instance = GetModuleHandleW(null_mut());
        let mut definition: WNDCLASSW = zeroed();
        definition.lpfnWndProc = Some(window_procedure);
        definition.hInstance = instance;
        definition.lpszClassName = class.as_ptr();
        // Fails when an earlier overlay registered it, which is as good.
        RegisterClassW(&definition);
        let window = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class.as_ptr(),
            null_mut(),
            WS_POPUP,
            area.left,
            area.top,
            area.right - area.left,
            area.bottom - area.top,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if window.is_null() {
            return None;
        }
        SetLayeredWindowAttributes(window, 0, DIM_ALPHA, LWA_ALPHA);
        ShowWindow(window, SW_SHOWNOACTIVATE);
        Some(window)
    }
}

unsafe extern "system" fn window_procedure(
    window: HWND,
    message: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: called by Windows with valid arguments.
    unsafe {
        match message {
            // Clicks go to the window below.
            WM_NCHITTEST => HTTRANSPARENT,
            WM_ERASEBKGND => 1,
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

/// A ring of dots whose brightest one goes around once a second. Only the ring is redrawn
/// after the first frame, so nothing flickers.
unsafe fn paint(window: HWND, time: Duration) {
    // SAFETY: the window and the objects made here belong to this thread.
    unsafe {
        let mut area: RECT = zeroed();
        GetClientRect(window, &mut area);
        let context = GetDC(window);
        if context.is_null() {
            return;
        }
        if GetUpdateRect(window, null_mut(), 0 as BOOL) == TRUE {
            let black = CreateSolidBrush(RGB(0, 0, 0));
            FillRect(context, &area, black);
            DeleteObject(black.cast());
            ValidateRect(window, null_mut());
        }
        let pen = SelectObject(context, GetStockObject(NULL_PEN as i32));
        let lead = time.as_secs_f64().fract() * DOTS as f64;
        for dot in 0..DOTS {
            let age = (lead - dot as f64).rem_euclid(DOTS as f64) / DOTS as f64;
            let shade = (255.0 - 200.0 * age) as u8;
            let angle = dot as f64 / DOTS as f64 * std::f64::consts::TAU;
            let x = f64::from(area.right) / 2.0 + RADIUS * angle.sin();
            let y = f64::from(area.bottom) / 2.0 - RADIUS * angle.cos();
            let brush = CreateSolidBrush(RGB(shade, shade, shade));
            let previous = SelectObject(context, brush.cast());
            Ellipse(
                context,
                (x - DOT) as i32,
                (y - DOT) as i32,
                (x + DOT) as i32,
                (y + DOT) as i32,
            );
            SelectObject(context, previous);
            DeleteObject(brush.cast());
        }
        SelectObject(context, pen);
        ReleaseDC(window, context);
    }
}
