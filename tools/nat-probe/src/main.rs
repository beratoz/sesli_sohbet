//! nat-probe: Faz 0 ağ ölçüm aracı (MIMARI.md §16.1, M1–M3).
//!
//! Üç komut:
//!   reach            Bu makinenin ağını raporlar: UDP, simetrik NAT, relay gecikmeleri,
//!                    dış servislerin erişilebilirliği.
//!   listen           Bir kimlik (bilet) basar ve gelen datagramları geri yansıtır.
//!   dial <BİLET>     Konuşma temposunda (varsayılan 10 ms) datagram gönderir; yolun
//!                    doğrudan mı relay mi olduğunu, doğrudana geçiş süresini, RTT ve
//!                    kaybı ölçer.
//!
//! Gizlilik: IP adresi ne ekrana ne JSON'a yazılır. Yalnızca evet/hayır sonuçlar,
//! gecikmeler ve kullanıcının kendi yazdığı ISS etiketi tutulur.

use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// seq → (gönderim anı, gönderimdeki yol: 0 bilinmiyor, 1 doğrudan, 2 relay).
type SendLog = Vec<Option<(Instant, u8)>>;

use anyhow::{Context, Result, bail};
use bytes::Bytes;
use clap::{Parser, Subcommand};
use iroh::endpoint::{Connection, presets};
use iroh::{Endpoint, EndpointId, RelayMode, RelayUrl, Watcher as _};
use serde::Serialize;

const ALPN: &[u8] = b"uygulama/nat-probe/0";
/// Datagram başlığı: 8 bayt sıra numarası.
const HEADER: usize = 8;

const PATH_UNKNOWN: u8 = 0;
const PATH_DIRECT: u8 = 1;
const PATH_RELAY: u8 = 2;

