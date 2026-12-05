//! Global kısayol tuşları: oyun odaktayken de çalışan bas-konuş (push-to-talk, "basılı
//! tut") ve aç/kapa tuşları (ör. susturma, `ToggleKey`).
//!
//! **Yöntem:** Tuşun durumu 10 ms'de bir `GetAsyncKeyState` ile okunur. Klavye kancası
//! (`SetWindowsHookEx`) ya da `RegisterHotKey` kullanılmaz:
//! - `RegisterHotKey` tuşu yutar; oyun o tuşu artık görmez.
//! - Kanca her tuş vuruşunun bu süreçten geçmesi demektir. Gecikme ekler, bazı hile
//!   koruma yazılımları da hoş karşılamaz.
//! - Okuma ise oyunun girdisine hiç dokunmaz. Yan fare tuşlarıyla (Mouse4/Mouse5) da
//!   çalışır, maliyeti ihmal edilebilir (saniyede 100 kez tek bir sistem çağrısı).
//!
//! **Bırakma gecikmesi:** Tuş bırakıldıktan sonra mikrofon kısa bir süre daha açık
//! kalır. İnsanlar son heceyi bitirmeden tuşu bırakır; gecikme olmazsa kelimenin sonu
//! kesilir.
//!
//! **Bilinen sınır:** Oyun yönetici olarak çalışıyorsa Windows, normal yetkili bir
//! sürecin onun tuşlarını görmesini engelleyebilir. O durumda bu uygulama da yönetici
//! olarak çalıştırılmalıdır.
//!
//! Şimdilik yalnızca Windows destekleniyor. Diğer sistemlerde `PushToTalk::spawn` hata
//! döner, terminal içindeki aç/kapa bas-konuş çalışmaya devam eder.

use std::fmt;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Tuş durumunun okunma aralığı: ses hattının çerçevesiyle aynı (10 ms).
pub const POLL_INTERVAL: Duration = Duration::from_millis(10);
/// Varsayılan bırakma gecikmesi.
pub const DEFAULT_RELEASE_DELAY: Duration = Duration::from_millis(150);

/// Bir tuş ya da fare düğmesi. İçindeki sayı Windows'un sanal tuş kodudur (VK_*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key(u16);

/// Adı olan tuşlar. Harfler, rakamlar ve F tuşları ayrıca çözülür.
const NAMED: &[(&str, u16)] = &[
    ("Mouse3", 0x04),
    ("Mouse4", 0x05),
    ("Mouse5", 0x06),
    ("Backspace", 0x08),
    ("Tab", 0x09),
    ("Enter", 0x0D),
    ("Pause", 0x13),
    ("CapsLock", 0x14),
    ("Space", 0x20),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("End", 0x23),
    ("Home", 0x24),
    ("Left", 0x25),
    ("Up", 0x26),
    ("Right", 0x27),
    ("Down", 0x28),
    ("Insert", 0x2D),
    ("Delete", 0x2E),
    ("NumpadMultiply", 0x6A),
    ("NumpadAdd", 0x6B),
    ("NumpadSubtract", 0x6D),
    ("NumpadDecimal", 0x6E),
    ("NumpadDivide", 0x6F),
    ("ScrollLock", 0x91),
    ("LShift", 0xA0),
    ("RShift", 0xA1),
    ("LCtrl", 0xA2),
    ("RCtrl", 0xA3),
    ("LAlt", 0xA4),
    ("RAlt", 0xA5),
    // US düzende ` ~ tuşu; Türkçe Q klavyede " é tuşu (Esc'nin altı).
    ("Backquote", 0xC0),
];

/// Ad eşanlamlıları (küçük harfle karşılaştırılır).
const ALIASES: &[(&str, &str)] = &[
    ("mousemiddle", "Mouse3"),
    ("middle", "Mouse3"),
    ("xbutton1", "Mouse4"),
    ("xbutton2", "Mouse5"),
    ("caps", "CapsLock"),
    ("lcontrol", "LCtrl"),
    ("rcontrol", "RCtrl"),
    ("altgr", "RAlt"),
    ("`", "Backquote"),
    ("grave", "Backquote"),
    ("ins", "Insert"),
    ("del", "Delete"),
];

