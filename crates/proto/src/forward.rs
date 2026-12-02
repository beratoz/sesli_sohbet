//! Koordinatör üzerinden iletim (MIMARI.md §6 "yedek yol"): doğrudan bağlanamayan
//! (ya da yalnızca uzak bir relay üzerinden bağlanabilen) iki eşin sesi, ikisinin de
//! zaten bağlı olduğu koordinatörden geçer. Koordinatör sesi çözmez ve karıştırmaz;
//! datagramı olduğu gibi aktarır.
//!
//! Zarf, kontrol bağlantısı üzerinde bir QUIC datagramıdır:
//!
//! ```text
//! [etiket: 1 bayt][eş: 8 bayt][ses datagramı: VoiceHeader + Opus]
//! ```
//!
//! - `TO_HUB`: istemci → koordinatör; "eş" hedeftir.
//! - `FROM_HUB`: koordinatör → istemci; "eş" kaynaktır.
//!
//! Eş, kimliğin ilk 8 baytıyla gösterilir: bir odada en fazla 10 kişi var, çakışma
//! olasılığı ihmal edilebilir ve her pakette 24 bayt kazanılır.

use crate::PeerId;

pub const TO_HUB: u8 = 0x01;
pub const FROM_HUB: u8 = 0x02;
/// Kısa kimliğin uzunluğu.
pub const ID_LEN: usize = 8;
/// Zarfın başlık uzunluğu.
pub const HEADER_LEN: usize = 1 + ID_LEN;
/// Taşınabilecek en büyük ses datagramı. Kontrol bağlantısının datagram sınırının
/// (QUIC, ~1200 bayt) rahatça altında; bir Opus paketi bunun küçük bir kesridir.
pub const MAX_INNER: usize = 1000;
/// `TO_HUB` ile bu "eş": kanaldaki **herkese** dağıt (kalabalık odada seçilmiş
/// dağıtıcı, MIMARI.md §17 Faz 2). Gönderen sesini bir kez yollar; koordinatör
/// karıştırmadan, gönderen hariç kanaldaki herkese iletir.
pub const EVERYONE: [u8; ID_LEN] = [0xff; ID_LEN];

/// Kimliğin zarfta kullanılan kısa hâli.
pub fn short_id(peer: &PeerId) -> [u8; ID_LEN] {
    let mut id = [0u8; ID_LEN];
    id.copy_from_slice(&peer.0[..ID_LEN]);
    id
}

/// Bu kısa kimlik bu eşin mi?
pub fn matches(peer: &PeerId, id: &[u8; ID_LEN]) -> bool {
    peer.0[..ID_LEN] == id[..]
}

/// Zarfı kurar. `inner` çok büyükse `None`.
pub fn wrap(tag: u8, peer: &[u8; ID_LEN], inner: &[u8]) -> Option<Vec<u8>> {
    if inner.is_empty() || inner.len() > MAX_INNER {
        return None;
    }
    let mut out = Vec::with_capacity(HEADER_LEN + inner.len());
    out.push(tag);
    out.extend_from_slice(peer);
    out.extend_from_slice(inner);
    Some(out)
}

/// Zarfı açar: (etiket, kısa kimlik, ses datagramı). Bozuksa `None`.
pub fn parse(datagram: &[u8]) -> Option<(u8, [u8; ID_LEN], &[u8])> {
    if datagram.len() <= HEADER_LEN || datagram.len() > HEADER_LEN + MAX_INNER {
        return None;
    }
    let tag = datagram[0];
    if tag != TO_HUB && tag != FROM_HUB {
        return None;
    }
    let mut id = [0u8; ID_LEN];
    id.copy_from_slice(&datagram[1..HEADER_LEN]);
    Some((tag, id, &datagram[HEADER_LEN..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrapped_frame_opens_back_up() {
        let peer = PeerId([7; 32]);
        let id = short_id(&peer);
        let frame = wrap(TO_HUB, &id, b"ses").unwrap();
        assert_eq!(frame.len(), HEADER_LEN + 3);
        let (tag, got, inner) = parse(&frame).unwrap();
        assert_eq!((tag, inner), (TO_HUB, &b"ses"[..]));
        assert!(matches(&peer, &got));
        assert!(!matches(&PeerId([8; 32]), &got));
    }

    #[test]
    fn junk_is_refused() {
        assert!(parse(&[]).is_none());
        assert!(parse(&[TO_HUB; HEADER_LEN]).is_none(), "boş içerik");
        assert!(parse(&[0x09; 20]).is_none(), "bilinmeyen etiket");
        assert!(
            parse(&vec![FROM_HUB; HEADER_LEN + MAX_INNER + 1]).is_none(),
            "çok büyük"
        );
        assert!(wrap(TO_HUB, &[0; ID_LEN], &[]).is_none());
        assert!(wrap(TO_HUB, &[0; ID_LEN], &[0; MAX_INNER + 1]).is_none());
    }
}
