//! The room's authoritative state — the coordinator's single source of truth.
//!
//! This module is deliberately pure: no network, no clock, no audio. All of the
//! coordinator's logic is tested here; `net/control.rs` only wires this type to
//! messages.

pub mod auth;
pub mod succession;

use std::collections::{BTreeMap, HashMap, VecDeque};

use anyhow::{Result, bail, ensure};

use proto::{ChannelId, ChatLine, MAX_CHAT_CHARS, MAX_NAME_CHARS, PeerId, PeerInfo, RoomSnapshot};

/// How many chat lines are kept in memory and handed to a newcomer.
const CHAT_HISTORY: usize = 200;
/// Bir odada en fazla bu kadar kişi (MIMARI.md §14: Faz 2'de 10).
pub const MAX_PEERS: usize = 10;

pub struct Room {
    name: String,
    channels: Vec<String>,
    /// Kimliğe göre kayıtlar. Liste sırası `order`dan gelir (katılım sırası).
    peers: BTreeMap<PeerId, PeerInfo>,
    /// Katılım sırası → kimlik. Koordinatör ayrılırsa halef bu sıradaki ilk kişidir.
    order: BTreeMap<u64, PeerId>,
    seq_of: HashMap<PeerId, u64>,
    next_seq: u64,
    /// Koordinatör dönemi: oda açıldığında 1, her devirde +1.
    epoch: u64,
    chat: VecDeque<ChatLine>,
}

impl Room {
    pub fn new(name: impl Into<String>, channels: Vec<String>) -> Result<Self> {
        let channels: Vec<String> = channels.into_iter().map(|c| c.trim().to_string()).collect();
        ensure!(!channels.is_empty(), "a room needs at least one channel");
        ensure!(channels.len() <= u8::MAX as usize, "too many channels");
        ensure!(
            channels.iter().all(|c| !c.is_empty()),
            "a channel name cannot be empty"
        );
        Ok(Self {
            name: name.into(),
            channels,
            peers: BTreeMap::new(),
            order: BTreeMap::new(),
            seq_of: HashMap::new(),
            next_seq: 0,
            epoch: 1,
            chat: VecDeque::new(),
        })
    }

