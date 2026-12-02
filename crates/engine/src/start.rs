//! Oda açma ve odaya katılma: arayüzlerin (pencere uygulaması, ileride CLI) ortak kapısı.
//!
//! Burada ekrana bir şey yazılmaz ve kullanıcıya soru sorulmaz. Arayüz ne göstereceğine
//! kendisi karar verir; bu modül yalnızca bağlantıyı kurar ve sonucu döndürür.
//!
//! Borç: CLI hâlâ kendi kopyasını kullanıyor (`crates/cli/src/main.rs` host/join), çünkü
//! adımların arasına terminal çıktısı serpiştirilmiş. CLI de bu modüle taşınmalı.

use anyhow::{Context, Result, bail};
use tokio::sync::mpsc;

use crate::audio::{self, Profile, VoiceIo};
use crate::auth::{Admission, Key, RoomSecret};
use crate::invite::{self, Target};
use crate::net::Session;
use crate::net::control::{Client, Coordinator};
use crate::net::endpoint::{self, RelayList};
use crate::net::voice::VoiceMesh;
use crate::passphrase;
use crate::proto::PeerId;
use crate::room::Room;
use crate::session::{self, Access, RoomBinder};
use std::sync::Arc;

/// Adı verilmeyen odaların adı. tincan ile aynı: iki istemci aynı odada buluşabilsin.
pub const UNNAMED_ROOM: &str = "tincan";
/// Yeni bir odanın kanalları.
pub const DEFAULT_CHANNELS: [&str; 3] = ["genel", "oyun", "müzik"];

/// Ses ayarları: oturum başlarken uygulanır, sonra `Voice::io` üzerinden değiştirilebilir.
#[derive(Debug, Clone)]
pub struct VoiceOptions {
    pub profile: Profile,
    pub echo_cancel: bool,
    pub agc: bool,
    pub devices: audio::device::DeviceChoice,
}

impl Default for VoiceOptions {
    fn default() -> Self {
        Self {
            profile: Profile::default(),
            echo_cancel: false,
            agc: true,
            devices: audio::device::DeviceChoice::default(),
        }
    }
}

/// Açık ses donanımı ve ses mesh'i.
pub struct Voice {
    pub mesh: VoiceMesh,
    /// Ses hattının ayar ve gösterge uçları. `outgoing` mesh'e verilmiştir; buradaki
    /// boş bir alıcıdır.
    pub io: VoiceIo,
}

/// Bir oturumun başlangıcı.
pub struct Started {
    pub session: Session,
    /// Ses açılamadıysa `None`; oturum yalnızca yazışmayla sürer.
    pub voice: Option<Voice>,
    /// Ses neden açılamadı (gösterilmek üzere).
    pub voice_error: Option<String>,
    /// Kişisel uç noktamız (ağ durumu ölçümü gibi işler için).
    pub endpoint: iroh::Endpoint,
}

/// Mikrofonu ve hoparlörü açar, ses mesh'ini kurar ve ayarları uygular.
pub fn start_voice(endpoint: &iroh::Endpoint, me: PeerId, options: &VoiceOptions) -> Result<Voice> {
    use std::sync::atomic::Ordering::Relaxed;

    let mut io = audio::start(me, &options.devices)?;
    io.profile.store(options.profile.bits(), Relaxed);
    io.echo_cancel.store(options.echo_cancel, Relaxed);
    io.agc.store(options.agc, Relaxed);
    let outgoing = std::mem::replace(&mut io.outgoing, mpsc::channel(1).1);
    let mesh = VoiceMesh::start(endpoint.clone(), me, io.incoming.clone(), outgoing);
    mesh.report_loss(io.expected_loss.clone());
    Ok(Voice { mesh, io })
}

fn voice_or_reason(
    endpoint: &iroh::Endpoint,
    me: PeerId,
    options: Option<&VoiceOptions>,
) -> (Option<Voice>, Option<String>) {
    match options {
        None => (None, None),
        Some(options) => match start_voice(endpoint, me, options) {
            Ok(voice) => (Some(voice), None),
            Err(err) => (None, Some(format!("{err:#}"))),
        },
    }
}

