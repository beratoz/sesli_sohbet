//! Host göçü uçtan uca (MIMARI.md §7.3): koordinatör ayrılınca oda kapanmaz; katılım
//! sırasındaki ilk kişi devralır, diğerleri ona yeniden bağlanır, yeni gelenler aynı
//! davet koduyla odayı bulur.
//!
//! İnternet yok: uç noktalar ortak bir test adres defterinden (gerçekte pkarr/DNS)
//! birbirini bulur. Yeni koordinatör oda kimliğini üstlenince defterdeki kaydı onu
//! gösterir.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Result, bail};
use engine::auth::{Admission, Key};
use engine::net::control::{Client, Coordinator};
use engine::net::endpoint::{offline_builder, to_peer_id};
use engine::net::{Command, Event, Session};
use engine::proto::{ChannelId, PeerId, PeerInfo};
use engine::room::Room;
use engine::session::{self, Access, Options, RoomBinder};
use iroh::address_lookup::{self, AddressLookup, EndpointInfo, Item};
use iroh::{Endpoint, EndpointId};
use n0_future::boxed::BoxStream;
use n0_future::{StreamExt, stream};

const PATIENCE: Duration = Duration::from_secs(25);

/// Ortak adres defteri (üretimde pkarr'ın yaptığı iş).
#[derive(Debug, Clone, Default)]
struct Directory(Arc<Mutex<HashMap<EndpointId, Vec<std::net::SocketAddr>>>>);

impl Directory {
    fn publish(&self, endpoint: &Endpoint) {
        let addrs: Vec<_> = endpoint.addr().ip_addrs().copied().collect();
        self.0.lock().unwrap().insert(endpoint.id(), addrs);
    }
}

impl AddressLookup for Directory {
    fn resolve(&self, id: EndpointId) -> Option<BoxStream<Result<Item, address_lookup::Error>>> {
        let addrs = self.0.lock().unwrap().get(&id).cloned()?;
        let info = EndpointInfo::new(id).with_ip_addrs(addrs);
        Some(stream::iter(Some(Ok(Item::new(info, "test-directory", None)))).boxed())
    }
}

async fn endpoint(dir: &Directory, identity: Option<iroh::SecretKey>) -> Result<Endpoint> {
    let endpoint = offline_builder(identity)
        .address_lookup(dir.clone())
        .bind()
        .await?;
    dir.publish(&endpoint);
    Ok(endpoint)
}

fn binder(dir: &Directory) -> RoomBinder {
    let dir = dir.clone();
    Arc::new(move |secret| {
        let dir = dir.clone();
        Box::pin(async move { endpoint(&dir, Some(secret)).await })
    })
}

fn options(dir: &Directory, personal: &Endpoint, name: &str) -> Options {
    let mut options = Options::new(
        personal.clone(),
        name,
        Access::Invite {
            passphrase: String::new(),
        },
        None,
        binder(dir),
    );
    options.reconnect_patience = Duration::from_secs(20);
    options.indirect_probe = Duration::from_secs(2);
    options
}

struct Member {
    me: PeerId,
    session: Session,
    roster: Vec<PeerInfo>,
    notices: Vec<String>,
    chat: Vec<String>,
}

impl Member {
    fn new(session: Session) -> Self {
        Self {
            me: session.me,
            session,
            roster: Vec::new(),
            notices: Vec::new(),
            chat: Vec::new(),
        }
    }

    /// Olayları `ok` sağlanana kadar okur ve görünümü günceller.
    async fn until(&mut self, what: &str, ok: impl Fn(&Member) -> bool) -> Result<()> {
        let deadline = tokio::time::Instant::now() + PATIENCE;
        loop {
            if ok(self) {
                return Ok(());
            }
            match tokio::time::timeout_at(deadline, self.session.events.recv()).await {
                Ok(Some(Event::Welcome { me, room })) => {
                    self.me = me;
                    self.roster = room.peers;
                    self.chat = room.recent_chat.into_iter().map(|l| l.text).collect();
                }
                Ok(Some(Event::Roster(peers))) => self.roster = peers,
                Ok(Some(Event::Notice(text))) => self.notices.push(text),
                Ok(Some(Event::Chat(line))) => self.chat.push(line.text),
                Ok(Some(Event::Disconnected(reason))) => {
                    bail!("{what}: bağlantı kapandı: {reason}")
                }
                Ok(Some(_)) => {}
                Ok(None) => bail!("{what}: olay kanalı kapandı"),
                Err(_) => bail!(
                    "{what}: zaman aşımı; liste {:?}, bildirimler {:?}",
                    self.roster
                        .iter()
                        .map(|p| p.name.clone())
                        .collect::<Vec<_>>(),
                    self.notices
                ),
            }
        }
    }

    fn names(&self) -> Vec<String> {
        self.roster.iter().map(|p| p.name.clone()).collect()
    }
}