#[derive(Parser)]
#[command(
    version,
    about = "Faz 0 ağ ölçüm aracı: doğrudan bağlantı oranı, RTT, erişilebilirlik"
)]
struct Cli {
    /// Varsayılan n0 relay'leri yerine kullanılacak relay (örn. https://relay.ornek.com).
    /// Birden çok kez verilebilir.
    #[arg(long = "relay", global = true)]
    relays: Vec<RelayUrl>,

    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Bu makinenin ağ durumunu ve servis erişilebilirliğini raporla (tek kişiyle yapılır)
    Reach {
        /// ISS etiketi, örn. "TurkTelekom-fiber"
        #[arg(long)]
        isp: Option<String>,
        /// Modem arayüzünde görünen WAN IP'si; verilirse CGNAT tespiti yapılır.
        /// IP'nin kendisi kaydedilmez, yalnızca sonuç kaydedilir.
        #[arg(long)]
        wan_ip: Option<Ipv4Addr>,
        /// JSON sonucun yazılacağı dosya
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Karşı tarafın bağlanacağı bileti bas ve gelen datagramları geri yansıt
    Listen,
    /// Bilete bağlan ve ölç
    Dial {
        /// Karşı tarafın `listen` ile bastığı bilet
        ticket: String,
        /// ISS etiketi (bu taraf), örn. "Superonline-fiber"
        #[arg(long)]
        isp: Option<String>,
        /// Karşı tarafın ISS etiketi
        #[arg(long)]
        peer_isp: Option<String>,
        /// Bağlantı ortamı: kablo / wifi / mobil
        #[arg(long, default_value = "bilinmiyor")]
        link: String,
        /// Ölçüm süresi (saniye)
        #[arg(long, default_value_t = 60)]
        duration: u64,
        /// Çerçeve aralığı (ms); konuşma sesi için 10 veya 20
        #[arg(long, default_value_t = 10)]
        frame_ms: u64,
        /// Benzetilen Opus bit hızı (kbps); yük boyutunu belirler
        #[arg(long, default_value_t = 48)]
        kbps: u64,
        /// JSON sonucun yazılacağı dosya
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Reach { isp, wan_ip, out } => reach(&cli.relays, isp, wan_ip, out).await,
        Cmd::Listen => listen(&cli.relays).await,
        Cmd::Dial {
            ticket,
            isp,
            peer_isp,
            link,
            duration,
            frame_ms,
            kbps,
            out,
        } => {
            let opts = DialOpts {
                isp,
                peer_isp,
                link,
                duration: Duration::from_secs(duration),
                frame: Duration::from_millis(frame_ms.max(1)),
                payload: payload_bytes(kbps, frame_ms),
            };
            dial(&cli.relays, &ticket, opts, out).await
        }
    }
}

/// Opus'un verilen bit hızı ve çerçeve süresinde üreteceği paket boyutu (+ başlık).
fn payload_bytes(kbps: u64, frame_ms: u64) -> usize {
    let opus = (kbps * 1000 / 8 * frame_ms / 1000) as usize;
    (opus + HEADER).max(HEADER + 1)
}

async fn bind(relays: &[RelayUrl], alpns: Vec<Vec<u8>>) -> Result<Endpoint> {
    let mode = if relays.is_empty() {
        RelayMode::Default
    } else {
        RelayMode::custom(relays.iter().cloned())
    };
    let ep = Endpoint::builder(presets::N0)
        .alpns(alpns)
        .relay_mode(mode)
        .bind()
        .await
        .context("iroh uç noktası açılamadı")?;
    Ok(ep)
}

/// Relay'e bağlanmayı bekler; zaman aşımında `false` döner (çökmez).
async fn wait_online(ep: &Endpoint, limit: Duration) -> bool {
    tokio::time::timeout(limit, ep.online()).await.is_ok()
}

// ───────────────────────────── reach ─────────────────────────────

#[derive(Serialize)]
struct ReachReport {
    tool: &'static str,
    version: &'static str,
    timestamp: String,
    isp: Option<String>,
    relay_connected: bool,
    relay_connect_ms: Option<u128>,
    net_report_ready: bool,
    udp_v4: Option<bool>,
    udp_v6: Option<bool>,
    /// true: farklı sunuculara farklı dış port → simetrik NAT (hole punching zor)
    symmetric_nat: Option<bool>,
    captive_portal: Option<bool>,
    /// "public" | "nat" | "bilinmiyor"
    nat: &'static str,
    /// --wan-ip verildiyse: true = CGNAT arkasında
    cgnat: Option<bool>,
    relay_latency_ms: Vec<RelayLatency>,
    services: Vec<ServiceCheck>,
}

#[derive(Serialize)]
struct RelayLatency {
    relay: String,
    probe: String,
    ms: u128,
}

#[derive(Serialize)]
struct ServiceCheck {
    host: String,
    dns_ok: bool,
    tcp443_ok: bool,
    ms: Option<u128>,
}

async fn reach(
    relays: &[RelayUrl],
    isp: Option<String>,
    wan_ip: Option<Ipv4Addr>,
    out: Option<PathBuf>,
) -> Result<()> {
    println!("\n  Ağ raporu hazırlanıyor (en fazla ~25 sn)...\n");
    let ep = bind(relays, vec![ALPN.to_vec()]).await?;

    let started = Instant::now();
    let relay_connected = wait_online(&ep, Duration::from_secs(15)).await;
    let relay_connect_ms = relay_connected.then(|| started.elapsed().as_millis());

    let report = tokio::time::timeout(Duration::from_secs(10), ep.net_report().initialized())
        .await
        .ok();

    let local_ip = primary_local_ip();
    let mut rep = ReachReport {
        tool: "nat-probe reach",
        version: env!("CARGO_PKG_VERSION"),
        timestamp: chrono::Local::now().to_rfc3339(),
        isp,
        relay_connected,
        relay_connect_ms,
        net_report_ready: report.is_some(),
        udp_v4: None,
        udp_v6: None,
        symmetric_nat: None,
        captive_portal: None,
        nat: "bilinmiyor",
        cgnat: None,
        relay_latency_ms: Vec::new(),
        services: Vec::new(),
    };

    if let Some(r) = &report {
        rep.udp_v4 = Some(r.udp_v4);
        rep.udp_v6 = Some(r.udp_v6);
        rep.symmetric_nat = r.mapping_varies_by_dest();
        rep.captive_portal = r.captive_portal;
        for (probe, url, lat) in r.relay_latency.iter() {
            rep.relay_latency_ms.push(RelayLatency {
                relay: url.to_string(),
                probe: format!("{probe:?}"),
                ms: lat.as_millis(),
            });
        }
        if let Some(global) = r.global_v4 {
            let global_ip = *global.ip();
            rep.nat = match local_ip {
                Some(IpAddr::V4(l)) if l == global_ip => "public",
                Some(_) => "nat",
                None => "bilinmiyor",
            };
            if let Some(wan) = wan_ip {
                // Modemin WAN IP'si 100.64/10 içindeyse ya da dışarıdan görülen IP'den
                // farklıysa, modemin önünde bir NAT daha var demektir: CGNAT.
                rep.cgnat = Some(is_shared_space(wan) || wan != global_ip);
            }
        }
    }

    for host in [
        "dns.iroh.link",
        "euc1-1.relay.n0.iroh.link",
        "workers.dev",
        "cloudflare.com",
    ] {
        rep.services.push(check_service(host).await);
    }

    print_reach(&rep);
    write_json(out, "reach", &rep)?;
    ep.close().await;
    Ok(())
}

fn print_reach(r: &ReachReport) {
    let yn = |b: Option<bool>| match b {
        Some(true) => "evet",
        Some(false) => "hayır",
        None => "?",
    };
    println!("  ── Ağ raporu ──");
    println!(
        "  Relay bağlantısı     : {}{}",
        if r.relay_connected {
            "✓ var"
        } else {
            "✗ YOK"
        },
        r.relay_connect_ms
            .map(|ms| format!(" ({ms} ms)"))
            .unwrap_or_default()
    );
    println!(
        "  UDP IPv4 / IPv6      : {} / {}",
        yn(r.udp_v4),
        yn(r.udp_v6)
    );
    println!(
        "  Simetrik NAT         : {}  (evet ise doğrudan bağlantı zorlaşır)",
        yn(r.symmetric_nat)
    );
    println!("  NAT durumu           : {}", r.nat);
    match r.cgnat {
        Some(true) => {
            println!("  CGNAT                : EVET (ISS'nizden public IP isteyebilirsiniz)")
        }
        Some(false) => println!("  CGNAT                : hayır"),
        None => println!("  CGNAT                : ? (--wan-ip ile modem WAN IP'sini verin)"),
    }
    if r.captive_portal == Some(true) {
        println!("  ⚠ Captive portal algılandı (otel/kafe ağı olabilir)");
    }
    if !r.relay_latency_ms.is_empty() {
        println!("\n  Relay gecikmeleri:");
        for l in &r.relay_latency_ms {
            println!("    {:>5} ms  {:<8} {}", l.ms, l.probe, l.relay);
        }
    }
    println!("\n  Servis erişilebilirliği (DNS + TCP 443):");
    for s in &r.services {
        let mark = if s.dns_ok && s.tcp443_ok {
            "✓"
        } else {
            "✗"
        };
        println!(
            "    {mark} {:<22} dns={} tcp={} {}",
            s.host,
            if s.dns_ok { "ok" } else { "YOK" },
            if s.tcp443_ok { "ok" } else { "YOK" },
            s.ms.map(|m| format!("({m} ms)")).unwrap_or_default()
        );
    }
    println!();
}

async fn check_service(host: &str) -> ServiceCheck {
    let lookup =
        tokio::time::timeout(Duration::from_secs(5), tokio::net::lookup_host((host, 443))).await;
    let addrs: Vec<_> = match lookup {
        Ok(Ok(a)) => a.collect(),
        _ => Vec::new(),
    };
    let mut check = ServiceCheck {
        host: host.to_string(),
        dns_ok: !addrs.is_empty(),
        tcp443_ok: false,
        ms: None,
    };
    for addr in addrs {
        let t = Instant::now();
        if let Ok(Ok(_)) =
            tokio::time::timeout(Duration::from_secs(5), tokio::net::TcpStream::connect(addr)).await
        {
            check.tcp443_ok = true;
            check.ms = Some(t.elapsed().as_millis());
            break;
        }
    }
    check
}

/// Varsayılan rotanın yerel IP'si. `connect` UDP'de paket göndermez, yalnızca rota seçer.
fn primary_local_ip() -> Option<IpAddr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("1.1.1.1:80").ok()?;
    sock.local_addr().ok().map(|a| a.ip())
}

