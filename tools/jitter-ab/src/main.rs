//! Jitter buffer A/B denemesi (MIMARI.md §9.4, Faz 2): bizim uyarlanabilir tamponumuz
//! (`crates/jitter`) ile WebRTC NetEq'in Rust portu (`neteq` crate'i), **aynı** simüle
//! ağ izi üzerinde karşılaştırılır.
//!
//! Ölçülenler:
//! - **Tampon gecikmesi:** paketin gelişinden çalınmasına kadar geçen süre (ortalama).
//!   Düşük olması iyi: doğrudan ağızdan kulağa gecikmeye eklenir.
//! - **Gizleme oranı:** kayıp ya da geç kalan paket yüzünden yapay üretilen ses oranı
//!   (PLC/FEC). Düşük olması iyi: robotik ses ve kesilme algısı.
//!
//! Kullanım: `cargo run --release -p jitter-ab` (profiller: temiz, orta, kötü, ani).

use std::collections::BTreeMap;
use std::sync::Arc;

use neteq::api::{AudioDecoder, AudioDecoderFactory, SimulatedClock, SpeechType};
use neteq::{AudioFrame, Config, NetEq, RtpHeader, RtpPacketInfo, SdpAudioFormat};
use proto::audio::{FRAME, Frame, MAX_PACKET_SAMPLES, SAMPLE_RATE};

/// Simülasyon süresi: 60 sn, 10 ms'lik paketler.
const PACKETS: usize = 6000;
const PAYLOAD_TYPE: u8 = 111;

/// Basit, tekrarlanabilir rastgele sayı üreteci (xorshift).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    /// Ortalaması `mean` olan üstel dağılım.
    fn exp(&mut self, mean: f64) -> f64 {
        -mean * (1.0 - self.next()).ln()
    }
}

/// Ağ profili.
#[derive(Clone, Copy)]
struct Profile {
    name: &'static str,
    /// Sabit tek yön gecikme (ms).
    base_ms: f64,
    /// Titreşim (üstel dağılımın ortalaması, ms).
    jitter_ms: f64,
    /// Paket kaybı oranı.
    loss: f64,
    /// Her bu kadar pakette bir ani gecikme sıçraması (Wi‑Fi, arka planda indirme).
    spike_every: usize,
    spike_ms: f64,
}

const PROFILES: [Profile; 4] = [
    Profile {
        name: "temiz (fiber)",
        base_ms: 15.0,
        jitter_ms: 1.5,
        loss: 0.0,
        spike_every: 0,
        spike_ms: 0.0,
    },
    Profile {
        name: "orta (ev Wi‑Fi)",
        base_ms: 25.0,
        jitter_ms: 6.0,
        loss: 0.01,
        spike_every: 0,
        spike_ms: 0.0,
    },
    Profile {
        name: "kötü (yoğun hat)",
        base_ms: 40.0,
        jitter_ms: 15.0,
        loss: 0.03,
        spike_every: 0,
        spike_ms: 0.0,
    },
    Profile {
        name: "ani sıçramalar",
        base_ms: 25.0,
        jitter_ms: 4.0,
        loss: 0.005,
        spike_every: 500,
        spike_ms: 120.0,
    },
];

/// Bir paketin ne zaman geldiği (ms) ya da hiç gelmediği.
fn arrivals(profile: Profile, seed: u64) -> Vec<Option<f64>> {
    let mut rng = Rng(seed);
    let mut spike_left = 0usize;
    (0..PACKETS)
        .map(|i| {
            let sent = i as f64 * 10.0;
            if profile.spike_every > 0 && i % profile.spike_every == 0 && i > 0 {
                spike_left = 12;
            }
            let spike = if spike_left > 0 {
                spike_left -= 1;
                profile.spike_ms * spike_left as f64 / 12.0
            } else {
                0.0
            };
            if rng.next() < profile.loss {
                return None;
            }
            Some(sent + profile.base_ms + rng.exp(profile.jitter_ms) + spike)
        })
        .collect()
}

