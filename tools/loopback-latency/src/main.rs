//! loopback-latency: Faz 0 ses G/Ç gecikme ölçümü (MIMARI.md §16.1, M4).
//!
//! Hoparlörden/kulaklıktan kısa bir "chirp" (frekans taraması) çalar, mikrofondan
//! dinler ve çapraz korelasyonla geri geldiği anı bulur. Ölçülen değer, uygulamanın
//! çıkış tamponuna yazdığı örnekten giriş tamponunda o örneği gördüğü ana kadar geçen
//! **uygulamadan uygulamaya gidiş-dönüş** süresidir:
//!   çıkış tamponu + ses motoru + sürücü + DAC + (akustik yol) + ADC + giriş tamponu.
//! Akustik yol, mikrofon hoparlöre 30 cm uzaktaysa ~1 ms'dir. Doğruluk yaklaşık ±1
//! cihaz periyodudur.
//!
//! Kurulum: kulaklığın bir tarafını mikrofonun yanına koyun ya da hoparlör sesini
//! açın. En iyisi bir loopback kablosu (çıkış → giriş).
//!
//! Not: Bu bir ölçüm aracıdır, ürün kodu değildir. Ses geri çağrılarında (callback)
//! bellek ayırır; ürün koddaki "RT iş parçacığı kutsaldır" kuralı burada bilerek
//! gevşetilmiştir.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::Parser;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::Serialize;

#[derive(Parser)]
#[command(
    version,
    about = "Ses G/Ç gidiş-dönüş gecikmesini ölçer (cpal / WASAPI paylaşımlı)"
)]
struct Cli {
    /// Ölçüm sayısı
    #[arg(long, default_value_t = 20)]
    count: usize,
    /// Chirp'ler arası süre (ms)
    #[arg(long, default_value_t = 600)]
    interval_ms: u64,
    /// Çıkış seviyesi (0.0–1.0)
    #[arg(long, default_value_t = 0.5)]
    level: f32,
    /// Cihaz/ortam notu, örn. "HyperX Cloud USB"
    #[arg(long)]
    note: Option<String>,
    /// JSON sonucun yazılacağı dosya
    #[arg(long)]
    out: Option<std::path::PathBuf>,
}

/// Çıkış geri çağrısından analiz iş parçacığına: bir chirp şu an "planlandı".
struct Emitted {
    /// Geri çağrının çağrıldığı an + tampon içindeki ofset süresi
    scheduled: Instant,
}

/// Giriş geri çağrısından analiz iş parçacığına: bir tampon.
struct Captured {
    at: Instant,
    mono: Vec<f32>,
}

#[derive(Serialize)]
struct Report {
    tool: &'static str,
    version: &'static str,
    timestamp: String,
    host: String,
    input_device: String,
    output_device: String,
    input_rate: u32,
    output_rate: u32,
    input_channels: u16,
    output_channels: u16,
    note: Option<String>,
    attempts: usize,
    detected: usize,
    rtt_ms: Vec<f64>,
    median_ms: Option<f64>,
    p10_ms: Option<f64>,
    p90_ms: Option<f64>,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let host = cpal::default_host();
    let out_dev = host
        .default_output_device()
        .context("varsayılan çıkış cihazı yok")?;
    let in_dev = host
        .default_input_device()
        .context("varsayılan mikrofon yok (bir mikrofon bağlayıp varsayılan yapın)")?;

    let out_cfg = out_dev.default_output_config()?;
    let in_cfg = in_dev.default_input_config()?;
    if out_cfg.sample_format() != cpal::SampleFormat::F32
        || in_cfg.sample_format() != cpal::SampleFormat::F32
    {
        bail!(
            "yalnızca f32 cihaz biçimi destekleniyor (çıkış: {:?}, giriş: {:?})",
            out_cfg.sample_format(),
            in_cfg.sample_format()
        );
    }
    let out_rate = out_cfg.sample_rate();
    let in_rate = in_cfg.sample_rate();
    let out_ch = out_cfg.channels() as usize;
    let in_ch = in_cfg.channels() as usize;
    let name = |d: &cpal::Device| {
        d.description()
            .map(|x| x.name().to_string())
            .unwrap_or_else(|_| "?".into())
    };

    println!(
        "\n  Çıkış : {} ({} Hz, {} kanal)",
        name(&out_dev),
        out_rate,
        out_ch
    );
    println!(
        "  Giriş : {} ({} Hz, {} kanal)",
        name(&in_dev),
        in_rate,
        in_ch
    );
    println!(
        "  {} ölçüm, {} ms aralık. Ortam sessiz olsun.\n",
        cli.count, cli.interval_ms
    );

    let chirp_out = make_chirp(out_rate, cli.level);
    let chirp_ref = make_chirp(in_rate, 1.0);

    let (emit_tx, emit_rx) = mpsc::channel::<Emitted>();
    let (cap_tx, cap_rx) = mpsc::channel::<Captured>();

