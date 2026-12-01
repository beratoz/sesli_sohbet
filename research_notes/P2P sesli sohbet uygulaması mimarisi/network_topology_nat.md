# Network Topology & NAT Traversal for a Host-Based P2P Voice Chat App (Turkey, 2–10 users)

Research date: 2026-12-01. Sources marked with their dates; Turkish ISP data is largely forum-based (no official CGNAT statistics published by ISPs or BTK were found).

---

## 1. Topology: Full-mesh vs Host-as-SFU (forwarding) vs Host-as-MCU (mixing)

### Takeaway
For **audio-only** at 2–10 people, full-mesh bandwidth is trivial (worst case ~0.5–1 Mbps upload per peer at N=10), so mesh is viable and gives the lowest path latency. Its real weakness is **connectivity** (N(N-1)/2 pairs must each traverse NAT) not bandwidth. Host-as-SFU puts a (N-1)² upload burden on the host (≈6.8 Mbps at N=10 / 64 kbps) and adds a hop; host-as-MCU keeps everyone's bandwidth flat but costs host CPU + an extra encode/decode (~one extra codec frame of delay). Recommended: **hybrid** — mesh by default, route a pair through the host (or TURN) only when that pair cannot connect directly.

### Cited Findings
- Mesh: each sender's uplink = per-stream bitrate × number of recipients (example: 1.5 Mbps × 10 = 15 Mbps for HD video); each participant receives N-1 streams; each outgoing stream needs its own encoder (the real CPU limit for video, ~3–4 parallel HW H.264 encodes on laptops) — [BlogGeek.me, "What is WebRTC P2P mesh and why it can't scale?" (2020-11-02)](https://bloggeek.me/webrtc-p2p-mesh/)
- BlogGeek's verdict for **video**: beyond 3 users, media-server topologies give better performance. For **audio-only**, the author (Tsahi Levent-Levi) guesses "10 or so users should be possible" but expects instability on slow connections; he also says he hasn't seen a mesh solution that works well in production — [BlogGeek.me (2020, comment replies)](https://bloggeek.me/webrtc-p2p-mesh/)
- Industry rule of thumb for video mesh: cap at ~4 participants because upload runs out first; 7-way video mesh needs ~9 Mbps upload — [Fora Soft, SFU/MCU/mesh topologies](https://www.forasoft.com/learn/video-streaming/articles-streaming/sfu-mcu-mesh-topologies); [Fora Soft architecture article](https://forasoft.com/blog/article/video-conferencing-system-architecture-805)
- SFU receives each stream once and forwards encoded packets without decoding; MCU decodes, mixes and re-encodes; SFU cost per port is several times lower than MCU — [BlogGeek.me, SFU glossary](https://bloggeek.me/webrtcglossary/sfu/); [BlogGeek.me, Multiparty alternatives](https://bloggeek.me/webrtc-multiparty-video-alternatives)
- Discord itself runs SFUs (hundreds of users per call) — [BlogGeek.me](https://bloggeek.me/webrtc-p2p-mesh/)
- Mumble: "Audio per packet" 10 ms vs 20 ms; smaller packets lower delay "at the cost of bandwidth use"; 20 ms recommended; Opus low-delay mode (≥64 kb/s) reduces latency by ~15 ms — [Mumble docs, Audio settings](https://www.mumble.info/documentation/user/audio-settings/)

### Bandwidth formulas & computed table (my calculation)
Per-packet overhead at 20 ms frames (50 packets/s): IPv4 20 B + UDP 8 B + RTP 12 B = 40 B → +16 kbps; WebRTC SRTP auth tag (10 B) → +4 kbps; total ≈ +20 kbps per stream (IPv6 adds another +8 kbps). Header sizes per [RFC 791](https://www.rfc-editor.org/rfc/rfc791), [RFC 768](https://www.rfc-editor.org/rfc/rfc768), [RFC 3550](https://www.rfc-editor.org/rfc/rfc3550). Wire rate ≈ **52 / 84 / 116 kbps** for Opus **32 / 64 / 96 kbps**. Using 10 ms frames doubles header overhead (+40 kbps/stream).

Formulas (r = wire rate per stream, all N peers talking simultaneously = worst case):
- **Mesh:** every peer up = (N-1)·r, down = (N-1)·r. Encodes: 1 if the same encoded packet is sent to all (possible in a custom app; WebRTC browser does one encoder per PeerConnection).
- **Host-SFU:** client up = r, client down = (N-1)·r; host up = (N-1)·r (own) + (N-1)(N-2)·r (forwarded) = **(N-1)²·r**; host down = (N-1)·r.
- **Host-MCU (mix-minus):** client up = r, down = r; host up = (N-1)·r, down = (N-1)·r; host CPU = (N-1) Opus decodes + (N-1) encodes (each listener gets a mix excluding themselves).

| N | Mesh up (=down) per peer @32/64/96 | SFU host upload @32/64/96 | SFU client down @64 | MCU host up @64 |
|---|---|---|---|---|
| 2 | 52 / 84 / 116 kbps | 52 / 84 / 116 | 84 | 84 |
| 3 | 104 / 168 / 232 | 208 / 336 / 464 | 168 | 168 |
| 4 | 156 / 252 / 348 | 468 / 756 / 1,044 | 252 | 252 |
| 5 | 208 / 336 / 464 | 832 / 1,344 / 1,856 | 336 | 336 |
| 6 | 260 / 420 / 580 | 1,300 / 2,100 / 2,900 | 420 | 420 |
| 8 | 364 / 588 / 812 | 2,548 / 4,116 / 5,684 | 588 | 588 |
| 10 | 468 / 756 / 1,044 | 4,212 / 6,804 / 9,396 | 756 | 756 |

### Inferences
- Bandwidth is **not** what breaks audio mesh at N ≤ 10: worst-case 1.04 Mbps upload at 96 kbps Opus, and with voice activity detection/Opus DTX only 1–3 people typically talk at once, so real traffic is a fraction. Host-SFU at N=10 / 96 kbps needs ~9.4 Mbps host upload, which can exceed VDSL-era Turkish upload speeds (see Gaps).
- **Latency:** mesh = single direct path (lowest). SFU/relay via host adds roughly RTT(A→host) + RTT(host→B) − RTT(A→B); within Turkey this is plausibly +5–30 ms one-way depending on routing (inference; no Turkish measurement found). MCU adds the SFU hop plus jitter-buffer + decode + mix + re-encode (≥ one Opus frame, 10–20 ms, plus host jitter buffer ~20–60 ms) — the worst option for latency.
- **CPU/RAM:** Opus encode/decode of one voice stream is cheap on desktop CPUs; MCU at N=10 means ~9 decodes + 9 encodes on the host — feasible but the host (who is gaming) bears it. SFU forwarding is near-zero CPU. Mesh with a single shared encode is cheapest overall.
- **Where mesh actually breaks down:** connectivity. N=10 → 45 peer pairs must each succeed at NAT traversal; with ~90% per-pair success (see §3) the chance that *at least one* pair fails is high (pairs are correlated — failures cluster on peers behind symmetric NAT/CGNAT — so not simply 0.9^45, but the point stands). Hence: mesh + per-pair fallback via host or TURN.
- Verdict on prior claim "**mesh is lowest-latency for 4–6 people**": **Correct but incomplete** — mesh is lowest-latency for any N as long as every pair connects directly and upload suffices; for audio this holds up to ~10. The 4–6 ceiling comes from video literature, not audio.

### Gaps
- No public measurement of Turkish residential upload speeds by package was gathered here (TT/Superonline fiber vs VDSL upload ratios); BTK quarterly reports would be the source.
- No published intra-Turkey peer-to-peer RTT measurements found.

---

## 2. CGNAT, public IPv4 and IPv6 in Turkish ISPs

### Takeaway
CGNAT is **common but not universal** in Turkey and depends heavily on ISP and region; no ISP or BTK publishes official CGNAT percentages. TurkNet and Superonline are widely reported to use CGNAT by default; Türk Telekom is region-dependent and often gives a dynamic public IPv4 on request; mobile operators should be assumed CGNAT. Turkey's IPv6 adoption is only **~20% (2026)**, so IPv6 helps some pairs but cannot replace IPv4 NAT traversal.

### Cited Findings
- CGNAT detection: if the modem's WAN IP differs from the IP shown by "what is my IP" sites, or WAN IP is in 100.64.0.0/10, you are behind CGNAT — [natchecker.com, "Türk Telekom CGNAT'tan Statik IP Olmadan Nasıl Çıkılır?" (2026-10-30)](https://natchecker.com/tr/blog/turk-telekom-cgnat-cikarma-statik-ip-olmadan)
- Türk Telekom: recommended first step is asking customer service for a **dynamic public IPv4** (free) without buying static IP; availability depends on account, region and package; static IP is paid (price not stated, varies individual/corporate) — [natchecker.com (2026-10-30)](https://natchecker.com/tr/blog/turk-telekom-cgnat-cikarma-statik-ip-olmadan)
- Türk Telekom: forum users report getting public dynamic IPv4 is region-dependent (cities with plentiful IPv4 get public IPs, others are placed in CGNAT); another says a significant share of TT subscribers are *not* in CGNAT — [DonanımHaber, "Türk Telekom fiber CGNAT nasıl çıkılır"](https://forum.donanimhaber.com/turk-telekom-fiber-cgnat-nasil-cikilir--162137943); [DonanımHaber, TurkNet gigabit ve CGNAT](https://forum.donanimhaber.com/turknet-gigabit-ve-cgnat--162727160-2)
- Türk Telekom's own wholesale (PTS) document confirms CGNAT is used to assign virtual IPs depending on real-IP resource availability — [Türk Telekom Toptan, PTS uygulama esasları (2022)](https://toptan.turktelekom.com.tr/media/4m2dgio3/tt-pts-hizmeti-uygulama-esaslari-150422.pdf)
- TurkNet: users report no package offers port forwarding/public IP by default; static IP purchase required to leave CGNAT pool (disputed by some users) — [DonanımHaber, TurkNet CGN IP havuzundan çıkmak istiyorum](https://forum.donanimhaber.com/turknet-cgn-ip-havuzundan-cikmak-istiyorum--143570056); [DonanımHaber, TurkNet gerçek IP alamama](https://forum.donanimhaber.com/turknet-gercek-ip-alamama-sorunu-cgn-ip-havuzu--126047390); [Technopat, Concerns on TurkNet port forwarding](https://www.technopat.net/sosyal/konu/concerns-on-turknet-port-forwarding.2224421/?amp=1)
- Superonline: a user on EA's Battlefield forum states Superonline uses CGNAT (multiple users share one IPv4) due to IPv4 exhaustion — [EA Forums, Battlefield 6 technical issues](https://forums.ea.com/discussions/battlefield-6-technical-issues-en/re-error-code-186001s51001s16054882630-2146631680q/12790783)
- Vodafone (fixed): one old forum post said most provinces were in CGN except Ankara at the time — **old, undated, unverified** — [DonanımHaber](https://forum.donanimhaber.com/m_119483888/tm.htm)
- Static IP was once cited as ~12 TL/month on one forum (likely outdated price) — [Technopat statik IP tag](https://www.technopat.net/sosyal/etiket/statik-ip/?amp=1)
- Turkey IPv6: **20%** of users can access resources over IPv6 (2026; Asia average 40%) — [Internet Society Pulse, Turkey report](https://pulse.internetsociety.org/en/reports/TR/). Earlier: ~19% — same source (undated snapshot); RIPE NCC (Nov 2023) called Turkey's IPv6 capability "extremely low" despite IPv4 scarcity — [RIPE NCC Internet Country Report Türkiye (Nov 2023)](https://telkoder.org.tr/wp-content/uploads/2023/11/RIPE_NCC_Internet_Country_Report_Turkiye_November_2023.pdf)
- Türk Telekom reportedly began handing out IPv6 to some residential users around May 2025 (forum reports, not official); another user was told by customer service IPv6 was for corporate lines only — [DonanımHaber, "Türk Telekom IPv6 vermeye başladı"](https://forum.donanimhaber.com/turk-telekom-ipv6-vermeye-basladi--161264847); [R10.net (2025-05-21)](https://www.r10.net/internet-operatorleri/4456368-turk-telekom-ipv6-vermeye-mi-basladi.html); [Techolay, TT IPv6 dağıtımına başladı](https://techolay.net/sosyal/konu/turk-telekom-ipv6-dagitimina-basladi.113752/page-4?amp=1)
- TurkNet IPv6 support discussed on Technopat (status unclear) — [Technopat, TurkNet IPv6 Desteği](https://www.technopat.net/sosyal/konu/turknet-ipv6-destegi.1160078/)
- Global comparison: Google measured >50% native IPv6 access worldwide on 28 March 2026 — [APNIC blog, "Google hits 50% IPv6" (2026-04-28)](https://blog.apnic.net/2026/04/28/google-hits-50-ipv6)
- IPv6 removes NAT but not stateful firewalls; peers still need simultaneous-send traversal and a coordination channel — [Tailscale, How NAT traversal works](https://tailscale.com/blog/how-nat-traversal-works)
- Türk Telekom has ~41% fixed broadband market share — [Internet Society Pulse TR](https://pulse.internetsociety.org/en/reports/TR/)

### Inferences
- Verdict on prior claim "**Most Turkish ISPs keep subscribers in CGNAT**": **Partly true / overstated.** TurkNet and Superonline appear CGNAT-by-default; TT (largest ISP, ~41%) often gives public dynamic IPv4 or will on request; mobile is CGNAT. Safer phrasing: "A large share of Turkish home users, especially on TurkNet/Superonline and all mobile, are behind CGNAT; TT users can often get a public IP free on request." No official figures exist.
- Practical app feature: detect CGNAT automatically (compare local gateway/UPnP-reported WAN IP vs STUN-reflexive IP, flag 100.64.0.0/10) and prefer a non-CGNAT user as host.
- IPv6: with ~20% adoption, the chance that *both* peers of a pair have working IPv6 is roughly 4–10% (if independent) — useful as an extra ICE candidate, not a strategy. Always gather IPv6 candidates (ICE does this) since IPv6 firewall pinholes are generally easy to punch.

### Gaps
- No per-ISP APNIC IPv6 numbers retrieved (stats.labs.apnic.net page rendered without data). Superonline (AS34984), Vodafone (AS15897), Turkcell mobile (AS16135), TurkNet (AS12735) IPv6 status unknown from authoritative sources.
- No official CGNAT percentages from ISPs or BTK. Mobile CGNAT in Turkey assumed from global practice, not verified with a Turkish source.
- Current static IP prices per ISP not found.

---

## 3. UDP hole punching success rates & how often a relay is needed

### Takeaway
Direct UDP connectivity succeeds in roughly **70–90%** of attempts depending on methodology: iroh claims ~9/10 configurations, Tailscale estimates >90% for STUN + simultaneous send, and the largest academic study (libp2p/IPFS, 4.4M attempts) measured **70% ± 7.1%** conditional success, with **~83% for port-restricted cone** but only **~40% for symmetric NAT**. Budget for a relay for **~10–30% of peer pairs**, more when both sides are behind CGNAT/symmetric NAT.

### Cited Findings
- libp2p DCUtR (IMC '26, Trautwein et al.): **70% ± 7.1%** conditional hole-punch success (given relay reservation and address discovery succeeded); 4.4M+ attempts, 85,000+ networks, 167 countries; TCP and QUIC statistically indistinguishable (~70%) — [arXiv 2510.27500 "Challenging Tribal Knowledge"](https://arxiv.org/html/2510.27500v1); [ProbeLab publication page](https://probelab.io/publications/large-scale-measurement-of-nat-traversal-for-the-decentralized-web-a-case-study-of-dcutr-in-ipfs/)
- ProbeLab follow-up (2026-08-03) per NAT class: Port-Restricted Cone **82.9%** (3,042/3,669), Symmetric **39.7%** (213/536, flagged doubtful), APDF-unresolved 37.0%, full-cone 52% (small n), unresolved 49.5%. NAT type distribution among 43,684 classified peers: public/full-cone 8.3%, port-restricted cone 19.6%, APDF-mapping-unresolved 42.5%, symmetric 3.9%; ~91% of peers behind NAT; ~36% of NAT'd peers never got a relay reservation — [ProbeLab, "Can libp2p punch through NATs?" (2026-08-03)](https://probelab.io/blog/can-libp2p-punch-through-nats/)
- Earlier libp2p measurement (2022): ~72% success over ~13,300 attempts from one home client — [ProbeLab IPFS þing talk](https://probelab.io/talks/libp2p-nat-hole-punching-success-rate/)
- iroh: "roughly 9 out of 10 network configurations allow a direct connection"; deterministic implementation so a pair that connects once tends to keep doing so — [iroh docs, Holepunching](https://docs.iroh.computer/concepts/holepunching). Third-party: ~90% hole-punch success in production and ~95% of data volume on direct paths (unverified vs n0 source) — [Pinggy blog, "Iroh 1.0: Dial keys, not IPs"](https://pinggy.io/blog/iroh_1_0_dial_keys_not_ips/)
- Tailscale: hole punching generally works when at least one side has endpoint-independent mapping ("easy NAT"); one hard (endpoint-dependent/symmetric) NAT is a significant obstacle; two hard NATs essentially require a relay (birthday-paradox: 256 ports on hard side → 174 probes for 50%, 1,024 for 98%, 2,048 for 99.9%; two hard NATs → ~170,000 probes per side for 99.9%, ~28 min at 100 pps). Estimate: basic STUN + simultaneous send gives direct connection >90% of the time (author estimate). UDP NAT timers often ~30 s → keepalives needed. Some networks block all UDP except DNS → need TCP/HTTPS relay fallback — [Tailscale, How NAT traversal works](https://tailscale.com/blog/how-nat-traversal-works)
- CGNAT is double NAT; it breaks UPnP/NAT-PMP/PCP (only affects nearest NAT), and two peers behind the same CGNAT need hairpinning, often unsupported → relay — [Tailscale](https://tailscale.com/blog/how-nat-traversal-works)
- Ford, Srisuresh & Kegel (USENIX 2005): UDP hole punching worked with ~82% of NATs tested in their NAT Check survey (TCP ~64%) — [Ford et al., "Peer-to-Peer Communication Across Network Address Translators" (2005)](https://bford.info/pub/net/p2pnat/) *(figure from my knowledge of the paper; page not re-fetched in this session)*
- NAT behavior terminology (endpoint-independent vs address/port-dependent mapping & filtering) — [RFC 4787](https://www.rfc-editor.org/rfc/rfc4787); ICE procedure (gather host/srflx/relay candidates, connectivity checks, nominate best pair) — [RFC 8445](https://www.rfc-editor.org/rfc/rfc8445); TURN — [RFC 8656](https://www.rfc-editor.org/rfc/rfc8656) (obsoletes [RFC 5766](https://www.rfc-editor.org/rfc/rfc5766))

### Inferences
- For a Turkish group where some peers are on CGNAT (TurkNet/Superonline/mobile), per-pair direct success will be at the lower end (~70%) for pairs involving those peers; pairs involving a TT user with public IPv4 should be near 100%.
- Design: use ICE-style "try all candidates in parallel, start on relay, upgrade to direct" (Tailscale/iroh approach) so audio starts instantly and improves.
- Choosing the host: prefer the peer with public IPv4 / endpoint-independent NAT / UPnP mapping — they can be reached by everyone, making the host a natural relay for failing pairs.

### Gaps
- No Turkey-specific NAT type distribution or hole-punch measurements found.

---

## 4. Relay/TURN options, costs, latency; STUN servers; VPS location

### Takeaway
Cheapest robust option: **host acts as relay for failing pairs** + a **self-hosted coturn (or iroh-relay) on a ~$5/month VPS** as last resort (when the host itself is unreachable). Free alternatives exist: **Cloudflare Realtime TURN** (1,000 GB/month free, then $0.05/GB) and **Metered Open Relay** (20 GB/month free, account required). Voice relay traffic is tiny (~84 kbps per stream ≈ 38 MB/hour), so free tiers cover a friend group comfortably. Google public STUN works but has **no published terms/SLA**.

### Cited Findings
- Cloudflare Realtime TURN/SFU: **1,000 GB/month free egress shared between TURN and SFU, then $0.05/GB**; billed on data from Cloudflare edge to TURN client — [Cloudflare Realtime pricing](https://developers.cloudflare.com/realtime/pricing/); [Cloudflare TURN FAQ](https://developers.cloudflare.com/realtime/turn/faq/). (An older Cloudflare page said TURN is free only when used with the SFU — likely outdated — [Cloudflare Calls TURN FAQ (older)](https://developers.cloudflare.com/calls/turn/faq))
- Cloudflare TURN service overview (anycast, also offers STUN) — [Cloudflare TURN Service](https://developers.cloudflare.com/realtime/turn/)
- Metered Open Relay: **20 GB free TURN per month**, free account + API key required (anti-abuse); an older Metered post said 50 GB; Metered paid plans' free trial lists 500 MB — [Metered Open Relay](https://metered.ca/tools/openrelay/); [Metered signaling page](https://www.metered.ca/tools/openrelay/webrtc-signaling-server/); [Metered pricing](https://metered.ca/stun-turn)
- Google public STUN (stun.l.google.com:19302): **no official SLA, terms or published rate limits found**; third-party guides warn against relying on it alone in production; one June 2025 report of 401 Unauthorized responses (single report, unconfirmed) — [Google Groups discuss-webrtc thread](https://groups.google.com/g/discuss-webrtc/c/0E_B-ijPZiU); [VideoSDK guide](https://www.videosdk.live/developer-hub/stun-turn-server/google-stun-server); Google does not provide free TURN — [BlogGeek.me, "Why doesn't Google provide a free TURN server?"](https://bloggeek.me/google-free-turn-server/)
- Coturn self-hosting guides — [Metered, coturn](https://metered.ca/blog/coturn); [DEV, setting up coturn](https://dev.to/alakkadshaw/how-to-setup-and-configure-turn-server-using-coturn-4oec). Frankfurt VPS from ~$5.50/month — [SSD Nodes, Frankfurt VPS (TR)](https://www.ssdnodes.com/learn/lang/tr/vps-hosting-frankfurt)
- Tailscale DERP relays: run over HTTP(S) (works where UDP is blocked), forward encrypted packets by public key; also serve as the coordination side channel; connections start relayed and upgrade — [Tailscale](https://tailscale.com/blog/how-nat-traversal-works)
- iroh: QUIC-based; relay used for initial connection, then datagrams move to the direct path once holepunched (QUIC multipath; iroh 1.0 released) — [iroh, QUIC multipath blog](https://iroh.computer/blog/iroh-on-QUIC-multipath); [iroh 0.96 release](https://iroh.computer/blog/iroh-0-96-0-the-quic-multipaths-to-1-0); [Pinggy, iroh 1.0](https://pinggy.io/blog/iroh_1_0_dial_keys_not_ips/)
- Istanbul ↔ Frankfurt latency: vendor claims 30–40 ms (Valebyte) / 25–40 ms Central Europe→Istanbul; forum globalping measurements ~22–27 ms; Amsterdam→Istanbul IP ~34 ms — [Valebyte, Best VPS in Istanbul 2026](https://valebyte.com/en/blog/best-vps-in-istanbul-2026-review-and-prices/); [LowEndTalk comment](https://lowendtalk.com/discussion/comment/4564417/); [LowEndTalk comment](https://lowendtalk.com/discussion/comment/4521730/). Istanbul DCs exist (e.g., Zenlayer, with looking glass) — [Zenlayer Istanbul](https://cloud.zenlayer.com/datacenters/istanbul)

### Inferences
- Traffic math: one relayed 64 kbps Opus stream ≈ 84 kbps ≈ 38 MB/hour per direction. A 5-person group with 2 relayed peers, 4 h/day → roughly 2 × 4 streams × 38 MB × 4 h ≈ 1.2 GB/day ≈ 36 GB/month worst case (everyone talking constantly); realistically far less with VAD/DTX. Fits Cloudflare's free 1,000 GB; may exceed Metered's 20 GB for heavy groups.
- Relay latency: Turkish peer → Frankfurt relay → Turkish peer adds ~2 × 25–40 ms ≈ 50–80 ms extra RTT vs a direct intra-Turkey path; an Istanbul VPS would add only a few ms but Istanbul VPS are typically pricier (inference; prices not compared). Cloudflare anycast TURN likely terminates in/near Istanbul (Cloudflare has Istanbul PoPs — not verified in this session).
- Using the host as relay is the lowest-latency fallback when the host is in Turkey and reachable (public IP/UPnP).
- Verdict on prior claim "**Google public STUN servers can be used freely**": **Practically yes, formally unclear** — widely used, no cost, but no published ToS/SLA/limits; for an open-source app ship a list (Cloudflare `stun.cloudflare.com`, Google, own coturn) and let users override. STUN is cheap to self-host on the same VPS as TURN.

### Gaps
- Tailscale DERP public relays are for Tailscale clients only; self-hosted derper licensing/usage outside Tailscale not verified in this session.
- n0 public relay usage limits for third-party production apps not verified.
- Cloudflare Istanbul PoP for TURN not verified; no Istanbul VPS price comparison gathered.

---

## 5. UPnP / NAT-PMP / PCP on Turkish ISP modems

### Takeaway
No authoritative source states whether UPnP is enabled by default on ISP-supplied ZTE/Huawei/TP-Link/Vestel modems in Turkey. Regardless, UPnP is **useless behind CGNAT** (it only maps the home router, not the carrier NAT). Implement UPnP-IGD + NAT-PMP/PCP opportunistically, but don't rely on it.

### Cited Findings
- Port mapping protocols remove one NAT layer but may be absent, disabled by default or by policy; they break under double NAT/CGNAT since they only affect the nearest NAT — [Tailscale](https://tailscale.com/blog/how-nat-traversal-works)
- Forum consensus: under CGNAT, opening ports on the home modem does not work because an upstream carrier router blocks it — [Netgate forum (TR), CGNAT ile UPnP çalışmaması](https://forum.netgate.com/topic/182796/cgnat-ile-upnp-%C3%A7al%C4%B1%C5%9Fmamas%C4%B1-sorununun-%C3%A7%C3%B6z%C3%BCm%C3%BC/1); [DonanımHaber, Türk Telekom port açmak](https://forum.donanimhaber.com/turktelekom-port-acmak--145979779)
- Superonline: one user reports ports opened after switching to Superonline's own modem — [Technopat/DonanımHaber discussion via search](https://www.technopat.net/sosyal/konu/port-nasil-acilir.4132561/)
- Türk Telekom distributes modem manuals (e.g., Huawei LG8245X6-50 fiber, Vestel EGW9350, TP-Link VX231, ZTE H1601) — UPnP defaults not confirmed in this session — [TT Huawei LG8245X6-50 manual](https://www.turktelekom.com.tr/tt-destek/Documents/Huawei-LG8245X6-50-fiber-modem-kullanim-kilavuzu.pdf); [TT TP-Link VX231 QSG](https://turktelekom.com.tr/tt-destek/Documents/TP-Link_VX231_QSG_Web.pdf)

### Inferences
- Order of attempts: PCP → NAT-PMP → UPnP-IGD (cheap, ~100 ms each); if the mapped external IP is private/100.64/10 or differs from STUN result → user is behind CGNAT → mapping is useless.
- Expose a UI hint: "Your connection is behind CGNAT; ask your ISP for a public IP (Türk Telekom often does this free)".

### Gaps
- UPnP default state on TT/Superonline/Vodafone/TurkNet supplied modems unverified; would need reading modem manuals or user reports per model.

---

## 6. Host migration

### Takeaway
Standard pattern: detect host loss by heartbeat/consent timeout → deterministic successor (oldest member by join order, or lowest ID) → successor announces itself and peers reconnect. Because voice state is tiny (member list, mute flags), migration can be near-instant; the main cost is detection time. Recommended: heartbeat ~1 s, declare host dead after ~3–5 s of silence (voice-appropriate), with deterministic join-order successor that every peer computes locally.

### Cited Findings
- Microsoft DirectPlay 8 P2P host migration: started when a peer detects disconnect with host; the **oldest client** (longest connected, from the name table) becomes the candidate, syncs name-table versions, then announces itself; sessions can split into multiple candidates if several links fail — [Microsoft Open Specs MC-DPL8CS §1.3.6](https://learn.microsoft.com/en-us/openspecs/windows_protocols/mc-dpl8cs/c188116b-228c-4c39-9959-381845f3d1af)
- Patent US7177950: peer with the lowest version number is host-elect — [USPTO 7177950](https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/7177950)
- Unity Netcode for Entities: host loss detected via Relay connection timeout (**10 s**, keepalive 10 s); lobby host election delay default 120 s, configurable min 5 s — [Unity Netcode host migration](https://docs.unity3d.com/Packages/com.unity.netcode@1.5/manual/host-migration/host-migration-intro.html)
- Unity UNet (legacy): host-only data is lost when host disconnects; peers reconnect to new host with old connection IDs — [Unity UNet Host Migration](https://docs.unity3d.com/es/2018.3/Manual/UNetHostMigration.html)
- Event-log replay approach: new host retransmits last event received from prior host instead of transferring full state — [Google Patents US8972548](https://patents.google.com/patent/US8972548)
- ICE consent freshness: consent checks every ~5 s (randomized 4–6 s), consent lost after 30 s without response — [RFC 7675](https://www.rfc-editor.org/rfc/rfc7675) *(values from my knowledge of the RFC; not re-fetched)*
- NAT UDP mapping timers often ~30 s → keepalives required — [Tailscale](https://tailscale.com/blog/how-nat-traversal-works)

### Inferences
- In a hybrid mesh, host loss does not kill audio between directly connected peers; only control-plane duties (membership, relaying for failing pairs) need migrating — so migration is low-risk.
- Suggested values (inference, tuned for voice): heartbeat every 1 s over the existing data channel; suspect after 3 missed (3 s), declare dead at 5 s; successor = earliest-joined remaining member (ties broken by lowest peer ID); successor waits a short grace (~500 ms) then broadcasts "I am host, epoch N+1"; higher epoch wins in split-brain. Keep NAT keepalives every ≤15–25 s on idle paths.
- Prefer re-election weighting toward peers with public IP/UPnP/low CPU load rather than pure join order, but fall back to join order for determinism.

### Gaps
- No voice-specific (e.g., Mumble/TeamSpeak/Discord) host-migration timeout values found; recommended numbers above are reasoned, not sourced.

---

## 7. Verification of previous AI claims (summary)

### Takeaway
- "Most Turkish ISPs keep subscribers in CGNAT" → **overstated**: common on TurkNet, Superonline, mobile; TT often public or public on request; no official data.
- "Google public STUN servers can be used freely" → **de facto yes, no formal ToS/SLA**; don't rely on a single STUN provider.
- "Mesh is lowest-latency for 4–6 people" → **true but the limit is wrong for audio**: mesh is lowest latency up to ~10 for voice if every pair connects; the binding constraint is NAT connectivity, not bandwidth.

### Cited Findings
- See §2 (CGNAT: [natchecker 2026-10-30](https://natchecker.com/tr/blog/turk-telekom-cgnat-cikarma-statik-ip-olmadan), [DonanımHaber](https://forum.donanimhaber.com/turk-telekom-fiber-cgnat-nasil-cikilir--162137943)), §4 (STUN: [Google Groups](https://groups.google.com/g/discuss-webrtc/c/0E_B-ijPZiU)), §1 (mesh: [BlogGeek.me](https://bloggeek.me/webrtc-p2p-mesh/)), §3 (hole punching: [ProbeLab 2026](https://probelab.io/blog/can-libp2p-punch-through-nats/)).

### Inferences
- Recommended architecture: **hybrid mesh with host-as-coordinator** — signalling/rendezvous via a tiny server (or the host if reachable), ICE-style candidate gathering (host, IPv6, srflx via STUN, UPnP/PCP mapping, relay), direct mesh for pairs that connect, forward through host for pairs that don't, TURN (Cloudflare free tier or self-hosted coturn in Frankfurt/Istanbul) only when the host itself is unreachable. Elect a host that is not behind CGNAT whenever possible.

### Gaps
- No quantitative Turkey-specific NAT-type or hole-punching dataset exists in public sources found.