/// Konuşma benzeri sinyalden üretilmiş gerçek Opus paketleri.
fn packets() -> Vec<Vec<u8>> {
    let mut encoder = codec::Encoder::new(codec::Profile::Normal).expect("kodlayıcı");
    encoder.set_expected_loss(5).expect("FEC");
    (0..PACKETS)
        .map(|i| {
            let pcm: Vec<f32> = (0..FRAME)
                .map(|n| {
                    let t = (i * FRAME + n) as f32 / SAMPLE_RATE as f32;
                    let env = 0.6 + 0.4 * (std::f32::consts::TAU * 3.0 * t).sin();
                    0.3 * env
                        * ((std::f32::consts::TAU * 150.0 * t).sin()
                            + 0.5 * (std::f32::consts::TAU * 300.0 * t).sin())
                })
                .collect();
            encoder
                .push(&pcm)
                .expect("kodlama")
                .expect("10 ms paket")
                .to_vec()
        })
        .collect()
}

struct Outcome {
    /// Ortalama tampon gecikmesi (ms).
    delay_ms: f64,
    /// Gizlenen (yapay üretilen) ses oranı (%).
    concealed_pct: f64,
}

/// Bizim tamponumuz: her 10 ms'de bir çerçeve çalınır.
fn run_ours(profile: Profile, seed: u64, packets: &[Vec<u8>]) -> Outcome {
    let arrivals = arrivals(profile, seed);
    let mut order: Vec<(f64, usize)> = arrivals
        .iter()
        .enumerate()
        .filter_map(|(i, a)| a.map(|t| (t, i)))
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut buffer = jitter::JitterBuffer::adaptive(2, 1, 12);
    let mut decoder = codec::Decoder::new().expect("çözücü");
    let mut out = vec![0f32; MAX_PACKET_SAMPLES];
    let mut next = 0;
    let (mut waited, mut played, mut concealed, mut total) = (0.0, 0usize, 0usize, 0usize);
    let mut started = false;
    let end = PACKETS as f64 * 10.0 + 500.0;
    let mut now = 0.0;
    while now < end {
        while next < order.len() && order[next].0 <= now {
            let (_, seq) = order[next];
            buffer.push(seq as u32, packets[seq].clone());
            next += 1;
        }
        let frame = buffer.pop();
        match &frame {
            Frame::Packet(_) => {
                started = true;
                // Hangi paket çalındı? Gecikmeyi gelişinden ölç.
                played += 1;
            }
            Frame::Lost | Frame::Recover(_) => concealed += 1,
            Frame::Silence => {}
        }
        if started && !matches!(frame, Frame::Silence) {
            total += 1;
        }
        let _ = decoder.decode(&frame, &mut out);
        if matches!(frame, Frame::Packet(_))
            && let Some(seq) = buffer.last_played()
            && let Some(Some(arrived)) = arrivals.get(seq as usize)
        {
            waited += (now - arrived).max(0.0);
        }
        now += 10.0;
    }
    Outcome {
        delay_ms: waited / played.max(1) as f64,
        concealed_pct: 100.0 * concealed as f64 / total.max(1) as f64,
    }
}

/// NetEq'e verilen Opus çözücüsü (libopus 1.6.1, bizim kullandığımızın aynısı).
struct OpusDecoder(opus::Decoder);

impl AudioDecoder for OpusDecoder {
    fn decode_internal(
        &mut self,
        encoded: &[u8],
        _sample_rate_hz: i32,
        decoded: &mut [i16],
        speech_type: &mut SpeechType,
    ) -> i32 {
        *speech_type = SpeechType::Speech;
        self.0
            .decode(encoded, decoded, false)
            .map(|n| n as i32)
            .unwrap_or(-1)
    }

    fn decode_redundant_internal(
        &mut self,
        encoded: &[u8],
        _sample_rate_hz: i32,
        decoded: &mut [i16],
        speech_type: &mut SpeechType,
    ) -> i32 {
        *speech_type = SpeechType::Speech;
        let n = (FRAME).min(decoded.len());
        self.0
            .decode(encoded, &mut decoded[..n], true)
            .map(|n| n as i32)
            .unwrap_or(-1)
    }

    fn has_decode_plc(&self) -> bool {
        true
    }

    fn decode_plc(&mut self, num_frames: usize, decoded: &mut [i16]) -> usize {
        let n = (num_frames * FRAME).min(decoded.len());
        self.0.decode(&[], &mut decoded[..n], false).unwrap_or(0)
    }

    fn reset(&mut self) {
        let _ = self.0.reset_state();
    }

