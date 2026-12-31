#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod menu_bar;

use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
use std::time::{Duration, Instant};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    utils::config::BackgroundThrottlingPolicy,
    webview::{PageLoadEvent, WebviewWindowBuilder},
    AppHandle, Emitter, Manager, PhysicalPosition, Rect, WebviewUrl, WebviewWindow, WindowEvent,
};
use tokio::{sync::Notify, time::sleep};

const STUDIO_URL: &str = "https://studio.youtube.com/";
const REFRESH_EVERY: Duration = Duration::from_secs(60);
// WKWebView leaves the "Version/… Safari/…" part out, and Google then refuses the browser.
// shortcut: fixed version, bump it if Google or Studio starts calling the browser outdated.
const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/27.3 Safari/605.1.15";

struct Shared {
    snapshot: Mutex<Value>,
    wake: Notify,
    signing_in: AtomicBool,
    popover_hidden_at: Mutex<Option<Instant>>,
}

#[tauri::command]
fn snapshot(state: tauri::State<Shared>) -> Value {
    state.snapshot.lock().unwrap().clone()
}

#[tauri::command]
fn refresh(state: tauri::State<Shared>) {
    state.wake.notify_one();
}

/// Shows the Studio window, for signing in, switching channel or signing out.
#[tauri::command]
async fn open_studio(app: AppHandle) -> Result<(), String> {
    let studio = studio_window(&app).map_err(|e| e.to_string())?;
    app.state::<Shared>()
        .signing_in
        .store(host(&studio) != "studio.youtube.com", Ordering::SeqCst);
    studio.show().map_err(|e| e.to_string())?;
    studio.set_focus().map_err(|e| e.to_string())
}

fn host(window: &WebviewWindow) -> String {
    let url = window.url().ok();
    url.and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default()
}

fn studio_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    if let Some(window) = app.get_webview_window("studio") {
        return Ok(window);
    }
    let window = WebviewWindowBuilder::new(app, "studio", WebviewUrl::External(STUDIO_URL.parse().unwrap()))
        .title("YouTube Studio")
        .inner_size(1000.0, 760.0)
        .center()
        .visible(false)
        .user_agent(USER_AGENT)
        .background_throttling(BackgroundThrottlingPolicy::Disabled)
        .on_page_load(|window, page| {
            let state = window.state::<Shared>();
            if page.event() == PageLoadEvent::Finished
                && page.url().host_str() == Some("studio.youtube.com")
                && state.signing_in.swap(false, Ordering::SeqCst)
            {
                let _ = window.hide();
                state.wake.notify_one();
            }
        })
        .build()?;
    let handle = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close(); // keep the session page alive for polling
            let _ = handle.hide();
            handle.state::<Shared>().wake.notify_one();
        }
    });
    Ok(window)
}

/// Runs studio.js once and returns what it has ready, if anything.
async fn poll_page(studio: &WebviewWindow) -> Option<Value> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    studio
        .eval_with_callback(include_str!("studio.js"), move |out| {
            let _ = tx.send(out);
        })
        .ok()?;
    let out = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await.ok()??;
    let text: String = serde_json::from_str(&out).ok()?;
    serde_json::from_str(&text).ok()
}

async fn fetch(app: &AppHandle) -> Value {
    let studio = match studio_window(app) {
        Ok(window) => window,
        Err(e) => return json!({ "error": e.to_string() }),
    };
    let mut seconds_on_login = 0;
    for _ in 0..45 {
        sleep(Duration::from_secs(1)).await;
        if host(&studio) == "studio.youtube.com" {
            seconds_on_login = 0;
            if let Some(data) = poll_page(&studio).await {
                if data.get("error").is_some() {
                    reload(&studio); // an expired page session recovers on reload
                }
                return data;
            }
        } else {
            // A valid session can pass through accounts.google.com briefly, so wait it out.
            seconds_on_login += 1;
            if seconds_on_login >= 6 {
                return json!({ "signedOut": true });
            }
        }
    }
    reload(&studio);
    json!({ "error": "YouTube Studio did not respond in time" })
}

