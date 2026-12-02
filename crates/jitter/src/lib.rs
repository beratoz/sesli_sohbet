//! Per-peer jitter buffer.
//!
//! Network packets arrive at irregular intervals, out of order and incomplete; the
//! sound card, meanwhile, wants one frame every 10 ms and tolerates no delay. This
//! buffer bridges the two: it banks a small amount of latency and smooths the stream
//! out.
//!
//! Telling four situations apart is what matters:
//!
//! * **Packet present** → play it.
//! * **Packet lost, the next one is here** → rebuild it from the copy the next packet
//!   carries (Opus in-band FEC).
//! * **Packet lost** (later ones arrived, this one never did) → ask the codec for
//!   concealment (PLC); substituting silence produces an audible click.
//! * **Nobody is talking** → real silence. A peer who is not speaking sends nothing,
//!   so this is normal and must not be counted as loss.
//!
//! **Uyarlanabilir hedef (MIMARI.md §9.4):** Tampon küçük başlar (20 ms). Geç kalan bir
//! paket (çalma anı geçtikten sonra gelen) hattın tahmin edilenden titrek olduğunu
//! gösterir: hedef bir paket büyür ve araya tek bir gizleme çerçevesi eklenerek
//! derinlik hemen artırılır. Uzun süre geç paket gelmezse hedef yavaşça küçülür.
//!
//! **Saat kayması:** Gönderenin ses kartı bizimkinden biraz hızlıysa tampon yavaş yavaş
//! dolar. Derinlik hedefin belirgin üstünde kalırsa en eski paket atlanır; böylece
//! gecikme sessizce birikmez. Gönderen yavaşsa tampon boşalır ve konuşma arasında
//! yeniden senkronlanır.

use std::collections::{BTreeMap, VecDeque};

pub use proto::audio::Frame;

/// Kaç çalınmış paketin sıra numarası hatırlanır (10 ms'de 0,64 sn: relay'li yolun gecikme
/// farkını rahatça kapsar).
const PLAYED_MEMORY: usize = 64;
/// Consecutive empty frames tolerated before the stream counts as stopped.
const STARVE_LIMIT: usize = 5;
/// Bu kadar çalma boyunca geç paket gelmezse hedef bir paket küçülür (10 ms'de 5 sn).
const SHRINK_AFTER: usize = 500;
/// Derinlik hedefin bu kadar üstünde ...
const DRIFT_SLACK: usize = 2;
/// ... bu kadar ardışık çalma boyunca kalırsa bir paket atlanır (10 ms'de 0,5 sn).
const DRIFT_AFTER: usize = 50;

pub struct JitterBuffer {
    /// How many packets to bank before playback starts.
    target: usize,
    min_target: usize,
    max_target: usize,
    /// The frame expected next. `None` means the stream is paused.
    next_seq: Option<u32>,
    packets: BTreeMap<u32, Vec<u8>>,
    /// How many empty pops in a row — used to decide the stream has stopped.
    starved: usize,
    /// Son geç paketten bu yana yapılan çalma sayısı (küçülme sayacı).
    calm: usize,
    /// Derinliğin art arda kaç çalma boyunca fazla kaldığı (kayma sayacı).
    overfull: usize,
    /// Bir sonraki çalmada sırayı ilerletmeden bir gizleme çerçevesi ver (büyüme).
    stretch: bool,
    /// Son çalınan paketlerin sıra numaraları. Aynı paket iki yoldan gelebilir (doğrudan
    /// ya da relay, bir de host üzerinden); çalındıktan sonra gelen kopya geç kalmış bir
    /// paket değildir ve tamponu büyütmemelidir.
    played: VecDeque<u32>,
}

impl JitterBuffer {
    /// Sabit hedefli tampon: `target` paket (10 ms'lik paketlerde 2 ≈ 20 ms).
    pub fn new(target: usize) -> Self {
        Self::adaptive(target, target, target)
    }

    /// Uyarlanabilir tampon: `start` paketle başlar, `min`..=`max` arasında kalır.
    pub fn adaptive(start: usize, min: usize, max: usize) -> Self {
        let min = min.max(1);
        let max = max.max(min);
        Self {
            target: start.clamp(min, max),
            min_target: min,
            max_target: max,
            next_seq: None,
            packets: BTreeMap::new(),
            starved: 0,
            calm: 0,
            overfull: 0,
            stretch: false,
            played: VecDeque::with_capacity(PLAYED_MEMORY),
        }
    }

    pub fn depth(&self) -> usize {
        self.packets.len()
    }

    /// Şu anki hedef derinlik (paket).
    /// Son çalınan paketin sıra numarası (ölçüm ve istatistik için).
    pub fn last_played(&self) -> Option<u32> {
        self.played.back().copied()
    }

