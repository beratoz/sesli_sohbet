# C/C++ to Rust tools for reusing Mumble (C++/Qt) code: what "rust-anything", "RAE" and the established tools can and cannot do

Research date: 2026-12-01. All "as of" dates refer to when the source was read or published.

## 1. What is erkamyaman/rust-anything, and is it fit for a large Qt C++ codebase like Mumble?

### Takeaway
rust-anything ("Rust Anything") is real and very popular. As of 2026-12-01 it had about 12.3k stars and 911 commits, but the repo was created only on 2026-11-16, two weeks earlier. It is **not a source-to-source translator**. It is a harness for LLM coding agents that records the original program's behavior and gates the agent's Rust port against those recordings. **C++ is not supported at the unit level**: there is an open backlog issue, and Qt is not mentioned. It cannot port Mumble's C++/Qt code today. Its "whole app" mode is designed for CLIs and HTTP servers, not GUI or real-time audio apps.

### Cited Findings
- Repo metadata (GitHub API, read 2026-12-01): created 2026-11-16T12:10:36Z, last push 2026-12-01; 12,330 stars, 1,021 forks; main language Rust; license Apache-2.0 / MIT dual; homepage rustanything.ai; topics include claude-code, codex, mcp, ffi, pyo3, napi, porting, migration. — [GitHub API](https://api.github.com/repos/erkamyaman/rust-anything)
- GitHub description: it rewrites your app in Rust piece by piece, checked against the original at every step, and works with TypeScript, JavaScript, Python, Go, Ruby, Java, C, PHP, C#, Kotlin and PowerShell. **C++ is not in the list.** — [GitHub repo](https://github.com/erkamyaman/rust-anything)
- About 911 commits, 26 open issues and 12 open PRs (repo page). The README badges say it was the #1 Rust repository of the day and of the week on Trendshift. Author: Erkam Yaman. The README says "Made in Türkiye", lists sponsors including CodeRabbit, and offers paid Rust-migration consulting. — [README](https://github.com/erkamyaman/rust-anything)
- How it works: `record` runs the original on generated or given inputs and saves what each call returns, throws and prints. A port is "done when `gate` passes", meaning every recorded case matches and fmt, clippy, `cargo test`, the `unsafe` check, the stub check and a check against pasted answers all pass. `go` profiles the app, bridges the hottest function, records it, hands the port to your coding agent (Claude Code, Codex, Cursor, Gemini CLI, OpenCode, or any MCP client), then diffs and gates the result. **The LLM agent writes the Rust.** The tool supplies scaffolding, FFI bridges and behavioral equivalence checks. — [README](https://github.com/erkamyaman/rust-anything)
- `go` needs `profile`, so it runs only for TS/JS, Python, Go, Ruby and Java. For the other languages, including C, it stops after `gate` and `bench`. — [README](https://github.com/erkamyaman/rust-anything)
- Language status table: C is "Verified", checked on ffmpeg's libavutil and glibc. Kotlin, PowerShell and Swift are only "Tested" on fixtures. — [README](https://github.com/erkamyaman/rust-anything); [docs/STATUS.md](https://github.com/erkamyaman/rust-anything/blob/HEAD/docs/STATUS.md)
- C evidence: libavutil n7.1 (2026-11-20) covered 10 units. Six used libavutil's own signatures and four went through one-shot wrappers over context APIs, with 226,447 of 226,447 cases matching. glibc behind a facade (2026-11-16) matched 1,859 of 1,859 cases after one undefined-behavior case was dropped. — [docs/STATUS.md](https://github.com/erkamyaman/rust-anything/blob/HEAD/docs/STATUS.md)
- The unit of porting for C is one `.c` file. The bridge is `extern "C"` functions with the original names plus a header. Recording compiles the original into a shared library and calls it through ctypes, one fork per case. — [docs/languages.md](https://github.com/erkamyaman/rust-anything/blob/HEAD/docs/languages.md)
- The FAQ says requests for unsupported languages such as C++, Dart, CUDA or Assembly are tracked in issues. — [docs/faq.md](https://github.com/erkamyaman/rust-anything/blob/HEAD/docs/faq.md)
- Issue #704, "C++ support: analyze, bridge and record C++ units", was opened 2026-11-26 and is open in the backlog with no assignee or milestone. Its plan: use the `cxx` crate for classes, `std::string` and `std::vector`, and `extern "C"` for free functions, with CMake build integration first. Templates, overloads and multiple inheritance "may be refused at first". The issue also states that the C adapter only handles `.c` and `.h` files today, so C++ files are not detected. Qt is not mentioned. — [Issue #704](https://github.com/erkamyaman/rust-anything/issues/704)
- The same issue notes that whole C++ programs can already be rewritten with `app record` and `app replay`, which compare running programs regardless of language. — [Issue #704](https://github.com/erkamyaman/rust-anything/issues/704)
- Whole-app mode records a CLI (exit code, stdout, stderr, files written) or, with `--http`, a server's answers to every request. It then replaces units one at a time behind a Rust "front door". — [README](https://github.com/erkamyaman/rust-anything)
- `gate` fails a port that has more than 3x the original's line count (plus 50 lines). — [docs/faq.md](https://github.com/erkamyaman/rust-anything/blob/HEAD/docs/faq.md)
- Safety warning: recording runs the original's real code, so users should work on a copy. On Linux the sandbox path "has not been run yet". — [README](https://github.com/erkamyaman/rust-anything)
- The README warns that there is "no Rust Anything coin or token". — [README](https://github.com/erkamyaman/rust-anything)

### Inferences
- For Mumble, rust-anything cannot bridge or record C++ classes, QObjects, signals/slots or templates today. Its whole-app record/replay compares CLI output or HTTP responses. A Qt GUI voice client with real-time audio devices, UDP and TLS does not fit that model. Murmur, Mumble's server, is closer, but it speaks a custom TLS+protobuf protocol over TCP/UDP rather than HTTP, so `--http` replay would not apply.
- The idea worth borrowing is the methodology: record the original's outputs, then diff the Rust port against them. That could be applied by hand to small pure-math pieces of Mumble, such as the OCB2 crypto, jitter-buffer logic or resampling. You would export those pieces behind a C ABI shim, or simply write golden-file tests.
- Maturity: the project is two weeks old with very fast star growth. Its own docs mark many paths as tested but unverified, and it is under heavy daily churn (many commits per day). Treat it as promising but immature, and certainly not proven on C++.
- Since the porting itself is done by an LLM agent, output quality depends on the model, and the cost is LLM tokens. The tool's value is the equivalence checking.

### Gaps
- No independent third-party evaluation or user reports of rust-anything were found. It is too new.
- I could not see how much of the star count reflects actual use.

## 2. What is "RAE" in the context of Rust or C/C++ to Rust translation?

### Takeaway
**No tool, crate, paper or project named "RAE" for C/C++ to Rust translation could be identified with confidence.** Searches across the web, arXiv and the rust-anything docs (README, FAQ, languages, STATUS, pitfalls) found no "RAE". The most plausible explanation is that "RAE" is a mis-remembered or abbreviated reference to Rust Anything itself (sometimes "RA"; its site is rustanything.ai), but this is speculation. The closest real C++-specific candidates are listed below.

### Cited Findings
- A web search for "RAE Rust C++ translation tool" returned no tool named RAE. The closest matches were Cpp2Rust (C++ to safe Rust, PLDI 2026) and rusty-cpp (which goes the other direction, Rust to C++). — [Cpp2Rust GitHub](https://github.com/Cpp2Rust/cpp2rust); [rusty-cpp](https://github.com/shuaimu/rusty-cpp)
- An arXiv search for "RAE" plus C-to-Rust plus LLM found no paper with that name or acronym. Related systems found instead: SafeTrans, IRENE, PR², LAC2R, TRAVEL, SmartC2Rust. — [SafeTrans arXiv:2505.10708](https://arxiv.org/abs/2505.10708); [IRENE arXiv:2508.06926](https://arxiv.org/pdf/2508.06926); [PR² arXiv:2505.04852](https://arxiv.org/html/2505.04852); [LAC2R arXiv:2505.15858](https://arxiv.org/html/2505.15858v2); [TRAVEL arXiv:2607.19966](https://arxiv.org/html/2607.19966); [SmartC2Rust arXiv:2409.10506](https://arxiv.org/pdf/2409.10506)
- The string "RAE" does not appear in the rust-anything README or docs I fetched. — [README](https://github.com/erkamyaman/rust-anything); [docs/faq.md](https://github.com/erkamyaman/rust-anything/blob/HEAD/docs/faq.md)
- Closest real C++ to Rust candidate: **Cpp2Rust**, a clang-AST-based, syntax-driven translator to "fully safe Rust" using a `libcc2rs` runtime with a checked `Ptr<T>`. It has about 328 stars and is MIT-licensed. It supports a subset of C++: functions, lambdas, enums, loops, pointer arithmetic, abstract classes, inheritance, virtual calls and several STL types. It was evaluated on WOFF2 (2% slowdown) and Brunsli (6x slowdown, attributed to pointer arithmetic). It requires clang 23. — [Cpp2Rust repo](https://github.com/Cpp2Rust/cpp2rust); [PLDI 2026 paper page](https://pldi26.sigplan.org/details/pldi-2026-papers/23/Cpp2Rust-Automatic-Translation-of-C-to-Safe-Rust); [paper PDF](https://web.ist.utl.pt/nuno.lopes/pubs/cpp2rust-pldi26.pdf)
- Another C/C++ candidate is Cp2SRust ("A Transpiler for C/C++ to Safer Rust", ISEC 2026). Only the title was seen. — [ISEC 2026](https://conf.researchr.org/details/isec-2026/isec-2026-research-papers/5/Cp2SRust-A-Transpiler-for-C-C-to-Safer-Rust); earlier work: [arXiv:2401.08264](https://arxiv.org/pdf/2401.08264)

### Inferences
- The final report should ask the user where they saw "RAE" (a link, video or post). If they meant Rust Anything, section 1 applies.
- Cpp2Rust is the nearest thing to an automatic C++ to safe Rust translator. It is a research tool. Its output relies on runtime reference counting and checks, so it is safe but not idiomatic, and it can be slow (6x on pointer-heavy code). Qt support is not mentioned, and Qt's moc, macros and meta-object system are far outside its stated subset.

### Gaps
- I could not confirm what the user meant by "RAE".
- I could not read the full Cpp2Rust paper PDF (binary extraction failed), so its detailed unsupported-feature list was not obtained.

## 3. Established tools: what handles C++ (templates, Qt signals/slots, QObject) versus C only?

### Takeaway
Fully automatic translators are essentially **C-only** (c2rust, the DARPA TRACTOR research, most LLM papers). They produce unsafe or not-always-correct Rust. C++ to Rust translation exists only as research (Cpp2Rust). For C++, the practical tools are **interop/FFI generators**: cxx (hand-written bridge), autocxx (archived by Google in Sep 2026, a fork exists), Crubit (Google, no releases, Rust-to-C++ calls Bazel-only), bindgen (C headers), cbindgen (Rust to C header), and for Qt, **CXX-Qt** (KDAB) and **Qt Bridge for Rust** (The Qt Company, 0.3 beta). The Qt tools let you write new QObjects in Rust. They do not convert existing Qt C++.

### Cited Findings
- **c2rust**: transpiles C99 to compilable but entirely unsafe Rust. No C++ support was found in 2025–2026 sources. The Cpp2Rust paper calls C2Rust "the leading tool for translating C code into Rust", and papers note its extensive use of unsafe. — [Cpp2Rust paper](https://web.ist.utl.pt/nuno.lopes/pubs/cpp2rust-pldi26.pdf); [EvoC2Rust arXiv:2508.04295](https://arxiv.org/abs/2508.04295); [secondary summary](https://www.softwareseni.com/ai-assisted-code-translation-from-c-to-rust-how-it-works-and-when-it-will-be-available/)
- Research tools layer LLMs on top of c2rust output to reduce unsafe, for example PR², which rewrites raw pointers after c2rust, and C2SaferRust. — [PR² arXiv:2505.04852](https://arxiv.org/html/2505.04852); [arXiv:2501.14257](https://arxiv.org/abs/2501.14257)
- **DARPA TRACTOR** (Translating All C To Rust) launched in July 2024 to substantially automate translating legacy **C** to Rust. MIT Lincoln Laboratory is the independent evaluator and releases benchmarks every six months. In July 2025 a $5M award went to ForCLift (UW–Madison, UC Berkeley, Edinburgh, UIUC), which uses "verified lifting" (formal methods plus LLMs). No 2026 results report was found. The program is C-only. — [DARPA announcement](https://www.darpa.mil/news-events/2024-07-31a); [MIT LL TRACTOR benchmarks](https://www.ll.mit.edu/r-d/projects/translating-all-c-rust-tractor-benchmarks); [UW–Madison news](https://www.cs.wisc.edu/2025/07/15/translating-legacy-code-for-a-safer-future)
- **Reliability of LLM C-to-Rust translators** (arXiv:2611.23839, Nov 2026): the author surveyed 34 LLM-based C-to-Rust translators and found that only one had tested its own correctness check. Re-testing the 11 that released runnable C and Rust, he found defects in all 11 (160 defects, 93 of them errors on ordinary inputs). Their own checks had accepted 86 defective translations. — [arXiv:2611.23839](https://arxiv.org/abs/2611.23839)
- SafeTrans: iterative repair raised GPT-4o's C-to-Rust success rate from 54% to 80%, on small programs. SmartC2Rust notes compile errors remain a major obstacle for C programs over about 100 lines. — [SafeTrans](https://arxiv.org/abs/2505.10708); [SmartC2Rust](https://arxiv.org/pdf/2409.10506)
- **Cpp2Rust** (PLDI 2026) is the only C++ to safe Rust automatic translator found. Its supported subset and performance are covered in section 2. — [PLDI page](https://pldi26.sigplan.org/details/pldi-2026-papers/23/Cpp2Rust-Automatic-Translation-of-C-to-Safe-Rust)
- **autocxx** generates Rust/C++ interop from existing C++ headers. Google no longer maintains it. The repo was archived on 2026-09-21 and points to the fork Choochmeque/autocxx, and it recommends cxx or Crubit for new users. — [google/autocxx](https://github.com/google/autocxx)
- **Crubit** (Google) is a bidirectional C++/Rust bindings generator with no IDL. It has no binary releases ("pin a commit"). Rust calling C++ works only with Bazel ("Not yet" for CMake or Cargo), while C++ calling Rust works via Bazel, CMake or a cargo subcommand. It needs `rustc-dev` (nightly or the latest two stable releases). — [google/crubit](https://github.com/google/crubit)
- Rust Foundation interop initiative: even optimistically, standard C++/Rust interop features could not reach production before about 2029 because of C++'s 3-year release cycle. — [Rust Foundation](https://rustfoundation.org/media/rust-foundation-interop-initiative-update-from-research-to-implementation/)
- **CXX-Qt** (KDAB) is a superset of CXX with attributes for Qt signals/slots and the property system. You define QObjects in Rust (`#[qobject]`, `#[qsignal]`) and can connect to signals from Rust (added in 0.6). Version 0.8 focused on build-system stabilization. — [CXX-Qt GitHub](https://github.com/kdab/cxx-qt); [CXX-Qt book](https://kdab.github.io/cxx-qt/book/getting-started/1-qobjects-in-rust.html); [releases](https://github.com/KDAB/cxx-qt/releases); [CXX-Qt 0.6](https://www.kdab.com/cxx-qt-0-6/)
- **Qt Bridge for Rust** (The Qt Company), 0.3 Beta (post dated 2026-09-23, updated 2026-11-24): `#[qobject]` types, signals, slots, `invoke_method`, QML integration, minimum Rust 1.88. Qt Widgets are not mentioned. From 0.3 it shares CXX-Qt's basic types. It is still beta, "not yet a Technology Preview". — [Qt blog](https://www.qt.io/blog/qt-bridge-for-rust-0.3-cxx-qt-compatibility-and-soundness)

### Inferences
- Summary table for the report:
  - **C only, automatic:** c2rust (unsafe output), TRACTOR research, LLM papers (SafeTrans etc.), rust-anything's C mode (LLM agent plus a behavior gate).
  - **C++, automatic (research):** Cpp2Rust (a subset: classes, inheritance, virtual calls, some STL; no stated Qt support).
  - **C++ interop, not translation:** cxx (manual bridge, mature), autocxx (archived; fork exists), Crubit (pre-release; Rust-to-C++ only under Bazel), bindgen (C/limited C++ headers to Rust).
  - **Rust to C:** cbindgen.
  - **Qt:** CXX-Qt, Qt Bridge for Rust (beta), and qmetaobject-rs. These are for writing new Qt code in Rust and keeping a Qt/QML UI. **None of them translates existing QObject/moc-based C++.**
- Mumble's Qt-heavy client code (signals/slots, QSslSocket, QUdpSocket, Widgets UI) has no automatic conversion path at all.

### Gaps
- I could not verify c2rust's exact latest release version or date for 2025–2026 from primary sources.
- No primary source was fetched for cxx, bindgen or cbindgen pages. Their roles above are standard, widely documented functions.

## 4. Real-world C/C++ to Rust migrations: automatic translation vs incremental FFI rewrite vs clean rewrite

### Takeaway
Successful large migrations used **incremental, human-written ports behind FFI** (fish shell via autocxx) or **transpile-then-heavily-refactor** (rav1d via c2rust). Both took far longer than estimated: fish took about 14 months with about 7 core people for 57k lines of C++, and rav1d took more than 20 person-months, about 3x its estimate, for 50k lines of C. rav1d still ended up about 5–6% slower than C. Nobody shipped raw auto-translated output as the end product. Google's Android data favors **writing new code in Rust** rather than rewriting old code.

### Cited Findings
- **fish shell**: the "Rewrite it in Rust" PR was opened 2023-01-28 and merged 2023-02-19. The last C++ was removed in Jan 2024 and the 4.0 beta shipped 2024-12-17. The original estimate was "half a year", but the main milestone took about 14 months. About 57k lines of C++ became about 75k lines of Rust. It was a "Ship of Theseus" incremental port, one component at a time, keeping C++ structure and using **autocxx** for bindings. Self-contained builtins went first, and big subsystems such as the reader (about 13k lines of Rust) came later. About 2,604 commits from 200+ authors, but most of the work was done by 7 people. — [fish blog "rustport"](https://fishshell.com/blog/rustport/)
- fish problems: autocxx failed on some C++ constructs, forcing `unique_ptr` wrapping and extra copies that temporarily hurt performance. They had to fork autocxx for wchar support, generated code made rust-analyzer slow, unwrap/assert translations caused crashes, and Cygwin support was dropped. Outcome: performance usually slightly better, memory about 8M vs 7M at rest but lower peaks. The fish blog does not mention using c2rust or any automatic translator. — [fish blog](https://fishshell.com/blog/rustport/)
- fish 4.0 final was released around 2025-02-28. — [LWN](https://lwn.net/Articles/1012269)
- **rav1d** (port of the dav1d AV1 decoder): about 50k lines of C plus 250k lines of assembly (kept as-is). Transpiled with c2rust into unsafe Rust, then manually refactored into safe Rust. Three developers. The estimate was about 7 person-months and the actual effort was more than 20. The hard parts were implicit data sharing between threads (they added Mutex, RwLock and a custom `DisjointMut`), self-referential pointers turned into indices, and unions. The authors found the transpile-first approach worthwhile because they could test continuously against dav1d's suite. They also judged Rust's thread-safety model "overly strict" for this code, and said a from-scratch design would share data more cleanly. — [memorysafety.org (2024-09-09)](https://memorysafety.org/blog/porting-c-to-rust-for-av1)
- rav1d performance: about 5% slower than dav1d (varies by platform). ISRG/Prossimo offered a $20,000 bounty in May 2025 to close the gap. — [rav1d bounty](https://www.memorysafety.org/blog/rav1d-perf-bounty/); [independent analysis](https://ohadravid.github.io/posts/2025-05-rav1d-faster)
- **Android** (Google, 2025-11-13): memory-safety bugs fell below 20% of all vulnerabilities for the first time in 2025. Google reports about 1000x lower memory-safety vulnerability density in Rust than in Android's C/C++, about 20% fewer revisions, and about 4x lower rollback rate for medium and large Rust changes. Android's strategy focuses on writing new code in Rust. — [Google blog](https://blog.google/security/rust-in-android-move-fast-fix-things/)

### Inferences
- Rule of thumb from these cases: at least 1 person-month per about 2–4k lines of C/C++ for a careful port by experienced people. fish works out to roughly 57k lines over about 7 people × 14 months, or about 0.6k lines per person-month. rav1d works out to about 2.5k lines per person-month, but with automated transpile and no assembly rewrite. Both teams were expert. A solo developer porting Mumble's client (Qt-heavy) would face a multi-year job, and much of the Qt-specific work would have to be redesigned rather than translated anyway.
- The rav1d authors' own comment that a fresh design would be cleaner than a ported one supports "reuse the design and protocol, write fresh Rust" for a new P2P app whose architecture differs from Mumble's client-server model.

### Gaps
- Firefox "oxidation" and librsvg/sudo-rs details were not fetched in this session. sudo-rs and librsvg are commonly cited as clean rewrites and incremental ports respectively, but no source was retrieved here.
- No source gave an exact current status for the rav1d bounty outcome.

## 5. Mumble specifically: what is portable or wrappable versus Qt-bound?

### Takeaway
Mumble's valuable, reusable assets are mostly **not C++ logic that needs translating**. Its **protocol definitions** (`Mumble.proto`, `MumbleUDP.proto`) can be compiled directly with prost. Its **DSP dependencies** are C libraries that already have Rust crates or bindings: Opus, RNNoise via the pure-Rust `nnnoiseless`, and SpeexDSP via `speexdsp-rs`/`speexdsp-sys`. The C++ that is actually Mumble's own is either Qt-bound (ServerHandler on QSslSocket/QUdpSocket, all UI) or small glue that is easier to rewrite than to translate (the AudioInput pipeline, jitter handling in AudioOutputSpeech, OCB2 crypto).

### Cited Findings (line counts measured from raw files on mumble-voip/mumble master, 2026-12-01)
- `src/Mumble.proto` is 639 lines and `src/MumbleUDP.proto` is 85 lines. These are language-neutral protobuf schemas that can be used directly with prost or protobuf in Rust. — [Mumble.proto](https://raw.githubusercontent.com/mumble-voip/mumble/master/src/Mumble.proto); [MumbleUDP.proto](https://raw.githubusercontent.com/mumble-voip/mumble/master/src/MumbleUDP.proto)
- `src/mumble/AudioOutputSpeech.cpp` is 490 lines. Its jitter buffer is **SpeexDSP's** (`jitter_buffer_init(...)` at line 134), so the jitter logic is a C library, not Mumble C++. — [AudioOutputSpeech.cpp](https://raw.githubusercontent.com/mumble-voip/mumble/master/src/mumble/AudioOutputSpeech.cpp)
- `src/mumble/AudioInput.cpp` is 1,256 lines. It wraps libopus (`opus_encoder_create` with RESTRICTED_LOWDELAY, AUDIO or VOIP), RNNoise (`rnnoise_create`, under `USE_RNNOISE`) and Speex echo cancellation (`speex_echo_state_*`). — [AudioInput.cpp](https://raw.githubusercontent.com/mumble-voip/mumble/master/src/mumble/AudioInput.cpp)
- `src/mumble/ServerHandler.cpp` is 1,253 lines and is Qt-networking-bound: `QSslSocket` for the TCP/TLS control channel, `QUdpSocket` for voice, and `QObject::connect` signal/slot wiring. — [ServerHandler.cpp](https://raw.githubusercontent.com/mumble-voip/mumble/master/src/mumble/ServerHandler.cpp)
- `src/crypto/CryptStateOCB2.cpp` is 422 lines. It is the OCB2-AES128 voice-packet crypto, a self-contained algorithm. — [CryptStateOCB2.cpp](https://raw.githubusercontent.com/mumble-voip/mumble/master/src/crypto/CryptStateOCB2.cpp)
- The `src/mumble/` directory listing shows about 98+ entries, including Audio*.cpp/.h, AudioConfigDialog, AudioWizard (.ui), the ALSA/ASIO/CoreAudio backends, EchoCancelOption and AudioPreprocessor, plus many Qt `.ui` dialogs. — [src/mumble tree](https://github.com/mumble-voip/mumble/tree/master/src/mumble)
- Existing Rust Mumble work: `mumble-protocol` (0.4.1, last release around Jan 2021, MIT/Apache) implements the protocol for clients and servers. `mumd`/`mum-cli` is a Rust Mumble client daemon built on it. `mumcord-protocol` is newer, with trust-on-first-use certificate pinning. — [mumble-protocol docs.rs](https://docs.rs/mumble-protocol); [lib.rs mumble-protocol](https://lib.rs/crates/mumble-protocol); [mumd](https://lib.rs/crates/mumd); [mumcord-protocol](https://docs.rs/mumcord-protocol)
- `nnnoiseless`: a pure-Rust port of RNNoise, BSD-3-Clause. It is mostly safe Rust, faster than the C version, and needs no libclang. The older `rnnoise-c` crate is deprecated in its favor. — [nnnoiseless docs.rs](https://docs.rs/crate/nnnoiseless); [GitHub](https://github.com/jneem/nnnoiseless)
- `speexdsp-rs` (rust-av, MIT): "a simple safe abstraction based on speexdsp", with a pure-Rust default and C bindings (`speexdsp-sys`) behind the `sys` feature. Visible modules are the resampler and FFT. Jitter, echo and preprocessor modules are not clearly listed, and a pure-Rust cleanup is still a TODO. It is small (26 stars). — [speexdsp-rs](https://github.com/rust-av/speexdsp-rs)
- Mumble is BSD-3-licensed (stated in the assignment context). Its permissive license allows reuse of design or code in a new project with attribution.

### Inferences
- **Reuse directly, with no translation needed:** the `.proto` files (via prost), the Opus codec (Rust `opus`/`audiopus` crates; crate names are from general knowledge and were not verified in this session), RNNoise (nnnoiseless), the Speex jitter buffer, echo canceller and resampler (speexdsp-sys bindings, or alternatives such as the webrtc-audio-processing crate, which was not verified in this session).
- **Small, self-contained, quick to rewrite or port by hand, possibly LLM-assisted with golden tests:** OCB2 crypto (422 lines; but for a new P2P app, modern AEAD such as ChaCha20-Poly1305 or AES-GCM from RustCrypto, or a Noise/QUIC/DTLS layer, is the better choice, since OCB2 has published weaknesses — not verified in this session), the AudioInput pipeline ordering (VAD, preprocess, denoise, encode) and the AudioOutputSpeech mixing and jitter-handling logic.
- **Qt-bound, not worth converting:** ServerHandler (QSslSocket/QUdpSocket), all Widgets UI (`.ui` dialogs, AudioWizard, config dialogs), and the platform audio backends (ALSA/ASIO/CoreAudio/WASAPI), which the Rust `cpal` crate covers (not verified in this session). Murmur's server architecture is client-server and does not match a P2P design anyway.
- FFI-wrapping selected Mumble C++ modules is technically possible with cxx, but those modules are entangled with Qt types (QString, QObject, settings singletons). Wrapping would drag Qt into the build, which hurts the low-RAM goal. The underlying C libraries they call are cleaner to bind directly.

### Gaps
- Total Mumble LOC was not measured, because the GitHub API rate limit blocked the tree listing.
- I did not verify the current maintenance state of the `opus`/`audiopus`, `webrtc-audio-processing` and `cpal` crates in this session.
- I did not verify whether Mumble still uses OCB2 by default or has moved to another cipher in recent versions.

## 6. Bottom line: translate Mumble, reuse design/protocol plus Rust crates, or FFI-wrap selected modules?

### Takeaway
"Translate Mumble to Rust" is **not sensible**. No tool, including rust-anything, Cpp2Rust and c2rust, can convert Qt/QObject C++ today, and the case studies show even expert-led ports take 3x their estimates. The most practical path is **to reuse Mumble's design and protocol knowledge plus existing Rust crates**: prost on Mumble's `.proto` files if Mumble compatibility is wanted; Opus, nnnoiseless and speexdsp bindings for DSP; a new P2P transport. Hand-port only small algorithmic pieces, with golden-output tests in the style of rust-anything. FFI-wrapping Mumble C++ modules is a poor middle ground because they are Qt-entangled.

### Cited Findings
- rust-anything has no per-unit C++ support (issue #704 open), and its whole-app mode targets CLIs and HTTP servers. — [Issue #704](https://github.com/erkamyaman/rust-anything/issues/704); [README](https://github.com/erkamyaman/rust-anything)
- Cpp2Rust covers only a C++ subset, is a research tool, and showed up to a 6x slowdown on pointer-heavy code. — [PLDI 2026](https://pldi26.sigplan.org/details/pldi-2026-papers/23/Cpp2Rust-Automatic-Translation-of-C-to-Safe-Rust)
- LLM C-to-Rust translators all shipped defective translations when re-tested (11 of 11). — [arXiv:2611.23839](https://arxiv.org/abs/2611.23839)
- fish: about 14 months and about 7 core developers for 57k lines of C++ (estimate was 6 months). rav1d: more than 20 person-months vs a 7 person-month estimate for 50k lines of C, still about 5% slower. — [fish](https://fishshell.com/blog/rustport/); [rav1d](https://memorysafety.org/blog/porting-c-to-rust-for-av1); [bounty](https://www.memorysafety.org/blog/rav1d-perf-bounty/)
- Qt tooling for Rust (CXX-Qt; Qt Bridge for Rust 0.3 beta) is for writing new QObjects or QML in Rust, not for converting existing code. — [CXX-Qt](https://github.com/kdab/cxx-qt); [Qt blog](https://www.qt.io/blog/qt-bridge-for-rust-0.3-cxx-qt-compatibility-and-soundness)
- The core DSP pieces Mumble uses (Speex jitter buffer, RNNoise, Opus, Speex echo) are C libraries with Rust ports or bindings. — [AudioOutputSpeech.cpp](https://raw.githubusercontent.com/mumble-voip/mumble/master/src/mumble/AudioOutputSpeech.cpp); [AudioInput.cpp](https://raw.githubusercontent.com/mumble-voip/mumble/master/src/mumble/AudioInput.cpp); [nnnoiseless](https://docs.rs/crate/nnnoiseless); [speexdsp-rs](https://github.com/rust-av/speexdsp-rs)

### Inferences
- Effort comparison, extrapolated from the case studies and not a measured figure:
  - (a) Full translation of the Mumble client: a multi-person-year effort, mostly redesign of the Qt parts. **Not recommended.**
  - (b) FFI-wrapping selected Mumble C++ modules with cxx: weeks per module, but it imports a Qt dependency and C++ build complexity, which conflicts with the low-RAM and simple-build goals. **Not recommended**, except perhaps temporarily for one isolated, Qt-free file.
  - (c) A fresh Rust app reusing Mumble's protocol ideas, the `.proto` files and DSP crates: the DSP and codec layer is mostly glue (days to weeks). The real work is the P2P transport (NAT traversal, encryption) and the UI, which Mumble would not provide anyway because it is client-server. **Recommended.**
- Where it helps, rust-anything's C mode or an LLM agent could port small C helper code, for example speexdsp's jitter buffer to pure Rust if bindings are not wanted, with behavioral recording as the safety net. Given the re-testing paper, any LLM port needs independent golden tests.
- Mumble is BSD-3, so copying algorithms or snippets is legally fine with attribution.

### Gaps
- No source directly estimates Mumble-specific porting effort. The figures above are extrapolations from fish and rav1d.
- I found no published attempt to port the Mumble client or server to Rust via automatic translation.
