//! Koordinatör üzerinden iletim (MIMARI.md §6): iki katılımcı birbirine doğrudan ses
//! bağlantısı kuramıyor (adreslerini bilmiyorlar), ama ikisi de koordinatöre bağlı. Ses
//! koordinatör üzerinden akmalı; başka kanaldaki birine ise asla gitmemeli.

use std::time::Duration;

use anyhow::{Result, bail};
use engine::audio::Incoming;
use engine::auth::{Admission, Key};
use engine::net::control::{Client, Coordinator};
use engine::net::endpoint::{bind_offline_with_lookup, to_peer_id};
use engine::net::voice::VoiceMesh;
use engine::net::{Command, Event, Session};
use engine::proto::{ChannelId, PeerId};
use engine::room::Room;
use iroh::Endpoint;
use iroh::address_lookup::MemoryLookup;
use tokio::sync::mpsc;

const PATIENCE: Duration = Duration::from_secs(15);

struct Guest {
    id: PeerId,
    session: Session,
    mesh: VoiceMesh,
    received: mpsc::Receiver<Incoming>,
    microphone: mpsc::Sender<Vec<u8>>,
    _endpoint: Endpoint,
    _lookup: MemoryLookup,
}

/// Koordinatöre bağlanan bir katılımcı. Yalnızca koordinatörün adresini bilir.
async fn guest(host: &Endpoint, name: &str) -> Result<Guest> {
    let (endpoint, lookup) = bind_offline_with_lookup().await?;
    lookup.add_endpoint_info(host.addr());
    let id = to_peer_id(endpoint.id());
    let (incoming_tx, received) = mpsc::channel(64);
    let (microphone, outgoing_rx) = mpsc::channel(64);
    let mesh = VoiceMesh::start(endpoint.clone(), id, incoming_tx, outgoing_rx);
    let host_id = to_peer_id(host.id());
    let key = Key::for_invite("", &host_id)?;
    let session = Client::connect(
        endpoint.clone(),
        host.addr(),
        &key,
        name,
        Some(mesh.clone()),
    )
    .await?;
    Ok(Guest {
        id,
        session,
        mesh,
        received,
        microphone,
        _endpoint: endpoint,
        _lookup: lookup,
    })
}

/// Oda listesi `want` sağlanana kadar olayları okur.
async fn wait_roster(
    session: &mut Session,
    want: impl Fn(&[engine::proto::PeerInfo]) -> bool,
) -> Result<()> {
    let deadline = tokio::time::Instant::now() + PATIENCE;
    loop {
        match tokio::time::timeout_at(deadline, session.events.recv()).await {
            Ok(Some(Event::Roster(peers))) if want(&peers) => return Ok(()),
            Ok(Some(Event::Disconnected(reason))) => bail!("bağlantı koptu: {reason}"),
            Ok(Some(_)) => {}
            Ok(None) => bail!("olay kanalı kapandı"),
            Err(_) => bail!("beklenen oda listesi gelmedi"),
        }
    }
}

/// Kayıp olağan: ses ulaşana kadar yeniden gönder.
async fn send_until_received(from: &Guest, to: &mut Guest, payload: &[u8]) -> Result<Incoming> {
    let deadline = tokio::time::Instant::now() + PATIENCE;
    loop {
        if tokio::time::Instant::now() > deadline {
            bail!("ses koordinatör üzerinden ulaşmadı");
        }
        from.microphone.send(payload.to_vec()).await?;
        match tokio::time::timeout(Duration::from_millis(200), to.received.recv()).await {
            Ok(Some(frame)) => return Ok(frame),
            Ok(None) => bail!("ses kanalı kapandı"),
            Err(_) => continue,
        }
    }
}