    pub fn target(&self) -> usize {
        self.target
    }

    /// Past this depth the latency becomes unacceptable and the buffer fast-forwards.
    fn max_depth(&self) -> usize {
        self.target * 4
    }

    /// Files an incoming packet. Returns `false` for packets that are too late or
    /// duplicated.
    pub fn push(&mut self, seq: u32, payload: Vec<u8>) -> bool {
        if let Some(next) = self.next_seq
            && seq < next
        {
            if self.played.contains(&seq) {
                // Bir kopyası zaten çalındı: ikinci yoldan gelen fazlalık.
                return false;
            }
            // This packet missed its train: its moment has passed, no point keeping it.
            // But it says the line is more jittery than the buffer allows for.
            self.grow();
            return false;
        }
        if self.packets.contains_key(&seq) {
            return false;
        }
        self.packets.insert(seq, payload);

        // Excess backlog means excess latency. Drop the oldest and fast-forward.
        while self.packets.len() > self.max_depth() {
            if let Some(&oldest) = self.packets.keys().next() {
                self.packets.remove(&oldest);
                self.next_seq = Some(oldest.wrapping_add(1));
            }
        }
        true
    }

    /// The next frame to hand to the sound card.
    pub fn pop(&mut self) -> Frame {
        let Some(next) = self.next_seq else {
            // The stream is paused: enough packets must bank up before it restarts.
            self.stretch = false;
            if self.packets.len() < self.target {
                return Frame::Silence;
            }
            let first = *self.packets.keys().next().expect("checked to be non-empty");
            self.next_seq = Some(first);
            self.overfull = 0;
            return self.pop();
        };

        self.adapt();

        if self.stretch {
            // Derinliği bir paket artırmak için sırayı ilerletmeden bir çerçeve gizle.
            self.stretch = false;
            return Frame::Lost;
        }

        if self.drifted() {
            // Saat kayması: en eski paketi atla ki gecikme birikmesin.
            self.packets.remove(&next);
            let after = next.wrapping_add(1);
            self.next_seq = Some(after);
            return self.take(after);
        }

        self.take(next)
    }

    /// `seq` sırasındaki çerçeveyi verir ve sırayı ilerletir.
    fn take(&mut self, seq: u32) -> Frame {
        let after = seq.wrapping_add(1);
        if let Some(payload) = self.packets.remove(&seq) {
            self.next_seq = Some(after);
            self.starved = 0;
            if self.played.len() == PLAYED_MEMORY {
                self.played.pop_front();
            }
            self.played.push_back(seq);
            return Frame::Packet(payload);
        }

        // The expected packet is missing. If later ones are here, it really was lost.
        if !self.packets.is_empty() {
            self.next_seq = Some(after);
            self.starved = 0;
            return match self.packets.get(&after) {
                Some(following) => Frame::Recover(following.clone()),
                None => Frame::Lost,
            };
        }

        // The buffer is completely empty: either the network died or they went quiet.
        self.starved += 1;
        if self.starved >= STARVE_LIMIT {
            // Pause the stream; when speech resumes we resynchronise no matter where
            // the sequence number picks up.
            self.next_seq = None;
            self.starved = 0;
        } else {
            self.next_seq = Some(after);
        }
        Frame::Silence
    }

    /// Geç paket: hedefi büyüt ve derinliği hemen bir paket artır.
    fn grow(&mut self) {
        self.calm = 0;
        if self.target < self.max_target {
            self.target += 1;
            self.stretch = true;
        }
    }

    /// Uzun süre sorunsuz geçtiyse hedefi bir paket küçült.
    fn adapt(&mut self) {
        self.calm += 1;
        if self.calm >= SHRINK_AFTER {
            self.calm = 0;
            if self.target > self.min_target {
                self.target -= 1;
            }
        }
    }

