//! Arayüz ile motor arasındaki denetleyici.
//!
//! Tek bir tokio görevi oturumun bütün durumuna sahiptir: arayüzden gelen istekleri
//! (`Msg`), oturum olaylarını, konuşma göstergelerini ve bas-konuş tuşunu sırayla işler.
//! Her değişiklikten sonra arayüze gösterilecek hâli (`View`) gönderir. Arayüz iş
//! parçacığı hiçbir zaman ağ ya da ses için beklemez.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use engine::audio::Profile;
use engine::config::Config;
use engine::net::endpoint::RelayList;
use engine::net::{Command, Event, Session};
use engine::proto::{ChannelId, ChatLine, PeerId, PeerInfo};
use engine::room::succession::HostScore;
use engine::start::{self, Started, Voice, VoiceOptions};
use tokio::sync::{mpsc, watch};

/// Ekranda tutulan sohbet satırı sayısı.
const CHAT_KEEP: usize = 300;
/// Bir kişinin ses düzeyi en fazla iki katına çıkarılabilir.
const MAX_VOLUME: f32 = 2.0;

/// Arayüzden (ve tepsiden) gelen istekler.
#[derive(Debug)]
pub enum Msg {
    Host {
        room: String,
        nickname: String,
    },
    Join {
        target: String,
        passphrase: String,
        nickname: String,
    },
    SwitchChannel(usize),
    Chat(String),
    ToggleMute,
    ToggleDeafen,
    Volume(String, f32),
    ToggleSilence(String),
    /// Koordinatörlüğü bu üyeye devret (yalnızca koordinatörken).
    HandOver(String),
    /// Ağ durumu ölçümü bitti.
    Network(engine::net::nat::NatReport),
    Leave,
    Settings(Settings),
    PttHeld(bool),
    Quit,
}

/// Kullanıcı ayarları (Ayarlar sekmesi). Yapılandırma dosyasına yazılır.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub nickname: String,
    pub ptt_key: String,
    pub ptt_release_ms: u64,
    /// Her basışta mikrofonu kapatıp açan tuş (boş: yok).
    pub mute_key: String,
    pub profile: Profile,
    pub agc: bool,
    pub echo_cancel: bool,
    pub denoise: bool,
    /// Kendi relay sunucularımız (virgülle ayrılmış metin, ayarlarda gösterildiği gibi).
    pub relays: String,
    /// n0 genel relay'leri yedek olarak kullanılsın mı?
    pub use_n0_relays: bool,
}

impl Settings {
    pub fn load() -> Self {
        let config = Config::load();
        Self {
            nickname: config
                .nickname
                .clone()
                .or_else(|| std::env::var("USERNAME").ok())
                .or_else(|| std::env::var("USER").ok())
                .unwrap_or_else(|| "misafir".into()),
            ptt_key: config.ptt_key.clone().unwrap_or_default(),
            ptt_release_ms: config
                .ptt_release_ms
                .unwrap_or(hotkey::DEFAULT_RELEASE_DELAY.as_millis() as u64),
            mute_key: config.mute_key.clone().unwrap_or_default(),
            profile: config
                .profile
                .as_deref()
                .and_then(|p| p.parse().ok())
                .unwrap_or_default(),
            agc: config.agc,
            echo_cancel: config.echo_cancel,
            denoise: config.denoise,
            relays: config.relays.join(", "),
            use_n0_relays: config.use_n0_relays,
        }
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let mut config = Config::load();
        config.nickname = Some(self.nickname.clone()).filter(|n| !n.trim().is_empty());
        config.ptt_key = Some(self.ptt_key.clone()).filter(|k| !k.trim().is_empty());
        config.ptt_release_ms = Some(self.ptt_release_ms);
        config.mute_key = Some(self.mute_key.clone()).filter(|k| !k.trim().is_empty());
        config.profile = Some(self.profile.name().to_string());
        config.agc = self.agc;
        config.echo_cancel = self.echo_cancel;
        config.denoise = self.denoise;
        config.relays = self
            .relay_list()
            .map(|l| l.own.iter().map(|u| u.to_string()).collect())
            .unwrap_or_default();
        config.use_n0_relays = self.use_n0_relays;
        config.save()
    }

    /// Ayarlardaki relay listesi; geçersizse hatası.
    pub fn relay_list(&self) -> anyhow::Result<RelayList> {
        RelayList::parse(&self.relays, self.use_n0_relays)
    }

    fn voice_options(&self) -> VoiceOptions {
        let config = Config::load();
        VoiceOptions {
            profile: self.profile,
            echo_cancel: self.echo_cancel,
            agc: self.agc,
            devices: engine::audio::device::DeviceChoice {
                input: engine::audio::device::Wanted::pick(None, config.input_device),
                output: engine::audio::device::Wanted::pick(None, config.output_device),
            },
        }
    }
}

