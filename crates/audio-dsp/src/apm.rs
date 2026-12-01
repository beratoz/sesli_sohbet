//! WebRTC ses işleme (sonora 0.3, saf Rust, BSD-3): yüksek geçiren filtre, yankı
//! iptali (AEC3) ve otomatik kazanç (AGC2).
//!
//! MIMARI.md §9.1'deki gönderim sırası şöyle:
//!
//! ```text
//! HPF → AEC3 (isteğe bağlı) → RNNoise → AGC2 (limiter dahil) → VAD/kapı → Opus
//! ```
//!
//! RNNoise sonora'nın dışında (`denoise`) olduğu için sonora iki örnekle kullanılır:
//! `pre` HPF ve AEC3'ü, `post` AGC2'yi çalıştırır. Kazanç gürültü bastırmadan **sonra**
//! gelir; tersi olsaydı AGC önce oda gürültüsünü yükseltir, RNNoise de onunla uğraşırdı.
//!
//! **AEC3 varsayılan olarak kapalı** (kulaklık kullanımı). Hoparlörle konuşan biri
//! açtığında son karışım `render` ile yankı referansı olarak verilmelidir.
//!
//! sonora 10 ms'lik çerçeve ister; ses hattının çerçevesi de 10 ms (`FRAME`).

use proto::audio::{FRAME, SAMPLE_RATE};
use sonora::config::{AdaptiveDigital, EchoCanceller, GainController2, HighPassFilter};
use sonora::{AudioProcessing, Config, StreamConfig};

/// Hoparlörden çıkan sesin mikrofona dönmesine kadar geçen süre için ilk tahmin:
/// hoparlör tamponu (30 ms) + cihaz tamponları. AEC3'ün kendi gecikme kestiricisi
/// bunu zaten ayarlar; burada yalnızca başlangıç noktası veriliyor.
const ECHO_DELAY_HINT_MS: i32 = 50;

/// Mikrofon zincirindeki WebRTC işleme adımları.
pub struct CaptureProcessor {
    pre: AudioProcessing,
    post: AudioProcessing,
    echo_cancel: bool,
    agc: bool,
    scratch: Vec<f32>,
}

impl Default for CaptureProcessor {
    fn default() -> Self {
        Self::new(false, true)
    }
}

impl CaptureProcessor {
    pub fn new(echo_cancel: bool, agc: bool) -> Self {
        let stream = StreamConfig::new(SAMPLE_RATE, 1);
        let pre = AudioProcessing::builder()
            .config(pre_config(echo_cancel))
            .capture_config(stream)
            .render_config(stream)
            .build();
        let post = AudioProcessing::builder()
            .config(post_config())
            .capture_config(stream)
            .build();
        let mut processor = Self {
            pre,
            post,
            echo_cancel,
            agc,
            scratch: vec![0.0; FRAME],
        };
        processor.hint_delay();
        processor
    }

    pub fn echo_cancel(&self) -> bool {
        self.echo_cancel
    }

    /// Yankı iptalini açar ya da kapatır. Kullanıcı ayarı değiştirdiğinde çağrılır;
    /// her çerçevede çağrılması ucuzdur (değişmediyse bir şey yapmaz).
    pub fn set_echo_cancel(&mut self, on: bool) {
        if on == self.echo_cancel {
            return;
        }
        self.echo_cancel = on;
        self.pre.apply_config(pre_config(on));
        self.hint_delay();
    }

    pub fn agc(&self) -> bool {
        self.agc
    }

    pub fn set_agc(&mut self, on: bool) {
        self.agc = on;
    }

    /// Hoparlöre giden son karışım: yankı iptalinin referansı. Yalnızca yankı iptali
    /// açıkken bir şey yapar. `frame` 10 ms olmalı.
    pub fn render(&mut self, frame: &[f32]) {
        if !self.echo_cancel || frame.len() != FRAME {
            return;
        }
        let (src, dest) = (frame, &mut self.scratch[..]);
        if let Err(err) = self.pre.process_render_f32(&[src], &mut [dest]) {
            tracing::debug!("echo reference was not accepted: {err:?}");
        }
    }

    /// HPF ve (açıksa) AEC3. RNNoise'dan önce çağrılır.
    pub fn pre(&mut self, pcm: &mut [f32]) {
        if self.echo_cancel {
            // AEC3 her çerçevede gecikme bilgisini bekler.
            let _ = self.pre.set_stream_delay_ms(ECHO_DELAY_HINT_MS);
        }
        process(&mut self.pre, &mut self.scratch, pcm);
    }

