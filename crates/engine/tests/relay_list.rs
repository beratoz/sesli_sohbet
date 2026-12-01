//! Relay listesiyle uçtan uca (gerçek ağ): ev sahibi yalnızca kendi relay'imizle oda
//! açar ve adresini n0'ın pkarr hizmetine yayımlar; katılan varsayılan n0 ayarlarıyla,
//! davet koduyla gelir ve ev sahibine onun relay'i üzerinden ulaşır.
//!
//! Çalışan bir relay ister. Yerelde denemek için:
//!
//! ```text
//! iroh-relay --dev                     # http://[::1]:3340
//! TEST_RELAY_URL="http://[::1]:3340" cargo test -p engine --test relay_list -- --ignored
//! ```

use std::time::Duration;

use anyhow::{Result, bail};
use engine::net::endpoint::RelayList;
use engine::net::{Event, Session};
use engine::start;

async fn wait_for_roster(session: &mut Session, count: usize) -> Result<()> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        match tokio::time::timeout_at(deadline, session.events.recv()).await {
            Ok(Some(Event::Roster(peers))) if peers.len() == count => return Ok(()),
            Ok(Some(Event::Disconnected(reason))) => bail!("bağlantı koptu: {reason}"),
            Ok(Some(_)) => {}
            Ok(None) => bail!("olay kanalı kapandı"),
            Err(_) => bail!("{count} kişilik liste beklenirken zaman aşımı"),
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "ağ ve çalışan bir relay ister (TEST_RELAY_URL)"]
async fn a_room_on_our_relay_is_joined_with_default_settings() -> Result<()> {
    let Ok(url) = std::env::var("TEST_RELAY_URL") else {
        eprintln!("TEST_RELAY_URL yok, atlanıyor");
        return Ok(());
    };
    let ours = RelayList::parse(&url, false)?;

    let mut host = start::host(None, "ayse", None, &ours).await?.session;
    let code = host.invite_code.clone();

    let guest = start::join(&code, None, "mehmet", None, &RelayList::default()).await?;
    assert_eq!(guest.session.invite_code, code);

    wait_for_roster(&mut host, 2).await
}
