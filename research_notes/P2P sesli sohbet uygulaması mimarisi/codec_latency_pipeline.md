# Low-latency, high-quality audio pipeline for a P2P gaming voice app (codec, jitter buffer, OS audio I/O, QoS)

Research date: 2026-12-01. Sources were fetched in Dec 2026 unless a different date is noted. Items marked "UNVERIFIED" come from prior knowledge and were not confirmed against a fetched source this session. Treat them as hypotheses.

---

## Q1. Opus algorithmic delay by frame size and mode; RESTRICTED_LOWDELAY; packet overhead and bandwidth math

### Takeaway
The claim "Opus at 20 ms has 26.5 ms algorithmic delay" is **correct for libopus defaults (VOIP/AUDIO application)**. The figure is 20 ms of frame plus 6.5 ms of look-ahead: 2.5 ms CELT MDCT overlap plus 4 ms of SILK/hybrid delay compensation. `OPUS_APPLICATION_RESTRICTED_LOWDELAY` removes the 4 ms compensation, which gives frame plus 2.5 ms, so 5 ms total at 2.5 ms frames. **RFC 6716 itself does not state "26.5 ms" or define "restricted low delay"**: it gives a 5–65.2 ms range and the component look-aheads. The 26.5 ms number comes from the libopus implementation. At 10 ms frames the algorithmic delay is about 16.5 ms (default) or 12.5 ms (restricted low delay). Each 10 ms of frame-size reduction doubles packet rate, and IP/UDP/RTP header overhead with it: 16 kbps at 20 ms versus 32 kbps at 10 ms (IPv4+UDP+RTP).

