// Startup: command-line checks, early fatal errors, and the watchdog behind `--smoke-test`.
// SPDX-License-Identifier: GPL-3.0-or-later

use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::gio;
use respeek_core::Settings;
use tauri::{AppHandle, Emitter, Manager};

const HELP: &str = "\
Respeek, a fluid system monitor

Usage: respeek [option]

  --check        check what Respeek needs to start, print the result and exit
  --smoke-test   open the window, wait for the first live data, then exit
  --version      print the version and exit
  --help         print this help and exit";

/// How far the UI has come: nothing yet, its script runs, or live data is on screen.
const CONNECTED: u8 = 1;
const READY: u8 = 2;

/// The window opens by then even if the page is still loading.
const SHOW_DEADLINE: Duration = Duration::from_secs(3);
const UI_DEADLINE: Duration = Duration::from_secs(20);
const SMOKE_DEADLINE: Duration = Duration::from_secs(45);

static STARTED: OnceLock<Instant> = OnceLock::new();
static STAGE: AtomicU8 = AtomicU8::new(0);
static SMOKE_TEST: AtomicBool = AtomicBool::new(false);
static QUIT_REQUESTED: AtomicBool = AtomicBool::new(false);
static FATAL: Mutex<Option<String>> = Mutex::new(None);
static APP: OnceLock<AppHandle> = OnceLock::new();
static OPENED: OnceLock<Instant> = OnceLock::new();

/// Handle the command line, make sure there is a display, and start watching the UI.
/// Exits the process when there is nothing more to do.
pub fn begin() {
    STARTED.get_or_init(Instant::now);
    match std::env::args().nth(1).as_deref() {
        Some("--help" | "-h") => exit_with(HELP),
        Some("--version" | "-V") => exit_with(concat!("respeek ", env!("CARGO_PKG_VERSION"))),
        Some("--check") => std::process::exit(if check() { 0 } else { 1 }),
        Some("--smoke-test") => SMOKE_TEST.store(true, Ordering::Relaxed),
        _ => {}
    }
    if let Err(e) = display() {
        eprintln!("respeek: {e}");
        std::process::exit(1);
    }
    hand_over_to_running_copy();
    // Registered before the engine starts: a missing collector fails within milliseconds.
    respeek_core::magpie::set_fatal_handler(on_fatal);
    std::thread::spawn(watch_ui);
}

/// One Respeek per desktop session: a second launch brings the open window forward and exits.
///
/// Without this the second launch reaches Tauri's own GTK application, which runs the app's setup
/// again inside the first copy. That panics ("a webview with label `main` already exists") and
/// leaves the user with no window at all.
fn hand_over_to_running_copy() {
    // A plain GIO application: two GTK ones in a process both claim `/org/gtk/Profiler` on the bus,
    // and then Tauri's fails to register.
    let instance = gio::Application::new(
        Some("io.respeek.Respeek.Instance"),
        gio::ApplicationFlags::empty(),
    );
    if let Err(e) = instance.register(gio::Cancellable::NONE) {
        log::warn!("cannot check for a running copy of Respeek: {e}");
        return;
    }
    if instance.is_remote() {
        if SMOKE_TEST.load(Ordering::Relaxed) {
            eprintln!("respeek: already running in this session, so there is nothing to test");
            std::process::exit(1);
        }
        instance.activate();
        if let Some(bus) = instance.dbus_connection() {
            let _ = bus.flush_sync(gio::Cancellable::NONE);
        }
        std::process::exit(0);
    }
    instance.connect_activate(|_| {
        // No window yet means this copy is still starting, and its window is on the way.
        if let Some(window) = APP.get().and_then(|app| app.get_webview_window("main")) {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    });
    // Holds the name on the session bus until the process ends.
    std::mem::forget(instance);
}

fn exit_with(text: &str) -> ! {
    println!("{text}");
    std::process::exit(0)
}

fn elapsed_ms() -> u128 {
    STARTED.get().map_or(0, |t| t.elapsed().as_millis())
}

// ----- checks ------------------------------------------------------------------------------------

fn display() -> Result<String, String> {
    gtk::init().map_err(|_| {
        "there is no display to open a window on. Start Respeek from a desktop session, or set \
         WAYLAND_DISPLAY or DISPLAY."
            .to_owned()
    })?;
    let session = ["WAYLAND_DISPLAY", "DISPLAY"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()).map(|v| format!("{k}={v}")));
    Ok(session.unwrap_or_else(|| "default".into()))
}