    /// Derinlik uzun süredir hedefin belirgin üstünde mi?
    fn drifted(&mut self) -> bool {
        if self.packets.len() > self.target + DRIFT_SLACK {
            self.overfull += 1;
        } else {
            self.overfull = 0;
        }
        if self.overfull >= DRIFT_AFTER {
            self.overfull = 0;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(n: u8) -> Vec<u8> {
        vec![n; 4]
    }

    /// Playback must not start before the buffer fills: that is what the latency
    /// target is for.
    #[test]
    fn waits_until_target_depth_before_playing() {
        let mut buffer = JitterBuffer::new(3);
        buffer.push(0, packet(0));
        assert_eq!(
            buffer.pop(),
            Frame::Silence,
            "must not start on a single packet"
        );
        buffer.push(1, packet(1));
        assert_eq!(buffer.pop(), Frame::Silence);
        buffer.push(2, packet(2));

        assert_eq!(
            buffer.pop(),
            Frame::Packet(packet(0)),
            "must flow once the target is met"
        );
        assert_eq!(buffer.pop(), Frame::Packet(packet(1)));
        assert_eq!(buffer.pop(), Frame::Packet(packet(2)));
    }

    /// Packets that arrive out of order must play in the right order.
    #[test]
    fn reorders_out_of_order_arrivals() {
        let mut buffer = JitterBuffer::new(3);
        buffer.push(2, packet(2));
        buffer.push(0, packet(0));
        buffer.push(1, packet(1));

        assert_eq!(buffer.pop(), Frame::Packet(packet(0)));
        assert_eq!(buffer.pop(), Frame::Packet(packet(1)));
        assert_eq!(buffer.pop(), Frame::Packet(packet(2)));
    }

    /// A lost packet must ask for concealment, not silence — the difference is audible.
    #[test]
    fn reports_loss_when_a_gap_is_surrounded_by_data() {
        let mut buffer = JitterBuffer::new(2);
        buffer.push(0, packet(0));
        buffer.push(2, packet(2));
        buffer.push(3, packet(3));

        assert_eq!(buffer.pop(), Frame::Packet(packet(0)));
        assert_eq!(
            buffer.pop(),
            Frame::Recover(packet(2)),
            "frame 1 is missing; frame 2 carries its FEC copy"
        );
        assert_eq!(buffer.pop(), Frame::Packet(packet(2)));
        assert_eq!(buffer.pop(), Frame::Packet(packet(3)));
    }

    /// No loss may be reported when the other side goes quiet — with DTX, no packets
    /// arriving is the normal case.
    #[test]
    fn silence_is_not_treated_as_loss() {
        let mut buffer = JitterBuffer::new(2);
        buffer.push(0, packet(0));
        buffer.push(1, packet(1));
        buffer.pop();
        buffer.pop();

        for _ in 0..20 {
            assert_eq!(
                buffer.pop(),
                Frame::Silence,
                "silence must not count as loss"
            );
        }
    }

    /// When speech resumes after a long pause the stream must be picked back up, no
    /// matter where the sequence number continues from.
    #[test]
    fn resynchronises_after_a_long_pause() {
        let mut buffer = JitterBuffer::new(2);
        buffer.push(0, packet(0));
        buffer.push(1, packet(1));
        buffer.pop();
        buffer.pop();
        for _ in 0..STARVE_LIMIT + 2 {
            buffer.pop();
        }

        // Speech restarts much later, at a far higher sequence number.
        buffer.push(900, packet(9));
        buffer.push(901, packet(10));
        assert_eq!(buffer.pop(), Frame::Packet(packet(9)));
        assert_eq!(buffer.pop(), Frame::Packet(packet(10)));
    }

    /// A packet whose moment has passed must not be accepted.
    #[test]
    fn rejects_packets_that_arrive_too_late() {
        let mut buffer = JitterBuffer::new(1);
        buffer.push(5, packet(5));
        buffer.push(6, packet(6));
        assert_eq!(buffer.pop(), Frame::Packet(packet(5)));

        assert!(
            !buffer.push(5, packet(5)),
            "a past frame must not be taken back"
        );
        assert_eq!(
            buffer.pop(),
            Frame::Packet(packet(6)),
            "the stream must be undisturbed"
        );
    }

    #[test]
    fn rejects_duplicates() {
        let mut buffer = JitterBuffer::new(2);
        assert!(buffer.push(0, packet(0)));
        assert!(
            !buffer.push(0, packet(0)),
            "the same frame must not be taken twice"
        );
        assert_eq!(buffer.depth(), 1);
    }

    /// When the network recovers, the backlog must not turn into latency: the buffer
    /// fast-forwards.
    #[test]
    fn drops_backlog_instead_of_accumulating_delay() {
        let mut buffer = JitterBuffer::new(3);
        for seq in 0..100u32 {
            buffer.push(seq, packet(seq as u8));
        }

        assert!(
            buffer.depth() <= 12,
            "latency must not grow without bound, depth: {}",
            buffer.depth()
        );

        // It must keep flowing properly after fast-forwarding, too.
        assert!(matches!(buffer.pop(), Frame::Packet(_)));
        assert!(matches!(buffer.pop(), Frame::Packet(_)));
    }

    /// Kayıp paketin ardından gelen de yoksa yalnızca gizleme istenir.
    #[test]
    fn plain_loss_when_the_following_packet_is_missing_too() {
        let mut buffer = JitterBuffer::new(1);
        buffer.push(0, packet(0));
        buffer.push(3, packet(3));
        assert_eq!(buffer.pop(), Frame::Packet(packet(0)));
        assert_eq!(buffer.pop(), Frame::Lost, "1 kayıp, 2 de yok");
        assert_eq!(buffer.pop(), Frame::Recover(packet(3)), "2 kayıp, 3 elde");
        assert_eq!(buffer.pop(), Frame::Packet(packet(3)));
    }

    /// Geç gelen paket hedefi büyütür ve araya tek bir gizleme çerçevesi ekler.
    #[test]
    fn a_late_packet_grows_the_target_once() {
        let mut buffer = JitterBuffer::adaptive(2, 1, 12);
        buffer.push(0, packet(0));
        buffer.push(1, packet(1));
        buffer.push(3, packet(3));
        assert_eq!(buffer.pop(), Frame::Packet(packet(0)));
        assert_eq!(buffer.pop(), Frame::Packet(packet(1)));
        assert_eq!(buffer.pop(), Frame::Recover(packet(3)));

        // 2 artık geçti: reddedilir ama hattın titrek olduğunu söyler.
        assert!(!buffer.push(2, packet(2)));
        assert_eq!(buffer.target(), 3);
        buffer.push(4, packet(4));
        assert_eq!(buffer.pop(), Frame::Lost, "derinlik için eklenen gizleme");
        assert_eq!(buffer.pop(), Frame::Packet(packet(3)), "sıra kaymadı");
        assert_eq!(buffer.pop(), Frame::Packet(packet(4)));
    }

    #[test]
    fn the_target_never_leaves_its_range() {
        let mut buffer = JitterBuffer::adaptive(2, 1, 3);
        buffer.push(10, packet(0));
        buffer.push(11, packet(1));
        buffer.pop();
        for _ in 0..10 {
            buffer.push(0, packet(0)); // hep geç
        }
        assert_eq!(buffer.target(), 3, "üst sınır");

        let mut calm = JitterBuffer::adaptive(2, 1, 3);
        // Küçülme yalnızca akış sürerken sayılır: sessizlik hat hakkında bir şey söylemez.
        for seq in 0..(SHRINK_AFTER * 5) as u32 {
            calm.push(seq, packet(0));
            calm.pop();
        }
        assert_eq!(calm.target(), 1, "alt sınır");
    }

    /// Uzun süre sorunsuz geçince hedef küçülür.
    #[test]
    fn a_calm_line_shrinks_the_target() {
        let mut buffer = JitterBuffer::adaptive(4, 1, 12);
        let mut seq = 0;
        for _ in 0..4 {
            buffer.push(seq, packet(0));
            seq += 1;
        }
        for _ in 0..SHRINK_AFTER {
            buffer.push(seq, packet(0));
            seq += 1;
            buffer.pop();
        }
        assert_eq!(buffer.target(), 3);
    }

    /// Gönderenin saati hızlıysa fazlalık birikmez: tampon arada bir paket atlar.
    #[test]
    fn clock_drift_does_not_accumulate_latency() {
        let mut buffer = JitterBuffer::adaptive(2, 2, 2);
        let mut seq = 0u32;
        // Gönderen her 100 çalmada bir fazladan paket üretiyor (%1 hızlı saat; gerçek
        // ses kartlarında kayma bunun çok altında, 0,01–0,1 %).
        for round in 0..20_000 {
            buffer.push(seq, packet(0));
            seq += 1;
            if round % 100 == 0 {
                buffer.push(seq, packet(0));
                seq += 1;
            }
            buffer.pop();
        }
        assert!(
            buffer.depth() <= 2 + DRIFT_SLACK + 1,
            "derinlik hedefe yakın kalmalı: {}",
            buffer.depth()
        );
    }

    /// Aynı paket iki yoldan gelir (relay ve host üzerinden). Geç gelen kopya,
    /// çalındıysa sessizce atılır; tampon büyümez.
    #[test]
    fn a_late_copy_of_a_played_packet_is_not_jitter() {
        let mut buffer = JitterBuffer::adaptive(2, 1, 12);
        buffer.push(0, packet(0));
        buffer.push(1, packet(1));
        assert_eq!(buffer.pop(), Frame::Packet(packet(0)));
        assert!(!buffer.push(0, packet(0)), "kopya kabul edilmez");
        assert_eq!(
            buffer.target(),
            2,
            "çalınmış paketin kopyası titreme sayılmaz"
        );

        // Ama hiç gelmemiş (gizlenmiş) bir paketin geç gelmesi gerçek titremedir.
        buffer.push(3, packet(3));
        assert_eq!(buffer.pop(), Frame::Packet(packet(1)));
        assert_eq!(buffer.pop(), Frame::Recover(packet(3)));
        assert!(!buffer.push(2, packet(2)));
        assert_eq!(buffer.target(), 3);
    }
}