    // ── Çıkış: her `interval` örnekte bir chirp başlat ──
    let interval_frames = (out_rate as u64 * cli.interval_ms / 1000) as usize;
    let mut frame_counter: usize = 0;
    let mut chirp_pos: Option<usize> = None;
    let mut emitted = 0usize;
    let total = cli.count;
    let out_stream = out_dev.build_output_stream(
        out_cfg.config(),
        move |data: &mut [f32], _| {
            let now = Instant::now();
            let frames = data.len() / out_ch;
            for i in 0..frames {
                // İlk 1 sn ısınma, sonra periyodik chirp.
                if chirp_pos.is_none()
                    && emitted < total
                    && frame_counter >= out_rate as usize
                    && frame_counter.is_multiple_of(interval_frames)
                {
                    chirp_pos = Some(0);
                    emitted += 1;
                    let offset = Duration::from_secs_f64(i as f64 / out_rate as f64);
                    let _ = emit_tx.send(Emitted {
                        scheduled: now + offset,
                    });
                }
                let s = match chirp_pos {
                    Some(p) if p < chirp_out.len() => {
                        chirp_pos = Some(p + 1);
                        chirp_out[p]
                    }
                    Some(_) => {
                        chirp_pos = None;
                        0.0
                    }
                    None => 0.0,
                };
                for c in 0..out_ch {
                    data[i * out_ch + c] = s;
                }
                frame_counter += 1;
            }
        },
        |e| eprintln!("  çıkış hatası: {e}"),
        None,
    )?;

    // ── Giriş: tamponları zaman damgasıyla analiz iş parçacığına gönder ──
    let in_stream = in_dev.build_input_stream(
        in_cfg.config(),
        move |data: &[f32], _| {
            let at = Instant::now();
            let mono = data
                .chunks(in_ch)
                .map(|c| c.iter().sum::<f32>() / in_ch as f32)
                .collect();
            let _ = cap_tx.send(Captured { at, mono });
        },
        |e| eprintln!("  giriş hatası: {e}"),
        None,
    )?;

    in_stream.play()?;
    out_stream.play()?;

    // ── Analiz ──
    // Sürekli örnek tamponu; her örneğin yakalanma anı, tamponun geri çağrı anından
    // geriye doğru hesaplanır: t(j) = at − (n − j) / rate.
    let mut samples: Vec<f32> = Vec::new();
    let mut times: Vec<Instant> = Vec::new();
    let mut pending: Vec<Emitted> = Vec::new();
    let mut rtts: Vec<f64> = Vec::new();
    let mut undetected = 0usize;
    let window = Duration::from_millis(cli.interval_ms.min(500));
    let deadline =
        Instant::now() + Duration::from_millis(1500 + cli.interval_ms * (cli.count as u64 + 2));

    while Instant::now() < deadline && (rtts.len() + undetected) < cli.count {
        while let Ok(e) = emit_rx.try_recv() {
            pending.push(e);
        }
        match cap_rx.recv_timeout(Duration::from_millis(50)) {
            Ok(c) => {
                let n = c.mono.len();
                for (j, s) in c.mono.into_iter().enumerate() {
                    let back = Duration::from_secs_f64((n - j) as f64 / in_rate as f64);
                    samples.push(s);
                    times.push(c.at.checked_sub(back).unwrap_or(c.at));
                }
            }
            Err(_) => continue,
        }

        // Penceresi dolmuş chirp'leri değerlendir.
        let newest = *times.last().unwrap_or(&Instant::now());
        pending.retain(|e| {
            if newest < e.scheduled + window {
                return true; // henüz yeterli veri yok
            }
            match detect(&samples, &times, &chirp_ref, e.scheduled, window) {
                Some(t) => {
                    let ms = t.duration_since(e.scheduled).as_secs_f64() * 1e3;
                    println!("  #{:<3} {:>6.1} ms", rtts.len() + 1, ms);
                    rtts.push(ms);
                }
                None => {
                    undetected += 1;
                    println!("  #?   algılanamadı (ses çok kısık ya da ortam gürültülü)");
                }
            }
            false
        });

        // Belleği sınırla: 3 sn'den eski örnekleri at.
        if let Some(cut) = times
            .iter()
            .position(|t| newest.duration_since(*t) < Duration::from_secs(3))
            && cut > 0
        {
            samples.drain(..cut);
            times.drain(..cut);
        }
    }
    drop(out_stream);
    drop(in_stream);

    let out = cli.out.clone();
    let mut sorted = rtts.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let q = |p: f64| {
        (!sorted.is_empty()).then(|| sorted[((sorted.len() - 1) as f64 * p).round() as usize])
    };
    let report = Report {
        tool: "loopback-latency",
        version: env!("CARGO_PKG_VERSION"),
        timestamp: chrono::Local::now().to_rfc3339(),
        host: format!("{:?}", host.id()),
        input_device: name(&in_dev),
        output_device: name(&out_dev),
        input_rate: in_rate,
        output_rate: out_rate,
        input_channels: in_ch as u16,
        output_channels: out_ch as u16,
        note: cli.note,
        attempts: cli.count,
        detected: rtts.len(),
        rtt_ms: rtts,
        median_ms: q(0.5),
        p10_ms: q(0.1),
        p90_ms: q(0.9),
    };