    /// AGC2 (limiter dahil). RNNoise'dan sonra çağrılır.
    pub fn post(&mut self, pcm: &mut [f32]) {
        if self.agc {
            process(&mut self.post, &mut self.scratch, pcm);
        }
    }

    fn hint_delay(&mut self) {
        if self.echo_cancel {
            let _ = self.pre.set_stream_delay_ms(ECHO_DELAY_HINT_MS);
        }
    }
}

/// Bir çerçeveyi sonora'dan geçirir. Boyu 10 ms değilse dokunmaz.
fn process(apm: &mut AudioProcessing, scratch: &mut [f32], pcm: &mut [f32]) {
    if pcm.len() != FRAME {
        return;
    }
    scratch.copy_from_slice(pcm);
    if let Err(err) = apm.process_capture_f32(&[scratch], &mut [pcm]) {
        tracing::debug!("audio processing skipped a frame: {err:?}");
    }
}

fn pre_config(echo_cancel: bool) -> Config {
    Config {
        high_pass_filter: Some(HighPassFilter::default()),
        echo_canceller: echo_cancel.then(EchoCanceller::default),
        ..Default::default()
    }
}

fn post_config() -> Config {
    Config {
        gain_controller2: Some(GainController2 {
            adaptive_digital: Some(AdaptiveDigital::default()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vad::rms;

    fn voice(start: usize, amplitude: f32) -> Vec<f32> {
        (start..start + FRAME)
            .map(|n| {
                let t = n as f32 / SAMPLE_RATE as f32;
                let mut s = 0.0;
                for (k, a) in [(1.0, 0.5), (2.0, 0.25), (3.0, 0.15), (5.0, 0.08)] {
                    s += a * (std::f32::consts::TAU * 150.0 * k * t).sin();
                }
                amplitude * s
            })
            .collect()
    }

    /// Gerçek konuşma: WebRTC'nin RNN VAD test kaydından 3,1 saniyelik bir parça
    /// (16 kHz, 16 bit; BSD-3, sonora-agc2 üzerinden; bkz. NOTICE). Testte 48 kHz'e
    /// doğrusal olarak çıkarılır.
    fn speech(scale: f32) -> Vec<f32> {
        let bytes = include_bytes!("../tests/resources/speech_16k.pcm");
        let low: Vec<f32> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0 * scale)
            .collect();
        let mut high = Vec::with_capacity(low.len() * 3);
        for pair in low.windows(2) {
            for k in 0..3 {
                high.push(pair[0] + (pair[1] - pair[0]) * k as f32 / 3.0);
            }
        }
        high
    }

    /// Kısık bir mikrofondaki konuşma birkaç saniyede belirgin şekilde yükselir.
    #[test]
    fn agc_brings_quiet_speech_up() {
        let mut processor = CaptureProcessor::default();
        let (mut before, mut after) = (0.0, 0.0);
        let clip = speech(0.05);
        let frames = clip.len() / FRAME;
        for (i, chunk) in clip.as_chunks::<FRAME>().0.iter().enumerate() {
            let mut pcm = chunk.to_vec();
            let input = rms(&pcm);
            processor.pre(&mut pcm);
            processor.post(&mut pcm);
            if i >= frames / 2 {
                before += input;
                after += rms(&pcm);
            }
        }
        assert!(
            after > before * 2.0,
            "kazanç artmalı: önce {before:.4}, sonra {after:.4}"
        );
    }

    /// Konuşma olmayan bir ses (uğultu, sabit ton) yükseltilmez: AGC2 kazancı yalnızca
    /// kendi VAD'i konuşmadan emin olduğunda artırır.
    #[test]
    fn agc_does_not_pump_up_non_speech() {
        let mut processor = CaptureProcessor::default();
        let (mut before, mut after) = (0.0, 0.0);
        for frame in 0..500 {
            let mut pcm = voice(frame * FRAME, 0.01);
            let input = rms(&pcm);
            processor.pre(&mut pcm);
            processor.post(&mut pcm);
            if frame >= 400 {
                before += input;
                after += rms(&pcm);
            }
        }
        assert!(
            after < before * 1.5,
            "konuşma olmayan ses yükselmemeli: önce {before:.4}, sonra {after:.4}"
        );
    }

    /// Bağıran bir mikrofon tam ölçeğin üstüne çıkmaz (AGC2'nin limiter'ı).
    #[test]
    fn a_loud_microphone_never_clips() {
        let mut processor = CaptureProcessor::default();
        for frame in 0..300 {
            let mut pcm = voice(frame * FRAME, 1.2);
            processor.pre(&mut pcm);
            processor.post(&mut pcm);
            if frame > 50 {
                let peak = pcm.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                assert!(peak <= 1.0, "çerçeve {frame}: tepe {peak}");
            }
        }
    }

    /// AGC kapalıyken `post` sinyale dokunmaz.
    #[test]
    fn agc_off_leaves_the_signal_alone() {
        let mut processor = CaptureProcessor::new(false, false);
        let original = voice(0, 0.2);
        let mut pcm = original.clone();
        processor.post(&mut pcm);
        assert_eq!(pcm, original);
    }

    /// Yüksek geçiren filtre mikrofon uğultusunu (DC kayması) temizler.
    #[test]
    fn the_high_pass_filter_removes_dc() {
        let mut processor = CaptureProcessor::new(false, false);
        let mut last = vec![0.0; FRAME];
        for _ in 0..100 {
            let mut pcm = vec![0.2f32; FRAME];
            processor.pre(&mut pcm);
            last = pcm;
        }
        let mean = last.iter().sum::<f32>() / FRAME as f32;
        assert!(mean.abs() < 0.02, "DC kalmamalı: {mean}");
    }

    /// Hoparlörden mikrofona dönen yankı, AEC3 açıkken belirgin şekilde azalır.
    #[test]
    fn echo_cancellation_removes_the_far_end() {
        let mut processor = CaptureProcessor::new(true, false);
        let delay = (ECHO_DELAY_HINT_MS as usize / 10).max(1);
        let far: Vec<Vec<f32>> = (0..600).map(|f| voice(f * FRAME, 0.3)).collect();
        let (mut echo_in, mut echo_out) = (0.0, 0.0);
        for frame in 0..far.len() {
            processor.render(&far[frame]);
            // Mikrofon, hoparlörün `delay` çerçeve önceki sesini yarı güçte duyuyor.
            let mut pcm: Vec<f32> = if frame >= delay {
                far[frame - delay].iter().map(|s| s * 0.5).collect()
            } else {
                vec![0.0; FRAME]
            };
            let input = rms(&pcm);
            processor.pre(&mut pcm);
            if frame >= 400 {
                echo_in += input;
                echo_out += rms(&pcm);
            }
        }
        assert!(
            echo_out < echo_in * 0.3,
            "yankı azalmalı: giriş {echo_in:.3}, çıkış {echo_out:.3}"
        );
    }

    #[test]
    fn toggling_echo_cancellation_is_cheap_and_idempotent() {
        let mut processor = CaptureProcessor::default();
        assert!(!processor.echo_cancel());
        processor.set_echo_cancel(true);
        processor.set_echo_cancel(true);
        assert!(processor.echo_cancel());
        let mut pcm = voice(0, 0.2);
        processor.render(&pcm.clone());
        processor.pre(&mut pcm);
        processor.set_echo_cancel(false);
        assert!(!processor.echo_cancel());
    }

    /// İşlem maliyeti: `cargo test --release -p audio-dsp cpu_cost -- --ignored --nocapture`.
    /// 10 ms'lik bir çerçeveye harcanan süre, çerçeve süresinin yüzdesi olarak tek bir
    /// çekirdeğin ne kadarını yediğini gösterir (MIMARI.md §11.3: ortalama ≤ %5).
    #[test]
    #[ignore = "ölçüm; release derlemede elle çalıştırılır"]
    fn cpu_cost() {
        let clip = speech(0.3);
        for (name, echo) in [("HPF + AGC2", false), ("HPF + AEC3 + AGC2", true)] {
            let mut processor = CaptureProcessor::new(echo, true);
            let frames: Vec<&[f32]> = clip
                .as_chunks::<FRAME>()
                .0
                .iter()
                .map(|c| c.as_slice())
                .collect();
            let start = std::time::Instant::now();
            for _ in 0..5 {
                for frame in &frames {
                    let mut pcm = frame.to_vec();
                    processor.render(frame);
                    processor.pre(&mut pcm);
                    processor.post(&mut pcm);
                }
            }
            let per_frame = start.elapsed() / (frames.len() as u32 * 5);
            eprintln!(
                "{name}: {per_frame:?} / çerçeve = tek çekirdeğin %{:.2}'si",
                per_frame.as_secs_f64() / 0.010 * 100.0
            );
        }
    }
}
