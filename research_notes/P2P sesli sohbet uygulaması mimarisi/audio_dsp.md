# Real-time Voice DSP for a Lightweight Gaming Voice Chat App (NS, AEC, AGC, VAD)

Research date: 2026-12-01. Scope: Windows desktop first, Rust or C++, open-source license, low CPU/RAM so game FPS is unaffected. Older sources are dated inline. Items marked "(unverified)" come from general knowledge and were not confirmed against a source in this session. The report writer should present them as unconfirmed or leave them out.

---

## 1. Noise suppression options: latency, CPU, size, sample rate, license, quality

### Takeaway
RNNoise (C, BSD-3) or its pure-Rust port nnnoiseless is the best default. It runs at 48 kHz with 10 ms frames and about 10 ms of look-ahead, has a model of about 85 kB, and runs about 60x faster than real time on one x86 core (2017 figure), which works out to roughly 1.5–2% of a core per stream. DeepFilterNet2/3 gives better quality but adds about 40 ms of algorithmic delay and costs roughly 4–19% of a laptop core (RTF 0.04–0.19). That makes it a good opt-in "high quality" mode, not the default for gaming. WebRTC's classic NS is the cheapest option and is included in the WebRTC APM pipeline (C++ or the pure-Rust sonora port). Krisp and NVIDIA Broadcast are proprietary and cannot be bundled in an open-source app.

