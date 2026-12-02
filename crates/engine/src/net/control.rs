//! The control plane: the coordinator server and the joining client.
//!
//! The crucial point of the design: **the host's own actions go through the same
//! function as actions arriving from the network** (`apply`). With a shortcut just for
//! the host, the room the host sees and the room everyone else sees would drift apart.
//!
//! The flow:
//! ```text
//! coordinator                            joiner
//!     │── Challenge{nonce} ───────────────▶│
//!     │◀── Hello{name, MAC(key, nonce)} ───│
//!     │── Welcome{you, room} ─────────────▶│   (or Rejected)
//!     │── Roster / Chat / Notice ─────────▶│   (broadcast)
//!     │◀── SwitchChannel / Chat / Leave ───│
//! ```

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use iroh::endpoint::{Connection, RecvStream, SendStream};
use iroh::{Endpoint, EndpointAddr};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::sync::{Mutex, broadcast, mpsc};
use tracing::{debug, info, warn};

use super::endpoint::to_peer_id;
use super::voice::VoiceMesh;
use super::{Command, Event, Session, now};
use crate::auth::{self, Admission, Key};
use crate::invite;
use crate::proto::forward;
use crate::proto::{self, MAX_MESSAGE_BYTES, PeerId, ToCoordinator, ToPeer, VoiceHeader};
use crate::room::Room;
use crate::room::succession::{self, HandoverPolicy, HostScore};

/// Depth of the broadcast channel. A slow client that falls this far behind is
/// resynchronised with a full roster to keep it consistent.
const BROADCAST_DEPTH: usize = 512;
/// Kimliği henüz doğrulanmamış (el sıkışması süren) bağlantıların üst sınırı.
const MAX_PENDING_HANDSHAKES: usize = 32;
/// El sıkışmanın (QUIC + kimlik kanıtı) tamamlanması için süre.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// The interface event queue.
const EVENT_DEPTH: usize = 256;
/// How long `join --retry` waits between attempts to reach the room.
const RETRY_PAUSE: Duration = Duration::from_secs(2);
/// What a join that never reached the room says.
const UNREACHABLE: &str =
    "could not reach the room — the code, room name or passphrase may be wrong, or the room closed";

// ── Framing ─────────────────────────────────────────────────────────────────────

async fn write_msg<T: Serialize>(stream: &mut SendStream, message: &T) -> Result<()> {
    let framed = proto::encode(message)?;
    stream
        .write_all(&framed)
        .await
        .context("could not write to the stream")?;
    Ok(())
}

async fn read_msg<T: DeserializeOwned>(stream: &mut RecvStream) -> Result<T> {
    let mut header = [0u8; 4];
    stream
        .read_exact(&mut header)
        .await
        .context("the stream closed")?;
    let len = u32::from_le_bytes(header) as usize;
    if len > MAX_MESSAGE_BYTES {
        bail!("the other side announced a {len} byte message — over the limit");
    }
    let mut body = vec![0u8; len];
    stream
        .read_exact(&mut body)
        .await
        .context("the message was cut short")?;
    proto::decode(&body)
}

// ── Coordinator ────────────────────────────────────────────────────────────────

pub(crate) struct Shared {
    room: Mutex<Room>,
    /// Koordinatörün üye kimliği (oda listesinde).
    coordinator: PeerId,
    /// Odanın kimlik anahtarı; halef bununla aynı kimliği üstlenir.
    room_key: [u8; 32],
    /// Üyelerin son bildirdiği koordinatörlük puanları.
    scores: std::sync::Mutex<HashMap<PeerId, (HostScore, Instant)>>,
    /// Bu koordinatör dönemi ne zaman başladı (histerezisin ısınma süresi için).
    started: Instant,
    /// Her bağlı istemcinin kontrol bağlantısı: koordinatör üzerinden iletim için.
    links: std::sync::Mutex<HashMap<PeerId, Connection>>,
    /// The broadcast that reaches every connected peer **and** the host's own
    /// interface.
    broadcast: broadcast::Sender<ToPeer>,
    admission: Admission,
}