impl Key {
    /// Windows sanal tuş kodu.
    pub const fn vk(self) -> u16 {
        self.0
    }

    pub const fn from_vk(vk: u16) -> Self {
        Self(vk)
    }
}

impl FromStr for Key {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let raw = s.trim();
        let lower = raw.to_ascii_lowercase();
        let name = ALIASES
            .iter()
            .find(|(alias, _)| *alias == lower)
            .map(|(_, name)| (*name).to_ascii_lowercase())
            .unwrap_or(lower);

        if let Some((_, vk)) = NAMED.iter().find(|(n, _)| n.to_ascii_lowercase() == name) {
            return Ok(Key(*vk));
        }
        let mut chars = name.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            if c.is_ascii_alphabetic() {
                return Ok(Key(c.to_ascii_uppercase() as u16));
            }
            if c.is_ascii_digit() {
                return Ok(Key(c as u16));
            }
        }
        if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u16>().ok())
            && (1..=24).contains(&n)
        {
            return Ok(Key(0x70 + n - 1));
        }
        if let Some(n) = name
            .strip_prefix("numpad")
            .and_then(|n| n.parse::<u16>().ok())
            && n <= 9
        {
            return Ok(Key(0x60 + n));
        }
        Err(format!(
            "bilinmeyen tuş: {raw} (örnekler: F13, Mouse4, Mouse5, CapsLock, V, Backquote, RCtrl)"
        ))
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let vk = self.0;
        if let Some((name, _)) = NAMED.iter().find(|(_, v)| *v == vk) {
            return f.write_str(name);
        }
        match vk {
            0x30..=0x39 | 0x41..=0x5A => write!(f, "{}", vk as u8 as char),
            0x60..=0x69 => write!(f, "Numpad{}", vk - 0x60),
            0x70..=0x87 => write!(f, "F{}", vk - 0x70 + 1),
            _ => write!(f, "VK{vk:#04X}"),
        }
    }
}

/// Basılı/bırakıldı kararını veren durum makinesi; zamanı dışarıdan alır, böylece
/// test edilebilir.
#[derive(Debug)]
pub struct Hold {
    release_delay: Duration,
    /// Dışarıya bildirilen durum.
    talking: bool,
    /// Tuşun bırakıldığı an (gecikme sayılırken).
    released_at: Option<Instant>,
}

impl Hold {
    pub fn new(release_delay: Duration) -> Self {
        Self {
            release_delay,
            talking: false,
            released_at: None,
        }
    }

    /// Tuşun şu anki durumunu alır; bildirilen durum değiştiyse yenisini döndürür.
    pub fn update(&mut self, pressed: bool, now: Instant) -> Option<bool> {
        if pressed {
            self.released_at = None;
            if !self.talking {
                self.talking = true;
                return Some(true);
            }
            return None;
        }
        if !self.talking {
            return None;
        }
        let since = *self.released_at.get_or_insert(now);
        if now.duration_since(since) >= self.release_delay {
            self.talking = false;
            self.released_at = None;
            return Some(false);
        }
        None
    }

    pub fn talking(&self) -> bool {
        self.talking
    }
}

/// Aç/kapa tuşu için basış algılayıcı: tuşa her basışta bir kez tetiklenir. Basılı
/// tutmak tekrar tetiklemez.
#[derive(Debug)]
pub struct Press {
    down: bool,
}

impl Press {
    /// İzleme başladığında tuş zaten basılıysa (ör. ayarı kaydederken) o basış
    /// sayılmaz: önce bırakılması gerekir.
    pub fn new() -> Self {
        Self { down: true }
    }