/// Ayarların arayüze giden/gelen hâli (JSON). Profil adıyla taşınır.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDto {
    pub nickname: String,
    pub ptt_key: String,
    pub ptt_release_ms: u64,
    #[serde(default)]
    pub mute_key: String,
    pub profile: String,
    pub agc: bool,
    pub echo_cancel: bool,
    pub denoise: bool,
    pub relays: String,
    pub use_n0_relays: bool,
}

impl From<&Settings> for SettingsDto {
    fn from(s: &Settings) -> Self {
        Self {
            nickname: s.nickname.clone(),
            ptt_key: s.ptt_key.clone(),
            ptt_release_ms: s.ptt_release_ms,
            mute_key: s.mute_key.clone(),
            profile: s.profile.name().to_string(),
            agc: s.agc,
            echo_cancel: s.echo_cancel,
            denoise: s.denoise,
            relays: s.relays.clone(),
            use_n0_relays: s.use_n0_relays,
        }
    }
}

impl From<SettingsDto> for Settings {
    fn from(d: SettingsDto) -> Self {
        Self {
            nickname: d.nickname.trim().to_string(),
            ptt_key: d.ptt_key.trim().to_string(),
            ptt_release_ms: d.ptt_release_ms.min(2000),
            mute_key: d.mute_key.trim().to_string(),
            profile: d.profile.parse().unwrap_or_default(),
            agc: d.agc,
            echo_cancel: d.echo_cancel,
            denoise: d.denoise,
            relays: d.relays.trim().to_string(),
            use_n0_relays: d.use_n0_relays,
        }
    }
}

