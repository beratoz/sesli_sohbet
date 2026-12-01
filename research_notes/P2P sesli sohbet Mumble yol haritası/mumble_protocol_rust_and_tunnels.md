# Building on Mumble without forking its C++: (A) Rust Mumble-protocol implementations, (B) unmodified Mumble/Murmur over P2P overlays

Research date: 2026-12-01. Scope: middle-path strategies for a host-based P2P gaming voice app for Turkish users (CGNAT-heavy ISPs, Discord blocked since Oct 2024). The preferred stack from earlier research is Rust + iroh 1.0 + Opus. Notes are in English; source URLs are kept inline.

## A1. Which Rust (and other-language) Mumble-protocol implementations exist, and are they maintained? (Rust crates, rumble, Grumble, umurmur, mumble-web, pymumble, gumble)

### Takeaway
The Rust Mumble ecosystem is thin and fragmented. The original `mumble-protocol` crate (Johni0702) has been dormant since Jan 2021 and predates the Mumble 1.5 protobuf-UDP format. The only actively developed Rust stack in late 2026 is **Mumcord** (`mumcord-protocol` / `mumcord-codec` / `mumcord-audio`, AGPL-3.0, releases weekly in Oct–Nov 2026). It is client-only and early. There is no mature Rust Mumble **server**: Zumble, Hullrot and murmeln are niche or WIP. "rumble" is not a Rust server. For a small embeddable server, the real options are umurmur (C, BSD-3) and Grumble (Go, "pretty much feature complete").