    println!("\n  ── Sonuç ──");
    println!("  Algılanan: {}/{}", report.detected, report.attempts);
    match (report.median_ms, report.p10_ms, report.p90_ms) {
        (Some(m), Some(a), Some(b)) => println!(
            "  Gidiş-dönüş: medyan {m:.1} ms  (p10 {a:.1}, p90 {b:.1})\n  → Tek yön kabaca {:.1} ms",
            m / 2.0
        ),
        _ => println!("  Ölçüm alınamadı."),
    }
    let path = out.unwrap_or_else(|| report.default_path());
    std::fs::write(&path, serde_json::to_string_pretty(&report)?)?;
    println!("  JSON kaydedildi: {}\n", path.display());
    Ok(())
}

impl Report {
    fn default_path(&self) -> std::path::PathBuf {
        std::path::PathBuf::from(format!(
            "loopback-latency-{}.json",
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        ))
    }
}

/// 10 ms, 1–8 kHz doğrusal frekans taraması, Hann pencereli.
fn make_chirp(rate: u32, level: f32) -> Vec<f32> {
    let n = (rate as f64 * 0.010) as usize;
    let (f0, f1) = (1000.0f64, 8000.0f64);
    let dur = n as f64 / rate as f64;
    (0..n)
        .map(|i| {
            let t = i as f64 / rate as f64;
            let phase = 2.0 * std::f64::consts::PI * (f0 * t + (f1 - f0) * t * t / (2.0 * dur));
            let w = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / (n - 1) as f64).cos();
            (phase.sin() * w) as f32 * level
        })
        .collect()
}

/// `scheduled`'dan sonraki `window` içinde chirp'in başladığı anı normalize çapraz
/// korelasyonla bulur. Tepe yeterince belirgin değilse `None`.
fn detect(
    samples: &[f32],
    times: &[Instant],
    chirp: &[f32],
    scheduled: Instant,
    window: Duration,
) -> Option<Instant> {
    let start = times.iter().position(|t| *t >= scheduled)?;
    let end = times
        .iter()
        .position(|t| *t >= scheduled + window)
        .unwrap_or(times.len());
    if end <= start + chirp.len() {
        return None;
    }
    let chirp_energy: f32 = chirp.iter().map(|x| x * x).sum::<f32>().sqrt();
    let mut best = (0.0f32, start);
    let mut sum = 0.0f32;
    let mut count = 0usize;
    for k in start..end - chirp.len() {
        let seg = &samples[k..k + chirp.len()];
        let dot: f32 = seg.iter().zip(chirp).map(|(a, b)| a * b).sum();
        let e: f32 = seg.iter().map(|x| x * x).sum::<f32>().sqrt();
        let ncc = if e > 1e-9 {
            dot / (e * chirp_energy)
        } else {
            0.0
        };
        sum += ncc.abs();
        count += 1;
        if ncc > best.0 {
            best = (ncc, k);
        }
    }
    let mean = sum / count.max(1) as f32;
    // Tepe hem mutlak olarak hem ortalamaya göre belirgin olmalı.
    (best.0 > 0.4 && best.0 > 4.0 * mean).then(|| times[best.1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chirp_is_found_at_the_right_offset() {
        let rate = 48_000;
        let chirp = make_chirp(rate, 1.0);
        let t0 = Instant::now();
        let n = rate as usize / 2; // 500 ms
        let delay = 1234; // örnek
        let mut samples = vec![0.0f32; n];
        // biraz gürültü
        for (i, s) in samples.iter_mut().enumerate() {
            *s = ((i * 7919 % 101) as f32 / 101.0 - 0.5) * 0.01;
        }
        for (i, c) in chirp.iter().enumerate() {
            samples[delay + i] += c * 0.3;
        }
        let times: Vec<Instant> = (0..n)
            .map(|i| t0 + Duration::from_secs_f64(i as f64 / rate as f64))
            .collect();
        let found = detect(&samples, &times, &chirp, t0, Duration::from_millis(500)).unwrap();
        let ms = found.duration_since(t0).as_secs_f64() * 1e3;
        let want = delay as f64 / rate as f64 * 1e3;
        assert!(
            (ms - want).abs() < 0.1,
            "bulunan {ms} ms, beklenen {want} ms"
        );
    }

    #[test]
    fn silence_is_not_detected() {
        let rate = 48_000;
        let chirp = make_chirp(rate, 1.0);
        let t0 = Instant::now();
        let n = rate as usize / 2;
        let samples = vec![0.0f32; n];
        let times: Vec<Instant> = (0..n)
            .map(|i| t0 + Duration::from_secs_f64(i as f64 / rate as f64))
            .collect();
        assert!(detect(&samples, &times, &chirp, t0, Duration::from_millis(500)).is_none());
    }
}
