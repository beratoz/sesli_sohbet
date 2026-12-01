//! Masaüstü uygulaması: tepside çalışan motor + gerektiğinde açılan pencere
//! (MIMARI.md §11, ADR-008).
//!
//! - Ana iş parçacığı Slint olay döngüsünü ve tepsi simgesini çalıştırır.
//! - Ağ ve ses, iki iş parçacıklı bir tokio çalışma zamanındaki tek bir denetleyici
//!   görevinde (`controller`) yaşar.
//! - Pencereyi kapatmak uygulamayı kapatmaz; tepsiye küçültür. Çıkış tepsi menüsünden.

// Sürüm derlemesinde konsol penceresi açılmasın.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod controller;
mod tray;

use std::rc::Rc;

use anyhow::{Context, Result};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use controller::{Controller, Msg, Settings, View};
use engine::audio::Profile;
use tray::TrayAction;

slint::include_modules!();

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    // İki çalışan iş parçacığı yeter: işin çoğu ses hattının kendi görevleri ve ağ;
    // daha fazlası yalnızca bellek (her biri kendi yığınıyla) harcar.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("motor")
        .enable_all()
        .build()
        .context("tokio çalışma zamanı başlatılamadı")?;

    let ui = AppWindow::new().context("pencere oluşturulamadı")?;
    let settings = Settings::load();
    show_settings(&ui, &settings);

    let (msg_tx, msg_rx) = tokio::sync::mpsc::unbounded_channel::<Msg>();

    // Denetleyici → arayüz: gösterilecek hâl, arayüz iş parçacığında uygulanır.
    let weak = ui.as_weak();
    let publish = move |view: View| {
        let weak = weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                apply_view(&ui, view);
            }
        });
    };
    let quit = || {
        let _ = slint::invoke_from_event_loop(|| {
            let _ = slint::quit_event_loop();
        });
    };
    let controller = Controller::new(settings, msg_tx.clone(), publish, quit);
    runtime.spawn(controller.run(msg_rx));

    wire_callbacks(&ui, &msg_tx);

    // Kapatma düğmesi pencereyi gizler; motor tepside çalışmaya devam eder.
    ui.window()
        .on_close_requested(|| slint::CloseRequestResponse::HideWindow);

    let weak = ui.as_weak();
    let tray_tx = msg_tx.clone();
    let _tray = tray::install(move |action| match action {
        TrayAction::Show => {
            let weak = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    let _ = ui.show();
                }
            });
        }
        TrayAction::ToggleMute => {
            let _ = tray_tx.send(Msg::ToggleMute);
        }
        TrayAction::Quit => {
            let _ = tray_tx.send(Msg::Quit);
        }
    });
    if let Err(err) = &_tray {
        // Tepsi yoksa pencere gizlenince geri getirilemez: kapatmak çıkmak demek olsun.
        tracing::warn!("tepsi simgesi yok, pencereyi kapatmak uygulamayı kapatır: {err:#}");
        let tx = msg_tx.clone();
        ui.window().on_close_requested(move || {
            let _ = tx.send(Msg::Quit);
            slint::CloseRequestResponse::HideWindow
        });
    }

    ui.show().context("pencere gösterilemedi")?;
    slint::run_event_loop_until_quit().context("olay döngüsü hatası")?;

    // Denetleyici oturumu kapattı; kalan görevlerin bitmesini bekleme.
    runtime.shutdown_timeout(std::time::Duration::from_secs(1));
    Ok(())
}