fn collector() -> Result<String, String> {
    let path = respeek_core::magpie::magpie_executable();
    match std::fs::metadata(&path) {
        Ok(m) if m.is_file() && m.permissions().mode() & 0o111 != 0 => Ok(path),
        Ok(_) => Err(format!("{path} is not an executable file")),
        Err(e) => Err(format!("{path}: {e}")),
    }
}

fn hardware_names() -> Result<String, String> {
    std::env::var("MC_MAGPIE_HW_DB")
        .map_err(|_| "no hw.db found, so some devices show ids instead of names".to_owned())
}

fn settings() -> Result<String, String> {
    let path = Settings::path();
    match std::fs::read_to_string(&path) {
        Ok(text) => Settings::parse(&text).map(|_| path.display().to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok("none yet, defaults are used".into()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Print every check. Only a failure that stops Respeek from starting makes this return `false`.
fn check() -> bool {
    let mut can_start = true;
    let checks: [(&str, bool, Result<String, String>); 4] = [
        ("display", true, display()),
        ("data collector", true, collector()),
        ("hardware names", false, hardware_names()),
        ("settings", false, settings()),
    ];
    for (name, required, result) in checks {
        let (mark, detail) = match result {
            Ok(d) => ("ok", d),
            Err(d) if required => {
                can_start = false;
                ("FAIL", d)
            }
            Err(d) => ("warn", d),
        };
        println!("{mark:<5} {name:<15} {detail}");
    }
    can_start
}

// ----- fatal errors ------------------------------------------------------------------------------

pub fn attach(app: AppHandle) {
    let _ = APP.set(app);
}

/// Called on the failing thread; the process exits when this returns.
fn on_fatal(message: &str) {
    FATAL.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(|| message.to_owned());
    if SMOKE_TEST.load(Ordering::Relaxed) {
        return;
    }
    if let Some(app) = APP.get() {
        let _ = app.emit("fatal", message.to_owned());
    }
    // Give the UI a chance to show the error; it calls `quit` when dismissed.
    for _ in 0..600 {
        if QUIT_REQUESTED.load(Ordering::Relaxed) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub fn fatal_error() -> Option<String> {
    FATAL.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn request_quit() {
    QUIT_REQUESTED.store(true, Ordering::Relaxed);
}

// ----- UI progress -------------------------------------------------------------------------------

/// The window starts hidden and opens here, once the page has something to show. Opened any earlier,
/// WebKitGTK tries to paint a page that does not exist yet and blocks for half a second.
fn show_window() {
    if let Some(window) = APP.get().and_then(|app| app.get_webview_window("main")) {
        OPENED.get_or_init(Instant::now);
        let _ = window.show();
        log::info!(target: "respeek::startup", "window opened after {} ms", elapsed_ms());
    }
}

/// False while the desktop is still placing the new window. A maximized window reports its full size
/// a moment before it reports being maximized, so a size seen now must not be saved.
pub fn window_settled() -> bool {
    OPENED.get().is_some_and(|t| t.elapsed() > Duration::from_secs(1))
}

pub fn ui_connected() {
    if STAGE.fetch_max(CONNECTED, Ordering::Relaxed) < CONNECTED {
        show_window();
        log::info!(target: "respeek::startup", "interface loaded after {} ms", elapsed_ms());
    }
}

/// Returns true when this was a smoke test, which is now done.
pub fn ui_ready() -> bool {
    if STAGE.fetch_max(READY, Ordering::Relaxed) < READY {
        log::info!(target: "respeek::startup", "live data on screen after {} ms", elapsed_ms());
    }
    let smoke = SMOKE_TEST.load(Ordering::Relaxed);
    if smoke {
        println!("respeek smoke test: ok, live data on screen after {} ms", elapsed_ms());
    }
    smoke
}

fn watch_ui() {
    let smoke = SMOKE_TEST.load(Ordering::Relaxed);
    let (goal, deadline) = if smoke { (READY, SMOKE_DEADLINE) } else { (CONNECTED, UI_DEADLINE) };
    let started = Instant::now();
    let mut shown = false;
    while started.elapsed() < deadline {
        if STAGE.load(Ordering::Relaxed) >= goal {
            return;
        }
        if !shown && started.elapsed() > SHOW_DEADLINE {
            shown = true;
            show_window();
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    log::error!(
        "the interface did not load within {} seconds. If the window is blank, start Respeek with \
         WEBKIT_DISABLE_DMABUF_RENDERER=1. TROUBLESHOOTING.md has more to try.",
        deadline.as_secs()
    );
    if smoke {
        std::process::exit(1);
    }
}