fn reload(studio: &WebviewWindow) {
    // Never pull the page away while the user is looking at it.
    if !studio.is_visible().unwrap_or(false) {
        let _ = studio.navigate(STUDIO_URL.parse().unwrap());
    }
}

async fn poll_forever(app: AppHandle) {
    let state = app.state::<Shared>();
    loop {
        let _ = app.emit_to("main", "refreshing", ());
        let mut data = fetch(&app).await;
        match (&data["error"], data["videos"].as_array()) {
            (Value::String(error), _) => eprintln!("refresh failed: {error}"),
            (_, Some(videos)) => eprintln!("refreshed: {} subscribers, {} videos", data["label"], videos.len()),
            _ => eprintln!("not signed in"),
        }
        {
            let mut current = state.snapshot.lock().unwrap();
            if let Some(error) = data.get("error").cloned() {
                current["error"] = error; // keep the last good numbers on screen
            } else {
                data["updatedAt"] = json!(std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis() as u64));
                *current = data;
            }
            if let Some(tray) = app.tray_by_id("tray") {
                menu_bar::show_count(&tray, current["label"].as_str().unwrap_or("––"));
            }
            let _ = app.emit_to("main", "snapshot", current.clone());
        }
        tokio::select! {
            () = sleep(REFRESH_EVERY) => {}
            () = state.wake.notified() => {}
        }
    }
}

fn toggle_popover(app: &AppHandle, tray: Rect) {
    let Some(window) = app.get_webview_window("main") else { return };
    // Clicking the tray blurs the popover first, which already hid it.
    let hidden_at = *app.state::<Shared>().popover_hidden_at.lock().unwrap();
    if hidden_at.is_some_and(|t| t.elapsed() < Duration::from_millis(300)) {
        return;
    }
    let scale = window.scale_factor().unwrap_or(1.0);
    let position = tray.position.to_physical::<f64>(scale);
    let size = tray.size.to_physical::<f64>(scale);
    let width = window.outer_size().map_or(0.0, |s| s.width as f64);
    let mut x = position.x + size.width / 2.0 - width / 2.0;
    if let Ok(Some(monitor)) = app.monitor_from_point(position.x, position.y) {
        let right = monitor.position().x as f64 + monitor.size().width as f64;
        x = x.min(right - width - 8.0);
    }
    let _ = window.set_position(PhysicalPosition::new(x, position.y + size.height + 4.0));
    let _ = window.show();
    let _ = window.set_focus();
}

fn main() {
    tauri::Builder::default()
        .manage(Shared {
            snapshot: Mutex::new(json!({})),
            wake: Notify::new(),
            signing_in: AtomicBool::new(false),
            popover_hidden_at: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![snapshot, refresh, open_studio])
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, WindowEvent::Focused(false)) {
                let _ = window.hide();
                *window.state::<Shared>().popover_hidden_at.lock().unwrap() = Some(Instant::now());
            }
        })
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let menu = Menu::with_items(
                app,
                &[
                    &MenuItem::with_id(app, "refresh", "Refresh Now", true, None::<&str>)?,
                    &MenuItem::with_id(app, "studio", "Account / Switch Channel…", true, None::<&str>)?,
                    &MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?,
                ],
            )?;
            let tray = TrayIconBuilder::with_id("tray")
                .autosave_name(menu_bar::ITEM_NAME)
                .tooltip("YouTube subscribers")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        rect,
                        ..
                    } = event
                    {
                        toggle_popover(tray.app_handle(), rect);
                    }
                })
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "refresh" => app.state::<Shared>().wake.notify_one(),
                    "studio" => {
                        tauri::async_runtime::spawn(open_studio(app.clone()));
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;
            menu_bar::show_count(&tray, "––");

            tauri::async_runtime::spawn(poll_forever(app.handle().clone()));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running youtube-stats");
}