/// RFC 6598 paylaşımlı adres alanı (100.64.0.0/10), CGNAT'ın kullandığı aralık.
fn is_shared_space(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 100 && (64..=127).contains(&o[1])
}

// ───────────────────────────── listen ─────────────────────────────

async fn listen(relays: &[RelayUrl]) -> Result<()> {
    let ep = bind(relays, vec![ALPN.to_vec()]).await?;
    if !wait_online(&ep, Duration::from_secs(15)).await {
        println!("  ⚠ Relay'e 15 sn içinde bağlanılamadı; yalnızca doğrudan bağlantı denenebilir.");
    }

    println!("\n  Bilet (karşı tarafa gönderin):\n\n    {}\n", ep.id());
    println!("  Karşı taraf şunu çalıştırmalı:");
    println!(
        "    nat-probe dial {} --isp \"<ISS-adı>\" --link kablo\n",
        ep.id()
    );
    println!("  Bağlantı bekleniyor... (çıkmak için Ctrl+C)\n");

    while let Some(incoming) = ep.accept().await {
        tokio::spawn(async move {
            let conn = match incoming.await {
                Ok(c) => c,
                Err(err) => {
                    eprintln!("  gelen bağlantı başarısız: {err:#}");
                    return;
                }
            };
            println!("  ✓ bağlandı: {}", conn.remote_id().fmt_short());
            let mut echoed = 0u64;
            while let Ok(d) = conn.read_datagram().await {
                if conn.send_datagram(d).is_err() {
                    break;
                }
                echoed += 1;
            }
            println!(
                "  bağlantı kapandı: {} datagram yansıtıldı, son yol: {}",
                echoed,
                path_name(selected_path(&conn).0)
            );
        });
    }
    Ok(())
}

