# Prior Art (open-source voice chat / Discord alternatives) and the Turkish Context

Research date: 2026-12-01. Tool budget limited (~18 calls), so items are marked:
- **[verified]**: confirmed from a page fetched or a search result read in this session.
- **[background]**: from the researcher's prior knowledge (cutoff mid-2026). The URL is the official project page, but the specific claim was NOT re-checked in this session. The report writer should present these more cautiously.

---

## 1. Mumble / Murmur (mumble-server): architecture, status, and whether "one-click local host + share link" works

### Takeaway
Mumble is the closest existing match to the user's goals (Opus, very low latency, tiny RAM, BSD license, self-host). It is still actively maintained: 1.5.x patches came out through 2026, and 1.6 was at RC2 in late 2026 with Qt6 and a new DB backend. What it lacks is exactly the user's niche: zero-config hosting from a home PC (no NAT traversal/UPnP mentioned), invite links, host migration, and a modern Discord-like UX. A "Murmur-in-a-box + invite link" wrapper is feasible but still needs a port-forward or relay for most home connections (CGNAT).

### Cited Findings
- 1.6 RC1 (1.6.870) released **1 March 2026**. Client and server move from **Qt5 to Qt6**. New server DB backend and schema with auto-migration from 1.5. **RNNoise 0.2** replaces ReNameNoise. New listener attenuation, positional-audio toggle shortcut, PipeWire input stream, rolling connection quality stats, server packet stats window. Default max message size raised to 1 MB. New CLI parser (`-ini` becomes `--ini`). DBus removed. JSON import/export. **No mention of UPnP, NAT traversal, or easy hosting** [verified] — [Mumble 1.6.870 RC](https://www.mumble.info/blog/mumble-1.6.870-rc/)
- Blog order (newest first): 1.6.1001 (RC2, first pre-built macOS arm64 binaries), 1.5.939 ("important bug fixes", server admins urged to update), 1.5.915, 1.5.901 (fixes hang with analog input devices such as racing wheels), 1.6.870 RC1, 1.5.857, 1.5.735, 1.5.634 (first stable 1.5), 1.5.629 RC3 (accessibility overhaul; RNNoise returned via ReNameNoise). The team says it wants 1.6 stable "as soon as possible", so **1.6.0 final had not shipped** as of this research [verified] — [Mumble blog](https://www.mumble.info/blog/); [Mumble downloads](https://www.mumble.info/downloads/)
- A search snippet dates 1.5.915 to 18 July 2026 and says the 1.5.x branch will not be ported to Qt6 [verified as snippet only] — [Mumble 1.5.915](https://www.mumble.info/blog/mumble-1.5.915/)
- Architecture: TLS-over-TCP control channel (protobuf messages) plus a separate UDP voice channel encrypted with **OCB-AES128**. If UDP fails, voice is tunneled over TCP. Codec is **Opus** (older CELT/Speex are legacy). The server only forwards packets; it does not mix or transcode. This keeps server CPU and RAM tiny [background] — [Mumble protocol docs](https://mumble-protocol.readthedocs.io/en/latest/overview.html); [GitHub mumble-voip/mumble](https://github.com/mumble-voip/mumble)
- License: **BSD-3-Clause**. Clients for Windows, Linux, macOS; third-party mobile clients (Mumla on Android; Mumble iOS app is old) [background] — [GitHub mumble-voip/mumble](https://github.com/mumble-voip/mumble); [Mumble (software), Wikipedia](https://en.wikipedia.org/wiki/Mumble_(software))
- Positional audio: plugin system that reads game memory/link-plugin data, supported for many games (CS, Battlefield, GTA V, etc.) [background; 1.6 adds a toggle shortcut, verified] — [Mumble 1.6.870 RC](https://www.mumble.info/blog/mumble-1.6.870-rc/)
- Latency and resource claims (low-quality, possibly AI-generated sources; indicative only): Mumble 10–30 ms vs TeamSpeak 20–50 ms; ~60 MB RAM and 2–5% CPU to host 50 users; 1 GB/1 vCPU VPS for 50–100 players — [valebyte](https://www.valebyte.com/en/blog/battlefield-1942-ts3-mumble-voip-server-for-the-team/). Mumble client ~15–30 MB RAM vs TeamSpeak ~50 MB; Mumble sub-20 ms on a self-hosted LAN — [tech-insider](https://www.tech-insider.org/discord-vs-teamspeak-vs-mumble-2026/). A review says Mumble "usually feels a little tighter" than TeamSpeak, and is for groups that "cared more about control than polish" — [neoteo](https://www.neoteo.com/en/mumble-vs-teamspeak)
- Mumble client supports `mumble://host:port/channel` URLs, which can act as a "share link" [background] — [Mumble wiki](https://wiki.mumble.info/wiki/Main_Page)
- Mumble ships a Windows installer that can optionally install the server (formerly "Murmur", now "mumble-server") [background] — [Mumble downloads](https://www.mumble.info/downloads/)

### Inferences
- Mumble's server design (SFU-like forwarder, no mixing, Opus, UDP plus TCP fallback) is the proven baseline for "low latency, low RAM". A new app should copy this model: a host that only relays and does not mix.
- "One-click Murmur locally + share link" is technically easy (bundle mumble-server, auto-generate config, emit a `mumble://` URL). But on real Turkish home connections it hits NAT/CGNAT: Turkish ISPs widely use CGNAT on fiber and mobile (needs confirmation, see gaps). Without UPnP, hole punching, or a relay, friends cannot connect. That is the main gap a new project fills.
- Mumble has no host migration: if the host PC goes away, the room is gone.
- Forking Mumble means C++/Qt (large codebase). Building a new client on the Mumble *protocol* is possible but inherits its TCP/TLS server model.

### Gaps
- No measured, trustworthy RAM/latency benchmarks found; the numbers above come from marketing blogs.
- Whether 1.6.0 final shipped between RC2 and Dec 2026 is unconfirmed.
- CGNAT prevalence among Turkish ISPs (Türk Telekom, Superonline, TurkNet, mobile operators) was not researched.

---

## 2. Other projects: TeamSpeak, TeamTalk, Jami, Tox, Briar, Matrix/Element Call, Jitsi, Stoat (Revolt), Spacebar, Zulip, Rocket.Chat, Guilded, Steam, new P2P GitHub projects

### Takeaway
Almost every mature option is server-based (Mumble, TeamSpeak, TeamTalk, Stoat, Matrix+LiveKit, Jitsi, Rocket.Chat). The true P2P projects (Jami, Tox, Briar) are built for privacy/messaging, not low-latency group gaming voice, and they scale badly beyond small group calls. A new wave of Rust P2P "Discord alternatives" built on **iroh** exists on GitHub (Carillon, Dissent, riftd), but none ships mature group voice yet. Guilded, a major Discord alternative, **shut down in December 2025**. The "gaming-grade P2P/host-based group voice" niche is unfilled.

### Cited Findings
**Stoat (formerly Revolt)**
- Renamed Revolt to **Stoat on 1 Oct 2025** after a trademark cease-and-desist. Domain is stoat.chat, invites use stt.gg. Rebrand came with a new web/desktop client and a **new voice chat system** [verified] — [Wikipedia: Stoat](https://en.wikipedia.org/wiki/Stoat_(software)); [AlternativeTo news Oct 2025](https://alternativeto.net/news/2025/10/chat-app-revolt-rebrands-to-stoat-keeps-all-services-features-and-core-values-unchanged)
- Rust backend, self-hostable, **AGPL-3.0**, Electron desktop client. Reached **1 million users** in 2026 after Discord's "Teen-by-Default" announcement caused a surge that strained the service. Video chat and screen sharing were added to the main instance in 2026 [verified] — [Wikipedia: Stoat](https://en.wikipedia.org/wiki/Stoat_(software)); [AlternativeTo July 2026](https://alternativeto.net/news/2026/7/group-chat-app-stoat-adds-video-chat-screen-sharing-gif-search-and-push-notifications/)
- Wikipedia links an Oct 2024 Revolt user surge to "regional bans on Discord in countries such as Turkey and Russia" [verified] — [Wikipedia: Stoat](https://en.wikipedia.org/wiki/Stoat_(software))
- The voice backend is not named on Wikipedia; a LiveKit-based voice stack is widely reported but **not verified** here. GitHub org: [stoatchat](https://github.com/stoatchat/)
- Self-hosting docs still use legacy names such as Revolt.toml — [HostGator BR](https://www.hostgator.com.br/blog/stoat-chat/)

**Guilded**
- Bought by Roblox in Aug 2021 for $90M. Roblox announced its retirement on 29 Sep 2025, and it **closed on 19 Dec 2025**. Links now redirect to "Roblox Communities" [verified] — [Wikipedia: Guilded](https://en.wikipedia.org/wiki/Guilded)
- Turkish sources say Guilded.gg was also access-blocked in Turkey. Wikipedia mentions only a Russia restriction. **Conflicting/unverified** — [Search summary of Turkish alternatives articles, e.g. sosyaldigital.blog](https://sosyaldigital.blog/discord-alternatifi-uygulamalar/); [Wikipedia: Guilded](https://en.wikipedia.org/wiki/Guilded)

**TeamSpeak (proprietary)**
- Self-hosted server is free for up to **32 concurrent users** (needs a license above that). Hierarchical permissions, positional audio plugins [verified, secondary sources] — [tech-insider](https://www.tech-insider.org/discord-vs-teamspeak-vs-mumble-2026/); [neoteo](https://www.neoteo.com/en/mumble-vs-teamspeak)
- TeamSpeak servers reportedly went down from the load as Turkish and Russian users migrated after the Discord bans (Oct 2024) [verified headline; article body 403] — [MSPowerUser](https://mspoweruser.com/teamspeak-server-down-as-turkish-russians-migrate-after-discord-ban/); [TechRadar](https://techradar.com/pro/vpn/discord-is-banned-in-turkey-and-russia-with-users-claiming-they-just-lost-their-entire-community)
- TeamSpeak 5/6 client is Chromium/Electron-style (heavier than TS3), and TeamSpeak 6 server is in beta [background] — [teamspeak.com](https://teamspeak.com/)

**TeamTalk 5 (BearWare)**: client/server, Opus, available with a source-available SDK; popular with blind users for accessibility [background, license details not re-verified] — [bearware.dk](https://bearware.dk/); [GitHub BearWare/TeamTalk5](https://github.com/BearWare/TeamTalk5)

**Jami (GNU, formerly Ring)**: fully P2P using **OpenDHT** for discovery, ICE/TURN for NAT. Group calls use a "swarm" model where one participant's device hosts the conference (mixing). This is the closest real-world analogue to "first person is host". It is known for unreliable connections and battery/CPU cost. GPLv3 [background] — [jami.net](https://jami.net/); [OpenDHT GitHub](https://github.com/savoirfairelinux/opendht)

**Tox / qTox**: P2P via DHT, Opus audio, group audio calls supported but historically flaky. **qTox was archived/unmaintained** (the upstream repo was archived in 2023–2024; community forks continue) [background] — [tox.chat](https://tox.chat/); [GitHub qTox](https://github.com/qTox/qTox)

**Briar**: P2P messaging over Tor/Bluetooth/Wi-Fi. **No voice calls**. Irrelevant for gaming [background] — [briarproject.org](https://briarproject.org/)

**Matrix / Element Call + LiveKit**: Element Call uses MatrixRTC with a **LiveKit SFU** (server-based). It needs a homeserver plus LiveKit, which is heavy to self-host for a friend group. Element desktop is Electron (high RAM) [background] — [element.io Element Call](https://element.io/blog/); [LiveKit GitHub](https://github.com/livekit/livekit)

**Jitsi Meet**: WebRTC with the Jitsi Videobridge SFU, browser-based. Aimed at meetings, not always-on gaming voice; no push-to-talk-first UX [background] — [jitsi.org](https://jitsi.org/)

**Spacebar (formerly Fosscord)**: open-source reimplementation of the Discord API/backend (aims to be Discord-client compatible), TypeScript, AGPL. Voice support has historically been incomplete [background] — [spacebar.chat](https://spacebar.chat/); [GitHub spacebarchat](https://github.com/spacebarchat)

**Zulip / Rocket.Chat**: team chat (server-based). Voice relies on Jitsi/BigBlueButton integrations. Not gaming-oriented [background] — [zulip.com](https://zulip.com/); [rocket.chat](https://www.rocket.chat/)

**Steam voice / Valve GameNetworkingSockets**: Steam's P2P networking uses the **Steam Datagram Relay (SDR)** network to relay traffic and hide IPs, with ICE-style P2P where possible. The open-source **GameNetworkingSockets** (BSD-3) provides reliable/unreliable messages over UDP, encryption, and optional P2P/ICE. It is a reusable transport layer [background] — [GitHub ValveSoftware/GameNetworkingSockets](https://github.com/ValveSoftware/GameNetworkingSockets)

**New Rust/iroh P2P projects on GitHub (2025–2026)** [verified from repo descriptions in search results; stars/last-commit not checked]
- **Carillon**: "Peer-to-peer Discord alternative in 100% Rust" on iroh plus Iced (GUI). Friends, DMs, and files work; "voice, video, servers coming". Account is a 24-word phrase. Windows and Linux. Its voice crate uses **cpal** for audio I/O and **pure-Rust Opus**, transported as **QUIC datagrams** on the iroh connection (encrypted, with hole punching) — [GitHub carillon](https://github.com/ludoviciphilip/carillon)
- **Dissent**: Rust plus Tauri P2P Discord alternative. Servers, channels, DMs, no central server, signed event log, anyone can run a relay. Built on iroh, Mainline DHT, and pkarr. Voice not mentioned — [GitHub Kaakati/dissent](https://github.com/Kaakati/dissent)
- **riftd**: Rust "webrtc alternative" for serverless voice. UDP hole punching, STUN, optional TURN, pairwise E2E voice encryption — [GitHub riftd](https://github.com/infinityabundance/riftd)
- **volt-voice**: lightweight self-hosted (server-based) Discord alternative with WebRTC 2K60 screen share, 48 kHz Opus plus libsoxr music engine, native Rust desktop client — [GitHub volt-voice](https://github.com/nikitos7626/volt-voice)
- **m3llo (mollohq/mello)**: OSS voice plus game streaming for small groups, WebRTC, Rust plus C++ (reported by search summary; repo not opened)
- GitHub topic pages for further scanning: [discord-alternative (Rust)](https://github.com/topics/discord-alternative?l=rust), [voice-chat (Rust)](https://github.com/topics/voice-chat?l=rust)

### Inferences
- **Build-on candidates:** (a) iroh (Rust, QUIC, hole punching plus public relays) plus Opus plus cpal is exactly the stack Carillon is attempting. It matches "low RAM, fast, P2P with relay fallback". (b) Valve GameNetworkingSockets is a C++ alternative transport. (c) Mumble protocol/server, if a "host runs a mini-Murmur" design is acceptable.
- **The niche:** no maintained project offers *ephemeral host-based rooms* (the first joiner hosts, auto-migrates when the host leaves) with gaming-grade voice (push-to-talk, low latency) and native (non-Electron) low RAM. Jami's swarm-host is the closest idea but is not gaming-focused and has a poor reputation for reliability.
- Electron-based alternatives (Stoat, Element, TeamSpeak 5/6) contradict the "low RAM" goal, so a native Rust/C++ client is a real differentiator.
- Guilded's shutdown shows how fragile corporate free alternatives are, which is an argument for OSS that needs no central infrastructure.

### Gaps
- Star counts and last-commit dates for Carillon, Dissent, riftd, Spacebar, and Jami were not collected (budget).
- Stoat's voice stack (LiveKit or custom) is unverified.
- No benchmarks comparing Jami/Tox group-call latency.

---

## 3. Host migration / "first joiner is host" in game-lobby voice SDKs

### Takeaway
Commercial game SDKs handle host migration at the *lobby/session* layer, not inside voice. A lobby service detects host loss, elects a new host, and everyone re-joins the relay/voice session. Voice SDKs (Vivox, EOS Voice) are server-hosted, so they avoid the problem entirely. Even a P2P app therefore needs some small rendezvous/lobby component (or a DHT) for election and reconnection.

### Cited Findings
- Unity's Lobby/Relay host migration flow: detect premature host disconnect, keep the remaining players in the lobby, choose one as new host, create a **new Relay allocation**, and **repeat the entire Relay allocation and join sequence** [verified] — [Unity Relay host migration](https://docs.unity.com/relay/host-migration); [Unity Lobby host migration](https://docs.unity.com/lobby/host-migration); [Netcode for Entities host migration intro](https://docs.unity3d.com/Packages/com.unity.netcode@1.5/manual/host-migration/host-migration-intro.html)
- EOS: OnlineSubsystemEOS automatically updates the EOS Voice Chat plugin with lobby session info (create, join, leave), so voice rooms follow lobby membership [verified] — [Epic: Voice chat with EOS](https://dev.epicgames.com/documentation/en-us/unreal-engine/voice-chat-with-epic-online-services)
- Developer forum reports of EOS P2P-mode voice bugs: clients' voice blocked after joining; "can only hear clients who joined before"; host cannot receive client audio (UE 5.6). These show that join-order and host-role edge cases are a common bug source [verified, forum] — [UE forum: can only hear clients who joined before](https://forums.unrealengine.com/t/eos-voice-chat-can-only-hear-clients-who-joined-before/2627886); [UE forum: host cannot receive audio](https://forums.unrealengine.com/t/ue5-6-online-subsystem-eos-voicechat-the-host-cannot-receive-audio-from-the-client/2708626)
- Photon forum thread: "Host not removing old voices when disconnecting" (stale-speaker cleanup on host change) [verified title] — [Photon forum](https://forum.photonengine.com/discussion/18488/host-not-removing-old-voices-when-disconnecting)
- Comparison of P2P vs relays vs dedicated instances for multiplayer (P2P exposes IPs and suffers NAT issues, relays add latency but fix connectivity) — [Edgegap analysis](https://edgegap.com/blog/peer-to-peer-relays-container-instances-an-in-depth-analysis-of-development-resources-performance-security-issues-for-multiplayer-games)
- Vivox (Unity) and Photon Voice are cloud-hosted voice services (server relays/SFU), not P2P [background] — [Unity Vivox](https://unity.com/products/vivox-voice-chat); [Photon Voice](https://www.photonengine.com/voice)

### Inferences
- Lessons for the design: (1) separate "room membership/rendezvous" from "media host"; (2) on host loss, use deterministic election (e.g., earliest joiner or best measured bandwidth/NAT type) so all peers agree without a server; (3) expect a 1–3 s audio gap during re-join, which must be designed in, as Unity also forces full re-join; (4) handle stale-speaker cleanup and join-order bugs explicitly (as the EOS/Photon issues show).
- A relay fallback (iroh public relays, or a self-hosted TURN/relay) is effectively mandatory, because the elected host may be behind CGNAT.

### Gaps
- No public docs found on Photon Voice or Steam SDR voice host migration specifics.
- No open-source voice app found that implements automatic host migration (searched only lightly).

---

## 4. Turkish context: Discord ban, migration, local alternatives, legal risk

### Takeaway
Discord was blocked in Turkey on **9 Oct 2024** by an Ankara criminal judgeship of peace (Ankara 1. Sulh Ceza Hakimliği per Turkish sources). The cited grounds were suspected child abuse/obscenity content and Discord not sharing user data/IPs. It appears still blocked in 2026. Users mostly turned to VPN plus Discord, with some moving to TeamSpeak (whose servers buckled), Guilded (now dead), and Revolt/Stoat. Several Turkish startups (Teamly, Void, Mictim, Tawny, "sadeC") emerged, all centralized and mostly early-stage. Legally, Turkey's new **OTT (şebekeler üstü hizmet) authorization regime** applies only above **1 million monthly users**, so a small OSS P2P app is far below the threshold. But any app can be access-blocked under Law 5651 by court order.

### Cited Findings
**Ban details**
- Blocked **9 Oct 2024**. Justice Minister Yılmaz Tunç said an Ankara court ordered it over "sufficient suspicion" of child sexual abuse and obscenity offences by some users [verified] — [Arab News/Reuters](https://www.arabnews.pk/node/2574527); [Jakarta Post/Reuters](https://www.thejakartapost.com/world/2024/10/09/turkey-blocks-instant-messaging-platform-discord)
- Transport Minister Abdulkadir Uraloğlu: the platform's nature made it hard for authorities to monitor or intervene [verified] — [Jakarta Post/Reuters](https://www.thejakartapost.com/world/2024/10/09/turkey-blocks-instant-messaging-platform-discord)
- Officials cited Discord's refusal to share IP addresses and content with security units [verified] — [Notebookcheck](https://www.notebookcheck.net/Discord-now-banned-in-Turkey-following-court-order.899302.0.html); [BHRRC](https://www.business-humanrights.org/en/latest-news/turkey-blocks-discord-after-refusal-to-share-users-data-amid-concerns-over-illegal-content)
- Trigger: public outrage after an early-October 2024 double murder in Istanbul, which some Discord users praised, plus reports of harassment of minors on the platform [verified] — [AFP via SpaceDaily](https://www.spacedaily.com/afp/241009092212.vryco81g.html)
- Russia blocked Discord the day before (8 Oct 2024). Turkey had blocked Instagram for 9 days shortly before [verified] — [Daily Sabah](https://www.dailysabah.com/business/tech/turkiye-blocks-social-platform-discord-amid-child-safety-concerns)
- Turkish sources name the **Ankara 1. Sulh Ceza Hakimliği** decision dated 9 Oct 2024 [verified as search summary of Turkish articles] — [sosyaldigital.blog](https://sosyaldigital.blog/discord-alternatifi-uygulamalar/)
- Still blocked in 2026: VPN guides titled "Discord in der Türkei gesperrt – so entsperrst du es 2026" [weak evidence, commercial VPN site] — [Cybernews DE](https://cybernews.com/de/vpn-ratgeber/discord-tuerkei-entsperren/)

**What users moved to**
- Users report "they just lost their entire community". VPN became the main workaround [verified headline] — [TechRadar](https://techradar.com/pro/vpn/discord-is-banned-in-turkey-and-russia-with-users-claiming-they-just-lost-their-entire-community)
- TeamSpeak servers went down as Turks and Russians migrated [verified headline] — [MSPowerUser](https://mspoweruser.com/teamspeak-server-down-as-turkish-russians-migrate-after-discord-ban/)
- Some moved to Guilded and TeamSpeak but found them lacking Discord's features. ShiftDelete commenters described using Guilded via VPN then without VPN. VPNs are not banned but are a legal grey area, and Turkey blocks/detects many VPNs (obfuscation needed) [verified, search summary] — [CyberInsider](https://cyberinsider.com/discord-blocked-in-russia-and-turkey-amid-government-crackdowns/); [ShiftDelete alternatives list](https://shiftdelete.net/en-iyi-discord-alternatifi-uygulamalar/2)
- Revolt (now Stoat) saw a surge tied to the Turkey/Russia bans [verified] — [Wikipedia: Stoat](https://en.wikipedia.org/wiki/Stoat_(software))
- Turkish alternatives articles most often recommend TeamSpeak 5 (accessible, good audio), Element/Matrix, Mumble, and Stoat — [Webtekno](https://www.webtekno.com/discord-alternatifi-uygulamalar-h150237.html); [DonanımHaber](https://www.donanimhaber.com/en-iyi-discord-benzeri-uygulamalar--189364); [teknoprojem](https://teknoprojem.com/discord-benzeri-uygulamalar/)

**Turkish-made alternatives**
- **Teamly**: Turkish startup, voice/text platform for gamers and creators. Closed beta in 2025 (no new sign-ups at review time). Features: teams/roles, audit log, voice/video, 1080p60 screen share, "watch Twitch/Kick together" channel, task lists, family center, bot API, Teamly Plus at 39.99 TL/month. Claims voice servers in 18 locations including Turkey, data stored in Turkey under KVKK. Windows (7+) and web. Reviewer found slow sync of friend requests and member lists, could not message a new friend, no noise suppression yet, and screen share could not restart immediately. Used less RAM/CPU than Discord on an i3-10100F/8 GB/GTX1650 [verified] — [hangisialinmali.com Teamly review](https://hangisialinmali.com/teamly-on-inceleme/)
- **Void**: described as a free voice chat and community app developed in Turkey. Low-latency voice, screen share, Windows/macOS/Linux/web, mobile "coming soon" [verified, search summary] — [thevoidhub.com](https://thevoidhub.com/llms.txt)
- **Mictim**: Discord-like servers/channels/roles, watch-together, high-FPS screen share. A forum post disputes that it is truly "yerli" [verified, search summary] — [DonanımArşivi forum](https://forum.donanimarsivi.com/posts/11553540/)
- **Tawny**: a solo developer's early-test Discord alternative, not open source, voice planned [verified, search summary] — [DonanımHaber forum profile](https://forum.donanimhaber.com/profil/3309212)
- **sadeC**: forum announcement "sadeC: Yerli Discord Alternatifi Yayında!" (text and voice). No independent verification — [DonanımHaber forum](https://forum.donanimhaber.com/sadec-yerli-discord-alternatifi-yayinda--160960038)
- OctaMeet: Turkish video conferencing (enterprise meetings, not gaming) — [Octapull](https://octapull.com/discord-alternatifi-uygulamalar-2024)

**Legal context (brief, factual)**
- OTT ("şebekeler üstü hizmet", ŞHS) was recognized in Turkish electronic communications law by a **13 Oct 2022 amendment**. BTK (ICTA) decided on 7 Mar 2025 and published draft secondary legislation on 21 Mar 2025 for consultation. OTT definition: publicly available software providing interpersonal voice, text, or video communication independent of the operator. **Threshold: 1,000,000 monthly deduplicated users**. Services below it, or where communication is not essential to the app, are exempt. Obligations above the threshold: authorization by notification, fees, universal service contribution, security, data protection, and national-security rules. Penalties: TRY 1M–30M fines, **up to 95% bandwidth throttling** after six months unauthorized, then a possible full block [verified] — [Legal500 / Mondaq, 17 Apr 2025](https://www.legal500.com/intelligence/turkey/media-telecoms-it-entertainment/traditional-communications-vs-ott-turkish-regulator-opens-draft-ot-secondary-legislation-for-public-consultation)
- A 2026 BTK document states ŞHS providers with an average ≥1,000,000 monthly unique users at year-end must apply for authorization by end of March of the following year. Reporting said rules apply from **1 Jan 2026**. The final text was not fully confirmed in this session [verified as search summary] — [BTK PDF 2026](https://www.btk.gov.tr/s3/web-btk-site/7708c26c-5161-4919-8b3d-daa31d4ac8fb/2026/05/fd14d887-2d68-4423-895a-c4d868b4b651.pdf); [DonanımHaber on BTK rule](https://www.donanimhaber.com/btk-dan-yeni-duzenleme-whatsapp-a-erisim-engeli-getirilebilecek--189775)
- Industry (TELKODER) consultation response asked that domestic OTT providers be exempt from taxes and Law 5651 obligations [verified, search summary] — [TELKODER PDF](https://telkoder.org.tr/wp-content/uploads/2024/07/SUH-Sunumuna-Iliskin-Sualname.pdf)
- CCIA (US industry group) criticized the draft as harmful to US services (June 2025) — [CCIA PDF](https://ccianet.org/wp-content/uploads/2025/06/CCIA-Turkiyes-Draft-Digital-Communications-Regulations-Would-Harm-U.S.-Services.pdf)
- Law 5651 (Internet publications law) lets criminal judgeships of peace order access blocking of content/sites (the mechanism used against Discord). Its "social network provider" duties (local representative, etc.) apply to providers with >1M daily accesses from Turkey [background] — [Mevzuat: 5651](https://www.mevzuat.gov.tr/mevzuat?MevzuatNo=5651&MevzuatTur=1&MevzuatTertip=5)

### Inferences
- A small OSS P2P voice app for friend groups is far below the 1M-user OTT threshold, so it has no authorization duty in practice. Distributing OSS code (GitHub) is not itself a licensed activity. However: (a) a central component (website, signaling/rendezvous server, relay domain) can be blocked by court order like Discord; (b) a design with no central server is *more resilient to blocking* than Discord, because there is no single domain/IP to block, except any bootstrap/relay nodes. This is a strong argument for the P2P/host design and for allowing self-hosted relays.
- Discord was blocked partly because it would not share data and was hard to "monitor". A P2P app is even less monitorable, so if it ever became large, it could attract the same scrutiny. Keep this to a factual risk note; it is not legal advice.
- Turkish local alternatives are all centralized startups (closed betas, subscriptions, sync bugs). None is open source or P2P. An OSS, no-server, low-RAM app with a Turkish UI fills a visible gap.

### Gaps
- Official BTK/court document text for the Discord block not retrieved. Whether it is still in force in Dec 2026 is only weakly evidenced.
- Final, published version of the OTT regulation (Resmî Gazete date) not confirmed.
- Reception/user numbers of Void, Mictim, sadeC unknown. Teamly's 2026 status (out of beta?) unknown.
- No Reddit r/Turkey threads retrieved (budget).

---

## 5. Features gaming groups need and common Mumble/TeamSpeak UX complaints

### Takeaway
Core needs are push-to-talk and voice activation with good noise suppression, per-user volume, low CPU/RAM while gaming, a quick join link, an overlay or "who is talking" indicator, and increasingly screen share/streaming (which Turkish alternatives like Teamly and Mictim emphasize). Mumble and TeamSpeak lose to Discord on UX: server setup, certificate/identity confusion, dated UI, no persistent chat/history, and port forwarding.

### Cited Findings
- Turkish local apps market screen share heavily: Teamly 1080p60 plus watch-together; Mictim high-FPS screen share plus watch movies together; Void low-latency voice plus screen share [verified] — [Teamly review](https://hangisialinmali.com/teamly-on-inceleme/); [DonanımArşivi](https://forum.donanimarsivi.com/posts/11553540/); [thevoidhub](https://thevoidhub.com/llms.txt)
- Teamly reviewer flagged missing **noise suppression** as a gap, and praised the **Turkish-language UI** and lower RAM/CPU than Discord [verified] — [Teamly review](https://hangisialinmali.com/teamly-on-inceleme/)
- Mumble described as for groups that "cared more about control than polish". TeamSpeak's feature depth "can add friction" [verified] — [neoteo](https://www.neoteo.com/en/mumble-vs-teamspeak)
- Stoat's 2026 roadmap added video chat, screen sharing, GIF search, and push notifications, showing what users expect from a Discord alternative [verified] — [AlternativeTo July 2026](https://alternativeto.net/news/2026/7/group-chat-app-stoat-adds-video-chat-screen-sharing-gif-search-and-push-notifications/)
- Mumble has added noise suppression (RNNoise 0.2 in 1.6), listener attenuation, connection-quality stats, and accessibility work (1.5 RC3) [verified] — [Mumble 1.6 RC](https://www.mumble.info/blog/mumble-1.6.870-rc/); [Mumble blog](https://www.mumble.info/blog/)
- Mumble 1.5.901 fixed a long-standing hang with racing wheels/analog devices (a gamer-specific issue) [verified] — [Mumble blog](https://www.mumble.info/blog/)
- Mumble UX friction often reported: the audio wizard and certificate wizard on first run, needing server address/port, no persistent text history/offline messages, a dated Qt UI, and a weak mobile story [background] — [Mumble wiki](https://wiki.mumble.info/wiki/Main_Page)

### Inferences
- MVP feature list for the target users: invite link/room code (no IP/port typing), push-to-talk plus voice activity with RNNoise-class suppression, per-user volume and mute, talking indicators, low idle CPU/RAM (native, not Electron), Turkish/English UI, auto host election plus migration. Later: lightweight text chat in-room, overlay, then screen share (bandwidth-heavy for a home host, so it should be peer-to-viewer or optional).
- Screen share is the feature most likely to break the "host relays everything" model on Turkish home upload speeds. Treat it as a later or optional feature.

### Gaps
- No primary user survey or Reddit complaint threads were retrieved; the UX complaints list is partly background knowledge.
- Overlay demand/usage data not found.
