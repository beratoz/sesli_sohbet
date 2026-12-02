//! The voice mesh: direct datagram transport between peers in the same channel.
//!
//! It runs entirely apart from the control plane. The coordinator says who is in which
//! channel; the peers handle the connections and the voice packets among themselves.
//! Voice traffic never passes through the coordinator.
//!
//! Two subtleties:
//!
//! * **Duplicate connections.** If two peers try to connect to each other at the same
//!   moment, two separate connections form and the audio is heard twice. The rule: the
//!   lower identity dials, the higher one waits. Since identities are public keys, this
//!   is a deterministic division of labour that needs no negotiation.
//! * **Channel filter.** An incoming packet whose channel does not match ours is not
//!   played. This is what stops audio leaking in from the wrong channel during the
//!   brief gap between a channel switch and the roster update.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use std::time::Duration;

use bytes::Bytes;
use iroh::Endpoint;
use iroh::endpoint::Connection;
use tokio::sync::{Mutex, mpsc};
use tracing::debug;

use crate::endpoint::{to_endpoint_id, to_peer_id};
use proto::audio::Incoming;
use proto::forward;
use proto::{self, ChannelId, PeerId, VoiceHeader};

struct Shared {
    me: PeerId,
    /// Where decoded frames go (the audio engine).
    incoming: mpsc::Sender<Incoming>,
    /// The established voice connections.
    connections: Mutex<HashMap<PeerId, Connection>>,
    /// Our own voice channel; written into outgoing headers and used to filter
    /// incoming ones.
    channel: Mutex<Option<ChannelId>>,
    /// Outgoing frame counter.
    seq: AtomicU32,
    /// Gelen ses bağlantılarını karşılayan döngü başlatıldı mı? (Yeniden bağlanmada ikinci
    /// bir döngü açılmasın.)
    accepting: std::sync::atomic::AtomicBool,
    /// Koordinatör ve ona giden kontrol bağlantısı (yalnızca katılan tarafta). Doğrudan
    /// ulaşılamayan eşlere ses bunun üzerinden de gider (MIMARI.md §6).
    hub: std::sync::Mutex<Option<(PeerId, Connection)>>,
    /// Kanaldaki eşler (bağlantı kurulmuş olsun ya da olmasın).
    members: std::sync::Mutex<HashSet<PeerId>>,
    /// Sesin koordinatör üzerinden de gönderildiği eşler; her saniye yeniden hesaplanır.
    via_hub: std::sync::Mutex<HashSet<PeerId>>,
}

/// How often outgoing loss is measured. Long enough to see a few hundred packets at
/// 100 packets a second, short enough to follow a line that turns bad.
const LOSS_WINDOW: Duration = Duration::from_secs(2);
/// The loss reported to the encoder never goes above this: past it FEC eats most of
/// the bitrate and the problem is not one FEC can solve.
const MAX_REPORTED_LOSS: u8 = 30;

/// Turns cumulative per-connection counters into a smoothed loss percentage.
#[derive(Default)]
struct LossMeter {
    /// Last seen (sent, lost) per peer.
    last: HashMap<PeerId, (u64, u64)>,
    /// Smoothed result, in %.
    smoothed: f32,
}

impl LossMeter {
    /// Takes the current (peer, sent, lost) counters and returns the loss to report.
    fn update(&mut self, samples: &[(PeerId, u64, u64)]) -> u8 {
        let mut worst = 0.0f32;
        let mut seen = HashMap::with_capacity(samples.len());
        for &(peer, sent, lost) in samples {
            if let Some(&(sent_before, lost_before)) = self.last.get(&peer) {
                let sent_delta = sent.saturating_sub(sent_before);
                let lost_delta = lost.saturating_sub(lost_before);
                // A handful of packets (nobody talking: only keepalives) says nothing.
                if sent_delta >= 20 {
                    worst = worst.max(lost_delta as f32 * 100.0 / sent_delta as f32);
                }
            }
            seen.insert(peer, (sent, lost));
        }
        self.last = seen;

        // Rise fast, fall slowly: a burst of loss should be covered at once, and the
        // FEC should not be withdrawn the moment one quiet window goes by.
        self.smoothed = if worst > self.smoothed {
            worst
        } else {
            self.smoothed * 0.7 + worst * 0.3
        };
        (self.smoothed.round() as u8).min(MAX_REPORTED_LOSS)
    }
}