// ───────────────────────────── dial ─────────────────────────────

struct DialOpts {
    isp: Option<String>,
    peer_isp: Option<String>,
    link: String,
    duration: Duration,
    frame: Duration,
    payload: usize,
}

#[derive(Serialize)]
struct DialReport {
    tool: &'static str,
    version: &'static str,
    timestamp: String,
    isp: Option<String>,
    peer_isp: Option<String>,
    link: String,
    frame_ms: u128,
    payload_bytes: usize,
    duration_s: u64,
    connect_ms: u128,
    max_datagram: Option<usize>,
    /// Bağlantı kurulduktan sonra ilk doğrudan yola kadar geçen süre
    time_to_direct_ms: Option<u128>,
    /// Örneklerin yüzde kaçında seçili yol doğrudandı
    direct_share_pct: f64,
    final_path: &'static str,
    sent: u64,
    received: u64,
    loss_pct: f64,
    /// Gönderim ve dönüş anında yol doğrudansa doğrudan sayılır
    rtt_direct: Option<RttStats>,
    /// Relay ya da geçiş anındaki paketler
    rtt_relay: Option<RttStats>,
    /// iroh'un kendi yol RTT tahmini (son örnek)
    iroh_path_rtt_ms: Option<u128>,
}

#[derive(Serialize, Clone)]
struct RttStats {
    n: usize,
    mean_ms: f64,
    p50_ms: f64,
    p95_ms: f64,
    p99_ms: f64,
    max_ms: f64,
    /// Ardışık RTT farklarının ortalaması (RFC 3550 benzeri jitter göstergesi)
    jitter_ms: f64,
}

