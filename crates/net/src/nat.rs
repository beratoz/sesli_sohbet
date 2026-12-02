//! Ağ durumu ve CGNAT tespiti (MIMARI.md §6, Faz 2): kullanıcıya bağlantısı hakkında
//! anlaşılır bir Türkçe ipucu verir ve "en iyi host" puanına zor NAT bilgisini sağlar.
//!
//! Üç kaynak birleştirilir:
//! - iroh'un ağ raporu: UDP çalışıyor mu, adres hedefe göre değişiyor mu (simetrik NAT),
//!   internetin bizi gördüğü genel IPv4 adresi.
//! - Modemin port açma desteği (UPnP / PCP / NAT-PMP). iroh doğrudan bağlantı için bu
//!   protokollerle zaten port açmayı dener; burada yalnızca var olup olmadığına bakılır.
//! - Modemin kendi WAN adresi (port açma protokolüyle öğrenilir). Bu adres genel
//!   adresten farklıysa ya da operatör aralığındaysa (100.64.0.0/10) bağlantı CGNAT
//!   arkasındadır: modem de bir NAT'ın arkasında.
//!
//! Sınır: bazı modemler port açmayı destekleyip geçici eşlemeye cevap vermez; o zaman
//! WAN adresi öğrenilemez ve CGNAT "bilinmiyor" kalır (UDP, simetrik NAT ve UPnP
//! ipuçları yine çalışır). Elle ölçüm için: `nat-probe reach --wan-ip`.

use std::net::Ipv4Addr;
use std::num::NonZeroU16;
use std::time::Duration;

use iroh::{Endpoint, Watcher as _};
use n0_future::time::timeout;
use tracing::debug;

/// Ağ raporunun hazır olmasını bekleme süresi.
const REPORT_PATIENCE: Duration = Duration::from_secs(10);
/// Port açma protokollerini yoklama süresi.
const PORTMAP_PATIENCE: Duration = Duration::from_secs(5);

/// Bağlantının durumu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NatReport {
    /// UDP çalışıyor (doğrudan bağlantının ön koşulu).
    pub udp: bool,
    /// Genel adres, sorulan sunucuya göre değişiyor (simetrik NAT).
    pub symmetric: Option<bool>,
    /// İnternetin bizi gördüğü genel IPv4 adresi.
    pub public_v4: Option<Ipv4Addr>,
    /// Modemin kendi WAN adresi (port açma protokolü varsa öğrenilir).
    pub router_wan_v4: Option<Ipv4Addr>,
    /// Modem port açmayı destekliyor mu (UPnP, PCP ya da NAT-PMP)? Bilinmiyorsa `None`.
    pub portmap: Option<bool>,
}

impl NatReport {
    /// CGNAT arkasında mıyız? Modemin WAN adresi bilinmiyorsa kesin söylenemez.
    pub fn cgnat(&self) -> Option<bool> {
        let wan = self.router_wan_v4?;
        if is_carrier_grade(wan) || wan.is_private() {
            return Some(true);
        }
        let public = self.public_v4?;
        Some(wan != public)
    }

    /// Doğrudan bağlantı kurmak zor mu? ("En iyi host" puanında kullanılır.)
    pub fn hard_nat(&self) -> bool {
        !self.udp || self.cgnat() == Some(true) || self.symmetric == Some(true)
    }

    /// Kullanıcıya gösterilecek ipucu; her şey yolundaysa `None`.
    pub fn hint(&self) -> Option<String> {
        if !self.udp {
            return Some(
                "Ağın UDP'yi engelliyor görünüyor (kurum, okul ya da otel ağı olabilir). Ses \
                 relay üzerinden gider; gecikme biraz artabilir."
                    .into(),
            );
        }
        if self.cgnat() == Some(true) {
            return Some(
                "İnternet sağlayıcın bağlantını CGNAT arkasına koymuş: başkaları sana doğrudan \
                 bağlanamayabilir, ses relay ya da odayı yürüten kişi üzerinden gidebilir. \
                 Sağlayıcından \"genel (statik) IP\" isteyebilirsin; o zaman doğrudan bağlantı \
                 kolaylaşır."
                    .into(),
            );
        }
        if self.symmetric == Some(true) {
            return Some(
                "Modemin \"simetrik NAT\" kullanıyor: doğrudan bağlantılar zorlaşır. Modem \
                 ayarlarında UPnP'yi açmak işe yarayabilir."
                    .into(),
            );
        }
        if self.portmap == Some(false) && self.public_v4.is_some() {
            return Some(
                "Modemde UPnP kapalı görünüyor. Açarsan doğrudan bağlantı oranı artabilir \
                 (modem arayüzünde genelde \"UPnP\" ya da \"Evrensel Tak-Çalıştır\")."
                    .into(),
            );
        }
        None
    }
}

/// 100.64.0.0/10: operatörlerin CGNAT için kullandığı paylaşılan adres aralığı (RFC 6598).
fn is_carrier_grade(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    a == 100 && (64..=127).contains(&b)
}