/// One connection's own reading: how it travels and how long a round trip takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerLink {
    /// The selected path goes through a relay (hole punching did not succeed).
    pub relayed: bool,
    pub rtt: Duration,
}

/// The current state of the voice connections — feeds the quality indicator in the
/// interface.
///
/// The only thing a user wants to know is "is my voice getting through cleanly", and
/// that has two parts: whether it goes direct or detours through a relay, and latency.
/// The counts summarise the room; `per_peer` says whose link is whose, so a bad one
/// can be pinned on the person it belongs to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkStatus {
    /// Peers reached over a direct P2P connection.
    pub direct: usize,
    /// Peers whose audio flows through a relay (hole punching did not succeed).
    pub relayed: usize,
    /// Sesin koordinatör üzerinden de gönderildiği eşler (doğrudan yol yok).
    pub via_hub: usize,
    /// The worst round-trip time across the connections.
    pub worst_rtt: Option<Duration>,
    /// Every connection's own reading, keyed by who it reaches.
    pub per_peer: BTreeMap<PeerId, PeerLink>,
}

impl LinkStatus {
    pub fn peers(&self) -> usize {
        self.direct + self.relayed
    }
}

/// The voice mesh's public face.
#[derive(Clone)]
pub struct VoiceMesh {
    shared: Arc<Shared>,
    endpoint: Endpoint,
}

impl VoiceMesh {
    /// Builds the mesh and starts the loop that distributes outgoing voice frames.
    pub fn start(
        endpoint: Endpoint,
        me: PeerId,
        incoming: mpsc::Sender<Incoming>,
        mut outgoing: mpsc::Receiver<Vec<u8>>,
    ) -> Self {
        let shared = Arc::new(Shared {
            me,
            incoming,
            connections: Mutex::new(HashMap::new()),
            channel: Mutex::new(None),
            seq: AtomicU32::new(0),
            accepting: std::sync::atomic::AtomicBool::new(false),
            hub: std::sync::Mutex::new(None),
            members: std::sync::Mutex::new(HashSet::new()),
            via_hub: std::sync::Mutex::new(HashSet::new()),
        });

        let sender = shared.clone();
        tokio::spawn(async move {
            let mut datagram = vec![0u8; VoiceHeader::SIZE + 1500];
            while let Some(payload) = outgoing.recv().await {
                let Some(channel) = *sender.channel.lock().await else {
                    continue; // Not in a voice channel; there is nowhere to speak.
                };

                let seq = sender.seq.fetch_add(1, Ordering::Relaxed);
                let header = VoiceHeader { seq, channel };
                let total = VoiceHeader::SIZE + payload.len();
                if total > datagram.len() {
                    continue;
                }
                header.write_into(&mut datagram);
                datagram[VoiceHeader::SIZE..total].copy_from_slice(&payload);
                let frame = Bytes::copy_from_slice(&datagram[..total]);

                // Kalabalık kanal: ses tek kopya olarak koordinatöre gider, o herkese
                // dağıtır. Yalnızca koordinatörün kendisine doğrudan gönderilir (kendine
                // iletmez).
                if let Some(hub_member) = sender.fan_out(&datagram[..total]) {
                    let connections = sender.connections.lock().await;
                    if let Some(conn) = connections.get(&hub_member) {
                        let _ = conn.send_datagram(frame.clone());
                    }
                    continue;
                }

                let connections = sender.connections.lock().await;
                for (peer, conn) in connections.iter() {
                    // Yalnızca kanaldaki üyelere (eski bağlantı artığı olmasın).
                    if !sender.is_member(peer) {
                        continue;
                    }
                    // Datagram loss is normal for audio; failures pass quietly.
                    if let Err(err) = conn.send_datagram(frame.clone()) {
                        debug!("could not send audio to peer {}: {err}", peer.short());
                    }
                }
                drop(connections);
                sender.send_via_hub(&datagram[..total]);
            }
        });

        Self { shared, endpoint }
    }

    /// Adds an incoming voice connection to the mesh.
    ///
    /// GÜVENLİK: Yalnızca kanaldaki üyelerden gelen bağlantılar kabul edilir. Aksi hâlde
    /// kişisel kimliğimizi bilen herkes (ör. odadan çıkmış biri) bağlanıp hem sesimizi
    /// dinleyebilir (gönderilen ses bütün bağlantılara gider) hem de hoparlörümüze ses
    /// çaldırabilirdi. Üye listesi bağlantıdan biraz sonra gelebileceği için kısa bir
    /// süre beklenir.
    pub fn accept(&self, conn: Connection) {
        let peer = to_peer_id(conn.remote_id());
        let shared = self.shared.clone();
        tokio::spawn(async move {
            if !shared.await_member(&peer).await {
                debug!("üye olmayan {} ses bağlantısı reddedildi", peer.short());
                conn.close(1u32.into(), b"uye degil");
                return;
            }
            debug!(
                "voice connection established with {} (incoming)",
                peer.short()
            );
            shared.connections.lock().await.insert(peer, conn.clone());
            read_loop(shared.clone(), conn, peer).await;
            shared.connections.lock().await.remove(&peer);
        });
    }