/// Arayüzün göstereceği her şey. Düz veri: arayüz iş parçacığına gönderilebilir.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// 0: giriş, 1: bağlanıyor, 2: oda.
    pub screen: i32,
    pub status: String,
    pub error: String,
    pub room_title: String,
    pub invite_code: String,
    pub passphrase: String,
    pub channels: Vec<ChannelView>,
    pub chat: Vec<ChatView>,
    pub chat_channel: String,
    pub muted: bool,
    pub deafened: bool,
    pub ptt_active: bool,
    pub link_text: String,
    pub voice_error: String,
    pub settings_status: String,
    /// Odayı biz yürütüyoruz: diğerlerine "Devret" gösterilir.
    pub coordinating: bool,
    /// Bağlantı hakkında Türkçe ipucu (CGNAT, UPnP…); yoksa boş.
    pub network_hint: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelView {
    pub name: String,
    pub current: bool,
    pub members: Vec<PeerView>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerView {
    pub id: String,
    pub name: String,
    pub me: bool,
    pub speaking: bool,
    pub level: i32,
    pub muted: bool,
    pub deafened: bool,
    pub afk: bool,
    pub volume: f32,
    /// Odayı bu kişi yürütüyor (koordinatör).
    pub coordinator: bool,
    /// Bağlantı özeti: "doğrudan · 24 ms", "relay · 80 ms", "host üzerinden".
    pub link: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatView {
    pub who: String,
    pub text: String,
    pub notice: bool,
}

enum Line {
    Chat(ChatLine),
    Notice(String),
}

/// Açık bir oturum.
struct Live {
    session: Session,
    voice: Option<Voice>,
    voice_error: Option<String>,
    me: PeerId,
    room_name: String,
    channels: Vec<String>,
    peers: Vec<PeerInfo>,
    lines: Vec<Line>,
    names: HashMap<PeerId, String>,
    gains: HashMap<PeerId, f32>,
    before_silence: HashMap<PeerId, f32>,
    speaking: HashSet<PeerId>,
    levels: HashMap<PeerId, u8>,
    link_text: String,
    asked_for_channel: bool,
    /// Odayı şu an yürüten üye (koordinatör).
    coordinator: Option<PeerId>,
    score_tick: u32,
    /// CGNAT ya da simetrik NAT arkasındayız (ağ raporundan).
    hard_nat: bool,
    /// Ağ durumu ipucu (CGNAT, UDP engeli, UPnP kapalı…).
    network_hint: Option<String>,
    /// Eş başına bağlantı (doğrudan/relay, gecikme), her saniye yenilenir.
    links: std::collections::BTreeMap<PeerId, engine::net::voice::PeerLink>,
}

impl Live {
    fn new(started: Started) -> Self {
        let me = started.session.me;
        Self {
            session: started.session,
            voice: started.voice,
            voice_error: started.voice_error,
            me,
            room_name: String::new(),
            channels: Vec::new(),
            peers: Vec::new(),
            lines: Vec::new(),
            names: HashMap::new(),
            gains: HashMap::new(),
            before_silence: HashMap::new(),
            speaking: HashSet::new(),
            levels: HashMap::new(),
            link_text: String::new(),
            asked_for_channel: false,
            coordinator: None,
            score_tick: 0,
            hard_nat: false,
            network_hint: None,
            links: Default::default(),
        }
    }

    fn myself(&self) -> Option<&PeerInfo> {
        self.peers.iter().find(|p| p.id == self.me)
    }

    fn voice_channel(&self) -> Option<ChannelId> {
        self.myself().and_then(|p| p.channel)
    }

    fn muted(&self) -> bool {
        self.myself().is_some_and(|p| p.muted)
    }

    fn deafened(&self) -> bool {
        self.myself().is_some_and(|p| p.deafened)
    }

    fn push(&mut self, line: Line) {
        self.lines.push(line);
        if self.lines.len() > CHAT_KEEP {
            let extra = self.lines.len() - CHAT_KEEP;
            self.lines.drain(..extra);
        }
    }

    fn remember_names(&mut self) {
        for peer in &self.peers {
            self.names.insert(peer.id, peer.name.clone());
        }
    }
}

pub struct Controller {
    settings: Settings,
    live: Option<Live>,
    ptt_held: bool,
    ptt_watcher: Option<hotkey::PushToTalk>,
    mute_watcher: Option<hotkey::ToggleKey>,
    status: String,
    error: String,
    settings_status: String,
    connecting: bool,
    msg_tx: mpsc::UnboundedSender<Msg>,
    publish: Box<dyn Fn(View) + Send>,
    quit: Box<dyn Fn() + Send>,
}

impl Controller {
    pub fn new(
        settings: Settings,
        msg_tx: mpsc::UnboundedSender<Msg>,
        publish: impl Fn(View) + Send + 'static,
        quit: impl Fn() + Send + 'static,
    ) -> Self {
        let mut controller = Self {
            settings,
            live: None,
            ptt_held: false,
            ptt_watcher: None,
            mute_watcher: None,
            status: String::new(),
            error: String::new(),
            settings_status: String::new(),
            connecting: false,
            msg_tx,
            publish: Box::new(publish),
            quit: Box::new(quit),
        };
        controller.restart_hotkeys();
        controller
    }

    /// Denetleyicinin ana döngüsü.
    pub async fn run(mut self, mut msgs: mpsc::UnboundedReceiver<Msg>) {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        self.render();
        loop {
            let (events, speaking, levels) = match self.live.as_mut() {
                Some(Live { session, voice, .. }) => {
                    let (speaking, levels) = match voice.as_mut() {
                        Some(voice) => (
                            Some(&mut voice.io.speaking),
                            Some(&mut voice.io.peer_levels),
                        ),
                        None => (None, None),
                    };
                    (Some(&mut session.events), speaking, levels)
                }
                None => (None, None, None),
            };
            tokio::select! {
                msg = msgs.recv() => match msg {
                    Some(Msg::Quit) | None => {
                        self.leave().await;
                        (self.quit)();
                        return;
                    }
                    Some(msg) => self.handle(msg).await,
                },
                event = next_event(events) => match event {
                    Some(event) => self.on_event(event).await,
                    None => {
                        self.close_live("oda kapandı");
                    }
                },
                set = next_watch(speaking) => {
                    if let Some(live) = self.live.as_mut() {
                        live.speaking = set;
                    }
                }
                bars = next_watch(levels) => {
                    if let Some(live) = self.live.as_mut() {
                        live.levels = bars;
                    }
                }
                _ = tick.tick() => {
                    if let Some(live) = self.live.as_mut()
                        && let Some(voice) = live.voice.as_ref()
                    {
                        let status = voice.mesh.link_status().await;
                        live.link_text = describe_link(&status);
                        let loss = voice.io.expected_loss.load(Relaxed);
                        if loss > 0 && !live.link_text.is_empty() {
                            live.link_text.push_str(&format!(" · kayıp %{loss}"));
                        }
                        live.links = status.per_peer.clone();
                        // En iyi host seçimi için puanımızı ~10 sn'de bir bildir.
                        live.score_tick += 1;
                        if live.score_tick % SCORE_EVERY == 0 {
                            let score = host_score(&status, live);
                            let _ = live.session.commands.send(Command::Score(score)).await;
                        }
                    }
                }
            }
            self.render();
        }
    }

    async fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Host { room, nickname } => {
                self.remember_nickname(&nickname);
                self.begin("Oda açılıyor…");
                let options = self.settings.voice_options();
                let nick = self.settings.nickname.clone();
                let relays = self.settings.relay_list().unwrap_or_default();
                let result = start::host(Some(room.as_str()), &nick, Some(&options), &relays).await;
                self.finish(result);
            }
            Msg::Join {
                target,
                passphrase,
                nickname,
            } => {
                self.remember_nickname(&nickname);
                self.begin("Odaya bağlanılıyor…");
                let options = self.settings.voice_options();
                let nick = self.settings.nickname.clone();
                let pass = Some(passphrase).filter(|p| !p.trim().is_empty());
                let relays = self.settings.relay_list().unwrap_or_default();
                let result = start::join(&target, pass, &nick, Some(&options), &relays).await;
                self.finish(result);
            }
            Msg::SwitchChannel(index) => {
                if let Some(live) = self.live.as_ref() {
                    let target = ChannelId(index as u8);
                    let next = (live.voice_channel() != Some(target)).then_some(target);
                    let _ = live
                        .session
                        .commands
                        .send(Command::SwitchChannel(next))
                        .await;
                }
            }
            Msg::Chat(text) => {
                let text = text.trim().to_string();
                if let Some(live) = self.live.as_ref()
                    && !text.is_empty()
                {
                    let channel = live.voice_channel().unwrap_or(ChannelId(0));
                    let _ = live
                        .session
                        .commands
                        .send(Command::Chat { channel, text })
                        .await;
                }
            }
            Msg::ToggleMute => {
                if let Some(live) = self.live.as_ref() {
                    let next = !live.muted();
                    let _ = live.session.commands.send(Command::SetMuted(next)).await;
                }
            }
            Msg::ToggleDeafen => {
                if let Some(live) = self.live.as_ref() {
                    let next = !live.deafened();
                    let _ = live.session.commands.send(Command::SetDeafened(next)).await;
                }
            }
            Msg::Volume(id, volume) => {
                if let Some(live) = self.live.as_mut()
                    && let Some(peer) = parse_id(&id)
                {
                    live.gains.insert(peer, volume.clamp(0.0, MAX_VOLUME));
                    live.before_silence.remove(&peer);
                    push_gains(live);
                }
            }
            Msg::Network(report) => {
                if let Some(live) = self.live.as_mut() {
                    live.hard_nat = report.hard_nat();
                    live.network_hint = report.hint();
                }
            }
            Msg::HandOver(id) => {
                if let Some(live) = self.live.as_ref()
                    && let Some(peer) = parse_id(&id)
                {
                    let _ = live.session.commands.send(Command::HandOver(peer)).await;
                }
            }
            Msg::ToggleSilence(id) => {
                if let Some(live) = self.live.as_mut()
                    && let Some(peer) = parse_id(&id)
                {
                    let now = live.gains.get(&peer).copied().unwrap_or(1.0);
                    if now == 0.0 {
                        let back = live.before_silence.remove(&peer).unwrap_or(1.0);
                        live.gains.insert(peer, back);
                    } else {
                        live.before_silence.insert(peer, now);
                        live.gains.insert(peer, 0.0);
                    }
                    push_gains(live);
                }
            }
            Msg::Leave => {
                self.leave().await;
                self.status = "Odadan ayrıldın.".into();
            }
            Msg::Settings(settings) => self.apply_settings(settings),
            Msg::PttHeld(held) => {
                self.ptt_held = held;
                self.apply_mic();
            }
            Msg::Quit => {}
        }
    }

    fn remember_nickname(&mut self, nickname: &str) {
        let nickname = nickname.trim();
        if !nickname.is_empty() && nickname != self.settings.nickname {
            self.settings.nickname = nickname.to_string();
            let _ = self.settings.save();
        }
    }

    fn begin(&mut self, status: &str) {
        self.connecting = true;
        self.error.clear();
        self.status = status.into();
        self.render();
    }

    fn finish(&mut self, result: anyhow::Result<Started>) {
        self.connecting = false;
        match result {
            Ok(started) => {
                self.status.clear();
                // Ağ durumunu arka planda ölç (CGNAT, UPnP, UDP): ipucu ve host puanı için.
                let endpoint = started.endpoint.clone();
                let tx = self.msg_tx.clone();
                tokio::spawn(async move {
                    let report = engine::net::nat::probe(&endpoint).await;
                    let _ = tx.send(Msg::Network(report));
                });
                self.live = Some(Live::new(started));
                self.apply_mic();
            }
            Err(err) => {
                self.status.clear();
                self.error = format!("Bağlanılamadı: {err:#}");
            }
        }
    }

    async fn on_event(&mut self, event: Event) {
        let Some(live) = self.live.as_mut() else {
            return;
        };
        match event {
            Event::Welcome { me, room } => {
                live.me = me;
                live.room_name = room.room_name;
                live.channels = room.channels;
                live.peers = room.peers;
                live.lines = room.recent_chat.into_iter().map(Line::Chat).collect();
                live.remember_names();
            }
            Event::Roster(peers) => {
                live.peers = peers;
                live.remember_names();
            }
            Event::Chat(line) => live.push(Line::Chat(line)),
            Event::Notice(text) => live.push(Line::Notice(text)),
            Event::Disconnected(reason) => {
                self.close_live(&reason);
                return;
            }
            // Göç için iç olaylar: oturum gözetmeni (engine::session) bunları kendisi işler.
            Event::Session { coordinator, .. } => live.coordinator = Some(coordinator),
            Event::Heartbeat { .. } | Event::Handover { .. } => return,
        }

        // Odaya ilk girişte "genel" kanalına otomatik katıl: arkadaşlar çoğu zaman
        // aynı kanalda buluşur ve kimse önce bir yere tıklamak zorunda kalmamalı.
        if !live.asked_for_channel && !live.channels.is_empty() && live.myself().is_some() {
            live.asked_for_channel = true;
            if live.voice_channel().is_none() {
                let _ = live
                    .session
                    .commands
                    .send(Command::SwitchChannel(Some(ChannelId(0))))
                    .await;
            }
        }
        self.sync_voice().await;
    }

    /// Ses mesh'ini oda listesine ve mikrofon/kulaklık kararına uydurur.
    async fn sync_voice(&mut self) {
        self.apply_mic();
        let Some(live) = self.live.as_ref() else {
            return;
        };
        let Some(voice) = live.voice.as_ref() else {
            return;
        };
        let channel = live.voice_channel();
        let members: Vec<PeerId> = match channel {
            Some(channel) => live
                .peers
                .iter()
                .filter(|p| p.channel == Some(channel))
                .map(|p| p.id)
                .collect(),
            None => Vec::new(),
        };
        voice.mesh.set_membership(channel, members).await;
    }

    /// Mikrofonun açık olup olmadığı tek bir karardır: susturulmamış ve (bas-konuş
    /// tuşu yoksa ya da basılıysa).
    fn apply_mic(&mut self) {
        let ptt_on = self.ptt_watcher.is_some();
        let Some(live) = self.live.as_ref() else {
            return;
        };
        let Some(voice) = live.voice.as_ref() else {
            return;
        };
        let open = !live.muted() && (!ptt_on || self.ptt_held);
        voice.io.mic_open.store(open, Relaxed);
        voice.io.hearing.store(!live.deafened(), Relaxed);
    }

    fn apply_settings(&mut self, settings: Settings) {
        if let Err(err) = settings.relay_list() {
            self.settings_status = format!("{err:#}");
            return;
        }
        if let Err(err) = check_hotkeys(&settings) {
            self.settings_status = err;
            return;
        }
        self.settings = settings;
        self.settings_status = match self.settings.save() {
            Ok(()) => "Kaydedildi.".into(),
            Err(err) => format!("Kaydedilemedi: {err:#}"),
        };
        if let Some(voice) = self.live.as_ref().and_then(|l| l.voice.as_ref()) {
            voice
                .io
                .profile
                .store(self.settings.profile.bits(), Relaxed);
            voice.io.agc.store(self.settings.agc, Relaxed);
            voice
                .io
                .echo_cancel
                .store(self.settings.echo_cancel, Relaxed);
            voice.io.denoise.store(self.settings.denoise, Relaxed);
        }
        self.restart_hotkeys();
        self.apply_mic();
    }

    /// Bas-konuş ve susturma tuşu izleyicilerini ayara göre (yeniden) başlatır.
    fn restart_hotkeys(&mut self) {
        self.ptt_watcher = None;
        self.mute_watcher = None;
        self.ptt_held = false;

        if let Ok(key) = self.settings.ptt_key.trim().parse::<hotkey::Key>() {
            let tx = self.msg_tx.clone();
            let delay = Duration::from_millis(self.settings.ptt_release_ms);
            match hotkey::PushToTalk::spawn(key, delay, move |held| {
                let _ = tx.send(Msg::PttHeld(held));
            }) {
                Ok(watcher) => self.ptt_watcher = Some(watcher),
                Err(err) => self.settings_status = err,
            }
        }

        if let Ok(key) = self.settings.mute_key.trim().parse::<hotkey::Key>() {
            let tx = self.msg_tx.clone();
            // Pencereden susturmayla aynı yol: odada değilken bir şey yapmaz.
            match hotkey::ToggleKey::spawn(key, move || {
                let _ = tx.send(Msg::ToggleMute);
            }) {
                Ok(watcher) => self.mute_watcher = Some(watcher),
                Err(err) => self.settings_status = err,
            }
        }
    }

    async fn leave(&mut self) {
        if let Some(mut live) = self.live.take() {
            let _ = live.session.commands.send(Command::Quit).await;
            // Koordinatörün adres kaydını kaldırması için kısa bir süre tanı.
            let _ = tokio::time::timeout(Duration::from_secs(2), live.session.events.recv()).await;
        }
    }

    fn close_live(&mut self, reason: &str) {
        self.live = None;
        self.error = format!("Bağlantı kapandı: {reason}");
    }

    fn render(&self) {
        let mut view = View {
            screen: if self.live.is_some() {
                2
            } else if self.connecting {
                1
            } else {
                0
            },
            status: self.status.clone(),
            error: self.error.clone(),
            settings_status: self.settings_status.clone(),
            ptt_active: self.ptt_held,
            ..View::default()
        };
        if let Some(live) = self.live.as_ref() {
            fill_room(&mut view, live);
        }
        (self.publish)(view);
    }
}

