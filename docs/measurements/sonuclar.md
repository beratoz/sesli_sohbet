# Faz 0 ölçüm sonuçları

> Protokol: [README.md](README.md). Her ölçüme tarih ekleyin. IP adresi yazmayın.

## M1/M2: Bağlantı türü ve RTT (çift testleri)

| Tarih | A (ISS / bağlantı) | B (ISS / bağlantı) | Yol (doğrudan / relay) | Doğrudana geçiş süresi | RTT p50 (ms) | RTT p95 (ms) | Kayıp % | Not |
|---|---|---|---|---|---|---|---|---|
| 2026-12-01 | geliştirici PC (kablo) | aynı PC | doğrudan | 212 ms | 0.2 | 0.2 | 0.00 | Araç doğrulama testi (aynı makine); gerçek ölçüm değil. İlk 0,2 sn relay'de: RTT p50 42,5 ms |

## M3: Erişilebilirlik

| Tarih | ISS | n0 relay | dns.iroh.link | Cloudflare (workers.dev) | Kendi relay'imiz | Not |
|---|---|---|---|---|---|---|
| 2026-12-01 | geliştirici PC (ISS ?) | ✓ (bağlantı 3,1 sn; Frankfurt QAD 47 ms) | ✓ 42 ms | ✓ 41 ms | henüz yok | UDP v4 var, IPv6 yok, simetrik NAT değil, NAT arkasında (CGNAT bilinmiyor) |

## M4: Ses G/Ç gecikmesi

| Tarih | Cihaz (kulaklık/ses kartı) | Arka uç | Örnekleme | Gidiş-dönüş (ms) | Not |
|---|---|---|---|---|---|
| | | cpal / WASAPI paylaşımlı | 48 kHz | | |

## M5: RAM taban çizgisi

| Tarih | Uygulama | Durum | Kişi sayısı | RAM (MB) | Not |
|---|---|---|---|---|---|
| | Mumble istemci | sohbette | | | |
| | mumble-server | host | | | |
| | tincan | sohbette | | | |
| | Discord | sohbette | | | |

## M6: Öznel kalite

| Tarih | Kurulum | Kişi | Kalite (1–5) | Gecikme hissi (1–5) | Kesilme | Not |
|---|---|---|---|---|---|---|
| | | | | | | |
