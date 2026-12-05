# droc

Arkadaş grupları için açık kaynaklı, sunucusuz, düşük gecikmeli ve hafif bir sesli sohbet uygulaması. Odayı ilk açan kişi koordinatör (host) olur, ses ise katılımcılar arasında doğrudan akar.

> **Durum:** Faz 1 ve Faz 2 kodlaması tamamlandı (host göçü, 10 kişilik oda, CGNAT ipuçları, DHT keşfi). Pencere uygulaması denenebilir durumda, ama gerçek kullanıcılarla henüz test edilmedi. Sıradaki adım: dağıtım (kurulum ve imza).

## Belgeler

| Belge | İçerik |
|---|---|
| [MIMARI.md](MIMARI.md) | Amaç, ilkeler, mimari, kararlar, yol haritası (**önce bunu okuyun**) |
| [docs/measurements/](docs/measurements/) | Faz 0 ölçüm protokolü ve sonuçları |
| [relay/](relay/) | Kendi relay sunucumuzu kurma rehberi (iroh-relay) |
| [SECURITY.md](SECURITY.md) | Güvenlik modeli, bulunan ve kapatılan açıklar, bilinen sınırlar |
| [reports/](reports/) | Mimariyi besleyen araştırma raporları |

## Kurulum

1. GitHub'daki **Releases** sayfasından `droc_..._x64-setup.exe` dosyasını indirip çalıştırın. Yönetici izni istemez; yalnızca sizin kullanıcınıza kurulur.
2. Windows **"Windows bilgisayarınızı korudu"** uyarısı gösterirse **Ek bilgi → Yine de çalıştır** deyin. Uyarı, kurulum dosyası henüz dijital olarak imzalanmadığı için çıkar.
3. Kurulumdan sonra droc tepside (saatin yanında) çalışır; simgeye tıklayınca pencere açılır.

Yeni sürüm yayımlamak (geliştiriciler için): `git tag v0.1.0 && git push origin v0.1.0`. GitHub Actions kurulum dosyasını üretip Release'e ekler (`.github/workflows/release.yml`).

## Derleme

Gereksinimler:
- Rust 1.91+ (stable)
- Windows'ta Visual Studio Build Tools (C++ derleyicisi)
- **cmake**: Opus kütüphanesi (libopus 1.6.1) kaynaktan derlenir.
  - Kurulum: `winget install Kitware.CMake` ya da Visual Studio Installer'da "C++ CMake tools for Windows" bileşeni.
  - cmake PATH'te değilse yolunu `CMAKE` ortam değişkeniyle verin.

```powershell
$env:CMAKE = "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe"
```

Ardından derleyip testleri çalıştırın:

```powershell
cargo build --release
```

```powershell
cargo test --workspace
```

## Deneme (pencere uygulaması)

```powershell
.\target\release\droc.exe
```

- **Oda açma:** Takma adını yaz, "Oda aç"a bas. Bir oda adı verirsen parola üretilir; arkadaşların ad + parola ile katılır. Ad vermezsen bir davet kodu çıkar. Bilgiyi "Kopyala" ile paylaş.
- **Katılma:** Davet kodunu ya da oda adını yaz (adla katılıyorsan parolasını da), "Katıl"a bas.
- Odaya girince "genel" kanalına otomatik katılırsın. Başka kanala geçmek için kanal adına tıkla.
- Her kişinin ses düzeyini kaydırıcıyla ayarlayabilir, "Sustur" ile kapatabilirsin.
- **Ayarlar** sekmesi: bas-konuş tuşu (ör. `Mouse4`), susturma tuşu (her basışta mikrofonu kapatır ya da açar; ör. `Pause`), ses profili, gürültü bastırma, otomatik kazanç, yankı iptali. "Kaydet ve uygula" ile kalıcı olur.
- Pencereyi kapatınca uygulama tepside çalışmaya devam eder. Tepsi simgesine tıklayınca pencere geri gelir; çıkmak için tepsi menüsünde "Çıkış"ı seç.

## Deneme (terminal istemcisi)

Terminal istemcisi de çalışır (tincan'ın arayüzü; test ve ölçüm için).

Odayı açmak için:

```powershell
.\target\release\droc-cli.exe host
```

Ekrandaki davet koduyla katılmak için:

```powershell
.\target\release\droc-cli.exe join <DAVET-KODU>
```

Ses seçenekleri:

| Seçenek | Ne yapar |
|---|---|
| `--ptt-key Mouse4` | Global bas-konuş: tuşu basılı tuttuğunuz sürece mikrofon açık. Oyun odaktayken de çalışır. Örnek tuşlar: `Mouse4`, `Mouse5`, `F13`, `CapsLock`, `V`. Şimdilik yalnızca Windows'ta. |
| `--ptt-release-ms 150` | Tuş bırakıldıktan sonra mikrofonun açık kalma süresi |
| `--profile normal` | `normal` (10 ms, 48 kbps), `ultra` (LAN, en düşük gecikme) ya da `guvenli` (20 ms, 40 kbps; kötü hatlar için) |
| `--echo-cancel` | Kulaklık yerine hoparlör kullanıyorsanız yankı iptali |
| `--no-agc` | Otomatik mikrofon kazancını kapatır |

Oyun yönetici olarak çalışıyorsa ve bas-konuş tuşu tepki vermiyorsa, bu programı da yönetici olarak çalıştırın.

## Yol haritası (özet)

- **Faz 0:** Türk ISS hatlarında bağlantı, gecikme ve RAM ölçümü (şu an buradayız).
- **Faz 1:** tincan tohumlu MVP: 2–6 kişi, ≤ 90 ms, RAM tepe ≤ 300 MB.
- **Faz 2:** Host göçü, 10 kişiye kadar oda, dayanıklılık (kodlandı; gerçek kullanıcı testi bekliyor).
- **Faz 3:** Windows düşük gecikme ince ayarı ve ek özellikler.

Ayrıntılar: [MIMARI.md §17](MIMARI.md#17-yol-haritası).

## Lisans

İsteğinize göre [MIT](LICENSE-MIT) ya da [Apache 2.0](LICENSE-APACHE) lisansıyla kullanabilirsiniz.

droc, başka açık kaynak projelerin kodunu ve kütüphanelerini de içerir; kaynaklar ve lisans metinleri [NOTICE](NOTICE) dosyasında.
