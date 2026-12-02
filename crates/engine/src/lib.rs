//! Ses ve ağ motoru (tincan v0.4.1'den fork, MIT; bkz. LICENSE-tincan-MIT).
//!
//! Mimarinin kalbi iki düzlemin ayrılmasıdır (MIMARI.md §5):
//!
//! * **Kontrol düzlemi** (yıldız): odayı açan koordinatördür; üye listesi, kanallar ve
//!   sohbet onun üzerinden akar. Küçük, güvenilir trafik.
//! * **Ses düzlemi** (mesh): aynı kanaldaki eşler birbirine doğrudan bağlanır ve Opus
//!   paketlerini güvenilmez datagramlarla gönderir. Ses koordinatörden geçmez.
//!
//! Parçalar ayrı crate'lerde (MIMARI.md §12): `proto`, `room`, `discovery`, `net`,
//! `jitter`, `mixer`, `codec`, `audio-dsp`, `audio-io`. Bu crate onları birleştirir ve
//! arayüzlerin tek kapısıdır; eski yollar (`engine::audio::codec`, `engine::auth` …)
//! yeniden dışa aktarımla korunur. Bu crate arayüzden bağımsızdır; terminal arayüzü
//! `cli` crate'indedir.

pub mod audio;
pub mod config;
pub mod net;
pub mod session;
pub mod start;

pub use discovery::{invite, passphrase};
pub use proto::{self, upgrade};
pub use room::{self, auth};
