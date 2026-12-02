//! Oturum gözetmeni: host göçü (MIMARI.md §7.3).
//!
//! Arayüz tek bir `Session` tutar (komut ve olay kanalları). Gözetmen bu kanalların
//! arkasında asıl bağlantıyı yönetir ve koordinatör giderse onu değiştirir:
//!
//! - **Koordinatör ayrılırsa** (`Handover`) ya da **bağlantı koparsa / 5 sn heartbeat
//!   gelmezse**: katılım sırasında bir sonraki kişi (halef) koordinatörlüğü devralır.
//!   Halef odanın kimlik anahtarıyla aynı kimliği üstlenir; böylece davet kodu ve oda
//!   adı değişmez, yeni gelenler de odayı bulur.
//! - **Halef değilsek**: aynı oda kimliğine yeniden bağlanırız (yeni koordinatöre).
//! - **Halefsek ama devir mesajı gelmediyse**: önce eski koordinatöre ulaşmayı deneriz
//!   (dolaylı yoklama). Ulaşırsak bağlantı sorunu bizdeymiş: devralmayız. Bu, tek bir
//!   üyenin bağlantı sorununun odayı ikiye bölmesini önler.
//!
//! Arayüz göç sırasında yalnızca yeni bir `Welcome` (güncel oda listesi) ve bir bilgi
//! satırı görür; ses mesh'i kendi bağlantılarıyla akmaya devam eder.
//!
//! Bilinen sınır: eski koordinatör hayattayken halef onu hiçbir yoldan duyamazsa
//! (ağ bölünmesi) iki koordinatör oluşabilir. Yeniden bağlanan istemciler daha yüksek
//! epoch'u kabul eder; eski koordinatörde kalanlar onunla devam eder.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use iroh::{Endpoint, SecretKey};
use tokio::sync::mpsc;
use tracing::{debug, info};

use crate::auth::{Admission, Key, RoomSecret};
use crate::net::control::{Client, Coordinator};
use crate::net::endpoint::{to_endpoint_id, to_peer_id};
use crate::net::voice::VoiceMesh;
use crate::net::{Command, Event, Session};
use crate::proto::{PeerId, RoomSnapshot};
use crate::room::Room;
use crate::room::succession::{self, FailureDetector, Liveness};

/// Arayüze iletilen olay kuyruğu derinliği.
const EVENT_DEPTH: usize = 256;
/// Heartbeat izleme aralığı.
const WATCH_INTERVAL: Duration = Duration::from_millis(500);
/// Yeni koordinatöre tek bir bağlanma denemesinin süresi.
const ATTEMPT_TIMEOUT: Duration = Duration::from_secs(5);
/// Sohbet geçmişinin halefe aktarılan kısmı.
const CHAT_KEEP: usize = 200;

/// Odanın kimlik anahtarıyla bir uç nokta açar (halef koordinatör olurken).
pub type RoomBinder =
    Arc<dyn Fn(SecretKey) -> Pin<Box<dyn Future<Output = Result<Endpoint>> + Send>> + Send + Sync>;

/// Odaya nasıl girildiği: halef, yeni gelenleri aynı şekilde kabul etmek zorunda.
#[derive(Debug, Clone)]
pub enum Access {
    /// Ad ve parolayla bulunan oda.
    Named { name: String, passphrase: String },
    /// Davet koduyla bulunan oda (isteğe bağlı parola).
    Invite { passphrase: String },
}

/// Göç ayarları.
#[derive(Clone)]
pub struct Options {
    /// Kendi uç noktamız: ses mesh'i ve (katılan olarak) kontrol bağlantısı bunun
    /// üzerinden. Odayı ilk açan için oda uç noktasıyla aynıdır.
    pub personal: Endpoint,
    pub nickname: String,
    pub access: Access,
    pub mesh: Option<VoiceMesh>,
    pub bind_room: RoomBinder,
    /// Halef olmayan bir üyenin yeni koordinatörü bekleme süresi.
    pub reconnect_patience: Duration,
    /// Halefin, devralmadan önce eski koordinatöre ulaşmayı denediği süre.
    pub indirect_probe: Duration,
    pub detector: FailureDetector,
}

