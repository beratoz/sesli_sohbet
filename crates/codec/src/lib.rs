//! Opus kodlayıcı ve çözücü sarmalayıcısı, ses profilleriyle (MIMARI.md §9.3).
//!
//! `opus` 0.4 → `opusic-sys`, which builds the bundled libopus (1.6.1) from source with
//! cmake.
//!
//! Ses hattı 10 ms'lik çerçevelerle çalışır (`proto::audio::FRAME`). Kodlayıcı çerçeveleri
//! profilin paket boyu dolana kadar biriktirir; çözücü ise hangi boyda paket gelirse
//! gelsin çözer. Böylece "Güvenli" profildeki (20 ms) biriyle "Normal" profildeki
//! (10 ms) biri aynı odada sorunsuz konuşur.

use std::fmt;
use std::str::FromStr;

use anyhow::{Context, Result};
use opus::{Application, Bitrate, Channels, Decoder as OpusDecoder, Encoder as OpusEncoder};

use proto::audio::{FRAME, Frame, MAX_PACKET_SAMPLES, SAMPLE_RATE};

/// Varsayılan ("Normal") profilin bit hızı. Altı kişilik bir mesh'te ~240 kbps yükleme.
pub const BITRATE: i32 = 48_000;

/// FEC için bildirilen kayıp oranının üst sınırı. Bunun üstünde FEC bit hızının çoğunu
/// yer ve sesi bozar; o noktada sorun FEC ile çözülecek türden değildir.
pub const MAX_EXPECTED_LOSS: u8 = 30;

/// The largest buffer an Opus packet has to fit into.
const MAX_PACKET: usize = 1500;

/// Kodlayıcının karmaşıklığı. Masaüstünde 10 ucuz (MIMARI.md §9.3).
const COMPLEXITY: i32 = 10;

/// Ses profili: çerçeve boyu, bit hızı, uygulama modu ve FEC birlikte seçilir.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Profile {
    /// 10 ms, 48 kbps VBR, VOIP modu, ölçülen kayba göre FEC. Çoğu hat için.
    #[default]
    Normal,
    /// LAN ya da temiz fiber: 10 ms, `RESTRICTED_LOWDELAY` (yalnızca CELT, en düşük
    /// algoritmik gecikme), FEC yok.
    Ultra,
    /// "Güvenli" (Mumble profili): 20 ms, 40 kbps. Kötü hatlarda ve sürücü
    /// sorunlarında; paket sayısı yarıya iner.
    Safe,
}

impl Profile {
    pub const ALL: [Profile; 3] = [Profile::Normal, Profile::Ultra, Profile::Safe];

    /// Bir paketin süresi (ms).
    pub const fn frame_ms(self) -> u32 {
        match self {
            Profile::Normal | Profile::Ultra => 10,
            Profile::Safe => 20,
        }
    }

    /// Bir paketteki örnek sayısı.
    pub const fn packet_samples(self) -> usize {
        SAMPLE_RATE as usize * self.frame_ms() as usize / 1000
    }

    pub const fn bitrate(self) -> i32 {
        match self {
            Profile::Normal | Profile::Ultra => BITRATE,
            Profile::Safe => 40_000,
        }
    }

    /// In-band FEC kullanılıyor mu? `RESTRICTED_LOWDELAY` SILK'i, dolayısıyla FEC'i kapatır.
    pub const fn fec(self) -> bool {
        !matches!(self, Profile::Ultra)
    }

    fn application(self) -> Application {
        match self {
            Profile::Ultra => Application::LowDelay,
            Profile::Normal | Profile::Safe => Application::Voip,
        }
    }

    /// Arayüzün ses hattına bir `AtomicU8` üzerinden ilettiği değer.
    pub const fn bits(self) -> u8 {
        self as u8
    }

    pub const fn from_bits(bits: u8) -> Self {
        match bits {
            1 => Profile::Ultra,
            2 => Profile::Safe,
            _ => Profile::Normal,
        }
    }

