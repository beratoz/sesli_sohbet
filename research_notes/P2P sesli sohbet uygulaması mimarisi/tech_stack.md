# Implementation Tech Stack for a Lightweight P2P Voice Chat App (late 2026)

Research date: 2026-12-01. Scope: languages, transport/networking libs, Opus bindings, audio I/O, UI frameworks, RAM baselines, browser option, distribution, recommended stacks.
Source note: URLs marked "(canonical, not re-fetched this session)" are well-known project pages cited for basic facts. They were not re-checked during this research, so the report writer should treat them as lower confidence than the fetched sources.

---

## 1. Transport: full WebRTC vs custom UDP+Opus (Mumble-style) vs QUIC datagrams (RFC 9221)

### Takeaway
For a friends-only, host-centric voice app, a custom path (Opus frames over an unreliable channel) is simpler and lighter than a full WebRTC stack. **iroh** (QUIC + hole punching + relay fallback, 1.0 released June 2026) gives NAT traversal "for free," and QUIC datagrams avoid head-of-line blocking. Full WebRTC is only worth it if a browser client is required.

### Cited Findings
**QUIC datagrams / RTP-over-QUIC**
- RFC 9221 defines an unreliable DATAGRAM frame for QUIC, so data is not retransmitted, but it still gets QUIC encryption and congestion control. — [RFC 9221](https://www.rfc-editor.org/rfc/rfc9221) (canonical, not re-fetched this session)
- The IETF RTP-over-QUIC (RoQ) drafts note that datagrams avoid unnecessary retransmissions, which suits real-time media. They also warn that QUIC's congestion controller can buffer some packets during loss recovery, so those packets arrive later than an RTP sender wants. RoQ defines no congestion control or rate adaptation of its own, and it targets point-to-point use. — [draft-ietf-avtcore-rtp-over-quic-08 (Feb 2024)](https://datatracker.ietf.org/doc/html/draft-ietf-avtcore-rtp-over-quic-08); [draft-07](https://www.ietf.org/archive/id/draft-ietf-avtcore-rtp-over-quic-07.html)
- Perkins & Ott (2018): interactive apps use RTP over UDP because of strict latency bounds. QUIC's reliable streams make real-time traffic hard to carry, so the paper proposes datagram-style extensions. — [core.ac.uk PDF](https://core.ac.uk/download/161514827.pdf)
- An arXiv 2025 study compares MoQ, RoQ and WebRTC for XR remote rendering. Its abstract claims about 30% lower latency and 60% faster connection setup for QUIC-based protocols. These figures come from the abstract only; the full numbers were not verified. — [arXiv 2505.22132](https://www.arxiv.org/pdf/2505.22132)

**Mumble model (baseline for "custom UDP + Opus")**
- Mumble sends Opus voice packets over UDP, encrypted with OCB-AES128. If UDP fails it tunnels voice over the TLS/TCP control connection. — [Mumble protocol docs: voice data](https://mumble-protocol.readthedocs.io/en/latest/voice_data.html) (canonical, not re-fetched this session)

**Discord model**
- Discord's voice uses WebRTC tech with Opus. Its native client uses a customized WebRTC media engine, and voice goes through Discord's SFU servers (not P2P). — [Discord blog: How Discord handles 2.5M concurrent voice users using WebRTC (2018)](https://discord.com/blog/how-discord-handles-two-and-half-million-concurrent-voice-users-using-webrtc) (canonical, not re-fetched this session)

### Inferences
- **Latency:** raw UDP and QUIC datagrams should give near-identical one-way latency. The QUIC overhead is about 20–40 bytes of header/AEAD per packet plus crypto CPU, which is negligible at about 50 packets/s of 20 ms Opus frames. The main latency risk is QUIC congestion-control pacing during loss. Mitigate it by keeping the audio bitrate far below link capacity (Opus at 32–96 kbps).
- **NAT traversal:** custom UDP means writing STUN/hole-punching yourself or depending on port forwarding (Mumble/TeamSpeak require the server host to open a port). WebRTC brings ICE/STUN/TURN but needs a signaling channel and a TURN server. iroh brings hole punching plus relay fallback plus discovery by public key in one crate.
- **Complexity, from lowest:**
  1. iroh + datagrams: one crate gives NAT traversal, encryption, and an unreliable channel. You write your own jitter buffer and FEC/PLC, which Opus provides.
  2. Custom UDP: smallest dependency set, but you implement NAT traversal, encryption and reconnection yourself.
  3. WebRTC (str0m/libdatachannel): you get SRTP/RTCP/NACK/jitter logic and browser interop, but SDP/ICE/DTLS complexity is high.
  4. Google libwebrtc: best quality features (AEC3, NetEq jitter buffer, AGC, NS), but very heavy to build.

### Gaps
- No direct measured comparison of one-way audio latency for QUIC datagrams vs raw UDP vs SRTP on the same hardware was found.
- No source covers how QUIC congestion-control interaction affects latency for low-bitrate Opus specifically.

---

## 2. Networking libraries: status, audio support, license

### Takeaway
Rust has the best options in 2026. **iroh 1.0** (stable, June 2026) suits a P2P-first design. **str0m** (sans-IO, actively released, has Opus packetization) is the lean WebRTC choice. **webrtc-rs** is mid-transition: the Tokio-based 0.17 line is frozen and the sans-IO 0.20 line is new. **libdatachannel** (C/C++) is the lean non-Google WebRTC option with media-track support. Google libwebrtc is powerful but very heavy.

### Cited Findings
**iroh (n0-computer, Rust)**
- **Release:** iroh 1.0 was announced 2026-06-15; docs.rs latest is 1.0.3. — [iroh blog: Iroh 1.0 – Dial Keys, not IPs](https://iroh.computer/blog/v1); [docs.rs iroh 1.0.3](https://docs.rs/crate/iroh/1.0.3)
- **Features:** QUIC multipath, QUIC NAT traversal, local-first discovery without internet, WASM/browser build, custom transports, and FFI for Python/Node/Swift/Kotlin. The blog says "95% of data transferred in a connection pass directly between devices." — [iroh blog v1](https://iroh.computer/blog/v1)
- **Public relays:** n0's public relays are rate-limited for relayed traffic, and the limits "can change at any time" (no numbers given). Support windows: v0.35.x until 2026-12-31; v0.9x and 1.0 RCs until 2026-09-30. — [iroh blog v1](https://iroh.computer/blog/v1)
- **Hole punching:** iroh tries direct hole punching first and falls back to relay servers. Once a direct path exists, the relay is no longer involved. The relay code is open source and includes a CLI to self-host. — [docs.rs iroh 1.0.0](https://docs.rs/crate/iroh/1.0.0); [iroh-relay 1.0.0](https://docs.rs/crate/iroh-relay/1.0.0)
- **Hard NAT and relay access control:** the 1.0 RC notes list "hard-NAT holepunching" and pluggable relay access control. — [iroh 1.0.0-rc.1 blog](https://iroh.computer/blog/iroh-1-0-0-rc-1)
- **Datagrams:** iroh is built on a quinn fork (iroh-quinn), which exposes QUIC unreliable datagrams. The iroh docs suggest datagrams when "automatic fragmentation and retransmission is not desired." They also suggest raising stream priority for audio when it shares a connection with video. — [iroh docs: using QUIC](https://docs.iroh.computer/protocols/using-quic); [iroh docs: streaming](https://docs.iroh.computer/protocols/streaming); [iroh-quinn source](https://docs.rs/iroh-quinn/0.16.1/src/iroh_quinn/lib.rs.html)

**Voice over iroh projects (prior art)**
- **callme** (n0-computer): an "experimental" P2P audio calling library and tool. It uses cpal for device I/O, Opus encoding, and optional echo cancellation. Transport is **iroh-roq** (RTP over QUIC). It has CLI and egui front-ends for Windows/Linux/macOS/Android. License is MIT/Apache-2.0. Activity is small: about 67 commits, 104 stars, and no releases. — [github.com/n0-computer/callme](https://github.com/n0-computer/callme)
- **iroh-roq:** "RTP over QUIC implemented as iroh protocol," following the IETF RoQ draft. — [docs.rs iroh-roq 0.1.0](https://docs.rs/crate/iroh-roq/0.1.0)
- **iroh-live** (n0): an experimental audio/video livestreaming toolkit over iroh that uses moq-rs (Media over QUIC). Audio is Opus. — [github.com/n0-computer/iroh-live](https://github.com/n0-computer/iroh-live)
- **xoq:** has an audio server that bridges a local mic/speaker to remote clients over iroh. On macOS it uses Voice Processing IO for AEC/NS/AGC. — [xoq audio_server.rs](https://docs.rs/crate/xoq/0.3.6/source/src/audio_server.rs)

**str0m (Rust, sans-IO WebRTC)**
- **Design:** sans-IO. The `Rtc` instance does no network I/O and has no internal threads or async tasks; time and network events are fed in as inputs. — [str0m README (docs.rs)](https://docs.rs/crate/str0m/0.7.0/source/README.md)
- **Audio:** it has an Opus packetizer/depacketizer, and audio runs at a 48 kHz clock. That means it supports real media tracks (RTP/SRTP), not just data channels. — [str0m packet module](https://docs.rs/crate/str0m/0.20.0/source/src/packet/mod.rs); [docs.rs str0m](https://docs.rs/str0m)
- **Activity:** recent versions are 0.23.x. It uses edition 2024 and MSRV 1.85 (as of 0.20). This shows active, frequent releases. — [docs.rs str0m 0.23.1](https://docs.rs/crate/str0m/0.23.1); [str0m 0.20 Cargo.toml](https://docs.rs/crate/str0m/0.20.0/source/Cargo.toml)
- **License:** MIT. — [github.com/algesten/str0m](https://github.com/algesten/str0m) (canonical, not re-fetched this session)

**webrtc-rs (Rust)**
- **v0.17.0** (Jan 2026) is the "final feature release" of the Tokio-coupled implementation. The project cites callback-based leaks (about 109 KiB per connection), tight Tokio coupling and deadlock risk. The 0.17.x line now gets bug fixes only. — [webrtc.rs blog 2026-01-31](https://webrtc.rs/blog/2026/01/31/webrtc-v0.17.0-feature-freeze-sansio-shift.html)
- **v0.20.x** is the sans-IO rewrite, built on the `rtc` core crate with Tokio and smol backends. The current README recommends 0.20.x for new projects (latest seen: 0.20.3). An earlier README from Feb 2026 recommended staying on 0.17 until 0.20 stabilized, so the 0.20 line is very young. — [docs.rs webrtc 0.20.3](https://docs.rs/crate/webrtc/0.20.3); [webrtc-rs README](https://raw.githubusercontent.com/webrtc-rs/webrtc/master/README.md); [rtc 0.21.1](https://docs.rs/crate/rtc/0.21.1)

**libdatachannel / libjuice (C/C++, Paul-Louis Ageneau)**
- libdatachannel 0.24.1 shipped in Feb 2026 (it added SetThreadPoolSize); Arch packages 0.24.5. It links usrsctp, libjuice (its own ICE library) and OpenSSL. — [openSUSE changelog](https://build.opensuse.org/projects/home:mcepl/packages/libdatachannel/files/libdatachannel.changes?expand=0); [Arch package](https://archlinux.org/packages/extra-staging/x86_64/libdatachannel/); [aiolibdatachannel PyPI](https://pypi.org/project/aiolibdatachannel/)
- libdatachannel supports WebRTC data channels plus media transport (Track API, SRTP via libsrtp, with RTP packetizers including Opus) and WebSockets. It is licensed MPL-2.0. libjuice is a standalone, lightweight ICE/STUN library licensed MPL-2.0. OBS Studio uses libdatachannel for WHIP output. — [github.com/paullouisageneau/libdatachannel](https://github.com/paullouisageneau/libdatachannel); [github.com/paullouisageneau/libjuice](https://github.com/paullouisageneau/libjuice); [OBS 30 build deps thread](https://obsproject.com/forum/threads/30-0-0rc1-new-build-dependencies.170866/) (the Track/Opus/license details are canonical, not re-fetched this session)

**Pion (Go)**
- Pion is a pure-Go WebRTC implementation, not a libwebrtc wrapper. v4 is current (4.1, 4.2.x), with a new minor release monthly. Its design notes say other WebRTC libraries "are also difficult to build." License is MIT. — [github.com/pion/webrtc](https://github.com/pion/webrtc); [Pion DESIGN.md](https://raw.githubusercontent.com/pion/webrtc/HEAD/DESIGN.md); [v4.1.0 release notes](https://newreleases.io/project/github/pion/webrtc/release/v4.1.0)
- **Binary size:** Tor's Snowflake team says snowflake-client (which uses Pion) is "our largest PT binary most likely because of the WebRTC dependency." They looked into conditionally compiling WebRTC modules to reduce its size. — [Tor Snowflake issue 40362](https://gitlab.torproject.org/tpo/anti-censorship/pluggable-transports/snowflake/-/issues/40362)

**Google libwebrtc**
- No size or build-complexity numbers were found this session. See Gaps.

**quinn / libp2p**
- quinn is the main pure-Rust QUIC implementation (MIT/Apache-2.0) and supports RFC 9221 datagrams; iroh uses a fork of it. — [github.com/quinn-rs/quinn](https://github.com/quinn-rs/quinn) (canonical, not re-fetched this session)

### Inferences
- **Which libraries carry audio media tracks with Opus:**

  | Library | Opus media tracks? |
  |---|---|
  | str0m | Yes (RTP) |
  | webrtc-rs | Yes (0.17 has tracks; status in the 0.20 `rtc` core not confirmed) |
  | libdatachannel | Yes (Track API) |
  | Pion | Yes |
  | libwebrtc | Yes, plus the full audio processing pipeline |
  | iroh / quinn / libp2p | No WebRTC media, only datagrams/streams. Use callme/iroh-roq as a model or roll your own framing. |

- **No library except libwebrtc ships AEC/NS/AGC or a NetEq-class jitter buffer.** With the others, audio processing must come from separate crates (for example webrtc-audio-processing bindings, RNNoise/nnnoiseless) or the OS (Windows communications-mode effects, macOS Voice Processing IO).
- **libp2p** is likely overkill for a small friends app (big dependency tree, more abstractions). iroh is the more focused alternative. Not benchmarked here.
- **iroh relay rate limits:** n0's public relays are rate-limited and the limits can change. A production friends-app should allow a self-hosted relay; it's an open-source CLI. This also matters for Turkey, where n0 relay domains could in principle be blocked like Discord. That is a speculative risk.

### Gaps
- Google libwebrtc: compiled size, build time, and depot_tools/GN complexity were not measured this session. Prior community knowledge is that it's hundreds of MB of source and several MB added to the binary, but this is unverified.
- No hard numbers on iroh's hole-punching success rate; the blog gives only the "95% of data direct" figure.
- It was not confirmed whether iroh-roq/callme send audio over QUIC datagrams or streams.
- libp2p's 2026 status was not researched.

---

## 3. Opus bindings (Rust) and libopus build

### Takeaway
Avoid **audiopus** in new projects: it is unmaintained, wraps Opus 1.3, and its CMake config breaks under CMake 4. Use **opus-codec** or **opus-head-sys** (vendored libopus), or the pure-Rust **opus-rs** port (libopus 1.6) to avoid a C toolchain.

### Cited Findings
- **audiopus_sys:** flagged as implicitly unmaintained, last commit about 5 years ago. Its CMake reference breaks builds under CMake 4.0, and it wraps Opus 1.3. — [Fluid Attacks advisory](https://db.fluidattacks.com/vul/FLAT-X4XST/)
- **opus-codec:** safe wrappers around libopus with an optional system-lib feature. Latest release was 2025-12-20; MSRV 1.87. — [lib.rs opus-codec](https://lib.rs/crates/opus-codec)
- **opus-head-sys:** low-level bindings built from vendored source that track Opus master closely. — (search snippet; lib.rs/docs.rs page not fetched)
- **opus-rs:** a pure-Rust port of reference libopus 1.6 that reports benchmarks against C libopus. Version 0.1.31 is no_std by default and uses runtime x86 SIMD detection with the `std` feature. — [docs.rs opus-rs 0.1.31](https://docs.rs/crate/opus-rs/0.1.31)
- **opus1:** another pure-Rust no_std/no-alloc port. — [docs.rs opus1 0.3.0](https://docs.rs/crate/opus1/0.3.0)
- **opus (crate) 0.3.1:** the older classic binding. — [docs.rs opus 0.3.1](https://docs.rs/crate/opus/0.3.1)
- **opus-native:** "under heavy development, most functionality not working." — [opus-native README](https://github.com/hasenbanck/opus-native/blob/master/README.md)

### Inferences
- On Windows, a vendored-source crate (cc/cmake build) avoids needing a vcpkg libopus. The pure-Rust opus-rs removes the C toolchain entirely, but it is young (0.1.x), so its quality and perf parity with libopus must be tested.
- Mumble, Discord and WebRTC all use Opus. Settings for "best quality, low latency": 48 kHz, 10–20 ms frames, in-band FEC, DTX optional, 64–128 kbps for music-grade voice. These are well-known Opus parameters, not sourced this session.

### Gaps
- "magnum" was not found; its existence as an Opus crate is unconfirmed.
- No measured CPU cost of opus-rs vs libopus was extracted.

---

## 4. Audio I/O libraries

### Takeaway
**cpal** (Rust, RustAudio org) is maintained (0.18.x is current), uses WASAPI by default on Windows, and has optional ASIO and a `realtime` thread-priority feature. Use it for a Rust stack; callme already uses it. **miniaudio** (C, single-file) is the strong C/C++ alternative.

### Cited Findings
- **cpal 0.18.x is the newest line:** 0.18.0 failed its docs.rs build, and 0.18.1/0.18.2 are the latest builds. Its WASAPI backend requires MSRV 1.85. — [docs.rs cpal 0.18.2](https://docs.rs/crate/cpal/0.18.2); [cpal 0.18.0 README](https://docs.rs/crate/cpal/0.18.0/source/README.md)
- **cpal backends:** WASAPI is the default Windows host, with ASIO and JACK optional. ASIO "bypasses the Windows audio stack" for low latency. The `realtime` feature raises the callback thread priority. Latency is controlled through buffer size. — [cpal 0.18.0 README](https://docs.rs/crate/cpal/0.18.0/source/README.md)
- **callme** uses cpal plus Opus. — [callme](https://github.com/n0-computer/callme)
- **miniaudio:** a single-header C library with WASAPI/DirectSound/WinMM, CoreAudio, ALSA/PulseAudio/JACK backends. It is public domain or MIT-0. — [github.com/mackron/miniaudio](https://github.com/mackron/miniaudio) (canonical, not re-fetched this session)

### Inferences
- **cpal's main gaps for VoIP:**
  - It does not expose WASAPI "communications" mode or Windows' built-in AEC/NS, so echo cancellation needs a separate crate.
  - Exclusive mode isn't exposed by default. Shared-mode WASAPI typically adds about 10 ms of engine latency (general Windows knowledge, unverified here).
- PortAudio and RtAudio are mature C/C++ options but heavier or older. They are not researched in detail here.

### Gaps
- No measured WASAPI round-trip latency comparison of cpal vs miniaudio vs PortAudio vs RtAudio was found.
- PortAudio/RtAudio 2025–2026 release status was not checked.

---

## 5. UI frameworks: real measured RAM

### Takeaway
Webview UIs (Electron, Tauri on Windows/WebView2) cost about 100–170 MB in practice. On Windows, Tauri's advantage over Electron in RAM is small (about 5% in one test), though it is large in bundle size. GPU immediate-mode Rust GUIs (egui/eframe with wgpu) often sit at about 100–135 MB because of GPU driver memory. A CPU-rendered Slint UI measured about 30 MB. For "very low RAM while gaming," the best pattern is a **tray-resident audio engine with a UI window created only on demand**.

### Cited Findings
**Electron vs Tauri**
- **Windows 11 test:** Tauri 142 MB vs Electron 149 MB private memory, "within 5% of each other." — via [Better Stack guide (2026)](https://betterstack.com/community/guides/scaling-nodejs/tauri-vs-electron-vs-deno-vs-electrobun/) and the search summary citing a Dawloom test (original Dawloom page not fetched)
- **Better Stack 2026 idle:** Tauri 109 MB (main process plus all webview processes summed) vs Electron 128 MB. — [Better Stack](https://betterstack.com/community/guides/scaling-nodejs/tauri-vs-electron-vs-deno-vs-electrobun/)
- **Six windows:** Tauri about 172 MB vs Electron about 409 MB. On macOS the gap is larger because WKWebView is lighter than Chromium. — [DEV: gethopp, Tauri vs Electron](https://dev.to/gethopp/tauri-vs-electron-performance-bundle-size-and-the-real-trade-offs-1el4)
- Tauri's own benchmark issue found Tauri used *more* memory than Electron on Linux/macOS for some web apps (attributed to WebKit). On Windows, WebView2 memory is "similar to Electron" since both are Chromium. — [tauri-apps/tauri#5889](https://github.com/tauri-apps/tauri/issues/5889)
- A Tauri release app on Windows started at about 70 MB and peaked at 160 MB. This is a leak report on a larger app, not a hello-world. — [tauri-apps/tauri#4026](https://www.github.com/tauri-apps/tauri/issues/4026)
- Each WebView2 instance spawns its own browser, renderer and GPU processes (msedgewebview2.exe), and these count toward RAM. — [Microsoft WebView2 performance docs](https://learn.microsoft.com/microsoft-edge/webview2/concepts/performance); [WebView2 end-user FAQ](https://learn.microsoft.com/microsoft-edge/webview2/concepts/end-user-faq)
- An older DEV comment says a Tauri hello-world webview process uses "almost just as much" memory as Electron's. — [dev.to comment](https://dev.to/stevepryde/comment/1laf7)
- WebView2 working-set comparison (WPF host, Bing page): 582 MB. That page is much heavier than a small UI. — [DEV: noseratio, comparing working sets](https://dev.to/noseratio/comparing-process-working-sets-of-webview-based-windows-desktop-apps-5dkk)
- tech-insider.org's "Tauri ~80 MB idle" figure has no methodology, so it is unreliable. — [tech-insider](https://tech-insider.org/tauri-vs-electron-desktop-app-framework-2026/)

**Native Rust GUIs**
- One app went from about 135 MB on egui (eframe, GPU) to about 30 MB on Slint with GPU rendering off. The author attributes most of the drop to GPU driver memory and egui's font atlas pre-rendered on the GPU. This is a single app, and the GPU-off change is confounded with the framework change. — [DEV: Trystan Sarrade, 135 MB → 30 MB](https://dev.to/trystan_sarrade/how-i-took-my-rust-gui-from-135-mb-to-30-mb-by-ditching-the-gpu-2i7d)
- Other anecdotes: "Rust egui, 102 MB" ([LinkedIn post](https://il.linkedin.com/in/zabralex)); "GUI frameworks using wgpu usually start at 100+ MB" ([r/rust thread, Nov 2023](https://redlib.hbubli.cc/r/rust/comments/17np5sl/rust_guis_why_are_modern_graphics_apis_so_heavy)).
- egui repaints only on interaction or animation, so it uses no CPU when idle. — (egui docs, via search) [docs.rs egui 0.37](https://docs.rs/crate/egui/0.37.0)
- Slint is triple-licensed: GPLv3, a royalty-free license for desktop apps, or commercial. It has a software renderer. — [github.com/slint-ui/slint](https://github.com/slint-ui/slint) (canonical, not re-fetched this session)
- Dear ImGui (C++) is MIT licensed and immediate-mode; it needs a GPU backend. — [github.com/ocornut/imgui](https://github.com/ocornut/imgui) (canonical, not re-fetched this session)

### Inferences
- **Approximate idle RAM ranking (Windows):**
  1. Native Win32 / tray-only: likely under 15 MB. Unmeasured; based on Mumble's 15–30 MB, which includes a Qt UI.
  2. Slint software renderer: about 30 MB (one measurement).
  3. Qt Widgets: Mumble-class, about 20–60 MB.
  4. egui/Iced on wgpu: about 100–135 MB (eframe's glow/OpenGL backend may be lower; unverified).
  5. Tauri/WebView2: about 70–170 MB.
  6. Electron: about 130–400 MB.
- **"Tray + on-demand window" pattern:** run the audio/network engine in the main process with no window. Create the UI (any framework) only when the user opens it, and destroy it on close. RAM while gaming then approaches the engine-only footprint, regardless of UI choice. With Tauri this is possible by closing all webview windows; whether WebView2 processes fully exit then is unverified.
- **Iced** has no RAM data. Since it is wgpu-based like egui, expect a similar range (inference).

### Gaps
- No controlled same-app benchmark across egui/Slint/Iced/Qt/Tauri/Electron on Windows was found. This is a recommended self-measurement task.
- No measured RAM figure for Tauri with zero open windows (tray only).

---

## 6. Baseline: Discord, Mumble, TeamSpeak, TeamTalk RAM/CPU

### Takeaway
Mumble is consistently the lightest (about 15–30 MB client) and Discord the heaviest (about 200–600 MB). TeamSpeak 3 is light (about 50–70 MB), while TeamSpeak 5 (Chromium-based UI) is reported at about 400 MB. All figures are from blogs and forums, not controlled benchmarks.

### Cited Findings
- **2026 comparison (tech-insider):** Discord about 200 MB; TeamSpeak client about 50 MB; Mumble client about 15–30 MB. Methodology is unclear. — [tech-insider: Discord vs TeamSpeak vs Mumble 2026](https://www.tech-insider.org/discord-vs-teamspeak-vs-mumble-2026/)
- Discord "typically consumes between 300MB to 600MB of RAM simply running in the background." — [supercraft.host wiki](https://supercraft.host/wiki/teamspeak/teamspeak-vs-discord-resource-usage)
- TeamSpeak "rarely requires more than 60-70 MB of RAM" at peak. — [kommandotech](https://kommandotech.com/guides/teamspeak-vs-discord)
- A TeamSpeak 5 forum user reports "400MB of RAM," versus TS3 at a max of about 200 MB on Windows 7. — [TeamSpeak community: TS5 overwhelming RAM usage](https://community.teamspeak.com/t/ts5-overwhelming-ram-usage/775/18)
- The Discord support community has a long-running thread complaining about client performance. — [Discord support thread 360056740251](https://support.discord.com/hc/de/community/posts/360056740251-For-the-love-of-God-improve-the-performance)
- A Mumble **server** hosting 50 users needs about 60 MB RAM and 2–5% CPU (server-side, not client). — [valebyte blog](https://www.valebyte.com/en/blog/battlefield-1942-ts3-mumble-voip-server-for-the-team/)

### Inferences
- **Target:** under about 50 MB RAM and under 1–2% CPU for the client while in a call with the window closed. That beats Discord by 5–10× and sits in Mumble's range.

### Gaps
- No measured TeamTalk figures were found.
- No measured in-call CPU % for any client was found.

---

## 7. Browser-based client (pure WebRTC in a page / PWA) and hybrid

### Takeaway
A browser client avoids installs, but the friends' browser tab costs Chromium-renderer RAM, and you lose low-level WASAPI and jitter-buffer control. It also forces WebRTC (or WebTransport) on the host side. A hybrid (native client plus optional web client) is sensible only if the native side speaks WebRTC (str0m/libdatachannel) or iroh's WASM build proves sufficient.

### Cited Findings
- iroh compiles to WASM and runs in the browser. — [iroh blog v1](https://iroh.computer/blog/v1)
- WebView2/Chromium spawns a browser, renderer and GPU process per instance. — [Microsoft WebView2 performance](https://learn.microsoft.com/microsoft-edge/webview2/concepts/performance)

### Inferences
- **What a browser client can and can't do:**
  - Browser WebRTC gives built-in AEC/NS/AGC and NetEq for free; this is a real quality advantage.
  - It cannot pick exclusive-mode WASAPI or tune jitter-buffer depth beyond limited hints (`jitterBufferTarget`).
  - Browsers cannot send raw UDP or QUIC datagrams to arbitrary peers, so only WebRTC or WebTransport (client→server) work.
  - In a browser, iroh likely relays everything rather than hole-punching. This is an inference; confirm in iroh's WASM docs.
- **Hybrid suggestion:** native Rust host plus a native client, with an optional "guest web link" via str0m (WebRTC) for friends who won't install anything.

### Gaps
- No measured RAM for a single WebRTC voice tab in Chrome/Edge was found.
- Not verified whether iroh WASM supports datagrams or direct connections in browsers.

---

## 8. Distribution: binary size, auto-update, code signing (SmartScreen)

### Takeaway
A Rust native exe can stay in the single-digit MB range. Velopack (or the Tauri updater) handles updates. Code signing doesn't give instant SmartScreen trust: reputation builds over time. Free signing for OSS is available via the SignPath Foundation, and Azure Trusted/Artifact Signing costs about $10/month.

### Cited Findings
- Velopack requires signing to happen inside Velopack, since the Update/Setup binaries are signed at different stages. It can take a signtool or AzureSignTool command template. Velopack's docs (as of April 2024) call Azure Trusted Signing the most effective option at about $10/month. — [Velopack docs: code signing](https://docs.velopack.io/packaging/signing)
- Microsoft says Azure Artifact Signing does **not** give instant SmartScreen trust; reputation builds per file over time. A Microsoft Q&A thread reports signed binaries still triggering warnings. — [Microsoft Learn: code signing options](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options); [MS Q&A](https://learn.microsoft.com/en-us/answers/questions/5929307/)
- The SignPath Foundation provides free OV-level code signing for qualifying open-source projects through a managed pipeline. Renewed OV certificates don't inherit reputation. — [Microsoft Learn: code signing options](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options); [SignPath KB: Windows platform](https://signpath.io/knowledge-base/windows-platform)
- An April 2026 blog on the current code-signing landscape and an older "Authenticode in 2024" post give context. — [nullprogram: My brave new code-signing world (2026-04-25)](https://nullprogram.com/blog/2026/04/25/); [textslashplain: Authenticode in 2024](https://textslashplain.com/2024/05/22/authenticode-in-2024/)
- Rust OSS authors resist paying hundreds of dollars per year for certificates. — [cargo-dist issue #21](https://github.com/axodotdev/cargo-dist/issues/21)
- Tauri has an official updater plugin with signed update manifests. — [Tauri v2 updater plugin](https://v2.tauri.app/plugin/updater/) (canonical, not re-fetched this session)

### Inferences
- **Pragmatic path for a friends-only OSS app:**
  1. Ship unsigned at first. Friends click "More info → Run anyway."
  2. Apply to the SignPath Foundation once the repo is public and active.
  3. Use Velopack for delta auto-update, since it works with any Rust or C++ exe, or the Tauri updater if Tauri is used.
- **Binary size:** a Rust app with iroh + opus + cpal + egui would probably be about 8–20 MB stripped. Tauri apps are typically a few MB because they use the system WebView2. Electron is typically 80–150 MB. These are estimates; no measurement was done this session.

### Gaps
- No measured exe size for an iroh-based or str0m-based app.
- Not verified whether Velopack supports SignPath directly; it presumably works via a custom signing command.

---

## 9. Recommended stacks (synthesis)

### Takeaway
**Option A** (Rust + iroh + cpal + Opus + tray with on-demand Slint/egui window) best fits "lowest RAM/latency, P2P host, NAT traversal included." **Option B** (Rust + str0m WebRTC + same engine, optional Tauri UI) adds browser-guest interop. **Option C** (C++ + libdatachannel + miniaudio + Qt) is the conservative Mumble-like path.

### Cited Findings
- callme proves the Option A components (iroh + iroh-roq + cpal + Opus + egui) work together across Windows/Linux/macOS/Android under MIT/Apache-2.0. — [callme](https://github.com/n0-computer/callme)
- iroh 1.0 is stable with a self-hostable relay. — [iroh blog v1](https://iroh.computer/blog/v1); [iroh-relay](https://docs.rs/crate/iroh-relay/1.0.0)
- str0m is sans-IO with Opus RTP packetization, under active release (0.23.x). — [docs.rs str0m](https://docs.rs/str0m)
- libdatachannel is maintained (0.24.x, 2026). — [openSUSE changelog](https://build.opensuse.org/projects/home:mcepl/packages/libdatachannel/files/libdatachannel.changes?expand=0)

### Inferences

**Option A: "Rust + iroh + cpal + Opus + Slint (software renderer) or egui, tray-first"** (recommended)
- **Transport:** iroh endpoint on host and clients. Audio goes as Opus frames in QUIC datagrams with a small seq/timestamp header (or iroh-roq). Control (chat, roster, mute) goes on a reliable QUIC stream. The host can mix or forward (star topology); with 2–6 friends, simple forwarding or a small SFU in the host process works.
- **Audio:** cpal (WASAPI) at 48 kHz and 10–20 ms frames, opus-codec or opus-head-sys, a custom jitter buffer, and Opus FEC/PLC. Add AEC/NS via webrtc-audio-processing bindings or nnnoiseless (not researched here).
- **UI:** tray icon plus a window created on demand. Slint with the software renderer (about 30 MB measured) or egui (simplest to write, about 100+ MB with wgpu while open).
- **Pros:**
  - Lowest RAM (estimated about 15–40 MB with the window closed).
  - NAT traversal and encryption are built in.
  - No signaling server is needed: friends dial the host's public key / ticket.
  - Single exe, all MIT/Apache.
- **Cons:**
  - No browser client, unless iroh WASM proves enough.
  - Depends on n0 public relays (rate-limited) unless you self-host one.
  - You build the jitter buffer and audio processing yourself.

**Option B: "Rust + str0m (WebRTC) + cpal + Opus + Tauri v2 or Slint"**
- **Pros:** standard SRTP/ICE, and browser guests can join via a web page (hybrid). WebRTC's RTCP/NACK ecosystem is available.
- **Cons:**
  - You need signaling plus STUN/TURN servers yourself.
  - More protocol complexity (SDP/DTLS).
  - Tauri adds about 70–170 MB while the window is open.

**Option C: "C++ + libdatachannel/libjuice + miniaudio + libopus + Qt Widgets (or Dear ImGui)"**
- **Pros:**
  - Mature C libraries, and the Mumble-like Qt footprint (about 20–60 MB) is proven.
  - libdatachannel's media tracks interoperate with browsers.
  - Could even fork Mumble's UI and audio code.
- **Cons:**
  - C++ build and packaging on Windows (vcpkg/CMake) is slower to iterate.
  - Licenses: Qt LGPL needs dynamic linking or LGPL compliance; libdatachannel is MPL-2.0 (file-level copyleft, fine for OSS).

**Not recommended**
- Electron, given the RAM goal.
- Google libwebrtc, given build complexity, unless you need its AEC3/NetEq quality. Consider only its audio-processing module, standalone.
- webrtc-rs right now: the 0.20 line is months old and the 0.17 line is frozen.

### Gaps
- No end-to-end measured comparison (latency, RAM, CPU) of these stacks exists. A small prototype benchmark is recommended before committing.