    /// Tuşun şu anki durumunu alır; yeni bir basışsa `true` döner.
    pub fn update(&mut self, pressed: bool) -> bool {
        let fired = pressed && !self.down;
        self.down = pressed;
        fired
    }
}

impl Default for Press {
    fn default() -> Self {
        Self::new()
    }
}

/// Tuşu 10 ms'de bir okuyan arka plan iş parçacığı. Bırakılınca (drop) durur.
///
/// `step` her okumada `Some((basılı mı, an))` ile, durunca son bir kez `None` ile
/// çağrılır.
struct Poller {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Poller {
    fn spawn(
        name: &str,
        key: Key,
        mut step: impl FnMut(Option<(bool, Instant)>) + Send + 'static,
    ) -> Result<Self, String> {
        if !platform::SUPPORTED {
            return Err("global kısayol tuşları şimdilik yalnızca Windows'ta destekleniyor".into());
        }
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let thread = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                while !stopping.load(Ordering::Relaxed) {
                    step(Some((platform::is_down(key), Instant::now())));
                    std::thread::sleep(POLL_INTERVAL);
                }
                step(None);
            })
            .map_err(|err| format!("{name} iş parçacığı başlatılamadı: {err}"))?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Poller {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Bas-konuş tuşunu izler. Bırakılınca (drop) durur.
pub struct PushToTalk {
    _poller: Poller,
}

impl PushToTalk {
    /// `key` tuşunu izlemeye başlar. Konuşma durumu her değiştiğinde `on_change`
    /// çağrılır (`true`: mikrofonu aç). Çağrı izleme iş parçacığında yapılır; hızlı
    /// olmalı (ör. bir atomik değişkene yazmak ya da bir kanala göndermek).
    pub fn spawn(
        key: Key,
        release_delay: Duration,
        on_change: impl Fn(bool) + Send + 'static,
    ) -> Result<Self, String> {
        let mut hold = Hold::new(release_delay);
        let poller = Poller::spawn("push-to-talk", key, move |sample| match sample {
            Some((pressed, now)) => {
                if let Some(talking) = hold.update(pressed, now) {
                    on_change(talking);
                }
            }
            None => {
                if hold.talking() {
                    on_change(false);
                }
            }
        })?;
        Ok(Self { _poller: poller })
    }
}

/// Aç/kapa tuşunu (ör. susturma) izler. Bırakılınca (drop) durur.
pub struct ToggleKey {
    _poller: Poller,
}

impl ToggleKey {
    /// `key` tuşuna her basışta `on_press` bir kez çağrılır. Bas-konuş gibi oyunun
    /// girdisine dokunmaz: oyun da tuşa basıldığını görür. Çağrı izleme iş parçacığında
    /// yapılır; hızlı olmalı.
    pub fn spawn(key: Key, on_press: impl Fn() + Send + 'static) -> Result<Self, String> {
        let mut press = Press::new();
        let poller = Poller::spawn("toggle-key", key, move |sample| {
            if let Some((pressed, _)) = sample
                && press.update(pressed)
            {
                on_press();
            }
        })?;
        Ok(Self { _poller: poller })
    }
}

#[cfg(windows)]
mod platform {
    use super::Key;

    pub const SUPPORTED: bool = true;

    pub fn is_down(key: Key) -> bool {
        // SAFETY: GetAsyncKeyState yalnızca bir tamsayı alır ve bir tamsayı döner; en
        // yüksek bit "şu an basılı" demektir.
        let state = unsafe {
            windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(i32::from(key.vk()))
        };
        state < 0
    }
}

#[cfg(not(windows))]
mod platform {
    use super::Key;

    pub const SUPPORTED: bool = false;

    pub fn is_down(_key: Key) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_parse_and_print_back() {
        for name in [
            "F13",
            "F1",
            "F24",
            "Mouse4",
            "Mouse5",
            "Mouse3",
            "CapsLock",
            "V",
            "0",
            "Numpad5",
            "Backquote",
            "RCtrl",
            "LAlt",
            "Space",
        ] {
            let key: Key = name.parse().unwrap();
            assert_eq!(key.to_string(), name);
        }
    }

    #[test]
    fn parsing_is_forgiving_about_case_and_aliases() {
        assert_eq!(
            "mouse4".parse::<Key>().unwrap(),
            "XButton1".parse().unwrap()
        );
        assert_eq!("v".parse::<Key>().unwrap(), Key::from_vk(0x56));
        assert_eq!("f13".parse::<Key>().unwrap(), Key::from_vk(0x7C));
        assert_eq!("`".parse::<Key>().unwrap(), "Backquote".parse().unwrap());
        assert_eq!("AltGr".parse::<Key>().unwrap(), "RAlt".parse().unwrap());
    }

    #[test]
    fn nonsense_is_rejected() {
        for bad in ["", "F0", "F25", "Mouse9", "ctrl+v", "Numpad10"] {
            assert!(bad.parse::<Key>().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn pressing_opens_at_once() {
        let t = Instant::now();
        let mut hold = Hold::new(Duration::from_millis(150));
        assert_eq!(hold.update(false, t), None);
        assert_eq!(hold.update(true, t), Some(true));
        assert_eq!(hold.update(true, t + POLL_INTERVAL), None, "değişmedi");
    }

    #[test]
    fn releasing_waits_for_the_tail_of_the_word() {
        let t = Instant::now();
        let mut hold = Hold::new(Duration::from_millis(150));
        hold.update(true, t);
        let up = t + Duration::from_millis(500);
        assert_eq!(hold.update(false, up), None);
        assert_eq!(hold.update(false, up + Duration::from_millis(100)), None);
        assert_eq!(
            hold.update(false, up + Duration::from_millis(150)),
            Some(false)
        );
        assert!(!hold.talking());
    }

    #[test]
    fn pressing_again_during_the_tail_keeps_talking() {
        let t = Instant::now();
        let mut hold = Hold::new(Duration::from_millis(150));
        hold.update(true, t);
        hold.update(false, t + Duration::from_millis(100));
        assert_eq!(hold.update(true, t + Duration::from_millis(200)), None);
        // Yeni bırakma, gecikmeyi baştan başlatır.
        hold.update(false, t + Duration::from_millis(300));
        assert_eq!(hold.update(false, t + Duration::from_millis(400)), None);
        assert_eq!(
            hold.update(false, t + Duration::from_millis(450)),
            Some(false)
        );
    }

    #[test]
    fn no_delay_closes_on_the_next_poll() {
        let t = Instant::now();
        let mut hold = Hold::new(Duration::ZERO);
        hold.update(true, t);
        assert_eq!(hold.update(false, t + POLL_INTERVAL), Some(false));
    }

    #[test]
    fn each_press_toggles_once() {
        let mut press = Press::new();
        assert!(!press.update(false));
        assert!(press.update(true), "basış");
        assert!(!press.update(true), "basılı tutmak tekrar etmez");
        assert!(!press.update(true));
        assert!(!press.update(false), "bırakmak tetiklemez");
        assert!(press.update(true), "ikinci basış");
    }

    #[test]
    fn a_key_already_held_when_watching_starts_does_not_count() {
        let mut press = Press::new();
        assert!(!press.update(true));
        assert!(!press.update(false));
        assert!(press.update(true));
    }

    #[cfg(windows)]
    #[test]
    fn the_watchers_start_and_stop_cleanly() {
        // F24 fiziksel klavyelerde neredeyse hiç yok: test sırasında basılı olmaz.
        let ptt = PushToTalk::spawn("F24".parse().unwrap(), DEFAULT_RELEASE_DELAY, |_| {}).unwrap();
        let toggle = ToggleKey::spawn("F23".parse().unwrap(), || panic!("basılmadı")).unwrap();
        std::thread::sleep(POLL_INTERVAL * 3);
        drop(ptt);
        drop(toggle);
    }
}
