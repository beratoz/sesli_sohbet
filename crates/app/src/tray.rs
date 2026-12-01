//! Tepsi simgesi ve menüsü.
//!
//! Motor tepside yaşar: pencere kapatılınca uygulama kapanmaz, burada kalır. Simgeye
//! tıklamak pencereyi geri getirir. Menüden mikrofon susturulabilir ya da uygulamadan
//! çıkılabilir.

use anyhow::{Context, Result};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// Tepsiden gelen istekler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    ToggleMute,
    Quit,
}

/// Tepsi simgesini kurar. Dönen değer yaşadığı sürece simge görünür. `on_action` tepsi
/// iş parçacığında çağrılır.
///
/// Windows'ta simge, onu oluşturan iş parçacığının mesaj döngüsüne bağlıdır; bu yüzden
/// ana iş parçacığında, Slint olay döngüsü başlamadan hemen önce çağrılmalıdır.
pub fn install(on_action: impl Fn(TrayAction) + Send + Sync + Clone + 'static) -> Result<TrayIcon> {
    let show = MenuItem::new("Pencereyi göster", true, None);
    let mute = MenuItem::new("Mikrofonu sustur / aç", true, None);
    let quit = MenuItem::new("Çıkış", true, None);
    let menu = Menu::new();
    menu.append_items(&[&show, &mute, &quit])
        .context("tepsi menüsü kurulamadı")?;

    let (show_id, mute_id, quit_id) = (show.id().clone(), mute.id().clone(), quit.id().clone());
    let menu_action = on_action.clone();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        let action = if event.id == show_id {
            TrayAction::Show
        } else if event.id == mute_id {
            TrayAction::ToggleMute
        } else if event.id == quit_id {
            TrayAction::Quit
        } else {
            return;
        };
        menu_action(action);
    }));
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            on_action(TrayAction::Show);
        }
    }));

    TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip("uygulama: sesli sohbet")
        .with_icon(icon(false)?)
        .build()
        .context("tepsi simgesi oluşturulamadı")
}

/// Simge: koyu zemin üzerinde bir halka. Susturulmuşken kırmızı. Dosya gerektirmesin
/// diye çalışırken çizilir.
pub fn icon(muted: bool) -> Result<Icon> {
    const SIZE: u32 = 32;
    let (r, g, b) = if muted {
        (0xd0, 0x40, 0x40)
    } else {
        (0x40, 0xc0, 0x70)
    };
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    let center = (SIZE as f32 - 1.0) / 2.0;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let d = ((x as f32 - center).powi(2) + (y as f32 - center).powi(2)).sqrt();
            let (pr, pg, pb, a) = if d <= 15.5 {
                if (8.0..=12.5).contains(&d) || d <= 3.5 {
                    (r, g, b, 255)
                } else {
                    (0x22, 0x26, 0x2e, 255)
                }
            } else {
                (0, 0, 0, 0)
            };
            rgba.extend_from_slice(&[pr, pg, pb, a]);
        }
    }
    Icon::from_rgba(rgba, SIZE, SIZE).context("tepsi simgesi çizilemedi")
}
