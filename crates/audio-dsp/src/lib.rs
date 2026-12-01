//! Mikrofon sinyal işleme: gürültü bastırma (RNNoise), WebRTC işleme ve ses etkinliği
//! algılama (VAD).
//!
//! WebRTC işleme (HPF, AGC2, AEC3) `apm` modülünde, sonora ile (MIMARI.md §9.6).

pub mod apm;
pub mod denoise;
pub mod vad;