fn wire_callbacks(ui: &AppWindow, tx: &tokio::sync::mpsc::UnboundedSender<Msg>) {
    let t = tx.clone();
    ui.on_host(move |room, nickname| {
        let _ = t.send(Msg::Host {
            room: room.to_string(),
            nickname: nickname.to_string(),
        });
    });
    let t = tx.clone();
    ui.on_join(move |target, passphrase, nickname| {
        let _ = t.send(Msg::Join {
            target: target.to_string(),
            passphrase: passphrase.to_string(),
            nickname: nickname.to_string(),
        });
    });
    let t = tx.clone();
    ui.on_switch_channel(move |index| {
        let _ = t.send(Msg::SwitchChannel(index.max(0) as usize));
    });
    let t = tx.clone();
    ui.on_send_chat(move |text| {
        let _ = t.send(Msg::Chat(text.to_string()));
    });
    let t = tx.clone();
    ui.on_toggle_mute(move || {
        let _ = t.send(Msg::ToggleMute);
    });
    let t = tx.clone();
    ui.on_toggle_deafen(move || {
        let _ = t.send(Msg::ToggleDeafen);
    });
    let t = tx.clone();
    ui.on_set_volume(move |id, volume| {
        let _ = t.send(Msg::Volume(id.to_string(), volume));
    });
    let t = tx.clone();
    ui.on_toggle_silence(move |id| {
        let _ = t.send(Msg::ToggleSilence(id.to_string()));
    });
    let t = tx.clone();
    ui.on_leave(move || {
        let _ = t.send(Msg::Leave);
    });
    let t = tx.clone();
    let weak = ui.as_weak();
    ui.on_apply_settings(move || {
        if let Some(ui) = weak.upgrade() {
            let _ = t.send(Msg::Settings(read_settings(&ui)));
        }
    });
}

fn show_settings(ui: &AppWindow, settings: &Settings) {
    ui.set_nickname(settings.nickname.as_str().into());
    ui.set_ptt_key(settings.ptt_key.as_str().into());
    ui.set_ptt_release_ms(settings.ptt_release_ms.min(500) as i32);
    ui.set_profile_index(i32::from(settings.profile.bits()));
    ui.set_agc(settings.agc);
    ui.set_echo_cancel(settings.echo_cancel);
    ui.set_denoise(settings.denoise);
    ui.set_relays(settings.relays.as_str().into());
    ui.set_use_n0_relays(settings.use_n0_relays);
}

fn read_settings(ui: &AppWindow) -> Settings {
    Settings {
        nickname: ui.get_nickname().to_string(),
        ptt_key: ui.get_ptt_key().trim().to_string(),
        ptt_release_ms: ui.get_ptt_release_ms().max(0) as u64,
        profile: Profile::from_bits(ui.get_profile_index().clamp(0, 2) as u8),
        agc: ui.get_agc(),
        echo_cancel: ui.get_echo_cancel(),
        denoise: ui.get_denoise(),
        relays: ui.get_relays().trim().to_string(),
        use_n0_relays: ui.get_use_n0_relays(),
    }
}

fn apply_view(ui: &AppWindow, view: View) {
    ui.set_screen(view.screen);
    ui.set_status(view.status.into());
    ui.set_error(view.error.into());
    ui.set_room_title(view.room_title.into());
    ui.set_invite_code(view.invite_code.into());
    ui.set_passphrase(view.passphrase.into());
    ui.set_chat_channel(view.chat_channel.into());
    ui.set_muted(view.muted);
    ui.set_deafened(view.deafened);
    ui.set_ptt_active(view.ptt_active);
    ui.set_link_text(view.link_text.into());
    ui.set_voice_error(view.voice_error.into());
    if !view.settings_status.is_empty() {
        ui.set_settings_status(view.settings_status.into());
    }

    let channels: Vec<ChannelRow> = view
        .channels
        .into_iter()
        .map(|ch| ChannelRow {
            name: ch.name.into(),
            current: ch.current,
            members: ModelRc::from(Rc::new(VecModel::from(
                ch.members
                    .into_iter()
                    .map(|p| PeerRow {
                        id: p.id.into(),
                        name: p.name.into(),
                        me: p.me,
                        speaking: p.speaking,
                        level: p.level,
                        muted: p.muted,
                        deafened: p.deafened,
                        afk: p.afk,
                        volume: p.volume,
                    })
                    .collect::<Vec<_>>(),
            ))),
        })
        .collect();
    ui.set_channels(ModelRc::from(Rc::new(VecModel::from(channels))));

    let chat: Vec<ChatRow> = view
        .chat
        .into_iter()
        .map(|line| ChatRow {
            who: SharedString::from(line.who),
            text: line.text.into(),
            notice: line.notice,
        })
        .collect();
    ui.set_chat(ModelRc::from(Rc::new(VecModel::from(chat))));
}