    /// Yapılandırma dosyasında ve komut satırında kullanılan ad.
    pub const fn name(self) -> &'static str {
        match self {
            Profile::Normal => "normal",
            Profile::Ultra => "ultra",
            Profile::Safe => "guvenli",
        }
    }
}

impl fmt::Display for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Profile {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_lowercase().as_str() {
            "normal" => Ok(Profile::Normal),
            "ultra" | "lan" => Ok(Profile::Ultra),
            "guvenli" | "güvenli" | "safe" | "mumble" => Ok(Profile::Safe),
            other => anyhow::bail!("bilinmeyen ses profili: {other} (normal, ultra, guvenli)"),
        }
    }
}

pub struct Encoder {
    inner: OpusEncoder,
    profile: Profile,
    /// Henüz paket olmamış 10 ms'lik çerçeveler (yalnızca 20 ms profilde dolar).
    pending: Vec<f32>,
    scratch: Vec<u8>,
    /// Son bildirilen kayıp oranı (%), profil değişince yeniden uygulanır.
    expected_loss: u8,
}

impl Encoder {
    pub fn new(profile: Profile) -> Result<Self> {
        Ok(Self {
            inner: open_encoder(profile, 0)?,
            profile,
            pending: Vec::with_capacity(Profile::Safe.packet_samples()),
            scratch: vec![0u8; MAX_PACKET],
            expected_loss: 0,
        })
    }

    pub fn profile(&self) -> Profile {
        self.profile
    }

    /// Profili değiştirir. Uygulama modu kodlama başladıktan sonra değiştirilemediği
    /// için kodlayıcı yeniden açılır; yarım kalan paket atılır.
    pub fn set_profile(&mut self, profile: Profile) -> Result<()> {
        if profile == self.profile {
            return Ok(());
        }
        self.inner = open_encoder(profile, self.expected_loss)?;
        self.profile = profile;
        self.pending.clear();
        Ok(())
    }

    /// Hattın ölçülen kayıp oranını (%) bildirir. In-band FEC bu değere göre ne kadar
    /// yedek taşıyacağına karar verir; 0 iken FEC hiçbir şey yapmaz (MIMARI.md §9.3).
    pub fn set_expected_loss(&mut self, percent: u8) -> Result<()> {
        let percent = percent.min(MAX_EXPECTED_LOSS);
        if percent == self.expected_loss {
            return Ok(());
        }
        self.expected_loss = percent;
        if self.profile.fec() {
            self.inner
                .set_packet_loss_perc(i32::from(percent))
                .context("could not set the expected packet loss")?;
        }
        Ok(())
    }

    pub fn expected_loss(&self) -> u8 {
        self.expected_loss
    }

    /// Bir 10 ms'lik çerçeve alır; profilin paket boyu dolduğunda paketi döndürür.
    pub fn push(&mut self, pcm: &[f32]) -> Result<Option<&[u8]>> {
        let want = self.profile.packet_samples();
        if self.pending.is_empty() && pcm.len() == want {
            // Normal yol (10 ms profil): kopyalamadan doğrudan kodla.
            let written = self
                .inner
                .encode_float(pcm, &mut self.scratch)
                .context("could not encode audio")?;
            return Ok(Some(&self.scratch[..written]));
        }

        self.pending.extend_from_slice(pcm);
        if self.pending.len() < want {
            return Ok(None);
        }
        let written = self
            .inner
            .encode_float(&self.pending[..want], &mut self.scratch)
            .context("could not encode audio")?;
        self.pending.drain(..want);
        Ok(Some(&self.scratch[..written]))
    }

    /// Yarım kalmış paketi atar. Mikrofon kapandığında çağrılır: aksi hâlde bir sonraki
    /// konuşmanın başına bir önceki konuşmanın son 10 ms'si yapışır.
    pub fn discard_partial(&mut self) {
        self.pending.clear();
    }
}

