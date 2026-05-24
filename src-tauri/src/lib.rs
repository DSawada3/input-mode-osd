use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

use rdev::{listen, Event, EventType, Key};
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager};

// Learn more about Tauri commands at https://tauri.app/v1/guides/features/command
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[derive(Clone, Debug, Default, Deserialize)]
struct KeyMapConfig {
    #[serde(default)]
    keys: HashMap<String, String>,
    #[serde(default)]
    shifted_keys: HashMap<String, String>,
    #[serde(default)]
    toggle_keys: HashMap<String, Vec<String>>,
    toggle_hide_after_ms: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct KeyInputPayload {
    text: String,
    hide_after_ms: Option<u64>,
}

fn key_lookup_names(key: Key) -> Vec<String> {
    let mut names = vec![format!("{key:?}")];

    if let Key::Unknown(code) = key {
        names.push(code.to_string());
    }

    names
}

fn read_key_map_from(paths: &[PathBuf]) -> KeyMapConfig {
    for path in paths {
        if !path.exists() {
            continue;
        }

        match std::fs::read_to_string(path) {
            Ok(source) => match serde_json::from_str(&source) {
                Ok(config) => return config,
                Err(error) => eprintln!("failed to parse key map {}: {error}", path.display()),
            },
            Err(error) => eprintln!("failed to read key map {}: {error}", path.display()),
        }
    }

    KeyMapConfig::default()
}

fn load_key_map() -> KeyMapConfig {
    let mut paths = Vec::new();

    if let Ok(current_dir) = std::env::current_dir() {
        paths.push(current_dir.join("keymap.json"));
        paths.push(current_dir.join("src-tauri").join("keymap.json"));
    }

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            paths.push(exe_dir.join("keymap.json"));
        }
    }

    read_key_map_from(&paths)
}

fn configured_display_text(
    key: Key,
    shift_pressed: bool,
    key_map: &KeyMapConfig,
) -> Option<String> {
    let names = key_lookup_names(key);

    if shift_pressed {
        for name in &names {
            if let Some(display_text) = key_map.shifted_keys.get(name) {
                return Some(display_text.clone());
            }
        }
    }

    for name in &names {
        if let Some(display_text) = key_map.keys.get(name) {
            return Some(display_text.clone());
        }
    }

    None
}

fn configured_toggle_values(key: Key, key_map: &KeyMapConfig) -> Option<(String, Vec<String>)> {
    for name in key_lookup_names(key) {
        if let Some(display_texts) = key_map.toggle_keys.get(&name) {
            return Some((name, display_texts.clone()));
        }
    }

    None
}

#[allow(dead_code)]
fn debug_key_text(key: Key) -> String {
    format!("{key:?}")
}

fn start_global_key_listener(app_handle: tauri::AppHandle) {
    let key_map = load_key_map();
    let display_generation = Arc::new(AtomicU64::new(0));

    std::thread::spawn(move || {
        let mut shift_pressed = false;
        let mut toggle_indexes = HashMap::<String, usize>::new();

        let callback = move |event: Event| match event.event_type {
            EventType::KeyPress(Key::ShiftLeft) | EventType::KeyPress(Key::ShiftRight) => {
                shift_pressed = true;
            }
            EventType::KeyRelease(Key::ShiftLeft) | EventType::KeyRelease(Key::ShiftRight) => {
                shift_pressed = false;
            }
            EventType::KeyPress(key) => {
                let payload = if let Some((toggle_name, display_texts)) =
                    configured_toggle_values(key, &key_map)
                {
                    if display_texts.is_empty() {
                        return;
                    }

                    let index = toggle_indexes.entry(toggle_name).or_insert(0);
                    let display_text = display_texts[*index].clone();
                    *index = (*index + 1) % display_texts.len();
                    KeyInputPayload {
                        text: display_text,
                        hide_after_ms: key_map.toggle_hide_after_ms,
                    }
                } else if let Some(display_text) =
                    configured_display_text(key, shift_pressed, &key_map)
                {
                    KeyInputPayload {
                        text: display_text,
                        hide_after_ms: None,
                    }
                } else {
                    // To ignore unmapped keys, use this instead:
                    // return;
                    // KeyInputPayload {
                    //     text: debug_key_text(key),
                    //     hide_after_ms: key_map.toggle_hide_after_ms,
                    // }
                    return;
                };

                let hide_after_ms = payload.hide_after_ms;

                if let Some(window) = app_handle.get_webview_window("main") {
                    let _ = window.show();
                }

                let _ = app_handle.emit("global-key-input", payload);

                if let Some(hide_after_ms) = hide_after_ms {
                    let generation = display_generation.fetch_add(1, Ordering::SeqCst) + 1;
                    let app_handle = app_handle.clone();
                    let display_generation = Arc::clone(&display_generation);

                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(hide_after_ms));

                        if display_generation.load(Ordering::SeqCst) == generation {
                            if let Some(window) = app_handle.get_webview_window("main") {
                                let _ = window.hide();
                            }
                        }
                    });
                }
            }
            _ => {}
        };

        if let Err(error) = listen(callback) {
            eprintln!("global key listener error: {error:?}");
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_ignore_cursor_events(true);
            }

            start_global_key_listener(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![greet])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