impl Options {
    pub fn new(
        personal: Endpoint,
        nickname: impl Into<String>,
        access: Access,
        mesh: Option<VoiceMesh>,
        bind_room: RoomBinder,
    ) -> Self {
        Self {
            personal,
            nickname: nickname.into(),
            access,
            mesh,
            bind_room,
            reconnect_patience: Duration::from_secs(30),
            indirect_probe: Duration::from_secs(3),
            detector: FailureDetector::default(),
        }
    }
}

/// Bir oturumu gözetmene verir; arayüz dönen `Session`'ı kullanır.
pub fn supervise(inner: Session, options: Options) -> Session {
    let (ui_commands_tx, ui_commands) = mpsc::channel(EVENT_DEPTH);
    let (ui_events, ui_events_rx) = mpsc::channel(EVENT_DEPTH);
    let outer = Session {
        me: inner.me,
        invite_code: inner.invite_code.clone(),
        passphrase: inner.passphrase.clone(),
        commands: ui_commands_tx,
        events: ui_events_rx,
    };
    tokio::spawn(run(inner, options, ui_commands, ui_events));
    outer
}

/// Oda durumunun yerel kopyası: halef olursak bundan devralırız.
#[derive(Default)]
struct Mirror {
    me: Option<PeerId>,
    snapshot: Option<RoomSnapshot>,
    coordinator: Option<PeerId>,
    epoch: u64,
    room_key: Option<[u8; 32]>,
}

impl Mirror {
    fn observe(&mut self, event: &Event) {
        match event {
            Event::Welcome { me, room } => {
                self.me = Some(*me);
                self.snapshot = Some(room.clone());
            }
            Event::Roster(peers) => {
                if let Some(snapshot) = self.snapshot.as_mut() {
                    snapshot.peers = peers.clone();
                }
            }
            Event::Chat(line) => {
                if let Some(snapshot) = self.snapshot.as_mut() {
                    snapshot.recent_chat.push(line.clone());
                    if snapshot.recent_chat.len() > CHAT_KEEP {
                        let extra = snapshot.recent_chat.len() - CHAT_KEEP;
                        snapshot.recent_chat.drain(..extra);
                    }
                }
            }
            Event::Session {
                coordinator,
                epoch,
                room_key,
            } => {
                self.coordinator = Some(*coordinator);
                self.epoch = *epoch;
                self.room_key = Some(*room_key);
            }
            Event::Heartbeat { epoch } => self.epoch = self.epoch.max(*epoch),
            _ => {}
        }
    }

    fn coordinating(&self) -> bool {
        self.me.is_some() && self.me == self.coordinator
    }
}

/// Koordinatörü neden kaybettik?
enum Lost {
    Handover { successor: PeerId, epoch: u64 },
    Gone(String),
    Silent,
}