/// Bir oda açar.
///
/// `room_name` verilirse oda o adla açılır ve bir parola üretilir: ad ve parola birlikte
/// odanın adresidir (`session.invite_code` ad, `session.passphrase` parola olur).
/// Verilmezse oda yalnızca davet koduyla bulunur (`session.invite_code` 64 karakterlik
/// kod olur).
pub async fn host(
    room_name: Option<&str>,
    nickname: &str,
    voice: Option<&VoiceOptions>,
    relays: &RelayList,
) -> Result<Started> {
    let room_name = room_name.map(str::trim).filter(|n| !n.is_empty());
    if let Some(name) = room_name {
        invite::check_room_name(name, None)?;
    }
    let password = match room_name {
        Some(_) => passphrase::generate(),
        None => String::new(),
    };
    let secret = room_name
        .map(|name| RoomSecret::derive(name, &password))
        .transpose()?;
    let room = Room::new(
        room_name.unwrap_or(UNNAMED_ROOM),
        DEFAULT_CHANNELS.iter().map(|c| c.to_string()).collect(),
    )?;

    // İki uç nokta: oda kimliği (kontrol düzlemi; host göçünde halefe geçer) ve kişisel
    // kimlik (ses mesh'i ve oda listesindeki yerimiz). Böylece odayı açan da diğerleri
    // gibidir: koordinatörlüğü devredince aynı kişisel kimlikle katılan olarak sürer.
    let (room_endpoint, endpoint) = tokio::try_join!(
        endpoint::bind_with_relays(secret.as_ref().map(RoomSecret::identity), relays),
        endpoint::bind_with_relays(None, relays),
    )
    .context("ağa bağlanılamadı")?;
    let room_id = endpoint::to_peer_id(room_endpoint.id());
    let me = endpoint::to_peer_id(endpoint.id());
    let admission = match &secret {
        Some(secret) => Admission::room(secret, &password)?,
        None => Admission::invite(&password, &room_id)?,
    };
    let (voice, voice_error) = voice_or_reason(&endpoint, me, voice);
    if let Some(voice) = voice.as_ref() {
        crate::net::voice::spawn_accept(endpoint.clone(), voice.mesh.clone());
    }

    let mut room = room;
    room.join(me, nickname).context("takma ad geçersiz")?;
    let mut session = Coordinator::resume(room_endpoint, room, admission, me).await?;
    if let Some(name) = room_name {
        session.invite_code = name.to_string();
    }
    session.passphrase = (!password.is_empty()).then_some(password.clone());

    let access = match room_name {
        Some(name) => Access::Named {
            name: name.to_string(),
            passphrase: password,
        },
        None => Access::Invite {
            passphrase: password,
        },
    };
    let options = session::Options::new(
        endpoint.clone(),
        nickname,
        access,
        voice.as_ref().map(|v| v.mesh.clone()),
        relay_binder(relays),
    );
    Ok(Started {
        session: session::supervise(session, options),
        voice,
        voice_error,
        endpoint,
    })
}

/// Bir odaya katılır: `target` bir davet kodu, bir oda adı ya da `oda@relay` olabilir.
/// Adla bulunan odalar parola ister.
pub async fn join(
    target: &str,
    passphrase: Option<String>,
    nickname: &str,
    voice: Option<&VoiceOptions>,
    relays: &RelayList,
) -> Result<Started> {
    let parsed = invite::parse_target(target)?;
    let passphrase = passphrase
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty());

    let endpoint = match &parsed {
        Target::RelayRoom { relay, .. } => endpoint::bind_on_relay(None, relay).await,
        _ => endpoint::bind_with_relays(None, relays).await,
    }
    .context("ağa bağlanılamadı")?;

    let (coordinator, key, passphrase) = match &parsed {
        Target::Code(code) => {
            let coordinator = PeerId(*code);
            let password = passphrase.unwrap_or_default();
            let key = Key::for_invite(&password, &coordinator)?;
            (coordinator, key, password)
        }
        Target::Room(name) => named_room(name, passphrase)?,
        Target::RelayRoom { room, .. } => {
            named_room(room.as_deref().unwrap_or(UNNAMED_ROOM), passphrase)?
        }
    };

    let me = endpoint::to_peer_id(endpoint.id());
    let (voice, voice_error) = voice_or_reason(&endpoint, me, voice);
    let target_id = endpoint::to_endpoint_id(&coordinator)?;
    let mut session = Client::connect(
        endpoint.clone(),
        target_id,
        &key,
        nickname,
        voice.as_ref().map(|v| v.mesh.clone()),
    )
    .await?;
    session.invite_code = invite::invite_for(&parsed);
    session.passphrase = (!passphrase.is_empty()).then_some(passphrase.clone());

    // Host göçü: koordinatör ayrılırsa gözetmen halefe geçer.
    let (access, binder) = match &parsed {
        Target::Code(_) => (Access::Invite { passphrase }, relay_binder(relays)),
        Target::Room(name) => (
            Access::Named {
                name: name.clone(),
                passphrase,
            },
            relay_binder(relays),
        ),
        Target::RelayRoom { room, relay } => (
            Access::Named {
                name: room.clone().unwrap_or_else(|| UNNAMED_ROOM.to_string()),
                passphrase,
            },
            own_relay_binder(relay.clone()),
        ),
    };
    let options = session::Options::new(
        endpoint.clone(),
        nickname,
        access,
        voice.as_ref().map(|v| v.mesh.clone()),
        binder,
    );
    Ok(Started {
        session: session::supervise(session, options),
        voice,
        voice_error,
        endpoint,
    })
}

/// Halef, odanın kimliğini aynı relay listesiyle üstlenir.
fn relay_binder(relays: &RelayList) -> RoomBinder {
    let relays = relays.clone();
    Arc::new(move |secret| {
        let relays = relays.clone();
        Box::pin(async move { endpoint::bind_with_relays(Some(secret), &relays).await })
    })
}

/// Kendi relay'inde açılmış bir oda: halef de aynı relay'de açar.
fn own_relay_binder(relay: iroh::RelayUrl) -> RoomBinder {
    Arc::new(move |secret| {
        let relay = relay.clone();
        Box::pin(async move { endpoint::bind_on_relay(Some(secret), &relay).await })
    })
}

fn named_room(name: &str, passphrase: Option<String>) -> Result<(PeerId, Key, String)> {
    let Some(passphrase) = passphrase else {
        bail!("adla bulunan bir odaya katılmak için parolası gerekir");
    };
    let secret = RoomSecret::derive(name, &passphrase)?;
    Ok((secret.coordinator(), secret.key().clone(), passphrase))
}
