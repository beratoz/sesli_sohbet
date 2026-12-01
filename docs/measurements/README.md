# Faz 0 ölçüm protokolü

**Amaç:** Kod yazmadan önce projenin en büyük belirsizliklerini gerçek verilerle kapatmak. Bunlar MIMARI.md §16.1 ve §20'deki açık sorular Q1–Q4. Türkiye'ye özgü NAT, RTT ve relay erişilebilirliği verisi kamuya açık kaynaklarda **yok**.

## Ne ölçüyoruz?

| # | Ölçüm | Araç | Açık soru |
|---|---|---|---|
| M1 | ISS'ler arası **doğrudan bağlantı oranı** (hole punching) | `tools/nat-probe`, tincan | Q1 |
| M2 | ISS'ler arası **RTT** (doğrudan ve relay üzerinden) | `tools/nat-probe` | Q1 |
| M3 | Dış servislerin TR'den **erişilebilirliği** | `tools/nat-probe reach` | Q2 |
| M4 | Windows **ses G/Ç gecikmesi** (cpal) | `tools/loopback-latency` | Q3 |
| M5 | **RAM taban çizgisi**: Mumble, tincan, Discord | Görev Yöneticisi | – |
| M6 | Öznel ses kalitesi ve gecikme hissi (tincan, Mumble) | Arkadaş grubu | – |

## Kimlerle?

Her satır için en az bir gönüllü hedefleniyor:

| ISS | Bağlantı | Gönüllü |
|---|---|---|
| Türk Telekom | Fiber / VDSL | |
| Superonline (Turkcell) | Fiber | |
| TurkNet | Fiber / VDSL | |
| Vodafone Net | Fiber / VDSL | |
| Mobil (Turkcell / Vodafone / Türk Telekom) | Telefon hotspot | |

Mümkünse her gönüllü önce **kablolu**, sonra **Wi-Fi** ile ölçsün.

## Adımlar

1. **M3, erişilebilirlik:** Her gönüllü `nat-probe reach` komutunu çalıştırır. Bu adım tek kişiyle yapılabilir.
2. **M1/M2, çift testleri:** Gönüllülerin her biri birbiriyle eşleşir. Biri `nat-probe listen` çalıştırıp çıkan bileti paylaşır, diğeri `nat-probe dial <bilet>` çalıştırır. Araç bağlantının doğrudan mı relay üzerinden mi olduğunu ve RTT dağılımını yazar.
3. **tincan sahada:** Aynı çiftler tincan ile 10–15 dakika konuşur. Öznel kalite ve RAM not edilir.
4. **M4:** `loopback-latency` aracı, kulaklık mikrofonu kulaklığın yanına konarak (ya da bir loopback kablosuyla) çalıştırılır.
5. **M5:** Görev Yöneticisi → Ayrıntılar → "Bellek (aktif özel çalışma kümesi)". Değer, 6 kişilik ya da mümkün olan en büyük odada 10 dakika sonra okunur.

Sonuçlar [sonuclar.md](sonuclar.md) dosyasına işlenir. Araçların ürettiği ham JSON dosyaları `raw/` altına konur (git'e eklenmez).

## Gizlilik

- Araçlar **IP adresi kaydetmez ve paylaşmaz.** Yalnızca ISS adı (gönüllünün kendi yazdığı), bağlantı türü, doğrudan/relay bilgisi, RTT ve CGNAT tespiti (evet/hayır) tutulur.
- iroh biletleri geçicidir. Ölçüm bitince geçersiz olurlar.
