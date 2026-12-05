//! iroh endpoint setup and identity conversions.

use std::time::Duration;

use anyhow::{Context, Result};
use iroh::address_lookup::{
    self, AddressLookup, DEFAULT_PKARR_TTL, EndpointInfo, Item, MemoryLookup,
    N0_DNS_PKARR_RELAY_PROD, PkarrPublisher, PkarrRelayClient, PkarrResolver,
};
use iroh::endpoint::Builder;
use iroh::{Endpoint, EndpointId, RelayMap, RelayMode, RelayUrl, SecretKey, endpoint::presets};
use n0_future::boxed::BoxStream;
use n0_future::{StreamExt, stream};

use tracing::debug;

use proto::{self, PeerId};

/// The protocols an endpoint answers: today's control plane and voice, and the retired
/// control versions, which are only answered with an update notice.
fn alpns() -> Vec<Vec<u8>> {
    let mut alpns = vec![proto::ALPN.to_vec(), proto::VOICE_ALPN.to_vec()];
    alpns.extend(
        proto::RETIRED_CONTROL_ALPNS
            .iter()
            .map(|alpn| alpn.to_vec()),
    );
    alpns
}

/// Opens the endpoint for the control plane and waits until it is ready.
///
/// n0's public relays for hole punching, plus n0's pkarr service for publishing and
/// finding addresses, are what make the invite code sufficient on its own — no address
/// list needed.
///
/// This is `presets::N0` without its plain DNS lookup. That lookup goes through the
/// system's resolver, and public resolvers (1.1.1.1, 8.8.8.8) keep a record for its
/// whole 30 s TTL: after a host leaves and takes its record down, they go on handing
/// out the old address, and a joiner waits out iroh's 30 s connection timeout instead
/// of hearing in a second that the room is gone. Asking n0's pkarr service over HTTPS
/// gets the current record every time.
///
/// `identity` is `None` for a fresh key, which is what joiners and rooms reached by invite
/// code use. A room opened by name passes its derived key instead: the preset's pkarr
/// publisher then announces this endpoint's addresses under it, and a joiner who derives
/// the same key finds them through the same lookup an invite code goes through.
pub async fn bind(identity: Option<SecretKey>) -> Result<Endpoint> {
    let mut builder = Endpoint::builder(presets::Minimal)
        .address_lookup(PkarrPublisher::n0_dns())
        .address_lookup(PkarrResolver::n0_dns())
        // İkinci katman: n0'a ulaşılamazsa oda BitTorrent DHT'sinden de bulunur.
        .address_lookup(crate::dht::DhtLookup)
        .alpns(alpns())
        .relay_mode(RelayMode::Default);
    if let Some(identity) = identity {
        builder = builder.secret_key(identity);
    }
    let endpoint = builder
        .bind()
        .await
        .context("could not open the network interface")?;
    endpoint.online().await;
    mark_published(endpoint.id());
    crate::dht::spawn_publisher(endpoint.clone());
    Ok(endpoint)
}

/// Hangi relay'lerin kullanılacağı (MIMARI.md §6: kendi relay'imiz, yedek olarak n0).
///
/// iroh listedeki her relay'e gecikmeyi ölçer ve en yakınını "ev" relay'i seçer; adres
/// kaydı (pkarr) o relay'i duyurur. Bu yüzden listeye kendi relay'imizi eklemek, o daha
/// yakınsa (İstanbul) kendiliğinden tercih edilmesini, ulaşılamazsa n0'a düşülmesini
/// sağlar. Katılan tarafın listesinde ev sahibinin relay'i olmasa da bağlantı kurulur:
/// iroh, karşı tarafın duyurduğu relay'e gerektiğinde ayrıca bağlanır.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayList {
    /// Kendi (ya da bir arkadaşın) relay sunucuları.
    pub own: Vec<RelayUrl>,
    /// n0'ın genel relay'leri de listede olsun mu? Kapalıyken yalnızca `own` kullanılır.
    pub include_n0: bool,
}