async fn dial(relays: &[RelayUrl], ticket: &str, o: DialOpts, out: Option<PathBuf>) -> Result<()> {
    let ep = bind(relays, vec![]).await?;
    if !wait_online(&ep, Duration::from_secs(15)).await {
        println!("  ⚠ Relay'e 15 sn içinde bağlanılamadı; devam ediliyor.");
    }
    let peer: EndpointId = ticket.trim().parse().context("geçersiz bilet")?;

    println!("\n  Bağlanılıyor: {}", peer.fmt_short());
    let t0 = Instant::now();
    let conn = tokio::time::timeout(Duration::from_secs(30), ep.connect(peer, ALPN))
        .await
        .context("bağlantı 30 sn içinde kurulamadı")?
        .context("bağlantı kurulamadı")?;
    let connect_ms = t0.elapsed().as_millis();
    println!("  ✓ bağlandı ({connect_ms} ms)");

    let max_datagram = conn.max_datagram_size();
    match max_datagram {
        None => bail!("karşı taraf datagram desteklemiyor; mimari datagram gerektiriyor"),
        Some(n) if n < o.payload => {
            bail!(
                "max_datagram_size = {n} bayt, {} baytlık paket sığmıyor",
                o.payload
            )
        }
        Some(_) => {}
    }

    // Yol örnekleyici: 200 ms'de bir seçili yolu kaydeder.
    let path_now = Arc::new(AtomicU8::new(PATH_UNKNOWN));
    let samples: Arc<Mutex<Vec<(Duration, u8)>>> = Arc::default();
    let connected_at = Instant::now();
    let sampler = tokio::spawn({
        let conn = conn.clone();
        let path_now = path_now.clone();
        let samples = samples.clone();
        async move {
            let mut last = PATH_UNKNOWN;
            let mut tick = tokio::time::interval(Duration::from_millis(200));
            loop {
                tick.tick().await;
                let (p, _) = selected_path(&conn);
                path_now.store(p, Ordering::Relaxed);
                if p != last {
                    println!(
                        "  [{:>6.1} sn] yol: {}",
                        connected_at.elapsed().as_secs_f64(),
                        path_name(p)
                    );
                    last = p;
                }
                samples.lock().unwrap().push((connected_at.elapsed(), p));
            }
        }
    });

    // Gönderim zamanları (seq → an, gönderimdeki yol) ve RTT örnekleri.
    let total = (o.duration.as_millis() / o.frame.as_millis().max(1)) as u64;
    let sent_at: Arc<Mutex<SendLog>> = Arc::new(Mutex::new(vec![None; total as usize]));
    let rtts: Arc<Mutex<Vec<(u64, Duration, u8)>>> = Arc::default();

    let receiver = tokio::spawn({
        let conn = conn.clone();
        let sent_at = sent_at.clone();
        let rtts = rtts.clone();
        let path_now = path_now.clone();
        async move {
            while let Ok(d) = conn.read_datagram().await {
                let Some(head) = d.get(..HEADER) else {
                    continue;
                };
                let seq = u64::from_le_bytes(head.try_into().unwrap());
                let entry = sent_at
                    .lock()
                    .unwrap()
                    .get_mut(seq as usize)
                    .and_then(Option::take);
                if let Some((t, sent_path)) = entry {
                    // Yolu gönderim anındaki ve dönüş anındaki ile birlikte değerlendir:
                    // ikisi farklıysa geçiş anıdır, relay sayılır (kötümser).
                    let now_path = path_now.load(Ordering::Relaxed);
                    let p = if sent_path == PATH_DIRECT && now_path == PATH_DIRECT {
                        PATH_DIRECT
                    } else if sent_path == PATH_RELAY || now_path == PATH_RELAY {
                        PATH_RELAY
                    } else {
                        PATH_UNKNOWN
                    };
                    rtts.lock().unwrap().push((seq, t.elapsed(), p));
                }
            }
        }
    });

    println!(
        "  {} paket gönderiliyor ({} ms aralık, {} bayt, ~{} sn)...\n",
        total,
        o.frame.as_millis(),
        o.payload,
        o.duration.as_secs()
    );
    let mut tick = tokio::time::interval(o.frame);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Burst);
    let mut buf = vec![0u8; o.payload];
    for seq in 0..total {
        tick.tick().await;
        buf[..HEADER].copy_from_slice(&seq.to_le_bytes());
        let p = path_now.load(Ordering::Relaxed);
        sent_at.lock().unwrap()[seq as usize] = Some((Instant::now(), p));
        let _ = conn.send_datagram(Bytes::copy_from_slice(&buf));
    }
    tokio::time::sleep(Duration::from_millis(800)).await;

    let (final_p, iroh_rtt) = selected_path(&conn);
    sampler.abort();
    receiver.abort();
    conn.close(0u32.into(), b"olcum bitti");

    let rtts = rtts.lock().unwrap().clone();
    let samples = samples.lock().unwrap().clone();
    let received = rtts.len() as u64;
    let time_to_direct_ms = samples
        .iter()
        .find(|(_, p)| *p == PATH_DIRECT)
        .map(|(t, _)| t.as_millis());
    let direct_share_pct = if samples.is_empty() {
        0.0
    } else {
        samples.iter().filter(|(_, p)| *p == PATH_DIRECT).count() as f64 * 100.0
            / samples.len() as f64
    };

    let report = DialReport {
        tool: "nat-probe dial",
        version: env!("CARGO_PKG_VERSION"),
        timestamp: chrono::Local::now().to_rfc3339(),
        isp: o.isp,
        peer_isp: o.peer_isp,
        link: o.link,
        frame_ms: o.frame.as_millis(),
        payload_bytes: o.payload,
        duration_s: o.duration.as_secs(),
        connect_ms,
        max_datagram,
        time_to_direct_ms,
        direct_share_pct,
        final_path: path_name(final_p),
        sent: total,
        received,
        loss_pct: (total.saturating_sub(received)) as f64 * 100.0 / total.max(1) as f64,
        rtt_direct: stats(rtts.iter().filter(|r| r.2 == PATH_DIRECT)),
        rtt_relay: stats(rtts.iter().filter(|r| r.2 != PATH_DIRECT)),
        iroh_path_rtt_ms: iroh_rtt.map(|d| d.as_millis()),
    };

    print_dial(&report);
    write_json(out, "dial", &report)?;
    ep.close().await;
    Ok(())
}

