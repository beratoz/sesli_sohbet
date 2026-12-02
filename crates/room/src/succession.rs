//! Koordinatör sürekliliği (MIMARI.md §7.3–7.4): halef seçimi, bölünme (split-brain)
//! kuralı, hata dedektörü ve "en iyi host" devri.
//!
//! Hepsi saf: ağ yok, saat dışarıdan verilir. Bu yüzden zaman simülasyonuyla
//! deterministik olarak test edilir; `engine` yalnızca bunları mesajlara bağlar.

use std::cmp::Ordering;
use std::time::Duration;

use proto::{PeerId, PeerInfo};

/// Koordinatör bu sıklıkla "hayattayım" der.
pub const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(1);
/// Bu kadar sessizlikte koordinatör şüpheli sayılır.
pub const SUSPECT_AFTER: Duration = Duration::from_secs(3);
/// Bu kadar sessizlikte ölü ilan edilir.
pub const DEAD_AFTER: Duration = Duration::from_secs(5);

/// Koordinatör ayrıldığında yerine kim geçer? Oylama yok: katılım sırasıyla gelen
/// listede ayrılandan sonraki **ilk** kişi. Herkes aynı listeyi tuttuğu için herkes
/// aynı sonuca varır.
pub fn successor(roster: &[PeerInfo], departed: &PeerId) -> Option<PeerId> {
    roster.iter().map(|p| p.id).find(|id| id != departed)
}

/// Bir koordinatörlük iddiası. İki koordinatör aynı anda varsa (bölünme) hangisinin
/// kazanacağını belirler: **yüksek epoch**, eşitse **erken katılan** (küçük sıra),
/// o da eşitse **küçük kimlik**.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Claim {
    pub epoch: u64,
    /// Odadaki katılım sırası (0 = ilk).
    pub join_index: usize,
    pub id: PeerId,
}

impl Claim {
    /// `self`, `other`'a karşı kazanır mı?
    pub fn beats(&self, other: &Claim) -> bool {
        self.cmp_strength(other) == Ordering::Greater
    }

    fn cmp_strength(&self, other: &Claim) -> Ordering {
        self.epoch
            .cmp(&other.epoch)
            .then(other.join_index.cmp(&self.join_index))
            .then(other.id.0.cmp(&self.id.0))
    }
}

/// Koordinatörün durumu, katılan tarafın gözünden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Liveness {
    Alive,
    /// 3 sn'dir ses yok: henüz bir şey yapma, ama hazırlan.
    Suspect,
    /// 5 sn'dir ses yok: halef seçimi başlar.
    Dead,
}

/// Heartbeat izleyici. Saati çağıran verir (`elapsed`: son heartbeat'ten beri geçen).
#[derive(Debug, Clone)]
pub struct FailureDetector {
    suspect_after: Duration,
    dead_after: Duration,
}

impl Default for FailureDetector {
    fn default() -> Self {
        Self {
            suspect_after: SUSPECT_AFTER,
            dead_after: DEAD_AFTER,
        }
    }
}

impl FailureDetector {
    pub fn new(suspect_after: Duration, dead_after: Duration) -> Self {
        Self {
            suspect_after,
            dead_after: dead_after.max(suspect_after),
        }
    }

    pub fn judge(&self, since_last_heartbeat: Duration) -> Liveness {
        if since_last_heartbeat >= self.dead_after {
            Liveness::Dead
        } else if since_last_heartbeat >= self.suspect_after {
            Liveness::Suspect
        } else {
            Liveness::Alive
        }
    }
}

/// Bir üyenin koordinatörlüğe uygunluğu (MIMARI.md §7.4). Üye kendi ölçer ve
/// koordinatöre bildirir.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HostScore {
    /// CGNAT ya da simetrik NAT arkasında (doğrudan bağlantı kurmak zor).
    pub hard_nat: bool,
    /// Kanaldaki eşlerden kaçına doğrudan bağlı.
    pub direct_peers: u8,
    /// Kanalda kaç eş var (kendisi hariç).
    pub peers: u8,
    /// Eşlere ortalama gidiş-dönüş süresi (ms). Bilinmiyorsa 0.
    pub avg_rtt_ms: u16,
}

