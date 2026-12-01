# Forkable Rust voice bases vs. assembling from crates (host-based P2P gaming voice, Turkey)

Research date: 2026-12-01. GitHub numbers (stars, last push, size) come from the public GitHub REST API (`api.github.com/repos/...` and `/search/repositories`) on that date. crates.io numbers come from `crates.io/api/v1/crates/<name>`. Wherever I name a source file, I read it raw from `raw.githubusercontent.com`.

## Q1. Candidate base projects: what exists, what works, can any be forked as an MVP base?

### Takeaway
**tincan** (bilalyazicioglu/tincan-cli, MIT, 246 stars, active Nov 2026) is the closest existing match to the requested design. It is built on iroh 1.x. The person who opens a room is its coordinator, and voice runs as a mesh of Opus over QUIC datagrams with RNNoise, a per-peer jitter buffer, a mixer and VAD/DTX. It is terminal-only, has no host migration and no AEC, and supports 2–6 people. **Dissent**, **Campfire**, **nevar** and **Carillon** are full GUI "P2P Discord" apps on iroh that already have working voice. They are much larger, though, and n0's **callme** is a stale demo that targets iroh 0.33.

### Cited Findings

**tincan (tincan-cli): the best architectural match**
- Repo: https://github.com/bilalyazicioglu/tincan-cli. 246 stars, last push 2026-11-30, MIT. The crate is published as `tincan-chat` 0.4.1 (updated 2026-11-15) — [GitHub search API](https://api.github.com/search/repositories?q=quic+voice+chat), [crates.io](https://crates.io/crates/tincan-chat)
- The README pitches it as a Discord replacement that needs no server. The first person to open the app creates the room and shares an invite code; no VPN, port forwarding or accounts are needed — [README](https://github.com/bilalyazicioglu/tincan-cli)
- Architecture has two planes. The **control plane is a star** around the room opener (the "coordinator"), which carries roster, channels and chat. The **voice plane is a mesh**: peers send Opus as QUIC datagrams directly to each other, and voice never passes through the coordinator. The README puts a 6-person room at about 160 kbps upload per person — [README "How it works"](https://github.com/bilalyazicioglu/tincan-cli#how-it-works)
- Connectivity uses iroh. The invite code is the peer's public key, and relays are used when hole punching fails. By default it relies on n0's pkarr relay `dns.iroh.link` and n0's relays under `relay.n0.iroh.link`. A `--relay` mode uses only a relay you run yourself — [README](https://github.com/bilalyazicioglu/tincan-cli#what-tincan-depends-on)
- Audio pipeline:
  - 20 ms Opus frames.
  - Three-frame (60 ms default) per-peer jitter buffer. It is a BTreeMap keyed by sequence number, has a max-depth fast-forward, and tells lost packets (sent to Opus PLC) apart from DTX silence.
  - RNNoise on the capture path, which adds a fixed 10 ms. It can be toggled off.
  - Resampling to and from 48 kHz with cubic interpolation.
  - Mixer with a limiter.
  - VAD driving both the speaking indicator and DTX.
  - Sources: [README](https://github.com/bilalyazicioglu/tincan-cli), [src/audio/jitter.rs (271 lines)](https://raw.githubusercontent.com/bilalyazicioglu/tincan-cli/main/src/audio/jitter.rs)
- Source layout: `net/{endpoint,control,voice}.rs` and `audio/{device,codec,jitter,mixer,vad,denoise,resample}.rs`, plus a ratatui UI in `ui/` — [README source layout](https://github.com/bilalyazicioglu/tincan-cli#source-layout)
- Dependencies: iroh "1", cpal 0.18.1, audiopus 0.2 (libopus FFI), nnnoiseless 0.5.2, rtrb 0.3.4 (real-time ring buffer), ratatui 0.30, postcard, tokio; Rust edition 2024, rustc 1.91 — [Cargo.toml](https://raw.githubusercontent.com/bilalyazicioglu/tincan-cli/main/Cargo.toml)
- Known limits stated by the author:
  - The coordinator is a single point of failure: "If the host leaves, the room dissolves. Leader handover was deliberately left out of the MVP."
  - Scale is 2–6 people. Past 8, the coordinator would have to mix (SFU/MCU).
  - There is no AEC (only your own mic is denoised).
  - It is a terminal UI, and push-to-talk works only as a toggle.
  - Source: [README Known limits](https://github.com/bilalyazicioglu/tincan-cli#known-limits)
- Windows: prebuilt `tincan-x86_64-pc-windows-msvc.zip` or `npx tincan-cli host` — [README Install](https://github.com/bilalyazicioglu/tincan-cli#install)
- Testing: control-plane and voice-mesh tests run two real iroh endpoints with relays disabled, and the own-relay tests run a real iroh relay on localhost — [README Development](https://github.com/bilalyazicioglu/tincan-cli#development)
- The author's blog has a Turkish developer story ("tincan-terminalde-sesli-sohbet"), linked from the README — [README badges](https://github.com/bilalyazicioglu/tincan-cli)

**Dissent: full P2P Discord clone, Rust + Tauri**
- Repo: https://github.com/Kaakati/dissent. 4 stars, last push 2026-11-15, MIT OR Apache-2.0. Built on iroh, Mainline DHT and pkarr — [GitHub search API](https://api.github.com/search/repositories?q=dissent+iroh), [README](https://github.com/Kaakati/dissent)
- Features listed as working today:
  - Voice in 1:1 calls, group calls and voice channels, with NS, AEC, AGC, PTT and a mic test.
  - Video (AV1 or H.264) and screen share.
  - "Small calls connect everyone directly. Larger calls elect a member to forward everyone's encrypted streams, with a backup if it drops." This is an elected-forwarder SFU with failover, which is close to the requested "elected host + migration".
  - Calls heal themselves through redial and rejoin.
  - Source: [README Voice](https://github.com/Kaakati/dissent#features)
- Architecture: Cargo workspace.
  - `dissent-media` = str0m (sans-IO WebRTC) sessions with SFrame E2EE.
  - `dissent-audio` = capture, playback, NS, AEC, Opus with FEC and a jitter buffer; libopus is vendored.
  - Also `dissent-net` (iroh plus gossip per channel), `dissent-discovery` (pkarr on Mainline DHT), and `dissent-mls` (OpenMLS).
  - UI is Tauri 2 + React/shadcn. There are separate apps for a seeder, relay, probe and push-relay.
  - Source: [README Architecture](https://github.com/Kaakati/dissent#architecture)
- Ships Windows x64 installers (unsigned) — [README Download](https://github.com/Kaakati/dissent#download-and-install)
- Caveats: early-stage, unaudited, wire formats still evolving. "Most testing has been on one machine and between a few copies over the internet" — [README Known limits](https://github.com/Kaakati/dissent#known-limits)

**Campfire: Windows-only P2P voice, screen share and chat, Rust + iced**
- Repo: https://github.com/TobiasStark/campfire. 6 stars, last push 2026-12-01, MIT/Apache-2.0 — [GitHub search API](https://api.github.com/search/repositories?q=iroh+voice+chat)
- Voice channels use Opus with 20 ms frames, global PTT (mouse buttons included) and an **in-game overlay**. Screen streaming uses NVENC/AMF/QSV. Everything runs direct over iroh with relay fallback.
- Crates: `app-audio` (capture, playback, Opus, jitter buffer), `app-net`, `app-hotkeys`, `app-video` (uses LGPL ffmpeg). Requires Windows 10 or later.
- Source: [README](https://github.com/TobiasStark/campfire)

**nevar (nevar-chat): Turkish-language P2P voice app, built because Discord is banned in Turkey**
- Repo: https://github.com/ak1nttr/nevar-chat. 1 star, last push 2026-11-29, no license detected by the API — [GitHub search API](https://api.github.com/search/repositories?q=iroh+voice+chat)
- The README is in Turkish and gives the motivation directly: "discord TR'de yasaklı" ("Discord is banned in Turkey"). It runs on Windows only — [README](https://github.com/ak1nttr/nevar-chat)
- Stack:
  - iroh.
  - Opus (libopus) at 32 kbps with 20 ms frames over QUIC datagrams.
  - Adaptive jitter buffer, FEC and PLC.
  - WebRTC AEC3 and AGC2 via **sonora**.
  - RNNoise and VAD via **nnnoiseless**.
  - Tauri 2 + React UI.
  - Group calls up to 10 people, music/app-audio sharing in stereo, and an in-game overlay with no injection (so anti-cheat does not flag it).
  - Source: [README](https://github.com/ak1nttr/nevar-chat)
- No license file was detected, so it **cannot legally be forked** without the author's permission. The API's license field was empty, and I did not verify a LICENSE file by hand — [GitHub search API](https://api.github.com/search/repositories?q=iroh+voice+chat)

**Carillon: Portuguese-language P2P Discord-style app, Rust + iced**
- Repo: https://github.com/ludoviciphilip/carillon. 2 stars, last push 2026-12-01, MIT — [GitHub search API](https://api.github.com/search/repositories?q=carillon+voice)
- The repo description says "friends, DMs, files (voice, video, servers coming)". The README contradicts this: it describes a `carillon-voice` crate (cpal, 100% Rust Opus, RNNoise, mixing), a `voice-e2e.sh` script where "two bots in a real call verify the received audio", screen share over OpenH264, and "guilds (phase 2)" built from signed event logs. The README is likely newer than the description. Sources: [GitHub description](https://api.github.com/search/repositories?q=carillon+voice), contradicted by the [README](https://github.com/ludoviciphilip/carillon)
- Ships a Windows NSIS installer and Linux AppImage/deb/Arch packages — [README](https://github.com/ludoviciphilip/carillon)

**callme (n0-computer): reference demo, stale**
- Repo: https://github.com/n0-computer/callme. 104 stars, last push 2025-03-17, size about 242 KB, licensed Apache-2.0 OR MIT — [GitHub API](https://api.github.com/repos/n0-computer/callme), [README](https://github.com/n0-computer/callme)
- Described as an "experimental library and tool that uses iroh-roq to transfer Opus-encoded audio between devices". It has three crates: the `callme` library, `callme-cli`, and `callme-egui` (desktop Linux/macOS/Windows and Android) — [README](https://github.com/n0-computer/callme)
- Dependencies:
  - iroh **0.33** (current iroh is 1.5.0), iroh-roq 0.1.0, cpal **0.15.3** (current is 0.18.2).
  - Opus through the `DCNick3/opus-rs` fork with an `unsafe-libopus-backend` feature.
  - webrtc-audio-processing 0.4 (bundled, giving AEC), ringbuf 0.4.7, fixed-resample, audio_thread_priority, webrtc-media.
  - Source: [callme/Cargo.toml](https://raw.githubusercontent.com/n0-computer/callme/main/callme/Cargo.toml)
- Engine format is 48 kHz stereo with 10 ms and 20 ms durations. The cpal-to-codec handoff is a ringbuf "pipe" of 20 ms × 16 = 320 ms capacity that logs xruns — [callme/src/audio.rs](https://raw.githubusercontent.com/n0-computer/callme/main/callme/src/audio.rs)

**riftd: serverless UDP voice, no iroh**
- Repo: https://github.com/infinityabundance/riftd, taken from the crates.io repository field of `rift-sdk` 0.1.4 (updated 2026-02-11, 97 downloads total) — [crates.io rift-sdk](https://crates.io/crates/rift-sdk)
- Design:
  - UDP hole punching with STUN candidates and an optional TURN fallback (`rift-nat`).
  - Peer relay through other peers (`rift-mesh`).
  - mDNS LAN discovery plus invites/DHT.
  - Opus with QoS adaptation and pairwise encryption.
  - Crates are 0.1.x, dated February 2026.
  - Sources: [lib.rs rift-nat](https://lib.rs/crates/rift-nat), [lib.rs rift-mesh](https://lib.rs/crates/rift-mesh), [DeepWiki riftd](https://deepwiki.com/infinityabundance/riftd)

**Other projects found**
- **anarchord** (https://github.com/VictorGerin/anarchord, 6 stars, MIT, last push 2026-11-15): libp2p (gossipsub, DCUtR, AutoNAT) with an IPFS DHT plus BitTorrent trackers for discovery. Claims Opus 48 kHz, a jitter buffer, VAD and multi-peer mixing, H.264 screen share, and a ratatui TUI. Has a Docker NAT test lab with 15 scenarios — [README](https://github.com/VictorGerin/anarchord)
- **voicemcu** (https://github.com/Cod-e-Codes/voicemcu, 2 stars, MIT, last push 2026-07-19): QUIC MCU server plus a TUI client. The server decodes everyone, mixes a per-listener stream and re-encodes, so each client sends and receives O(1) bandwidth. Defaults: 24 kbps, 20 ms frames, jitter depth 8 frames, 64 clients per room. The mix-minus-listener design is a useful reference for host-side mixing — [README](https://github.com/Cod-e-Codes/voicemcu)
- **baucord** (https://github.com/mpwsh/baucord, 1 star, Apache-2.0, last push 2026-11-25): "lightweight voice, text, and screen sharing… built with Rust"; it uses nnnoiseless. I could not fetch its README — [GitHub search API](https://api.github.com/search/repositories?q=nnnoiseless)
- **vacs** (https://github.com/vacs-project/vacs, 72 stars, Apache-2.0, active 2026-12-01): ground-to-ground voice system for VATSIM air traffic controllers, written in Rust. I did not inspect it — [GitHub search API](https://api.github.com/search/repositories?q=webrtc+voice+language:rust)
- **FlickerTalk/webrtc-engine-rs** (AGPL-3.0, 0 stars): media engine on webrtc-rs with Opus and a jitter buffer. AGPL makes it unattractive — [GitHub search API](https://api.github.com/search/repositories?q=jitter+buffer+language:rust)
- **sirelves/boracall** (7 stars, MIT): Tauri desktop app with a Rust signaling backend and a WebRTC mesh — [GitHub search API](https://api.github.com/search/repositories?q=p2p+voice+language:rust)
- **Mumble-in-Rust:** server-side implementations only.
  - ZUMBLE, a Mumble server for FiveM: https://github.com/SOZ-Faut-etre-Sub/ZUMBLE, 92 stars, MIT, last push 2026-03.
  - shitspeak-rs, a geo-distributed Mumble server: https://github.com/wfjsw/shitspeak-rs.
  - mum, a CLI client: https://github.com/mum-rs/mum, last push 2022.
  - No maintained Rust Mumble GUI client turned up.
  - Source: [GitHub search API](https://api.github.com/search/repositories?q=mumble+rust)

### Inferences
- tincan already implements the requested topology: the room opener coordinates, voice is a mesh, iroh handles CGNAT, and it targets Discord's use case. It does so in a small, readable, MIT codebase with tests, on iroh 1.x and cpal 0.18. The pieces it lacks are exactly what the user's plan adds: host migration, a GUI, AEC/AGC (sonora), and optional host-side mixing for more than 6 people.
- Dissent is the most feature-complete project, and it already has an elected forwarder with backup. It is heavy, though: MLS, SFrame, an event DAG, str0m WebRTC, video and Tauri + React. Since security is not a priority and RAM should be low, much of Dissent would be dead weight. Its voice and forwarder design docs (`docs/design/04-calls.md`, `09-audio.md`, `13-forwarded-calls.md`) are worth reading, even if the user does not fork the project.
- callme is useful only as reference code for how to wire cpal, webrtc-audio-processing and Opus together. It is about 21 months stale on iroh (0.33 vs 1.5), so forking it means porting the whole thing.
- nevar is the closest in spirit (Turkish, Windows, sonora + nnnoiseless, overlay), but its license status blocks forking. The user could contact its author, ak1nttr, about collaborating.

### Gaps
- I did not count lines of code for any project; the GitHub API rate limit was hit. tincan's jitter.rs has 271 lines; callme's repo is about 242 KB.
- I did not collect contributor counts.
- I did not check whether callme supports more than one peer. Its README says only "between devices".
- I did not verify the license on nevar or baucord by hand.
- I could not inspect riftd's GitHub page directly. Its activity comes from crates.io dates only.

## Q2. iroh-roq: what it is, datagrams vs streams, maturity

### Takeaway
iroh-roq is a thin RTP-over-QUIC layer (draft-ietf-avtcore-rtp-over-quic) built as an iroh protocol, and it accepts both datagram and stream flows. It is effectively dormant: 0.1.0 is pinned to iroh 0.35, with no crates.io release since Feb 2025. **Do not depend on it.** Raw iroh datagrams with a small custom header, as tincan, nevar and Carillon do, are simpler.

### Cited Findings
- Repo: https://github.com/n0-computer/iroh-roq ("RTP over QUIC implemented as iroh protocol"). 36 stars, last push 2025-06-18, Apache-2.0/MIT. The README references the IETF draft and the Go implementation mengelbart/roq — [GitHub API](https://api.github.com/repos/n0-computer/iroh-roq), [README](https://github.com/n0-computer/iroh-roq)
- crates.io: version 0.1.0, last updated 2025-02-26, 1,462 total downloads — [crates.io](https://crates.io/crates/iroh-roq)
- API: `Session`, `SendFlow`, `ReceiveFlow`, `SendStream`, and a re-exported `RtpPacket` from the `rtp` crate — [docs.rs](https://docs.rs/iroh-roq/latest/iroh_roq/)
- Transport: `session.rs` selects on both `conn.accept_uni()` (stream flows) and `conn.read_datagram()` (datagram flows). Its test is `test_datagram_flow` — [src/session.rs](https://raw.githubusercontent.com/n0-computer/iroh-roq/main/src/session.rs)
- Dependencies on main: `iroh = "0.35"`, `rtp = "0.13"`, webrtc-util 0.11 — [Cargo.toml](https://raw.githubusercontent.com/n0-computer/iroh-roq/main/Cargo.toml)

### Inferences
- RTP headers (12 bytes or more) bring interop with RTP tooling. That is irrelevant for a closed app. A 4–8 byte custom header (sequence, timestamp, flags) over `send_datagram` is enough, and it is what tincan does in `proto.rs`.

### Gaps
- I found no n0 statement on the roadmap, deprecation or a 1.x port of iroh-roq.

## Q3. Reusable Rust building blocks: status as of late 2026

### Takeaway
Every core component is maintained and current:
- iroh 1.5, cpal 0.18.2, rubato 5.1, ringbuf 0.6 and rtrb 0.4.
- Opus: `opus` 0.4 or opus-codec 0.2.
- sonora 0.3 for AEC3 and AGC2, nnnoiseless 0.5.2, iroh-gossip 0.103 and pkarr 9.
- A new crate, **`neteq` 1.0.4**, is a Rust port of WebRTC NetEq from videocall-rs. It is the only NetEq-class jitter buffer.

The main weak spot is Windows latency: cpal's WASAPI backend **does not use IAudioClient3** low-latency shared mode.

### Cited Findings

The crates.io table below was queried on 2026-12-01 at https://crates.io/api/v1/crates/<name>. Each crate name links to its crates.io page.

| Crate | Latest | Updated | Total / recent downloads | Notes |
|---|---|---|---|---|
| [iroh](https://crates.io/crates/iroh) | 1.5.0 | 2026-11-19 | 5.03M / 2.86M | 13,152 stars; repo pushed 2026-12-01 ([GitHub API](https://api.github.com/repos/n0-computer/iroh)) |
| [iroh-gossip](https://crates.io/crates/iroh-gossip) | 0.103.0 | 2026-11-16 | 1.13M / 537k | Still pre-1.0; repo pushed 2026-11-30 |
| [pkarr](https://crates.io/crates/pkarr) | 9.0.0 | 2026-11-12 | 1.57M / 410k | Mainline DHT DNS records; 474 stars, pushed 2026-12-01 |
| [cpal](https://crates.io/crates/cpal) | 0.18.2 | 2026-08-16 | 31.6M / 12.3M | 4,039 stars, pushed 2026-11-28 |
| [wasapi](https://crates.io/crates/wasapi) | 0.28.0 | 2026-11-28 | 613k / 303k | HEnquist/wasapi-rs, MIT, 96 stars |
| [rubato](https://crates.io/crates/rubato) | 5.1.0 | 2026-11-12 | 17.0M / 6.69M | Async/sync resampler; 376 stars |
| [ringbuf](https://crates.io/crates/ringbuf) | 0.6.0 | 2026-10-30 | 25.3M / 8.1M | Lock-free SPSC; used by callme |
| [rtrb](https://crates.io/crates/rtrb) | 0.4.1 | 2026-10-25 | 16.8M / 5.9M | Real-time-safe SPSC; used by tincan |
| [opus](https://crates.io/crates/opus) | 0.4.0 | 2026-08-23 | 4.67M / 3.0M | SpaceManiac/opus-rs, libopus bindings, 122 stars |
| [opus-codec](https://crates.io/crates/opus-codec) | 0.2.0 | 2026-08-16 | 89.5k / 16k | Deniskore/opus-codec, safe bindings |
| [opus-head-sys](https://crates.io/crates/opus-head-sys) | 0.3.3 | 2026-08-30 | 18.8k / 16.6k | xnorpx/rust-opus, vendored FFI |
| [audiopus](https://crates.io/crates/audiopus) | 0.2.0 | **2021-04-22** | 1.99M / 498k | Unmaintained since 2021, yet tincan uses it |
| [opus-rs](https://crates.io/crates/opus-rs) (restsend) | 0.1.42 | 2026-11-10 | 296k / 192k | Pure-Rust Opus |
| [opus-pure](https://crates.io/crates/opus-pure) | 0.2.6 | 2026-11-30 | 361k | Pure-Rust encoder and decoder covering SILK, CELT and hybrid |
| [ropus](https://crates.io/crates/ropus) | 0.12.18 | 2026-05-11 | 21k | Fixed-point port, "bit-exact against the reference", includes DNN (DRED) |
| [sonora](https://crates.io/crates/sonora) | 0.3.0 | 2026-11-07 | 1.61M / 1.59M | dignifiedquire/sonora, BSD-3, pure-Rust WebRTC APM (AEC, NS, AGC); 102 stars |
| [webrtc-audio-processing](https://crates.io/crates/webrtc-audio-processing) | 2.1.0 | 2026-05-13 | 217k | tonarino, C++ APM wrapper, BSD-3 |
| [nnnoiseless](https://crates.io/crates/nnnoiseless) | 0.5.2 | 2025-12-18 | 1.26M / 436k | jneem, BSD-3, 377 stars |
| [neteq](https://crates.io/crates/neteq) | 1.0.4 | 2026-11-30 | 151k | "Rust port of Google WebRTC NetEq: adaptive jitter buffer and packet loss concealment for audio". Repo is security-union/videocall-rs. License: (MIT OR Apache-2.0) AND BSD-3-Clause; first published 2025-07-03 |
| [str0m](https://crates.io/crates/str0m) | 0.26.0 | 2026-11-22 | 3.56M | Sans-IO WebRTC, MIT, 673 stars; used by Dissent |

- **Other jitter buffer crates are old or tiny:**
  - sevagh/jitters: last push 2019, 14 stars.
  - hemisphere-systems/jittr: binary-heap design, 2023.
  - Source: [GitHub search API](https://api.github.com/search/repositories?q=jitter+buffer+language:rust)
  - The practical options are `neteq`, or a ~300-line custom buffer like tincan's [jitter.rs](https://raw.githubusercontent.com/bilalyazicioglu/tincan-cli/main/src/audio/jitter.rs).
- **cpal and IAudioClient3:** I grepped cpal master `src/host/wasapi/device.rs`. Its only use of a newer interface is `cast::<Audio::IAudioClient2>()`, which calls `GetBufferSizeLimits` (the hardware-offload buffer range). There are no matches for `IAudioClient3`, `GetSharedModeEnginePeriod` or `InitializeSharedAudioStream`. Streams use `AUDCLNT_STREAMFLAGS_EVENTCALLBACK` and `AUTOCONVERTPCM`, and `BufferSize::Fixed(frames)` is supported — [cpal device.rs](https://raw.githubusercontent.com/RustAudio/cpal/master/src/host/wasapi/device.rs)
- **WASAPI background:** IAudioClient3 low-latency shared mode can quietly fall back to normal latency if another stream on the device was opened without it ([PortAudio #385](https://github.com/PortAudio/portaudio/issues/385)). Its availability depends on the driver ([JUCE forum](https://forum.juce.com/t/windows-audio-low-latency-mode/42085)). GStreamer had to add a fallback to IAudioClient ([GStreamer MR 1332](https://gitlab.freedesktop.org/gstreamer/gst-plugins-bad/-/merge_requests/1332)).
- **iroh-gossip and pkarr in use:** Dissent combines iroh-gossip per channel with pkarr community records on the Mainline DHT ([Dissent README](https://github.com/Kaakati/dissent#architecture)). tincan uses n0's pkarr relay `dns.iroh.link` through iroh's N0 preset ([tincan README](https://github.com/bilalyazicioglu/tincan-cli#what-tincan-depends-on)).

### Inferences
- **Windows capture/playback:** start on cpal 0.18. If measurements show the shared-mode engine period (typically 10 ms) costs too much, add an optional Windows-only path on the `wasapi` crate or direct `windows`-crate calls to IAudioClient3. Treat that as a later optimisation, not an MVP blocker.
- **Opus:** use the `opus` 0.4 crate (libopus, most used, maintained) or opus-codec for the MVP. Pure-Rust Opus (opus-rs, opus-pure, ropus) is promising for a C-free build, but none has a track record in real-time voice comparable to libopus 1.5/1.6 (DRED, OSCE). Avoid audiopus, which has been unmaintained since 2021.
- **AEC:** sonora reaches about 1.6M recent downloads and is the pure-Rust choice, already proven in nevar. The C++ webrtc-audio-processing crate is the fallback.
- **Jitter buffer:** a simple sequence-ordered buffer (tincan-style) is enough for the MVP. `neteq` is the upgrade path for adaptive delay and time-stretching, but it is new and BSD-3-licensed in part.

### Gaps
- I did not check the cpal issue tracker for open IAudioClient3 issues or PRs; the GitHub API was rate-limited. The grep covers cpal master only.
- I did not verify whether the `wasapi` crate exposes IAudioClient3.
- I did not inspect `neteq`'s CPU/RAM cost or production usage beyond videocall-rs.
- I did not check repo activity for opus-codec or opus-head-sys, only crates.io dates.

## Q4. Non-Rust bases for comparison

### Takeaway
None beats a Rust/iroh base for this goal. TeamTalk 5 is source-available but needs a paid license for its SDK and server. The other candidates are either GPL-encumbered SIP/telephony stacks or need a server (LiveKit/Element Call), so none fits "host-based, CGNAT, low RAM, Rust" better than iroh plus the crates above.

### Cited Findings
- **TeamTalk 5** (https://github.com/BearWare/TeamTalk5): 393 stars, active (last push 2026-12-01). GitHub reports its license as NOASSERTION. LICENSE.txt is a "TEAMTALK 5 SDK LICENSE AGREEMENT": each developer needs a License Key, and BearWare.dk owns the copyright — [LICENSE.txt](https://raw.githubusercontent.com/BearWare/TeamTalk5/master/LICENSE.txt). The SDK binaries are 30-day trials, and end-user apps must buy a license — [BearWare license page](https://bearware.dk/?p=316)
- **Mumble** (https://github.com/mumble-voip/mumble): 8,454 stars, active (last push 2026-11-29); the API reports NOASSERTION, though Mumble is BSD-3 in practice — [GitHub API](https://api.github.com/repos/mumble-voip/mumble)

### Inferences
- From prior knowledge, not re-verified this session:
  - Linphone/liblinphone is GPLv3 or commercial and SIP-oriented.
  - The Jami daemon is GPLv3, a heavy C++ stack built on pjsip/ICE.
  - LiveKit and Element Call need an SFU server (Apache-2.0), which conflicts with the "host on a home PC behind CGNAT" goal unless the host runs an SFU and is reachable.
  - Pion-based Go projects would mean leaving Rust.
  - Any of these would be harder to slim down than the Rust/iroh stack.

### Gaps
- I did not fetch primary sources this session for the licenses and architectures of Jami, Linphone, LiveKit or Pion; they are listed as unverified above.

## Q5. Recommendation: fork X vs. assemble crates

### Takeaway
**Assemble from crates, using tincan as the code reference (or as a fork seed, since it is MIT).** Do not fork callme or Dissent. tincan's `net/voice.rs`, `audio/*` and `room.rs` already implement the requested room-opener-as-coordinator, voice-mesh design on iroh 1.x. Lifting or forking them, then adding host migration, a GUI, sonora AEC/AGC and an optional host-mixing mode, is the shortest path to an MVP.

### Cited Findings
- tincan provides exactly the requested topology and states that leader handover was left out deliberately ([README Known limits](https://github.com/bilalyazicioglu/tincan-cli#known-limits)).
- Dissent shows that an elected forwarder with a backup works on top of iroh and str0m ([README](https://github.com/Kaakati/dissent#features)).
- voicemcu shows a host-mix (MCU) design with O(1) client bandwidth ([README](https://github.com/Cod-e-Codes/voicemcu)).
- nevar shows that sonora AEC3/AGC2 plus nnnoiseless plus iroh datagrams works on Windows for Turkish users, with up to 10-person calls ([README](https://github.com/ak1nttr/nevar-chat)).

### Inferences

Proposed stack:
- iroh 1.5 for transport, NAT traversal and relays.
- Raw QUIC datagrams with a custom header for voice (skip iroh-roq).
- A reliable stream to the host for control.
- iroh-gossip for presence and host election, optional.
- cpal 0.18 with rtrb.
- Opus via the `opus` 0.4 crate (libopus): 10 or 20 ms frames, in-band FEC, DTX.
- sonora for AEC and AGC, nnnoiseless for NS (or sonora's NS to save the extra 10 ms).
- rubato for resampling.
- A tincan-style jitter buffer, with `neteq` later.
- Slint or iced for the UI. Campfire and Carillon both prove iced on Windows.

Topology:
- Mesh up to about 6 people (no host transcode, lowest latency).
- Beyond that, switch to a host-forwarding (SFU) mode: forward packets without decoding, which keeps latency low.
- Prefer that over voicemcu-style host mixing, which adds a decode/mix/encode round trip and its latency.

Host migration: none of the projects found implements migration of the *control* coordinator. Dissent only re-elects media forwarders. This is the main piece of new engineering. One approach is a deterministic successor list (for example, the earliest joiner or lowest node ID) gossiped in room state, with clients re-dialling the successor's iroh NodeId.

Risks:
1. **Dependence on n0's public relays and DNS.** If Turkey blocks `*.iroh.link`, rooms cannot form. Plan for self-hosted iroh relays, which tincan's `--relay` mode and Dissent's `apps/relay` demonstrate.
2. **Mesh upload limits** on Turkish ADSL/VDSL connections.
3. **cpal Windows latency** without IAudioClient3.
4. **Licensing.** tincan is MIT, so it can be forked. nevar has no license, so do not copy from it.
5. **tincan's audio path is tuned for a terminal app.** It has no AEC, and its push-to-talk is a toggle.

### Gaps
- I did not benchmark end-to-end latency or RAM for any of the candidates.
- I did not measure whether n0 relays are reachable from Turkish ISPs.