impl Default for RelayList {
    fn default() -> Self {
        Self {
            own: Vec::new(),
            include_n0: true,
        }
    }
}

impl RelayList {
    /// Ayarlardaki metinden: virgül, boşluk ya da satır sonuyla ayrılmış adresler.
    /// `https://` yazılmamışsa eklenir.
    pub fn parse(text: &str, include_n0: bool) -> Result<Self> {
        let mut own = Vec::new();
        for item in text.split(|c: char| c == ',' || c.is_whitespace()) {
            let item = item.trim();
            if item.is_empty() {
                continue;
            }
            let url = if item.contains("://") {
                item.to_string()
            } else {
                format!("https://{item}")
            };
            let url: RelayUrl = url
                .parse()
                .with_context(|| format!("geçersiz relay adresi: {item}"))?;
            if !own.contains(&url) {
                own.push(url);
            }
        }
        anyhow::ensure!(
            include_n0 || !own.is_empty(),
            "n0 relay'leri kapalıyken en az bir relay adresi gerekir"
        );
        Ok(Self { own, include_n0 })
    }

    /// Ayarlarda gösterilecek metin.
    pub fn to_text(&self) -> String {
        self.own
            .iter()
            .map(|url| url.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// iroh'a verilecek relay haritası.
    pub fn relay_map(&self) -> RelayMap {
        let map: RelayMap = self.own.iter().cloned().collect();
        if self.include_n0 {
            map.extend(&iroh::defaults::prod::default_relay_map());
        }
        map
    }

    pub fn is_default(&self) -> bool {
        self.own.is_empty() && self.include_n0
    }
}

/// Relay listesiyle bir uç nokta kurucusu. `discovery` n0'ın pkarr hizmetiyle adres
/// yayımlama ve aramayı açar; testler (yerel relay, öz imzalı sertifika) onu kapatıp
/// sertifika doğrulamasını gevşetmek için kurucuyu doğrudan kullanır.
pub fn relays_builder(identity: Option<SecretKey>, relays: &RelayList, discovery: bool) -> Builder {
    let mut builder = Endpoint::builder(presets::Minimal)
        .alpns(alpns())
        .relay_mode(RelayMode::Custom(relays.relay_map()));
    if discovery {
        builder = builder
            .address_lookup(PkarrPublisher::n0_dns())
            .address_lookup(PkarrResolver::n0_dns())
            .address_lookup(crate::dht::DhtLookup);
    }
    if let Some(identity) = identity {
        builder = builder.secret_key(identity);
    }
    builder
}

/// [`bind`] gibi, ama verilen relay listesiyle. Keşif yine n0'ın pkarr hizmetiyle
/// yapılır, böylece davet kodu ve oda adı aynen çalışır.
///
/// Listedeki relay'lerin hiçbirine ulaşılamazsa bekleme sınırlıdır ve hata döner.
pub async fn bind_with_relays(identity: Option<SecretKey>, relays: &RelayList) -> Result<Endpoint> {
    if relays.is_default() {
        return bind(identity).await;
    }
    let endpoint = relays_builder(identity, relays, true)
        .bind()
        .await
        .context("could not open the network interface")?;
    if tokio::time::timeout(RELAY_PATIENCE, endpoint.online())
        .await
        .is_err()
    {
        endpoint.close().await;
        anyhow::bail!(
            "listedeki relay'lerin hiçbirine ulaşılamadı: {}",
            relays.to_text()
        );
    }
    mark_published(endpoint.id());
    crate::dht::spawn_publisher(endpoint.clone());
    Ok(endpoint)
}

/// n0'ın pkarr hizmetine adres kaydı yayımlayan uç noktalar. Çıkarken kaydın geri
/// alınması gerekip gerekmediğine buradan bakılır: ev relay'i kendi relay'imiz olan bir
/// uç nokta da kaydını n0'a yayımlamıştır.
fn published() -> &'static std::sync::Mutex<std::collections::HashSet<EndpointId>> {
    static PUBLISHED: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<EndpointId>>> =
        std::sync::OnceLock::new();
    PUBLISHED.get_or_init(Default::default)
}

fn mark_published(id: EndpointId) {
    if let Ok(mut set) = published().lock() {
        set.insert(id);
    }
}

fn take_published(id: EndpointId) -> bool {
    published()
        .lock()
        .map(|mut set| set.remove(&id))
        .unwrap_or(false)
}

/// How long a relay room waits to reach its relay before giving up on it.
const RELAY_PATIENCE: Duration = Duration::from_secs(10);

/// The address book of a room on its own relay: every endpoint is "reachable through
/// this relay", because everyone in such a room is on it.
///
/// That is what lets the control plane and the voice mesh keep dialing by identity alone,
/// as they do on n0's network, without a lookup service and without any change to what
/// peers tell each other. Once two peers meet on the relay, iroh still tries for a direct
/// path between them.
#[derive(Debug, Clone)]
pub struct SameRelayLookup {
    relay: RelayUrl,
}

impl AddressLookup for SameRelayLookup {
    fn resolve(
        &self,
        endpoint_id: EndpointId,
    ) -> Option<BoxStream<Result<Item, address_lookup::Error>>> {
        let info = EndpointInfo::new(endpoint_id).with_relay_url(self.relay.clone());
        let item = Item::new(info, "same relay", None);
        Some(stream::iter(Some(Ok(item))).boxed())
    }
}

/// The builder for an endpoint that lives on one relay and nowhere else: no n0 relays,
/// no pkarr publishing, no DNS lookups. `presets::Minimal` only picks the crypto provider.
///
/// Exposed as a builder so tests can trust a local relay's self-signed certificate.
pub fn relay_builder(identity: Option<SecretKey>, relay: &RelayUrl) -> Builder {
    let mut builder = Endpoint::builder(presets::Minimal)
        .alpns(alpns())
        .relay_mode(RelayMode::Custom(relay.clone().into()))
        .address_lookup(SameRelayLookup {
            relay: relay.clone(),
        });
    if let Some(identity) = identity {
        builder = builder.secret_key(identity);
    }
    builder
}

/// Opens an endpoint on the given relay and waits until the relay has it.
///
/// A relay that is down or is not a relay would leave `online()` waiting forever, so the
/// wait is bounded and the endpoint is closed again when it runs out.
pub async fn bind_on_relay(identity: Option<SecretKey>, relay: &RelayUrl) -> Result<Endpoint> {
    let endpoint = relay_builder(identity, relay)
        .bind()
        .await
        .context("could not open the network interface")?;
    if tokio::time::timeout(RELAY_PATIENCE, endpoint.online())
        .await
        .is_err()
    {
        endpoint.close().await;
        anyhow::bail!("could not reach the relay at {relay}");
    }
    Ok(endpoint)
}

/// Whether an endpoint homed on these relays is one that n0's preset publishes for.
///
/// A room on its own relay never published anything to n0, and must not reach out to n0
/// on the way out either; an offline endpoint has no relay at all.
pub fn publishes_to_n0<'a>(relays: impl IntoIterator<Item = &'a RelayUrl>) -> bool {
    let prod = iroh::defaults::prod::default_relay_map();
    let staging = iroh::defaults::staging::default_relay_map();
    relays
        .into_iter()
        .any(|relay| prod.contains(relay) || staging.contains(relay))
}