async fn host() -> Result<(Endpoint, Session)> {
    let (endpoint, _lookup) = bind_offline_with_lookup().await?;
    let me = to_peer_id(endpoint.id());
    let admission = Admission::invite("", &me)?;
    let room = Room::new("lobby", vec!["genel".into(), "oyun".into()])?;
    let session = Coordinator::spawn(endpoint.clone(), room, admission, "host", None).await?;
    Ok((endpoint, session))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn voice_flows_through_the_coordinator_when_peers_cannot_meet() -> Result<()> {
    let (host_ep, _host) = host().await?;
    let mut a = guest(&host_ep, "ayse").await?;
    let mut b = guest(&host_ep, "mehmet").await?;

    let general = ChannelId(0);
    a.session
        .commands
        .send(Command::SwitchChannel(Some(general)))
        .await?;
    b.session
        .commands
        .send(Command::SwitchChannel(Some(general)))
        .await?;
    let both_in = |peers: &[engine::proto::PeerInfo]| {
        peers
            .iter()
            .filter(|p| p.channel == Some(ChannelId(0)))
            .count()
            == 2
    };
    wait_roster(&mut a.session, both_in).await?;
    wait_roster(&mut b.session, both_in).await?;

    // Arayüzün yaptığı: kanaldaki herkesi mesh'e bildir. A ile B birbirinin adresini
    // bilmediği için doğrudan bağlantı kurulamaz.
    a.mesh.set_membership(Some(general), vec![a.id, b.id]).await;
    b.mesh.set_membership(Some(general), vec![a.id, b.id]).await;

    let frame = send_until_received(&a, &mut b, b"merhaba").await?;
    assert_eq!(frame.from, a.id, "kaynak doğru tanınmalı");
    assert_eq!(frame.payload, b"merhaba");
    assert!(
        a.mesh.link_status().await.via_hub >= 1,
        "A, B'ye koordinatör üzerinden gönderiyor"
    );

    let back = send_until_received(&b, &mut a, b"selam").await?;
    assert_eq!(back.from, b.id);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_coordinator_never_forwards_into_another_channel() -> Result<()> {
    let (host_ep, _host) = host().await?;
    let a = guest(&host_ep, "ayse").await?;
    let mut b = guest(&host_ep, "mehmet").await?;

    // A "genel"de, B "oyun"da.
    let mut a = a;
    a.session
        .commands
        .send(Command::SwitchChannel(Some(ChannelId(0))))
        .await?;
    b.session
        .commands
        .send(Command::SwitchChannel(Some(ChannelId(1))))
        .await?;
    let apart = |peers: &[engine::proto::PeerInfo]| {
        peers.iter().any(|p| p.channel == Some(ChannelId(0)))
            && peers.iter().any(|p| p.channel == Some(ChannelId(1)))
    };
    wait_roster(&mut a.session, apart).await?;

    // A, B'yi kendi kanalında sanacak şekilde yanlış bilgilendirilmiş olsa bile
    // koordinatör iletmemeli.
    a.mesh
        .set_membership(Some(ChannelId(0)), vec![a.id, b.id])
        .await;
    b.mesh
        .set_membership(Some(ChannelId(0)), vec![a.id, b.id])
        .await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    for _ in 0..20 {
        a.microphone.send(b"gizli".to_vec()).await?;
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let leaked = tokio::time::timeout(Duration::from_millis(500), b.received.recv()).await;
    assert!(leaked.is_err(), "başka kanala ses sızmamalı");
    Ok(())
}

/// Kalabalık kanal (7 kişi): konuşan sesini tek kopya olarak koordinatöre yollar,
/// koordinatör karıştırmadan diğer 6 kişiye dağıtır. Katılımcılar birbirinin adresini
/// bilmediği için ses yalnızca bu yoldan gelebilir.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_crowded_channel_is_fanned_out_by_the_coordinator() -> Result<()> {
    let (host_ep, _host) = host().await?;
    let mut guests = Vec::new();
    for n in 0..7 {
        guests.push(guest(&host_ep, &format!("kisi{n}")).await?);
    }
    let general = ChannelId(0);
    for g in &guests {
        g.session
            .commands
            .send(Command::SwitchChannel(Some(general)))
            .await?;
    }
    let all_in = |peers: &[engine::proto::PeerInfo]| {
        peers
            .iter()
            .filter(|p| p.channel == Some(ChannelId(0)))
            .count()
            == 7
    };
    for g in guests.iter_mut() {
        wait_roster(&mut g.session, all_in).await?;
    }
    let ids: Vec<PeerId> = guests.iter().map(|g| g.id).collect();
    for g in &guests {
        g.mesh.set_membership(Some(general), ids.clone()).await;
    }

    let (speaker, listeners) = guests.split_first_mut().unwrap();
    for listener in listeners.iter_mut() {
        let frame = send_until_received(speaker, listener, b"herkese").await?;
        assert_eq!(frame.from, speaker.id);
        assert_eq!(frame.payload, b"herkese");
    }
    Ok(())
}
