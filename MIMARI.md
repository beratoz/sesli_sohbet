# droc — Proje Mimarisi ve Yol Haritası

> **Durum:** Taslak v1 · 2026-12-01
> **Çalışma adı:** henüz belirlenmedi. Bu belgede `uygulama` yer tutucusu kullanılıyor.
> **Bu belge neden var:** Projenin amacı, ilkeleri, mimarisi ve alınan kararlar zamanla kaybolmasın. Her yeni özellik, kütüphane ya da tasarım değişikliği önce bu belgeyle karşılaştırılmalı. Bir karar değişecekse, gerekçesiyle birlikte burada güncellenmeli (bkz. [§15 Karar kaydı](#15-karar-kaydı-adr)).
> **Dayandığı araştırmalar:**
> - [reports/P2P sesli sohbet uygulaması mimarisi.md](reports/P2P%20sesli%20sohbet%20uygulaması%20mimarisi.md): ağ, codec, DSP, yığın, gecikme bütçesi
> - [reports/P2P sesli sohbet Mumble yol haritası.md](reports/P2P%20sesli%20sohbet%20Mumble%20yol%20haritası.md): Mumble, tincan, çeviri araçları, yol haritası
>
> Kaynak linklerinin tamamı bu iki raporda.

---

## İçindekiler

1. [Amaç ve vizyon](#1-amaç-ve-vizyon)
2. [Hedefler, ölçütler ve hedef olmayanlar](#2-hedefler-ölçütler-ve-hedef-olmayanlar)
3. [Değişmez tasarım ilkeleri](#3-değişmez-tasarım-ilkeleri)
4. [Kapsam ve kullanıcı senaryoları](#4-kapsam-ve-kullanıcı-senaryoları)
5. [Sistem mimarisi: genel bakış](#5-sistem-mimarisi-genel-bakış)
6. [Ağ katmanı](#6-ağ-katmanı)
7. [Oda, koordinatör ve host göçü](#7-oda-koordinatör-ve-host-göçü)
8. [Oda keşfi ve davet](#8-oda-keşfi-ve-davet)
9. [Ses hattı](#9-ses-hattı)
10. [Protokol ve mesaj formatları](#10-protokol-ve-mesaj-formatları)
11. [Süreç modeli, arayüz ve kaynak kullanımı](#11-süreç-modeli-arayüz-ve-kaynak-kullanımı)
12. [Depo ve kod yapısı](#12-depo-ve-kod-yapısı)
13. [Teknoloji yığını ve bağımlılıklar](#13-teknoloji-yığını-ve-bağımlılıklar)
14. [Varsayılan yapılandırma değerleri](#14-varsayılan-yapılandırma-değerleri)
15. [Karar kaydı (ADR)](#15-karar-kaydı-adr)
16. [Test ve ölçüm stratejisi](#16-test-ve-ölçüm-stratejisi)
17. [Yol haritası](#17-yol-haritası)
18. [Riskler ve azaltma yolları](#18-riskler-ve-azaltma-yolları)
19. [Lisans, dağıtım ve topluluk](#19-lisans-dağıtım-ve-topluluk)
20. [Açık sorular](#20-açık-sorular)
21. [Sözlük](#21-sözlük)

---

## 1. Amaç ve vizyon

Discord, 9 Ekim 2024'ten beri Türkiye'de erişime kapalı. Merkezi alternatiflerin bir kısmı da kapandı (Guilded, Aralık 2025) ya da merkezi bir bileşen yüzünden engellenebilir durumda. Bu proje, **arkadaş gruplarının oyun oynarken kullanacağı, açık kaynaklı, sunucusuz ve hafif bir sesli sohbet uygulaması** üretmeyi amaçlıyor.

**Tek cümlelik vizyon:**
> Engellenecek bir merkezi olmayan, kaynak kullanımı sınırlı (tepe 300 MB RAM), ses kalitesi ve gecikmesi oyun için ayarlanmış, arkadaş grubunun kendi bilgisayarlarında yaşayan bir sesli sohbet aracı.

**Doldurduğu boşluk.** Bunların hepsini birlikte sunan olgun bir açık kaynak proje yok:
- Geçici, host tabanlı odalar: odayı ilk açan kişi host olur, host ayrılınca oda otomatik olarak devredilir.
- Oyun kalitesinde ses: düşük gecikme, bas-konuş, gürültü bastırma.
- Electron olmayan, düşük RAM'li yerel istemci.
- Türkçe arayüz.
- Merkezi sunucuya bağımlılık olmaması.

---

## 2. Hedefler, ölçütler ve hedef olmayanlar

### 2.1 Öncelik sırasıyla hedefler

Hedefler çatıştığında yukarıdaki kazanır.

| # | Hedef | Ölçüt (v1) |
|---|---|---|
| H1 | **Düşük gecikme** | Türkiye içi doğrudan yolda ağızdan kulağa **≤ 90 ms** (tipik hedef ~65 ms) |
| H2 | **İyi ses kalitesi** | 48 kHz tam bant; %1–3 paket kaybında kesilme ya da robotlaşma yok; klavye ve fare sesi bastırılmış |
| H3 | **Sınırlı kaynak kullanımı** | RAM tipik **~200 MB**, **tepe asla 300 MB'ı aşmaz** (kesin sınır); oyun sırasında CPU ortalama **≤ %5**, tepe **≤ %10** |
| H4 | **Sunucusuzluk ve dayanıklılık** | Host çıkınca mesh sesi kesilmez; koordinatör devri **≤ 5 sn**; odayı kurmak için zorunlu bir merkezi sunucu yok |
| H5 | **Kolay kullanım** | Kod ya da link paylaş, tıkla, konuş. Port yönlendirme yok, hesap yok. Türkçe arayüz |
| H6 | **Hızlı açılış** | Uygulama açılışı < 1 sn; odaya katılıp ilk sesi duymak < 3 sn (doğrudan yolda) |

### 2.2 Hedef olmayanlar

Bunlar bilinçli olarak yapılmayacak ya da ertelenecek.

- **Güçlü güvenlik ve gizlilik birinci öncelik değil.** iroh'un QUIC şifrelemesi bedavaya geldiği için açık kalır. MLS, E2EE anahtar yönetimi, hesap sistemi ya da kimlik doğrulama **yapılmaz**. Oda kodu, erişim kontrolü yerine geçer.
- **Kalıcı sunucular, kanallar ya da mesaj geçmişi yok.** Bu bir Discord klonu değil. Odalar geçicidir.
- **Büyük odalar yok.** Hedef 2–10 kişi. >10 kişi desteklenmez.
- **v1'de video ya da ekran paylaşımı yok.** Ev bağlantılarının yükleme hızını ilk zorlayacak özellik bu. Faz 3'te, isteğe bağlı ve doğrudan P2P olarak eklenebilir.
- **Mumble'ı fork'lamak ya da araçlarla Rust'a çevirmek yok** (bkz. ADR-009, ADR-010).
- **v1'de mobil istemci yok.** Önce Windows; Linux ve macOS sonra.

---

## 3. Değişmez tasarım ilkeleri

Bu ilkeler mimarinin omurgası. Bir ilkeyi çiğneyen bir değişiklik ancak bir ADR ile yapılabilir.

1. **Host bir sunucu değil, koordinatördür.** Ses varsayılan olarak host'tan geçmez. Herkes herkese doğrudan gönderir (mesh). Host yalnızca oda durumunu tutar, gerektiğinde de iletir.
2. **"İlet, karıştırma."** Host bir çiftin sesini taşımak zorunda kalırsa paketi çözmeden aynen iletir (SFU-lite). Decode, mix ve encode yapılmaz, çünkü fazladan bir codec gecikmesi ve CPU maliyeti getirir. Bu ilke Mumble'dan alındı.
3. **Host göçü bir ses olayı değil, bir metadata olayıdır.** Ses mesh'te aktığı için koordinatör değişirken doğrudan bağlı çiftler arasında ses kesilmez.
4. **Oda kimliği host'tan bağımsızdır.** Davet kodu ya da linki host değişince geçersiz olmaz.
5. **Tek bir engellenebilir merkez olmaz.** Her dış bileşenin (relay, keşif) yedeği vardır ve adresi kullanıcı tarafından değiştirilebilir.
6. **Gecikmenin düşmanı tamponlardır.** Önce jitter buffer, ses kartı periyodu ve topoloji optimize edilir; codec ince ayarı sonra gelir.
7. **Ses iş parçacığı kutsaldır.** Gerçek zamanlı ses iş parçacığında bellek ayırma, kilit bekleme, I/O ve log yazma yoktur. İş parçacıkları arasında yalnızca kilitsiz halka tamponlar (rtrb) kullanılır.
8. **Genç bağımlılıklar trait arkasında durur.** DSP, jitter buffer, ses G/Ç ve taşıma katmanı soyutlanır, böylece bir kütüphane sorun çıkarırsa değiştirilebilir.
9. **Önce ölç, sonra karar ver.** Türkiye'ye özgü NAT ve RTT verisi yok. Ağ ve gecikme kararları gerçek ISS hatlarında yapılan ölçümle doğrulanır.
10. **Yalın kal.** Hedef olmayanlar listesindeki bir özellik, RAM ve gecikme bütçesini bozmadan eklenemiyorsa eklenmez.

---

## 4. Kapsam ve kullanıcı senaryoları

### 4.1 Temel senaryolar (v1)

| # | Senaryo | Akış |
|---|---|---|
| S1 | **Oda açma** | Ali uygulamayı açar ve "Oda oluştur"a basar. 8 karakterlik bir kod (`K7M2-QX9P`) ve bir link oluşur. Ali, odanın ilk koordinatörü olur. |
| S2 | **Katılma** | Ayşe linke tıklar (ya da kodu yapıştırır). Uygulama açılır, odayı bulur, herkese bağlanır. 3 saniye içinde Ali'yi duyar. |
| S3 | **Konuşma** | Bas-konuş (global kısayol) ya da ses aktivasyonu. Konuşanın adı yanar. |
| S4 | **Ses ayarı** | Her kişi için ayrı ses düzeyi ve susturma; kendini sağırlaştırma. |
| S5 | **Host ayrılır** | Ali oyundan çıkar. Ayşe ile Mehmet konuşmaya kesintisiz devam eder. En erken katılan (Ayşe) en geç 5 saniyede koordinatör olur. Kod aynı kalır. |
| S6 | **Zor NAT** | Mehmet CGNAT arkasında ve Ayşe'ye doğrudan bağlanamıyor. Sesi host üzerinden (iletim, karıştırma yok) ya da relay üzerinden akar. Arayüz bunu gösterir. |
| S7 | **Oyun sırasında** | Pencere kapalı, uygulama sistem tepsisinde. RAM ≤ 300 MB (tepe), CPU ortalama ≤ %5. |
| S8 | **Metin** (Faz 2) | Oda içi kısa metin sohbeti, geçmiş tutulmaz. |

### 4.2 v1 özellik listesi

- [ ] Oda oluşturma ve katılma (kod, link, `droc://join/KOD`)
- [ ] 2–6 kişi mesh ses (Faz 2'de 10 kişiye kadar)
- [ ] Bas-konuş (global kısayol, basılı tutma), ses aktivasyonu, sürekli mod
- [ ] Gürültü bastırma (RNNoise), otomatik kazanç (AGC2)
- [ ] Kişi bazında ses düzeyi ve susturma, kendini susturma ve sağırlaştırma
- [ ] Konuşma göstergesi, bağlantı durumu (doğrudan / relay / host üzerinden), ping
- [ ] Giriş ve çıkış cihazı seçimi, mikrofon testi (ses sihirbazı)
- [ ] Sistem tepsisi; pencere yalnızca açıldığında oluşur
- [ ] Türkçe ve İngilizce arayüz
- [ ] Kendi barındırılan relay; relay adresi değiştirilebilir
- [ ] Taşınabilir tek exe (Windows)

---

## 5. Sistem mimarisi: genel bakış

### 5.1 Topoloji: hibrit mesh

```
          ┌──────────── kontrol (güvenilir QUIC stream) ────────────┐
          │                                                         │
     ┌────▼────┐      ses (QUIC datagram, doğrudan)            ┌────┴────┐
     │  Ayşe   │◄──────────────────────────────────────────────►│   Ali   │
     │  (eş)   │                                                │ (KOORD.)│
     └────┬────┘                                                └────┬────┘
          │  ses (doğrudan)                     ses (doğrudan)       │
          │            ┌─────────┐                                    │
          └───────────►│ Mehmet  │◄───────────────────────────────────┘
                       │  (eş)   │
                       └────┬────┘
                            ┆ Ayşe↔Mehmet doğrudan kurulamazsa:
                            ┆ 1) Ali üzerinden iletim (decode yok)
                            ┆ 2) yoksa kendi iroh-relay'imiz
                            ┆ 3) yoksa n0 public relay
```

- **Ses düzlemi:** Her eş, her eşe Opus paketlerini QUIC datagramları içinde doğrudan gönderir.
- **Kontrol düzlemi:** Koordinatörün etrafında bir yıldız. Üyelik, susturma bayrakları, sohbet, sinyal aktarımı ve heartbeat bu kanaldan gider.
- **Yedek yol:** Doğrudan kurulamayan bir çift için önce host üzerinden iletim, o da olmazsa relay kullanılır.

### 5.2 Neden bu topoloji?

Bant genişliği tablosu 64 kbps Opus, 20 ms çerçeve ve RTP/UDP/IPv4 başlıklarıyla hesaplandı.

| N | Mesh: kişi başı yükleme | Host-SFU: host yüklemesi | Host-MCU: host yüklemesi |
|---|---|---|---|
| 4 | 252 kbps | 756 kbps | 252 kbps |
| 6 | 420 kbps | 2.100 kbps | 420 kbps |
| 10 | 756 kbps | 6.804 kbps | 756 kbps |

- **Mesh:** En düşük gecikme (tek atlama). Sesle ~10 kişiye kadar bant genişliği sorun olmaz; asıl kısıt NAT bağlanabilirliği.
- **Host-SFU:** Host'un yüklemesi (N−1)² ile büyür ve bir ek atlama getirir. Bu yüzden yalnızca yedek olarak kullanılır.
- **Host-MCU:** Fazladan bir codec gecikmesi ve CPU maliyeti getirir. Kullanılmaz.

Bas-konuş ve VAD sayesinde aynı anda genelde 1–3 kişi konuştuğu için gerçek trafik tablodakinin çok altında kalır.

### 5.3 Bileşen diyagramı (tek istemci)

```mermaid
flowchart LR
  subgraph UI["Arayüz süreci / penceresi (isteğe bağlı)"]
    W[Tauri penceresi]
  end
  subgraph ENG["Motor (her zaman açık, tepside)"]
    CTRL[Engine / Komut yöneticisi]
    ROOM[Oda durumu + koordinatör mantığı]
    NET[Ağ: iroh endpoint]
    DISC[Keşif: CF Worker / pkarr / ticket]
    subgraph AUD["Ses motoru (RT iş parçacıkları)"]
      CAP[Capture WASAPI/cpal] --> DSP[HPF → AEC3? → RNNoise → AGC2 → VAD]
      DSP --> ENC[Opus encoder]
      DEC[Opus decoder x N] --> JB[Jitter buffer x N]
      JB --> MIX[Mixer + limiter]
      MIX --> PLAY[Playback WASAPI/cpal]
    end
  end
  W <-- IPC/kanal --> CTRL
  CTRL <--> ROOM
  ROOM <--> NET
  ROOM <--> DISC
  ENC -- datagram --> NET
  NET -- datagram --> DEC
```

---

## 6. Ağ katmanı

### 6.1 Taşıma

| Konu | Karar |
|---|---|
| Kütüphane | **iroh 1.x**: QUIC, hole punching, relay yedeği, kimliğe (public key) göre bağlanma |
| Ses | **Güvenilmez QUIC datagramları** (RFC 9221), 4–8 baytlık kendi başlığımızla |
| Kontrol | Koordinatörle **güvenilir, çift yönlü bir QUIC stream'i** |
| Şifreleme | iroh'un varsayılanı (bedava, kapatılmaz; ek bir güvenlik katmanı da eklenmez) |
| IPv6 | Adaylar her zaman toplanır (Türkiye'de ~%20 kullanım); tek strateji olarak güvenilmez |
| DSCP / QoS | **Yapılmaz.** Windows `IP_TOS`'u sessizce yok sayıyor; qWAVE yönetici izni istiyor. Düşük öncelik |

**Bilinen risk:** QUIC'in tıkanıklık denetleyicisi kayıp anında paketleri tamponlayabilir (RoQ taslağının uyarısı). Bunu azaltmak için ses bit hızı bağlantı kapasitesinin çok altında tutulur ve Faz 0'da ölçülür.

### 6.2 NAT gerçekliği (Türkiye)

- CGNAT yaygın ama evrensel değil. TurkNet, Superonline ve mobil hatlarda büyük olasılıkla CGNAT var. Türk Telekom'da duruma göre değişiyor ve talep edilirse çoğu zaman ücretsiz public IP veriliyor. Resmî bir veri yok.
- Hole punching başarısı %70–90 arasında. Simetrik NAT'ta bu oran ~%40'a düşüyor.
- **Planlama varsayımı:** Çiftlerin **%10–30'u** için relay ya da iletim gerekecek.
- UPnP/PCP CGNAT arkasında işe yaramaz. Fırsat buldukça denenir, ama ona güvenilmez.

### 6.3 Yol seçimi sırası (her çift için)

```
1. Doğrudan (IPv6 → IPv4 hole punch)      ← hedef
2. Koordinatör üzerinden iletim (SFU-lite) ← host herkese ulaşabiliyorsa
3. Kendi iroh-relay'imiz (İstanbul/Frankfurt)
4. n0 public relay (hız sınırlı, son çare)
```

- Bağlantı türü arayüzde gösterilir (yeşil: doğrudan, sarı: host üzerinden, turuncu: relay).
- Doğrudan yol düştüğünde arka planda yeniden denenir, yol bulununca yükseltilir.
- **Datagram yolu tamamen ölürse** (bazı ağlar UDP'yi engeller), ses güvenilir bir stream'e düşer ve datagram yolu yoklanmaya devam eder. Bu, Mumble'ın TCP tüneli fikri. iroh relay'i zaten bir WebSocket yedeği sunuyor.

### 6.4 CGNAT tespiti

- STUN veya iroh ile görülen dış IP, yerel WAN IP'siyle karşılaştırılır; 100.64.0.0/10 aralığı işaretlenir.
- CGNAT arkasındaki kullanıcı host seçiminde cezalandırılır (bkz. §7.4).
- Kullanıcıya Türkçe bir ipucu gösterilir: "Türk Telekom'dan ücretsiz public IP isteyebilirsiniz" gibi.

### 6.5 Relay politikası

- Kendi `iroh-relay` sunucumuz Faz 1'de kurulur. Tercih İstanbul'daki bir veri merkezi; Frankfurt ~22–40 ms ek gecikme getirir.
- **Relay adresi ayarlardan değiştirilebilir.** Birden fazla relay listelenebilir.
- Trafik çok küçük: 64 kbps'lik tek bir akış saatte ~38 MB tutuyor.

---

## 7. Oda, koordinatör ve host göçü

### 7.1 Roller

| Rol | Görevleri | Yapmadıkları |
|---|---|---|
| **Koordinatör (host)** | `joinSeq` atar. Kanonik üye listesini ve susturma/sağırlaştırma bayraklarını tutar. Sohbet mesajlarını sıralar. Yeni gelenlerin sinyal ve adres bilgisini aktarır. Doğrudan bağlanamayan çiftlerin sesini **karıştırmadan** iletir. Keşif kaydını günceller. | Sesi decode etmez, mix yapmaz, kayıt tutmaz |
| **Eş** | Herkese doğrudan ses gönderir. Durumun bir kopyasını tutar. Heartbeat'leri izler. | – |

### 7.2 Oda durumu (her eşte kopyası bulunur)

```rust
struct RoomState {
    room_id: RoomId,            // oda kodundan türetilir; host'tan bağımsız
    epoch: u64,                 // her koordinatör değişiminde +1
    coordinator: PeerId,
    members: BTreeMap<JoinSeq, Member>, // joinSeq sırasına göre
    next_join_seq: u64,
}
struct Member {
    peer_id: PeerId,            // iroh public key
    join_seq: JoinSeq,
    nick: String,
    muted: bool, deafened: bool,
    path_quality: HostScore,    // en iyi host puanı için
}
```

Her durum değişikliği **herkese yayınlanır** (Photon'un yaklaşımı). Böylece yeni koordinatör durumu zaten elinde tutar ve devir neredeyse bedava olur.

### 7.3 Host seçimi ve göçü algoritması

**Başlangıç:** Odayı ilk açan kişi koordinatördür (`joinSeq = 0`, `epoch = 1`).

**Hata tespiti** (SWIM ve Lifeguard'dan esinlenildi):
- Kontrol kanalında **1 sn** aralıkla heartbeat gönderilir.
- **3 sn** sessizlikte koordinatör "şüpheli" sayılır. 1–2 başka eşe "koordinatörü duyuyor musun?" diye sorulur (dolaylı yoklama).
- Kimse duymuyorsa koordinatör **5 sn**'de ölü ilan edilir.

**Halef seçimi** (oylama yok, deterministik):
1. Hayattaki üyeler arasında **en küçük `joinSeq`** sahibi yeni koordinatör olur.
2. Yeni koordinatör `epoch += 1` yapar ve tam bir durum anlık görüntüsü yayınlar.
3. Keşif kaydını kendi adresiyle günceller.

**Split-brain çözümü:**
- Daha yüksek `epoch` kazanır.
- Epoch'lar eşitse daha küçük `joinSeq`, o da eşitse daha küçük `PeerId` kazanır.
- Kaybeden geri çekilir ve kazananın durumunu kabul eder.

**Kesintisizlik:** Ses mesh'te aktığı için devir sırasında doğrudan çiftler kesinti yaşamaz. Yalnızca host üzerinden iletilen çiftlerde kısa bir kesinti olur ve bu çiftler yeni yola geçer.

> Zaman aşımı değerleri akıl yürütmeyle seçildi; hiçbir sesli sohbet uygulamasının yayımlanmış değeri bulunamadı. Faz 2'de gerçek ağlarda ayarlanacak.

### 7.4 "En iyi host" puanı (Faz 2)

İlk giren kişi koordinatör olarak başlar. 10–30 sn ölçümden sonra daha iyi bir adaya devredilebilir.

| Ölçüt | Ağırlık (başlangıç) |
|---|---|
| CGNAT arkasında değil | yüksek |
| Herkesle doğrudan bağlantı sayısı | yüksek |
| Ortalama RTT (düşük) | orta |
| Yükleme kapasitesi | orta |
| Kablolu bağlantı | düşük |

**Histerezis:** Aday, mevcut koordinatörü **%X'ten fazla, 30 sn'den uzun** süre geçerse devir yapılır. Bu, koordinatörün sürekli el değiştirmesini önler.

### 7.5 Bilinen tuzaklar (baştan testi yazılacak)

EOS ve Photon forumlarında görülen hatalar:
- "Yalnızca benden önce katılanları duyuyorum" (katılım sırası hatası).
- "Host ayrılınca eski sesler kalıyor" (eski konuşmacı temizliği).
- Eşzamanlı iki katılımda aynı `joinSeq`'in verilmesi.
- Koordinatör çıkarken yeni birinin katılması.

---

## 8. Oda keşfi ve davet

### 8.1 Davet biçimleri (aynı kimlik, üç biçim)

1. **Kod:** 8 karakter Crockford base32, `K7M2-QX9P` (~40 bit; belirsiz karakterler yok).
2. **Link:** `https://<alan-adı>/r/K7M2QX9P`. Uygulamayı `droc://join/K7M2QX9P` şemasıyla açar; WhatsApp ve Telegram'a temiz yapıştırılır.
3. **QR:** Aynı linkin QR kodu.

> Kod aynı zamanda erişim kontrolüdür. Güvenlik öncelik olmadığı için bu kabul edilebilir.

### 8.2 Keşif katmanları ("bu odanın şu anki koordinatörü kim?")

| Katman | Mekanizma | Not |
|---|---|---|
| **1. Birincil** | Cloudflare Worker + Durable Object (oda başına bir DO), **özel alan adı** | Ücretsiz: günde 100k istek, hibernasyon. **`pages.dev` kullanılmaz** (Kasım 2025'ten beri TR'de engelli) |
| **2. Sunucusuz** | pkarr kaydı (Mainline DHT): oda kodundan deterministik bir anahtar türetilir, koordinatörün iroh kimliği yayınlanır | Tasarım önerisi, test edilmedi; DHT yayılma gecikmesi ölçülmeli |
| **3. Son çare** | iroh ticket'ı elle kopyalanır | Uzun; ağ değişince geçersiz olur |

- Bir eş odaya bağlandıktan sonra yeniden bağlanma ve yeni gelenlerin sinyal mesajları **oda içi mesh üzerinden** yürür. Keşif yalnızca ilk temas içindir.
- Keşif adresleri de ayarlardan değiştirilebilir (ilke 5).

### 8.3 Katılım akışı

```mermaid
sequenceDiagram
  participant Y as Yeni eş
  participant D as Keşif (CF DO / pkarr)
  participant K as Koordinatör
  participant E as Diğer eşler
  Y->>D: room_id için koordinatörü sor
  D-->>Y: koordinatörün iroh NodeId + adres ipuçları
  Y->>K: QUIC bağlan + Hello{nick, sürüm}
  K-->>Y: Welcome{joinSeq, epoch, üye listesi}
  K->>E: MemberJoined{Y}
  Y->>E: doğrudan QUIC bağlan (hole punch)
  E-->>Y: ses datagramları
  Note over Y,E: bağlanamayan çift → K üzerinden iletim
```

---

## 9. Ses hattı

### 9.1 Gönderim zinciri

```
Mikrofon → WASAPI capture (48 kHz, f32, mono)
  → çerçeveleme FIFO (10 ms = 480 örnek)
  → Yüksek geçiren filtre
  → AEC3 (varsayılan KAPALI; "hoparlör kullanıyorum" seçeneğiyle açılır)
  → RNNoise (nnnoiseless)              [+10 ms ileri bakış]
  → AGC2 (limiter dahil)
  → VAD / kapı / bas-konuş
  → Opus encode (10 ms, ~48 kbps VBR)
  → başlık (seq, timestamp) → QUIC datagram → her eşe
```

### 9.2 Alım zinciri

```
QUIC datagram (eş başına)
  → jitter buffer (eş başına, uyarlanabilir)
  → Opus decode / PLC / FEC
  → eş başına ses düzeyi ve susturma
  → mixer (float) → limiter (−1 dBFS)
  → WASAPI playback
```

### 9.3 Codec (Opus)

| Parametre | Değer | Gerekçe |
|---|---|---|
| Kütüphane | libopus **1.6.1**, tüm istemcilerde aynı sürüm | DRED modeli 1.5 ile uyumsuz |
| Örnekleme / kanal | 48 kHz, mono | Mikrofon zaten mono; yeniden örnekleme yok |
| Uygulama modu | `VOIP` (varsayılan); "Ultra/LAN" profilinde `RESTRICTED_LOWDELAY` | Restricted modu SILK'i ve FEC'i kapatır |
| Çerçeve | **10 ms** (20 ms geri dönüş profili) | 20 ms'ye göre 10 ms kazanç, SILK/hibrit korunur |
| Bit hızı | **48 kbps VBR** (32–64 arası) | Tam bant konuşmanın tatlı noktası 28–40 kbps; 64–128 kbps israf ve FEC'i bozar |
| Karmaşıklık | 10 | Masaüstünde ucuz |
| In-band FEC | Açık; `PACKET_LOSS_PERC` = **ölçülen kayıp** | Değer 0 ise FEC hiçbir şey yapmaz |
| DTX | Kapalı | Gönderimi zaten VAD ve bas-konuş kesiyor |
| Decoder | Karmaşıklık ≥ 5, Deep PLC derlenmiş | Uyumluluk riski yok |
| DRED | Faz 3 | Daha büyük jitter buffer gerektirir |

**Profiller:**
- **Normal:** yukarıdaki değerler.
- **Ultra (LAN/temiz fiber):** `RESTRICTED_LOWDELAY`, 10 ms, FEC yok.
- **Güvenli (Mumble profili):** 20 ms, 40 kbps. Sürücü sorunlarında ya da kötü hatlarda kullanılır.

### 9.4 Jitter buffer

- **MVP:** Kendi yazdığımız küçük uyarlanabilir tampon (tincan'ın `jitter.rs`'inden başlanır).
  - Başlangıç 20 ms, minimum 10 ms, maksimum ~120 ms.
  - Hedef = p95 varış jitter'ı + 1 çerçeve; tampon yavaşça küçülür.
  - Kayıp paket (→ PLC/FEC) ile DTX sessizliği birbirinden ayrılır.
  - **Saat kayması telafisi** zorunlu (çerçeve atma/ekleme ya da hafif zaman esnetme).
- tincan'ın 60 ms varsayılanı **20–30 ms'ye indirilir**.
- **Faz 2:** `neteq` crate'i (WebRTC NetEq'in Rust portu) trait arkasında denenir.

**Şu anki uygulama (2026-12-01, `crates/jitter`):**
- Hedef paket sayısıyla tutuluyor: 2 / 1 / 12 paket, yani 10 ms'lik paketlerde 20 / 10 / 120 ms.
- **Hedef geç gelen paketle büyür, p95 ile değil.** Datagram başlığında zaman damgası yok, bu yüzden varış jitter'ı ölçülemiyor. Yerine şu kural var: çalma anı geçtikten sonra gelen her paket hedefi bir paket büyütür ve araya tek bir gizleme çerçevesi ekler. Bu çerçeve derinliği hemen artırır, sıra kaymaz.
- 5 sn boyunca geç paket gelmezse hedef bir paket küçülür.
- **Kayıp:** Sonraki paket elimizdeyse kayıp paket onun FEC kopyasından kurulur (`Frame::Recover`). Değilse PLC devreye girer.
- **Saat kayması:** Derinlik 0,5 sn boyunca hedefin 2 paketten fazla üstünde kalırsa bir paket atlanır. Gönderen yavaşsa tampon boşalır ve konuşma arasında yeniden senkronlanır.
- Ses hattının saati 10 ms. Eş başına bir PCM kuyruğu, 20 ms'lik paketleri iki tick'te çalar; böylece farklı profildeki eşler aynı odada konuşabilir.
- Hoparlör tamponu hedefi 30 ms. Windows'ta ses açıkken zamanlayıcı adımı 1 ms'ye çekiliyor (`timeBeginPeriod`); aksi hâlde tick'ler ~15,6 ms'de bir gelir.
- **Faz 2'de:** Başlığa 32 bit gönderim zaman damgası eklenip gerçek p95 hedefine geçilebilir.

### 9.5 İşletim sistemi ses G/Ç (Windows)

| Aşama | Karar |
|---|---|
| Faz 1 | **cpal 0.18**. cpal IAudioClient3 kullanmıyor (doğrulandı); bu yüzden ~10 ms motor periyodu |
| Faz 3 | `wasapi` crate'i ya da `windows-rs` ile **IAudioClient3 paylaşımlı düşük gecikme** (128–480 frame). Geri dönüş mekanizmalı |
| Her zaman | **Exclusive mod yok** (oyun sesini kilitler). `MATCH_FORMAT` ile 48 kHz float; MMCSS "Pro Audio" önceliği; periyot Opus çerçevesini tam bölmeli (480/240/160) |
| Uyarı | Bluetooth kulaklık 100–200 ms ekleyebilir; arayüz kablolu, USB ya da 2,4 GHz dongle önerir |

### 9.6 Ses işleme (DSP)

| İşlev | Varsayılan | Seçenekler |
|---|---|---|
| Gürültü bastırma | **RNNoise** (nnnoiseless 0.5, saf Rust, BSD-3) | "Güçlü": DeepFilterNet (+40 ms, Faz 3). İş parçacığı zaman sınırını kaçırırsa daha ucuz bastırıcıya otomatik geçiş |
| Yankı iptali | **Kapalı** (kulaklık) | sonora AEC3; render referansı son karışım |
| Kazanç | **sonora AGC2 açık** | – |
| VAD | RNNoise'un konuşma olasılığı + kapı (p > 0,6–0,8, 200–400 ms bekleme) | Silero VAD (Faz 3) |
| Klavye sesi | Kapı + bas-konuş (transient suppression yok) | – |

Bu katmanın tamamı `trait Processor` arkasında durur (ilke 8).

### 9.7 Gecikme bütçesi (tek yön, hedef)

| Aşama | Optimize (hedef) | Varsayılan ayarlı bir uygulama |
|---|---|---|
| Capture | 3–5 ms (IAudioClient3) / ~10 ms (cpal) | 10–15 ms |
| Çerçeve FIFO | 0–3 ms | 0–10 ms |
| DSP (RNNoise ileri bakış) | ~10 ms | ~10 ms |
| Opus algoritmik | 16,5 ms (10 ms VOIP) | 26,5 ms (20 ms) |
| Ağ | 5–20 ms (TR içi, doğrudan) | 10–60 ms |
| Jitter buffer | 10–30 ms (FEC açıksa +10) | 40–60 ms |
| Playback | 4–6 ms | 11–15 ms |
| **Toplam** | **~50–90 ms (tipik ~65)** | **~110–200 ms** |

**En büyük kaldıraçlar:** jitter buffer > çerçeve süresi > WASAPI periyodu > iletim yerine mix'ten kaçınmak > doğrudan mesh.

---

## 10. Protokol ve mesaj formatları

### 10.1 Ses datagramı

```
 0       1       2       3       4       5       6       7
+-------+-------+-------+-------+-------+-------+-------+-------+
| ver/fl|  stream_id    |   seq (u16)   |  timestamp (u32, örnek)|
+-------+-------+-------+-------+-------+-------+-------+-------+
| Opus payload ...                                              |
```

- `ver/fl`: protokol sürümü + bayraklar (VAD sonu, profil, iletilmiş paket).
- `stream_id`: Ses kaynağını belirtir. Host iletirken orijinal göndereni korumak için kullanılır.
- Konumsal ses (Faz 3) için bayrakta yer ayrılır.
- Toplam başlık ≤ 8 bayt.

### 10.2 Kontrol mesajları

Güvenilir stream üzerinden taşınır, postcard/serde ile serileştirilir. Mumble.proto'nun 27 mesaj tipi bir kontrol listesi olarak kullanıldı.

| Mesaj | Yön | İçerik |
|---|---|---|
| `Hello` | eş → koord. | sürüm, nick, yetenekler |
| `Welcome` | koord. → eş | joinSeq, epoch, RoomState anlık görüntüsü |
| `MemberJoined` / `MemberLeft` | koord. → herkes | üye |
| `StateUpdate` | koord. → herkes | mute/deafen/nick değişikliği, epoch |
| `PeerAddr` | koord. ↔ eş | yeni gelenin adres ipuçları (mesh kurulumu için) |
| `RelayRequest` | eş → koord. | "X'e doğrudan bağlanamıyorum, ilet" |
| `Heartbeat` | herkes | epoch, zaman damgası |
| `Probe` / `ProbeAck` | eş ↔ eş | dolaylı yoklama ("koordinatörü duyuyor musun?") |
| `CoordinatorClaim` | yeni koord. → herkes | epoch+1, tam anlık görüntü |
| `Chat` | eş → koord. → herkes | metin (Faz 2) |
| `Stats` | herkes | RTT, kayıp, jitter (host puanı için) |

- **Sürümleme:** `Hello` içinde protokol sürümü yer alır. Uyumsuz sürümde açık bir hata mesajı gösterilir.
- **Uyumluluk:** Mumble köprüsü istenirse Faz 3'te `Mumble.proto` prost ile ayrıca derlenir. Çekirdek protokol bu değildir.

---

## 11. Süreç modeli, arayüz ve kaynak kullanımı

### 11.1 Süreç modeli

```
droc.exe (motor)  ── her zaman açık, tepside, penceresiz
   ├─ ses iş parçacıkları (capture, playback; MMCSS)
   ├─ DSP + codec iş parçacığı
   ├─ ağ (tokio runtime, iroh)
   └─ arayüz penceresi: yalnızca açıldığında oluşturulur, kapatılınca YOK EDİLİR
```

Bu desen sayesinde oyun sırasında RAM yalnızca motorun ayak izine yaklaşır.

### 11.2 Arayüz

| Seçenek | Not |
|---|---|
| **Tauri 2** (seçilen, 2026-12-02) | Motor Rust, arayüz düz HTML/CSS/JS (npm yok). MIT/Apache, koşulsuz. Katkı ve genişletme en kolayı; kurulum ve güncelleme araçları hazır. Ölçüm: pencere açıkken boşta toplam **~75 MB** özel çalışma kümesi (WebView2 süreçleri dahil; paylaşılan bellekle toplanırsa ~340 MB görünür, yanıltıcıdır). |
| Slint (yazılım render) | İlk sürümde kullanıldı (~40 MB). Ücretsiz lisansı (royalty-free) atıf şartlı ve OSI açık kaynak değil; açık kaynak sürümü GPL-3. Bu yüzden bırakıldı. |
| iced | Hafif, MIT; arayüz Rust koduyla yazılır |
| egui | Daha kolay, ama GPU render'la ~100–135 MB |
| Electron | **Kullanılmaz.** Çok pencerede 400 MB'ı aşan ölçümler var; tepe sınırını bozar |

**Arayüz kavramları (Mumble'dan alındı):** ses sihirbazı, bas-konuş/VAD/sürekli modları, global kısayollar, konuşma göstergesi.

### 11.3 Kaynak bütçesi

| Kaynak | Hedef | Nasıl ölçülür |
|---|---|---|
| RAM (tipik) | ~200 MB | Görev Yöneticisi / `PrivateBytes`, 6 kişilik oda, 1 saat |
| RAM (tepe, kesin sınır) | **≤ 300 MB** | Aynı; pencere açık, 10 kişi, en kötü durum. Aşarsa sürüm çıkmaz |
| CPU (oyun sırasında) | ortalama ≤ %5, tepe ≤ %10 | 6 kişi, 2 konuşan, RNNoise açık |
| Exe boyutu | 8–20 MB (tahmin) | Release build |
| Açılış | < 1 sn | Soğuk başlangıç |

---

## 12. Depo ve kod yapısı

**Başlangıç noktası:** [tincan-cli](https://github.com/bilalyazicioglu/tincan-cli) (MIT) fork'lanır ya da modülleri ödünç alınır. Atıf korunur, yazara haber verilir.

Önerilen Cargo workspace:

```
uygulama/
├── Cargo.toml                  # workspace
├── MIMARI.md                   # bu belge
├── README.md / LICENSE (MIT OR Apache-2.0) / NOTICE (tincan atfı)
├── docs/
│   ├── adr/                    # karar kayıtları (ADR-001.md ...)
│   ├── protocol.md             # mesaj formatları
│   └── measurements/           # Faz 0 ve sonraki ölçüm sonuçları
├── crates/
│   ├── proto/                  # mesaj tipleri, datagram başlığı, serileştirme (no I/O)
│   ├── room/                   # RoomState, koordinatör mantığı, host seçimi/göçü
│   │                           #   (sans-IO: saf durum makinesi → kolay test)
│   ├── net/                    # iroh endpoint, yol seçimi, iletim, relay listesi
│   ├── discovery/              # CF Worker istemcisi, pkarr, ticket
│   ├── audio-io/               # trait AudioIo + cpal impl (+ ileride wasapi impl)
│   ├── audio-dsp/              # trait Processor: HPF, RNNoise, AGC2, AEC3, VAD
│   ├── codec/                  # Opus sarmalayıcı (opus 0.4), profiller
│   ├── jitter/                 # trait JitterBuffer: simple impl (+ neteq impl)
│   ├── mixer/                  # eş başına ses düzeyi, mix, limiter
│   ├── engine/                 # tüm parçaları birleştiren motor, komut/olay API'si
│   ├── hotkey/                 # global bas-konuş tuşu (GetAsyncKeyState okuma; kanca yok)
│   ├── app/                    # tepsi + Tauri penceresi (exe), arayüz ui/ altında
│   └── cli/                    # başsız istemci (test/ölçüm/bot), tincan mirası
├── tools/
│   ├── nat-probe/              # Faz 0: hole punching / RTT ölçüm aracı
│   └── loopback-latency/       # ses G/Ç gecikme ölçümü
├── relay/                      # iroh-relay dağıtım betikleri (Docker/systemd)
├── worker/                     # Cloudflare Worker + Durable Object (keşif)
└── tests/
    ├── e2e/                    # iki/üç gerçek iroh uç noktası + yerel relay
    └── migration/              # host göçü senaryoları
```

**Bağımlılık yönü** (döngü yok):

```
app → engine → {room, net, discovery, audio-io, audio-dsp, codec, jitter, mixer} → proto
```

- `room` ve `proto` ağdan ve sesten habersizdir (sans-IO). Host göçü mantığı bu yüzden zaman simülasyonuyla deterministik olarak test edilebilir.

**Mevcut durum (2026-12-01):** Bölme yapıldı, tüm testler geçiyor. Planlanandan farklı yerler:
- **Ses sözleşmesi `proto::audio`'da:** `SAMPLE_RATE`, `FRAME`, `FRAME_DURATION`, `Frame` (jitter → codec) ve `Incoming` (net → ses hattı) burada. Ses crate'leri birbirine değil yalnızca `proto`'ya bağımlı; çerçeve boyu tek yerden değişir.
- **Kontrol düzlemi `engine::net::control`'da kaldı:** `room` (durum) ile `net`'i (taşıma) birleştiren orkestrasyon olduğu için. `net` crate'i yalnızca `endpoint` ve `voice`'u (ses mesh'i) içerir.
- **`resample` `audio-io`'da:** Yalnızca cihaz hızını 48 kHz'e uydurmak için kullanılıyor.
- **`blip` (arayüz sesleri) ve `config` `engine`'de.**
- **Borç:** `room::auth` iroh'un `SecretKey` tipini kullanıyor, yani `room` tam sans-IO değil. Host göçü işinde (Faz 2) anahtar ham bayta çevrilecek.
- **Borç:** `engine` eski yolları (`engine::audio::codec`, `engine::auth` …) yeniden dışa aktarıyor; `cli` ve testler bu yüzden değişmedi. Yeni kod doğrudan alt crate'leri kullanmalı.
- **`engine::start`:** Oda açma/katılma ve sesi başlatma, ekrana bir şey yazmadan (pencere uygulaması kullanıyor). **Borç:** CLI hâlâ kendi kopyasını kullanıyor; adımların arasına terminal çıktısı serpiştirilmiş. CLI de bu modüle taşınmalı.

**Kod kuralları:**
- RT ses yolunda `unsafe` yalnızca FFI sınırında kullanılır; her kullanım yorumla gerekçelendirilir.
- RT iş parçacığında `Vec::push`, `Box::new`, `Mutex::lock`, `println!` yasak.
- `clippy -D warnings`, `cargo fmt`, CI'da Windows + Linux.
- LLM ile yazılan her parça, ajandan bağımsız testlerle doğrulanır (altın çıktı testleri).

---

## 13. Teknoloji yığını ve bağımlılıklar

Sürümler 2026-12 itibarıyla.

| Katman | Seçim | Durum / not | Yedek |
|---|---|---|---|
| Dil | **Rust** (stable) | – | – |
| Async | tokio | iroh gerektiriyor | – |
| Taşıma + NAT | **iroh 1.5** | 1.0: Haziran 2026 | str0m (yalnızca tarayıcı misafiri gerekirse) |
| Relay | **iroh-relay** (kendi sunucumuz) | Açık kaynak | n0 public (hız sınırlı) |
| Opus | **`opus` 0.4** → `opusic-sys` 0.7 (gömülü libopus 1.6.1, cmake ile derlenir) | Bakımlı; kullanımda (2026-12-01) | `opus-codec` 0.2. **`audiopus` kullanılmaz** (2021'den beri bakımsız; kaldırıldı) |
| Ses G/Ç | **cpal 0.18** | IAudioClient3 yok | `wasapi` 0.28 / `windows-rs` (Faz 3) |
| Gürültü bastırma | **nnnoiseless 0.5** | Saf Rust | DeepFilterNet (Faz 3) |
| AEC / AGC | **sonora 0.3** | Genç; trait arkasında | tonarino webrtc-audio-processing |
| Jitter | kendi tamponumuz | – | `neteq` 1.0.4 (Faz 2) |
| Halka tampon | **rtrb** | Kilitsiz, RT güvenli | ringbuf |
| Yeniden örnekleme | rubato | Yalnızca cihaz 48 kHz değilse | – |
| Serileştirme | serde + postcard | – | – |
| Keşif | Cloudflare Worker + DO; **pkarr 9** | – | iroh ticket |
| Arayüz | **Tauri 2** (WebView2; arayüz düz HTML/CSS/JS) | Kullanımda (2026-12-02) | iced |
| Güncelleme | Velopack | Faz 2 | – |
| İmza | SignPath Foundation (ücretsiz OSS) | Faz 2 | İlk aşamada imzasız |

**Kullanılmayacaklar ve nedenleri:**

| Bileşen | Neden kullanılmıyor |
|---|---|
| Electron | Tepe RAM sınırını aşıyor |
| webrtc-rs 0.17 | Geliştirmesi donduruldu |
| callme, iroh-roq | iroh 0.33/0.35'te kaldılar |
| audiopus | Bakımsız |
| Krisp, NVIDIA Broadcast | Kapalı kaynak |
| Mumble C++ kodu | Bkz. ADR-009 |

---

## 14. Varsayılan yapılandırma değerleri

| Parametre | Varsayılan | Aralık / not |
|---|---|---|
| Örnekleme / kanal | 48 kHz, mono, f32 | – |
| Opus çerçeve | 10 ms | 20 ms (güvenli profil) |
| Opus bit hızı | 48 kbps VBR | 32–64 |
| Opus modu | VOIP | Ultra: RESTRICTED_LOWDELAY |
| FEC | açık, kayıpla beslenir | Temiz hatta etkisiz |
| DTX | kapalı | – |
| Jitter başlangıç / min / maks | 20 / 10 / 120 ms | Hedef = p95 + 1 çerçeve |
| WASAPI periyodu | cihaz varsayılanı (cpal) | Faz 3: 240/480 frame |
| Gürültü bastırma | RNNoise açık | Kapalı / Güçlü |
| AEC3 | kapalı | "Hoparlör" seçeneği |
| AGC2 | açık | – |
| Çıkış limiteri | −1 dBFS | – |
| İletim modu | bas-konuş | VAD (p 0,6–0,8; bekleme 200–400 ms) / sürekli |
| Heartbeat / şüphe / ölü | 1 / 3 / 5 sn | Faz 2'de ayarlanacak |
| NAT keepalive | ≤ 15–25 sn | NAT zamanlayıcıları ~30 sn |
| Oda kodu | 8 karakter Crockford base32 | – |
| Maks. oda | 6 (Faz 1), 10 (Faz 2) | – |
| Relay listesi | [kendi relay'imiz, n0 public] | Ayarlardan düzenlenebilir |

---

## 15. Karar kaydı (ADR)

Her karar şu biçimde tutulur: **Bağlam → Karar → Sonuçlar → Durum.** Ayrıntılı ADR'ler `docs/adr/` altına taşınabilir.

| # | Karar | Gerekçe (özet) | Durum |
|---|---|---|---|
| ADR-001 | **Hibrit mesh**: ses doğrudan, host koordinatör + yedek iletici | En düşük gecikme; host'un yükleme hızına bağımlılık yok; göç kesintisiz | Kabul |
| ADR-002 | Host üzerinden **iletim, mix yok** (SFU-lite) | MCU fazladan codec gecikmesi ve CPU getiriyor | Kabul |
| ADR-003 | Taşıma: **iroh + QUIC datagram** (WebRTC değil) | Hole punching + relay + şifreleme tek pakette; SDP/DTLS/TURN karmaşıklığı yok | Kabul |
| ADR-004 | Opus **10 ms / 48 kbps VBR / mono / kayıpla beslenen FEC** | Gecikme ile kalite arasındaki denge; 64–128 kbps israf | Kabul |
| ADR-005 | **Exclusive WASAPI yok**; Faz 3'te IAudioClient3 paylaşımlı | Exclusive oyun sesini kilitler; kazancı abartılmış | Kabul |
| ADR-006 | Deterministik host seçimi: **en küçük joinSeq + epoch** | Küçük oda için konsensüs gereksiz; Photon/DirectPlay deseni | Kabul |
| ADR-007 | **Oda kimliği host'tan bağımsız** | Unity Relay'de kod host'la birlikte ölüyor; aynı hatayı tekrarlamamak | Kabul |
| ADR-008 | Arayüz: **tepside motor + gerektiğinde açılan pencere**; Tauri 2 (2026-12-02; Slint'ten geçildi: tamamen açık kaynak lisans, kolay genişletme); Electron yok | Tepe 300 MB sınırı (2026-12-01'de 50 MB hedefinden güncellendi) | Kabul (revize) |
| ADR-009 | **Mumble fork'lanmaz**; ayar ve tasarım referansı olarak kullanılır | 118k satır sunucu merkezli C++/Qt; upstream P2P'yi reddediyor; 30–60 GB derleme ortamı | Kabul |
| ADR-010 | **Mumble'ı otomatik araçlarla Rust'a çevirmek yok** | rust-anything C++/Qt desteklemiyor; "RAE" bulunamadı; LLM çeviricilerin 11/11'inde hata bulundu | Kabul |
| ADR-011 | **tincan tohum/referans** olarak kullanılır | MIT; iroh 1.x; aynı topoloji zaten uygulanmış | Kabul (Faz 0 ölçümüne bağlı) |
| ADR-012 | Tüm istemcilerde **libopus 1.6.1** sabitlenir | DRED modeli 1.5 ile uyumsuz | Kabul |
| ADR-013 | **DSCP/QoS işaretlemesi yapılmaz** | Windows yok sayıyor; yönetici izni gerekiyor; ISS'ler siliyor | Kabul |
| ADR-014 | Relay ve keşif adresleri **kullanıcı tarafından değiştirilebilir** | Engellenme riski (`pages.dev` örneği) | Kabul |
| ADR-015 | AEC3 **varsayılan kapalı** | Oyuncular kulaklık kullanıyor; gereksiz CPU ve risk | Kabul |
| ADR-016 | **Protokol `droc/control/2`**: oda kimliği anahtarı odaya kabul edilenlerle paylaşılır, halef aynı kimliği üstlenir | Davet kodu ve oda adı host'tan bağımsız kalsın (ADR-007), göç sunucusuz olsun; güvenlik önceliği düşük, odaya kabul edilen güvenilir sayılır | Kabul |
| ADR-017 | **NetEq yerine kendi jitter tamponumuz** (Faz 2 A/B) | Simülasyonda gecikmede eşit ya da daha iyi, gizleme oranında eşdeğer; protokolde RTP zaman damgası gerekmiyor | Kabul (gerçek hat izleriyle yeniden değerlendirilebilir) |

---

## 16. Test ve ölçüm stratejisi

### 16.1 Faz 0 ölçümleri (kod yazmadan önce)

| Ölçüm | Yöntem | Çıktı |
|---|---|---|
| Doğrudan bağlantı oranı | tincan'ı olduğu gibi (`npx tincan-cli host`) TT, Superonline, TurkNet, Vodafone ve Turkcell hatlarında çalıştırmak + `tools/nat-probe` | ISS × ISS doğrudan/relay tablosu |
| ISS'ler arası RTT | Aynı | RTT matrisi |
| Relay ve keşif erişilebilirliği | n0 relay, `dns.iroh.link`, Cloudflare, Nostr/MQTT | Erişilebilirlik listesi |
| Ses G/Ç gecikmesi | `tools/loopback-latency` (cpal) | Yön başına ms |
| RAM taban çizgisi | Mumble, tincan, Discord | MB tablosu |

Sonuçlar `docs/measurements/` altına tarihli olarak yazılır.

### 16.2 Otomatik testler

- **Birim testleri:** `proto` serileştirme, `jitter` (sentetik jitter/kayıp/saat kayması), `room` durum makinesi.
- **Deterministik simülasyon:** `room` crate'i sans-IO olduğu için sanal zamanla şu senaryolar test edilir: host çökmesi, ağ bölünmesi (split-brain), eşzamanlı katılım, çıkış sırasında katılım, flapping.
- **E2E:** İki ya da üç gerçek iroh uç noktası + yerel relay (tincan'ın test düzeneği).
- **Ağ bozma:** Linux `tc netem` ya da Windows `clumsy` ile %1/3/10 kayıp, 20/50 ms jitter.
- **Altın çıktı testleri:** Ödünç alınan algoritmalar (jitter mantığı, paket ayrıştırma) için referans çıktılar kaydedilir ve yeni kod bunlara karşı test edilir (rust-anything'in yöntemi).

### 16.3 Kalite kapıları (her sürümde)

- Ağızdan kulağa gecikme ≤ 90 ms (doğrudan, TR içi). Ölçüm: loopback + iki makine + osiloskop/ses kaydı yöntemi.
- RAM tepe ≤ 300 MB (kesin), tipik ~200 MB; CPU ortalama ≤ %5, tepe ≤ %10.
- Göç testi: koordinatör öldürülür, mesh sesi kesilmez, devir ≤ 5 sn.

---

## 17. Yol haritası

Süreler 1–2 deneyimli Rust geliştiricisi için **kaba tahminler**; 2–3 kat kayma olasılığını hesaba katın.

### Faz 0: Hemen + ölçüm (1–2 hafta)

- [x] Proje deposu ve ölçüm protokolü ([docs/measurements/](docs/measurements/)) hazırlandı (2026-12-01).
- [x] tincan v0.4.1 güvenlik açısından incelendi, derlendi ve testleri geçti (`third_party/`, git dışı) (2026-12-01).
- [x] Ölçüm araçları yazıldı: `tools/nat-probe` (reach/listen/dial) ve `tools/loopback-latency` ([tools/README.md](tools/README.md)) (2026-12-01).
- [ ] tincan'ı ve `nat-probe`'u farklı Türk ISS'lerinde çalıştırıp §16.1'deki ölçümleri yapmak.
- [ ] cpal loopback gecikmesi; Mumble, tincan ve Discord RAM ölçümü.
- [ ] nevar'ın yazarıyla iletişim (lisans ve olası iş birliği).
- [x] Proje adı: **droc** (kullanıcı kararı, 2026-12-02). Alan adı henüz seçilmedi.
- **Başarı ölçütü:** TR hole punching ve RTT tablosu, G/Ç gecikmesi ve RAM rakamları `docs/measurements/` içinde.

### Faz 1: tincan tohumlu MVP (6–10 hafta)

- [x] tincan v0.4.1 fork'landı ve ilk adımda `crates/engine` (motor) ile `crates/cli` (terminal arayüzü) olarak ikiye bölündü; 441 testin tamamı geçiyor (2026-12-01).
- [x] `engine` §12'deki küçük crate'lere bölündü: `proto`, `room`, `discovery`, `net`, `jitter`, `mixer`, `codec`, `audio-dsp`, `audio-io`; `engine` bunları birleştiren cephe, eski yollar yeniden dışa aktarımla korunuyor (2026-12-01). Ayrıntı ve kalan borçlar §12 "Mevcut durum" notunda.
- [x] `audiopus` yerine `opus` 0.4 (libopus 1.6.1; sürüm testle sabit). Derleme için cmake gerekiyor (README "Derleme") (2026-12-01).
- [x] Opus 10 ms / 48 kbps VBR / kayıpla beslenen FEC; "Güvenli" (20 ms/40 kbps) ve "Ultra" (RESTRICTED_LOWDELAY, FEC yok) profilleri; `--profile` ile seçilir. Kayıp oranı karşı taraftan geri bildirim olmadan QUIC istatistiklerinden ölçülür, en kötü bağlantı belirler. Testle doğrulandı: kayıp paketi FEC, salt gizlemeden (PLC) daha doğru kuruyor (2026-12-01).
- [x] Jitter hedefi 60 ms'den 20 ms'ye indi (10–120 ms arasında uyarlanır); saat kayması telafisi; Windows zamanlayıcısı ses açıkken 1 ms'ye çekiliyor. Ayrıntı §9.4 "Şu anki uygulama" (2026-12-01).
- [ ] Gerçek iki makinede dinleme testi: 10 ms profilde hoparlör tamponu (30 ms) cpal ile yetiyor mu, gecikme ölçümü (M4, loopback-latency).
- [x] sonora 0.3 ile HPF + AGC2 (açık) ve AEC3 seçeneği (kapalı; `--echo-cancel`). Sıra: HPF → AEC3 → RNNoise → AGC2. AGC2 kazancı yalnızca kendi VAD'i konuşmayı tanıdığında artırır (gerçek konuşma kaydıyla test edildi). Maliyet: tek çekirdeğin %0,43'ü, AEC3 açıkken %0,89'u (release, bu geliştirici PC'si) (2026-12-01).
- [x] Global bas-konuş (basılı tut): `crates/hotkey`, `--ptt-key Mouse4` gibi; tuş 10 ms'de bir `GetAsyncKeyState` ile okunur (kanca yok, tuş oyundan çalınmaz), bırakma gecikmesi 150 ms (`--ptt-release-ms`). Şimdilik yalnızca Windows. VAD, kişi bazında ses düzeyi/susturma ve konuşma göstergesi tincan'dan geliyor (2026-12-01).
- [x] Bas-konuş tuşu, ses profili, AGC, yankı iptali ve takma ad yapılandırma dosyasına kaydediliyor (pencere uygulaması, Ayarlar sekmesi). CLI şimdilik yalnızca bayrakları okuyor (2026-12-01).
- [x] Tepside motor + pencere (`crates/app`, `droc.exe`), Türkçe. 2026-12-02'de Slint'ten Tauri 2'ye taşındı (arayüz `crates/app/ui/`: düz HTML/CSS/JS, kullanıcı metinleri yalnızca `textContent` ile, sıkı CSP). Oda aç/katıl, kanallar, kişi başına ses düzeyi/susturma, konuşma göstergesi, sohbet, mikrofon/kulaklık, bağlantı durumu, ayarlar (bas-konuş tuşu, profil, AGC, yankı iptali, gürültü bastırma; yapılandırma dosyasına kaydedilir). Pencere kapatılınca tepside kalır. Ölçüm (Tauri): boşta pencere açıkken toplam ~75 MB özel çalışma kümesi, WebView2 dahil 7 süreç (release, 2026-12-02). Uçtan uca test: iki denetleyici gerçek ağda buluşuyor (`cargo test -p app -- --ignored`).
- [ ] İngilizce arayüz (ui/ altında basit bir çeviri tablosu).
- [ ] Gerçek kullanıcıyla pencere testi (bu geliştirici PC'sinde mikrofon yok; ses yolu pencere içinden denenmedi).
- [x] Değiştirilebilir relay listesi: `net::endpoint::RelayList` (kendi relay'lerimiz + isteğe bağlı n0 yedeği; iroh en yakınını ev relay'i seçer, keşif n0 pkarr ile sürer). Pencere uygulamasında Ayarlar → Relay sunucuları. Testler: farklı relay'lerdeki iki eş buluşuyor (yerel); gerçek iroh-relay 1.0.3 ikilisiyle, yalnızca kendi relay'iyle açılan odaya varsayılan ayarlı biri davet koduyla katılıyor (relay metrikleri: 3 istemci, 26 paket aktarıldı) (2026-12-02).
- [x] Kendi `iroh-relay`'imizin dağıtım dosyaları: `relay/` (yapılandırma, systemd servisi, Dockerfile, Türkçe kurulum rehberi). Yapılandırma gerçek ikiliyle okunarak doğrulandı (2026-12-02).
- [ ] Relay sunucusunun gerçekten kurulması: VPS (tercihen İstanbul) ve alan adı gerekiyor. Proje sahibinin kararı ve maliyeti.
- [ ] CLI'ya relay listesi (`--relays`); CLI şimdilik yalnızca tek relay'lik odaları (`--relay`) biliyor.
- [ ] Host'tan bağımsız oda kodu, link ve `droc://` şeması; Cloudflare Worker keşfi.
- [x] Koordinatör üzerinden iletim: doğrudan yolu olmayan (relay'den geçen ya da hiç bağlantısı olmayan) eşe ses, kontrol bağlantısı üzerinden koordinatöre de gönderilir; koordinatör karıştırmadan, yalnızca aynı kanaldaki üyelere aktarır (gönderen başına 1000 paket/sn sınırı). İki kopyadan önce gelen çalınır, jitter buffer çalınmış paketin geç kopyasını titreme saymaz. Zarf: `proto::forward` (9 bayt). Testler: doğrudan bağlanamayan iki eş koordinatör üzerinden konuşuyor; başka kanala ses sızmıyor (2026-12-02). Bedeli: yolu relay'li eşlere gönderende ve koordinatörde eş başına ~60 kbit/sn ek trafik.
- [ ] Koordinatör üzerinden iletimin gerçek hatlarda ölçülmesi (relay'li çiftlerde gecikme kazancı; Faz 0 ölçüm protokolüne eklenecek).
- [ ] Taşınabilir imzasız exe.
- **Başarı ölçütü:** 2–6 kişi, ≤ 90 ms, RAM tepe ≤ 300 MB, CPU ortalama ≤ %5.

### Faz 2: Dayanıklılık (6–10 hafta)

- [x] **Host göçü** (§7.3), 2026-12-02: `room::succession` (halef = katılım sırasında sonraki, bölünme kuralı epoch > sıra > kimlik, heartbeat 1/3/5 sn) + `engine::session` gözetmeni. Halef odanın kimlik anahtarını üstlenir: davet kodu ve oda adı değişmez, yeni gelenler odayı bulur; kanallar, susturma ve sohbet geçmişi korunur. Devir mesajı yoksa halef önce eski koordinatörü dolaylı yoklar (SWIM'in "şüphe" adımının sade hâli: tek bir üyenin bağlantı sorunu odayı bölmesin). Protokol `droc/control/2`. **Sınır:** ağ bölünmesinde (halef eski koordinatörü hiçbir yoldan duyamazken o yaşıyorsa) iki koordinatör oluşabilir; yeniden bağlananlar yüksek epoch'u seçer, eski koordinatördekiler onunla sürer.
- [x] "En iyi host" puanı + histerezis: üyeler 10 sn'de bir puan bildirir (zor NAT, doğrudan bağlantı oranı, gecikme); aday %25 daha iyi ve 30 sn öndeyse (20 sn ısınma) devredilir. Elle "Devret" de var. Odayı açan da artık iki uç nokta kullanır (oda kimliği + kişisel kimlik).
- [x] 10 kişilik oda; 7+ kişilik kanalda koordinatör dağıtıcıdır (konuşan tek kopya yollar, koordinatör karıştırmadan herkese iletir; `proto::forward::EVERYONE`).
- [x] CGNAT tespiti + Türkçe ipucu (`net::nat`): UDP engeli, CGNAT (modem WAN ≠ genel adres ya da 100.64/10), simetrik NAT, UPnP kapalı. UPnP/PCP/NAT-PMP ile port açmayı iroh zaten deniyor. **Sınır:** bazı modemler geçici eşlemeye cevap vermez; CGNAT "bilinmiyor" kalır (geliştirici PC'sinde de böyle).
- [x] `neteq` denemesi (`tools/jitter-ab`, aynı simüle ağ izinde A/B): bizim tampon gecikmede eşit ya da daha iyi (temiz 16/32 ms, orta 38/60, kötü 88/87, ani sıçrama 78/100), gizleme oranı neredeyse aynı. **Karar: kendi tamponumuzla devam**; NetEq'in sesi gerdirerek yumuşatması öznel dinlemeyle değerlendirilmedi. Gerçek hat izleriyle yeniden çalıştırılabilir.
- [x] Mainline DHT keşfi (ikinci katman, `net::dht`): aynı imzalı pkarr kaydı DHT'ye de yazılır ve oradan da aranır (n0'a ulaşılamazsa davet kodu/oda adı yine çalışır). Bu PC'den kayıt 11 sn'de bulundu.
- [x] Metin sohbeti (vardı); bağlantı kalitesi: kişi başına doğrudan/relay · ms, host üzerinden; ölçülen kayıp; ağ ipucu.
- [x] Göç için deterministik testler (`room::succession`, zaman simülasyonu) + E2E (`crates/engine/tests/migration.rs`: düzgün çıkış, ani kopuş, gönüllü devir; uygulamada gerçek ağda göç).
- [ ] Velopack güncellemesi; SignPath imzası başvurusu → **dağıtım tartışmasına bırakıldı** (Windows SmartScreen uyarısı, kurulum biçimi).
- **Başarı ölçütü:** Host çıkışında mesh sesi kesilmez (ses doğrudan eşler arasında akar); devir testlerde 1–3 sn. Gerçek kullanıcılarla ölçülmedi.

### Faz 3: Windows ince ayarı ve zenginleştirme (sürekli)

- [ ] IAudioClient3 yolu (`wasapi`/`windows-rs`), geri dönüşlü.
- [ ] DRED (tüm istemciler 1.6.1), DeepFilterNet "Güçlü" modu, Silero VAD.
- [ ] Ayrı stereo oyun/müzik paylaşımı (96–128 kbps).
- [ ] Overlay (enjeksiyonsuz), elle stereo konumlandırma; konumsal ses için paket alanı.
- [ ] Linux ve macOS.
- [ ] Talep olursa: str0m ile tarayıcı misafir linki, Mumble köprüsü (prost + `Mumble.proto`), isteğe bağlı P2P ekran paylaşımı.
- [ ] Talep olursa Mumble'a UPnP katkısı (issue #4049).

**Toplam:** Dayanıklı bir v1 için ~4–6 ay (tahmin).

---

## 18. Riskler ve azaltma yolları

| Risk | Etki | Olasılık | Azaltma |
|---|---|---|---|
| n0 relay ve DNS alan adlarının TR'de engellenmesi | Odalar kurulamaz | Orta | Kendi relay'imiz Faz 1'de; değiştirilebilir adres listesi; birden çok keşif katmanı |
| Keşif alan adının engellenmesi | Yeni katılım zorlaşır | Düşük–orta | pkarr/DHT ve ticket yedekleri; özel alan adı (`pages.dev` değil) |
| TR'de hole punching oranının beklenenden düşük çıkması | Çok relay, gecikme | Orta | Faz 0 ölçümü; host üzerinden iletim; İstanbul relay'i |
| Mesh yükleme sınırı (ADSL/VDSL, >6 kişi) | Kesilme | Orta | VAD/bas-konuş; Faz 2 forwarder modu; oda sınırı |
| Host göçünde hatalar (yeni mühendislik) | Oda dağılır | Orta | Sans-IO durum makinesi, deterministik simülasyon, §7.5 testleri |
| Genç bağımlılıklar (sonora, neteq, tincan) | Hata, bakım kesilmesi | Orta | Trait arkasında; yedek implementasyonlar; sürüm sabitleme |
| cpal'ın Windows gecikme sınırı | +~10 ms | Kesin | Faz 3'te IAudioClient3 yolu |
| QUIC tıkanıklık tamponlaması | Kayıpta gecikme sıçraması | Düşük | Düşük bit hızı; Faz 0'da ölçüm |
| Lisans ihlali (nevar lisanssız, Mumcord AGPL) | Hukuki | Düşük | nevar'dan izin almadan kod alınmaz; AGPL kod kullanılmaz |
| SmartScreen uyarıları | Benimsenme | Yüksek (başta) | Talimat; SignPath; itibar zamanla birikir |
| LLM ile yazılan kodda gizli hatalar | Kalite | Orta | Ajandan bağımsız altın çıktı testleri; insan incelemesi |
| Kapsam kayması (Discord klonuna dönüşme) | Gecikme ve RAM hedefleri bozulur | Orta | §2.2 hedef olmayanlar + ilke 10; bu belge |

---

## 19. Lisans, dağıtım ve topluluk

- **Proje lisansı:** MIT OR Apache-2.0 (tincan ve Rust ekosistemiyle uyumlu).
- **Atıflar:** tincan (MIT) için `NOTICE` dosyası; Opus, RNNoise ve sonora (BSD-3) lisans metinleri.
- **Arayüz kütüphanesi:** Tauri 2 (MIT OR Apache-2.0), koşulsuz. 2026-12-02'de Slint'ten geçildi; Slint'in ücretsiz lisansı atıf şartlıydı ve OSI açık kaynak değildi.
- **Kaçınılacaklar:** AGPL kod (Mumcord), lisanssız kod (nevar, izin alınmadan), GPL Ice/MySQL.
- **Mumble:** Kod alınmadığı için lisans yükü yok. Adı ürün adında kullanılmaz (BSD-3 onay yasağı maddesi).
- **Hukuki not** (hukuki tavsiye değildir): BTK'nın şebekeler üstü hizmet (OTT) yetkilendirme taslağındaki eşik **aylık 1 milyon kullanıcı**. Küçük, açık kaynak, P2P bir araç bu eşiğin çok altında. Merkezi bileşenler ise mahkeme kararıyla engellenebilir; bu da ilke 5'in gerekçesi.
- **Dağıtım:**
  - GitHub Releases üzerinden taşınabilir exe ve zip.
  - İsteğe bağlı olarak `npx`/winget/scoop.
  - Faz 2'de Velopack güncellemesi.
- **Topluluk:** Türkçe README ve rehberler; nevar ve tincan yazarlarıyla iletişim; Carillon gibi aynı yığını kullanan projelerle iş birliği.

---

## 20. Açık sorular

| # | Soru | Nasıl kapanacak |
|---|---|---|
| Q1 | Türk ISS'lerinde gerçek hole punching oranı ve RTT nedir? | Faz 0 ölçümü |
| Q2 | n0 relay, Cloudflare, Nostr ve MQTT TR'den erişilebilir mi? | Faz 0 ölçümü |
| Q3 | cpal ile gerçek G/Ç gecikmesi ne? IAudioClient3 ne kadar kazandırır? | `tools/loopback-latency` |
| Q4 | QUIC datagram ile ham UDP arasında gecikme farkı var mı? | Faz 0/1 karşılaştırması |
| Q5 | `neteq` crate'inin CPU/RAM maliyeti ve kalitesi nasıl? | Faz 2 A/B testi |
| Q6 | pkarr/DHT yayılma gecikmesi keşif için yeterince kısa mı? | Faz 2 ölçümü |
| Q7 | Heartbeat ve zaman aşımı değerleri (1/3/5 sn) gerçek ağlarda uygun mu? | Faz 2 ayarı |
| Q8 | nevar ile iş birliği mümkün mü? | Yazarla iletişim |
| Q9 | "RAE" nedir? (Hiçbir kaynakta bulunamadı.) | Kaynağın kullanıcıdan alınması |
| Q10 | Proje adı ve alan adı ne olacak? | **Ad: droc** (2026-12-02). Alan adı açık. |
| Q11 | Slint mi, iced mi, Tauri mi? | **Tauri seçildi** (kullanıcı kararı, 2026-12-02): kullanım ve genişletme kolaylığı, tamamen açık kaynak lisans. Boşta ~75 MB (WebView2 dahil). |

---

## 21. Sözlük

| Terim | Açıklama |
|---|---|
| **Mesh** | Her katılımcının her katılımcıya doğrudan bağlandığı topoloji |
| **Koordinatör / host** | Oda durumunu tutan ve gerektiğinde ses ileten katılımcı; sunucu değil |
| **SFU / SFU-lite** | Paketleri çözmeden ileten aracı |
| **MCU** | Sesleri çözüp karıştıran ve yeniden kodlayan aracı (kullanılmıyor) |
| **NAT / CGNAT** | Adres çevirisi; CGNAT, ISS düzeyinde paylaşımlı IP (doğrudan bağlantıyı zorlaştırır) |
| **Hole punching** | İki NAT arkasındaki cihazın doğrudan bağlantı kurma tekniği |
| **Relay** | Doğrudan bağlantı kurulamadığında paketleri aktaran sunucu |
| **iroh** | QUIC tabanlı, hole punching ve relay içeren Rust P2P kütüphanesi |
| **QUIC datagram** | QUIC içinde güvenilmez (yeniden iletilmeyen) paket; ses için uygun |
| **Opus** | Açık, düşük gecikmeli ses codec'i |
| **FEC / PLC / DRED** | Kayıp telafisi: ileri hata düzeltme / kayıp gizleme / derin yedeklilik |
| **Jitter buffer** | Düzensiz gelen paketleri sıraya dizen tampon |
| **WASAPI / IAudioClient3** | Windows ses API'si / düşük gecikmeli paylaşımlı mod arayüzü |
| **RNNoise / AEC3 / AGC2 / VAD** | Gürültü bastırma / yankı iptali / otomatik kazanç / ses aktivitesi tespiti |
| **Epoch** | Her koordinatör değişiminde artan sayaç; split-brain'i çözer |
| **joinSeq** | Katılım sıra numarası; halef seçiminde kullanılır |
| **Split-brain** | İki eşin aynı anda kendini koordinatör sanması |
| **pkarr / Mainline DHT** | BitTorrent DHT üzerinde imzalı kayıt yayınlama; sunucusuz keşif |
| **Sans-IO** | Ağ ve zamandan bağımsız yazılmış, saf durum makinesi kodu (kolay test) |
| **ADR** | Architecture Decision Record, mimari karar kaydı |

---

*Bu belge yaşayan bir belgedir. Her faz sonunda ölçüm sonuçlarıyla güncellenmeli; ilke, hedef ya da ADR değişikliği gerekçesiyle kaydedilmelidir.*