/// Closes the endpoint and takes its address record down with it.
///
/// iroh's pkarr publisher stops when the endpoint does, but leaves its last record up,
/// so a joiner who looks the room up afterwards is sent to an address nobody answers
/// and waits out iroh's 30 s connection timeout before hearing the room is gone.
/// Measured against n0's servers: with an empty record published on the way out the
/// same joiner is told in about a second (as long as it asks n0's pkarr service rather
/// than a caching DNS resolver, see `bind`), and a host restarted under the same name
/// and passphrase is reached as quickly as before, because its fresh record replaces
/// this one.
///
/// The same record also sits in the BitTorrent DHT (the second lookup layer), where it
/// would outlive the room by hours and send joiners to the dead address all the same,
/// so it is replaced there too, in the background (`dht::spawn_retract`).
///
/// An endpoint with no relay publishes nothing to take down (the offline test
/// endpoints), and one that cannot reach n0 quickly is left as it is: leaving a room
/// never waits on this for long.
pub async fn close_and_retract(endpoint: &Endpoint) {
    const RETRACT_TIMEOUT: Duration = Duration::from_secs(2);

    let addr = endpoint.addr();
    // Every endpoint marked as published also wrote its record to the DHT (`bind`).
    let on_dht = take_published(endpoint.id());
    let publishes = on_dht || publishes_to_n0(addr.relay_urls());
    let client = match (endpoint.dns_resolver(), N0_DNS_PKARR_RELAY_PROD.parse()) {
        (Ok(resolver), Ok(relay)) if publishes => Some(PkarrRelayClient::new(
            relay,
            endpoint.tls_config().clone(),
            resolver.clone(),
        )),
        _ => None,
    };
    let secret = endpoint.secret_key().clone();
    endpoint.close().await;
    if on_dht {
        crate::dht::spawn_retract(&secret);
    }

    let Some(client) = client else {
        return;
    };
    let empty = match EndpointInfo::new(secret.public())
        .to_pkarr_signed_packet(&secret, DEFAULT_PKARR_TTL)
    {
        Ok(packet) => packet,
        Err(err) => {
            debug!("could not sign the empty address record: {err:#}");
            return;
        }
    };
    match tokio::time::timeout(RETRACT_TIMEOUT, client.publish(&empty)).await {
        Ok(Ok(())) => debug!("address record retracted"),
        Ok(Err(err)) => debug!("could not retract the address record: {err:#}"),
        Err(_) => debug!("gave up retracting the address record"),
    }
}