    /// Updates the mesh from the coordinator's roster: connects to the peers in our
    /// channel and closes connections to those who left it.
    pub async fn set_membership(&self, channel: Option<ChannelId>, mut members: Vec<PeerId>) {
        *self.shared.channel.lock().await = channel;
        members.retain(|peer| *peer != self.shared.me);
        let wanted: HashSet<PeerId> = if channel.is_some() {
            members.into_iter().collect()
        } else {
            HashSet::new()
        };
        if let Ok(mut known) = self.shared.members.lock() {
            known.clone_from(&wanted);
        }

        // Drop everyone who is no longer in the same channel.
        let mut connections = self.shared.connections.lock().await;
        connections.retain(|peer, conn| {
            let keep = wanted.contains(peer);
            if !keep {
                conn.close(0u32.into(), b"kanal degisti");
            }
            keep
        });
        let existing: HashSet<PeerId> = connections.keys().copied().collect();
        drop(connections);

        for peer in wanted.difference(&existing) {
            // Only the lower identity dials; the other side waits.
            if self.shared.me.0 > peer.0 {
                continue;
            }
            self.dial(*peer);
        }
    }

    /// Summarises the quality of the established voice connections.
    pub async fn link_status(&self) -> LinkStatus {
        let connections = self.shared.connections.lock().await;
        let mut status = LinkStatus::default();

        for (peer, conn) in connections.iter() {
            let paths = conn.paths();
            // Several paths can be open at once; the selected one carries the traffic.
            let Some(selected) = paths.iter().find(|path| path.is_selected()) else {
                continue;
            };
            let relayed = selected.is_relay();
            if relayed {
                status.relayed += 1;
            } else {
                status.direct += 1;
            }
            let rtt = selected.rtt();
            status.worst_rtt = Some(status.worst_rtt.map_or(rtt, |worst| worst.max(rtt)));
            status.per_peer.insert(*peer, PeerLink { relayed, rtt });
        }
        status.via_hub = self.shared.via_hub.lock().map(|set| set.len()).unwrap_or(0);
        status
    }

    /// Measures packet loss on our outgoing voice links and keeps `into` up to date
    /// (in %), for the encoder's in-band FEC (MIMARI.md §9.3).
    ///
    /// No feedback from the other side is needed: QUIC acknowledges the packets that
    /// carry our datagrams, so each connection already knows how many of its packets
    /// were declared lost. One encoder serves the whole channel, so the worst link
    /// decides. The task ends when the mesh is dropped.
    pub fn report_loss(&self, into: Arc<AtomicU8>) {
        let shared = Arc::downgrade(&self.shared);
        tokio::spawn(async move {
            let mut meter = LossMeter::default();
            let mut ticker = tokio::time::interval(LOSS_WINDOW);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                let Some(shared) = shared.upgrade() else {
                    return;
                };
                let samples: Vec<(PeerId, u64, u64)> = {
                    let connections = shared.connections.lock().await;
                    connections
                        .iter()
                        .map(|(peer, conn)| {
                            let stats = conn.stats();
                            (*peer, stats.udp_tx.datagrams, stats.lost_packets)
                        })
                        .collect()
                };
                into.store(meter.update(&samples), Ordering::Relaxed);
            }
        });
    }

    fn dial(&self, peer: PeerId) {
        let shared = self.shared.clone();
        let endpoint = self.endpoint.clone();
        tokio::spawn(async move {
            let Ok(target) = to_endpoint_id(&peer) else {
                return;
            };
            match endpoint.connect(target, proto::VOICE_ALPN).await {
                Ok(conn) => {
                    debug!(
                        "voice connection established with {} (outgoing)",
                        peer.short()
                    );
                    shared.connections.lock().await.insert(peer, conn.clone());
                    read_loop(shared.clone(), conn, peer).await;
                    shared.connections.lock().await.remove(&peer);
                }
                Err(err) => debug!(
                    "could not open a voice connection to peer {}: {err}",
                    peer.short()
                ),
            }
        });
    }
}