impl Shared {
    /// The single point of truth: every action is applied to the room here and the
    /// result is broadcast.
    async fn apply(&self, from: PeerId, message: ToCoordinator) -> Result<()> {
        let mut room = self.room.lock().await;
        match message {
            ToCoordinator::Hello { .. } => bail!("the handshake is already complete"),

            ToCoordinator::SwitchChannel { channel } => {
                room.switch_channel(&from, channel)?;
                let _ = self.broadcast.send(ToPeer::Roster {
                    peers: room.roster(),
                });
            }

            ToCoordinator::Chat { channel, text } => {
                let line = room.post_chat(&from, channel, &text, now())?;
                let _ = self.broadcast.send(ToPeer::Chat(line));
            }

            ToCoordinator::SetMuted { muted } => {
                room.set_muted(&from, muted)?;
                let _ = self.broadcast.send(ToPeer::Roster {
                    peers: room.roster(),
                });
            }

            ToCoordinator::SetDeafened { deafened } => {
                room.set_deafened(&from, deafened)?;
                let _ = self.broadcast.send(ToPeer::Roster {
                    peers: room.roster(),
                });
            }

            ToCoordinator::SetAfk { afk } => {
                room.set_afk(&from, afk)?;
                let _ = self.broadcast.send(ToPeer::Roster {
                    peers: room.roster(),
                });
            }

            ToCoordinator::Leave => {
                if let Ok(mut scores) = self.scores.lock() {
                    scores.remove(&from);
                }
                if let Some(peer) = room.leave(&from) {
                    let _ = self.broadcast.send(ToPeer::Notice {
                        text: format!("{} left the room", peer.name),
                    });
                    let _ = self.broadcast.send(ToPeer::Roster {
                        peers: room.roster(),
                    });
                }
            }

            ToCoordinator::Score {
                hard_nat,
                direct_peers,
                peers,
                avg_rtt_ms,
            } => {
                anyhow::ensure!(room.get(&from).is_some(), "you are not in the room");
                let score = HostScore {
                    hard_nat,
                    direct_peers,
                    peers,
                    avg_rtt_ms,
                };
                if let Ok(mut scores) = self.scores.lock() {
                    scores.insert(from, (score, Instant::now()));
                }
            }
        }
        Ok(())
    }

    /// En iyi host denetimi (MIMARI.md §7.4): belirgin şekilde daha iyi bir aday
    /// uzunca bir süre öndeyse onu döndürür.
    fn better_host(&self, policy: &mut HandoverPolicy, room: &Room) -> Option<PeerId> {
        let scores = self.scores.lock().ok()?;
        let fresh = |at: &Instant| at.elapsed() < SCORE_FRESHNESS;
        let current = scores
            .get(&self.coordinator)
            .filter(|(_, at)| fresh(at))
            .map(|(score, _)| score.value())?;
        let candidates: Vec<(PeerId, HostScore)> = scores
            .iter()
            .filter(|(id, (_, at))| **id != self.coordinator && fresh(at) && room.get(id).is_some())
            .map(|(id, (score, _))| (*id, *score))
            .collect();
        policy.observe(self.started.elapsed(), current, &candidates)
    }
}

/// Bu kadar eski puanlar değerlendirmeye girmez.
const SCORE_FRESHNESS: Duration = Duration::from_secs(30);
/// En iyi host denetiminin aralığı.
const HOST_CHECK_INTERVAL: Duration = Duration::from_secs(5);

pub struct Coordinator;

impl Coordinator {
    /// Opens the room and starts accepting incoming connections.
    pub async fn spawn(
        endpoint: Endpoint,
        room: Room,
        admission: Admission,
        host_name: &str,
        voice: Option<VoiceMesh>,
    ) -> Result<Session> {
        let me = to_peer_id(endpoint.id());
        let mut room = room;
        room.join(me, host_name)
            .context("the host nickname is invalid")?;
        Self::start(endpoint, room, admission, me, voice).await
    }

    /// Halef olarak devralır (MIMARI.md §7.3). `endpoint` odanın kimliğiyle (oda
    /// anahtarı) açılmıştır; `room` halefin elindeki kopyadan geri yüklenmiş durumdur ve
    /// yerel üye `me` (halefin kendi kimliği) zaten içindedir. Ses mesh'i halefin kendi
    /// uç noktasında kalır; bu uç nokta yalnızca kontrol bağlantılarını karşılar.
    pub async fn resume(
        endpoint: Endpoint,
        room: Room,
        admission: Admission,
        me: PeerId,
    ) -> Result<Session> {
        anyhow::ensure!(room.get(&me).is_some(), "halef geri yüklenen odada yok");
        Self::start(endpoint, room, admission, me, None).await
    }