async fn run(
    mut inner: Session,
    options: Options,
    mut ui_commands: mpsc::Receiver<Command>,
    ui_events: mpsc::Sender<Event>,
) {
    let mut mirror = Mirror::default();
    let mut last_beat = Instant::now();
    // Göçten sonra gösterilecek bilgi: yeni `Welcome`'dan sonra gönderilir, yoksa arayüz
    // oda durumunu yenilerken onu silerdi.
    let mut pending_notice: Option<String> = None;
    let mut watchdog = tokio::time::interval(WATCH_INTERVAL);

    loop {
        let lost = tokio::select! {
            command = ui_commands.recv() => match command {
                Some(Command::Quit) | None => {
                    let _ = inner.commands.send(Command::Quit).await;
                    // Kapanış olaylarını (Disconnected) arayüze ulaştır.
                    while let Ok(Some(event)) =
                        tokio::time::timeout(Duration::from_secs(4), inner.events.recv()).await
                    {
                        let done = matches!(event, Event::Disconnected(_));
                        if !is_internal(&event) {
                            let _ = ui_events.send(event).await;
                        }
                        if done {
                            break;
                        }
                    }
                    // Odadan çıkıldı: kendi uç noktamızı da kapat (ses mesh'i dahil).
                    options.personal.close().await;
                    return;
                }
                Some(command) => {
                    let _ = inner.commands.send(command).await;
                    None
                }
            },
            event = inner.events.recv() => match event {
                // Koordinatörsek ve devrediyorsak (en iyi host), biz de yeni koordinatöre
                // katılan olarak bağlanırız. (Odadan çıkarken gelen devir yukarıda işlenir.)
                Some(Event::Handover { successor, epoch }) if Some(successor) != mirror.me => {
                    Some(Lost::Handover { successor, epoch })
                }
                Some(Event::Disconnected(reason)) if !mirror.coordinating() => {
                    Some(Lost::Gone(reason))
                }
                None if !mirror.coordinating() => Some(Lost::Gone("bağlantı kapandı".into())),
                None => {
                    let _ = ui_events.send(Event::Disconnected("oda kapandı".into())).await;
                    return;
                }
                Some(event) => {
                    mirror.observe(&event);
                    if matches!(event, Event::Heartbeat { .. } | Event::Session { .. }) {
                        last_beat = Instant::now();
                    }
                    let welcome = matches!(event, Event::Welcome { .. });
                    if !is_internal(&event) {
                        let _ = ui_events.send(event).await;
                    }
                    if welcome && let Some(notice) = pending_notice.take() {
                        let _ = ui_events.send(Event::Notice(notice)).await;
                    }
                    None
                }
            },
            _ = watchdog.tick() => {
                let silent = !mirror.coordinating()
                    && mirror.coordinator.is_some()
                    && options.detector.judge(last_beat.elapsed()) == Liveness::Dead;
                silent.then_some(Lost::Silent)
            }
        };

        let Some(lost) = lost else {
            continue;
        };
        match migrate(&options, &mirror, lost).await {
            Ok((session, notice)) => {
                inner = session;
                last_beat = Instant::now();
                pending_notice = notice;
            }
            Err(err) => {
                let _ = ui_events
                    .send(Event::Disconnected(format!("{err:#}")))
                    .await;
                return;
            }
        }
    }
}

/// Arayüzün görmesi gerekmeyen iç olaylar. `Session` iletilir: arayüz kimin odayı
/// yürüttüğünü gösterebilsin (devirden sonra yenisi gelir).
fn is_internal(event: &Event) -> bool {
    matches!(event, Event::Heartbeat { .. } | Event::Handover { .. })
}

/// Koordinatör gitti: ya devral ya da yenisine bağlan.
async fn migrate(
    options: &Options,
    mirror: &Mirror,
    lost: Lost,
) -> Result<(Session, Option<String>)> {
    let me = mirror.me.context("oda bilgisi yok")?;
    let snapshot = mirror.snapshot.as_ref().context("oda bilgisi yok")?;
    let room_key = mirror.room_key.context("odanın anahtarı yok")?;
    let departed = mirror.coordinator.context("koordinatör bilinmiyor")?;
    let room_secret = SecretKey::from_bytes(&room_key);
    let room_id = to_peer_id(room_secret.public());

    let handover = matches!(lost, Lost::Handover { .. });
    let (successor, epoch) = match lost {
        Lost::Handover { successor, epoch } => (successor, epoch),
        Lost::Gone(reason) => {
            debug!("koordinatör bağlantısı koptu: {reason}");
            (
                succession::successor(&snapshot.peers, &departed).context("odada kimse kalmadı")?,
                mirror.epoch + 1,
            )
        }
        Lost::Silent => {
            debug!("koordinatörden 5 sn'dir heartbeat yok");
            (
                succession::successor(&snapshot.peers, &departed).context("odada kimse kalmadı")?,
                mirror.epoch + 1,
            )
        }
    };

    if successor == me {
        if !handover {
            // Dolaylı yoklama: koordinatör gerçekten gitti mi, yoksa sorun bizim
            // bağlantımızda mı?
            if let Ok(Ok(session)) = tokio::time::timeout(
                options.indirect_probe,
                connect(options, room_id, mirror.epoch),
            )
            .await
            {
                info!("koordinatör hâlâ orada; devralınmadı");
                return Ok((session, None));
            }
        } else {
            // Eski koordinatörün uç noktasını kapatmasına fırsat ver.
            tokio::time::sleep(Duration::from_millis(400)).await;
        }
        let session =
            take_over(options, snapshot, departed, epoch, me, room_secret, room_id).await?;
        info!("koordinatörlük devralındı (epoch {epoch})");
        return Ok((
            session,
            Some("koordinatör ayrıldı; odayı artık sen yürütüyorsun".into()),
        ));
    }

    // Halef biz değiliz: yeni koordinatörün odayı açmasını bekleyip bağlan.
    if handover {
        tokio::time::sleep(Duration::from_millis(800)).await;
    }
    let deadline = Instant::now() + options.reconnect_patience;
    loop {
        // Ölü bir adrese yapılan tek bir deneme uzun sürebilir; denemeleri kısa tut.
        let attempt = tokio::time::timeout(ATTEMPT_TIMEOUT, connect(options, room_id, epoch))
            .await
            .unwrap_or_else(|_| Err(anyhow::anyhow!("deneme zaman aşımına uğradı")));
        match attempt {
            Ok(session) => {
                return Ok((
                    session,
                    Some("koordinatör değişti; odaya yeniden bağlanıldı".into()),
                ));
            }
            Err(err) if Instant::now() < deadline => {
                debug!("yeni koordinatöre henüz bağlanılamadı: {err:#}");
                tokio::time::sleep(Duration::from_millis(700)).await;
            }
            Err(err) => return Err(err.context("oda kapandı: yeni koordinatöre ulaşılamadı")),
        }
    }
}