### Cited Findings
- RFC 6716 §2: Opus has "algorithmic delays ranging from 5 ms to 65.2 ms". SILK "requires an additional 5 ms look-ahead for noise shaping estimation". CELT "requires an additional 2.5 ms look-ahead due to the overlapping MDCT windows". In hybrid mode "the CELT encoder input is delayed by an additional 2.7 ms". Sampling-rate conversion may add "up to 1.5 ms". The RFC does **not** give a 26.5 ms default figure and does not define a "restricted low delay" mode. — [RFC 6716](https://www.rfc-editor.org/rfc/rfc6716)
- RFC 6716 §3.1 Table 2, frame sizes per mode: SILK-only 10/20/40/60 ms (NB/MB/WB); Hybrid 10/20 ms (SWB/FB); CELT-only 2.5/5/10/20 ms (NB–FB). The encoder can produce 2.5, 5, 10, 20, 40 or 60 ms frames (§2.1.4). — [RFC 6716](https://www.rfc-editor.org/rfc/rfc6716)
- libopus source `opus_encoder.c`: `st->delay_compensation = st->Fs/250;` with the comment "Delay compensation of 4 ms (2.5 ms for SILK's extra look-ahead…". In `opus_encode_frame_native()`, delay compensation is set to 0 when `application == OPUS_APPLICATION_RESTRICTED_LOWDELAY || … RESTRICTED_CELT`. `Fs/400` (2.5 ms) appears as the CELT pre-fill/overlap. — [libopus opus_encoder.c (GitHub main)](https://raw.githubusercontent.com/xiph/opus/main/src/opus_encoder.c)
- libopus API docs (1.5): `OPUS_APPLICATION_RESTRICTED_LOWDELAY` "configures low-delay mode that disables the speech-optimized mode in exchange for slightly reduced delay". It can only be set on a new or reset encoder because "it changes the codec delay" ("use with caution"). `OPUS_APPLICATION_AUDIO` is meant for applications "requiring less than 15 ms of coding delay". `OPUS_APPLICATION_VOIP` gives the best quality for voice and applies pre-processing (it filters highs and accentuates formants/harmonics, so output can sound different from input even at high bitrates). Frames under 10 ms (under 480 samples at 48 kHz) prevent LPC/hybrid modes. Valid frame sizes at 48 kHz are 120/240/480/960/1920/2880 samples. — [libopus encoder API docs](https://opus-codec.org/docs/opus_api-1.5/group__opus__encoder.html)
- Xiph Opus FAQ describes Opus delay as "5 ~ 66.5 ms". A 20 ms frame "works well for most applications". "Smaller frame sizes may be used to achieve lower latency, but have lower quality at a given bitrate." — [Xiph OpusFAQ](https://wiki.xiph.org/OpusFAQ)
- Mumble docs: "Allow low delay mode … Reduces latency by ~15 ms", and it "only applies to audio with Quality 64 kb/s or higher". — [Mumble Audio Settings](https://www.mumble.info/documentation/user/audio-settings/)

### Inferences (calculated from the cited components)
- **Algorithmic delay table** (frame + look-ahead; look-ahead = 2.5 ms CELT + 4 ms compensation in VOIP/AUDIO, 2.5 ms in RESTRICTED_LOWDELAY):

| Frame | VOIP/AUDIO (default) | RESTRICTED_LOWDELAY | Modes available |
|---|---|---|---|
| 2.5 ms | 9 ms | **5 ms** | CELT only |
| 5 ms | 11.5 ms | 7.5 ms | CELT only |
| 10 ms | 16.5 ms | 12.5 ms | SILK/Hybrid/CELT (restricted: CELT only) |
| 20 ms | **26.5 ms** | 22.5 ms | SILK/Hybrid/CELT (restricted: CELT only) |

  This agrees with the "26.5 ms default / 5 ms minimum" claim. The exact `OPUS_GET_LOOKAHEAD` handler was not read (the file was truncated). The init and zeroing code above is consistent with lookahead = Fs/400 + delay_compensation.
- Mumble's "~15 ms" low-delay saving is larger than the 4 ms look-ahead difference. Mumble may also change packetization in that mode. This was not verified.
- **Restricted low delay trade-off:** it forces CELT-only. That means no SILK speech optimization (weaker at low bitrates) and **no in-band LBRR FEC** (see Q2). At ≥48–64 kbps, CELT voice quality is fine, so restricted low delay with 10 ms frames suits "high bitrate, lowest latency" gaming voice when packet loss is low.
- **Header overhead math** (IPv4 20 + UDP 8 + RTP 12 = 40 B; IPv6 = 60 B; a custom protocol without RTP and with a ~4–8 B header ≈ 32–36 B):
  - 20 ms → 50 pkt/s → 40 B × 8 × 50 = **16 kbps** overhead
  - 10 ms → 100 pkt/s → **32 kbps**
  - 5 ms → 200 pkt/s → **64 kbps**
  - 2.5 ms → 400 pkt/s → **128 kbps**
  - Example: Opus 32 kbps payload at 20 ms = 80 B + 40 B → 48 kbps on the wire. At 10 ms = 40 B + 40 B → 64 kbps. Opus 64 kbps at 10 ms = 80 B + 40 B = 96 kbps per stream. In a host-relayed star with N participants, the host uploads (N−1) streams to each of the N−1 peers, i.e. (N−1)² streams. With 6 people at 96 kbps that is 25 × 96 ≈ 2.4 Mbps upload, which is fine on most connections. Host-side mixing would instead send 1 stream per peer, at the cost of a decode+mix+re-encode step (extra CPU plus one more codec delay).
- **Recommendation:** 10 ms frames are the sweet spot. They save 10 ms versus 20 ms for +16 kbps overhead per stream, and SILK/Hybrid (and so FEC) stays usable in VOIP mode. 5 ms or 2.5 ms frames are only worth it on LAN-like links. Mumble's docs warn that "some audio device drivers have issues with very small 10 ms audio packets" and recommend 20 ms for their (older) architecture.

### Gaps
- The exact `OPUS_GET_LOOKAHEAD` code was not read. The RFC 6716 figure of 2.7 ms extra hybrid delay versus the 4 ms libopus compensation is not fully reconciled here (the 4 ms likely covers SILK's look-ahead after resampling).
- No independent measurement of libopus encode/decode CPU time per frame was fetched. From prior knowledge (UNVERIFIED) it is well under 1 ms per 10–20 ms frame on desktop CPUs at complexity 10.

---

## Q2. Recommended Opus bitrates; mono vs stereo; FEC/LBRR, DTX, packet-loss %, and Opus 1.5/1.6 ML features (Deep PLC, DRED, LACE/NoLACE, BWE)

### Takeaway
For fullband voice, RFC 6716's "sweet spot" is **28–40 kbps mono**. The Xiph wiki says **24 kbps gives fullband** for mono VoIP. "128 kbps VBR is pretty much transparent" refers to stereo music. For a quality-focused gaming app, **mono 40–64 kbps VBR** is ample. 96–128 kbps for a single voice is almost certainly wasted bandwidth, and stereo only matters for music or game-audio sharing (64–128 kbps stereo). In-band FEC (LBRR) only works in SILK/Hybrid modes (not CELT-only, not <10 ms frames), and it **does nothing unless `OPUS_SET_PACKET_LOSS_PERC` > 0**. Opus 1.5 (Mar 2024) added Deep PLC, DRED and LACE/NoLACE. Opus 1.6 (Dec 15, 2025) improved DRED (incompatible with the 1.5 DRED bitstream, and models 3× smaller) and added a WB→FB bandwidth extension. **All ML features are off by default** and need both a build flag and a runtime setting.

### Cited Findings
- RFC 6716 §2.1.1, bitrate "sweet spots" for 20 ms frames: NB speech 8–12 kbps; WB speech 16–20 kbps; **FB speech 28–40 kbps**; FB mono music 48–64 kbps; **FB stereo music 64–128 kbps**. — [RFC 6716](https://www.rfc-editor.org/rfc/rfc6716)
- Xiph wiki: mono VoIP **10–24 kbps** ("10 Kb/s will deliver narrowband most of the time, 24 Kb/s should give fullband"). Music streaming 64–96 kbps stereo; storage 96–128 kbps stereo. "Opus at 128 KB/s (VBR) is pretty much transparent." Opus tends to downmix stereo to mono at about ≤19 kbps. Rough bitrate thresholds for fullband: 16 kbps (mono voice). Default complexity is 10, the maximum; lower values cut CPU. "Unless operating at very low bitrates over RTP, there is no reason to use frame sizes above 20 ms." — [Xiph Opus Recommended Settings](https://wiki.xiph.org/Opus_Recommended_Settings)
- RFC 6716 §2.1.7 in-band FEC: frames "are encoded again at a lower bitrate and this re-encoded information is added to a subsequent packet". §4.2.2: LBRR frames are "reduced-bitrate encodings of previous SILK frames". — [RFC 6716](https://www.rfc-editor.org/rfc/rfc6716)
- Xiph FAQ: the encoder only uses FEC in LP or Hybrid mode. "Frame durations shorter than 10ms and very high bitrates will use the MDCT modes, where FEC is not available." — [Xiph OpusFAQ](https://wiki.xiph.org/OpusFAQ)
- libopus `decide_fec()`: `if (!useInBandFEC || PacketLoss_perc == 0 || mode == MODE_CELT_ONLY)` disables FEC. With loss ≤5% the decision depends on rate thresholds. Higher loss lowers bandwidth to fit FEC. When FEC is on and loss is high enough, mode selection pushes toward SILK (`packetLossPercentage > (128-voice_est)>>4`). DTX is applied through `st->silk_mode.useDTX`. — [libopus opus_encoder.c](https://raw.githubusercontent.com/xiph/opus/main/src/opus_encoder.c)
- Opus 1.5 release (2024-03-04): DRED, Deep PLC, low-bitrate speech enhancement "down to 6 kb/s wideband", AVX2/Neon optimizations. — [libopus 1.5 release](https://opus-codec.org/release/stable/2024/03/04/libopus-1_5.html)
- Opus 1.5 demo page details:
  - **Deep PLC**: built with `--enable-deep-plc` (~1 MB binary). Turned on at runtime with **decoder complexity ≥5**. Costs ~1% of a laptop core at high loss. Decoder-only, so no compatibility impact.
  - **DRED**: built with `--enable-dred` (which also enables deep PLC; ~2 MB). Carries **up to 1 s of redundancy per packet**, which is like sending each 20 ms packet "50 times". Overhead is **~12–32 kbps** for 1 s of redundancy. The test setup used 24 kbps base + 16 kbps LBRR + 32 kbps DRED. CPU ~1%.
  - **LACE/NoLACE (OSCE)**: built with `--enable-osce` (~1.6 MB). Decoder complexity 6 gives LACE (~100 MFLOPS, ~0.15% CPU); ≥7 gives NoLACE (~400 MFLOPS, ~0.75% CPU). **Only applies to 20 ms frames** and ≥WB.
  - The FARGAN vocoder costs ~600 MFLOPS (<1% core). "All new ML features are disabled by default."
  - DRED "requires a larger jitter buffer" to exploit redundancy (a latency trade-off); the buffer adapts back down when the network improves.
  - WebRTC: Deep PLC needs minor changes, while DRED needs jitter buffer integration and was only testable via the `webrtc-opus-ng` fork.

  — [Opus 1.5 demo](https://opus-codec.org/demo/opus-1.5/)
- Opus 1.6 (2025-12-15): WB→FB bandwidth extension, 96 kHz "Opus HD", improved DRED, 24-bit API, fixed-point improvements. libopus 1.6.1 followed on 2026-01-14 (bug fixes). — [opus-codec.org news](https://opus-codec.org/); [libopus 1.6 release](https://opus-codec.org/release/stable/2025/12/15/libopus-1_6.html)
- Opus 1.6 demo: the new DRED model "is incompatible with the version in Opus 1.5". A mismatch produces no artifacts, but the DRED data is unusable. Models are 600 kB, down from 1800 kB. The new DRED improves intelligibility (not perceptual quality) and robustness in noisy/reverberant speech. **BWE** synthesizes 8–20 kHz from WB SILK speech decoded at 48 kHz, never for SWB/FB input. It is built with `--enable-osce` and enabled at runtime with `-enable_osce_bwe` plus decoder complexity ≥4. It is experimental. — [Opus 1.6 demo](https://opus-codec.org/demo/opus-1.6)

### Inferences
- **Recommended encoder config for this app** (my synthesis):
  - 48 kHz, mono.
  - `OPUS_APPLICATION_VOIP` if FEC is wanted. `RESTRICTED_LOWDELAY` only if the network is clean and the lowest latency matters most.
  - 10 ms frames, VBR (or constrained VBR), 48 kbps (range 32–64), complexity 10 (fine on desktop).
  - `OPUS_SET_INBAND_FEC(1)` plus `OPUS_SET_PACKET_LOSS_PERC` driven by measured loss (e.g. 5–10%; 0 disables FEC).
  - DTX optional: it saves bandwidth during silence. Gamers often use push-to-talk/VAD anyway, and DTX interacts with jitter-buffer comfort noise.
  - Decoder complexity ≥5 if built with deep PLC.
- **Caveat on stereo:** voice is captured from a mono mic. Stereo only helps for "share game/music audio" features. Use a separate stream at 96–128 kbps stereo for that.
- **FEC latency cost:** LBRR for packet N rides in packet N+1. Recovering a lost packet needs the jitter buffer to hold at least one extra frame (≥10 ms at 10 ms frames). FEC is worth it only if loss is non-trivial (Wi-Fi, mobile hotspot).
- **DRED/Deep PLC for this project:** a Rust app would have to build libopus with `--enable-dred --enable-deep-plc` (via `opus-sys`/`audiopus_sys` or a custom build). A peer on 1.5 DRED cannot use a 1.6 peer's DRED, so pin one libopus version (≥1.6.1) across all clients. Expect +2–3 MB binary size and about 1% CPU.

### Gaps
- Whether browsers (Chrome/Firefox WebRTC) ship DRED or Deep PLC as of late 2026 could not be confirmed. The 1.5 demo only mentions a `webrtc-opus-ng` fork. Not relevant if the app is native.
- No listening-test data was found for 64 vs 96 vs 128 kbps mono speech (transparency threshold for speech specifically).
- DRED behavior with 10 ms frames and CELT-only mode was not confirmed. LACE/NoLACE explicitly requires 20 ms frames.
- The exact DRED API (`OPUS_SET_DRED_DURATION`, `opus_dred_decoder_*`) was not verified from docs this session (UNVERIFIED from prior knowledge).

---

## Q3. Jitter buffers: NetEQ, Mumble, Speex; typical sizes; Rust/C libraries

### Takeaway
WebRTC NetEQ is an adaptive jitter buffer. On each packet insert it updates inter-arrival statistics, measured in 10 ms GetAudio "ticks", to derive a target delay. It then time-stretches (accelerate or preemptive-expand) to move the buffer toward that target, and uses Expand (PLC), Merge and CNG for loss and DTX. It is the reference design, but it is a large C++ module. For a small Rust app, a simpler adaptive buffer is a good target: a few frames of target, percentile-of-jitter based, with Opus PLC/FEC for gaps and occasional drop/insert-frame or a light time-stretch.

### Cited Findings
- NetEQ g3doc: "buffering delay continuously optimized based on the network conditions". Each `InsertPacket` analyzes interarrival time and updates statistics to derive a new target playout delay. Interarrival is measured in GetAudio ticks, so clock drift is accounted for. `GetAudio` returns 10 ms of audio per call. Operations: Normal, **Acceleration** (faster playout), **Preemptive expand** (slower playout), **Expand** (PLC), **Merge** (stitch after loss), **Comfort noise** (DTX). Too-late packets are discarded. If the buffer is full, all packets are flushed ("should be rare"). NetEQ also handles RED/in-band FEC, NACK, and A/V sync. Tools: `neteq_rtpplay` and `neteq_speed_test`. — [WebRTC NetEQ g3doc](https://webrtc.googlesource.com/src/+/refs/heads/main/modules/audio_coding/neteq/g3doc/index.md)
- Mumble exposes "Default Jitter Buffer" ("Before playback collect this amount of incoming audio to reduce jittery audio") and "Output Delay" ("Amount of audio time to buffer before output"). The docs list no numeric defaults. — [Mumble Audio Settings](https://www.mumble.info/documentation/user/audio-settings/)
- Barnard (a third-party Mumble-protocol client) defaults to 10 ms packets with a 40 ms per-user jitter buffer. This is from a search snippet only and is not Mumble itself. — [Barnard commit](https://git.stormux.org/storm/barnard/commit/c0ef03693429526c6fa9a8cc4d7ed7797369bb88)

### Inferences
- Typical targets (synthesis, not measured): wired LAN or good intra-country fiber with jitter under 5 ms → 1–2 frames (10–20 ms). Wi-Fi or mobile → 40–80 ms. Bad links → 100 ms or more. Adapt with a high-percentile (e.g. 95th) jitter estimate plus a frame of headroom, and decay slowly.
- Use the Opus decoder's own PLC (`opus_decode(NULL)`) and FEC (`opus_decode(..., decode_fec=1)` on the next packet) rather than generic PLC.
- Clock drift between sender and receiver sound cards (tens of ppm) will slowly grow or drain a fixed buffer. Some drop/insert or time-stretch mechanism is mandatory for long sessions.

### Gaps
- NetEQ's exact target-delay algorithm (UNVERIFIED: histogram of inter-arrival delay with a ~95–97% quantile in `DelayManager`), minimum delay, and packet buffer limits were not in the fetched g3doc. The `delay_manager.cc` source should be read to confirm.
- Mumble's jitter-buffer implementation (UNVERIFIED: historically used the speexdsp `jitter_buffer_*` API in `AudioOutputSpeech`) and its defaults were not confirmed.
- No confirmed maintained Rust port of NetEQ was found (searching "neteq-rs" was not completed). speexdsp's `jitter.c` is a known small C option (UNVERIFIED this session). Check crates.io/GitHub before committing to one.

---

## Q4. OS audio I/O latency (Windows WASAPI shared/IAudioClient3/exclusive/ASIO; cpal, miniaudio, PortAudio; Bluetooth; Linux/macOS)

### Takeaway
On Windows 10/11 the shared-mode audio engine itself adds only about 1.3 ms on render and about 0 ms on capture. The dominant term is the **default 10 ms engine period** in each direction. With `IAudioClient3::InitializeSharedAudioStream` and a driver that supports small buffers, shared mode can run at **128 frames ≈ 2.67 ms at 48 kHz** (the inbox HDAudio driver supports 128–480 samples). **The claim "WASAPI exclusive removes 30–50 ms" is overstated for modern Windows.** Compared with default shared mode, exclusive mode realistically saves about one 10 ms period plus about 1.3 ms per direction, so roughly 10–25 ms round-trip. IAudioClient3 low-latency shared mode gets most of that benefit without locking the device, which matters because gamers need game audio on the same device. ASIO is irrelevant for consumer headsets.

### Cited Findings
- Microsoft Learn "Low Latency Audio" (page dated 2024-12-13, updated 2025-03-26):
  - Before Windows 10, audio engine render latency was ~12 ms (float) or ~6 ms (int). "In Windows 10 and later, the latency has been reduced to 1.3 ms for all applications."
  - Capture engine latency is "~0ms for all applications". Before Windows 10, the engine↔driver buffer "was always set to ~10 ms". Since Windows 10 it is defined by the driver.
  - Windows 10 gives a 4.5–16 ms round-trip reduction versus 8.1 without code changes.
  - Drivers can declare small buffers (e.g. "5 ms, 3 ms, 1 ms"). The sample declares a 2 ms minimum and 128 frames in default mode, "which corresponds to 3 ms if we assume a 48-kHz sample rate".
  - "The inbox HDAudio driver has been updated to support buffer sizes between 128 samples (2.66ms@48kHz) and 480 samples (10ms@48kHz)."
  - `IAudioClient3` methods: `GetSharedModeEnginePeriod` (default/fundamental/min/max period) and `InitializeSharedAudioStream`. Legal periods are multiples of the fundamental period between min and max. `AUDCLNT_E_ENGINE_PERIODICITY_LOCKED` is returned if the engine already runs at a different period. `AUDCLNT_STREAMOPTIONS_MATCH_FORMAT` avoids engine resampling. `AUDCLNT_STREAMOPTIONS_RAW` bypasses OEM APOs ("latency might be improved").
  - "By default all applications … will use 10-ms buffers". When one app requests small buffers, all apps on that endpoint/mode switch to them.
  - Exclusive mode bypasses the engine but locks the endpoint for other apps. ASIO requires a third-party driver.
  - Use MMCSS ("Audio"/"Pro Audio") via the RT Work Queue API for audio threads. Low latency costs more power and CPU wakeups.

  — [Microsoft Learn: Low Latency Audio](https://learn.microsoft.com/en-us/windows-hardware/drivers/audio/low-latency-audio)
- Field reports: a GNOME/GStreamer bug states "shared mode engine period is always 10ms". A FlexASIO discussion reports shared-mode reported latency bottoming out around 20 ms. A PortAudio issue reports glitches at the shared-mode minimum (~21 ms). A Microsoft Q&A thread asks whether shared latency can be lower than 22 ms. — [GNOME bug 793289](https://bugzilla.gnome.org/show_bug.cgi?id=793289); [FlexASIO #8](https://github.com/dechamps/FlexASIO/issues/8); [PortAudio #303](https://github.com/PortAudio/portaudio/issues/303); [MS Q&A](https://learn.microsoft.com/en-us/answers/questions/280467/is-it-possible-that-shared-audio-latency-in-wasapi); [GStreamer wasapisink MR 1529](https://gitlab.freedesktop.org/gstreamer/gstreamer/-/merge_requests/1529)
- cpal (Rust): versions 0.17.x–0.18.x exist (docs.rs, 2026). It exposes `BufferSize::Fixed(n)`, where smaller means lower latency but more CPU and glitch risk. This session found no evidence that cpal's WASAPI backend uses IAudioClient3. — [cpal on docs.rs](https://docs.rs/crate/cpal/latest)
- Mumble on Windows "typically" uses WASAPI, with an optional exclusive-mode toggle described as "not necessary" for most users. — [Mumble Audio Settings](https://www.mumble.info/documentation/user/audio-settings/)

### Inferences
- **Per-direction Windows I/O latency estimate:** default shared ≈ 10 ms period + ~1.3 ms engine + driver/hardware FIFO, so ~12–20 ms per direction in practice, which fits the "~20 ms" reports. IAudioClient3 at 128–240 frames ≈ 3–5 ms + 1.3 ms + HW. Exclusive event-driven at a small period ≈ 3–5 ms + HW. The "30–50 ms" saving would only hold versus a badly configured app (large buffers, e.g. PortAudio/MME defaults or a cpal default buffer) or pre-Windows-10 systems.
- **Practical choice:** use the `wasapi` crate or direct `windows-rs` COM calls for IAudioClient3 shared low-latency mode. Fall back to the default 10 ms period if the driver reports min = default (many USB headsets and vendor drivers). Use cpal only if its WASAPI backend's latency proves acceptable. Measure it.
- **Match the period to the codec frame:** with 10 ms Opus frames, a 10 ms (480-frame) device period aligns naturally. With a 2.67 ms period, accumulate 4 periods (~10.67 ms, not exact), so a small FIFO is needed. Request 48 kHz float and `MATCH_FORMAT` to avoid engine resampling.
- **Bluetooth:** UNVERIFIED this session. Classic BT A2DP/SBC/AAC typically adds 100–200+ ms, and HFP mic mode drops to narrowband/wideband speech quality. Advise USB/wired headsets or 2.4 GHz dongles. A source for this should be found.

### Gaps
- miniaudio (UNVERIFIED: `ma_performance_profile_low_latency`, and whether it uses IAudioClient3), RtAudio, libsoundio and PortAudio WASAPI figures were not fetched.
- Linux PipeWire (UNVERIFIED: default quantum 1024/48000 ≈ 21.3 ms, adjustable via `PIPEWIRE_LATENCY`/`node.latency`, min-quantum 32) and macOS CoreAudio buffer sizes (UNVERIFIED: default ~512 frames, adjustable down to ~32–64) were not verified.
- No measured mouth-to-ear numbers for USB vs onboard HDA headsets were found.

---

## Q5. End-to-end mouth-to-ear latency budget (G.114; Discord/Mumble/TeamSpeak measurements)

### Takeaway
ITU-T G.114 (05/2003) says delays below **150 ms** one-way leave most applications not significantly affected. It keeps **400 ms** as the upper planning limit, and highly interactive tasks are affected at lower values. With the config recommended here (10 ms Opus frames, IAudioClient3 low-latency I/O, a 20–30 ms adaptive jitter buffer, and an in-country path through the host), a **~50–70 ms mouth-to-ear** total is a realistic design target. A default-configured app (20 ms frames, default WASAPI, a 40–60 ms buffer) lands around 100–130 ms.

### Cited Findings
- G.114 rationale: "if delays were kept below 150 ms, then most applications would not be significantly affected", and "an upper limit of 400 ms for network planning purposes was always a part of" G.114. The ITU abstract page mentions an E-model-derived curve for delays "below 500 ms", which conflicts with the 400 ms wording in another copy. G.107 E-model handles mouth-to-ear delay. — [ITU-T G.114 (05/2003) PDF mirror](https://www.cs.columbia.edu/%7Eandreaf/new/documents/other/T-REC-G.114-200305.pdf); [ITU G.114 summary](https://www.itu.int/dms_pubrec/itu-t/rec/g/T-REC-G.114-200305-I!!SUM-HTM-E.htm); [ITU G.114 rec page](https://www.itu.int/rec/T-REC-G.114/index.html)

### Inferences: example budget (one-way, per component; my calculation from the Q1/Q4 sources)

| Stage | Optimized config | Default-ish config |
|---|---|---|
| Capture (WASAPI period + engine/HW) | 3–5 ms (IAudioClient3 128–240 fr) | 10–15 ms |
| Capture→encoder FIFO alignment | 0–3 ms | 0–10 ms |
| Opus algorithmic (frame + look-ahead) | 16.5 ms (10 ms VOIP) / 12.5 ms (restricted) | 26.5 ms (20 ms) |
| Encode + decode CPU | <1 ms (UNVERIFIED) | <1 ms |
| Network sender→host | 5–20 ms (in-country, see gap) | 5–30 ms |
| Host relay (forward only, no transcode) | <1 ms | <1 ms (if mixing: +a full codec delay ≈ 16–27 ms) |
| Network host→receiver | 5–20 ms (0 if receiver is the host) | 5–30 ms |
| Jitter buffer | 10–30 ms | 40–60 ms |
| Playback (period + engine 1.3 ms + HW) | 4–6 ms | 11–15 ms |
| **Total** | **~45–100 ms (typ. ~60)** | **~100–180 ms** |

- Biggest levers, in order: jitter buffer size; frame size (20→10 ms saves 10 ms); WASAPI periods (default→IAudioClient3 saves about 7 ms per direction); relaying via the host instead of mixing; and true P2P mesh for small groups (saves one network hop compared with a host star).
- G.114's 150 ms is a telephony threshold. Gaming callouts benefit from going well below it, but no gamer-perception study was found (see gaps).

### Gaps
- No primary measurements of Discord, Mumble or TeamSpeak mouth-to-ear latency were found in this session.
- Turkey intra-country RTT/one-way figures (e.g. Türk Telekom↔Turkcell Superonline↔Vodafone peering) were not researched here. The 5–30 ms figure is an assumption. Inter-ISP traffic in Turkey may route via Istanbul or abroad and be higher.
- No peer-reviewed data on latency perception thresholds specific to gamers' voice chat was found.

---

## Q6. QoS / DSCP on Windows: does setting DSCP EF (46) work?

### Takeaway
**Setting `IP_TOS`/DSCP via `setsockopt` on Windows does nothing.** Since Vista the call is silently ignored: it returns success, but packets leave unmarked. Real marking needs the **qWAVE (QOS2) API** (`QOSCreateHandle`/`QOSAddSocketToFlow`, with traffic-type based marking; explicitly setting a DSCP value needs Administrators or Network Configuration Operators membership) or a **Policy-based QoS** rule (gpedit/`New-NetQosPolicy`, configured by the user or admin). Even when marked, home routers usually ignore DSCP on the WAN, and ISPs commonly re-mark or bleach it (UNVERIFIED, no source fetched). The benefit is mostly limited to the local Wi-Fi hop via WMM. **The previous claim that "Windows ignores IP_TOS / requires QoS policy or qWAVE" is confirmed.** For this project, DSCP is low priority. Low bitrate, small packets and avoiding bufferbloat matter more.

### Cited Findings
- Microsoft Windows networking blog "Deprecating old QoS APIs": on Vista and later the registry workaround was removed. "Winsock IP_TOS option is no longer available. The call will always be ignored silently" (silent for compatibility). "to get DSCP marking, you should use the QOS2 API". — [Microsoft archive blog: Deprecating old QoS APIs](https://learn.microsoft.com/en-us/archive/blogs/wndp/deprecating-old-qos-apis)
- KB248611 (XP/2003 era): ToS marking via Winsock `setsockopt` is disabled by default but still returns 0 (SUCCESS). — [KB 248611 archive](https://ftp.zx.net.nz/pub/archive/ftp.microsoft.com/MISC/KB/en-us/248/611.HTM)
- PJSIP docs: on Windows the qWAVE route requires the app to be in the Administrators or Network Configuration Operators group. Policy-based QoS needs no app change but must be configured by the user or admin. — [PJSIP QoS guide](https://docs.pjsip.org/en/latest/specific-guides/network_nat/qos.html); [PJSIP socket QoS API](https://docs.pjsip.org/en/latest/api/generated/pjlib/group/group__socket__qos.html)
- Field reports: on Windows 10, `setsockopt(IP_TOS)` succeeds and `getsockopt` reads back the value, but the traffic leaves untagged. Go and libjuice report the same. — [StackOverflow mirror: windows 10 ignores setsockopt ip tos](https://kiwix.lema.org/stackoverflow.com_en_all_2023-11/questions/57950168/windows-10-ignores-setsockopt-ip-tos); [Go issue 42728](https://golang.org/issue/42728); [libjuice #61](https://www.github.com/paullouisageneau/libjuice/issues/61)
- Microsoft "Cable Guy: QoS Support in Windows" (older background article). — [Cable Guy QoS](https://technet.microsoft.com/en-us/cc162504(v=msdn.10))

### Inferences
- Implementation option: call qWAVE with `QOSTrafficTypeVoice` (which may not need admin for traffic-type marking; only explicit DSCP overrides need it, per PJSIP's description). Offer an optional installer step that creates a `New-NetQosPolicy` for the app's executable with DSCP 46. Do not rely on it.
- Bigger wins than DSCP on home links: keep packet rate and size modest, use one UDP socket per peer, and advise users to enable SQM/fq_codel/CAKE on their router if available (bufferbloat dominates under-load latency). This is general networking knowledge, UNVERIFIED this session.

### Gaps
- No primary source was fetched on ISP DSCP bleaching rates (e.g. measurement studies) or Turkish ISP behavior specifically.
- The mapping from qWAVE traffic type to DSCP (UNVERIFIED: Voice → DSCP 56, AudioVideo → 40) and its exact admin requirements were not verified from Microsoft docs this session.

---

## Q7. Sample rate (48 kHz), resampling, frame/period matching

### Takeaway
Run the whole pipeline at **48 kHz**. That is Opus's native fullband rate, and the Windows engine period is defined in 48 kHz frames (128 = 2.67 ms, 480 = 10 ms). The RFC notes resampling can add up to 1.5 ms. Use `AUDCLNT_STREAMOPTIONS_MATCH_FORMAT` or the device mix format to avoid Windows engine resampling. Avoid any app-side resampler unless the device is 44.1 kHz.

### Cited Findings
- RFC 6716 §2: "A small additional delay (up to 1.5 ms) may be required for sampling rate conversion." — [RFC 6716](https://www.rfc-editor.org/rfc/rfc6716)
- Opus supports 8–48 kHz sampling and frames of 2.5–60 ms. 1.6 adds 96 kHz "Opus HD" (irrelevant for voice). — [opus-codec.org](https://opus-codec.org/)
- WASAPI: `AUDCLNT_STREAMOPTIONS_MATCH_FORMAT` exists to avoid engine resampling. `GetSharedModeEnginePeriod` returns legal periods for a format. The inbox HDAudio driver supports 128–480 samples at 48 kHz. — [Microsoft Learn: Low Latency Audio](https://learn.microsoft.com/en-us/windows-hardware/drivers/audio/low-latency-audio)
- At 48 kHz, Opus frame sizes are 120/240/480/960 samples (2.5/5/10/20 ms). — [libopus encoder API docs](https://opus-codec.org/docs/opus_api-1.5/group__opus__encoder.html)

### Inferences
- Pick a device period that divides the Opus frame: 480 frames (10 ms) = 1 frame; 240 frames (5 ms) = 2 periods per frame; 160 frames (3.33 ms) = 3 periods. A 128-frame (2.67 ms) period does not divide 480, so a small ring buffer is needed, adding up to one period of latency.
- Resampling CPU (e.g. speexdsp or rubato in Rust for 44.1↔48 kHz) is small, but it adds filter delay. Avoid it when the device can run at 48 kHz (most USB headsets and HDA codecs can).
- Also budget for the voice DSP chain: AEC, noise suppression (RNNoise or WebRTC APM) and AGC. WebRTC APM processes 10 ms chunks, so it fits a 10 ms frame cadence. AEC needs the far-end reference, and for headset gamers AEC can often be disabled to save CPU and latency (UNVERIFIED; APM was outside this topic's scope).

### Gaps
- No benchmark of resampler CPU and delay (speexdsp quality levels, rubato) was fetched.
- WebRTC APM/RNNoise added latency (e.g. RNNoise ~10 ms frames plus look-ahead) was not verified. It probably belongs to an adjacent research topic.