    fn packet_duration(&self, encoded: &[u8]) -> i32 {
        opus::packet::get_nb_samples(encoded, SAMPLE_RATE)
            .map(|n| n as i32)
            .unwrap_or(FRAME as i32)
    }

    fn packet_has_fec(&self, encoded: &[u8]) -> bool {
        !encoded.is_empty()
    }

    fn sample_rate_hz(&self) -> i32 {
        SAMPLE_RATE as i32
    }

    fn channels(&self) -> usize {
        1
    }
}

struct Factory;

impl AudioDecoderFactory for Factory {
    fn make_decoder(&self, format: &SdpAudioFormat) -> Option<Box<dyn AudioDecoder>> {
        if !format.name.eq_ignore_ascii_case("opus") {
            return None;
        }
        let decoder = opus::Decoder::new(SAMPLE_RATE, opus::Channels::Mono).ok()?;
        Some(Box::new(OpusDecoder(decoder)))
    }
}

fn run_neteq(profile: Profile, seed: u64, packets: &[Vec<u8>]) -> Outcome {
    let arrivals = arrivals(profile, seed);
    let mut order: Vec<(f64, usize)> = arrivals
        .iter()
        .enumerate()
        .filter_map(|(i, a)| a.map(|t| (t, i)))
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));

    let clock = Arc::new(SimulatedClock::new(0));
    let config = Config {
        sample_rate_hz: SAMPLE_RATE as i32,
        ..Config::default()
    };
    let mut neteq = NetEq::builder(config)
        .decoder_factory(Arc::new(Factory))
        .clock(clock.clone())
        .build();
    let mut codecs = BTreeMap::new();
    codecs.insert(PAYLOAD_TYPE as i32, SdpAudioFormat::new("opus", 48_000, 2));
    neteq.set_codecs(&codecs);

    let mut frame = AudioFrame::new();
    let mut next = 0;
    let end = PACKETS as f64 * 10.0 + 500.0;
    let mut now_ms = 0i64;
    let mut stats = Vec::new();
    while (now_ms as f64) < end {
        clock.set_time_us(now_ms * 1000);
        while next < order.len() && order[next].0 <= now_ms as f64 {
            let (_, seq) = order[next];
            let header = RtpHeader {
                marker_bit: false,
                payload_type: PAYLOAD_TYPE,
                sequence_number: seq as u16,
                timestamp: (seq * FRAME) as u32,
                ssrc: 0x5e51,
            };
            let info = RtpPacketInfo::new(&header, Some(now_ms * 1000));
            let _ = neteq.insert_packet(&header, &packets[seq], info);
            next += 1;
        }
        let _ = neteq.get_audio(&mut frame, None);
        now_ms += 10;
        if now_ms % 1000 == 0 {
            stats.push(neteq.network_statistics());
        }
    }
    let delay = stats
        .iter()
        .map(|s| f64::from(s.mean_waiting_time_ms.max(0)))
        .sum::<f64>()
        / stats.len().max(1) as f64;
    // expand_rate: Q14 kesir (16384 = %100), her istatistik penceresi için.
    let concealed = stats
        .iter()
        .map(|s| f64::from(s.expand_rate) / 16384.0 * 100.0)
        .sum::<f64>()
        / stats.len().max(1) as f64;
    Outcome {
        delay_ms: delay,
        concealed_pct: concealed,
    }
}

fn main() {
    let packets = packets();
    println!("Jitter buffer A/B — 60 sn konuşma, 10 ms Opus, 3 tohum ortalaması\n");
    println!("| Ağ profili | Bizim: gecikme | Bizim: gizleme | NetEq: gecikme | NetEq: gizleme |");
    println!("|---|---|---|---|---|");
    for profile in PROFILES {
        let (mut a, mut b) = ((0.0, 0.0), (0.0, 0.0));
        let seeds = [7u64, 1337, 424242];
        for seed in seeds {
            let ours = run_ours(profile, seed, &packets);
            let theirs = run_neteq(profile, seed, &packets);
            a.0 += ours.delay_ms;
            a.1 += ours.concealed_pct;
            b.0 += theirs.delay_ms;
            b.1 += theirs.concealed_pct;
        }
        let n = seeds.len() as f64;
        println!(
            "| {} | {:.1} ms | %{:.2} | {:.1} ms | %{:.2} |",
            profile.name,
            a.0 / n,
            a.1 / n,
            b.0 / n,
            b.1 / n
        );
    }
}
