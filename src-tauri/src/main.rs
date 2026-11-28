#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(any(test, windows))]
mod webview2_preflight;

fn main() {
    #[cfg(windows)]
    if webview2_preflight::requested(std::env::args_os().skip(1)) {
        std::process::exit(webview2_preflight::run());
    }
    // Fixed process-local opaque colour, before Tauri creates runtime threads or
    // any WebView2 controller. Never persist a user/machine environment change.
    #[cfg(windows)]
    std::env::set_var("WEBVIEW2_DEFAULT_BACKGROUND_COLOR", "FF1B1F20");
    aster_desktop_lib::run();
}
