//! Ağ taşıma katmanı: iroh uç noktası, eş kimlikleri ve ses mesh'i (datagramlar).
//!
//! Kontrol düzleminin oda mantığı burada değil: o `engine` içinde `room` ile bu
//! crate'i birleştirir (MIMARI.md §12).

pub mod dht;
pub mod endpoint;
pub mod nat;
pub mod voice;