    async fn start(
        endpoint: Endpoint,
        room: Room,
        admission: Admission,
        me: PeerId,
        voice: Option<VoiceMesh>,
    ) -> Result<Session> {
        let invite_code = invite::encode(&to_peer_id(endpoint.id()).0);
        let room_key = endpoint.secret_key().to_bytes();
        let epoch = room.epoch();

        let (broadcast_tx, _) = broadcast::channel(BROADCAST_DEPTH);
        let shared = Arc::new(Shared {
            room: Mutex::new(room),
            links: std::sync::Mutex::new(HashMap::new()),
            broadcast: broadcast_tx,
            admission,
            coordinator: me,
            room_key,
            scores: std::sync::Mutex::new(HashMap::new()),
            started: Instant::now(),
        });

        let (event_tx, event_rx) = mpsc::channel(EVENT_DEPTH);
        let (command_tx, command_rx) = mpsc::channel(EVENT_DEPTH);

        // The host's interface listens to the same broadcast as everyone else.
        let snapshot = shared.room.lock().await.snapshot();
        event_tx
            .send(Event::Welcome { me, room: snapshot })
            .await
            .ok();
        event_tx
            .send(Event::Session {
                coordinator: me,
                epoch,
                room_key,
            })
            .await
            .ok();
        tokio::spawn(pump_broadcast_to_ui(
            shared.broadcast.subscribe(),
            event_tx.clone(),
        ));

        // Heartbeat: herkes koordinatörün hayatta olduğunu bilsin (MIMARI.md §7.3).
        let beating = Arc::downgrade(&shared);
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(succession::HEARTBEAT_INTERVAL);
            loop {
                ticker.tick().await;
                let Some(shared) = beating.upgrade() else {
                    return;
                };
                let epoch = shared.room.lock().await.epoch();
                let _ = shared.broadcast.send(ToPeer::Heartbeat { epoch });
            }
        });

        // En iyi host: belirgin şekilde daha iyi bir aday uzunca öndeyse odayı ona devret.
        let checking = Arc::downgrade(&shared);
        let room_endpoint = endpoint.clone();
        tokio::spawn(async move {
            let mut policy = HandoverPolicy::default();
            let mut ticker = tokio::time::interval(HOST_CHECK_INTERVAL);
            loop {
                ticker.tick().await;
                let Some(shared) = checking.upgrade() else {
                    return;
                };
                let choice = {
                    let room = shared.room.lock().await;
                    shared
                        .better_host(&mut policy, &room)
                        .map(|candidate| (candidate, room.epoch() + 1))
                };
                if let Some((successor, epoch)) = choice {
                    info!(
                        "koordinatörlük daha iyi bir adaya devrediliyor: {}",
                        successor.short()
                    );
                    hand_over(&shared, &room_endpoint, successor, epoch).await;
                    return;
                }
            }
        });

        tokio::spawn(accept_loop(endpoint.clone(), Some(shared.clone()), voice));
        tokio::spawn(host_commands(shared, command_rx, event_tx, endpoint, me));

        Ok(Session {
            me,
            invite_code,
            passphrase: None,
            commands: command_tx,
            events: event_rx,
        })
    }
}

/// Odayı `successor`'a devreder: herkese duyurur ve oda uç noktasını kapatır. Adres
/// kaydı geri alınmaz; halef aynı kimlikle yenisini yayımlar (boş kayıt onunkini
/// ezebilirdi). Koordinatörün kendi gözetmeni duyuruyu görünce yeni koordinatöre
/// katılan olarak bağlanır.
async fn hand_over(shared: &Shared, endpoint: &Endpoint, successor: PeerId, epoch: u64) {
    let _ = shared.broadcast.send(ToPeer::Handover { successor, epoch });
    tokio::time::sleep(Duration::from_millis(150)).await;
    endpoint.close().await;
}