impl HostScore {
    /// 0..=100 arası tek bir sayı. Ağırlıklar: NAT durumu ve doğrudan bağlantı oranı
    /// yüksek, gecikme orta.
    pub fn value(&self) -> f32 {
        let nat = if self.hard_nat { 0.0 } else { 40.0 };
        let direct = if self.peers == 0 {
            20.0
        } else {
            40.0 * f32::from(self.direct_peers.min(self.peers)) / f32::from(self.peers)
        };
        let rtt = if self.avg_rtt_ms == 0 {
            10.0
        } else {
            // 20 ms ve altı tam puan, 200 ms ve üstü sıfır.
            let ms = f32::from(self.avg_rtt_ms).clamp(20.0, 200.0);
            20.0 * (200.0 - ms) / 180.0
        };
        nat + direct + rtt
    }
}

/// "En iyi host" devri için histerezis: bir aday mevcut koordinatörü belirgin bir
/// farkla ve uzunca bir süre geçmedikçe devir yapılmaz; aksi hâlde koordinatör sürekli
/// el değiştirirdi.
#[derive(Debug, Clone)]
pub struct HandoverPolicy {
    /// Adayın mevcut koordinatörden en az bu oranda iyi olması gerekir (0.25 = %25).
    margin: f32,
    /// Bu süre boyunca kesintisiz iyi olmalı.
    hold: Duration,
    /// Oda açıldıktan sonra ölçümler oturana kadar devir düşünülmez.
    warmup: Duration,
    /// Şu anki aday ve ne zamandan beri önde olduğu.
    leading: Option<(PeerId, Duration)>,
}

impl Default for HandoverPolicy {
    fn default() -> Self {
        Self::new(0.25, Duration::from_secs(30), Duration::from_secs(20))
    }
}

impl HandoverPolicy {
    pub fn new(margin: f32, hold: Duration, warmup: Duration) -> Self {
        Self {
            margin,
            hold,
            warmup,
            leading: None,
        }
    }

