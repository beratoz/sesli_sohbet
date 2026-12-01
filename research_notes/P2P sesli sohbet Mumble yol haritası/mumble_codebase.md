# Mumble Codebase: Fork vs. Reuse for a Host-Based P2P Gaming Voice App

Method note: Most code facts below come from a shallow clone of `mumble-voip/mumble` master at commit `0d30a6da86c4b2ffd42db13bba62abbed0618ff6` (committed 2026-11-28), analysed locally on 2026-12-01. Code citations point to that tree: https://github.com/mumble-voip/mumble/tree/0d30a6da86c4b2ffd42db13bba62abbed0618ff6 (shortened below as `[tree]`). Line counts are raw `wc -l` over `*.cpp/*.h/*.hpp/*.c/*.mm/*.proto`, so they include comments and blank lines. They were measured by the researcher and are not taken from a published source.

## 1. Repository layout, size, languages, build system, Windows build, CI

### Takeaway
Mumble (master = 1.7.x dev; stable = 1.5.x; 1.6 still at RC2 as of Dec 2026) is a ~118k-line C++20 / Qt6 codebase. About 73k lines are the Qt Widgets client, ~22k the server, and ~7.5k shared protocol/networking code. On Windows it builds only statically, through a Mumble-maintained vcpkg fork that needs 30–60 GB of disk space. Building it is heavyweight compared with a Rust/cargo project.

