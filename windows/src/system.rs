//! What Windows itself has to do: places of windows, the clipboard, colours and who may come to the front.

use std::env;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2ScriptDialogOpeningEventArgs;
use windows::Win32::Foundation::{HANDLE, HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DwmSetWindowAttribute};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, GetWindowPlacement, SW_HIDE, SW_SHOWMAXIMIZED, SetWindowPlacement, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED,
};
use windows::core::PWSTR;

fn handle(window: isize) -> HWND {
    HWND(window as *mut _)
}

/// Mecha's folder for what it can make again, as in cli/src/platform.mjs.
pub fn cache() -> PathBuf {
    if let Some(folder) = env::var_os("MECHA_CACHE_DIR").filter(|folder| !folder.is_empty()) {
        return std::path::absolute(&folder).unwrap_or_else(|_| folder.into());
    }
    env::var_os("LOCALAPPDATA").map_or_else(env::temp_dir, PathBuf::from).join("mecha")
}

pub fn alert(text: &str) {
    rfd::MessageDialog::new().set_title("Mecha").set_level(rfd::MessageLevel::Error).set_description(text).show();
}

pub fn question_text(question: &ICoreWebView2ScriptDialogOpeningEventArgs) -> String {
    let mut text = PWSTR::null();
    // SAFETY: WebView2 allocates the text, and take_pwstr frees it.
    unsafe {
        if question.Message(&mut text).is_err() {
            return String::new();
        }
    }
    webview2_com::take_pwstr(text)
}

fn placement() -> WINDOWPLACEMENT {
    WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ptMinPosition: POINT { x: -1, y: -1 }, ptMaxPosition: POINT { x: -1, y: -1 }, ..Default::default() }
}

/// Keeps where the window is, for the next start.
pub fn save_place(window: isize, file: &Path) {
    let mut now = placement();
    // SAFETY: the structure has its size set.
    if unsafe { GetWindowPlacement(handle(window), &mut now) }.is_err() {
        return;
    }
    let RECT { left, top, right, bottom } = now.rcNormalPosition;
    let maximized = now.showCmd == SW_SHOWMAXIMIZED.0 as u32 || now.flags.contains(WPF_RESTORETOMAXIMIZED);
    let _ = std::fs::write(file, json!({ "place": [left, top, right, bottom], "maximized": maximized }).to_string());
}

fn read_place(file: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

pub fn was_maximized(file: &Path) -> bool {
    read_place(file).is_some_and(|saved| saved["maximized"] == true)
}

/// Windows moves a place that is on no screen any more back onto one.
pub fn restore_place(window: isize, file: &Path) {
    let Some(saved) = read_place(file) else { return };
    let edges: Vec<i32> = saved["place"].as_array().into_iter().flatten().filter_map(|edge| i32::try_from(edge.as_i64()?).ok()).collect();
    let &[left, top, right, bottom] = edges.as_slice() else { return };
    if right <= left || bottom <= top {
        return;
    }
    let place = WINDOWPLACEMENT { showCmd: SW_HIDE.0 as u32, rcNormalPosition: RECT { left, top, right, bottom }, ..placement() };
    // SAFETY: the structure has its size set.
    let _ = unsafe { SetWindowPlacement(handle(window), &place) };
}

/// Windows 10 keeps its own colour.
pub fn set_caption_colour(window: isize, [red, green, blue]: [u8; 3]) {
    let colour = u32::from_le_bytes([red, green, blue, 0]);
    // SAFETY: the attribute is a COLORREF of this size.
    let _ = unsafe { DwmSetWindowAttribute(handle(window), DWMWA_CAPTION_COLOR, (&raw const colour).cast(), size_of::<u32>() as u32) };
}

/// Only the program in front may pass its place on.
pub fn allow_to_front(process: u32) {
    if process != 0 {
        // SAFETY: takes a number, and fails when there is no such process.
        let _ = unsafe { AllowSetForegroundWindow(process) };
    }
}

pub fn allow_anyone_to_front() {
    allow_to_front(ASFW_ANY);
}

pub fn copy(window: isize, text: &str) {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: the memory is as large as the text, and belongs to the clipboard once it has taken it.
    unsafe {
        if OpenClipboard(Some(handle(window))).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, size_of_val(wide.as_slice())) {
            let target = GlobalLock(memory).cast::<u16>();
            if !target.is_null() {
                target.copy_from_nonoverlapping(wide.as_ptr(), wide.len());
                let _ = GlobalUnlock(memory);
                let _ = SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(memory.0)));
            }
        }
        let _ = CloseClipboard();
    }
}