/// Handles the host's own commands through the same path as network ones.
async fn host_commands(
    shared: Arc<Shared>,
    mut commands: mpsc::Receiver<Command>,
    events: mpsc::Sender<Event>,
    endpoint: Endpoint,
    me: PeerId,
) {
    while let Some(command) = commands.recv().await {
        if let Command::HandOver(successor) = command {
            let epoch = {
                let room = shared.room.lock().await;
                (room.get(&successor).is_some() && successor != me).then(|| room.epoch() + 1)
            };
            match epoch {
                Some(epoch) => {
                    hand_over(&shared, &endpoint, successor, epoch).await;
                    return;
                }
                None => {
                    let _ = events
                        .send(Event::Notice("bu kişiye devredilemez".into()))
                        .await;
                    continue;
                }
            }
        }
        if matches!(command, Command::Quit) {
            // Oda kapanmaz: katılım sırasında bir sonraki kişi devralır.
            let handover = {
                let room = shared.room.lock().await;
                succession::successor(&room.roster(), &me)
                    .map(|successor| (successor, room.epoch() + 1))
            };
            match handover {
                Some((successor, epoch)) => {
                    let _ = shared.broadcast.send(ToPeer::Handover { successor, epoch });
                }
                None => {
                    let _ = shared.broadcast.send(ToPeer::Notice {
                        text: "the room is closing — the coordinator left".into(),
                    });
                }
            }
            // A short breath so the broadcast reaches the clients.
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            // Before saying so: once the room has closed the interface exits, and the
            // process with it. Bir halef varsa adres kaydı geri alınmaz: halef aynı
            // kimlikle yenisini yayımlayacak, boş kayıt onunkini ezebilirdi.
            if handover.is_some() {
                endpoint.close().await;
            } else {
                super::endpoint::close_and_retract(&endpoint).await;
            }
            let _ = events
                .send(Event::Disconnected("the room was closed".into()))
                .await;
            break;
        }
        let Some(wire) = into_wire(command) else {
            continue;
        };
        if let Err(err) = shared.apply(me, wire).await {
            // The host's own error is not broadcast; it lands on their screen only.
            let _ = events
                .send(Event::Notice(format!("that did not work: {err}")))
                .await;
        }
    }
    endpoint.close().await;
}

/// Routes incoming connections by their ALPN.
///
/// The same endpoint accepts both control and voice connections. On peers that are not
/// the coordinator `control` is empty — they only answer voice connections.
pub(crate) async fn accept_loop(
    endpoint: Endpoint,
    control: Option<Arc<Shared>>,
    voice: Option<VoiceMesh>,
) {
    // GÜVENLİK: kimliği doğrulanmamış bağlantılar sınırlı sayıda ve sınırlı süre
    // bekletilir; aksi hâlde bağlantı açıp hiçbir şey göndermeyen biri (slowloris)
    // koordinatörün kaynaklarını tüketebilirdi.
    let pending = Arc::new(tokio::sync::Semaphore::new(MAX_PENDING_HANDSHAKES));
    while let Some(incoming) = endpoint.accept().await {
        let Ok(permit) = pending.clone().try_acquire_owned() else {
            debug!("çok fazla bekleyen bağlantı; yenisi reddedildi");
            incoming.refuse();
            continue;
        };
        let control = control.clone();
        let voice = voice.clone();
        tokio::spawn(async move {
            let mut accepting = match incoming.accept() {
                Ok(accepting) => accepting,
                Err(err) => {
                    debug!("could not accept an incoming connection: {err:#}");
                    return;
                }
            };
            let established = tokio::time::timeout(HANDSHAKE_TIMEOUT, async {
                let alpn = accepting.alpn().await?;
                let conn = accepting.await?;
                anyhow::Ok((alpn, conn))
            })
            .await;
            let (alpn, conn) = match established {
                Ok(Ok(pair)) => pair,
                Ok(Err(err)) => {
                    debug!("an incoming connection failed to establish: {err:#}");
                    return;
                }
                Err(_) => {
                    debug!("an incoming connection timed out during the handshake");
                    return;
                }
            };

            if alpn == proto::VOICE_ALPN {
                match voice {
                    Some(mesh) => {
                        drop(permit);
                        mesh.accept(conn)
                    }
                    None => debug!("a voice connection arrived but audio is not enabled"),
                }
                return;
            }

            let Some(shared) = control else {
                debug!("a control connection arrived but we are not the coordinator");
                return;
            };
            if let Some(notice) = proto::retired_notice(&alpn, proto::RETIRED_CONTROL_ALPNS) {
                // An older peer waits for the greeting on the stream the room opens.
                if let Ok((send, _recv)) = conn.open_bi().await {
                    let _ = reject(send, &notice).await;
                }
                return;
            }
            let peer = to_peer_id(conn.remote_id());
            if let Err(err) = serve_peer(shared.clone(), conn, peer, permit).await {
                debug!("{} ile oturum bitti: {err:#}", peer.short());
            }
            // However the connection ends (gracefully or not), the roster is cleaned.
            let _ = shared.apply(peer, ToCoordinator::Leave).await;
        });
    }
}

