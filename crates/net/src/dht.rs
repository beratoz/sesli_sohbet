//! İkinci keşif katmanı: BitTorrent Mainline DHT (MIMARI.md §8, Faz 2).
//!
//! Odalar normalde n0'ın pkarr hizmetiyle bulunur (`dns.iroh.link`). O hizmete
//! ulaşılamazsa (kesinti, engelleme) davet kodu ve oda adı yine çalışsın diye uç nokta
//! adres kaydını **aynı biçimde** (imzalı pkarr paketi) milyonlarca düğümlü BitTorrent
//! DHT'sine de yazar ve oradan da arar. Merkezi bir sunucuya bağlı değildir.
//!
//! Kayıt anahtarın sahibince imzalanır; DHT düğümleri onu değiştiremez, yalnızca
//! saklar. Kayıtta relay adresi ve doğrudan adresler bulunur (n0'ın kaydıyla aynı).

use std::sync::OnceLock;
use std::time::Duration;

use iroh::address_lookup::{self, AddressLookup, EndpointInfo, Item};
use iroh::{Endpoint, EndpointId};
use n0_future::boxed::BoxStream;
use n0_future::{StreamExt, stream};
use tracing::debug;

/// Kaydın ömrü (DNS TTL, saniye).
const RECORD_TTL: u32 = 30;
/// Kaydın DHT'de tazelenme aralığı. DHT düğümleri kayıtları birkaç saat saklar.
const REPUBLISH: Duration = Duration::from_secs(10 * 60);
/// Yazım başarısız olduysa yeniden deneme aralığı.
const RETRY: Duration = Duration::from_secs(30);
/// İlk yayımdan önce uç noktanın adreslerini öğrenmesi için bekleme.
const FIRST_PUBLISH_DELAY: Duration = Duration::from_secs(3);

/// Süreç başına tek bir DHT düğümü: bütün uç noktalar onu paylaşır.
fn client() -> Option<pkarr::Client> {
    static CLIENT: OnceLock<Option<pkarr::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| match pkarr::Client::builder().no_relays().build() {
            Ok(client) => Some(client),
            Err(err) => {
                debug!("DHT istemcisi başlatılamadı: {err}");
                None
            }
        })
        .clone()
}

/// iroh'un imzalı adres kaydını pkarr kütüphanesinin tipine çevirir (aynı tel biçimi:
/// anahtar, imza, zaman damgası, DNS paketi).
fn to_pkarr(packet: &iroh_dns::pkarr::SignedPacket) -> Option<pkarr::SignedPacket> {
    let bytes = packet.as_bytes();
    let key = pkarr::PublicKey::try_from(&bytes[..32]).ok()?;
    pkarr::SignedPacket::from_relay_payload(&key, &bytes::Bytes::copy_from_slice(&bytes[32..])).ok()
}

/// Ters yön: DHT'den gelen paketi iroh'un tipine çevirir (imza yeniden doğrulanır).
fn from_pkarr(packet: &pkarr::SignedPacket) -> Option<iroh_dns::pkarr::SignedPacket> {
    iroh_dns::pkarr::SignedPacket::from_bytes(packet.as_bytes()).ok()
}

/// Uç noktanın adres kaydını DHT'ye yazar ve uç nokta kapanana kadar tazeler.
pub fn spawn_publisher(endpoint: Endpoint) {
    let Some(client) = client() else {
        return;
    };
    tokio::spawn(async move {
        tokio::time::sleep(FIRST_PUBLISH_DELAY).await;
        while !endpoint.is_closed() {
            let addr = endpoint.addr();
            let mut info =
                EndpointInfo::new(endpoint.id()).with_ip_addrs(addr.ip_addrs().copied().collect());
            if let Some(relay) = addr.relay_urls().next() {
                info = info.with_relay_url(relay.clone());
            }
            let next = match info
                .to_pkarr_signed_packet(endpoint.secret_key(), RECORD_TTL)
                .ok()
                .as_ref()
                .and_then(to_pkarr)
            {
                Some(packet) => match client.publish(&packet).await {
                    Ok(_) => {
                        debug!("adres kaydı DHT'ye yazıldı");
                        REPUBLISH
                    }
                    Err(err) => {
                        // Örneğin aynı adla az önce kapanan odanın boş kaydı hâlâ
                        // yazılıyorsa: on dakika beklemeden yeniden dene.
                        debug!("adres kaydı DHT'ye yazılamadı: {err}");
                        RETRY
                    }
                },
                None => {
                    debug!("adres kaydı imzalanamadı");
                    REPUBLISH
                }
            };
            tokio::time::sleep(next).await;
        }
    });
}

/// Boş kaydı DHT'ye yazmak için en fazla bu kadar uğraşılır.
const RETRACT_TIMEOUT: Duration = Duration::from_secs(20);
/// Aynı anahtarın önceki yazımı hâlâ sürüyorsa yeniden deneme aralığı.
const CONFLICT_RETRY: Duration = Duration::from_millis(500);