fn selected_path(conn: &Connection) -> (u8, Option<Duration>) {
    let paths = conn.paths();
    match paths.iter().find(|p| p.is_selected()) {
        Some(p) if p.is_relay() => (PATH_RELAY, Some(p.rtt())),
        Some(p) => (PATH_DIRECT, Some(p.rtt())),
        None => (PATH_UNKNOWN, None),
    }
}

fn path_name(p: u8) -> &'static str {
    match p {
        PATH_DIRECT => "doğrudan",
        PATH_RELAY => "relay",
        _ => "bilinmiyor",
    }
}

fn stats<'a>(it: impl Iterator<Item = &'a (u64, Duration, u8)>) -> Option<RttStats> {
    let mut seq_rtt: Vec<(u64, f64)> = it.map(|(s, d, _)| (*s, d.as_secs_f64() * 1e3)).collect();
    if seq_rtt.is_empty() {
        return None;
    }
    seq_rtt.sort_by_key(|(s, _)| *s);
    let jitter = if seq_rtt.len() > 1 {
        seq_rtt
            .windows(2)
            .map(|w| (w[1].1 - w[0].1).abs())
            .sum::<f64>()
            / (seq_rtt.len() - 1) as f64
    } else {
        0.0
    };
    let mut v: Vec<f64> = seq_rtt.into_iter().map(|(_, r)| r).collect();
    v.sort_by(|a, b| a.total_cmp(b));
    let pick = |q: f64| v[((v.len() - 1) as f64 * q).round() as usize];
    Some(RttStats {
        n: v.len(),
        mean_ms: v.iter().sum::<f64>() / v.len() as f64,
        p50_ms: pick(0.50),
        p95_ms: pick(0.95),
        p99_ms: pick(0.99),
        max_ms: *v.last().unwrap(),
        jitter_ms: jitter,
    })
}

