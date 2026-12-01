//! Ses düzleminin ortak sözleşmesi: örnekleme hızı, çerçeve boyu ve ses crate'leri
//! (`jitter`, `codec`, `audio-io`, `audio-dsp`, `net`) arasında dolaşan tipler.
//!
//! Burada yalnızca veri tanımları var, G/Ç yok (MIMARI.md §12). Her ses crate'i bu
//! sabitlere bakar; böylece çerçeve boyu tek yerden değişir.

use std::time::Duration;

use crate::PeerId;

/// Opus's native rate; the whole chain is built on it.
pub const SAMPLE_RATE: u32 = 48_000;
/// Ses hattının saati: 10 ms (MIMARI.md §9.3). Yakalama, DSP, miksaj ve çalma hep bu
/// boyda çerçevelerle çalışır. 20 ms'lik "Güvenli" profilde kodlayıcı iki çerçeveyi
/// birleştirip tek paket yapar; çözücü tarafı da her boydaki paketi kabul eder.
pub const FRAME: usize = 480;
/// Frame duration.
pub const FRAME_DURATION: Duration = Duration::from_millis(10);
/// Bir Opus paketinin taşıyabileceği en uzun ses: 120 ms. Çözücü tamponları bu
/// boyda tutulur; böylece karşı taraf hangi çerçeve boyunu seçerse seçsin sığar.
pub const MAX_PACKET_SAMPLES: usize = SAMPLE_RATE as usize * 120 / 1000;

/// A frame coming out of the jitter buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    /// An Opus packet to play.
    Packet(Vec<u8>),
    /// Bu paket kayboldu ama bir sonraki elimizde: onun içindeki FEC kopyasıyla
    /// (in-band FEC) kayıp paket yeniden kurulur. Taşınan, **sonraki** paketin
    /// kendisidir; sonraki paket ayrıca kendi sırasında `Packet` olarak gelir.
    Recover(Vec<u8>),
    /// The packet was lost and nothing follows it yet; the codec should conceal it.
    Lost,
    /// The other side is not talking.
    Silence,
}

/// A voice frame arriving from the network.
#[derive(Debug, Clone)]
pub struct Incoming {
    pub from: PeerId,
    pub seq: u32,
    pub payload: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_matches_its_duration() {
        let samples = SAMPLE_RATE as u128 * FRAME_DURATION.as_millis() / 1000;
        assert_eq!(samples as usize, FRAME);
    }

    #[test]
    fn largest_packet_is_120_ms() {
        assert_eq!(MAX_PACKET_SAMPLES, 5760);
    }
}