/// Oda kapanırken DHT'deki adres kaydını boş bir kayıtla değiştirir.
///
/// Yapılmazsa DHT eski adresi saatlerce dağıtır: odayı sonradan arayan kişi kimsenin
/// yanıt vermediği adrese gönderilir ve "oda kapalı" haberini ancak iroh'un 30 sn'lik
/// bağlantı zaman aşımından sonra alır. Boş kayıt daha yeni bir zaman damgası taşıdığı
/// için eskisinin yerine geçer. Aynı adla yeniden açılan bir oda da yeni kaydıyla bunun
/// yerine geçer. Kayıt yalnızca halefi olmayan, gerçekten kapanan odalar için geri
/// alınır.
///
/// Yazma arka planda yapılır. Bir DHT yazımı birkaç saniye sürer ve odadan çıkmak bunu
/// beklememeli. Eski kaydın yazımı o an hâlâ sürüyorsa (oda açıldıktan hemen sonra ya
/// da kayıt tazelenirken kapandıysa) DHT düğümü yenisini çakışma diye reddeder; o yazım
/// bitene kadar yeniden denenir.
pub fn spawn_retract(secret: &iroh::SecretKey) {
    let Some(client) = client() else {
        return;
    };
    let Some(packet) = EndpointInfo::new(secret.public())
        .to_pkarr_signed_packet(secret, RECORD_TTL)
        .ok()
        .as_ref()
        .and_then(to_pkarr)
    else {
        debug!("boş adres kaydı imzalanamadı");
        return;
    };
    tokio::spawn(async move {
        let attempts = async {
            loop {
                match client.publish(&packet).await {
                    Ok(_) => break debug!("adres kaydı DHT'den geri alındı"),
                    Err(pkarr::errors::PublishError::NotMostRecent) => {
                        tokio::time::sleep(CONFLICT_RETRY).await;
                    }
                    Err(err) => break debug!("adres kaydı DHT'den geri alınamadı: {err}"),
                }
            }
        };
        if tokio::time::timeout(RETRACT_TIMEOUT, attempts)
            .await
            .is_err()
        {
            debug!("DHT'deki adres kaydını geri almaktan vazgeçildi");
        }
    });
}

/// DHT'den adres arayan keşif katmanı (n0'ın hizmetinin yanına eklenir).
#[derive(Debug, Clone, Default)]
pub struct DhtLookup;

impl AddressLookup for DhtLookup {
    fn resolve(&self, id: EndpointId) -> Option<BoxStream<Result<Item, address_lookup::Error>>> {
        let client = client()?;
        let key = pkarr::PublicKey::try_from(id.as_bytes()).ok()?;
        let found = async move {
            let packet = client
                .resolve(&key, pkarr::ResolvePolicy::CacheFirst)
                .await
                .ok()?;
            let packet = from_pkarr(&packet)?;
            let info = EndpointInfo::from_pkarr_signed_packet(&packet).ok()?;
            Some(Ok(Item::new(info, "mainline-dht", None)))
        };
        Some(stream::once_future(found).filter_map(|item| item).boxed())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::SecretKey;

    /// iroh'un kaydı pkarr'a ve geri, bozulmadan ve imzası geçerli olarak çevrilir.
    #[test]
    fn records_survive_the_trip_through_pkarr() {
        let secret = SecretKey::generate();
        let info = EndpointInfo::new(secret.public())
            .with_ip_addrs(vec!["192.0.2.7:4433".parse().unwrap()])
            .with_relay_url("https://relay.ornek.com".parse().unwrap());
        let packet = info.to_pkarr_signed_packet(&secret, RECORD_TTL).unwrap();

        let ours = to_pkarr(&packet).expect("pkarr'a çevrilmeli");
        assert_eq!(ours.public_key().as_bytes(), secret.public().as_bytes());
        let back = from_pkarr(&ours).expect("geri çevrilmeli");
        let restored = EndpointInfo::from_pkarr_signed_packet(&back).unwrap();
        let set = |i: &EndpointInfo| {
            let mut v: Vec<String> = i.addrs().map(|a| format!("{a:?}")).collect();
            v.sort();
            v
        };
        assert_eq!(restored.endpoint_id, info.endpoint_id);
        assert_eq!(set(&restored), set(&info));
    }

    /// Kurcalanmış bir paket kabul edilmez (imza doğrulanır).
    #[test]
    fn a_tampered_record_is_rejected() {
        let secret = SecretKey::generate();
        let info = EndpointInfo::new(secret.public())
            .with_ip_addrs(vec!["192.0.2.7:4433".parse().unwrap()]);
        let packet = info.to_pkarr_signed_packet(&secret, RECORD_TTL).unwrap();
        let mut bytes = packet.as_bytes().to_vec();
        let last = bytes.len() - 1;
        bytes[last] ^= 0x01;
        assert!(iroh_dns::pkarr::SignedPacket::from_bytes(&bytes).is_err());
    }

    /// Gerçek DHT: bir uç nokta kaydını yalnızca DHT'ye yazar, başka bir istemci
    /// yalnızca DHT'den bulur. `cargo test -p net dht_round_trip -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "ağ (BitTorrent DHT) gerektirir"]
    async fn dht_round_trip() {
        let endpoint = crate::endpoint::bind(None).await.unwrap();
        spawn_publisher(endpoint.clone());
        let id = endpoint.id();
        let started = std::time::Instant::now();
        let mut found = None;
        while started.elapsed() < Duration::from_secs(60) {
            tokio::time::sleep(Duration::from_secs(5)).await;
            if let Some(mut items) = DhtLookup.resolve(id)
                && let Some(Ok(item)) = items.next().await
            {
                found = Some(item);
                break;
            }
        }
        let item = found.expect("kayıt DHT'de bulunmalı");
        eprintln!(
            "DHT'de bulundu ({:.1} sn): relay={:?}",
            started.elapsed().as_secs_f32(),
            item.endpoint_info().relay_urls().next()
        );
        endpoint.close().await;
    }
}