/// Ağ durumunu ölçer. Birkaç saniye sürer; arka planda çağrılmalı.
pub async fn probe(endpoint: &Endpoint) -> NatReport {
    let mut report = NatReport::default();

    let mut watcher = endpoint.net_report();
    if let Ok(net) = timeout(REPORT_PATIENCE, watcher.initialized()).await {
        report.udp = net.has_udp();
        report.symmetric = net.mapping_varies_by_dest();
        report.public_v4 = net.global_v4.map(|addr| *addr.ip());
    }

    let client = portmapper::Client::new(portmapper::Config::default());
    if let Ok(Ok(Ok(output))) = timeout(PORTMAP_PATIENCE, client.probe()).await {
        let available = output.upnp || output.pcp || output.nat_pmp;
        report.portmap = Some(available);
        if available {
            report.router_wan_v4 = router_wan(&client).await;
        }
    } else {
        debug!("port açma protokolleri yoklanamadı");
    }
    client.deactivate();
    report
}

/// Modemin WAN adresini, kullanılmayan bir port için geçici bir eşleme isteyerek
/// öğrenir; eşleme hemen bırakılır. (iroh'un kendi eşlemesine dokunulmaz: başka port.)
async fn router_wan(client: &portmapper::Client) -> Option<Ipv4Addr> {
    let port = NonZeroU16::new(49_152 + (rand_port() % 16_000))?;
    let mut external = client.watch_external_address();
    client.update_local_port(port);
    client.procure_mapping();
    let found = timeout(PORTMAP_PATIENCE, async {
        loop {
            if let Some(addr) = *external.borrow_and_update() {
                return Some(*addr.ip());
            }
            if external.changed().await.is_err() {
                return None;
            }
        }
    })
    .await
    .ok()
    .flatten();
    client.deactivate();
    found
}

fn rand_port() -> u16 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    (nanos % u32::from(u16::MAX)) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> Ipv4Addr {
        s.parse().unwrap()
    }

    fn base() -> NatReport {
        NatReport {
            udp: true,
            symmetric: Some(false),
            public_v4: Some(ip("203.0.113.20")),
            router_wan_v4: Some(ip("203.0.113.20")),
            portmap: Some(true),
        }
    }

    #[test]
    fn a_router_holding_the_public_address_is_not_cgnat() {
        assert_eq!(base().cgnat(), Some(false));
        assert!(!base().hard_nat());
        assert_eq!(base().hint(), None);
    }

    #[test]
    fn a_shared_carrier_address_on_the_router_is_cgnat() {
        let r = NatReport {
            router_wan_v4: Some(ip("100.72.4.9")),
            ..base()
        };
        assert_eq!(r.cgnat(), Some(true));
        assert!(r.hard_nat());
        assert!(r.hint().unwrap().contains("CGNAT"));
    }

    #[test]
    fn a_router_behind_another_nat_is_cgnat_too() {
        for wan in ["10.20.30.40", "192.168.1.2", "198.51.100.1"] {
            let r = NatReport {
                router_wan_v4: Some(ip(wan)),
                ..base()
            };
            assert_eq!(r.cgnat(), Some(true), "{wan}");
        }
    }

    #[test]
    fn without_a_router_answer_cgnat_is_unknown() {
        let r = NatReport {
            router_wan_v4: None,
            portmap: Some(false),
            ..base()
        };
        assert_eq!(r.cgnat(), None);
        assert!(r.hint().unwrap().contains("UPnP"));
    }

    #[test]
    fn blocked_udp_and_symmetric_nat_are_hard() {
        let r = NatReport {
            udp: false,
            ..base()
        };
        assert!(r.hard_nat());
        assert!(r.hint().unwrap().contains("UDP"));
        let r = NatReport {
            symmetric: Some(true),
            ..base()
        };
        assert!(r.hard_nat());
        assert!(r.hint().unwrap().contains("simetrik"));
    }

    #[test]
    fn the_carrier_grade_range_is_exactly_100_64_slash_10() {
        assert!(is_carrier_grade(ip("100.64.0.0")));
        assert!(is_carrier_grade(ip("100.127.255.255")));
        assert!(!is_carrier_grade(ip("100.63.255.255")));
        assert!(!is_carrier_grade(ip("100.128.0.0")));
    }

    /// Gerçek ağda ölçüm: `cargo test -p net real_network_probe -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "ağ gerektirir"]
    async fn real_network_probe() {
        let endpoint = crate::endpoint::bind(None).await.unwrap();
        let report = probe(&endpoint).await;
        eprintln!(
            "udp={} simetrik={:?} genel_ip_var={} modem_wan_var={} port_açma={:?} cgnat={:?} zor={}",
            report.udp,
            report.symmetric,
            report.public_v4.is_some(),
            report.router_wan_v4.is_some(),
            report.portmap,
            report.cgnat(),
            report.hard_nat()
        );
        eprintln!("ipucu: {:?}", report.hint());
        endpoint.close().await;
    }
}