/// The loop that answers incoming voice connections on peers that are not the
/// coordinator.
///
/// On the coordinator the control plane's accept loop does this instead: two loops
/// cannot listen on a single endpoint.
pub fn spawn_accept(endpoint: Endpoint, mesh: VoiceMesh) {
    if mesh.shared.accepting.swap(true, Ordering::SeqCst) {
        return;
    }
    tokio::spawn(async move {
        while let Some(incoming) = endpoint.accept().await {
            let mesh = mesh.clone();
            tokio::spawn(async move {
                let Ok(mut accepting) = incoming.accept() else {
                    return;
                };
                let Ok(alpn) = accepting.alpn().await else {
                    return;
                };
                if alpn != proto::VOICE_ALPN {
                    debug!("a non-voice connection arrived, ignoring it");
                    return;
                }
                match accepting.await {
                    Ok(conn) => mesh.accept(conn),
                    Err(err) => debug!("a voice connection failed to establish: {err:#}"),
                }
            });
        }
    });
}

/// Reads voice datagrams from one peer and passes them to the audio engine.
async fn read_loop(shared: Arc<Shared>, conn: Connection, peer: PeerId) {
    while let Ok(datagram) = conn.read_datagram().await {
        deliver(&shared, peer, &datagram).await;
    }
}

/// Bir ses datagramını ses hattına verir: doğrudan ya da koordinatör üzerinden gelmiş
/// olsun. Aynı paket iki yoldan gelirse jitter buffer kopyayı atar.
async fn deliver(shared: &Shared, peer: PeerId, datagram: &[u8]) {
    // Üye olmayanın sesi çalınmaz.
    if !shared.is_member(&peer) {
        return;
    }
    let Some((header, payload)) = VoiceHeader::parse(datagram) else {
        return; // Corrupt packet: drop it, do not tear the connection down.
    };

    // If it is not from our channel, it is not played.
    if *shared.channel.lock().await != Some(header.channel) {
        return;
    }

    let frame = Incoming {
        from: peer,
        seq: header.seq,
        payload: payload.to_vec(),
    };
    // If the audio engine cannot keep up, dropping the frame beats queueing it
    // and growing the latency.
    if shared.incoming.try_send(frame).is_err() {
        debug!("the audio queue is full, dropped a frame");
    }
}

/// Yolların yeniden değerlendirilme aralığı. iroh'un yol seçimi (doğrudan / relay) bu
/// hızda değişmez; daha sık bakmak boşa iş.
const ROUTE_INTERVAL: Duration = Duration::from_secs(1);

/// Gelen bir ses bağlantısının sahibinin üye listesinde görünmesi için beklenen süre.
const MEMBER_WAIT: Duration = Duration::from_secs(3);

/// Kanalda (kendimiz hariç) bu kadar ya da daha fazla eş varsa, yani 7+ kişide, ses
/// koordinatör üzerinden dağıtılır: konuşanın yüklemesi eş sayısından bağımsız
/// olarak 2 kopyaya iner (MIMARI.md §17 Faz 2).
pub const FANOUT_MIN_PEERS: usize = 6;

/// Bağlantının seçili yolu doğrudan mı? Seçili yol yoksa `None`.
fn is_direct(conn: &Connection) -> Option<bool> {
    conn.paths()
        .iter()
        .find(|path| path.is_selected())
        .map(|path| !path.is_relay())
}

/// Hangi eşlere ses koordinatör üzerinden de gönderilmeli?
///
/// Doğrudan yolu olan bir eşe gerek yok. Yolu relay'den geçen ya da hiç bağlantısı
/// olmayan bir eşe, koordinatöre doğrudan yolumuz varsa (ya da o eşe başka hiçbir
/// yolumuz yoksa) koordinatör üzerinden de gönderilir. İki kopyadan önce gelen çalınır.
fn choose_via_hub(
    members: &HashSet<PeerId>,
    hub: PeerId,
    hub_direct: Option<bool>,
    path_to: impl Fn(&PeerId) -> Option<Option<bool>>,
) -> HashSet<PeerId> {
    members
        .iter()
        .filter(|peer| **peer != hub)
        .filter(|peer| match path_to(peer) {
            // Bağlantı var, seçili yol doğrudan: koordinatöre gerek yok.
            Some(Some(true)) => false,
            // Bağlantı yok: koordinatör tek yol.
            None => hub_direct.is_some(),
            // Relay'den geçiyor (ya da yol henüz seçilmedi): koordinatöre doğrudan
            // ulaşabiliyorsak oradan da gönder.
            Some(_) => hub_direct == Some(true),
        })
        .copied()
        .collect()
}