fn open_encoder(profile: Profile, expected_loss: u8) -> Result<OpusEncoder> {
    let mut inner = OpusEncoder::new(SAMPLE_RATE, Channels::Mono, profile.application())
        .context("could not open the Opus encoder")?;
    inner
        .set_bitrate(Bitrate::Bits(profile.bitrate()))
        .context("could not set the bitrate")?;
    inner.set_vbr(true).context("could not enable VBR")?;
    inner
        .set_complexity(COMPLEXITY)
        .context("could not set the complexity")?;
    // DTX kapalı: gönderimi zaten VAD ve bas-konuş kesiyor (MIMARI.md §9.3).
    inner.set_dtx(false).context("could not disable DTX")?;
    if profile.fec() {
        inner
            .set_inband_fec(true)
            .context("could not enable in-band FEC")?;
        inner
            .set_packet_loss_perc(i32::from(expected_loss.min(MAX_EXPECTED_LOSS)))
            .context("could not set the expected packet loss")?;
    }
    Ok(inner)
}

pub struct Decoder {
    inner: OpusDecoder,
    /// Son çözülen paketin örnek sayısı. Kayıp bir paketi gizlerken (PLC) ya da FEC
    /// ile kurarken onun da aynı boyda olduğu varsayılır.
    last_samples: usize,
}

impl Decoder {
    pub fn new() -> Result<Self> {
        Ok(Self {
            inner: OpusDecoder::new(SAMPLE_RATE, Channels::Mono)
                .context("could not open the Opus decoder")?,
            last_samples: FRAME,
        })
    }