### Cited Findings
**Rust crates (lib.rs search, fetched 2026-12-01)** — [lib.rs search "mumble"](https://lib.rs/search?q=mumble)
- `mumble-protocol` 0.4.1 is described as a "Rust implementation of the Mumble protocol for use in clients and servers". Last release Jan 1, 2021 (6 releases). MIT/Apache. Repo johni0702/rust-mumble-protocol, maintainer Jonas Herzig. Uses openssl for crypto, protobuf 2.0 and tokio-util 0.6 (lib.rs flags these as outdated/obsolete). Optional `webrtc-extensions` feature. About 87 downloads/month, ~1K SLoC, used by 3 crates. — [lib.rs/crates/mumble-protocol](https://lib.rs/crates/mumble-protocol)
- `mumble-protocol-2x` 0.6.0 is a fork/continuation, also described as "Mumble protocol". No dates were visible. — [lib.rs search](https://lib.rs/search?q=mumble)
- `mumble-rs` 0.1.1 is a "small crate for communicating with a Mumble server". It ships a `MumbleUDP.proto`, which means it carries the 1.5 protobuf UDP definitions. — [lib.rs search](https://lib.rs/search?q=mumble); [docs.rs mumble-rs MumbleUDP.proto](https://docs.rs/crate/mumble-rs/latest/source/src/protos/MumbleUDP.proto)
- **Mumcord** (new, very active):
  - `mumcord-protocol`: "TLS control channel, protobuf messages, UDP voice crypto". Latest 0.8.0, released Nov 12, 2026. Earlier releases: 0.7.2 (Nov 8), 0.6.2 (Nov 2), 0.5.0 (Nov 1), 0.4.4 (Oct 29). 11 releases, 4 of them breaking. AGPL-3.0-only (vendored Mumble .proto files stay BSD). Client-side only: connection, control channel, state tracking, and voice transport with TCP-tunnel fallback. It works with unmodified murmur/mumble-server. — [lib.rs/crates/mumcord-protocol](https://lib.rs/crates/mumcord-protocol)
  - `mumcord-codec` handles Opus, the jitter buffer, the mixer and the processing chain, with no audio devices. `mumcord-audio` handles mic and speaker I/O. — [lib.rs search](https://lib.rs/search?q=mumble)
  - Mumcord app: Rust backend + Tauri + TypeScript/Vite UI. Targets Windows 10/11, macOS, Linux and FreeBSD. Android is in progress, iOS paused. The README states "Mumble 1.4 and newer are fully supported". Optional `mumpeer` relay for direct screen-share/camera connections. Latest release 0.10.0. Describes itself as "in early development". 15 stars, ~4,065 commits. AGPL-3.0 from 0.2.0 (≤0.1.1 was MIT). — [github.com/mumcord/mumcord](https://github.com/mumcord/mumcord)
- **mumd/mumctl** (`mum-cli`, `mumlib`): a Rust Mumble client daemon and controller, mpd/mpc style. "Currently only tested on Linux". Windows is "planned". Opus is a build requirement. MIT. 45 stars, 44 open issues, MSRV 1.56. No last-commit date was visible. — [github.com/mum-rs/mum](https://github.com/mum-rs/mum)
- **Rust servers.** None is mature:
  - Zumble: a Rust Mumble server for FiveM, marked WIP. — [github.com/SOZ-Faut-etre-Sub/ZUMBLE](https://github.com/SOZ-Faut-etre-Sub/ZUMBLE)
  - Hullrot: a Rust Mumble server with an RPC library, built for BYOND/SS13 integration. — [github.com/SpaceManiac/hullrot](https://github.com/SpaceManiac/hullrot)
  - murmeln: "independent implementation of the Mumble VoIP protocol in Rust", on GitLab. — [gitlab topic mumbleserver](https://gitlab.com/explore/projects/topics/mumbleserver)
- **"rumble"** (farmergreg/rumble) is a Python bot that streams mic/line-in to a Mumble server. It is not a Rust server. — [github.com/farmergreg/rumble](https://github.com/farmergreg/rumble)

**Non-Rust servers**
- **umurmur**: "minimalistic Mumble server", "primarily targeted to run on embedded computers, like routers" (OpenWRT). BSD-3-Clause. 293 stars, 626 commits, 3 open issues. Depends on CMake, libconfig, protobuf-c, and OpenSSL/mbedTLS/GnuTLS. CI covers Linux/macOS/*BSD. The README does not mention Windows, a RAM footprint, an Opus statement, or 1.5 support. — [github.com/umurmur/umurmur](https://github.com/umurmur/umurmur)
- **Grumble** (Go): "pretty much feature complete, except for a few 'minor' things". Missing: bandwidth limiting and a remote-control API. Its ad-hoc persistence keeps everything in memory. Not archived. 298 stars, 343 commits. — [github.com/mumble-voip/grumble](https://github.com/mumble-voip/grumble)
- go-mumble-server (dchote) v0.1.0 also exists on pkg.go.dev. — [pkg.go.dev](https://pkg.go.dev/github.com/dchote/go-mumble-server@v0.1.0)

**Protocol version context (important for any reimplementation)**
- Mumble 1.5 changelog: "Use Protobuf for UDP messages (#5594)". gRPC was removed in the same series. — [Mumble 1.5.517 RC blog](https://www.mumble.info/blog/mumble-1.5.517-rc/); [Mumble 1.5.634 blog](https://www.mumble.info/blog/mumble-1.5.634)
- Per a third-party analysis (barnard client): peers advertising a version below 1.5.0 receive legacy varint audio (type byte `(codec<<5)|target`), while peers at 1.5.0+ use protobuf audio (type byte 0x00). The OCB crypto envelope is the same in both cases. barnard deliberately advertises 1.3.0 to get legacy audio. — [barnard UDP_ENCRYPTION.md](https://git.stormux.org/storm/barnard/src/branch/master/UDP_ENCRYPTION.md)
- The official proto notes that the new protobuf Ping "drops support for the legacy version format". Build v1.5.516 and older use the legacy packet format. — [Mumble.proto](https://raw.github.com/mumble-voip/mumble/master/src/Mumble.proto); [barnard doc](https://git.stormux.org/storm/barnard/raw/branch/master/UDP_ENCRYPTION.md)
- Legacy voice format details:
  - 3-bit type + 5-bit target header; type 4 = Opus. Opus has been supported since 1.2.4 (June 2013).
  - Maximum packet size 1020 bytes plus 4 bytes of crypto overhead.
  - Direct UDP "must use OCB-AES128". TCP-tunneled voice is protected by the control channel's TLS.
  - Clients fall back to the TCP tunnel when UDP pings stop and keep pinging so they can switch back.
  — [Mumble voice_data.md](https://github.com/mumble-voip/mumble/blob/master/docs/dev/network-protocol/voice_data.md); [mumble-protocol.readthedocs.io](https://mumble-protocol.readthedocs.io/en/latest/voice_data.html)

### Inferences
- A new Rust project that wants Mumble wire compatibility today would either depend on AGPL Mumcord crates or revive or fork `mumble-protocol` / `mumble-protocol-2x`. Mumcord's AGPL would push the whole app to AGPL, which is acceptable for an open-source project but should be a conscious choice. The old MIT/Apache crate needs protobuf/tokio upgrades and a 1.5 UDP implementation.
- Writing a minimal Mumble-compatible server in Rust is a moderate job. The pieces are: TLS listener, protobuf control messages (Version, Authenticate, CryptSetup, ChannelState, UserState, ServerSync, Ping), an OCB2-AES128 UDP path, legacy and protobuf audio, and the TCP tunnel. No production-grade crate does this for you.

### Gaps
- I did not verify the maintenance status of pymumble, gumble, mumble-web or mumble-web-proxy for 2025–2026 (no fetch was done). From memory, which is unverified: gumble (layeh) was archived long ago, and mumble-web-proxy (Johni0702, Rust, bridges WebRTC/WebSocket to Mumble) has been dormant. The writer should flag these as unverified.
- I found no measured RAM figures for umurmur or Grumble in primary sources. umurmur's router target implies a footprint of a few MB, but that is not quantified.
- I could not confirm whether umurmur implements the 1.5 protobuf UDP format. Clients fall back to legacy if the server advertises a version below 1.5, so interoperability is likely either way.

## A2. Should a new Rust app speak the Mumble protocol so official Mumble clients interoperate? Can the host PC embed a lightweight Mumble-compatible server and migrate it?

### Takeaway
Interop is achievable: Mumcord proves a modern Rust client can talk to unmodified Murmur, and the protocol is documented. The cost is that the protocol is server-centric. It needs TLS on TCP for control, OCB-AES128 on UDP, and all voice goes through the server, with no peer-to-peer path. It also does nothing for CGNAT: the official client must reach the host's IP:port directly. An embedded server on the host PC works for small groups because a star through the host adds only one extra hop. "Host migration" then means restarting a server elsewhere and having every client reconnect, and the stock Mumble client has no documented auto-failover to a new address.

### Cited Findings
- Mumble voice goes client→server→clients. Outgoing audio packets omit the session ID, and the server adds it when forwarding, which shows the server is the voice router. The server chooses the codec when clients differ and can force Opus. — [voice_data.md](https://github.com/mumble-voip/mumble/blob/master/docs/dev/network-protocol/voice_data.md)
- UDP voice requires OCB-AES128, and TCP tunneling falls back to TLS. These are mandatory parts of the protocol, not options. — [voice_data.md](https://github.com/mumble-voip/mumble/blob/master/docs/dev/network-protocol/voice_data.md)
- Mumcord states the client "needs nothing installed or changed on the server" and supports Mumble ≥1.4. It added a separate optional `mumpeer` relay for direct media, which shows the base protocol has no P2P path. — [github.com/mumcord/mumcord](https://github.com/mumcord/mumcord)
- Hullrot shows the "embedded server + RPC control" pattern in Rust: the server binary plus a small RPC client library to control it from a game. — [github.com/SpaceManiac/hullrot](https://github.com/SpaceManiac/hullrot)
- `mumble://` URLs connect the client directly, including username, password and channel. If the channel is unreachable the client stays in the default channel. The `?version=` parameter is legacy (since 1.2.4 the new protocol is assumed), and a stale `?version=1.3.2` has broken newer clients. — [Mumble URL docs](https://www.mumble.info/documentation/user/mumble-url); [mumble-django issue](https://gitlab.com/Kreolis/mumble-django/-/issues/23)
- The client can be launched from the command line straight into a server (`mumble mumble://user@host`), and it has RPC commands (mute/deafen) for a running instance. — [mumble(1) man page](https://man.archlinux.org/man/mumble.1.en)

### Inferences
- **Pros of speaking Mumble:**
  - Users can join with the official Mumble client, Mumla on Android, or Mumcord.
  - The audio pipeline is proven: Opus, jitter buffer, positional audio, whisper targets.
  - No custom client is needed for an MVP.
- **Cons of speaking Mumble:**
  1. Every client must reach the server's UDP and TCP port directly. Behind CGNAT on TurkNet, Superonline or mobile, a home-hosted server is unreachable without a tunnel (see B), so Mumble interop does not solve the core problem.
  2. TLS plus OCB-AES is mandatory overhead even though security is not a goal. CPU and latency impact is negligible, but code complexity is not.
  3. Strict star topology: no mesh option, no direct peer-to-peer audio.
  4. Host migration is not part of the protocol.
- **Latency of a star via the host, for small groups of 2–8:**
  - Host's own audio: one hop (host→peer), the same as mesh.
  - Peer-to-peer audio: two hops (A→host→B). That roughly adds RTT(A,host)/2 + RTT(host,B)/2 − RTT(A,B)/2.
  - Within Turkey, with direct (hole-punched) paths, this is likely about 5–20 ms extra. Through relays (DERP or iroh relay in Frankfurt/Amsterdam) it could be 40–80 ms or more.
  - Murmur forwards without mixing, so there is no transcoding delay. Upload load on the host is (N−1) streams × (N−1) receivers. At about 40–64 kbps of Opus, 8 users ≈ 7 × 7 × ~50 kbps ≈ 2.5 Mbps of upload, which is fine for most Turkish fiber but tight on mobile or ADSL.
- **Embedded-server host migration flow:**
  1. The new host starts the server (well under 1 s for umurmur, Grumble or a Rust server).
  2. It publishes a new address or ticket.
  3. Clients disconnect and reconnect, which takes a TLS handshake plus Authenticate plus UDP crypt setup. That is likely 1–3 RTT, plus client UI logic.
  4. With the official client, someone must click a new `mumble://` link, or a launcher must re-invoke `mumble mumble://...`. Mumble's documented URL and CLI mechanisms allow this, but nothing does it automatically.
  5. With a custom Rust client, reconnect can be fully automatic and sub-second.

### Gaps
- No primary source found for Mumble client auto-reconnect behavior or its timing. From memory (unverified): the client retries the same server after a drop, but it has no notion of failover to a different address.
- No published benchmark for Mumble mouth-to-ear latency on a LAN versus through a server.

## B1. Which overlay or tunnel options can run unmodified Mumble/Murmur behind CGNAT, and what are their UDP support, relays, latency, limits and accessibility from Turkey?

### Takeaway
Mesh VPNs (Tailscale/Headscale, ZeroTier, NetBird, Radmin VPN, Hamachi) all carry UDP and attempt direct hole-punched paths, falling back to relays. Radmin VPN and Hamachi are already familiar to Turkish gamers for LAN-mode games (Technopat, Tamindir). Every option requires each player to install a system-level virtual adapter and usually create an account, and relayed paths add large latency. Turkish sources note that CGNAT often forces relaying. The BTK blocks VPN services wholesale, but I found no evidence that Tailscale, ZeroTier or Radmin specifically are blocked. dumbpipe (iroh) is TCP and Unix-socket only, so Mumble voice would fall back to the TCP tunnel. playit.gg supports UDP on its free tier but is a relay by design.

### Cited Findings
**Tailscale / Headscale**
- Free Personal plan: $0 "free forever", up to 6 users, unlimited user devices, 3 ACL groups, non-commercial only. — [tailscale.com/pricing](https://tailscale.com/pricing)
- Turkish-language guide (dated 2026-11-22):
  - Tailscale needs the identity provider, the coordination server and DERP relays to be reachable.
  - CGNAT is common on Turkish home lines. It doesn't break Tailscale but often pushes sessions onto relays, adding latency. Working IPv6 helps direct paths.
  - A ~10 ms direct path "can be much slower" through a relay.
  - It recommends a VPS with public IPv4 as a peer relay (Tailscale ≥1.86).
  - It keeps no block list and names no DERP region near Turkey.
  — [ssdnodes TR: Tailscale in Turkey](https://www.ssdnodes.com/learn/lang/tr/tailscale-in-turkey-what-works)
- Headscale is a self-hosted Tailscale control server. It can serve its own DERP map, so control and relay can run on your own server. It supports pre-auth keys without an external IdP. — [same ssdnodes guide](https://www.ssdnodes.com/learn/lang/tr/tailscale-in-turkey-what-works)
- One secondary source says Tailscale peer relays became GA on all plans, including free, on 18 Feb 2026. This was surfaced in search snippets only, not verified on tailscale.com. — [tech-insider comparison](https://tech-insider.org/tailscale-vs-twingate-vs-netbird-2026/)

**ZeroTier**
- Free (Personal) plan: 10 devices on 1 network, one admin, non-commercial. Accounts created after Nov 5, 2025 use "New Central". — [zerotier.com/pricing](https://www.zerotier.com/pricing/)
- Note: 10 devices per network caps a room at 10 players, and each new room would need network management.

**NetBird**
- Free cloud plan: up to 5 users and 100 machines. Includes P2P encryption, ACLs, routing and DNS. Self-hosting is free at any scale. Falls back to a relay when NAT blocks direct tunnels. Relay limits on the free plan are unverified. — [docs.netbird.io plans](https://docs.netbird.io/manage/settings/plans-and-billing); [ssdnodes netbird-vs-tailscale](https://www.ssdnodes.com/learn/netbird-vs-tailscale)

**Radmin VPN / Hamachi (popular in Turkey)**
- Technopat describes Radmin VPN as a free tool that makes a virtual LAN and is "especially used by players for LAN-mode play over the internet". Version 2.0.4899.9, Windows 7+. — [Technopat radmin-vpn tag](https://www.technopat.net/sosyal/etiket/radmin-vpn/); [Technopat download](https://www.technopat.net/sosyal/indir/radmin-vpn.1676/)
- A Technopat Garry's Mod thread recommends Radmin VPN as the "Hamachi-like" alternative when Hamachi fails, which shows how common these tools are in Turkish gaming troubleshooting. — [Technopat GMod Hamachi thread](https://www.technopat.net/sosyal/konu/garrys-mod-hamachi-sorunu.140801/)
- Tamindir (Turkish download site) lists Radmin VPN as free and for playing with friends, and has a "Hamachi Nasıl Kullanılır?" guide. — [tamindir Radmin](https://www.tamindir.com/indir/radmin-vpn/); [tamindir Hamachi guide](https://www.tamindir.com/blog/hamachi-nasil-kullanilir_14724/)
- Radmin VPN is Windows-only (no macOS/Linux) and has no built-in VoIP. No registration is needed. — [TechNadu](https://www.technadu.com/?p=34124); [AlternativeTo](https://alternativeto.net/software/radmin-vpn/about)
- Radmin tries a direct P2P connection first and falls back to "Relay/TCP" when it can't, sometimes because of the ISP. Reported relay spikes of 30 → 250+ ms come from a competitor's marketing page and are not independent. One tester measured 41 ms. — [gearupbooster comparison](https://www.gearupbooster.com/blog/gearup-lan-play-vs-radmin-vpn.html); [natchecker blog](https://natchecker.com/blog/radmin-vpn); [TechRadar review](https://www.techradar.com/pro/software-services/radmin-vpn-review)

**playit.gg**
- A staff reply says UDP-only services remain on the free tier, while TCP was restricted after abuse. Third-party claims of "4 TCP + 4 UDP tunnels" and a 1 GB/month cap are unverified. Latency depends on which playit region relays traffic. — [Trustpilot playit](https://ca.trustpilot.com/review/playit.gg); [playit lower ping](https://playit.gg/support/how-to-lower-ping/); [pinggy alternatives](https://pinggy.io/blog/best_playit_gg_alternatives/)
- Mumble needs both TCP (control) and UDP (voice). A UDP-only free tunnel would not carry the control channel, so this is likely a problem on free playit.

**iroh dumbpipe**
- dumbpipe connects two machines over QUIC using iroh endpoint IDs and tickets. It handles hole punching and falls back to a relay. It supports `listen-tcp` / `connect-tcp`, Unix sockets and stdin/stdout. The README does not mention UDP forwarding. MIT/Apache, 835 stars. — [github.com/n0-computer/dumbpipe](https://github.com/n0-computer/dumbpipe)

**Turkey VPN-blocking context**
- EngelliWeb 2025 reports wholesale BTK blocking of VPN services and selective ISP interference with VPN traffic. BTK blocked 16 VPN services without court orders in 2023. — [İFÖD EngelliWeb 2025 – VPN blockings](https://ifade.org.tr/en/reports/engelliweb-2025/11-vpn-blockings/); [Medyascope 2023](https://medyascope.tv/2023/12/21/btkdan-en-cok-kullanilan-vpn-yazilimlarina-engelleme│yaman-akdeniz-bu-sansurun-yerel-secim-oncesi-olmasi-dusundurucu/)
- A rumoured BTK licensing requirement for VPN providers is reported, not enacted. — [TGRT Haber](https://www.tgrthaber.com/teknoloji/vpn-uygulamalari-tamamen-engellenebilir-mi-dunyadan-ornekler-3295987)
- No source found saying Tailscale, ZeroTier, Radmin or Hamachi are blocked in Turkey (search result summary, 2026-12-01).

### Inferences
- **Every overlay option has the same UX cost.** Each player must install a second product (a virtual NIC needing admin or driver rights), and often an account (Tailscale IdP login, ZeroTier network join, Hamachi LogMeIn account). For a "click invite, talk" Discord replacement, that is a big adoption barrier. Radmin is the exception: it needs no account and Turkish gamers already know it, but it is Windows-only and closed-source.
- **Latency.** WireGuard (Tailscale/NetBird) adds about 60 bytes per packet and negligible processing time on a direct path. ZeroTier is similar. Overlay latency is dominated by direct versus relayed. Tailscale's DERP relays traffic over TCP/HTTPS, so voice over DERP suffers head-of-line blocking on loss. A peer relay or Headscale with a self-hosted DERP in Istanbul would fix that. iroh relays use QUIC over UDP or WebSocket fallback, and a self-hosted iroh relay in Turkey is possible.
- **Mumble over dumbpipe** would run TCP only. Mumble's UDP ping fails, so the client falls back to the TCP tunnel, meaning voice runs over TCP-in-QUIC-streams with head-of-line blocking. That works but adds jitter under loss. Proper low latency needs a UDP-forwarding iroh tool (QUIC datagrams), which would have to be written: a small Rust program mapping a local UDP port to iroh datagrams.
- **Accessibility risk.** Tailscale and ZeroTier depend on foreign coordination servers that BTK could block along with other VPN-like services. Headscale, NetBird self-hosted or a self-hosted iroh relay reduce that risk.

### Gaps
- Not verified: Husarnet free tier, ngrok's current UDP support (from memory, ngrok is TCP/HTTP(S) only, with no UDP), Hamachi's current free-tier limit (from memory, 5 users per network, LogMeIn account required), and the location of the nearest Tailscale DERP to Turkey.
- No independent measurements of relayed versus direct latency for Turkish ISPs on any of these overlays.

## B2. Could a small Rust launcher automate Murmur + tunnel + invite + client launch, do existing projects already do this, and how feasible is host migration?

### Takeaway
A launcher is technically simple:
1. Spawn a bundled umurmur, Grumble or murmur on the host, bound to localhost or the overlay IP.
2. Start an iroh endpoint that forwards TCP and UDP (ideally UDP over QUIC datagrams).
3. Print an iroh ticket as the invite code.
4. On each joiner's machine, open a local forwarder and run `mumble mumble://user@127.0.0.1:port`.

No evidence was found of an existing polished "Mumble + Tailscale/iroh one-click" project. Host migration is clumsy: the new host must restart the server, every client's forwarder must retarget, and the official client must be relaunched or reconnected. Expect several seconds of silence and lost channel state. Once a custom launcher and forwarder are needed on every machine anyway, the extra step of replacing Mumble's client and server with a native iroh + Opus app costs little and removes the double-hop and the reconnect problems.

### Cited Findings
- Mumble supports CLI launch with a URL (`mumble mumble://username@example.com`) and RPC control of a running instance (mute/deafen). This makes a launcher possible without modifying Mumble. — [mumble(1) man page](https://man.archlinux.org/man/mumble.1.en)
- The `mumble://` URL format supports host, port, username, password and channel. Avoid `?version=`. — [Mumble URL docs](https://www.mumble.info/documentation/user/mumble-url); [mumble-django issue](https://gitlab.com/Kreolis/mumble-django/-/issues/23)
- dumbpipe already provides ticket-based TCP forwarding over iroh with hole punching and relay fallback. It is a ready-made template for the TCP part. — [github.com/n0-computer/dumbpipe](https://github.com/n0-computer/dumbpipe)
- Mumble clients fall back to the TCP tunnel when UDP pings fail and keep probing UDP so they can switch back. A TCP-only forwarder therefore still yields working, if degraded, voice. — [voice_data.md](https://github.com/mumble-voip/mumble/blob/master/docs/dev/network-protocol/voice_data.md)
- umurmur's minimal dependencies make it a candidate to bundle, but Windows support is not documented. Grumble is a single Go binary with all state in memory, which fits ephemeral rooms. — [umurmur](https://github.com/umurmur/umurmur); [Grumble](https://github.com/mumble-voip/grumble)
- Headscale with pre-auth keys allows account-less, automated enrolment, which a launcher could script. — [ssdnodes TR guide](https://www.ssdnodes.com/learn/lang/tr/tailscale-in-turkey-what-works)

### Inferences
- **Latency stack for launcher + Mumble + iroh:**
  - Opus encode/frame (Mumble's "audio per packet" setting, typically 10–20 ms)
  - plus the client's jitter buffer
  - plus A→host (direct or iroh relay)
  - plus server forward (sub-millisecond)
  - plus host→B
  - QUIC datagram overhead is roughly 30–50 bytes per packet, with negligible processing time. The main penalty versus a native app is the extra hop through the host for non-host speakers, and TCP fallback if UDP forwarding isn't implemented.
- **Host migration cost:**
  - Mumble state (channels, users) is ephemeral, so nothing needs transferring.
  - Reconnect cost is roughly: detect host loss (timeouts, several seconds unless the launcher detects it actively) + elect a new host + start the server (<1 s) + distribute a new ticket over the launcher's own gossip + iroh connect (hole punch ~1–2 RTT, or immediate via relay) + Mumble TLS and auth and UDP setup.
  - Realistic total: about 2–10 s of silence, plus the client UI briefly showing disconnects. The official client cannot be told "same server, new route" except by keeping the local forwarder port stable. That trick works: the client keeps 127.0.0.1:port, and the launcher swaps the backend, so Mumble just sees a dropped TCP connection and reconnects to the same address.
- **RAM:**
  - Official Mumble client (Qt) is likely ~80–150 MB, and murmur ~20–50 MB. Both are unverified estimates.
  - A native Rust iroh + Opus + cpal app could target tens of MB. This favours the native path for the "low RAM" goal.
- **Overall assessment:**
  - Strategy B (unmodified Mumble + overlay) is the fastest prototype: days, not weeks. It is good for validating demand among Turkish gamers.
  - Its weaknesses: two installs, a Qt UI not tailored to Turkish users, a double hop, awkward migration, and dependence on overlay accounts unless iroh is used.
  - Strategy A (Rust speaking Mumble) mainly buys interop with existing Mumble clients. That is of limited value here, because CGNAT means those clients still can't reach a home host without the custom tunnel.

### Gaps
- No existing open-source "one-click Mumble over Tailscale/iroh" launcher was found. A dedicated GitHub search for Docker images or portable mumble-server bundles was not done.
- No measured RAM figures for the Mumble client, murmur, umurmur or Grumble were obtained from primary sources.
- I could not verify the Mumble client's automatic reconnect interval or its behavior when the server restarts.
