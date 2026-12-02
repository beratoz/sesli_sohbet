//! Networking layer: the control plane lives here; the iroh endpoint and the voice
//! mesh come from the `net` crate.

pub mod control;
pub use ::net::{endpoint, nat, voice};

use tokio::sync::mpsc;

use crate::proto::{ChannelId, ChatLine, PeerId, PeerInfo, RoomSnapshot};

/// User actions coming from the interface.
///
/// The host and the joiner send the same commands; the only difference is which
/// constructor built the `Session`. The interface never has to know who is hosting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    SwitchChannel(Option<ChannelId>),
    /// The channel travels explicitly: the user can switch channels while typing, and
    /// the message must land in the channel it was written in.
    Chat {
        channel: ChannelId,
        text: String,
    },
    SetMuted(bool),
    SetDeafened(bool),
    SetAfk(bool),
    Quit,
    /// Kendi koordinatörlük puanımızı bildir (en iyi host seçimi için).
    Score(crate::room::succession::HostScore),
    /// Yalnızca koordinatör için: odayı bu üyeye devret ve katılan olarak sür.
    HandOver(PeerId),
}

/// Events going out to the interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Welcome {
        me: PeerId,
        room: RoomSnapshot,
    },
    Roster(Vec<PeerInfo>),
    Chat(ChatLine),
    Notice(String),
    /// The session is over — the coordinator shut down, the link dropped, or we were
    /// rejected.
    Disconnected(String),
    /// İç olay (arayüzler yok sayabilir): oturumun koordinatörü, dönemi ve odanın kimlik
    /// anahtarı. `Welcome`'ın hemen ardından gelir; host göçü için gerekir.
    Session {
        coordinator: PeerId,
        epoch: u64,
        room_key: [u8; 32],
    },
    /// İç olay: koordinatör hayatta.
    Heartbeat {
        epoch: u64,
    },
    /// İç olay: koordinatör ayrılıyor; `successor` yeni koordinatör.
    Handover {
        successor: PeerId,
        epoch: u64,
    },
}

/// Where the interface holds on to the control plane.
pub struct Session {
    pub me: PeerId,
    /// The invite code — our own when hosting, the room we joined otherwise.
    pub invite_code: String,
    /// The passphrase that goes with the invite, when it takes one; F1 brings it back.
    pub passphrase: Option<String>,
    pub commands: mpsc::Sender<Command>,
    pub events: mpsc::Receiver<Event>,
}

/// The clock the coordinator uses to order chat.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