fn fill_room(view: &mut View, live: &Live) {
    let current = live.voice_channel();
    view.room_title = if live.room_name.is_empty() {
        "Oda".into()
    } else {
        live.room_name.clone()
    };
    view.invite_code = live.session.invite_code.clone();
    view.passphrase = live.session.passphrase.clone().unwrap_or_default();
    view.muted = live.muted();
    view.deafened = live.deafened();
    view.link_text = live.link_text.clone();
    view.coordinating = live.coordinator == Some(live.me);
    view.network_hint = live.network_hint.clone().unwrap_or_default();
    view.voice_error = live.voice_error.clone().unwrap_or_default();
    view.channels = live
        .channels
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let id = ChannelId(i as u8);
            ChannelView {
                name: name.clone(),
                current: current == Some(id),
                members: live
                    .peers
                    .iter()
                    .filter(|p| p.channel == Some(id))
                    .map(|p| PeerView {
                        id: hex_id(&p.id),
                        name: p.name.clone(),
                        me: p.id == live.me,
                        speaking: live.speaking.contains(&p.id),
                        level: i32::from(live.levels.get(&p.id).copied().unwrap_or(0)),
                        muted: p.muted,
                        deafened: p.deafened,
                        afk: p.afk,
                        volume: live.gains.get(&p.id).copied().unwrap_or(1.0),
                        coordinator: live.coordinator == Some(p.id),
                        link: peer_link(live, p),
                    })
                    .collect(),
            }
        })
        .collect();

    let viewing = current.unwrap_or(ChannelId(0));
    view.chat_channel = live
        .channels
        .get(viewing.0 as usize)
        .cloned()
        .unwrap_or_default();
    view.chat = live
        .lines
        .iter()
        .filter_map(|line| match line {
            Line::Chat(chat) if chat.channel == viewing => Some(ChatView {
                who: live
                    .names
                    .get(&chat.from)
                    .cloned()
                    .unwrap_or_else(|| chat.from.short()),
                text: chat.text.clone(),
                notice: false,
            }),
            Line::Chat(_) => None,
            Line::Notice(text) => Some(ChatView {
                who: String::new(),
                text: text.clone(),
                notice: true,
            }),
        })
        .collect();
}