### Cited Findings
**RNNoise (Xiph, J.-M. Valin)**
- Hybrid DSP plus small RNN. It uses 22 Bark-scale bands and can't "look ahead more than a few milliseconds (in this case 10 ms)" — [jmvalin.ca RNNoise demo, Sep 2017](https://jmvalin.ca/demo/rnnoise/)
- Speed: "about 60x faster than real-time on an x86 CPU" and about 7x real time on a Raspberry Pi 3 (2017 figures) — [jmvalin.ca demo](https://jmvalin.ca/demo/rnnoise/)
- Model size: "fits in just 85 kB (instead of the 340 kB … as 32-bit floats)", using 8-bit weights — [jmvalin.ca demo](https://jmvalin.ca/demo/rnnoise/)
- Paper: arXiv:1709.08243, "hybrid DSP/deep learning approach to real-time full-band speech enhancement" — referenced via [korben.info on RNNoise 0.2](https://korben.info/en/rnnoise-0-2-noise-suppression-lib-released.html)
- Input must be 48 kHz mono 16-bit PCM in the demo. License BSD-3-Clause. The model format changed after v0.1.1 to a binary format, and models can be loaded at runtime with `rnnoise_model_from_file()`. A smaller "little" model (half the size) is available. AVX2/SSE4.1 can be enabled with `-march` or `--enable-x86-rtcd` — [github.com/xiph/rnnoise](https://github.com/xiph/rnnoise)
- **v0.2 release:** "improved training, SSE4.1 and AVX2 optimizations, and run-time CPU detection". Models were trained only on publicly available datasets — [korben.info](https://korben.info/en/rnnoise-0-2-noise-suppression-lib-released.html), [Phoronix forum thread "RNNoise 0.2 Released With AVX2 Optimizations"](https://Phoronix.com/forums/node/1457537). The exact date could not be fetched (Phoronix and Xiph GitLab returned 403). Search results put it about two years before late 2026, which fits the "2024" in the brief. Tags: [gitlab.xiph.org/xiph/rnnoise/-/tags](https://gitlab.xiph.org/xiph/rnnoise/-/tags)
- **Known regression in v0.2 for keyboard noise:** an issue titled "Regression with v0.2: Filtering of keyboard strokes no longer working properly". The user reported that v0.2 fails to filter aggressive, loud typing and went back to an older commit — [Xiph GitLab issue #12](https://gitlab.xiph.org/xiph/rnnoise/-/issues/12) (summary from search snippet only; the page returned 403)
- RNNoise is distributed as WASM for Jitsi (`@jitsi/rnnoise-wasm@0.2.0`) — [jsdelivr](https://cdn.jsdelivr.net/npm/@jitsi/rnnoise-wasm@0.2.0/rnnoise/README)

**nnnoiseless (pure-Rust RNNoise port, jneem)**
- Rust port of RNNoise. Latest version 0.5.2. Mostly safe Rust, with `unsafe` in two places for f32→Complex casts — [docs.rs nnnoiseless README](https://docs.rs/crate/nnnoiseless/latest/source/README.md), [lib.rs](https://www.lib.rs/crates/nnnoiseless)
- The fully safe port was first about 50% slower. After optimization it beat the C version in the author's benchmark (the author's own claim) — [jneem blog](https://jneem.github.io/nnnoiseless), [Rust "Crate of the Week"](https://users.rust-lang.org/t/crate-of-the-week/2704/790)
- The deprecated `rnnoise-c` bindings crate recommends nnnoiseless because it "compiles on windows, requires no libclang, and is faster than the C version" — [docs.rs rnnoise-c](https://docs.rs/crate/rnnoise-c/^0.2.0)

**DeepFilterNet (Schröter et al.; v1/v2/v3)**
- License: MIT OR Apache-2.0. Full-band 48 kHz. The `deep-filter` binary is written in Rust (48 kHz WAV only). There is a LADSPA plugin for real-time use with PipeWire filter-chain. DeepFilterNet2 is the default in the CLI, and DF3 is in the repo/citations. The repo is active (1,603 commits, 5.1k stars). No last-commit date was visible — [github.com/Rikorose/DeepFilterNet](https://github.com/Rikorose/DeepFilterNet)
- DF2 paper: 20 ms windows, 50% overlap, 2-frame look-ahead, giving **40 ms overall algorithmic delay**. RTF measured on a notebook i5-8250U — [arXiv 2205.05474 (DeepFilterNet2, 2022)](https://arxiv.org/pdf/2205.05474)
- Original DeepFilterNet: single-thread RTF 0.19 on an i5-8250U. A minimal-latency configuration gives 5 ms with N_FFT = 240 — [arXiv 2110.05588 (2021)](https://arxiv.org/pdf/2110.05588)
- DF demo paper (May 2023, "Perceptually Motivated Real-Time Speech Enhancement"): "real-time-factor of 0.19 on a single threaded notebook CPU" — [arXiv 2305.08227](https://arxiv.org/abs/2305.08227)
- An optimized DF2 RTF of about 0.04 is cited only by a secondary summary, not checked against the primary source — [emergentmind](https://www.emergentmind.com/topics/deepfilternet-framework)
- DNSMOS on the DNS4 blind set (DF2 paper): noisy input SIG/BAK/OVL = 4.14/2.94/3.29. DF2 + post-filter = 4.19/4.47/3.90 — [arXiv 2205.05474](https://arxiv.org/pdf/2205.05474)
- DF3 vs DF2 on VCTK/DEMAND (secondary, unverified): WB-PESQ 3.17 vs 3.08, STOI 0.944 vs 0.943 — [emergentmind](https://www.emergentmind.com/topics/deepfilternet)
- DF3 "shows comparable performance to DeepFilterNet2" (DPDFNet paper, Dec 2025) — [arXiv 2512.16420](https://arxiv.org/pdf/2512.16420)

**Discord / Krisp (proprietary)**
- Krisp is "3rd party machine learning, noise filtration software that runs on your device". "No data is ever sent to Krisp's servers". When CPU usage is really high, Krisp turns itself off automatically and notifies the user — [Discord Krisp FAQ](https://support.discord.com/hc/en-us/articles/360040843952)
- No public numbers were found for Krisp's model size, frame size or per-core load. An old Krisp SDK page (2020 archive) says it uses DNNs trained on tens of thousands of hours of audio — [krisp.ai/sdk (Wayback 2020)](https://webcf.waybackmachine.org/web/20200817033705/https://krisp.ai/sdk)

**WebRTC NS, Speex preprocessor:** see sections 3 and 5 (Mumble offers Speex, RNNoise or both).

### Inferences
- CPU per stream: 60x real time means about 1/60 of a core, roughly **1.5–2% of one 2017-era x86 core** per 48 kHz mono stream. With SSE4.1/AVX2 in v0.2, a modern CPU should need less than that. DeepFilterNet at RTF 0.04–0.19 needs **4–19% of a laptop core**, 2–10x more than RNNoise, plus 40 ms of delay. The app only denoises the local mic (one stream per client), so either fits on the CPU. The 40 ms delay is the real cost for gaming callouts.
- RAM: RNNoise's weights are under 100 kB, and its per-stream state is small (unverified, likely tens of kB). DeepFilterNet's model is a few MB plus a tract/ONNX runtime (unverified).
- Keyboard and mouse clicks: RNNoise is tuned for stationary and babble noise and is known to be weaker on sharp transients, and the v0.2 regression makes this worse. Plan a noise gate / VAD hold on top (section 3). Exposing both the v0.1-era and v0.2 models as options is worth considering (runtime model loading is supported).
- NVIDIA Broadcast / RTX Voice (unverified): proprietary, needs an NVIDIA RTX GPU, and runs on the GPU, so it competes with the game for the GPU. Users can still run it themselves as a virtual mic input, so the app only needs to allow any input device.
- Krisp is proprietary and paid (SDK license), so it can't ship in an OSS app.

### Gaps
- No primary source found for the RNNoise v0.2 release date (the 403 errors blocked Phoronix and Xiph GitLab), or for v0.2 per-frame CPU numbers.
- No independent side-by-side DNSMOS/PESQ benchmark of RNNoise vs DeepFilterNet vs Krisp vs WebRTC NS was found in this session.
- Not confirmed: whether the `deep_filter` crate (libDF on crates.io) is maintained for real-time embedding in Rust in 2026, and what its model and runtime size is.
- NVIDIA Broadcast's GPU and VRAM cost was not checked.

---

## 2. Echo cancellation: WebRTC AEC3, Speex AEC, need with headphones

### Takeaway
WebRTC AEC3 is the modern open-source standard (BSD-3). It is available as C++ (freedesktop webrtc-audio-processing 2.x, upstream M131) and as a pure-Rust port (sonora, upstream M145+). A full APM pipeline with AEC3, NS and AGC2 costs about 11–13 µs per 10 ms frame at 48 kHz on an M4 Max, about 0.1% of a core. AEC needs the far-end (render) signal fed in as a reference, and that signal must be time-aligned with the mic. With headphones, AEC is largely unnecessary. It should be on by default only when output goes to speakers, or be a user toggle.

### Cited Findings
- sonora is a pure-Rust port of WebRTC APM from **M145 plus 15 upstream fixes up to M156**. It includes AEC3, NS, AGC2 (with RNN VAD) and a high-pass filter, plus a C API (`sonora-ffi`). License BSD-3. Releases: 0.1.0 (2026-02-11), 0.2.0 (2026-07-29), 0.3.0 (2026-11-07). Requires Rust 1.91 — [github.com/dignifiedquire/sonora](https://github.com/dignifiedquire/sonora), [docs.rs sonora](https://docs.rs/crate/sonora/0.1.0)
- sonora benchmark, full pipeline (AEC3+NS+AGC2), 10 ms frames, Apple M4 Max: **16 kHz mono 4.2 µs (Rust) vs 4.0 µs (C++)**; **48 kHz mono 13.3 µs vs 10.8 µs** — [sonora README](https://github.com/dignifiedquire/sonora)
- sonora: Windows x86_64 (SSE2, AVX2 with runtime detection) is built and tested in CI. The 2400+ C++ reference tests pass against the Rust backend. The experimental neural residual echo estimator is not ported. Some of the work was AI-assisted. Small community (102 stars) — [sonora README](https://github.com/dignifiedquire/sonora)
- `sonora-aec3` is a frequency-domain, partitioned-block AEC3 port. A separate, unrelated `aec3` crate family (0.1–0.4) exists, so don't confuse them — [docs.rs sonora-aec3](https://docs.rs/crate/sonora-aec3/0.1.0), [docs.rs aec3](https://docs.rs/crate/aec3/0.4.0)
- Speex AEC requirement: echo present in the input must already have been passed to the canceller as `echo_frame`, so a correctly aligned render reference is mandatory — [Mumble commit citing the Speex manual](https://github.com/mumble-voip/mumble/commit/12ce17ee2a697e2034e9a7190b3891ec9fd76df7)
- Speex's preprocessor, echo canceller and jitter buffer live in libspeexdsp — [speex.org news](https://svn.xiph.org/websites/speex.org/news/index.shtml.en)
- Mumble AEC modes: "Mixed" (low CPU, works best with equally loud speakers and a central mic) and "Multichannel" (handles echo much better, higher CPU) — [Mumble Audio Settings](https://www.mumble.info/documentation/user/audio-settings/)
- Historical reports of Speex AEC fragility in Mumble ("echo cancellation is completely broken", Ubuntu Precise, 2012) — [Launchpad #965495](https://bugs.launchpad.net/bugs/965495)

### Inferences
- **Headphones:** with closed headphones, the far-end audio does not leak into the mic, so AEC only adds CPU and risks distorting speech. Recommendation: AEC off by default, with a toggle labelled "I use speakers". Alternatively, auto-enable it when the output device looks like speakers (heuristic, unverified feasibility on Windows).
- Render reference: in the app, the reference is the final mixed output buffer just before it goes to WASAPI. Both the capture and render streams must go through the same APM instance at the same sample rate, and the stream delay must be reported (`set_stream_delay_ms`). AEC3 has a delay estimator, but large or jittery offsets hurt it.
- Latency: AEC3 works on 10 ms frames, adding about 0 ms of algorithmic delay beyond framing (unverified detail). CPU cost is negligible next to a game.
- Speex AEC is older and more brittle (see the Mumble history). Prefer AEC3.

### Gaps
- No Windows x86 CPU benchmarks for AEC3 were found. The only numbers are sonora's M4 Max figures.
- The exact algorithmic delay of AEC3 and of WebRTC NS was not confirmed from a primary source.

---

## 3. AGC, VAD, PTT vs voice activation, noise gate, transient suppression

### Takeaway
Use WebRTC AGC2 (adaptive digital gain, RNN VAD, limiter, clipping predictor) for gain. AGC1 and "experimental AGC" are legacy, and freedesktop 2.0 dropped ExperimentalAgc, ExperimentalNs and transient suppression. For voice activation, combine RNNoise's built-in VAD probability (free, since it is returned per frame) with a hold/hangover timer and a noise gate. Silero VAD (MIT, about 2 MB, under 1 ms per 30 ms chunk, 8/16 kHz) is more accurate but needs ONNX Runtime. Offer PTT, voice activation and continuous, like Mumble.

### Cited Findings
- AGC2 (sonora port description): an RNN-based VAD drives an adaptive digital gain controller with a limiter and clipping predictor. It also has fixed digital gain, speech level estimation and input volume control — [docs.rs sonora-agc2](https://docs.rs/crate/sonora-agc2/0.1.0)
- In the WebRTC C++ code: fixed gain is applied first, then adaptive gain, then the limiter. The internal VAD is created only if `use_internal_vad`, so APM does not run the same VAD twice — [webrtc gain_controller2.cc](https://webrtc.googlesource.com/src/+/main/modules/audio_processing/gain_controller2.cc)
- freedesktop webrtc-audio-processing **v2.0 (2025-01-08)**: bumped to WebRTC M131. ExperimentalAgc and ExperimentalNs removed. iSAC and webrtc-audio-coding removed. **Transient suppression removed**. Built with meson/ninja. **v2.1 released 2025-01-22** — [freedesktop project page](https://www.freedesktop.org/software/pulseaudio/webrtc-audio-processing/), [v2.0 announce](https://lists.freedesktop.org/archives/pulseaudio-discuss/2025-January/032489.html), [v2.1 announce](https://lists.freedesktop.org/archives/pulseaudio-discuss/2025-January/032492.html), [Gentoo 2.1 ebuild (2026)](https://ftp.kaist.ac.kr/gentoo-portage/media-libs/webrtc-audio-processing/webrtc-audio-processing-2.1.ebuild), [Arch 2.1-8](https://www.archlinux.org/packages/extra/x86_64/webrtc-audio-processing)
- Silero VAD: **MIT license** (some mirrors show an outdated CC BY-NC badge). JIT model about 2 MB. 8 and 16 kHz. Chunks of 30+ ms. **Under 1 ms per chunk on a single CPU thread**. Runtimes: PyTorch, ONNX Runtime, with C++ and Rust examples (Rust example via wavekat-vad) — [silero-vad README (raw)](https://raw.githubusercontent.com/snakers4/silero-vad/master/README.md). Version 6.x is the latest PyPI line — [PyPI silero-vad 6.2.0](https://pypi.org/project/silero-vad/6.2.0/), [HF silero-vad-v6](https://huggingface.co/mlx-community/silero-vad-v6)
- Silero's guidance: user-perceived latency is roughly CPU time plus chunk size, and anything under about 100 ms is "good enough" — [The Gradient (2021)](https://thegradient.pub/one-voice-detector-to-rule-them-all)
- Mumble transmission modes: Push To Talk (with hold time and double-press latch), Voice Activity (amplitude or signal-to-noise threshold), Continuous (warned to pick up background and speaker noise) — [Mumble Audio Settings](https://www.mumble.info/documentation/user/audio-settings/)
- Mumble's "Maximum Amplification" boosts weak mics (a simple gain cap rather than a named AGC) — [Mumble Audio Settings](https://www.mumble.info/documentation/user/audio-settings/)

### Inferences
- RNNoise's `rnnoise_process_frame()` returns a voice probability per 10 ms frame (unverified API detail, widely used, e.g. in Mumble and Jitsi). That gives a free VAD with no extra model. A good gate is: open at p > 0.6–0.8 for 1–2 frames, close after p < threshold for 200–400 ms (hangover), and fade over 5–10 ms to avoid clicks. These are typical values, not sourced.
- WebRTC's classic GMM VAD (`webrtc-vad` crates) is cheaper but much less accurate than RNN-based VADs (unverified).
- Keyboard and mouse clicks: transient suppression was removed upstream (2.0), and the RNNoise v0.2 regression exists, so the practical defence is VAD plus a gate (clicks between words get gated), PTT, and optionally DeepFilterNet. Recommend PTT as an easy option for mechanical-keyboard users.
- Silero needs 16 kHz input, so a 48→16 kHz downsample is required. It adds about 30 ms of chunking if used for gating, plus the ONNX Runtime dependency (several MB, unverified). It is better kept as an optional upgrade than the default.

### Gaps
- No source confirming Chrome's default getUserMedia AGC configuration (AGC1 analog vs AGC2) was found.
- No direct accuracy comparison of RNNoise VAD vs Silero vs WebRTC VAD was retrieved.

---

## 4. Bindings and maintenance status (2025–2026)

### Takeaway
For Rust: **sonora** (pure Rust, BSD-3, actively released through Nov 2026, Windows CI) is the easiest way to get WebRTC AEC3, NS and AGC2 without a C++/meson toolchain. **tonarino/webrtc-audio-processing** (2.x, wraps freedesktop's C++ 2.x) is the more battle-tested wrapper, but it needs meson, ninja and a C++ compiler, and Windows is undocumented. **nnnoiseless** (0.5.2) is pure-Rust RNNoise. For C++: freedesktop webrtc-audio-processing 2.1 plus xiph/rnnoise plus speexdsp.

### Cited Findings
- tonarino/webrtc-audio-processing: Rust wrapper of "PulseAudio's repackaging of WebRTC's AudioProcessing module". Major version tracks upstream (2.x). `bundled` feature compiles the C++ statically (needs clang/gcc, pkg-config, meson, ninja; WebRTC as a git submodule). `experimental-aec3-config` flag. License BSD-3. 332 stars, 189 commits. Docs list only Linux and macOS install steps — [GitHub tonarino](https://github.com/tonarino/webrtc-audio-processing), [docs.rs 2.0.0 README](https://docs.rs/crate/webrtc-audio-processing/2.0.0/source/README.md)
- freedesktop webrtc-audio-processing: 1.0 announced Nov 2020; 2.0 on 2025-01-08 (M131); 2.1 on 2025-01-22. Packaged in Arch, Gentoo, Alpine, FreeBSD — [v1.0 announce (2020)](https://lists.freedesktop.org/archives/gstreamer-devel/2020-November/076784.html), [freedesktop page](https://www.freedesktop.org/software/pulseaudio/webrtc-audio-processing/), [FreshPorts](https://www.freshports.org/audio/webrtc-audio-processing2/), [Alpine](https://pkgs.alpinelinux.org/package/v3.22/community/x86_64/webrtc-audio-processing-2)
- sonora: 0.3.0 on 2026-11-07, Windows x86_64 build and test in CI, AVX2 runtime detection, C API — [GitHub sonora](https://github.com/dignifiedquire/sonora), [docs.rs](https://docs.rs/crate/sonora/0.1.0)
- nnnoiseless 0.5.2, pure Rust, builds on Windows without libclang — [docs.rs](https://docs.rs/crate/nnnoiseless), [rnnoise-c deprecation note](https://docs.rs/crate/rnnoise-c/^0.2.0)
- DeepFilterNet: Rust core (libDF), `deep-filter` binary, LADSPA plugin. MIT/Apache-2.0 — [GitHub](https://github.com/Rikorose/DeepFilterNet)
- teamtalk Rust crate exposes Speex/WebRTC preprocessing types (TeamTalk SDK) — [docs.rs teamtalk preprocess.rs](https://docs.rs/crate/teamtalk/latest/source/src/types/preprocess.rs)

### Inferences
- License compatibility: all candidates (RNNoise BSD-3, nnnoiseless BSD-3 per upstream (unverified), WebRTC/sonora BSD-3, DeepFilterNet MIT/Apache, Silero MIT, speexdsp BSD-style (unverified)) are permissive and compatible with MIT, Apache or GPL projects.
- Risk: sonora is young (2026) and a small project. Mitigation: hide DSP behind a trait so it can be swapped for tonarino's C++ wrapper.
- `speexdsp-rs` exists (unverified status). Speex is only worth using for its resampler or a minimal preprocessor fallback.

### Gaps
- The maintenance status of the `deep_filter` crate, `speexdsp-rs`, and `webrtc-vad` crates was not checked.
- Whether tonarino's `bundled` build works on Windows MSVC was not confirmed.

---

## 5. What Mumble, TeamSpeak, Discord and browser WebRTC do

### Takeaway
Mumble: Speex preprocessor and/or RNNoise. Since 1.5 RC3 it uses its own fork "ReNameNoise", with Speex and "Both" options, Speex-based AEC (Mixed/Multichannel), 20 ms packets by default, and positional audio. Discord: Krisp on-device ML NS (proprietary), which turns off automatically under high CPU. Browsers: the WebRTC APM (AEC3, NS, AGC). TeamSpeak: no source retrieved.

### Cited Findings
- Mumble 1.5.629 RC3 changelog: "ReNameNoise as a replacement for RNNoise (#6364)" — [Mumble 1.5.629 RC3 blog](https://www.mumble.info/blog/mumble-1.5.629-rc-3/); Mumble "reintroduces RNNoise in the form of our own fork" — [mumble.info](https://www.mumble.info/)
- Mumble NS options: Disabled / Speex / RNNoise / Both. AEC: Disabled / Mixed / Multichannel. Audio per packet: "20 ms gives low delay without common driver problems", and some drivers have issues with 10 ms. Opus low-delay mode (≥64 kb/s) saves about 15 ms. Jitter buffer and output delay are configurable. Positional audio has min/max distance, minimum volume and bloom — [Mumble Audio Settings](https://www.mumble.info/documentation/user/audio-settings/)
- Arch's Mumble packages depend on rnnoise and speexdsp. Latest 1.5.857 and 1.5.915 — [Arch mumble](https://archlinux.org/packages/extra/x86_64/mumble), [Mumble blog 1.5.915](https://www.mumble.info/blog/)
- Mumble has an audio-input debug doc for the preprocessing chain — [Debian sources AudioInputDebug.md](https://sources.debian.org/src/mumble/1.5.857-1/docs/dev/AudioInputDebug.md)
- Discord Krisp: on-device, auto-disables under high CPU, on Windows, Linux, Mac (Apple CPU, macOS 12+), Android and iOS — [Discord Krisp FAQ](https://support.discord.com/hc/en-us/articles/360040843952), [Discord blog](https://discord.com/blog/tune-into-discord-with-krisp-noise-suppression-on-ios-and-android), [technobezz 2026](https://www.technobezz.com/how-to-fix-discord-noise-suppression-not-working)

### Inferences
- Browser WebRTC (unverified): `getUserMedia` defaults to `echoCancellation`, `noiseSuppression` and `autoGainControl` all true, implemented by the same APM (AEC3 plus WebRTC NS plus AGC). So the sonora or webrtc-audio-processing pipeline gives browser-equivalent processing.
- Discord's auto-disable under high CPU is a useful pattern to copy. If the audio thread misses deadlines, fall back from DeepFilterNet to RNNoise to WebRTC NS.
- TeamSpeak 3/5 (unverified): proprietary, with its own NS/AEC/AGC. TS5 reportedly added ML noise suppression. No source found.

### Gaps
- TeamSpeak's DSP stack was not researched (no sources fetched).
- Chrome's exact default APM config was not verified from source.

---

## 6. Processing order, frame sizes, real-time threading

### Takeaway
Capture at 48 kHz mono and work in 10 ms (480-sample) frames. Every candidate (RNNoise, WebRTC APM/sonora) natively uses 10 ms at 48 kHz, so no resampling or re-blocking delay is added. Order: **high-pass → AEC3 (with render reference) → NS (RNNoise or WebRTC NS) → AGC2 (with limiter) → VAD/gate → Opus encode (20 ms packets, or 10 ms for lowest latency)**. Run the DSP on a dedicated high-priority thread fed by a lock-free SPSC ring buffer, with all buffers pre-allocated.

### Cited Findings
- sonora/WebRTC APM examples use 48 kHz mono, 10 ms frames (480 samples) — [docs.rs sonora](https://docs.rs/crate/sonora/0.1.0)
- RNNoise: 48 kHz input, 10 ms look-ahead — [xiph/rnnoise](https://github.com/xiph/rnnoise), [jmvalin demo](https://jmvalin.ca/demo/rnnoise/)
- Mumble recommends 20 ms packets; 10 ms causes trouble on some drivers. Opus low-delay mode saves about 15 ms — [Mumble Audio Settings](https://www.mumble.info/documentation/user/audio-settings/)
- In WebRTC AGC2, fixed gain comes before adaptive gain, with the limiter last — [gain_controller2.cc](https://webrtc.googlesource.com/src/+/main/modules/audio_processing/gain_controller2.cc)
- DeepFilterNet adds 40 ms of algorithmic delay (20 ms window plus 2-frame look-ahead) — [DF2 paper](https://arxiv.org/pdf/2205.05474)

### Inferences
- Why AEC goes first: AEC needs the mic signal as linear as possible relative to the render reference. NS and AGC are non-linear and time-varying and would break echo-path modeling. NS goes before AGC so AGC doesn't amplify noise. The VAD runs on the cleaned signal (or uses RNNoise's probability directly). The limiter is the last stage before encoding. This matches WebRTC APM's internal ordering (unverified detail).
- If you use RNNoise instead of WebRTC NS inside the APM: run APM with AEC3 and the high-pass filter only, then RNNoise, then AGC2. Sonora exposes components as separate crates, which makes this easy. With tonarino's wrapper, disable NS in the config.
- Latency budget at the mic: about 10 ms capture buffer (WASAPI shared mode; exclusive or low-latency IAudioClient3 can go lower, unverified), plus about 10 ms RNNoise look-ahead, plus 10–20 ms Opus frame, plus about 2.5–6.5 ms Opus look-ahead. That is roughly 30–45 ms before the network. DeepFilterNet would add about 30 ms on top.
- Real-time hygiene (general practice, unverified sources): no heap allocation, locks, logging or syscalls in the audio callback. Pre-allocate frames. Use a lock-free SPSC ring (e.g. Rust `rtrb`/`ringbuf`) between the WASAPI callback and the DSP thread. Set thread priority via MMCSS (`AvSetMmThreadCharacteristics("Pro Audio")`) on Windows. Keep DSP to one core so it doesn't fight the game's render thread. Denormals: set FTZ/DAZ.
- CPU totals per client: mic chain (sonora full pipeline ≈ 0.13% of a core at 48 kHz on M4 Max, plus RNNoise ≈ 1–2%) comes to well under 3% of one core. That is negligible for FPS.

### Gaps
- No measured end-to-end latency numbers for a WASAPI plus RNNoise plus Opus pipeline on Windows were found.

---

## 7. Receive side: per-user volume, mixing, limiter, spatial audio

### Takeaway
Decode each peer's Opus stream, apply per-user gain (and optional mute), sum in float32, and run one output limiter (soft-clip or look-ahead peak limiter) before converting to device format. Positional audio (as in Mumble) is an optional feature: distance attenuation plus stereo panning or HRTF. Don't run NS per incoming stream; each sender already denoises.

### Cited Findings
- Mumble positional audio: volume and direction from in-game position. Full volume within the minimum distance, minimum volume at the maximum distance. Bloom controls spread. A 0% minimum volume makes far players inaudible — [Mumble Audio Settings](https://www.mumble.info/documentation/user/audio-settings/)
- Mumble exposes a jitter buffer and output delay (lower values mean less latency, higher values mean less jitter) — [Mumble Audio Settings](https://www.mumble.info/documentation/user/audio-settings/)
- AGC2's limiter design (fixed gain → adaptive gain → limiter) can be reused as the output limiter stage — [gain_controller2.cc](https://webrtc.googlesource.com/src/+/main/modules/audio_processing/gain_controller2.cc), [sonora-agc2](https://docs.rs/crate/sonora-agc2/0.1.0)

### Inferences
- Mixing N streams is N decode calls (Opus decode is cheap, well under 1% of a core per stream, unverified) plus N multiply-adds per sample. For a friends group (≤10–20 peers) this is trivial.
- Clipping: summing several loud speakers in float can exceed ±1.0. Use a limiter with 1–5 ms attack, about 100 ms release, ceiling −1 dBFS, or tanh soft-clip as a fallback. Optional "ducking" of the game is out of scope.
- The mixed output buffer is also the AEC render reference (section 2). Feed it to `process_render` before the limiter or after it, but it must match what the speakers actually play (after the limiter is safest; unverified).
- Positional audio needs game position data (Mumble uses per-game plugins reading memory or an API). This is high effort, so treat it as a v2 feature. Simple stereo panning per user (manual placement) is a cheap substitute.

### Gaps
- No sources fetched on HRTF libraries (e.g. Steam Audio, OpenAL Soft) or their licenses for spatial audio.

---

## Recommended default pipeline (synthesis for the report writer)

Per client, mic side, at 48 kHz mono f32 with 10 ms frames, on a dedicated MMCSS "Pro Audio" thread:
1. High-pass filter (WebRTC APM / sonora).
2. AEC3, **off by default** (headphones). On when the user picks "speakers". Render reference = final mixed output.
3. Noise suppression: **RNNoise via nnnoiseless (Rust) or xiph/rnnoise (C)** as the default. Options: "Off", "Light (WebRTC NS)", "Strong (DeepFilterNet, +40 ms)".
4. AGC2 (adaptive digital plus limiter) from sonora or webrtc-audio-processing 2.x.
5. Transmission: PTT / voice activation (RNNoise VAD probability plus threshold, 200–400 ms hangover, fade) / continuous. Optional Silero VAD.
6. Opus encode, 20 ms frames by default (10 ms low-latency option).
7. Auto-fallback to cheaper NS if the DSP thread misses deadlines (the Discord/Krisp pattern).

Receive side: Opus decode per peer → jitter buffer → per-user gain/mute → float sum → output limiter → WASAPI (and AEC render tap).

Libraries (all permissive): sonora (BSD-3, pure Rust, WebRTC M145+) or tonarino/webrtc-audio-processing 2.x (BSD-3, C++ freedesktop 2.1, M131), nnnoiseless 0.5.2 / RNNoise 0.2 (BSD-3), DeepFilterNet (MIT/Apache-2.0), Silero VAD (MIT).