/// Host (oda kimliği + kişisel uç nokta, uygulamadaki gibi) ve iki katılımcı, hepsi
/// gözetmen altında. Dönen ilk değer oda uç noktasıdır (davet kodu = onun kimliği).
async fn room_of_three(dir: &Directory) -> Result<(Endpoint, Member, Member, Member)> {
    let room_ep = endpoint(dir, None).await?;
    let room_id = to_peer_id(room_ep.id());
    let host_personal = endpoint(dir, None).await?;
    let host_me = to_peer_id(host_personal.id());
    let mut room = Room::new("akşam", vec!["genel".into(), "oyun".into()])?;
    room.join(host_me, "host")?;
    let inner = Coordinator::resume(
        room_ep.clone(),
        room,
        Admission::invite("", &room_id)?,
        host_me,
    )
    .await?;
    let host = Member::new(session::supervise(
        inner,
        options(dir, &host_personal, "host"),
    ));

    let mut guests = Vec::new();
    for name in ["ayse", "mehmet"] {
        let ep = endpoint(dir, None).await?;
        let inner = Client::connect(
            ep.clone(),
            room_ep.id(),
            &Key::for_invite("", &room_id)?,
            name,
            None,
        )
        .await?;
        guests.push(Member::new(session::supervise(
            inner,
            options(dir, &ep, name),
        )));
    }
    let mehmet = guests.pop().unwrap();
    let ayse = guests.pop().unwrap();
    Ok((room_ep, host, ayse, mehmet))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn when_the_host_leaves_the_next_in_line_takes_over() -> Result<()> {
    let dir = Directory::default();
    let (host_ep, mut host, mut ayse, mut mehmet) = room_of_three(&dir).await?;
    let room_id = host_ep.id();

    for member in [&mut host, &mut ayse, &mut mehmet] {
        member.until("üç kişi", |m| m.roster.len() == 3).await?;
    }
    assert_eq!(
        ayse.names(),
        vec!["host", "ayse", "mehmet"],
        "katılım sırası"
    );

    // Mehmet "oyun" kanalına geçer ve bir şey yazar: ikisi de devirden sağ çıkmalı.
    mehmet
        .session
        .commands
        .send(Command::SwitchChannel(Some(ChannelId(1))))
        .await?;
    mehmet
        .session
        .commands
        .send(Command::Chat {
            channel: ChannelId(1),
            text: "önce".into(),
        })
        .await?;
    ayse.until("sohbet", |m| m.chat.iter().any(|t| t == "önce"))
        .await?;

    // Host ayrılır.
    host.session.commands.send(Command::Quit).await?;

    ayse.until("ayşe devraldı", |m| {
        m.names() == ["ayse", "mehmet"]
            && m.notices
                .iter()
                .any(|n| n.contains("odayı artık sen yürütüyorsun"))
    })
    .await?;
    mehmet
        .until("mehmet yeniden bağlandı", |m| {
            m.names() == ["ayse", "mehmet"]
                && m.notices.iter().any(|n| n.contains("yeniden bağlanıldı"))
        })
        .await?;
    let mehmet_info = mehmet.roster.iter().find(|p| p.name == "mehmet").unwrap();
    assert_eq!(mehmet_info.channel, Some(ChannelId(1)), "kanal korundu");
    assert!(
        mehmet.chat.iter().any(|t| t == "önce"),
        "sohbet geçmişi korundu"
    );

    // Yeni gelen, aynı davet koduyla (oda kimliği) odayı bulur — artık Ayşe'de.
    let can_ep = endpoint(&dir, None).await?;
    let host_id = to_peer_id(room_id);
    let inner = Client::connect(
        can_ep.clone(),
        room_id,
        &Key::for_invite("", &host_id)?,
        "can",
        None,
    )
    .await?;
    let mut can = Member::new(inner);
    can.until("can katıldı", |m| m.roster.len() == 3).await?;
    assert_eq!(can.names(), vec!["ayse", "mehmet", "can"]);

    // Odayı artık Ayşe yürütüyor: onun komutları doğrudan uygulanır.
    ayse.session.commands.send(Command::SetMuted(true)).await?;
    mehmet
        .until("ayşenin susturması görünüyor", |m| {
            m.roster.iter().any(|p| p.name == "ayse" && p.muted)
        })
        .await?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn when_the_host_vanishes_without_a_word_the_room_survives() -> Result<()> {
    let dir = Directory::default();
    let (host_ep, host, mut ayse, mut mehmet) = room_of_three(&dir).await?;
    for member in [&mut ayse, &mut mehmet] {
        member.until("üç kişi", |m| m.roster.len() == 3).await?;
    }

    // Host'un bağlantısı aniden kesilir: devir mesajı yok.
    drop(host);
    host_ep.close().await;

    ayse.until("ayşe devraldı", |m| m.names() == ["ayse", "mehmet"])
        .await?;
    mehmet
        .until("mehmet yeni koordinatörde", |m| {
            m.names() == ["ayse", "mehmet"]
        })
        .await?;
    Ok(())
}

/// En iyi host / elle devir: koordinatör odayı başkasına verir ve kendisi aynı kişisel
/// kimlikle katılan olarak sürer (MIMARI.md §7.4).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_coordinator_can_hand_the_room_over_and_stay() -> Result<()> {
    let dir = Directory::default();
    let (_room_ep, mut host, mut ayse, mut mehmet) = room_of_three(&dir).await?;
    for member in [&mut host, &mut ayse, &mut mehmet] {
        member.until("üç kişi", |m| m.roster.len() == 3).await?;
    }
    let host_me = host.me;

    host.session
        .commands
        .send(Command::HandOver(ayse.me))
        .await?;

    ayse.until("ayşe devraldı", |m| {
        m.notices
            .iter()
            .any(|n| n.contains("odayı artık sen yürütüyorsun"))
            && m.roster.len() == 3
    })
    .await?;
    host.until("host katılan olarak sürüyor", |m| {
        m.notices.iter().any(|n| n.contains("yeniden bağlanıldı")) && m.roster.len() == 3
    })
    .await?;
    mehmet
        .until("mehmet yeni koordinatörde", |m| {
            m.notices.iter().any(|n| n.contains("yeniden bağlanıldı")) && m.roster.len() == 3
        })
        .await?;
    assert_eq!(host.me, host_me, "kişisel kimlik değişmedi");
    assert_eq!(ayse.names()[0], "ayse", "yeni koordinatör listenin başında");
    Ok(())
}