fn push_gains(live: &Live) {
    if let Some(voice) = live.voice.as_ref() {
        let _ = voice.io.peer_gains.send(live.gains.clone());
    }
}

/// Puan bildirimi kaç saniyede bir (MIMARI.md §7.4).
const SCORE_EVERY: u32 = 10;

/// Kendi koordinatörlük puanımız: kanaldaki eşlere doğrudan bağlantı oranı ve gecikme.
/// Zor NAT için şimdilik sezgi: hiç doğrudan bağlantı yokken relay kullanıyorsak.
fn host_score(status: &engine::net::voice::LinkStatus, live: &Live) -> HostScore {
    let peers = live
        .voice_channel()
        .map(|c| {
            live.peers
                .iter()
                .filter(|p| p.channel == Some(c) && p.id != live.me)
                .count()
        })
        .unwrap_or(0);
    let rtts: Vec<u128> = status
        .per_peer
        .values()
        .map(|l| l.rtt.as_millis())
        .collect();
    let avg = if rtts.is_empty() {
        0
    } else {
        (rtts.iter().sum::<u128>() / rtts.len() as u128).min(u128::from(u16::MAX)) as u16
    };
    HostScore {
        hard_nat: live.hard_nat || (status.relayed > 0 && status.direct == 0),
        direct_peers: status.direct.min(255) as u8,
        peers: peers.min(255) as u8,
        avg_rtt_ms: avg,
    }
}