### Cited Findings
- Top-level dirs: `3rdparty, cmake, docs, helpers, icons, installer, ipcutils, macx, overlay, overlay_gl, overlay_winx64, plugins, samples, scripts, src, themes`. `src/` contains `crypto, database, mumble (client), murmur (server), tests, benchmarks` plus shared root files (`Mumble.proto`, `MumbleUDP.proto`, `MumbleProtocol.cpp`, `Connection.cpp`, `ACL.cpp`, `Channel.cpp`, `User.cpp`, `SSL.cpp` …) — [tree](https://github.com/mumble-voip/mumble/tree/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src); official layout description in [docs/dev/TheMumbleSourceCode.md](https://github.com/mumble-voip/mumble/blob/master/docs/dev/TheMumbleSourceCode.md)
- Measured line counts (C/C++/proto, incl. comments): `src/` total 118,009; `src/mumble` (client) 72,753; `src/murmur` (server) 22,351; shared `src/*` root files 7,521; `src/database` (new SOCI-based DB layer) 4,488; `src/crypto` 931; `src/tests` 8,926; `plugins/` (positional-audio game plugins) 15,290; `overlay/` 6,254; `overlay_gl/` 1,003; `3rdparty/` (non-submodule parts) 28,751 — measured from [tree]
- Client has 129 `.cpp` files and 37 Qt Designer `.ui` forms; no QML (0 `.qml` files) — measured from [tree/src/mumble](https://github.com/mumble-voip/mumble/tree/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble)
- Key file sizes: `MainWindow.cpp` 4,358 lines; `AudioInput.cpp` 1,256; `AudioOutput.cpp` 895; `AudioOutputSpeech.cpp` 490; `AudioPreprocessor.cpp` 179; `ServerHandler.cpp` 1,253; client `Messages.cpp` 1,309; `WASAPI.cpp` 1,296; server `Server.cpp` 3,378; server `Messages.cpp` 2,640; `MumbleProtocol.cpp` 982; `Mumble.proto` 639; `MumbleUDP.proto` 85 — measured from [tree]
- Languages and standards: CMake ≥3.28, `CMAKE_CXX_STANDARD` forced to at least 20; `find_package(Qt6 6.2 …)` (Qt5 support is gone on master); project version `1.7.${BUILD_NUMBER}` — [CMakeLists.txt](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/CMakeLists.txt), [src/CMakeLists.txt](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/CMakeLists.txt)
- Required dependencies (find_package): shared code needs Qt6, OpenSSL, Protobuf, spdlog, CLI11. The client adds Poco, nlohmann_json, SndFile, utf8cpp, Boost, readerwriterqueue, Opus, SpeexDSP, RNNoise, and optionally Qt TextToSpeech/DBus/X11/ALSA. The server adds Qt6::Sql, SOCI ≥4.1.4, optional ZeroC Ice, and optional Qt Widgets (tray) — [src/mumble/CMakeLists.txt](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble/CMakeLists.txt), [src/murmur/CMakeLists.txt](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/murmur/CMakeLists.txt), [src/database/CMakeLists.txt](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/database/CMakeLists.txt)
- Git submodules: minhook, speexdsp (xiph), rnnoise (xiph), tracy, cmake-compiler-flags, flag-icons. Opus is not a submodule and comes from vcpkg/system — [.gitmodules](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/.gitmodules)
- Build options include `client`, `server`, `plugins`, `overlay`, `rnnoise`, `bundled-speex`, `wasapi` (Win default ON), `asio` (OFF), `jackaudio`, `portaudio`, `ice` (server, ON), `crash-report`, `update`, `translations`. Client and server can therefore be built independently — [CMakeLists.txt](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/CMakeLists.txt), [src/mumble/CMakeLists.txt](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble/CMakeLists.txt)
- "On Windows we only support static builds", and you must set up Visual Studio (MSVC) first — [docs/dev/build-instructions/build_windows.md](https://github.com/mumble-voip/mumble/blob/master/docs/dev/build-instructions/build_windows.md)
- Dependencies are managed by vcpkg through a Mumble-hosted fork (github.com/mumble-voip/vcpkg) that also offers pre-built environments. "The entire build environment will require between 30GB and 60GB" of disk. Upstream vcpkg lacks a compatible ZeroC Ice, so Ice must be disabled if you don't use their fork. The recommended Windows triplet is `x64-windows-static-md` — [docs/dev/build-instructions/build_static.md](https://github.com/mumble-voip/mumble/blob/master/docs/dev/build-instructions/build_static.md)
- New (2025–26): an optional CMake "dependency provider" can auto-fetch, via FetchContent, those dependencies that have a `tracked_version` in `dependencies.json`. It is off by default — [docs/dev/build-instructions/dependency_provider.md](https://github.com/mumble-voip/mumble/blob/master/docs/dev/build-instructions/dependency_provider.md)
- CI: GitHub Actions workflows (`build.yml`, `pr-checks.yml`, `freebsd.yml`, `release_dispatch.yml`, `backport.yml`, `winget.yml`, `stale_issues.yml`) plus Azure Pipelines (`.ci/azure-pipelines`) — [.github/workflows](https://github.com/mumble-voip/mumble/tree/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/.github/workflows)
- Repo stats (2026-12-01): 8,454 stars, 1,437 forks, 482 open issues, last push 2026-11-29 — [GitHub API repos/mumble-voip/mumble](https://api.github.com/repos/mumble-voip/mumble)

### Inferences
- A fork brings ~95k lines of C++ (client + shared + server) into scope. Even if most of it is never modified, it all has to compile, and every upstream merge touches it.
- Windows dev-environment setup (MSVC + 30–60 GB vcpkg fork + Qt6 static) is a significant onboarding cost for volunteer contributors. A Rust/cargo stack is far lighter to set up.

### Gaps
- No published LOC breakdown (cloc/OpenHub) for 2026. The numbers above are the researcher's raw line counts.
- Clean-machine Windows build time was not measured.

## 2. Client–server coupling: can Mumble go P2P? Can Murmur be embedded on the host PC?

### Takeaway
Mumble is server-centric all the way down. The client never sends voice to other clients: every packet goes to the server, which decrypts it, applies ACL/target logic, and re-encrypts it per recipient. The client's whole state model (users, channels, session IDs) comes from server messages. The "host-based" topology (one PC is the server) can be done without P2P changes by running Murmur's code on the host. NAT traversal, invites and host migration are missing, and maintainers have said they won't build them.

### Cited Findings
- `Mumble.proto` defines 27 TCP control message types: Version, UDPTunnel, Authenticate, Ping, Reject, ServerSync, ChannelRemove, ChannelState, UserRemove, UserState, BanList, TextMessage, PermissionDenied, ACL, QueryUsers, CryptSetup, ContextActionModify, ContextAction, UserList, VoiceTarget, PermissionQuery, CodecVersion, UserStats, RequestBlob, ServerConfig, SuggestConfig, PluginDataTransmission — [src/Mumble.proto](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/Mumble.proto)
- The client's voice send path ends in `sh->sendMessage(encodedPacket…)`, which goes to the ServerHandler (the server connection) — [src/mumble/AudioInput.cpp L1156](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble/AudioInput.cpp)
- The global `Global::get().sh` ServerHandler is referenced 236 times across 26 client `.cpp` files, and `ClientUser` (the server-assigned user model) appears in 33 client `.cpp` files — measured from [tree/src/mumble](https://github.com/mumble-voip/mumble/tree/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble)
- ServerHandler owns a QUdpSocket and an OCB2 `CryptState`. It decrypts incoming UDP and falls back to tunnelling voice in TCP (`TCPMessageType::UDPTunnel`) — [src/mumble/ServerHandler.cpp L238–346, L678](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble/ServerHandler.cpp)
- Server: `class Server : public QThread`. The control plane uses `SslServer : QTcpServer` with `QSslSocket`. The voice plane is a raw-socket loop (`recvfrom`/`recvmsg`, `poll`) running at `QThread::HighestPriority`. `Server::processMsg` routes audio, and `Server::sendMessage` re-encrypts each packet per user with `u.csCrypt->encrypt` — [src/murmur/Server.h](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/murmur/Server.h), [src/murmur/Server.cpp L757–865, L1096–1204](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/murmur/Server.cpp)
- TCP tunnel fallback: if UDP fails, the client "start[s] tunneling the voice communication through the TCP tunnel", and the server answers in kind — [docs/dev/network-protocol/voice_data.md](https://github.com/mumble-voip/mumble/blob/master/docs/dev/network-protocol/voice_data.md); also [mumble-protocol.readthedocs.io voice_data](https://mumble-protocol.readthedocs.io/en/latest/voice_data.html)
- Server deps: the server library links `Qt6::Sql` (SQLite/MySQL/PostgreSQL/ODBC driver plugins) and SOCI (new DB backend). Ice RPC is optional (`option(ice … ON)`), and Qt Widgets is used only for the Windows tray. There are no gRPC references in current CMake — [src/murmur/CMakeLists.txt](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/murmur/CMakeLists.txt), [src/database/CMakeLists.txt](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/database/CMakeLists.txt)
- 1.6 switches the server to a new database backend and schema, with automatic migration from 1.5 (1.6.870 RC, 2026-03-01) — [Mumble 1.6.870 (RC)](https://www.mumble.info/blog/mumble-1.6.870-rc/)
- The server is already a static library target, `mumble_server_lib`, linked into the `mumble-server` executable. That makes in-process linking technically possible — [src/murmur/CMakeLists.txt L93](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/murmur/CMakeLists.txt)
- Maintainer stance on P2P (issue #4159 "P2P Private Chats (No Servers)", closed 2020-05-15). Krzmbrzl, a core maintainer, wrote that "the consensus is that it's not suited for Mumble to go this route". In 2023 he added that the use case "does not justify the immense implementation work that would be required to make Mumble P2P compatible", and that anyone wanting it would have to contribute the code themselves — [issue #4159](https://github.com/mumble-voip/mumble/issues/4159)
- In issue #4049 ("Add UPnP client support to murmur", opened 2020-04-06, still open, labels feature-request/help wanted/server), Krzmbrzl said decentralisation means "dump the very core concept everything in Mumble is built upon" and would need "a complete rewrite". He also wrote that "Mumble just won't get decentralized (any time soon)", but that making server hosting easier (UPnP) is welcome — [issue #4049](https://github.com/mumble-voip/mumble/issues/4049)
- Precedent for a "host runs the server on their machine" product built on the Mumble protocol: Wahay (Centro de Autonomía Digital) uses Tor onion services between endpoints and the Mumble protocol for voice, with `tor` and `mumble` as runtime deps. It is GPL-3.0, last push 2025-05-05, Linux-tested only — [digitalautonomy/wahay](https://github.com/digitalautonomy/wahay), [GitHub API](https://api.github.com/repos/digitalautonomy/wahay)
- Server RAM (old data): the Mumble README once quoted ~40 MB virtual / ~4 MB resident for Murmur on a test server (c. 2009). uMurmur (a minimal C server) uses ~900 KB with 7 users on PolarSSL, ~4 MB with OpenSSL — [serverfault via kiwix](https://kiwix.lema.org/serverfault.com_en_all_2023-11/questions/11635/how-many-resources-does-a-mumble-server-need), [OpenHub uMurmur](https://openhub.net/p/umurmur)

### Inferences
- **Hub-and-spoke "host = server" fits Mumble well.** The host PC runs `mumble_server_lib`, either in-process or as a bundled child process with a default zero-config `.ini`, an SQLite DB in a temp dir, and Ice disabled. Other players connect as normal Mumble clients. That gives the "room host" model with upstream-compatible protocol and minimal code changes.
- **What breaks the model:**
  - NAT/CGNAT: Murmur listens on a TCP+UDP port and expects inbound connections, so a QUIC/relay/hole-punch layer must sit underneath or beside it.
  - Host migration: all user/channel/session-ID/crypt state is server-owned, so migration means every client reconnecting to a new server. Session IDs change, crypt keys renegotiate, and the user sees a reconnect (Mumble already has auto-reconnect, but not seamless handover).
  - Invite links: `mumble://` URLs exist, but there is no rendezvous or discovery.
- Making the client truly P2P (mesh, no server process) would mean replacing ServerHandler plus the ClientUser/Channel state machine that ~26–33 client files depend on. That is effectively the "complete rewrite" the maintainers describe.
- A cheap path to the CGNAT problem without touching Mumble's protocol: tunnel Mumble's TCP+UDP through a userspace overlay (iroh/QUIC, WireGuard-style, or a relay) using a local port-forward shim on both host and clients. Mumble's TLS+OCB layers are then redundant but harmless.

### Gaps
- No current (1.5/1.6) measured RSS figure for `mumble-server` was found. The ~4 MB resident figure is from c. 2009 and should be re-measured.
- No upstream issue or PR found for host migration, STUN/ICE or hole punching (GitHub title search for "NAT", "STUN", "integrated server" returned nothing). Issue #6406 ("Improving connecting to servers with dynamic IP addresses", Apr 2024) appeared in search results but was not read.

## 3. Audio pipeline reusability

### Takeaway
The audio stack is solid and battle-tested: Opus, the Speex jitter buffer, Speex AEC/preprocessor, RNNoise, and a WASAPI backend. It is written against Qt types and a global settings/state singleton (`Global::get()`), so it cannot be lifted out as a library without refactoring. The cleanly separable parts are thin (AudioPreprocessor, the Opus/jitter usage patterns), and the underlying C libraries (libopus, speexdsp, rnnoise) can be used directly from Rust anyway.

### Cited Findings
- Defaults in `Settings.h`: `iQuality = 40000` (40 kbit/s), `iFramesPerPacket = 2`, `iJitterBufferSize = 1`, `bAllowLowDelay = true`, `noiseCancelMode = NoiseCancelSpeex`, `echoOption = SPEEX_MIXED`, `iVoiceHold = 20` — [src/mumble/Settings.h L264–346](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble/Settings.h)
- Frame size: "iFrameSize = 48000 / 100 = 480 samples, allowing a consistent 10ms of audio data per frame". With 2 frames per packet the default is 20 ms per packet, and the Opus buffer size is `iFramesPerPacket * (SAMPLE_RATE/100)` — [src/mumble/AudioInput.h L222–223](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble/AudioInput.h), [AudioInput.cpp L219](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble/AudioInput.cpp)
- Opus encoder:
  - Mono (`opus_encoder_create(SAMPLE_RATE, 1, …)`).
  - Mode depends on bitrate: `RESTRICTED_LOWDELAY` if low-delay is allowed and bitrate ≥64 kbit/s, `OPUS_APPLICATION_AUDIO` at ≥32 kbit/s, otherwise `VOIP`.
  - CBR is forced (`OPUS_SET_VBR(0)`).
  - No `OPUS_SET_INBAND_FEC` or `PACKET_LOSS_PERC` calls were found in the client.

  Source: [src/mumble/AudioInput.cpp L237–248, L856](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble/AudioInput.cpp)
- The jitter buffer is SpeexDSP's `jitter_buffer_*` API. It is initialised with the frame size, and the margin is set to `iJitterBufferSize * iFrameSize`. It stores indices into Mumble's own buffer rather than audio — [src/mumble/AudioOutputSpeech.cpp L134–278](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble/AudioOutputSpeech.cpp)
- Echo cancellation and resampling use SpeexDSP (`speex_echo.h`, `speex_resampler.h`). RNNoise is optional (`rnnoise_create`, under the `USE_RNNOISE` build option) — [src/mumble/AudioInput.h](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble/AudioInput.h), [AudioInput.cpp L250](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble/AudioInput.cpp), [src/mumble/CMakeLists.txt](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble/CMakeLists.txt)
- CELT and Speex codec code is gone from the client (0 `.cpp` files reference CELT). Opus is the only codec path (`if (audioData.usedCodec != Opus)` → drop) — measured from [tree](https://github.com/mumble-voip/mumble/tree/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble); [ServerHandler.cpp L310](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble/ServerHandler.cpp)
- Coupling metrics (measured):
  - `AudioInput.cpp` has 74 `Global::get()` calls and 3 ServerHandler refs.
  - `AudioOutput.cpp` has 30 `Global::get()` calls.
  - `WASAPI.cpp` has 23 `Global::get()` calls.
  - `AudioOutputSpeech.cpp` has only 1 `Global::get()` call.
  - `AudioInput.h` includes `QObject`, `QThread` and `QElapsedTimer`, plus `Settings.h` and `MumbleProtocol.h`.
  - `AudioPreprocessor.h` includes only std headers.

  Source: [tree/src/mumble](https://github.com/mumble-voip/mumble/tree/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble)
- Audio backends present: WASAPI, ASIO (opt), PortAudio, JACK, PulseAudio, PipeWire, ALSA, OSS, CoreAudio — [src/mumble/CMakeLists.txt](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble/CMakeLists.txt)
- Positional audio: the UDP protobuf carries `repeated float positional_data`. `plugins/` holds ~15k lines of game-memory-reading plugins (amongus, arma2, bf1…bf4, cod*, cs/css, etc.) plus the plugin host (`HostWindows`, `ProcessWindows`) — [src/MumbleUDP.proto](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/MumbleUDP.proto), [plugins/](https://github.com/mumble-voip/mumble/tree/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/plugins)
- The developers once reported "around 40-50 ms" mouth-to-ear as their best repeatable result, with ALSA hw: or WASAPI exclusive mode, network included (2010-06-07; old data) — [Mumble blog "Oh no, We've made a buzzword"](https://www.mumble.info/blog/oh-no-weve-made-a-buzzword/)
- Opus algorithmic delay is roughly frame size + ~6.5 ms lookahead, i.e. 26.5 ms for 20 ms frames — [Opus (Wikipedia)](https://www.wikipedia.com/wiki/.opus)

### Inferences
- Mumble's defaults are tuned for bandwidth (40 kbit/s mono CBR, 20 ms packets) rather than "best quality". A new app aiming for best quality and lowest latency would pick different settings anyway:
  - 10 ms frames
  - 64–128 kbit/s
  - possibly stereo
  - in-band FEC on lossy paths

  These are small config changes in a fork. In Rust, they are just `opus` crate parameters.
- Reusable knowledge, not code: Mumble's choices (Speex jitter buffer with a small margin, SPEEX_MIXED echo cancellation, RNNoise toggle, WASAPI exclusive option) are a good reference design. The same C libraries (libopus, speexdsp, rnnoise / nnnoiseless in Rust) are usable from Rust via FFI or crates. Porting the C++ classes adds little.
- Extracting `AudioInput`/`AudioOutput` into a Qt-free library would mean replacing `Global::get()` settings access (100+ call sites in these files), the Qt threading, and the ServerHandler sink. Estimated at several weeks for an experienced C++/Qt developer (inference, not measured).

### Gaps
- No 2024–2026 measured mouth-to-ear latency for Mumble 1.5/1.6 was found. The 40–50 ms figure is from 2010.
- Did not verify whether newer Mumble includes a "ReNameNoise" fork (the repo uses xiph/rnnoise as a submodule, per `.gitmodules`).

## 4. Protocol details and upstream acceptance of NAT/P2P/invite features

### Takeaway
Control traffic is TLS over TCP carrying protobuf. Voice is UDP encrypted with OCB-AES128, using a protobuf UDP format since 1.5 and keeping the legacy format for older clients. There is a TCP tunnel fallback. Upstream welcomes "easier server hosting" ideas such as UPnP (open, help wanted since 2020) and web-redirect invite links (maintainers said "viable"). It has rejected P2P/decentralisation, and a 2026 AGENTS.md policy imposes strict review gates on AI-assisted contributions.

### Cited Findings
- Protocol docs live in-repo under `docs/dev/network-protocol/` (`overview.md`, `establishing_connection.md`, `protocol_stack_tcp.md`, `voice_data.md`) and are mirrored at mumble-protocol.readthedocs.io — [docs/dev/network-protocol](https://github.com/mumble-voip/mumble/tree/master/docs/dev/network-protocol), [readthedocs voice_data](https://mumble-protocol.readthedocs.io/en/latest/voice_data.html)
- The voice docs describe the 4-byte encryption header on UDP datagrams and say "the OCB-AES128 encryption" applies only on UDP (tunnelled packets rely on TLS). Client and server code use `crypto/CryptStateOCB2` — [voice_data.md](https://github.com/mumble-voip/mumble/blob/master/docs/dev/network-protocol/voice_data.md), [src/crypto](https://github.com/mumble-voip/mumble/tree/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/crypto)
- The UDP protobuf (`MumbleUDP.proto`, 85 lines) defines Audio/Ping messages including positional data — [src/MumbleUDP.proto](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/MumbleUDP.proto)
- `mumble://[<username>[:<password>]@]<host>[:<port>][/<channel>…]` URL handling already exists in the client — [src/mumble/main.cpp L345](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble/main.cpp)
- Issue #4847 "Static-invite links to direct new users to existing servers" (open since 2021-03-09). Kissaki proposed `https://invite.mumble.info/<mumble-url>` that tries the protocol handler and otherwise shows a download page, calling it "viable and useful". davidebeatrici replied "Definitely feasible." It is not implemented as of the issue state — [issue #4847](https://github.com/mumble-voip/mumble/issues/4847)
- Issue #4049 (UPnP in murmur) has been open with "help wanted" since 2020. A contributor (Avatat) offered to implement it "but not now", and the maintainer encouraged it — [issue #4049](https://github.com/mumble-voip/mumble/issues/4049)
- Issue #4159 (P2P) closed as not suited. The maintainer's view is that P2P mesh adds latency, and to "simply host the server on LAN" — [issue #4159](https://github.com/mumble-voip/mumble/issues/4159)
- `AGENTS.md` (in master, 2026): AI agents must not push, open PRs or file issues unless the human demonstrably understands the crucial parts, especially "network protocol handling", "threading and locking in the server", and "cryptography, authentication". It is a "hard gate" — [AGENTS.md](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/AGENTS.md)
- Third-party protocol implementations exist, e.g. the Rust `mumble-protocol` crate (voice.rs) — [docs.rs mumble-protocol](https://docs.rs/mumble-protocol/latest/src/mumble_protocol/voice.rs.html)

### Inferences
- Upstream might accept a UPnP/NAT-PMP port-mapping PR for the server, and maybe an invite-redirect web page. It will not accept relay/hole-punching, a QUIC transport, or host migration as core features. A Mumble-based product with those features would be a long-lived divergent fork.
- UPnP alone does not solve the Turkish CGNAT case. With CGNAT (common on Turkish mobile and some fixed ISPs) the router's "public" IP is itself private, so a relay or hole-punch layer is required regardless.
- Because a Rust Mumble-protocol crate exists, a from-scratch Rust app could even stay wire-compatible with Mumble if desired. That would be an optional bridge, not a requirement.

### Gaps
- Issue #6406 (dynamic IP addresses) and any 2025–2026 discussions about NAT were not read. GitHub Discussions are disabled on the repo (`has_discussions: false` per API), so the Matrix channel is where informal discussion happens. It was not searched.

## 5. Client RAM usage, startup time, UI weight

### Takeaway
No authoritative current measurement was found. A 2026 comparison article claims 15–30 MB for the client, which is plausible for a native Qt Widgets app but unverified. Qt6 Widgets is much lighter than Electron (Discord) but heavier than a Slint UI. The client UI is classic desktop Widgets (37 `.ui` forms, 4.3k-line MainWindow) and does not lend itself to a modern Discord-like look without major rework.

### Cited Findings
- "Mumble clients consume approximately 15–30 MB of RAM" (no methodology; 2026 comparison article) — [tech-insider.org discord vs teamspeak vs mumble 2026](https://tech-insider.org/discord-vs-teamspeak-vs-mumble-2026/)
- The client UI is Qt Widgets: 37 `.ui` Designer files, no QML; `MainWindow.cpp` alone is 4,358 lines — measured from [tree/src/mumble](https://github.com/mumble-voip/mumble/tree/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble)
- Client-only extras that add weight: overlay (DirectX/OpenGL injection via MinHook), the positional-audio plugin framework, the plugin installer/updater, TTS, the Poco-based networking for updates, crash reporting — [src/mumble/CMakeLists.txt](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble/CMakeLists.txt), [.gitmodules](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/.gitmodules)

### Inferences
- In practice a static Qt6 Widgets app usually lands in the tens of MB of RSS. Researcher's expectation (not verified): Mumble is likely 40–100 MB once audio devices and fonts load, so the 15–30 MB claim should be measured before being relied on.
- For the "low RAM" goal, Mumble and a Rust+Slint client are in the same order of magnitude. Discord (Electron) is the outlier. RAM is therefore not a strong argument either way between forking Mumble and a Rust rewrite.

### Gaps
- No measured RSS or startup time for Mumble 1.5.x on Windows 11 in any reliable source. Recommended: measure locally (Task Manager / `Get-Process mumble`) after install.

## 6. Licensing implications for a fork

### Takeaway
Mumble itself is BSD-3-Clause, the most permissive option. A fork can be open-sourced under any license as long as the copyright notice and the no-endorsement clause are kept, which means the fork must not use the "Mumble" name. The main constraint is Qt6 (LGPL-3.0). Mumble on Windows is built static, and static LGPL linking requires shipping object files or relinkable artifacts, which is fine if the fork itself is open source. Avoid GPL-2.0 Ice (server, optional) and MySQL if you want to keep the fork permissive.

### Cited Findings
- LICENSE is the BSD 3-clause text, "Copyright (C) The Mumble Developers". It includes the clause "Neither the name of The Mumble Developers nor the names of its contributors may be used to endorse or promote products derived…" — [LICENSE](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/LICENSE)
- Dependency licenses as declared in `dependencies.json`:
  - Qt6: LGPL-3.0-only
  - Opus, SpeexDSP, RNNoise, Protobuf, CLI11, PCRE, smallft, Tracy, QQBonjour: BSD-3-Clause
  - OpenSSL: Apache-2.0
  - Boost, Poco, Soci, utf8cpp: BSL-1.0
  - nlohmann_json, spdlog, fmt, Expat, flag-icons: MIT
  - SQLite3: public-domain "blessing"
  - MinHook, readerwriterqueue: BSD-2
  - Sndfile, ALSA, Avahi, speech-dispatcher: LGPL-2.1
  - MariaDB: LGPL-2.1+
  - **Ice: GPL-2.0-only**
  - **MySQL: GPL**
  - ZLib/XInputCheck: Zlib

  Source: [dependencies.json](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/dependencies.json)
- Derivative client licenses: Mumla (Android) is GPL-3.0, as were Plumble and Wahay — [GitHub API quite/mumla](https://api.github.com/repos/quite/mumla), [acomminos/Plumble](https://api.github.com/repos/acomminos/Plumble), [digitalautonomy/wahay](https://api.github.com/repos/digitalautonomy/wahay)

### Inferences
- An open-source fork would build with `ice=OFF` and without MySQL drivers. It would then be BSD-3 + LGPL-3 (Qt) + LGPL-2.1 (libsndfile), which is compatible with any OSI license for the fork.
- Rebranding is needed because of the endorsement clause, and for trademark reasons generally. The fork cannot be marketed as "Mumble".
- A Rust stack (opus/speexdsp/rnnoise C libs are BSD; iroh is MIT/Apache; Slint is GPL-3 / royalty-free / commercial) has its own license choice: Slint's royalty-free license or GPL-3 for open source. Both are fine for an OSS project.

### Gaps
- Not verified whether Mumble's official Windows release links Qt statically under LGPL with relinking provisions. Legal details of static LGPL on Windows are outside scope.

## 7. Existing forks/derivatives, release cadence, fork maintenance burden

### Takeaway
None of the notable derivatives are C++ client forks adding P2P. They are reimplementations: Mumla (Java/Android), mumble-web (JS, stale since 2023), Grumble (Go server, little activity), uMurmur (C server, active), and Wahay (Go, Tor + Mumble). Upstream is active but slow. 1.5 has had ~5 patch releases from 2024–2026, and 1.6 has been in RC since March 2026, with RC2 in Oct 2026 and no stable release by Dec 2026. Master has already moved to 1.7. A divergent fork would face frequent merge conflicts in exactly the files it would have to modify (ServerHandler, Messages, MainWindow, Server).

### Cited Findings
- GitHub releases:
  - v1.5.634 (2024-05-19), v1.5.735 (2024-12-08), v1.5.857 (2025-10-21)
  - v1.6.870 RC (2026-03-02), v1.5.901 (2026-05-22), v1.5.915 (2026-07-19), v1.5.939 (2026-10-11)
  - v1.6.0-alpha2, which is 1.6 RC2 under a new SemVer tag scheme (2026-10-25, prerelease)

  Source: [GitHub API releases](https://api.github.com/repos/mumble-voip/mumble/releases), [v1.6.0-alpha2 release notes](https://github.com/mumble-voip/mumble/releases/tag/v1.6.0-alpha2), [Mumble 1.6.1001 RC2 announcement](https://www.mumble.info/blog/mumble-1.6.1001-rc-2/)
- Master `CMakeLists.txt` already sets version `1.7.${BUILD_NUMBER}` — [CMakeLists.txt L21](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/CMakeLists.txt)
- Derivative activity as of 2026-12-01, per the GitHub API:
  - **quite/mumla** (Android, GPL-3): last push 2026-10-23, 133★, active.
  - **acomminos/Plumble**: archived, last push 2018.
  - **Johni0702/mumble-web**: last push 2023-05-23, 736★, stale.
  - **mumble-voip/grumble** (Go server): last push 2024-12-12.
  - **umurmur/umurmur** (C, BSD-3): last push 2026-11-26, active.
  - **digitalautonomy/wahay**: last push 2025-05-05.

  Sources: [mumla](https://api.github.com/repos/quite/mumla), [Plumble](https://api.github.com/repos/acomminos/Plumble), [mumble-web](https://api.github.com/repos/Johni0702/mumble-web), [grumble](https://api.github.com/repos/mumble-voip/grumble), [umurmur](https://api.github.com/repos/umurmur/umurmur), [wahay](https://api.github.com/repos/digitalautonomy/wahay)
- No maintained "Mumble with UPnP/P2P" fork was found. Searches for UPnP surfaced only issue #4049 — [issue #4049](https://github.com/mumble-voip/mumble/issues/4049)

### Inferences
- Maintenance burden: the files a P2P/host-migration fork must change are the most-churned core files: ServerHandler, client Messages, MainWindow, server Server/Messages, and the 1.6 DB layer rewrite. Tracking upstream would cost recurring merge effort every release, so in practice most forks freeze on one version and diverge.
- uMurmur (small C server, BSD-3, ~embedded-class RAM) is an interesting alternative "host engine" for the hub model. It is smaller and easier to embed than Murmur (no Qt), but it is also Mumble-protocol-only, with no NAT traversal.

### Gaps
- No LOC or feature parity data for uMurmur versus Murmur (ACLs, protobuf UDP support in uMurmur not verified).
- Mumla's protocol version support (1.5 protobuf UDP) not verified.

## 8. Concrete reuse / modify / replace list and effort estimate

### Takeaway
There are three realistic options:
- **(A) Thin wrapper.** Keep Mumble unmodified: auto-launch `mumble-server` on the host, and tunnel Mumble's TCP/UDP through an iroh/relay overlay plus an invite-link layer. This is the fastest to an MVP (weeks).
- **(B) Deep fork.** Embed the server in the client, add NAT traversal, invites and host migration inside Mumble's C++/Qt code. This means many months of work and a permanently divergent fork.
- **(C) From scratch** in Rust with the same C audio libraries.

For the stated goals (P2P host model, CGNAT, migration, low latency, modern UI), (B) is the worst trade. (A) is a good prototype or interim path, and (C) is the better long-term base, with Mumble as reference design and possibly wire-compatible.

### Cited Findings (basis for the lists below)
- Server-owned state and per-recipient re-encryption — [Server.cpp](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/murmur/Server.cpp)
- Client dependence on ServerHandler (236 refs / 26 files) — [tree/src/mumble](https://github.com/mumble-voip/mumble/tree/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble)
- Server as `mumble_server_lib` static library — [src/murmur/CMakeLists.txt](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/murmur/CMakeLists.txt)
- Maintainers reject P2P and say decentralisation means a "complete rewrite" — [issue #4049](https://github.com/mumble-voip/mumble/issues/4049), [issue #4159](https://github.com/mumble-voip/mumble/issues/4159)
- `mumble://` URL support already present — [main.cpp](https://github.com/mumble-voip/mumble/blob/0d30a6da86c4b2ffd42db13bba62abbed0618ff6/src/mumble/main.cpp)

### Inferences

**Reuse as-is (if forking or wrapping):**
- The audio engine as a whole: WASAPI backend, Speex jitter buffer usage, Speex AEC/preprocess, RNNoise, Opus encode/decode, VAD/PTT, global shortcuts, AudioWizard. These are mature, game-tested and Windows-tuned.
- Protocol and serialization (`Mumble.proto`, `MumbleUDP.proto`, `MumbleProtocol.cpp`), CryptStateOCB2, the TCP-tunnel fallback.
- The server (`mumble_server_lib`) as the in-room hub on the host PC, with SQLite, `ice=OFF`, no tray.
- Positional audio plugins (a niche gaming feature, already there).

**Modify:**
- Default audio settings for quality/latency: 10 ms frames (`iFramesPerPacket=1`), higher bitrate (64–128k), possibly stereo and Opus FEC (small).
- The client's "Connect" flow → "Create room / Join via invite link" UX, plus auto-spawning the local server (medium; MainWindow/ConnectDialog are Widgets-heavy).
- Server: zero-config defaults, ephemeral DB, UPnP/NAT-PMP mapping (an upstream-friendly piece, matching issue #4049).
- Reconnect logic: auto-reconnect to the *new* host after migration (medium).

**Replace / add new:**
- Transport under ServerHandler/Server: QUIC (iroh) or relay with hole punching, so the host is reachable behind CGNAT. Either swap the QSslSocket/QUdpSocket layer (deep, hard in C++ since iroh is Rust, needing FFI) or proxy local ports through a sidecar (easy).
- Rendezvous/invite service: a link that resolves to the host's iroh NodeId/relay (new code).
- Host election and migration: state snapshot (channels, users) replicated to clients, election rule, new server spun up on the elected peer, clients reconnect. Entirely new and conflicting with Mumble's server-authoritative model (large).
- UI modernization if a Discord-like UX is desired: the Qt Widgets client would need a substantial redesign (large).

**Effort estimates (researcher's inference for 1–2 experienced developers; not sourced):**
- **(A) Wrapper/sidecar.** Unmodified Mumble client+server, plus a small Rust sidecar (iroh tunnel + invite links + host launcher). About 3–6 weeks to MVP. Host migration is "reconnect to new host" with a visible blip. The user installs Mumble plus the sidecar. Quality and latency equal Mumble's, plus overlay overhead (QUIC relay adds RTT when direct fails).
- **(B) Deep C++ fork** (embed server, native NAT traversal, invites, migration, UX rework). About 4–9+ months. Ongoing merge burden against a 1.6/1.7 upstream in exactly the touched files. Windows build environment of 30–60 GB. Rust networking (iroh) would need C FFI bridging into Qt.
- **(C) From scratch Rust** (iroh + opus/speexdsp/rnnoise crates + Slint). About 3–6 months to a comparable MVP. The jitter buffer, AEC and device handling must be rebuilt or bound, which is the main risk area where Mumble's maturity is hard to match. On the other hand, the P2P/host-migration architecture is native rather than retrofitted.

### Gaps
- Effort figures are expert estimates, not derived from any source. No comparable project post-mortem was found.
- Whether iroh's direct-connection success rate behind Turkish CGNAT is high enough (versus relay) is outside this note's scope.