/// An endpoint for tests: no relays, no discovery, never reaches the outside network.
///
/// This lets the control-plane tests run in milliseconds instead of seconds, without
/// depending on the internet or on n0's servers. Identity alone is not enough to
/// connect here — the full `EndpointAddr` has to be supplied.
pub async fn bind_offline() -> Result<Endpoint> {
    bind_offline_as(SecretKey::generate()).await
}

/// For tests: an offline endpoint with a chosen identity, as a room opened by name has.
pub async fn bind_offline_as(identity: SecretKey) -> Result<Endpoint> {
    Endpoint::builder(presets::Minimal)
        .secret_key(identity)
        .alpns(alpns())
        .relay_mode(RelayMode::Disabled)
        .bind()
        .await
        .context("could not open the test endpoint")
}

/// Testler için: internetsiz bir uç nokta kurucusu (relay yok, keşif yok). Test kendi
/// adres defterini (`address_lookup`) ekler; host göçü testleri yeni koordinatörün
/// adresini oradan duyurur.
pub fn offline_builder(identity: Option<SecretKey>) -> Builder {
    let mut builder = Endpoint::builder(presets::Minimal)
        .alpns(alpns())
        .relay_mode(RelayMode::Disabled);
    if let Some(identity) = identity {
        builder = builder.secret_key(identity);
    }
    builder
}

/// For tests: an endpoint with a hand-fed address book instead of a discovery service.
///
/// In the voice mesh peers find each other from their identity, which in production is
/// DNS discovery's job. In tests we fill the book ourselves and switch discovery (and
/// the internet) off.
pub async fn bind_offline_with_lookup() -> Result<(Endpoint, MemoryLookup)> {
    let lookup = MemoryLookup::default();
    let endpoint = Endpoint::builder(presets::Minimal)
        .alpns(alpns())
        .relay_mode(RelayMode::Disabled)
        .address_lookup(lookup.clone())
        .bind()
        .await
        .context("could not open the test endpoint")?;
    Ok((endpoint, lookup))
}