/// Bir eşe bağlantımızın kısa özeti (kişi satırında gösterilir).
fn peer_link(live: &Live, peer: &PeerInfo) -> String {
    if peer.id == live.me {
        return String::new();
    }
    let same_channel = live.voice_channel().is_some() && peer.channel == live.voice_channel();
    match live.links.get(&peer.id) {
        Some(link) => format!(
            "{} · {} ms",
            if link.relayed { "relay" } else { "doğrudan" },
            link.rtt.as_millis()
        ),
        None if same_channel && live.voice.is_some() => "host üzerinden".into(),
        None => String::new(),
    }
}

fn describe_link(status: &engine::net::voice::LinkStatus) -> String {
    if status.peers() == 0 && status.via_hub == 0 {
        return String::new();
    }
    let mut parts = Vec::new();
    if status.direct > 0 {
        parts.push(format!("{} doğrudan", status.direct));
    }
    if status.relayed > 0 {
        parts.push(format!("{} relay", status.relayed));
    }
    if status.via_hub > 0 {
        parts.push(format!("{} host üzerinden", status.via_hub));
    }
    if let Some(rtt) = status.worst_rtt {
        parts.push(format!("{} ms", rtt.as_millis()));
    }
    parts.join(" · ")
}

fn hex_id(id: &PeerId) -> String {
    id.0.iter().map(|b| format!("{b:02x}")).collect()
}

