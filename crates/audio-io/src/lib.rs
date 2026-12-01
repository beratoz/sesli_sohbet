//! Ses donanımı: mikrofon ve hoparlörü açma, cihaz hızından 48 kHz'e dönüştürme.
//!
//! Şimdilik cpal (WASAPI paylaşımlı mod). Faz 3'te IAudioClient3 yolu eklenecek
//! (MIMARI.md §9).

pub mod device;
pub mod resample;
pub mod timer;