pub fn to_peer_id(id: EndpointId) -> PeerId {
    PeerId(*id.as_bytes())
}

pub fn to_endpoint_id(id: &PeerId) -> Result<EndpointId> {
    EndpointId::from_bytes(&id.0).context("invalid peer identity")
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::SecretKey;

    /// The identity conversion must be lossless — moving between the protocol's raw
    /// bytes and iroh's public key is the foundation the roster rests on.
    #[test]
    fn identity_conversion_round_trips() {
        let key = SecretKey::generate().public();
        let peer = to_peer_id(key);
        assert_eq!(to_endpoint_id(&peer).unwrap(), key);
        assert_eq!(peer.to_string(), key.to_string());
    }

    /// A well-formed invite code that is not a valid curve point — a code with a typo,
    /// say — must produce an error rather than a panic.
    ///
    /// Roughly half of all random 32-byte strings decode to a valid Ed25519 point, so
    /// the test searches for an invalid one instead of hard-coding a single case.
    #[test]
    fn invalid_curve_points_are_rejected_not_panicked_on() {
        let invalid_count = (0u8..=255)
            .filter(|seed| to_endpoint_id(&PeerId([*seed; 32])).is_err())
            .count();
        assert!(
            invalid_count > 0,
            "no byte string was rejected — validation may not be happening"
        );
    }

    #[test]
    fn only_rooms_on_n0_relays_are_retracted_from_n0() {
        let own: iroh::RelayUrl = "https://relay.example.com".parse().unwrap();
        assert!(!publishes_to_n0([&own]));
        assert!(!publishes_to_n0(std::iter::empty::<&iroh::RelayUrl>()));
        let map = iroh::defaults::prod::default_relay_map();
        let n0 = map.urls::<Vec<_>>();
        assert!(publishes_to_n0(n0.iter().take(1)));
    }
}

#[cfg(test)]
mod relay_list_tests {
    use super::*;

    #[test]
    fn addresses_are_parsed_from_free_text() {
        let list = RelayList::parse(
            "relay.ornek.com, https://ikinci.ornek.net\n relay.ornek.com",
            true,
        )
        .unwrap();
        assert_eq!(list.own.len(), 2, "tekrar eden adres bir kez sayılır");
        assert_eq!(list.own[0].as_str(), "https://relay.ornek.com/");
        assert!(list.include_n0);
    }

    #[test]
    fn an_empty_list_is_the_default() {
        let list = RelayList::parse("  ", true).unwrap();
        assert!(list.is_default());
        assert_eq!(list, RelayList::default());
    }

    #[test]
    fn turning_n0_off_needs_a_relay_of_our_own() {
        assert!(RelayList::parse("", false).is_err());
        let ours = RelayList::parse("relay.ornek.com", false).unwrap();
        assert_eq!(ours.relay_map().len(), 1, "yalnızca kendi relay'imiz");
    }

    #[test]
    fn our_relays_come_with_n0_as_a_fallback() {
        let n0 = iroh::defaults::prod::default_relay_map().len();
        let list = RelayList::parse("relay.ornek.com", true).unwrap();
        let map = list.relay_map();
        assert_eq!(map.len(), n0 + 1);
        assert!(map.contains(&list.own[0]));
    }

    #[test]
    fn garbage_is_rejected_with_the_offending_item() {
        let err = RelayList::parse("relay.ornek.com, http://[::1", true).unwrap_err();
        assert!(format!("{err:#}").contains("[::1"), "{err:#}");
    }

    #[test]
    fn the_text_form_round_trips() {
        let list = RelayList::parse("a.ornek.com, b.ornek.com", true).unwrap();
        assert_eq!(RelayList::parse(&list.to_text(), true).unwrap(), list);
    }
}
