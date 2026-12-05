# droc güvenlik notları

Son inceleme: 2026-12-05 (v0.1.1). Bu belge droc'un neye karşı korunduğunu, incelemede bulunup kapatılan açıkları, bilinen sınırları ve kullanıcıya önerileri anlatır.

## Güven modeli

- **Odaya kabul edilen herkes güvenilir sayılır.** Arkadaş grubu için tasarlandı. Davet kodunu, ya da oda adı ile parolasını bilen kişi odaya girebilir.
- **Davet kodu ve parola birer anahtardır.** Yalnızca güvendiğiniz kişilerle, özelden paylaşın. Herkese açık bir yere yazmayın.
- Ses ve sohbet uçtan uca şifreli bağlantılarla (QUIC/TLS 1.3) taşınır. Relay sunucuları ve koordinatör paketleri iletir ama içlerini okuyamaz. Koordinatör sohbeti sıralamak için görür.

## Dışarıdan erişilebilen yüzey

| Ne | Kim bağlanabilir | Koruma |
|---|---|---|
| Kontrol bağlantısı (oda uç noktası) | Oda kimliğini bilen herkes bağlantı açabilir | Odaya girmek için Argon2id ile güçlendirilmiş anahtardan türetilen kanıt (MAC) gerekir. Kimliği doğrulanmamış en fazla 32 bağlantı aynı anda bekleyebilir ve her biri 10 sn içinde kanıtını sunmazsa düşürülür. Mesajlar en fazla 64 KB. |
| Ses bağlantısı (kişisel uç nokta) | Kişisel kimliğinizi bilen herkes bağlantı açabilir | **Yalnızca kanaldaki üyeler kabul edilir.** Üye olmayana ses gönderilmez, ondan gelen ses çalınmaz. |
| Koordinatör üzerinden iletim | Yalnızca odaya kabul edilmiş üyeler | Yalnızca aynı kanaldaki üyeler arasında iletilir. Gönderen başına saniyede en fazla 1000 paket. |
| Mesaj içeriği (sohbet, adlar) | Odadaki üyeler | Uzunluk sınırı, kontrol karakteri temizliği. Arayüz metni HTML olarak değil düz metin olarak gösterir; sıkı CSP ile betik ve dış kaynak yüklenemez. |

## Bu incelemede bulunup kapatılanlar

1. **Ses bağlantılarında üyelik kontrolü yoktu (yüksek).** Kişisel kimliğinizi bilen biri, örneğin odadan çıkmış eski bir üye, ses bağlantısı açıp hem sesinizi dinleyebilir hem hoparlörünüze ses çaldırabilirdi. Artık yalnızca kanal üyeleri kabul ediliyor; gönderimde ve alımda da ayrıca kontrol var. Test: `a_stranger_can_neither_listen_nor_speak`.
2. **Kontrol bağlantısında el sıkışma sınırı yoktu (orta).** Bağlantı açıp hiçbir şey göndermeyen biri odayı açanın kaynaklarını tüketebilirdi (DoS). Artık 10 sn zaman aşımı ve en fazla 32 bekleyen bağlantı sınırı var.
3. **Bağımlılıklarda 34 bilinen açık (RustSec).** Etkilenenler: DNS (hickory), TLS (rustls, webpki), h2, url, tokio, curve25519. Hepsi yamalı sürümlere güncellendi; tarama sonucu 0 açık. Her sürümde tarama otomatik çalışıyor (`.github/workflows/release.yml`).
4. **Kapanan odanın adresi DHT'de kalıyordu (düşük).** Oda kapanınca adres kaydı yalnızca n0'dan siliniyor, BitTorrent DHT'de saatlerce kalıyordu; odayı sonradan arayan kişi 30 sn bekliyordu. Artık DHT'deki kayıt da boş kayıtla değiştiriliyor.

Daha önceki adımlarda yapılanlar: yeni eklenen her bağımlılığın derleme betiği ağ ve süreç çağrısı açısından denetlendi; arayüzde XSS koruması kuruldu; commit geçmişinde gizli ya da kişisel bilgi olmadığı doğrulandı (yazar e-postası GitHub'ın gizli adresi).

## Bilinen sınırlar

- **Odadan atma (kick) yok.** Odaya giren kötü niyetli birini çıkaramazsınız. O zaman yeni bir oda açın, yeni kodu yalnızca güvendiklerinizle paylaşın.
- **Odaya kabul edilen herkes koordinatör olabilir.** Host göçü için odanın kimlik anahtarı üyelerle paylaşılıyor (ADR-016). Kötü niyetli bir üye odayı bozabilir.
- **Kurulum dosyası imzasız.** İndirdiğiniz dosyanın değiştirilmediğini, GitHub sürüm sayfasındaki SHA-256 özetiyle karşılaştırarak doğrulayabilirsiniz: `Get-FileHash .\droc_..._setup.exe`. İmza (SignPath ya da Microsoft Store) ileride planlanıyor.
- **UPnP:** Modeminiz izin veriyorsa droc doğrudan bağlantı için modemde bir UDP portu açar (iroh'un standart davranışı). O port yalnızca droc'un şifreli bağlantılarını kabul eder.
- **Kalan uyarılar:** cargo-audit "bakımı bırakılmış" ya da "belirli kullanımda güvensiz" uyarıları veriyor (heapless 0.7, chrono, paste, proc-macro-error, atomic-polyfill; glib yalnızca Linux'ta). Bilinen açık değiller; sorunlu yapılar droc'un yolunda kullanılmıyor.
- **Bağımsız bir güvenlik denetimi yapılmadı.** Bu inceleme geliştirme sırasında yapıldı, profesyonel bir sızma testi değil.

## Kullanıcıya öneriler

- Windows güvenlik duvarı izin sorduğunda, mümkünse yalnızca **Özel ağlar** için izin verin (kafe ya da otel gibi genel ağlarda değil).
- Davet kodunu ve parolayı herkese açık yerlere yazmayın.
- Kurulum dosyasını yalnızca resmî GitHub sürüm sayfasından indirin.

## Depo sahibi için (depo herkese açılmadan önce)

- GitHub hesabında iki aşamalı doğrulamayı (2FA) açın.
- `main` dalına koruma kuralı ekleyin: zorla gönderme kapalı, değişiklikler PR ile.
- Settings → Actions → General: "Workflow permissions" varsayılanını **Read** yapın (sürüm iş akışı kendi iznini zaten istiyor).
- Secret scanning ve push protection özelliklerini açın (Settings → Code security; herkese açık depolarda ücretsiz).

## Açık bildirmek

Bir güvenlik açığı bulursanız herkese açık bir issue yerine GitHub'ın **Security → Report a vulnerability** (özel bildirim) özelliğini kullanın.