    /// Turns a frame from the jitter buffer into PCM and returns how many samples were
    /// written.
    ///
    /// `out` should hold [`MAX_PACKET_SAMPLES`]: a packet can carry up to 120 ms. For
    /// lost frames the codec's own packet loss concealment is run, or — when the next
    /// packet has already arrived — the copy of the lost one it carries (in-band FEC).
    /// Dropping silence into the gap would produce an audible click.
    pub fn decode(&mut self, frame: &Frame, out: &mut [f32]) -> Result<usize> {
        let gap = self.last_samples.min(out.len());
        match frame {
            Frame::Packet(payload) => {
                let written = self
                    .inner
                    .decode_float(payload, out, false)
                    .context("could not decode audio")?;
                if written > 0 {
                    self.last_samples = written.min(MAX_PACKET_SAMPLES);
                }
                Ok(written)
            }
            Frame::Recover(next) => self
                .inner
                .decode_float(next, &mut out[..gap], true)
                .context("could not recover a lost frame"),
            Frame::Lost => self
                .inner
                .decode_float(&[], &mut out[..gap], false)
                .context("could not conceal a lost frame"),
            Frame::Silence => {
                let n = FRAME.min(out.len());
                out[..n].fill(0.0);
                Ok(n)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(pcm: &[f32]) -> f32 {
        if pcm.is_empty() {
            return 0.0;
        }
        (pcm.iter().map(|s| s * s).sum::<f32>() / pcm.len() as f32).sqrt()
    }

    /// Konuşmaya benzeyen bir sinyal: 150 Hz temel frekans ve harmonikleri, hece
    /// temposunda genlik değişimiyle. Saf sinüs Opus'u CELT'e iter; bu SILK/hibrit
    /// yolunu da sınar.
    fn voice(start: usize, len: usize) -> Vec<f32> {
        (start..start + len)
            .map(|n| {
                let t = n as f32 / SAMPLE_RATE as f32;
                let envelope = 0.6 + 0.4 * (std::f32::consts::TAU * 4.0 * t).sin();
                let mut s = 0.0;
                for (k, a) in [(1.0, 0.5), (2.0, 0.25), (3.0, 0.15), (5.0, 0.08)] {
                    s += a * (std::f32::consts::TAU * 150.0 * k * t).sin();
                }
                0.5 * envelope * s
            })
            .collect()
    }

    /// `frames` tane 10 ms'lik çerçeveyi kodlar ve çıkan paketleri döndürür.
    fn encode_frames(encoder: &mut Encoder, frames: usize) -> Vec<Vec<u8>> {
        let mut packets = Vec::new();
        for i in 0..frames {
            let pcm = voice(i * FRAME, FRAME);
            if let Some(packet) = encoder.push(&pcm).unwrap() {
                packets.push(packet.to_vec());
            }
        }
        packets
    }

    /// Encoded audio must come back recognizable after decoding.
    /// (Opus is lossy, so this compares energy rather than sample-for-sample equality.)
    #[test]
    fn speech_survives_a_round_trip_in_every_profile() {
        for profile in Profile::ALL {
            let mut encoder = Encoder::new(profile).unwrap();
            let mut decoder = Decoder::new().unwrap();
            let mut output = vec![0.0; MAX_PACKET_SAMPLES];
            // 400 ms: zarfın (4 Hz) bir buçuk turu, ilk 100 ms ısınma sayılmaz.
            let frames = 40;
            let warmup = 10 * FRAME;
            let packets = encode_frames(&mut encoder, frames);
            let mut decoded = Vec::new();
            for packet in &packets {
                let written = decoder
                    .decode(&Frame::Packet(packet.clone()), &mut output)
                    .unwrap();
                assert_eq!(written, profile.packet_samples(), "{profile}");
                decoded.extend_from_slice(&output[..written]);
            }

            let input_rms = rms(&voice(warmup, frames * FRAME - warmup));
            let output_rms = rms(&decoded[warmup..]);
            assert!(
                (output_rms - input_rms).abs() < input_rms * 0.5,
                "{profile}: energy must be preserved: in {input_rms:.3}, out {output_rms:.3}"
            );
        }
    }

    #[test]
    fn safe_profile_packs_two_frames_into_one_packet() {
        let mut encoder = Encoder::new(Profile::Safe).unwrap();
        let pcm = voice(0, FRAME);
        assert!(
            encoder.push(&pcm).unwrap().is_none(),
            "ilk 10 ms bekletilir"
        );
        assert!(
            encoder.push(&pcm).unwrap().is_some(),
            "ikinci 10 ms paketi tamamlar"
        );
        assert_eq!(encode_frames(&mut encoder, 10).len(), 5);
    }

    #[test]
    fn a_discarded_partial_does_not_leak_into_the_next_packet() {
        let mut encoder = Encoder::new(Profile::Safe).unwrap();
        assert!(encoder.push(&voice(0, FRAME)).unwrap().is_none());
        encoder.discard_partial();
        assert!(
            encoder.push(&voice(0, FRAME)).unwrap().is_none(),
            "yarım paket atıldı, sayım baştan başlamalı"
        );
    }

    #[test]
    fn switching_profiles_changes_the_packet_size() {
        let mut encoder = Encoder::new(Profile::Normal).unwrap();
        encoder.set_expected_loss(10).unwrap();
        assert_eq!(encode_frames(&mut encoder, 4).len(), 4);
        encoder.set_profile(Profile::Safe).unwrap();
        assert_eq!(encode_frames(&mut encoder, 4).len(), 2);
        assert_eq!(
            encoder.expected_loss(),
            10,
            "kayıp oranı profil değişiminde korunur"
        );
    }

    #[test]
    fn encoded_frames_are_small_enough_for_a_datagram() {
        for profile in Profile::ALL {
            let mut encoder = Encoder::new(profile).unwrap();
            for packet in encode_frames(&mut encoder, 20) {
                assert!(
                    packet.len() < 200,
                    "{profile}: a packet must fit comfortably in a datagram: {} bytes",
                    packet.len()
                );
            }
        }
    }

    #[test]
    fn expected_loss_is_clamped_and_applied() {
        let mut encoder = Encoder::new(Profile::Normal).unwrap();
        encoder.set_expected_loss(80).unwrap();
        assert_eq!(encoder.expected_loss(), MAX_EXPECTED_LOSS);
        assert_eq!(
            encoder.inner.get_packet_loss_perc().unwrap(),
            i32::from(MAX_EXPECTED_LOSS)
        );
        assert!(encoder.inner.get_inband_fec().unwrap());

        let ultra = Encoder::new(Profile::Ultra).unwrap();
        assert!(!ultra.profile().fec());
    }

    /// A lost frame must produce concealment, not silence.
    #[test]
    fn loss_is_concealed_rather_than_silenced() {
        let mut encoder = Encoder::new(Profile::Normal).unwrap();
        let mut decoder = Decoder::new().unwrap();
        let mut output = vec![0.0; MAX_PACKET_SAMPLES];
        for packet in encode_frames(&mut encoder, 10) {
            decoder.decode(&Frame::Packet(packet), &mut output).unwrap();
        }

        let written = decoder.decode(&Frame::Lost, &mut output).unwrap();
        assert_eq!(written, FRAME);
        let concealed = rms(&output[..written]);
        assert!(
            concealed > 0.01,
            "concealment must not produce silence, rms: {concealed}"
        );
    }

    /// Kayıp bildirildiğinde paketler bir önceki paketin yedeğini taşır ve çözücü bu
    /// yedekle kayıp paketi, salt gizlemeden (PLC) daha iyi kurar.
    #[test]
    fn fec_recovers_a_lost_packet_better_than_concealment() {
        let mut encoder = Encoder::new(Profile::Normal).unwrap();
        encoder.set_expected_loss(20).unwrap();
        let packets = encode_frames(&mut encoder, 30);
        let lost = 25;

        // Opus'un ilk paketleri ısınma; karşılaştırma için aynı noktaya kadar iki
        // çözücüyü aynı şekilde besle.
        let mut with_fec = Decoder::new().unwrap();
        let mut plc_only = Decoder::new().unwrap();
        let mut reference = Decoder::new().unwrap();
        let mut out = vec![0.0; MAX_PACKET_SAMPLES];
        for packet in &packets[..lost] {
            with_fec
                .decode(&Frame::Packet(packet.clone()), &mut out)
                .unwrap();
            plc_only
                .decode(&Frame::Packet(packet.clone()), &mut out)
                .unwrap();
            reference
                .decode(&Frame::Packet(packet.clone()), &mut out)
                .unwrap();
        }

        let mut truth = vec![0.0; MAX_PACKET_SAMPLES];
        let n = reference
            .decode(&Frame::Packet(packets[lost].clone()), &mut truth)
            .unwrap();
        let mut recovered = vec![0.0; MAX_PACKET_SAMPLES];
        with_fec
            .decode(&Frame::Recover(packets[lost + 1].clone()), &mut recovered)
            .unwrap();
        let mut concealed = vec![0.0; MAX_PACKET_SAMPLES];
        plc_only.decode(&Frame::Lost, &mut concealed).unwrap();

        let error = |pcm: &[f32]| {
            let diff: Vec<f32> = pcm[..n]
                .iter()
                .zip(&truth[..n])
                .map(|(a, b)| a - b)
                .collect();
            rms(&diff)
        };
        let (fec_error, plc_error) = (error(&recovered), error(&concealed));
        assert!(
            fec_error < plc_error,
            "FEC ({fec_error:.4}) gizlemeden ({plc_error:.4}) daha yakın olmalı"
        );
    }

    #[test]
    fn silence_frames_produce_actual_silence() {
        let mut decoder = Decoder::new().unwrap();
        let mut output = vec![0.7; FRAME];
        let written = decoder.decode(&Frame::Silence, &mut output).unwrap();
        assert_eq!(written, FRAME);
        assert!(
            output.iter().all(|s| *s == 0.0),
            "no previous content may remain"
        );
    }

    #[test]
    fn profile_names_round_trip() {
        for profile in Profile::ALL {
            assert_eq!(profile.name().parse::<Profile>().unwrap(), profile);
        }
        assert_eq!("Güvenli".parse::<Profile>().unwrap(), Profile::Safe);
        assert!("hızlı".parse::<Profile>().is_err());
        for profile in Profile::ALL {
            assert_eq!(Profile::from_bits(profile.bits()), profile);
        }
    }

    /// MIMARI.md §9 libopus 1.6.1'i sabitler; opusic-sys yükseltilirse bu test haber verir.
    #[test]
    fn libopus_is_pinned() {
        assert!(
            opus::version().contains("1.6.1"),
            "beklenmeyen libopus sürümü: {}",
            opus::version()
        );
    }
}
