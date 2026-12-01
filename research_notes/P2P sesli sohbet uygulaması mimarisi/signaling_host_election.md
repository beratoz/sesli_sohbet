# Signaling, Room Discovery, Invite Flows, and Host Election/Migration for a Serverless-as-Possible P2P Voice Chat (research date: 2026-12-01)

Scope note: free-tier figures change often. Every number below carries the date it was checked (or the date the source states). Unsourced items are listed only under "Inferences" or "Gaps".

## 1. Signaling options and their cost/limits (incl. accessibility from Turkey)

### Takeaway
The cheapest robust option is either (a) zero-server signaling over public decentralized relays via trystero (Nostr by default; MQTT/BitTorrent trackers as alternatives), or (b) one tiny WebSocket "room" relay on Cloudflare Workers + Durable Objects free plan (100k requests/day; WebSocket messages count 20:1; hibernation means idle rooms cost no duration). Fly.io no longer has a free tier for new accounts, Render free instances sleep after 15 min, and Oracle Always Free was halved in June 2026 and reclaims idle VMs. Cloudflare is not blocked in Turkey, but `pages.dev` was blocked from 25 Nov 2025, so don't host the web client on a `*.pages.dev` subdomain (use a custom domain or `workers.dev`, which was not reported blocked).

### Cited Findings
**Cloudflare Workers + Durable Objects (free plan, checked 2026-12-01)**
- DO free plan limits: 100,000 requests/day; 13,000 GB-s duration/day; SQLite 5M rows read/day, 100k rows written/day; 5 GB SQL storage total. Free accounts can only use the SQLite storage backend. Limits reset 00:00 UTC. Going over a limit makes further operations of that type fail with an error (no surprise bill). — [Cloudflare DO pricing](https://developers.cloudflare.com/durable-objects/platform/pricing/)
- Incoming WebSocket messages are billed as requests at a 20:1 ratio. Idle objects eligible for hibernation are not billed for duration. SQLite storage billing started on/after 7 Jan 2026. — [Cloudflare DO pricing](https://developers.cloudflare.com/durable-objects/platform/pricing/)
- Workers Free: 100,000 Worker requests/day (shared with Pages Functions), 10 ms CPU per request; static asset requests unlimited (checked Sept 2026). — [flaviocopes free tier comparison](https://flaviocopes.com/hosting-free-tiers/)

**Other PaaS free tiers (checked Sept 2026 unless noted)**
- Render: free web services spin down after 15 minutes without traffic and take about a minute to wake; 512 MB RAM, 750 instance-hours/workspace/month. — [flaviocopes](https://flaviocopes.com/hosting-free-tiers/); another source gives a 30+ s cold start — [Render article](https://render.com/articles/platforms-with-a-real-free-tier-for-developers-in-2026)
- Fly.io: no free tier for new accounts. One source says new accounts get a 2-hour trial, and legacy free allowances apply only to old accounts. flaviocopes describes a "$5 monthly allowance" with up to 3 shared-CPU Machines. The sources conflict, so check the current pricing page. — [flaviocopes](https://flaviocopes.com/hosting-free-tiers/); [puter Fly.io alternatives](https://developer.puter.com/blog/fly-io-alternatives/)
- Deno Deploy: 1M requests, 10 CPU-hours, 150 GiB-h memory. Idle apps shut down after 20–30 s. Deno Deploy Classic (dash.deno.com) was retired 20 Jul 2026, so new projects go on console.deno.com. — [flaviocopes](https://flaviocopes.com/hosting-free-tiers/); [costbench Deno Deploy](https://costbench.com/software/cdn-edge/deno-deploy/free-plan/)
- Railway: $1 of credit/month. Vercel Hobby: 1M function invocations. Netlify: credit-based. (These serverless function platforms don't host long-lived WebSockets well; that is an inference, see below.) — [flaviocopes](https://flaviocopes.com/hosting-free-tiers/)
- Oracle Cloud Always Free: the Ampere A1 allowance was reportedly cut from 4 OCPU/24 GB to 2 OCPU/12 GB (about 15 June 2026). Idle instances (95th-percentile CPU <20% over 7 days, among other criteria) may be reclaimed. Over-limit A1 instances are disabled, then deleted after 30 days. — [Oracle Always Free docs](https://docs.oracle.com/iaas/Content/FreeTier/resourceref.htm); [InfoQ 2026-07](https://infoq.com/news/2026/07/oracle-cloud-free-tier-limits/); [Linuxiac](https://linuxiac.com/?p=214114)

**Zero-server / public infrastructure (trystero strategies)**
- trystero (v0.27.x, 2026) supports Nostr (default), MQTT, BitTorrent (WebTorrent trackers), Supabase, Firebase, a self-hosted `ws-relay`, and custom strategies. Older versions also had IPFS. Rooms are joined with `joinRoom({appId}, roomName)`; an optional `password` encrypts discovery and `maxUsers` caps occupancy. — [trystero GitHub](https://github.com/dmotz/trystero); [trystero 0.21.6 README](https://unpkg.com/trystero@0.21.6/README.md)
- Setup and bundle size (older README): Nostr none/10K, MQTT none/75K, BitTorrent none/5K, Supabase ~5 min setup/28K, Firebase ~5 min/45K, IPFS none/119K. Only Supabase and Firebase need an account. — [trystero 0.21.6 README](https://unpkg.com/trystero@0.21.6/README.md)
- Default public relays share a global `(appId, roomId)` namespace, so use a unique appId. Trickle ICE is on for Nostr/MQTT/Supabase/Firebase/ws-relay and off for BitTorrent ("offers stay self-contained for trackers"). — [trystero troubleshooting](https://github.com/dmotz/trystero/blob/main/docs/troubleshooting.md)
- Custom relays can be set with `relayUrls` (must be wss://), and `relayRedundancy` sets how many relays/trackers to use at once. — [trystero README via search](https://raw.githubusercontent.com/dmotz/trystero/main/README.md)
- No published benchmark ranks Nostr, MQTT, and torrent strategies by connect time. The old README gave them the same speed rating. — [trystero README (older)](https://unpkg.com/trystero@0.21.6/README.md)

**PeerJS cloud PeerServer**
- 0.peerjs.com is a free, donation-funded broker with no SLA. Users report silent failures after 10–20 min and delays of 6+ min; self-hosting (`peer` npm / Docker) is recommended. — [PeerJS FAQ](https://peerjs.com/client/faq); [peerjs issue #671](https://www.github.com/peers/peerjs/issues/671); [Google Groups thread](https://groups.google.com/g/peerjs/c/SiHINdZxM2E); [DEV 2026 PeerJS alternatives (3rd party)](https://dev.to/alakkadshaw/peerjs-alternatives-in-2026-free-turn-auto-reconnect-and-which-webrtc-library-to-actually-pick-14ad); [PeerServer npm](https://www.npmjs.com/package/peer)

**iroh (Rust; QUIC)**
- Discovery: DNS TXT `_iroh.<z32-id>.dns.iroh.link` (run by n0), Pkarr signed records PUT to n0's iroh-dns-server, opt-in Mainline DHT publishing of Pkarr records, and local mDNS. — [iroh docs: discovery](https://docs.iroh.computer/concepts/discovery)
- Tickets encode endpoint ID + socket addresses + relay URL. They are long and go stale when a peer changes network or relay, so address lookup by ID is more reliable. — [iroh docs: discovery](https://docs.iroh.computer/concepts/discovery)
- Relays handle hole-punch coordination and fallback proxying. The page doesn't say whether n0's public relays are free or rate-limited. — [iroh docs: discovery](https://docs.iroh.computer/concepts/discovery)

**Hyperswarm / HyperDHT (Holepunch)**
- Uses a Kademlia DHT, classifies NATs (open/consistent/random), sends multiple probe rounds, and avoids external STUN/TURN. — [Pears blog "p2p from scratch"](https://pears.com/news/p2p-from-scratch-part-1-the-internet-is-hostile/); [DEV mirror](https://dev.to/xtmntxraphaelx/p2p-from-scratch-part-1-the-internet-is-hostile-goo)

**Hole-punching success baselines (relevant to every option)**
- libp2p DCUtR, large 2025 measurement: about 70% ± 7.1% hole-punch success, given that relay reservation and address discovery succeeded; 82.9% for port-restricted cone NATs. — [arXiv 2510.27500](https://arxiv.org/html/2510.27500v1); [probelab](https://probelab.io/blog/can-libp2p-punch-through-nats/)
- trystero docs: about 10–15% of connections block direct UDP hole punching, so a TURN fallback is needed. Default STUN is Google and Cloudflare. — [trystero troubleshooting](https://github.com/dmotz/trystero/blob/main/docs/troubleshooting.md)
- Classic 2006 study: about 82% of NATs support UDP hole punching and about 64% support TCP. — [Ford et al. arXiv cs/0603074](https://arxiv.org/abs/cs/0603074)

**Turkey accessibility**
- Discord has been blocked since 9 Oct 2024 (court order) and was still blocked as of Oct 2026. Roblox's status in 2026 is conflicting (reopened June 2026 per one article, still blocked per another). — [Politikam Oct 2026](https://www.politikam.com/discord-ve-roblox-turkiyede-acildi-mi-ekim-2026-itibariyla-erisim-engeli-hala-devam-ediyor-tarih-bekleniyor); [Medyascope 2024](https://medyascope.tv/2024/10/09/discorda-erisim-engeli-iste-turkiyedeki-yasakli-diger-sosyal-medya-platformlari/)
- Cloudflare Pages (`pages.dev`) was blocked in Turkey from 25 Nov 2025 over pirated football streams, which also hit unrelated developers. — [Webtekno](https://www.webtekno.com/cloudflare-pages-erisime-kapatildi-h207978.html); [Tamindir](https://www.tamindir.com/haber/kacak-mac-yayinlari-cloudflare-pages-kapatildi_102263/)
- The 18 Nov 2025 Cloudflare global outage hit Turkey too, but it was an outage, not a block. — [Habertürk](https://www.haberturk.com/twitter-x-turkiyede-coktu-kullanicilar-erisim-saglayamiyor-twitter-coktu-mu-18-kasim-2025-3838689-teknoloji); [Cloudflare status](https://cloudflarestatus.com/incidents/l6ycpdtd74lm)

### Inferences
- Recommended layering: primary signaling is a tiny Cloudflare Worker + DO per room (fast, predictable, free). Fallback is trystero Nostr/MQTT with multiple relays (`relayRedundancy`). Last resort is manual copy-paste or an iroh-style ticket. With 2–10 people sending perhaps a few dozen signaling messages each per session, 100k requests/day (WebSocket messages counted 20:1) covers thousands of room joins a day.
- Signaling traffic is tiny, so the real infrastructure question is TURN. Roughly 10–15% of pairs (more on CGNAT mobile networks) need relaying, and that bandwidth is what costs money. A host that forwards audio (SFU-like) for peers who can't connect directly is the "serverless" way around TURN.
- Render, Deno Deploy, and Vercel are poor fits for persistent WebSocket rooms because they sleep after 15 min or 20–30 s, or are function-only. Fly.io is no longer free for new users. An Oracle VM is a viable self-hosted signaling + coturn box, but idle reclaim and capacity scarcity make it fragile.
- Don't host the web client on `*.pages.dev`. Prefer a custom domain on Workers, or GitHub Pages. If the app is a desktop app (Tauri/Electron), only the signaling endpoint domain matters.
- Firebase and Supabase work but need account setup and add a vendor dependency. Supabase Realtime's free tier pauses projects after inactivity (from memory, not verified here).

### Gaps
- No reliable source found on whether public Nostr relays (e.g., relay.damus.io, nos.lol), public MQTT brokers (broker.hivemq.com, broker.emqx.io), or WebTorrent trackers (tracker.openwebtorrent.com, tracker.webtorrent.dev) are blocked or throttled by Turkish ISPs. Recommendation: test from Türk Telekom, Turkcell, Vodafone TR, and Superonline lines.
- I didn't verify current free limits for Supabase Realtime and Firebase RTDB (concurrent connections, pausing), or n0's public iroh relay policy.
- No sourced data on Google/Cloudflare STUN reachability from Turkey (assumed OK).

## 2. Libraries and time-to-first-audio

### Takeaway
For a web or Electron/Tauri client, trystero gives the shortest path: pluggable signaling, audio streams via `addStream`, data channel "actions", and `ping()` for RTT. PeerJS's free cloud server is unreliable. simple-peer is a lower-level wrapper with no signaling. iroh and Hyperswarm suit a native Rust/Node app with their own hole punching and relays, but they don't give you WebRTC audio (you'd bring your own Opus over QUIC/UDX). No published time-to-first-audio benchmarks exist for any of these, so measure it yourself.

### Cited Findings
- trystero API: `addStream`/`onPeerStream`/`removeStream`/`replaceTrack` for media; `makeAction()` with send/onReceive/request/progress for data (strings, JSON, Blob/File, TypedArrays, auto-chunking); `getPeers()`, `room.ping(userId)` for data-channel RTT in ms; `room.onError` with `peer-connect-failed` and a `turnConfigured` flag; `turnConfig` and `iceTransportPolicy: 'relay'`. — [trystero GitHub](https://github.com/dmotz/trystero); [troubleshooting](https://github.com/dmotz/trystero/blob/main/docs/troubleshooting.md)
- trystero recommends minting short-lived TURN credentials from a serverless function rather than hardcoding them. — [troubleshooting](https://github.com/dmotz/trystero/blob/main/docs/troubleshooting.md)
- PeerJS: the cloud server only does the handshake, and the docs say it offers free TURN, but reliability reports are poor (see section 1). — [PeerJS docs](https://www.peerjs.com/docs); [PeerJS FAQ](https://peerjs.com/client/faq)
- iroh: connect by endpoint ID; relay-assisted hole punching; tickets. — [iroh docs](https://docs.iroh.computer/concepts/discovery)
- HyperDHT: no published connection-time or success-rate numbers found. — [Pears blog](https://pears.com/news/p2p-from-scratch-part-1-the-internet-is-hostile/)

### Inferences
- Expected connection timeline (engineering estimate, not sourced): signaling round trip over a warm WebSocket/DO is tens to low hundreds of ms. ICE with trickle typically connects in about 0.5–2 s for host/srflx pairs and longer if TURN is needed. Public Nostr relays add their own relay latency plus a subscription and delivery delay. BitTorrent trackers announce non-trickle, so the full ICE gathering (often 1–several s) must finish before the offer is sent, making them likely the slowest. Treat these figures as hypotheses to benchmark.
- To cut time-to-first-audio: keep the signaling WebSocket open while the app runs, pre-request mic permission, use trickle ICE, pre-create the RTCPeerConnection, and start the Opus track as soon as `connected`.
- libp2p (js-libp2p with WebRTC/Kademlia/rendezvous) is the heaviest option. For a 2–10 person friends app it adds complexity without clear benefit over trystero + a DO.

### Gaps
- No measured time-to-first-audio for trystero strategies, PeerJS, iroh, or Hyperswarm was found. Needs a test harness (timestamp from `joinRoom` to the first `ontrack` with audio energy).
- simple-peer maintenance status in 2026 and IPFS pubsub status were not checked (IPFS appears dropped from current trystero docs).

## 3. Invite UX: codes, links, deep links, QR

### Takeaway
Use one room identifier with three surfaces: a short human code (e.g., 6–8 chars from an unambiguous alphabet), a web link `https://app.example/r/CODE` that opens the desktop app via a custom scheme or falls back to the web client, and a QR of the same link. The code maps to a namespaced room key (appId + code) on the signaling layer. Long iroh/serverless-webrtc style tickets are fallbacks only, because they go stale.

### Cited Findings
- trystero `getSelf()` returns a shareable roomId (example form `quiz-night~9fX2kLm...`). Room names live in a global namespace per appId, and a room `password` encrypts discovery. — [trystero GitHub](https://github.com/dmotz/trystero); [troubleshooting](https://github.com/dmotz/trystero/blob/main/docs/troubleshooting.md)
- iroh tickets bundle ID + addresses + relay URL, but they are long and expire on network change. — [iroh docs](https://docs.iroh.computer/concepts/discovery)
- Unity Relay join codes are tied to an allocation and are terminated when the host disconnects (can't be reused). — [Unity Netcode host migration](https://docs.unity3d.com/Packages/com.unity.netcode@1.9/manual/host-migration/lobby-relay-integration.html)

### Inferences
- Make the room code independent of the current host (a lesson from Unity, where the join code dies with the host's relay allocation). Then host migration never invalidates the invite.
- Short codes collide on shared public relays, so prefix with a unique appId and add entropy (e.g., 8 chars of base32 Crockford ≈ 40 bits). Since security isn't a priority, the code is the access control.
- Deep links: register `myapp://join/CODE` (Tauri/Electron support custom protocols). An https landing page tries the scheme and offers the web client or download otherwise. Links paste cleanly into WhatsApp/Telegram, which are the likely invite channels in Turkey.

### Gaps
- No sources fetched for how specific games (Among Us, Fall Guys, Valorant party codes) format lobby codes or set their lengths. Design guidance above is inference.

## 4. Host role design, election, failure detection, migration

### Takeaway
Keep the host thin. It is the authority for room metadata (member list, display names, mute/deafen flags, join order, chat sequence numbers) and optionally an audio forwarder for peers who can't connect directly. Media runs mesh peer-to-peer wherever possible, so audio keeps flowing when the host dies. Use a deterministic election everyone can compute locally from replicated state: the lowest join sequence number among alive members (Photon's "lowest actor number"), optionally overridden by a "preferred host" score. Detect failure with about 1 s heartbeats over the data channel and declare death after about 3–5 missed beats, with a SWIM-style "suspect" phase and indirect confirmation to avoid false positives. Break ties and split brain with (epoch/term, joinSeq, peerId) ordering.

### Cited Findings
- Photon PUN 2: when the Master Client disconnects, the server assigns the active actor with the lowest actor number. `OnMasterClientSwitched` fires everywhere, and `SetMasterClient()` can override. Photon does not resend events meant for the old master, so devs should broadcast state to all so the new master already has it. — [Photon PUN2 host migration](https://doc.photonengine.com/pun/v2/gameplay/hostmigration)
- Photon forum workaround: store a preferred actor number in room properties and fall back to lowest number if that player is offline. — [Photon forum](https://forum.photonengine.com/discussion/comment/39254/)
- Steam lobbies: if the owner leaves, Steam transfers ownership to another member; only the owner can call SetLobbyOwner (third-party wrapper docs, not Valve's). — [GMEXT-Steamworks wiki](https://github.com/YoYoGames/GMEXT-Steamworks/wiki/Lobbies); [Facepunch.Steamworks](https://wiki.facepunch.com/steamworks/Data.Lobby.Owner)
- PlayFab Lobby "automatic" ownership policy: another connected member becomes owner when the owner leaves or disconnects. — [PlayFab ownership changes](https://learn.microsoft.com/en-us/gaming/playfab/features/multiplayer/lobby/ownership-changes)
- Unity Netcode for Entities host migration: the host periodically uploads state snapshots to Lobby (each overwrites the last). When the host drops (relay timeout 10 s, or lobby host election delay, default 120 s and minimum 5 s), Lobby notifies clients, one becomes host, gets a new Relay allocation, and updates lobby data. The old join code dies. For Netcode for GameObjects, Unity points to Distributed Authority (no single server; each client owns part of the simulation). Community threads call the lobby-based switch laggy. — [Unity NfE host migration](https://docs.unity3d.com/Packages/com.unity.netcode@1.9/manual/host-migration/lobby-relay-integration.html); [Unity MPS session host migration](https://docs.unity.com/en-us/mps-sdk/session-host-migration); [Unity discussions](https://discussions.unity.com/t/host-migration-in-multiplayer-game-which-uses-lobby-relay-and-netcode-for-gameobjects/923073)
- SWIM (Das, Gupta, Motivala 2002): randomized periodic probing with indirect probes, membership changes piggybacked on pings (gossip), and a suspicion state before declaring failure, trading detection latency for fewer false positives. — [SWIM paper PDF](https://courses.grainger.illinois.edu/cs425/fa2022/dsn02-SWIM.pdf); [Wikipedia SWIM](https://en.wikipedia.org/wiki/SWIM_Protocol)
- Lifeguard (HashiCorp): slow message processing causes SWIM false positives. A dynamic suspicion timeout that shrinks as independent suspicions arrive cut false positives by more than 50x, with modest extra latency. — [Lifeguard arXiv 1707.00788](https://arxiv.org/pdf/1707.00788)

### Inferences
**Host responsibilities (recommended)**
- Host does: assign join sequence numbers; keep the canonical member list and per-member state (muted, deafened, speaking hint, name, avatar); order chat messages (or let peers use Lamport clocks); admit or kick; relay signaling for newcomers once in-room (so later joiners only need the external signaling for first contact); optionally forward audio (SFU-lite, no mixing) for peers lacking direct paths; publish a `roomState{epoch, hostId, members[], version}` snapshot.
- Peers do: direct mesh audio to every other peer (fine for ≤10 people at Opus ~24–32 kbps each, about 9 × 32 kbps ≈ 0.3 Mbps upload at 10 people); their own mute (applied locally to their track and announced); chat and presence broadcast directly too, so the host is a sequencer, not a single point of failure.
- Mixing on the host is unnecessary at this scale and adds latency and CPU cost.

**Election algorithm for 2–10 peers**
- Use a deterministic successor list: every peer holds the replicated member list ordered by (joinSeq). When the host is declared dead, the alive member with the smallest joinSeq becomes host and bumps `epoch` (term) by 1. No voting rounds are needed because the decision is computed locally, which is Photon's rule without a server.
- Bully algorithm is equivalent in result (highest/lowest ID wins) but needs extra message rounds; with full mesh and replicated state, deterministic selection is simpler. Full Raft is overkill (no replicated log needed; state is small and soft).
- Optional "best host" override: weight candidates by a score (see section 5) and pick the highest-scoring alive member, with joinSeq as tie-break. Only re-elect on host failure or a large score gap (hysteresis), so the room doesn't flap.

**Failure detection parameters**
- Heartbeat every 1 s over the data channel (the RTCDataChannel / WebRTC connection state also helps: `iceConnectionState` → `disconnected` is often transient, `failed` is definitive).
- Suspect after about 3 s without a heartbeat. Ask 1–2 other peers whether they still hear the host (SWIM indirect probe). Declare dead at about 5 s if nobody does. This avoids electing a new host when only one link is broken.
- Lifeguard-style: if several peers independently suspect the host, shorten the timeout. A lone suspicion means wait longer.

**Split brain and simultaneous joins**
- Every host claim carries (epoch, hostId). Rule: higher epoch wins; on equal epoch, lower joinSeq (then lower peerId) wins; the loser steps down and adopts the winner's state.
- Simultaneous room creation (two people join an empty room at once): both announce `hello{peerId, ts}` on signaling, and the lower (ts, peerId) becomes host with joinSeq 0. Partitions heal by the epoch rule above.
- Signaling fallback: when a Durable Object is used, it can act as a tiebreaker or lease holder ("host lease" with a TTL), giving near-certain single-host semantics for free.

**State transfer on migration**
- Because all peers receive every `roomState` delta (Photon's advice: send to all), the new host already has the state and just increments the epoch and rebroadcasts a full snapshot. Peers reconcile by version number. No snapshot upload to a server is needed, unlike Unity Lobby.

### Gaps
- Valve's official Steamworks documentation on automatic owner transfer wasn't retrieved (only wrappers). Unreal Engine's host migration (none built in; typically custom/EOS) wasn't researched.
- No sources found on voice-specific systems' host-migration designs (e.g., Mumble has no P2P host; Discord uses SFUs). Exact SWIM paper timeout constants weren't extracted.

## 5. "Best connection" host selection vs first joiner

### Takeaway
Start with first joiner (zero setup latency), then optionally hand over to a better candidate after about 10–30 s of measurements: open or cone NAT (has direct links to everyone), lowest mean RTT to all members, high upload bandwidth, wired, and desktop over laptop on battery. Only hosts that forward audio need high upload. If the host is metadata-only, RTT and reachability matter most.

### Cited Findings
- trystero `room.ping(userId)` gives live data-channel RTT in ms. — [trystero troubleshooting](https://github.com/dmotz/trystero/blob/main/docs/troubleshooting.md)
- Photon users asked how to make the lowest-lag client master. The suggested approach is a custom preferred-master property plus `SetMasterClient`. — [Photon forum "lowest lag"](https://forum.photonengine.com/discussion/comment/39254/); [Photon PUN2 docs](https://doc.photonengine.com/pun/v2/gameplay/hostmigration)
- Hole-punching success depends on NAT type (82.9% for port-restricted cone in the libp2p study), so NAT type is a meaningful reachability signal. — [probelab](https://probelab.io/blog/can-libp2p-punch-through-nats/)

### Inferences
- Score formula (example): `score = 100·(directLinks/(n-1)) − 0.5·meanRTTms + 10·min(uploadMbps,10) + 5·isWired`. Gather inputs from: ping() RTTs; the ICE selected candidate pair types from `getStats()` (host/srflx = direct, relay = via TURN); a short upload probe over the data channel; and the reported OS power state.
- Share scores inside heartbeats; everyone computes the same ranking. Handover only if the best score beats the current host by more than X% for more than 30 s (hysteresis).
- If the host forwards audio for "unreachable pairs", choose a host with direct links to both sides. This is effectively a self-hosted TURN replacement.

### Gaps
- No empirical study found comparing host-selection heuristics for small P2P voice groups.

## 6. Reconnection behavior and keeping audio during host switch

### Takeaway
If audio is full-mesh and independent of the host, a host failure only affects metadata, and audio between the remaining peers keeps flowing. On transient network changes, use `restartIce()`; existing media keeps going while ICE re-gathers. Renegotiation messages need a signaling path. When the in-room mesh is still up, peers can exchange the ICE-restart offer/answer over an existing data channel (to the peer or via another peer) without the external signaling server.

### Cited Findings
- `RTCPeerConnection.restartIce()`: regathers candidates with new credentials on both ends; existing media continues uninterrupted during the restart; fires `negotiationneeded`, and the next `createOffer()` performs an ICE restart; it retries until done if negotiation is interrupted. The MDN example triggers it on `iceConnectionState === 'failed'`. — [MDN restartIce](https://developer.mozilla.org/en-US/docs/Web/API/RTCPeerConnection/restartIce)
- Unity: the old host remains a regular player after migration; relay codes die with the host (an anti-pattern to avoid). — [Unity MPS host migration](https://docs.unity.com/en-us/mps-sdk/session-host-migration)

### Inferences
- Recommended state machine per peer link: `connected` → (`disconnected` for >2–3 s) → call `restartIce()` and send the offer over any surviving channel (direct DC, a relaying peer, or external signaling) → if still `failed` after about 10 s, fall back to routing via the host's audio forwarding or TURN → if all fail, drop the peer from the mesh and mark them "reconnecting" in the UI.
- When the host changes, no media renegotiation is needed in pure mesh. Only peers that were being audio-forwarded by the old host must switch to the new forwarder. Prewarm a backup path to the deterministic successor so that switch is fast.
- A rejoining peer (app restart) uses the room code to reach external signaling, gets the current host from the DO or from any member, and receives a fresh snapshot.

### Gaps
- No sourced measurements of ICE restart duration in browsers, or of audio gap length during a network switch (Wi-Fi to 4G).

## 7. Text chat, presence, small file sharing over the data channel

### Takeaway
Use the same mesh data channels. trystero `makeAction` already handles JSON messages and chunked Blob/File transfer with progress. Presence (speaking, mute, typing) piggybacks on heartbeats. Chat history lives on peers; there's no server persistence.

### Cited Findings
- trystero actions support strings/JSON/Blob/File/TypedArray payloads with automatic chunking and `onReceiveProgress`, plus request/response helpers. — [trystero GitHub](https://github.com/dmotz/trystero)
- SWIM piggybacks membership updates on liveness pings, so the same idea works for presence. — [Wikipedia SWIM](https://en.wikipedia.org/wiki/SWIM_Protocol)

### Inferences
- Message envelope: `{type, roomEpoch, senderId, lamport, msgId, body}`. Dedupe on msgId and order by (lamport, senderId), so chat works even during a host change. The host can assign canonical sequence numbers when present.
- Late joiners request the last N messages from the host (or any peer) via a `request` action. Files go peer to peer, ideally under 50–100 MB, sent only to requesting peers to save the sender's upload.
- Use separate data-channel labels or priorities so a file transfer can't delay heartbeats and break failure detection (e.g., an unordered/unreliable channel for heartbeats and presence, a reliable channel for chat and files).

### Gaps
- trystero's internal data-channel configuration (ordered/reliable, one vs multiple channels) wasn't verified, so whether heartbeats can be separated from bulk transfer in trystero is unconfirmed.
