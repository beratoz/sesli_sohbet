# Faz 0 ölçüm araçları

Kod yazmaya başlamadan önce gerçek Türk ISS hatlarında ölçüm yapmak için iki küçük araç var (MIMARI.md §16.1). Protokol ve sonuç tabloları [docs/measurements/](../docs/measurements/) altında.

## Derleme

```powershell
cargo build --release -p nat-probe -p loopback-latency
```

Yalnızca bu iki aracı derlemek cmake gerektirmez. Tüm çalışma alanı için ana [README](../README.md#derleme)'ye bakın.

Çıktılar `target\release\nat-probe.exe` ve `target\release\loopback-latency.exe`. Gönüllülere bu iki exe'yi göndermeniz yeterli; onların Rust kurmasına gerek yok.

## nat-probe

### 1. Ağ raporu (tek kişi)

```powershell
.\nat-probe.exe reach --isp "TurkTelekom-fiber"
```

- **Relay bağlantısı:** n0 relay'lerine ulaşılabiliyor mu?
- **UDP IPv4 / IPv6:** UDP çalışıyor mu? IPv6 var mı?
- **Simetrik NAT:** "evet" ise doğrudan bağlantı zorlaşır.
- **CGNAT:** Modem arayüzündeki WAN IP'sini `--wan-ip 1.2.3.4` ile verirseniz CGNAT olup olmadığı tespit edilir. IP'nin kendisi hiçbir yere kaydedilmez.
- **Relay gecikmeleri:** Frankfurt (`euc1`) genellikle en yakın relay.
- **Servis erişilebilirliği:** `dns.iroh.link`, n0 relay'i ve Cloudflare'a erişilebiliyor mu?

### 2. Çift testi (iki kişi)

A tarafı:

```powershell
.\nat-probe.exe listen
```

A, ekranda çıkan 64 karakterlik bileti B'ye gönderir. B tarafı:

```powershell
.\nat-probe.exe dial <BİLET> --isp "Superonline-fiber" --peer-isp "TurkTelekom-fiber" --link kablo --duration 60
```

Konuşma temposunda paket gönderilir: 10 ms aralık, 48 kbps Opus büyüklüğünde, 68 bayt. Araç şunları raporlar:
- Bağlantı süresi ve **doğrudan yola geçiş süresi**
- Zamanın yüzde kaçında yolun doğrudan olduğu
- Doğrudan ve relay yolları için ayrı ayrı RTT p50/p95/p99 ve jitter
- Paket kaybı

Sonunda `sonuclar.md`'ye yapıştırılacak hazır bir tablo satırı basılır. Her iki komut da bir JSON dosyası yazar. JSON'larda IP adresi bulunmaz.

**Ek seçenekler:**
- `--frame-ms 20 --kbps 40`: Mumble profilini benzetir.
- `--relay https://relay.ornek.com`: Kendi relay'imizi test eder. Bu seçenek her komutta kullanılabilir.

## loopback-latency

Kulaklığı ya da hoparlörü mikrofonun yanına koyun (en iyisi bir loopback kablosu). Ortam sessiz olsun.

```powershell
.\loopback-latency.exe --note "HyperX Cloud USB"
```

Araç 20 kez kısa bir "chirp" çalar ve mikrofondan geri geldiği anı bulur. Sonuç **uygulamadan uygulamaya gidiş-dönüş** gecikmesidir: çıkış tamponu + ses motoru + sürücü + DAC/ADC + giriş tamponu. Doğruluğu yaklaşık ±1 cihaz periyodu. Şu an yalnızca cpal ile WASAPI paylaşımlı modu ölçüyor. Faz 3'teki IAudioClient3 yolu da buna eklenecek.

## Güvenlik ve gizlilik

- IP adresi kaydedilmez. CGNAT tespiti için verilen WAN IP yalnızca bellekte karşılaştırılır.
- `listen` yalnızca bu araca özel ALPN'li (`uygulama/nat-probe/0`) bağlantıları kabul eder ve gelen datagramları geri yansıtır. Başka hiçbir işlem yapmaz; dosya ya da komut çalıştırmaz.
- Bilet, bir iroh genel anahtarıdır (EndpointId). Program kapanınca geçersiz olur.

## jitter-ab

Bizim jitter tamponumuzu WebRTC NetEq'in Rust portuyla aynı simüle ağ izinde karşılaştırır (ortalama tampon gecikmesi ve kayıp gizleme oranı; dört ağ profili, üç tohum). Sonuçlar ve karar: MIMARI.md Faz 2 ve ADR-017.

```powershell
cargo run --release -p jitter-ab
```