fn print_dial(r: &DialReport) {
    println!("\n  ── Sonuç ──");
    println!("  Bağlantı süresi      : {} ms", r.connect_ms);
    println!(
        "  Doğrudana geçiş      : {}",
        r.time_to_direct_ms
            .map(|ms| format!("{ms} ms"))
            .unwrap_or_else(|| "OLMADI (tamamen relay)".into())
    );
    println!("  Doğrudan pay         : %{:.0}", r.direct_share_pct);
    println!("  Son yol              : {}", r.final_path);
    println!(
        "  Gönderilen / dönen   : {} / {}  (kayıp %{:.2})",
        r.sent, r.received, r.loss_pct
    );
    for (label, s) in [("doğrudan", &r.rtt_direct), ("relay", &r.rtt_relay)] {
        if let Some(s) = s {
            println!(
                "  RTT {label:<9}        : ort {:.1}  p50 {:.1}  p95 {:.1}  p99 {:.1}  max {:.1}  jitter {:.1} ms  (n={})",
                s.mean_ms, s.p50_ms, s.p95_ms, s.p99_ms, s.max_ms, s.jitter_ms, s.n
            );
        }
    }
    let main = r.rtt_direct.as_ref().or(r.rtt_relay.as_ref());
    println!("\n  sonuclar.md için satır:");
    println!(
        "  | {} | {} ({}) | {} | {} | {} | {} | {} | {:.2} | |",
        chrono::Local::now().format("%Y-%m-%d"),
        r.isp.as_deref().unwrap_or("?"),
        r.link,
        r.peer_isp.as_deref().unwrap_or("?"),
        r.final_path,
        r.time_to_direct_ms
            .map(|ms| format!("{ms} ms"))
            .unwrap_or_else(|| "-".into()),
        main.map(|s| format!("{:.1}", s.p50_ms))
            .unwrap_or_else(|| "-".into()),
        main.map(|s| format!("{:.1}", s.p95_ms))
            .unwrap_or_else(|| "-".into()),
        r.loss_pct
    );
    println!();
}

fn write_json<T: Serialize>(out: Option<PathBuf>, kind: &str, value: &T) -> Result<()> {
    let path = out.unwrap_or_else(|| {
        PathBuf::from(format!(
            "nat-probe-{kind}-{}.json",
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        ))
    });
    std::fs::write(&path, serde_json::to_string_pretty(value)?)
        .with_context(|| format!("{} yazılamadı", path.display()))?;
    println!("  JSON kaydedildi: {}\n", path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_matches_opus_frame_size() {
        // 48 kbps × 10 ms = 60 bayt Opus + 8 bayt başlık
        assert_eq!(payload_bytes(48, 10), 68);
        // 40 kbps × 20 ms = 100 bayt (Mumble profili)
        assert_eq!(payload_bytes(40, 20), 108);
    }

    #[test]
    fn shared_address_space_is_detected() {
        assert!(is_shared_space(Ipv4Addr::new(100, 64, 0, 1)));
        assert!(is_shared_space(Ipv4Addr::new(100, 127, 255, 254)));
        assert!(!is_shared_space(Ipv4Addr::new(100, 128, 0, 1)));
        assert!(!is_shared_space(Ipv4Addr::new(192, 168, 1, 1)));
    }

    #[test]
    fn stats_percentiles_and_jitter() {
        let d = |ms| Duration::from_millis(ms);
        let v = [(0, d(10), 1), (1, d(20), 1), (2, d(10), 1), (3, d(20), 1)];
        let s = stats(v.iter()).unwrap();
        assert_eq!(s.n, 4);
        assert!((s.mean_ms - 15.0).abs() < 0.01);
        assert!((s.jitter_ms - 10.0).abs() < 0.01);
        assert!((s.max_ms - 20.0).abs() < 0.01);
    }
}