    /// Halefin elindeki kopyadan odayı yeniden kurar (MIMARI.md §7.3): aynı kanallar,
    /// aynı katılım sırası, aynı sohbet geçmişi; `departed` (ayrılan koordinatör)
    /// listeden çıkarılır ve dönem `epoch` olur.
    pub fn restore(snapshot: &RoomSnapshot, epoch: u64, departed: &PeerId) -> Result<Self> {
        let mut room = Self::new(snapshot.room_name.clone(), snapshot.channels.clone())?;
        room.epoch = epoch;
        for peer in snapshot.peers.iter().filter(|p| p.id != *departed) {
            let seq = room.next_seq;
            room.next_seq += 1;
            room.order.insert(seq, peer.id);
            room.seq_of.insert(peer.id, seq);
            let mut peer = peer.clone();
            if peer
                .channel
                .is_some_and(|c| c.0 as usize >= room.channels.len())
            {
                peer.channel = None;
            }
            room.peers.insert(peer.id, peer);
        }
        room.chat = snapshot
            .recent_chat
            .iter()
            .rev()
            .take(CHAT_HISTORY)
            .rev()
            .cloned()
            .collect();
        Ok(room)
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn channels(&self) -> &[String] {
        &self.channels
    }

    /// Katılım sırasıyla üyeler.
    pub fn roster(&self) -> Vec<PeerInfo> {
        self.order
            .values()
            .filter_map(|id| self.peers.get(id))
            .cloned()
            .collect()
    }

    pub fn snapshot(&self) -> RoomSnapshot {
        RoomSnapshot {
            room_name: self.name.clone(),
            channels: self.channels.clone(),
            peers: self.roster(),
            recent_chat: self.chat.iter().cloned().collect(),
        }
    }

    /// Peers in the same voice channel — this is what decides who the mesh connects to.
    pub fn peers_in_channel(&self, channel: ChannelId) -> Vec<PeerId> {
        self.peers
            .values()
            .filter(|p| p.channel == Some(channel))
            .map(|p| p.id)
            .collect()
    }

    pub fn get(&self, id: &PeerId) -> Option<&PeerInfo> {
        self.peers.get(id)
    }

    /// Joins the room. Re-joining with the same identity refreshes the record
    /// (a reconnect).
    ///
    /// Returns the final display name, which may have been altered to break a clash.
    pub fn join(&mut self, id: PeerId, requested_name: &str) -> Result<String> {
        let name = self.sanitize_name(&id, requested_name)?;
        ensure!(
            self.peers.contains_key(&id) || self.peers.len() < MAX_PEERS,
            "the room is full ({MAX_PEERS} people)"
        );
        // Yeniden bağlanan, sıradaki yerini korur; yeni gelen sona eklenir. Sıra
        // numarası yalnızca burada, koordinatörün tek iş parçacıklı durumunda verilir:
        // eşzamanlı iki katılım aynı numarayı alamaz (MIMARI.md §7.5).
        if !self.seq_of.contains_key(&id) {
            let seq = self.next_seq;
            self.next_seq += 1;
            self.order.insert(seq, id);
            self.seq_of.insert(id, seq);
        }
        // Yeniden bağlanan (ör. host göçünden sonra) kanalını ve susturma durumunu korur.
        if let Some(existing) = self.peers.get_mut(&id) {
            existing.name = name.clone();
            return Ok(name);
        }
        self.peers.insert(
            id,
            PeerInfo {
                id,
                name: name.clone(),
                channel: None,
                muted: false,
                deafened: false,
                afk: false,
            },
        );
        Ok(name)
    }

    pub fn leave(&mut self, id: &PeerId) -> Option<PeerInfo> {
        if let Some(seq) = self.seq_of.remove(id) {
            self.order.remove(&seq);
        }
        self.peers.remove(id)
    }

    pub fn switch_channel(&mut self, id: &PeerId, channel: Option<ChannelId>) -> Result<()> {
        if let Some(ChannelId(index)) = channel {
            ensure!(
                (index as usize) < self.channels.len(),
                "no such channel: {index}"
            );
        }
        let peer = self
            .peers
            .get_mut(id)
            .ok_or_else(|| anyhow::anyhow!("you are not in the room"))?;
        peer.channel = channel;
        Ok(())
    }

    pub fn set_muted(&mut self, id: &PeerId, muted: bool) -> Result<()> {
        let peer = self
            .peers
            .get_mut(id)
            .ok_or_else(|| anyhow::anyhow!("you are not in the room"))?;
        peer.muted = muted;
        Ok(())
    }

    pub fn set_deafened(&mut self, id: &PeerId, deafened: bool) -> Result<()> {
        let peer = self
            .peers
            .get_mut(id)
            .ok_or_else(|| anyhow::anyhow!("you are not in the room"))?;
        peer.deafened = deafened;
        Ok(())
    }

    pub fn set_afk(&mut self, id: &PeerId, afk: bool) -> Result<()> {
        let peer = self
            .peers
            .get_mut(id)
            .ok_or_else(|| anyhow::anyhow!("you are not in the room"))?;
        peer.afk = afk;
        Ok(())
    }

    /// Validates a chat message, appends it to the history and returns the line to
    /// broadcast.
    ///
    /// The timestamp is supplied from outside: ordering must come from the
    /// coordinator's clock, because client clocks cannot be trusted.
    pub fn post_chat(
        &mut self,
        id: &PeerId,
        channel: ChannelId,
        text: &str,
        at: u64,
    ) -> Result<ChatLine> {
        ensure!(self.peers.contains_key(id), "you are not in the room");
        ensure!(
            (channel.0 as usize) < self.channels.len(),
            "no such channel: {}",
            channel.0
        );

        let text = text.trim();
        ensure!(!text.is_empty(), "an empty message cannot be sent");
        ensure!(
            text.chars().count() <= MAX_CHAT_CHARS,
            "message too long ({} characters, limit {})",
            text.chars().count(),
            MAX_CHAT_CHARS
        );

        let line = ChatLine {
            channel,
            from: *id,
            text: text.to_string(),
            at,
        };
        self.chat.push_back(line.clone());
        while self.chat.len() > CHAT_HISTORY {
            self.chat.pop_front();
        }
        Ok(line)
    }

    /// Cleans up a nickname and makes it unique within the room.
    fn sanitize_name(&self, id: &PeerId, requested: &str) -> Result<String> {
        let trimmed: String = requested
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_NAME_CHARS)
            .collect();
        let trimmed = trimmed.trim().to_string();
        if trimmed.is_empty() {
            bail!("a nickname cannot be empty");
        }

        // If someone else already uses the name, disambiguate with the short id —
        // nobody gets turned away.
        let taken = self
            .peers
            .values()
            .any(|p| p.id != *id && p.name.eq_ignore_ascii_case(&trimmed));
        Ok(if taken {
            format!("{trimmed}#{}", &id.short()[..4])
        } else {
            trimmed
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room() -> Room {
        Room::new("test room", vec!["general".into(), "gaming".into()]).unwrap()
    }

    fn id(seed: u8) -> PeerId {
        PeerId([seed; 32])
    }

    #[test]
    fn rejects_room_without_channels() {
        assert!(Room::new("x", vec![]).is_err());
        assert!(Room::new("x", vec!["  ".into()]).is_err());
    }

    #[test]
    fn joining_peer_starts_outside_voice_channels() {
        let mut room = room();
        let name = room.join(id(1), "alice").unwrap();
        assert_eq!(name, "alice");

        let roster = room.roster();
        assert_eq!(roster.len(), 1);
        assert_eq!(
            roster[0].channel, None,
            "a newcomer must not auto-join voice"
        );
        assert!(!roster[0].muted);
    }

    #[test]
    fn duplicate_names_are_disambiguated_not_rejected() {
        let mut room = room();
        room.join(id(1), "alice").unwrap();
        let second = room.join(id(2), "Alice").unwrap();

        assert_ne!(second, "alice", "the second alice must be distinguishable");
        assert!(second.starts_with("Alice#"));
        assert_eq!(room.roster().len(), 2, "nobody gets excluded");
    }

    #[test]
    fn rejoining_same_identity_refreshes_instead_of_duplicating() {
        let mut room = room();
        room.join(id(1), "alice").unwrap();
        room.switch_channel(&id(1), Some(ChannelId(1))).unwrap();

        // The link dropped and the same identity came back under a new name.
        let name = room.join(id(1), "alice2").unwrap();
        assert_eq!(name, "alice2");
        assert_eq!(
            room.roster().len(),
            1,
            "one identity must not be listed twice"
        );
        // Host göçünden sonra yeniden bağlanan, kanalını ve susturma durumunu korur;
        // arayüzler kendi durumlarını oda listesinden okuduğu için tutarlılık bozulmaz.
        assert_eq!(
            room.get(&id(1)).unwrap().channel,
            Some(ChannelId(1)),
            "state must survive a reconnect"
        );
    }

    #[test]
    fn name_is_trimmed_and_capped() {
        let mut room = room();
        let long = "a".repeat(MAX_NAME_CHARS + 20);
        let name = room.join(id(1), &format!("  {long}  ")).unwrap();
        assert_eq!(name.chars().count(), MAX_NAME_CHARS);

        assert!(
            room.join(id(2), "   ").is_err(),
            "an empty name must be rejected"
        );
        assert!(
            room.join(id(3), "\u{7}\u{7}").is_err(),
            "control characters do not make a name"
        );
    }

    #[test]
    fn switching_to_unknown_channel_fails_without_changing_state() {
        let mut room = room();
        room.join(id(1), "alice").unwrap();
        room.switch_channel(&id(1), Some(ChannelId(0))).unwrap();

        assert!(room.switch_channel(&id(1), Some(ChannelId(9))).is_err());
        assert_eq!(
            room.get(&id(1)).unwrap().channel,
            Some(ChannelId(0)),
            "a failed switch must not disturb the current channel"
        );
    }

    #[test]
    fn channel_membership_drives_the_voice_mesh() {
        let mut room = room();
        room.join(id(1), "a").unwrap();
        room.join(id(2), "b").unwrap();
        room.join(id(3), "c").unwrap();
        room.switch_channel(&id(1), Some(ChannelId(0))).unwrap();
        room.switch_channel(&id(2), Some(ChannelId(0))).unwrap();
        room.switch_channel(&id(3), Some(ChannelId(1))).unwrap();

        assert_eq!(room.peers_in_channel(ChannelId(0)), vec![id(1), id(2)]);
        assert_eq!(room.peers_in_channel(ChannelId(1)), vec![id(3)]);

        // A peer leaving the channel must drop out of the mesh.
        room.switch_channel(&id(2), None).unwrap();
        assert_eq!(room.peers_in_channel(ChannelId(0)), vec![id(1)]);
    }

    #[test]
    fn leaving_removes_peer_from_roster() {
        let mut room = room();
        room.join(id(1), "alice").unwrap();
        assert!(room.leave(&id(1)).is_some());
        assert!(room.roster().is_empty());
        assert!(
            room.leave(&id(1)).is_none(),
            "a second leave is ignored quietly"
        );
    }

    #[test]
    fn strangers_cannot_act() {
        let mut room = room();
        assert!(room.post_chat(&id(99), ChannelId(0), "hello", 1).is_err());
        assert!(room.switch_channel(&id(99), Some(ChannelId(0))).is_err());
        assert!(room.set_muted(&id(99), true).is_err());
        assert!(room.set_afk(&id(99), true).is_err());
    }

    #[test]
    fn afk_status_can_be_toggled() {
        let mut room = room();
        room.join(id(1), "alice").unwrap();
        assert!(!room.get(&id(1)).unwrap().afk);

        room.set_afk(&id(1), true).unwrap();
        assert!(room.get(&id(1)).unwrap().afk);

        room.set_afk(&id(1), false).unwrap();
        assert!(!room.get(&id(1)).unwrap().afk);
    }

    #[test]
    fn chat_is_validated() {
        let mut room = room();
        room.join(id(1), "alice").unwrap();

        let line = room
            .post_chat(&id(1), ChannelId(0), "  hey  ", 100)
            .unwrap();
        assert_eq!(line.text, "hey", "leading/trailing space must be trimmed");
        assert_eq!(line.at, 100, "the timestamp must come from the coordinator");

        assert!(
            room.post_chat(&id(1), ChannelId(0), "   ", 1).is_err(),
            "empty message"
        );
        assert!(
            room.post_chat(&id(1), ChannelId(5), "x", 1).is_err(),
            "no such channel"
        );
        // Deliberately a multi-byte character: the limit counts chars, not bytes, and
        // an ASCII string here would stop testing that.
        let long = "é".repeat(MAX_CHAT_CHARS + 1);
        assert!(
            room.post_chat(&id(1), ChannelId(0), &long, 1).is_err(),
            "long message"
        );
    }

    #[test]
    fn chat_history_is_bounded_and_ordered() {
        let mut room = room();
        room.join(id(1), "alice").unwrap();
        for i in 0..CHAT_HISTORY + 50 {
            room.post_chat(&id(1), ChannelId(0), &format!("message {i}"), i as u64)
                .unwrap();
        }

        let history = room.snapshot().recent_chat;
        assert_eq!(
            history.len(),
            CHAT_HISTORY,
            "history must not grow without bound"
        );
        assert_eq!(
            history.first().unwrap().text,
            "message 50",
            "the oldest drop off"
        );
        assert_eq!(
            history.last().unwrap().text,
            format!("message {}", CHAT_HISTORY + 49)
        );
    }

    #[test]
    fn snapshot_carries_everything_a_newcomer_needs() {
        let mut room = room();
        room.join(id(1), "alice").unwrap();
        room.switch_channel(&id(1), Some(ChannelId(1))).unwrap();
        room.post_chat(&id(1), ChannelId(0), "hello", 5).unwrap();

        let snapshot = room.snapshot();
        assert_eq!(snapshot.room_name, "test room");
        assert_eq!(snapshot.channels, vec!["general", "gaming"]);
        assert_eq!(snapshot.peers.len(), 1);
        assert_eq!(snapshot.peers[0].channel, Some(ChannelId(1)));
        assert_eq!(snapshot.recent_chat.len(), 1);
    }

    fn order(room: &Room) -> Vec<u8> {
        room.roster().iter().map(|p| p.id.0[0]).collect()
    }

    /// Liste katılım sırasıyla gelir; kimlik sırasına göre değil.
    #[test]
    fn the_roster_is_in_join_order() {
        let mut room = Room::new("r", vec!["genel".into()]).unwrap();
        for n in [9, 3, 7] {
            room.join(id(n), &format!("p{n}")).unwrap();
        }
        assert_eq!(order(&room), vec![9, 3, 7]);
        assert_eq!(room.epoch(), 1);
    }

    /// Yeniden bağlanan yerini korur; ayrılıp gelen sona geçer.
    #[test]
    fn a_reconnect_keeps_its_place_but_a_rejoin_goes_last() {
        let mut room = Room::new("r", vec!["genel".into()]).unwrap();
        for n in [1, 2, 3] {
            room.join(id(n), "x").unwrap();
        }
        room.join(id(1), "x").unwrap();
        assert_eq!(order(&room), vec![1, 2, 3], "yeniden bağlanma");
        room.leave(&id(1));
        room.join(id(1), "x").unwrap();
        assert_eq!(order(&room), vec![2, 3, 1], "ayrılıp gelen sona");
    }

    /// Halef, ayrılan koordinatör olmadan, aynı sıra ve aynı sohbetle odayı kurar.
    #[test]
    fn a_successor_restores_the_room_from_its_copy() {
        let mut room = Room::new("akşam", vec!["genel".into(), "oyun".into()]).unwrap();
        for n in [1, 2, 3] {
            room.join(id(n), &format!("p{n}")).unwrap();
        }
        room.switch_channel(&id(2), Some(ChannelId(1))).unwrap();
        room.post_chat(&id(2), ChannelId(0), "selam", 10).unwrap();
        let copy = room.snapshot();

        let restored = Room::restore(&copy, 2, &id(1)).unwrap();
        assert_eq!(restored.epoch(), 2);
        assert_eq!(order(&restored), vec![2, 3]);
        assert_eq!(restored.get(&id(2)).unwrap().channel, Some(ChannelId(1)));
        assert_eq!(restored.snapshot().recent_chat.len(), 1);
        assert_eq!(restored.channels(), copy.channels.as_slice());

        // Yeni gelen, geri yüklenen odada da sona eklenir.
        let mut restored = restored;
        restored.join(id(4), "p4").unwrap();
        assert_eq!(order(&restored), vec![2, 3, 4]);
    }

    /// Bir anlık görüntüdeki geçersiz kanal geri yüklemeyi bozmaz.
    #[test]
    fn a_corrupt_channel_in_the_copy_is_dropped_not_fatal() {
        let mut room = Room::new("r", vec!["genel".into()]).unwrap();
        room.join(id(1), "a").unwrap();
        room.join(id(2), "b").unwrap();
        let mut copy = room.snapshot();
        copy.peers[1].channel = Some(ChannelId(9));
        let restored = Room::restore(&copy, 2, &id(1)).unwrap();
        assert_eq!(restored.get(&id(2)).unwrap().channel, None);
    }

    /// MIMARI.md §7.5: art arda katılımlar asla aynı sırayı almaz; sıra boşlukları
    /// (ayrılanlar) sonrakileri etkilemez.
    #[test]
    fn join_sequence_numbers_are_never_reused() {
        let mut room = Room::new("r", vec!["genel".into()]).unwrap();
        for n in 1..=50u8 {
            if room.peers.len() >= MAX_PEERS {
                // Oda doluysa en eskiyi çıkar (sıra boşlukları oluşsun).
                let oldest = room.roster()[0].id;
                room.leave(&oldest);
            }
            room.join(id(n), "x").unwrap();
            if n % 3 == 0 {
                room.leave(&id(n - 1));
            }
        }
        let seqs: std::collections::HashSet<u64> = room.seq_of.values().copied().collect();
        assert_eq!(seqs.len(), room.seq_of.len(), "her üyenin sırası tek");
        assert_eq!(room.order.len(), room.peers.len());
    }

    #[test]
    fn the_room_holds_ten_and_turns_the_eleventh_away() {
        let mut room = Room::new("r", vec!["genel".into()]).unwrap();
        for n in 0..MAX_PEERS as u8 {
            room.join(id(n), &format!("p{n}")).unwrap();
        }
        let err = room.join(id(200), "fazla").unwrap_err();
        assert!(err.to_string().contains("full"), "{err}");
        // Yeniden bağlanan biri dolu odaya yine girebilir.
        room.join(id(3), "p3").unwrap();
        room.leave(&id(0));
        room.join(id(200), "artık").unwrap();
    }
}
