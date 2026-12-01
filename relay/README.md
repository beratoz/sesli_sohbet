# Kendi relay sunucumuz (iroh-relay)

## Relay ne işe yarar?

Ses normalde katılımcılar arasında **doğrudan** akar. Bazı ağlarda doğrudan bağlantı kurulamaz: CGNAT, simetrik NAT ya da UDP'yi engelleyen ağlar. O zaman ses bir **relay** sunucusu üzerinden taşınır. Relay sesi çözmez ve okuyamaz; şifreli paketleri bir uçtan öbürüne aktarır.

Uygulama varsayılan olarak n0'ın genel relay'lerini kullanır. En yakını Frankfurt'ta, Türkiye'den ~40–50 ms uzakta. Kendi relay'imizin üç faydası var (MIMARI.md §6):

- **Gecikme:** İstanbul'da bir sunucu, Frankfurt'a göre relay'li çiftlerde ~20–40 ms kazandırır.
- **Bağımsızlık:** n0'ın sunucularına erişim kesilirse odalar yine kurulur.
- **Hız sınırı yok:** n0'ın genel relay'leri hız sınırlıdır.

Relay'i bir kişinin kurması yeter. Adresini arkadaşlar Ayarlar'a yazar. Listede birden fazla relay olabilir; uygulama en yakınını kendisi seçer, ulaşamazsa n0'a düşer.

## Gerekenler

| | |
|---|---|
| Sunucu | Herhangi bir Linux VPS. 1 vCPU ve 512 MB RAM fazlasıyla yeter (relay birkaç on MB kullanır). Tercihen İstanbul'da. |
| Alan adı | Örn. `relay.ornekalan.com`. **`pages.dev` gibi Türkiye'de engellenen alan adları kullanılmamalı.** |
| DNS | Alan adının A (ve varsa AAAA) kaydı sunucunun IP'sini göstermeli. |
| Portlar | TCP 80 (sertifika ve kontrol), TCP 443 (relay), UDP 7842 (QUIC adres keşfi) |
| Bant genişliği | Tamamen relay'den geçen 5 kişilik bir oda ≈ 1,2 Mbit/sn giriş + 1,2 Mbit/sn çıkış (kişi başı ~60 kbit/sn, her konuşan dört kopya). Ayda birkaç GB. |

## Kurulum (systemd)

1. **iroh-relay'i kurun.** Uygulamanın kullandığı iroh ile aynı sürümü kullanın:

   ```sh
   sudo apt install -y build-essential curl
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
   . "$HOME/.cargo/env"
   cargo install iroh-relay --version 1.0.3 --locked --features server
   sudo install -m 755 ~/.cargo/bin/iroh-relay /usr/local/bin/iroh-relay
   ```

2. **Yapılandırmayı kopyalayın.** `hostname` ve `contact` satırlarını kendi alan adınız ve e-postanızla değiştirin:

   ```sh
   sudo mkdir -p /etc/iroh-relay
   sudo cp iroh-relay.toml /etc/iroh-relay/iroh-relay.toml
   sudo nano /etc/iroh-relay/iroh-relay.toml
   ```

3. **Servisi kurun ve başlatın:**

   ```sh
   sudo cp iroh-relay.service /etc/systemd/system/
   sudo systemctl daemon-reload
   sudo systemctl enable --now iroh-relay
   sudo journalctl -u iroh-relay -f
   ```

   İlk açılışta sertifika Let's Encrypt'ten alınır; bu bir dakika kadar sürebilir. Sertifika kendiliğinden yenilenir.

4. **Güvenlik duvarı** (ufw kullanıyorsanız):

   ```sh
   sudo ufw allow 80/tcp
   sudo ufw allow 443/tcp
   sudo ufw allow 7842/udp
   ```

   Bulut sağlayıcının kendi güvenlik duvarında da aynı portları açın.

## Docker ile

```sh
docker build -t iroh-relay relay/
docker run -d --name iroh-relay --restart unless-stopped \
  -p 80:80 -p 443:443 -p 7842:7842/udp \
  -v /etc/iroh-relay:/etc/iroh-relay:ro \
  -v iroh-relay-certs:/var/lib/iroh-relay/certs \
  iroh-relay
```

Konteyner ayrıcalıksız bir kullanıcıyla çalışır. Docker 20.10 ve sonrası, konteyner içinde 80/443 portlarına bağlanmaya izin verir.

## Denetleme

Tarayıcıda `https://relay.ornekalan.com` açılmalıdır (kısa bir iroh sayfası gelir).

Ölçüm aracıyla (Windows'ta, kendi bilgisayarınızdan):

```powershell
.\nat-probe.exe reach --relay https://relay.ornekalan.com
```

Raporda "Relay bağlantısı: ✓ var" satırını ve "Relay gecikmeleri" altında kendi relay'inizi görmelisiniz. İki kişiyle `listen` / `dial --relay …` çift testi relay üzerinden gecikmeyi de ölçer (bkz. `tools/README.md`).

## Uygulamada kullanma

**Ayarlar → Relay sunucuları** alanına `relay.ornekalan.com` yazın, "Kaydet ve uygula"ya basın. Ayar bir sonraki odada geçerli olur.

- "n0 genel relay'lerini yedek olarak kullan" açık kalsın. Kendi relay'iniz kapanırsa odalar n0 üzerinden çalışmaya devam eder.
- Odadaki herkesin adresi yazması gerekmez. Relay'i ekleyen kişi odayı açarsa, katılanlar onun relay'ine kendiliğinden ulaşır.

## Notlar

- **Erişim:** Bu yapılandırma relay'i herkese açık bırakır, ama istemci başına hız sınırı vardır (`[limits]`). Yalnızca arkadaşlarınızın kullanmasını istiyorsanız iroh-relay'in `[access]` bölümüne bakın (izin listesi ya da paylaşılan belirteç).
- **Gizlilik:** Relay, kimin kiminle bağlantıda olduğunu (genel anahtarlar ve IP adresleri) görür, sesin içeriğini göremez.
- **Sürüm:** Uygulamanın iroh sürümü yükseltildiğinde (`Cargo.lock`) relay de aynı aileye (1.x) yükseltilmelidir.
- **Yazım hatalarına dikkat:** iroh-relay, yapılandırmadaki bilinmeyen alanları hata vermeden yok sayar. Bir alanı yanlış yazarsanız (ör. `accept_conn_bursty`) o ayar sessizce varsayılana döner. Bu dosyadaki alan adları iroh-relay 1.0.3'ün kaynağıyla birebir aynıdır.
- **Yerelde deneme:** `iroh-relay --dev` düz HTTP ile `[::]:3340` portunda çalışır (Windows'ta yalnızca IPv6: adres `http://[::1]:3340`). Motor testi: `TEST_RELAY_URL="http://[::1]:3340" cargo test -p engine --test relay_list -- --ignored`.