impl Shared {
    fn is_member(&self, peer: &PeerId) -> bool {
        self.members
            .lock()
            .map(|m| m.contains(peer))
            .unwrap_or(false)
    }

    /// `peer` kanaldaki üyelerden mi? Üye listesi gecikebileceği için `MEMBER_WAIT`
    /// boyunca bekler.
    async fn await_member(&self, peer: &PeerId) -> bool {
        let deadline = tokio::time::Instant::now() + MEMBER_WAIT;
        loop {
            if self.is_member(peer) {
                return true;
            }
            if tokio::time::Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Kanal kalabalıksa sesi tek kopya olarak koordinatöre "herkese" diye yollar ve
    /// koordinatörün üye kimliğini döndürür (ona ayrıca doğrudan gönderilmeli). Kanal
    /// küçükse ya da koordinatör bağlantısı yoksa `None`: olağan mesh gönderimi.
    fn fan_out(&self, datagram: &[u8]) -> Option<PeerId> {
        let crowded = self
            .members
            .lock()
            .map(|members| members.len() >= FANOUT_MIN_PEERS)
            .unwrap_or(false);
        if !crowded {
            return None;
        }
        let (hub, link) = self
            .hub
            .lock()
            .ok()?
            .as_ref()
            .map(|(id, c)| (*id, c.clone()))?;
        let frame = forward::wrap(forward::TO_HUB, &forward::EVERYONE, datagram)?;
        link.send_datagram(frame.into()).ok()?;
        Some(hub)
    }

    /// Koordinatör üzerinden gönderilmesi gereken eşlere ses datagramını zarflayıp yollar.
    fn send_via_hub(&self, datagram: &[u8]) {
        let Some(link) = self
            .hub
            .lock()
            .ok()
            .and_then(|hub| hub.as_ref().map(|(_, c)| c.clone()))
        else {
            return;
        };
        let targets: Vec<PeerId> = match self.via_hub.lock() {
            Ok(set) if !set.is_empty() => set.iter().copied().collect(),
            _ => return,
        };
        for target in targets {
            if let Some(frame) =
                forward::wrap(forward::TO_HUB, &forward::short_id(&target), datagram)
                && let Err(err) = link.send_datagram(frame.into())
            {
                debug!("could not send audio via the coordinator: {err}");
            }
        }
    }
}

impl VoiceMesh {
    /// Koordinatörü ve ona giden kontrol bağlantısını tanıtır (katılan tarafta). Bundan
    /// sonra doğrudan ulaşılamayan eşlere ses koordinatör üzerinden de gider, onlardan
    /// gelen ses de oradan alınır.
    /// Koordinatörü unutur: bu eş artık kendisi koordinatör (host göçü) ya da odadan çıktı.
    pub fn clear_hub(&self) {
        if let Ok(mut slot) = self.shared.hub.lock() {
            *slot = None;
        }
        if let Ok(mut set) = self.shared.via_hub.lock() {
            set.clear();
        }
    }

    pub fn set_hub(&self, hub: PeerId, conn: Connection) {
        if let Ok(mut slot) = self.shared.hub.lock() {
            *slot = Some((hub, conn.clone()));
        }

        // Koordinatörden gelen (başkalarının) ses.
        let shared = self.shared.clone();
        let reader = conn.clone();
        tokio::spawn(async move {
            while let Ok(datagram) = reader.read_datagram().await {
                let Some((forward::FROM_HUB, from, inner)) = forward::parse(&datagram) else {
                    continue;
                };
                let peer = shared.members.lock().ok().and_then(|members| {
                    members.iter().find(|p| forward::matches(p, &from)).copied()
                });
                if let Some(peer) = peer {
                    deliver(&shared, peer, inner).await;
                }
            }
        });

        // Yol seçimi: her saniye hangi eşlere koordinatör üzerinden gönderileceğini belirle.
        let shared = Arc::downgrade(&self.shared);
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(ROUTE_INTERVAL);
            loop {
                ticker.tick().await;
                let Some(shared) = shared.upgrade() else {
                    return;
                };
                // Koordinatör değiştiyse (host göçü) bu görev artık eski bağlantıya bakıyor.
                let current = shared
                    .hub
                    .lock()
                    .ok()
                    .and_then(|hub| hub.as_ref().map(|(_, c)| c.stable_id()));
                if current != Some(conn.stable_id()) {
                    return;
                }
                if conn.close_reason().is_some() {
                    if let Ok(mut set) = shared.via_hub.lock() {
                        set.clear();
                    }
                    return;
                }
                let members = shared.members.lock().map(|m| m.clone()).unwrap_or_default();
                let paths: HashMap<PeerId, Option<bool>> = {
                    let connections = shared.connections.lock().await;
                    connections
                        .iter()
                        .map(|(p, c)| (*p, is_direct(c)))
                        .collect()
                };
                let chosen = choose_via_hub(&members, hub, is_direct(&conn), |peer| {
                    paths.get(peer).copied()
                });
                if let Ok(mut set) = shared.via_hub.lock() {
                    if *set != chosen {
                        debug!("koordinatör üzerinden: {} eş", chosen.len());
                    }
                    *set = chosen;
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(n: u8) -> PeerId {
        PeerId([n; 32])
    }

    #[test]
    fn the_first_reading_only_sets_a_baseline() {
        let mut meter = LossMeter::default();
        assert_eq!(meter.update(&[(peer(1), 1000, 500)]), 0);
    }

    #[test]
    fn the_worst_link_decides() {
        let mut meter = LossMeter::default();
        meter.update(&[(peer(1), 0, 0), (peer(2), 0, 0)]);
        // 1: 200 gönderildi 2 kayıp (%1); 2: 200 gönderildi 10 kayıp (%5).
        assert_eq!(meter.update(&[(peer(1), 200, 2), (peer(2), 200, 10)]), 5);
    }

    #[test]
    fn loss_rises_fast_and_falls_slowly_to_zero() {
        let mut meter = LossMeter::default();
        meter.update(&[(peer(1), 0, 0)]);
        assert_eq!(meter.update(&[(peer(1), 200, 20)]), 10);
        let after_clean = meter.update(&[(peer(1), 400, 20)]);
        assert!(
            after_clean > 0 && after_clean < 10,
            "yavaş düşer: {after_clean}"
        );
        let mut sent = 400;
        let mut last = after_clean;
        for _ in 0..30 {
            sent += 200;
            last = meter.update(&[(peer(1), sent, 20)]);
        }
        assert_eq!(last, 0, "temiz hatta FEC sonunda tamamen çekilir");
    }

    #[test]
    fn idle_links_and_huge_loss_are_handled() {
        let mut meter = LossMeter::default();
        meter.update(&[(peer(1), 0, 0)]);
        assert_eq!(
            meter.update(&[(peer(1), 5, 5)]),
            0,
            "birkaç paket ölçü sayılmaz"
        );
        assert_eq!(meter.update(&[(peer(1), 205, 205)]), MAX_REPORTED_LOSS);
    }

    fn members(ids: &[u8]) -> HashSet<PeerId> {
        ids.iter().map(|n| peer(*n)).collect()
    }

    #[test]
    fn a_direct_peer_needs_no_detour() {
        let chosen = choose_via_hub(&members(&[1]), peer(9), Some(true), |_| Some(Some(true)));
        assert!(chosen.is_empty());
    }

    #[test]
    fn a_relayed_peer_also_goes_through_a_directly_reached_hub() {
        let chosen = choose_via_hub(&members(&[1]), peer(9), Some(true), |_| Some(Some(false)));
        assert_eq!(chosen, members(&[1]));
        // Koordinatör de relay'den geçiyorsa ek yol bir şey kazandırmaz.
        let chosen = choose_via_hub(&members(&[1]), peer(9), Some(false), |_| Some(Some(false)));
        assert!(chosen.is_empty());
    }

    #[test]
    fn an_unreachable_peer_goes_through_the_hub_whatever_its_path() {
        for hub_path in [Some(true), Some(false)] {
            let chosen = choose_via_hub(&members(&[1]), peer(9), hub_path, |_| None);
            assert_eq!(chosen, members(&[1]), "{hub_path:?}");
        }
        // Koordinatörün de seçili yolu yoksa gönderilecek yer yok.
        assert!(choose_via_hub(&members(&[1]), peer(9), None, |_| None).is_empty());
    }

    #[test]
    fn the_hub_itself_is_never_a_detour_target() {
        let chosen = choose_via_hub(&members(&[1, 9]), peer(9), Some(true), |_| None);
        assert_eq!(chosen, members(&[1]));
    }
}