/// Oda kimliğine (o an kim koordinatörse ona) katılan olarak bağlanır. Daha eski bir
/// dönemin koordinatörüne (ör. kapanmakta olan eski host) bağlanırsak bağlantıyı bırakır.
async fn connect(options: &Options, room_id: PeerId, min_epoch: u64) -> Result<Session> {
    let key = match &options.access {
        Access::Named { name, passphrase } => RoomSecret::derive(name, passphrase)?.key().clone(),
        Access::Invite { passphrase } => Key::for_invite(passphrase, &room_id)?,
    };
    let target = to_endpoint_id(&room_id)?;
    let mut session = Client::connect(
        options.personal.clone(),
        target,
        &key,
        &options.nickname,
        options.mesh.clone(),
    )
    .await?;

    // İlk iki olay Welcome ve Session'dır; dönemi doğrula, sonra ikisini geri koy.
    let welcome = session.events.recv().await.context("karşılama gelmedi")?;
    let info = session
        .events
        .recv()
        .await
        .context("oturum bilgisi gelmedi")?;
    if let Event::Session { epoch, .. } = &info
        && *epoch < min_epoch
    {
        anyhow::bail!("eski dönemin koordinatörü (epoch {epoch} < {min_epoch})");
    }
    Ok(prepend(session, vec![welcome, info]))
}

/// Halef olarak odayı devralır.
async fn take_over(
    options: &Options,
    snapshot: &RoomSnapshot,
    departed: PeerId,
    epoch: u64,
    me: PeerId,
    room_secret: SecretKey,
    room_id: PeerId,
) -> Result<Session> {
    let admission = match &options.access {
        Access::Named { name, passphrase } => {
            Admission::room(&RoomSecret::derive(name, passphrase)?, passphrase)?
        }
        Access::Invite { passphrase } => Admission::invite(passphrase, &room_id)?,
    };
    let room = Room::restore(snapshot, epoch, &departed)?;
    let endpoint = (options.bind_room)(room_secret)
        .await
        .context("odanın kimliği üstlenilemedi")?;
    if let Some(mesh) = &options.mesh {
        mesh.clear_hub();
    }
    Coordinator::resume(endpoint, room, admission, me).await
}

/// Bir oturumun olay kanalının önüne olay ekler.
fn prepend(mut session: Session, first: Vec<Event>) -> Session {
    let (tx, rx) = mpsc::channel(EVENT_DEPTH);
    let mut events = std::mem::replace(&mut session.events, rx);
    tokio::spawn(async move {
        for event in first {
            if tx.send(event).await.is_err() {
                return;
            }
        }
        while let Some(event) = events.recv().await {
            if tx.send(event).await.is_err() {
                return;
            }
        }
    });
    session
}