fn parse_id(hex: &str) -> Option<PeerId> {
    if hex.len() != 64 {
        return None;
    }
    let mut bytes = [0u8; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(PeerId(bytes))
}

/// Kısayol tuşu ayarlarını denetler: adlar geçerli mi, bas-konuş ile susturma aynı
/// tuş mu? (Aynı tuş olsaydı her konuşmaya başlayışta mikrofon kapanırdı.)
fn check_hotkeys(settings: &Settings) -> Result<(), String> {
    let parse = |name: &str| -> Result<Option<hotkey::Key>, String> {
        match name.trim() {
            "" => Ok(None),
            name => name.parse().map(Some),
        }
    };
    let ptt = parse(&settings.ptt_key)?;
    let mute = parse(&settings.mute_key)?;
    if ptt.is_some() && ptt == mute {
        return Err("Susturma tuşu bas-konuş tuşuyla aynı olamaz.".into());
    }
    Ok(())
}

async fn next_event(events: Option<&mut mpsc::Receiver<Event>>) -> Option<Event> {
    match events {
        Some(events) => events.recv().await,
        None => std::future::pending().await,
    }
}

async fn next_watch<T: Clone>(rx: Option<&mut watch::Receiver<T>>) -> T {
    match rx {
        Some(rx) => {
            if rx.changed().await.is_ok() {
                rx.borrow_and_update().clone()
            } else {
                std::future::pending().await
            }
        }
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys_must_be_real_keys_and_differ() {
        let with = |ptt: &str, mute: &str| Settings {
            ptt_key: ptt.into(),
            mute_key: mute.into(),
            ..test_settings()
        };
        assert!(
            check_hotkeys(&with("", "")).is_ok(),
            "ikisi de boş olabilir"
        );
        assert!(check_hotkeys(&with("Mouse4", "Pause")).is_ok());
        assert!(check_hotkeys(&with("", "Pause")).is_ok());
        assert!(check_hotkeys(&with("Mouse4", "")).is_ok());
        assert!(check_hotkeys(&with("Mouse4", "nonsense")).is_err());
        assert!(check_hotkeys(&with("nonsense", "")).is_err());
        let same = check_hotkeys(&with("Mouse4", "xbutton1")).unwrap_err();
        assert!(same.contains("aynı"), "{same}");
    }

    #[test]
    fn the_mute_key_survives_the_trip_through_the_interface() {
        let settings = Settings {
            mute_key: "Pause".into(),
            ..test_settings()
        };
        let back = Settings::from(SettingsDto::from(&settings));
        assert_eq!(back, settings);
        // Eski arayüzden (alan yok) gelen ayar: susturma tuşu yok sayılır.
        let mut json = serde_json::to_value(SettingsDto::from(&settings)).unwrap();
        json.as_object_mut().unwrap().remove("muteKey");
        let old: SettingsDto = serde_json::from_value(json).unwrap();
        assert_eq!(old.mute_key, "");
    }

    fn test_settings() -> Settings {
        Settings {
            nickname: "ayşe".into(),
            ptt_key: String::new(),
            ptt_release_ms: 150,
            mute_key: String::new(),
            profile: Profile::Normal,
            agc: true,
            echo_cancel: false,
            denoise: true,
            relays: String::new(),
            use_n0_relays: true,
        }
    }

    #[test]
    fn peer_ids_survive_the_trip_through_the_interface() {
        let id = PeerId([0xab; 32]);
        assert_eq!(parse_id(&hex_id(&id)), Some(id));
        assert_eq!(parse_id("zz"), None);
        assert_eq!(parse_id(&"g".repeat(64)), None);
    }

    #[test]
    fn link_text_reads_naturally() {
        let mut status = engine::net::voice::LinkStatus::default();
        assert_eq!(describe_link(&status), "");
        status.direct = 2;
        status.relayed = 1;
        status.worst_rtt = Some(Duration::from_millis(42));
        assert_eq!(describe_link(&status), "2 doğrudan · 1 relay · 42 ms");
        status.via_hub = 1;
        assert_eq!(
            describe_link(&status),
            "2 doğrudan · 1 relay · 1 host üzerinden · 42 ms"
        );
    }

    /// Uçtan uca: bir denetleyici oda açar, ikincisi davet koduyla katılır; ikisi de
    /// "genel" kanalında birbirini görür ve sohbet karşıya ulaşır. Gerçek ağ (n0 relay)
    /// gerektirir: `cargo test -p app -- --ignored --nocapture`.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "ağ gerektirir"]
    async fn two_controllers_meet_in_a_room() {
        use std::sync::{Arc, Mutex};

        fn spawn(nickname: &str) -> (mpsc::UnboundedSender<Msg>, Arc<Mutex<View>>) {
            let (tx, rx) = mpsc::unbounded_channel();
            let last = Arc::new(Mutex::new(View::default()));
            let sink = last.clone();
            let settings = Settings {
                nickname: nickname.into(),
                ptt_key: String::new(),
                ptt_release_ms: 150,
                mute_key: String::new(),
                profile: Profile::Normal,
                agc: true,
                echo_cancel: false,
                denoise: true,
                relays: String::new(),
                use_n0_relays: true,
            };
            let controller = Controller::new(
                settings,
                tx.clone(),
                move |view| *sink.lock().unwrap() = view,
                || {},
            );
            tokio::spawn(controller.run(rx));
            (tx, last)
        }

        async fn wait_for(
            view: &Arc<std::sync::Mutex<View>>,
            what: &str,
            ok: impl Fn(&View) -> bool,
        ) {
            for _ in 0..300 {
                if ok(&view.lock().unwrap()) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            panic!(
                "zaman aşımı: {what}; son görünüm: {:?}",
                view.lock().unwrap()
            );
        }

        let (host_tx, host_view) = spawn("ayse");
        host_tx
            .send(Msg::Host {
                room: String::new(),
                nickname: "ayse".into(),
            })
            .unwrap();
        wait_for(&host_view, "oda açıldı", |v| {
            v.screen == 2 && !v.invite_code.is_empty()
        })
        .await;
        let code = host_view.lock().unwrap().invite_code.clone();
        eprintln!("davet kodu: {code}");

        let (guest_tx, guest_view) = spawn("mehmet");
        guest_tx
            .send(Msg::Join {
                target: code,
                passphrase: String::new(),
                nickname: "mehmet".into(),
            })
            .unwrap();
        let both_in_general = |v: &View| {
            v.channels
                .first()
                .is_some_and(|c| c.current && c.members.len() == 2)
        };
        wait_for(&guest_view, "misafir genel kanalda", both_in_general).await;
        wait_for(&host_view, "ev sahibi misafiri görüyor", both_in_general).await;

        guest_tx.send(Msg::Chat("merhaba".into())).unwrap();
        wait_for(&host_view, "sohbet ulaştı", |v| {
            v.chat
                .iter()
                .any(|l| l.who == "mehmet" && l.text == "merhaba")
        })
        .await;

        guest_tx.send(Msg::ToggleMute).unwrap();
        wait_for(&host_view, "susturma görünüyor", |v| {
            v.channels[0]
                .members
                .iter()
                .any(|p| p.name == "mehmet" && p.muted)
        })
        .await;

        let v = host_view.lock().unwrap().clone();
        eprintln!(
            "ses: {}",
            if v.voice_error.is_empty() {
                "açık".into()
            } else {
                v.voice_error.clone()
            }
        );

        // Host göçü: host ayrılır, misafir odada kalır ve koordinatör olur.
        host_tx.send(Msg::Quit).unwrap();
        wait_for(&guest_view, "misafir devraldı", |v| {
            v.screen == 2
                && v.channels.first().is_some_and(|c| c.members.len() == 1)
                && v.chat
                    .iter()
                    .any(|l| l.text.contains("odayı artık sen yürütüyorsun"))
        })
        .await;
        assert!(
            guest_view
                .lock()
                .unwrap()
                .chat
                .iter()
                .any(|l| l.text == "merhaba"),
            "sohbet geçmişi devirden sağ çıktı"
        );
        guest_tx.send(Msg::Quit).unwrap();
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}