/// The nonce from the room's greeting. A room can also refuse straight away, as one on a
/// newer protocol does with an update notice; its reason is what the user needs to see.
fn challenge_nonce(greeting: ToPeer) -> Result<auth::Nonce> {
    match greeting {
        ToPeer::Challenge { nonce } => Ok(nonce),
        ToPeer::Rejected { reason } => bail!("you were not let into the room: {reason}"),
        _ => bail!("unexpected greeting message"),
    }
}

/// Turns an applicant away, with a reason.
///
/// To **make sure the reason arrives**, the stream is finished and we wait for it to be
/// read; otherwise the message is lost as the connection closes and the user sees a
/// meaningless "connection dropped" instead of "wrong password".
async fn reject(mut send: SendStream, reason: &str) -> Result<()> {
    write_msg(
        &mut send,
        &ToPeer::Rejected {
            reason: reason.to_string(),
        },
    )
    .await?;
    send.finish().ok();
    let _ = tokio::time::timeout(std::time::Duration::from_secs(5), send.stopped()).await;
    Ok(())
}

async fn serve_peer(
    shared: Arc<Shared>,
    conn: Connection,
    peer: PeerId,
    permit: tokio::sync::OwnedSemaphorePermit,
) -> Result<()> {
    let (mut send, mut recv) = conn
        .open_bi()
        .await
        .context("could not open the control stream")?;

    let nonce = auth::random_nonce();
    write_msg(&mut send, &ToPeer::Challenge { nonce }).await?;

    // Kimlik kanıtı (Hello) sınırlı sürede gelmeli.
    let hello: ToCoordinator = tokio::time::timeout(HANDSHAKE_TIMEOUT, read_msg(&mut recv))
        .await
        .context("the handshake timed out")??;
    let ToCoordinator::Hello { name, proof } = hello else {
        bail!("a different message arrived instead of the handshake");
    };

    // El sıkışma bitti: bekleyen bağlantı sayacından düş.
    drop(permit);
    if !shared.admission.admits(&nonce, &proof) {
        warn!("{} tried with the wrong password", peer.short());
        return reject(send, "wrong room password").await;
    }

    let (display_name, snapshot, epoch) = {
        let mut room = shared.room.lock().await;
        match room.join(peer, &name) {
            Ok(display_name) => (display_name, room.snapshot(), room.epoch()),
            Err(err) => {
                let reason = err.to_string();
                drop(room);
                return reject(send, &reason).await;
            }
        }
    };

    write_msg(
        &mut send,
        &ToPeer::Welcome {
            you: peer,
            room: snapshot,
            coordinator: shared.coordinator,
            epoch,
            room_key: shared.room_key,
        },
    )
    .await?;

    let mut updates = shared.broadcast.subscribe();
    let _ = shared.broadcast.send(ToPeer::Notice {
        text: format!("{display_name} joined the room"),
    });
    {
        let room = shared.room.lock().await;
        let _ = shared.broadcast.send(ToPeer::Roster {
            peers: room.roster(),
        });
    }

    // Koordinatör üzerinden iletim: bu istemcinin gönderdiği ses zarflarını hedefe aktar.
    if let Ok(mut links) = shared.links.lock() {
        links.insert(peer, conn.clone());
    }
    let forwarder = tokio::spawn(forward_loop(shared.clone(), conn.clone(), peer));

    // The write side that carries the broadcast to this peer.
    let writer = tokio::spawn(async move {
        loop {
            match updates.recv().await {
                Ok(message) => {
                    if write_msg(&mut send, &message).await.is_err() {
                        return;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(skipped)) => {
                    // Safer to make a lagging client rebuild its state than to send
                    // it an incomplete stream of messages.
                    debug!("{} fell {skipped} messages behind", peer.short());
                    let notice = ToPeer::Notice {
                        text: "your connection slowed down, some messages were skipped".into(),
                    };
                    if write_msg(&mut send, &notice).await.is_err() {
                        return;
                    }
                }
                Err(broadcast::error::RecvError::Closed) => return,
            }
        }
    });

    // The read side: handle commands until the peer goes away.
    let result = async {
        loop {
            let message: ToCoordinator = read_msg(&mut recv).await?;
            let leaving = matches!(message, ToCoordinator::Leave);
            if let Err(err) = shared.apply(peer, message).await {
                debug!("{} komutu reddedildi: {err:#}", peer.short());
            }
            if leaving {
                return Ok(());
            }
        }
    }
    .await;

    writer.abort();
    forwarder.abort();
    if let Ok(mut links) = shared.links.lock() {
        links.remove(&peer);
    }
    result
}

/// Bir gönderenin saniyede iletilebilecek en fazla paketi. 10 kişilik bir odada herkese
/// 10 ms'lik paket = 9 × 100 = 900; üstü kötüye kullanımdır ve atılır.
const FORWARD_RATE: f64 = 1000.0;
/// Kısa süreli patlamalar için pay.
const FORWARD_BURST: f64 = 200.0;

/// Basit bir jeton kovası: her gönderen için ayrı.
struct ForwardBudget {
    tokens: f64,
    at: Instant,
}

impl ForwardBudget {
    fn new(now: Instant) -> Self {
        Self {
            tokens: FORWARD_BURST,
            at: now,
        }
    }

    fn take(&mut self, now: Instant) -> bool {
        let elapsed = now.saturating_duration_since(self.at).as_secs_f64();
        self.at = now;
        self.tokens = (self.tokens + elapsed * FORWARD_RATE).min(FORWARD_BURST);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

/// Koordinatör üzerinden iletim (MIMARI.md §6): `from`'un kontrol bağlantısına gelen ses
/// zarflarını hedefin kontrol bağlantısına aktarır. Ses çözülmez ve karıştırılmaz.
///
/// Yalnızca aynı ses kanalındaki üyeler arasında aktarılır: zarftaki ses başlığının
/// kanalı, gönderenin kanalı ve hedefin kanalı aynı olmalıdır.
async fn forward_loop(shared: Arc<Shared>, conn: Connection, from: PeerId) {
    let mut budget = ForwardBudget::new(Instant::now());
    let from_id = forward::short_id(&from);
    while let Ok(datagram) = conn.read_datagram().await {
        let Some((forward::TO_HUB, to, inner)) = forward::parse(&datagram) else {
            continue;
        };
        if !budget.take(Instant::now()) {
            continue;
        }
        let Some((header, _)) = VoiceHeader::parse(inner) else {
            continue;
        };
        let everyone = to == forward::EVERYONE;
        let targets: Vec<PeerId> = {
            let room = shared.room.lock().await;
            if room.get(&from).and_then(|p| p.channel) != Some(header.channel) {
                continue;
            }
            room.roster()
                .into_iter()
                .filter(|p| {
                    p.id != from
                        && p.channel == Some(header.channel)
                        && (everyone || forward::matches(&p.id, &to))
                })
                .map(|p| p.id)
                .collect()
        };
        if targets.is_empty() {
            continue;
        }
        let Some(frame) = forward::wrap(forward::FROM_HUB, &from_id, inner) else {
            continue;
        };
        let frame = bytes::Bytes::from(frame);
        let links: Vec<Connection> = match shared.links.lock() {
            Ok(links) => targets
                .iter()
                .filter_map(|t| links.get(t).cloned())
                .collect(),
            Err(_) => continue,
        };
        for link in links {
            // Kayıp ses için olağan: hata sessizce geçilir.
            let _ = link.send_datagram(frame.clone());
        }
    }
}

// ── Joining client ─────────────────────────────────────────────────────────────

pub struct Client;

impl Client {
    /// Connects to the coordinator — named by an invite code, or derived from a room name
    /// and passphrase — and completes the handshake.
    ///
    /// In normal use the target is just an identity and discovery finds its address.
    /// Tests skip discovery by passing a full `EndpointAddr`.
    pub async fn connect(
        endpoint: Endpoint,
        target: impl Into<EndpointAddr>,
        key: &Key,
        name: &str,
        voice: Option<VoiceMesh>,
    ) -> Result<Session> {
        Self::connect_patiently(endpoint, target, key, name, voice, Duration::ZERO, |_| {}).await
    }

    /// [`connect`](Self::connect), but a room that cannot be reached yet is tried again
    /// until `patience` runs out, with `waiting` told how long is left before each new
    /// attempt. This is `join --retry`: a script that starts the host and the joiner
    /// together should not have to know which one comes up first.
    ///
    /// Only reaching the room is retried. A room that answers and turns you away has
    /// said all it will say, and asking again would not change it.
    pub async fn connect_patiently(
        endpoint: Endpoint,
        target: impl Into<EndpointAddr>,
        key: &Key,
        name: &str,
        voice: Option<VoiceMesh>,
        patience: Duration,
        mut waiting: impl FnMut(Duration),
    ) -> Result<Session> {
        let target: EndpointAddr = target.into();
        let coordinator = to_peer_id(target.id);
        let deadline = tokio::time::Instant::now() + patience;
        let conn = loop {
            let attempt = endpoint.connect(target.clone(), proto::ALPN);
            // One attempt at a room that is gone takes iroh's own 30 s to give up, which
            // would carry a short `--retry` well past its end.
            let reached = if patience.is_zero() {
                attempt.await.map_err(anyhow::Error::from)
            } else {
                match tokio::time::timeout_at(deadline, attempt).await {
                    Ok(reached) => reached.map_err(anyhow::Error::from),
                    Err(_) => Err(anyhow::anyhow!("gave up after {} s", patience.as_secs())),
                }
            };
            match reached {
                Ok(conn) => break conn,
                Err(err) => {
                    let left = deadline.saturating_duration_since(tokio::time::Instant::now());
                    if left <= RETRY_PAUSE {
                        return Err(err).context(UNREACHABLE);
                    }
                    debug!("the room is not reachable yet: {err:#}");
                    waiting(left);
                    tokio::time::sleep(RETRY_PAUSE).await;
                }
            }
        };

        let (mut send, mut recv) = conn
            .accept_bi()
            .await
            .context("could not establish the control stream")?;

        let nonce = challenge_nonce(read_msg(&mut recv).await?)?;

        let proof = auth::proof(key, &nonce);
        write_msg(
            &mut send,
            &ToCoordinator::Hello {
                name: name.to_string(),
                proof,
            },
        )
        .await?;

        let (me, snapshot, session_info) = match read_msg::<ToPeer>(&mut recv).await? {
            ToPeer::Welcome {
                you,
                room,
                coordinator,
                epoch,
                room_key,
            } => (
                you,
                room,
                Event::Session {
                    coordinator,
                    epoch,
                    room_key,
                },
            ),
            ToPeer::Rejected { reason } => bail!("you were not let into the room: {reason}"),
            _ => bail!("unexpected reply"),
        };

        let (event_tx, event_rx) = mpsc::channel(EVENT_DEPTH);
        let (command_tx, command_rx) = mpsc::channel(EVENT_DEPTH);

        event_tx
            .send(Event::Welcome { me, room: snapshot })
            .await
            .ok();
        event_tx.send(session_info.clone()).await.ok();

        // The joining side must answer voice connections too: the mesh is two-way.
        if let Some(mesh) = voice {
            // Doğrudan ulaşılamayan eşlere ses, koordinatör üzerinden de gider.
            // Hub olarak koordinatörün üye kimliği verilir: ona koordinatör üzerinden
            // dolaşmak anlamsız (koordinatör kendine iletmez).
            if let Event::Session { coordinator, .. } = &session_info {
                mesh.set_hub(*coordinator, conn.clone());
            }
            super::voice::spawn_accept(endpoint.clone(), mesh);
        }
        tokio::spawn(client_reader(recv, event_tx.clone(), endpoint.clone()));
        tokio::spawn(client_writer(send, command_rx, conn, endpoint, event_tx));

        Ok(Session {
            me,
            invite_code: invite::encode(&coordinator.0),
            passphrase: None,
            commands: command_tx,
            events: event_rx,
        })
    }
}

async fn client_reader(mut recv: RecvStream, events: mpsc::Sender<Event>, endpoint: Endpoint) {
    loop {
        match read_msg::<ToPeer>(&mut recv).await {
            Ok(message) => {
                if let Some(event) = wire_to_event(message)
                    && events.send(event).await.is_err()
                {
                    break;
                }
            }
            Err(_) => {
                // The QUIC-level reason for a drop tells the user nothing; in
                // practice it only ever means the room has closed.
                let _ = events
                    .send(Event::Disconnected(
                        "lost contact with the room — the coordinator may have left".into(),
                    ))
                    .await;
                break;
            }
        }
    }
    // Uç nokta kapatılmaz: host göçünde aynı uç noktayla yeni koordinatöre bağlanılır
    // ve ses mesh'i onun üzerinden akmaya devam eder. Kapatmak, kullanıcı gerçekten
    // ayrıldığında (`Command::Quit`) yazıcının işidir.
    let _ = endpoint;
}

async fn client_writer(
    mut send: SendStream,
    mut commands: mpsc::Receiver<Command>,
    conn: Connection,
    endpoint: Endpoint,
    events: mpsc::Sender<Event>,
) {
    while let Some(command) = commands.recv().await {
        let quitting = matches!(command, Command::Quit);
        let Some(wire) = into_wire(command) else {
            continue;
        };
        if write_msg(&mut send, &wire).await.is_err() {
            let _ = events
                .send(Event::Disconnected("cannot reach the coordinator".into()))
                .await;
            break;
        }
        if quitting {
            let _ = send.finish();
            conn.close(0u32.into(), b"ayrildi");
            let _ = events
                .send(Event::Disconnected("you left the room".into()))
                .await;
            endpoint.close().await;
            return;
        }
    }
    // Komut kanalı kapandı (gözetmen yeni koordinatöre geçti) ya da yazılamadı: yalnızca
    // bu bağlantıyı bırak; uç nokta yeni bağlantılar için açık kalır.
    conn.close(0u32.into(), b"birakildi");
}

// ── Conversions ────────────────────────────────────────────────────────────────

/// Komutun ağdaki karşılığı; yalnızca yerelde anlamı olanlar (devir) için `None`.
fn into_wire(command: Command) -> Option<ToCoordinator> {
    match command {
        Command::SwitchChannel(channel) => Some(ToCoordinator::SwitchChannel { channel }),
        Command::Chat { channel, text } => Some(ToCoordinator::Chat { channel, text }),
        Command::SetMuted(muted) => Some(ToCoordinator::SetMuted { muted }),
        Command::SetDeafened(deafened) => Some(ToCoordinator::SetDeafened { deafened }),
        Command::SetAfk(afk) => Some(ToCoordinator::SetAfk { afk }),
        Command::Quit => Some(ToCoordinator::Leave),
        Command::HandOver(_) => None,
        Command::Score(score) => Some(ToCoordinator::Score {
            hard_nat: score.hard_nat,
            direct_peers: score.direct_peers,
            peers: score.peers,
            avg_rtt_ms: score.avg_rtt_ms,
        }),
    }
}

fn wire_to_event(message: ToPeer) -> Option<Event> {
    match message {
        ToPeer::Roster { peers } => Some(Event::Roster(peers)),
        ToPeer::Chat(line) => Some(Event::Chat(line)),
        ToPeer::Notice { text } => Some(Event::Notice(text)),
        ToPeer::Rejected { reason } => Some(Event::Disconnected(reason)),
        ToPeer::Heartbeat { epoch } => Some(Event::Heartbeat { epoch }),
        ToPeer::Handover { successor, epoch } => Some(Event::Handover { successor, epoch }),
        // Welcome and Challenge are only meaningful during the handshake.
        ToPeer::Welcome { .. } | ToPeer::Challenge { .. } => None,
    }
}

async fn pump_broadcast_to_ui(
    mut updates: broadcast::Receiver<ToPeer>,
    events: mpsc::Sender<Event>,
) {
    loop {
        match updates.recv().await {
            Ok(message) => {
                if let Some(event) = wire_to_event(message)
                    && events.send(event).await.is_err()
                {
                    return;
                }
            }
            Err(broadcast::error::RecvError::Lagged(_)) => continue,
            Err(broadcast::error::RecvError::Closed) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A room that has moved on to a newer protocol turns an older peer away at the
    /// greeting; the peer must show why rather than call the greeting unexpected.
    #[test]
    fn a_refusal_in_place_of_the_challenge_is_shown() {
        let notice = "this room needs droc 0.5.0 or newer. update with: brew upgrade droc";
        let err = challenge_nonce(ToPeer::Rejected {
            reason: notice.into(),
        })
        .unwrap_err();
        assert!(format!("{err:#}").contains(notice), "{err:#}");

        let nonce = auth::random_nonce();
        assert_eq!(challenge_nonce(ToPeer::Challenge { nonce }).unwrap(), nonce);
    }
}
