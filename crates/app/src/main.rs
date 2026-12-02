//! Masaüstü uygulaması: tepside çalışan motor + gerektiğinde açılan pencere
//! (MIMARI.md §11, ADR-008).
//!
//! - Pencere Tauri 2 ile, arayüz `ui/` altındaki düz HTML/CSS/JS ile çizilir (npm yok).
//! - Ağ ve ses, iki iş parçacıklı tokio çalışma zamanındaki tek bir denetleyici
//!   görevinde (`controller`) yaşar. Arayüz komutları `Msg` olarak oraya gider;
//!   denetleyici gösterilecek hâli (`View`) "view" olayıyla geri yollar.
//! - Pencereyi kapatmak uygulamayı kapatmaz; tepsiye küçültür. Çıkış tepsi menüsünden.

// Sürüm derlemesinde konsol penceresi açılmasın.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod controller;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tokio::sync::{mpsc, watch};

use controller::{Controller, Msg, Settings, SettingsDto, View};

/// Arayüze en fazla bu sıklıkta görünüm gönderilir (saniyede ~30). Konuşma göstergesi
/// ve düzey çubukları sık değişir; her değişikliği ayrı ayrı göndermek boşa iş.
const VIEW_INTERVAL: Duration = Duration::from_millis(33);

/// Komutların denetleyiciye ulaştığı kanal ve son gönderilen görünüm.
struct Bridge {
    tx: mpsc::UnboundedSender<Msg>,
    last_view: Arc<Mutex<View>>,
}

impl Bridge {
    fn send(&self, msg: Msg) {
        let _ = self.tx.send(msg);
    }
}

// ── Arayüzün çağırdığı komutlar ─────────────────────────────────────────────────

#[tauri::command]
fn host(bridge: State<Bridge>, room: String, nickname: String) {
    bridge.send(Msg::Host { room, nickname });
}

#[tauri::command]
fn join(bridge: State<Bridge>, target: String, passphrase: String, nickname: String) {
    bridge.send(Msg::Join {
        target,
        passphrase,
        nickname,
    });
}

#[tauri::command]
fn switch_channel(bridge: State<Bridge>, index: usize) {
    bridge.send(Msg::SwitchChannel(index));
}

#[tauri::command]
fn send_chat(bridge: State<Bridge>, text: String) {
    bridge.send(Msg::Chat(text));
}

#[tauri::command]
fn toggle_mute(bridge: State<Bridge>) {
    bridge.send(Msg::ToggleMute);
}

#[tauri::command]
fn toggle_deafen(bridge: State<Bridge>) {
    bridge.send(Msg::ToggleDeafen);
}

#[tauri::command]
fn set_volume(bridge: State<Bridge>, id: String, volume: f32) {
    bridge.send(Msg::Volume(id, volume));
}

#[tauri::command]
fn hand_over(bridge: State<Bridge>, id: String) {
    bridge.send(Msg::HandOver(id));
}

#[tauri::command]
fn toggle_silence(bridge: State<Bridge>, id: String) {
    bridge.send(Msg::ToggleSilence(id));
}

#[tauri::command]
fn leave(bridge: State<Bridge>) {
    bridge.send(Msg::Leave);
}

#[tauri::command]
fn get_settings() -> SettingsDto {
    SettingsDto::from(&Settings::load())
}

#[tauri::command]
fn apply_settings(bridge: State<Bridge>, settings: SettingsDto) {
    bridge.send(Msg::Settings(settings.into()));
}

/// Arayüz yüklendiğinde son hâli ister: olay dinleyicisi kurulmadan önce gönderilmiş
/// bir görünüm kaçırılmasın.
#[tauri::command]
fn current_view(bridge: State<Bridge>) -> View {
    bridge
        .last_view
        .lock()
        .map(|v| v.clone())
        .unwrap_or_default()
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    // İki çalışan iş parçacığı yeter: işin çoğu ses hattının kendi görevleri ve ağ;
    // daha fazlası yalnızca bellek harcar. Tauri de aynı çalışma zamanını kullanır.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("motor")
        .enable_all()
        .build()
        .expect("tokio çalışma zamanı başlatılamadı");
    tauri::async_runtime::set(runtime.handle().clone());

    let (msg_tx, msg_rx) = mpsc::unbounded_channel::<Msg>();
    let last_view = Arc::new(Mutex::new(View::default()));

    tauri::Builder::default()
        .manage(Bridge {
            tx: msg_tx.clone(),
            last_view: last_view.clone(),
        })
        .invoke_handler(tauri::generate_handler![
            host,
            join,
            switch_channel,
            send_chat,
            toggle_mute,
            toggle_deafen,
            set_volume,
            toggle_silence,
            hand_over,
            leave,
            get_settings,
            apply_settings,
            current_view,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            start_controller(&handle, msg_tx.clone(), msg_rx, last_view);
            install_tray(&handle, msg_tx)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            // Kapatma düğmesi pencereyi gizler; motor tepside çalışmaya devam eder.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("uygulama başlatılamadı");
}

/// Denetleyiciyi ve görünüm yayıncısını başlatır.
fn start_controller(
    app: &AppHandle,
    msg_tx: mpsc::UnboundedSender<Msg>,
    msg_rx: mpsc::UnboundedReceiver<Msg>,
    last_view: Arc<Mutex<View>>,
) {
    // Denetleyici → watch kanalı → yayıncı: arka arkaya gelen görünümler birleşir,
    // arayüze saniyede en fazla ~30 kez ve yalnızca değiştiğinde gider.
    let (view_tx, mut view_rx) = watch::channel(View::default());
    let publish = move |view: View| {
        view_tx.send_if_modified(|current| {
            if *current == view {
                false
            } else {
                *current = view;
                true
            }
        });
    };
    let quit_handle = app.clone();
    let quit = move || quit_handle.exit(0);

    let controller = Controller::new(Settings::load(), msg_tx, publish, quit);
    tauri::async_runtime::spawn(controller.run(msg_rx));

    let emitter = app.clone();
    tauri::async_runtime::spawn(async move {
        while view_rx.changed().await.is_ok() {
            let view = view_rx.borrow_and_update().clone();
            if let Ok(mut last) = last_view.lock() {
                *last = view.clone();
            }
            let _ = emitter.emit("view", view);
            tokio::time::sleep(VIEW_INTERVAL).await;
        }
    });
}

/// Tepsi simgesi: tıklayınca pencereyi gösterir; menüde sustur ve çıkış.
fn install_tray(app: &AppHandle, msg_tx: mpsc::UnboundedSender<Msg>) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Pencereyi göster", true, None::<&str>)?;
    let mute = MenuItem::with_id(app, "mute", "Mikrofonu sustur / aç", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Çıkış", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &mute, &quit])?;

    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("uygulama: sesli sohbet")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "show" => show_window(app),
            "mute" => {
                let _ = msg_tx.send(Msg::ToggleMute);
            }
            "quit" => {
                // Denetleyici odadan düzgünce çıkar, sonra uygulamayı kapatır.
                let _ = msg_tx.send(Msg::Quit);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}