    /// Yeni ölçümleri değerlendirir. `now`: koordinatör olunduğundan beri geçen süre.
    /// Devir zamanı geldiyse adayı döndürür (ve kendini sıfırlar).
    pub fn observe(
        &mut self,
        now: Duration,
        current: f32,
        candidates: &[(PeerId, HostScore)],
    ) -> Option<PeerId> {
        if now < self.warmup {
            self.leading = None;
            return None;
        }
        let best = candidates
            .iter()
            .map(|(id, score)| (*id, score.value()))
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.0.cmp(&a.0.0)));
        let Some((id, value)) = best else {
            self.leading = None;
            return None;
        };
        if value <= current * (1.0 + self.margin) {
            self.leading = None;
            return None;
        }
        match self.leading {
            Some((leader, since)) if leader == id => {
                if now.saturating_sub(since) >= self.hold {
                    self.leading = None;
                    return Some(id);
                }
            }
            _ => self.leading = Some((id, now)),
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proto::ChannelId;

    fn peer(n: u8) -> PeerInfo {
        PeerInfo {
            id: PeerId([n; 32]),
            name: format!("p{n}"),
            channel: Some(ChannelId(0)),
            muted: false,
            deafened: false,
            afk: false,
        }
    }

    #[test]
    fn the_next_in_join_order_takes_over() {
        // Katılım sırası: 5 (koordinatör), 2, 9.
        let roster = vec![peer(5), peer(2), peer(9)];
        assert_eq!(successor(&roster, &PeerId([5; 32])), Some(PeerId([2; 32])));
        // Sıradaki ayrılırsa (koordinatör değil) değişmez: ilk kişi yine koordinatör.
        assert_eq!(successor(&roster, &PeerId([9; 32])), Some(PeerId([5; 32])));
        assert_eq!(
            successor(&[peer(5)], &PeerId([5; 32])),
            None,
            "kimse kalmadı"
        );
    }

    #[test]
    fn split_brain_is_settled_by_epoch_then_order_then_id() {
        let a = Claim {
            epoch: 3,
            join_index: 4,
            id: PeerId([9; 32]),
        };
        let b = Claim {
            epoch: 2,
            join_index: 0,
            id: PeerId([1; 32]),
        };
        assert!(a.beats(&b), "yüksek epoch kazanır");
        assert!(!b.beats(&a));

        let c = Claim {
            epoch: 3,
            join_index: 1,
            id: PeerId([9; 32]),
        };
        assert!(c.beats(&a), "eşit epoch: erken katılan kazanır");

        let d = Claim {
            epoch: 3,
            join_index: 1,
            id: PeerId([2; 32]),
        };
        assert!(d.beats(&c), "o da eşitse küçük kimlik");
        assert!(!d.beats(&d), "kendine karşı kazanmaz");
    }

    #[test]
    fn silence_turns_into_suspicion_then_death() {
        let detector = FailureDetector::default();
        assert_eq!(detector.judge(Duration::from_millis(900)), Liveness::Alive);
        assert_eq!(
            detector.judge(Duration::from_millis(3000)),
            Liveness::Suspect
        );
        assert_eq!(
            detector.judge(Duration::from_millis(4999)),
            Liveness::Suspect
        );
        assert_eq!(detector.judge(Duration::from_millis(5000)), Liveness::Dead);
    }

    #[test]
    fn host_score_prefers_open_nat_and_direct_links() {
        let open = HostScore {
            hard_nat: false,
            direct_peers: 4,
            peers: 4,
            avg_rtt_ms: 25,
        };
        let cgnat = HostScore {
            hard_nat: true,
            direct_peers: 1,
            peers: 4,
            avg_rtt_ms: 25,
        };
        assert!(open.value() > cgnat.value() * 1.5);
        let far = HostScore {
            avg_rtt_ms: 180,
            ..open
        };
        assert!(open.value() > far.value());
        assert!((0.0..=100.0).contains(&open.value()));
    }

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn a_better_candidate_must_stay_better_for_the_hold_time() {
        let mut policy = HandoverPolicy::default();
        let better = HostScore {
            hard_nat: false,
            direct_peers: 4,
            peers: 4,
            avg_rtt_ms: 20,
        };
        let current = HostScore {
            hard_nat: true,
            direct_peers: 1,
            peers: 4,
            avg_rtt_ms: 60,
        }
        .value();
        let cand = [(PeerId([7; 32]), better)];

        assert_eq!(
            policy.observe(secs(10), current, &cand),
            None,
            "ısınma süresi"
        );
        assert_eq!(
            policy.observe(secs(20), current, &cand),
            None,
            "öne geçti, sayaç başlar"
        );
        assert_eq!(
            policy.observe(secs(49), current, &cand),
            None,
            "henüz 30 sn olmadı"
        );
        assert_eq!(
            policy.observe(secs(50), current, &cand),
            Some(PeerId([7; 32]))
        );
    }

    #[test]
    fn a_small_or_flickering_lead_never_moves_the_room() {
        let mut policy = HandoverPolicy::default();
        let base = HostScore {
            hard_nat: false,
            direct_peers: 3,
            peers: 4,
            avg_rtt_ms: 40,
        };
        let slightly = HostScore {
            direct_peers: 4,
            ..base
        };
        let current = base.value();
        for t in 20..200 {
            assert_eq!(
                policy.observe(secs(t), current, &[(PeerId([7; 32]), slightly)]),
                None,
                "%25'ten az fark devir sebebi değil"
            );
        }

        let mut policy = HandoverPolicy::default();
        let much = HostScore {
            hard_nat: false,
            direct_peers: 4,
            peers: 4,
            avg_rtt_ms: 20,
        };
        let weak = HostScore {
            hard_nat: true,
            direct_peers: 0,
            peers: 4,
            avg_rtt_ms: 90,
        }
        .value();
        for t in 20..200 {
            // Her 20 saniyede bir aday geriye düşüyor: sayaç sıfırlanır, devir olmaz.
            let candidates = if t % 20 == 0 {
                vec![]
            } else {
                vec![(PeerId([7; 32]), much)]
            };
            assert_eq!(policy.observe(secs(t), weak, &candidates), None);
        }
    }
}
