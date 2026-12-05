// Pencere arayüzü. Motor Rust tarafında; burası yalnızca gösterir ve komut yollar.
//
// GÜVENLİK: Kullanıcıdan gelen hiçbir metin (isimler, sohbet, oda adı) HTML olarak
// eklenmez; her şey `textContent` ile yazılır. `innerHTML` bu dosyada kullanılmaz.
// Ek olarak tauri.conf.json'daki CSP satır içi betikleri ve dış kaynakları engeller.
"use strict";

if (!window.__TAURI__) {
  // Tarayıcıda doğrudan açılırsa: motor yok, yalnızca açıklama göster.
  document.body.replaceChildren(
    Object.assign(document.createElement("p"), {
      textContent: "Bu sayfa uygulamanın içinde çalışır: droc.exe'yi başlatın.",
    }),
  );
  throw new Error("Tauri yok");
}

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);

/** Etiket ve metinle bir öğe oluşturur (metin her zaman düz metin). */
function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

// ── Sekmeler ─────────────────────────────────────────────────────────────────
let activeTab = "main";
let screen = 0;

function showTab(tab) {
  activeTab = tab;
  for (const button of document.querySelectorAll(".tab")) {
    button.classList.toggle("active", button.dataset.tab === tab);
  }
  for (const page of document.querySelectorAll(".page")) {
    const own = page.dataset.page === tab;
    const roomPage = page.id === "room";
    const lobbyPage = page.id === "lobby";
    const visible = own && (!roomPage || screen === 2) && (!lobbyPage || screen !== 2);
    page.classList.toggle("hidden", !visible);
  }
}
for (const button of document.querySelectorAll(".tab")) {
  button.addEventListener("click", () => showTab(button.dataset.tab));
}

// ── Giriş ────────────────────────────────────────────────────────────────────
$("join-target").addEventListener("input", () => {
  $("join").disabled = screen !== 0 || $("join-target").value.trim() === "";
});
$("host").addEventListener("click", () => {
  invoke("host", { room: $("room-name").value, nickname: $("nickname").value });
});
$("join").addEventListener("click", () => {
  invoke("join", {
    target: $("join-target").value,
    passphrase: $("join-pass").value,
    nickname: $("nickname").value,
  });
});

// ── Oda ──────────────────────────────────────────────────────────────────────
$("copy").addEventListener("click", async () => {
  const text = $("invite").value;
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    $("invite").select();
    document.execCommand("copy");
  }
  $("copy").textContent = "Kopyalandı";
  setTimeout(() => ($("copy").textContent = "Kopyala"), 1200);
});
$("mute").addEventListener("click", () => invoke("toggle_mute"));
$("deafen").addEventListener("click", () => invoke("toggle_deafen"));
$("leave").addEventListener("click", () => invoke("leave"));
$("chat-input").addEventListener("keydown", (event) => {
  if (event.key === "Enter" && $("chat-input").value.trim() !== "") {
    invoke("send_chat", { text: $("chat-input").value });
    $("chat-input").value = "";
  }
});

/** Kaydırıcı sürüklenirken o kişinin satırı yeniden çizilmesin. */
let dragging = null;

function peerRow(peer) {
  const row = el("div", "peer");
  row.dataset.id = peer.id;
  row.append(el("span", "dot"), el("span", "name"), el("span", "link"));
  if (!peer.me) {
    const slider = el("input");
    slider.type = "range";
    slider.min = "0";
    slider.max = "2";
    slider.step = "0.05";
    slider.title = "Ses düzeyi";
    slider.addEventListener("pointerdown", () => (dragging = peer.id));
    slider.addEventListener("pointerup", () => (dragging = null));
    slider.addEventListener("input", () => {
      invoke("set_volume", { id: peer.id, volume: Number(slider.value) });
    });
    const silence = el("button");
    silence.addEventListener("click", () => invoke("toggle_silence", { id: peer.id }));
    const handOver = el("button", "hand-over", "Devret");
    handOver.title = "Odayı bu kişi yürütsün (sen katılan olarak devam edersin)";
    handOver.addEventListener("click", () => invoke("hand_over", { id: peer.id }));
    row.append(slider, silence, handOver);
  }
  return row;
}

/** Odayı biz mi yürütüyoruz? (Diğerlerine "Devret" düğmesi gösterilir.) */
let coordinating = false;

function updatePeerRow(row, peer) {
  row.classList.toggle("speaking", peer.speaking);
  row.classList.toggle("muted", peer.muted);
  let label = peer.name + (peer.me ? " (sen)" : "") + (peer.coordinator ? "  ★ odayı yürütüyor" : "");
  if (peer.deafened) label += "  · kulaklık kapalı";
  else if (peer.muted) label += "  · mikrofon kapalı";
  if (peer.afk) label += "  · uzakta";
  row.querySelector(".name").textContent = label;
  row.querySelector(".link").textContent = peer.link;
  if (!peer.me) {
    const slider = row.querySelector("input");
    if (dragging !== peer.id) slider.value = String(peer.volume);
    row.querySelector("button").textContent = peer.volume === 0 ? "Aç" : "Sustur";
    row.querySelector(".hand-over").classList.toggle("hidden", !coordinating);
  }
}

/** Kanal listesini anahtarlı olarak günceller: var olan satırlar yeniden kullanılır. */
function renderChannels(channels) {
  const root = $("channels");
  const wanted = [];
  channels.forEach((channel, index) => {
    const key = "c" + index;
    let head = root.querySelector(`[data-key="${key}"]`);
    if (!head) {
      head = el("div", "channel");
      head.dataset.key = key;
      head.addEventListener("click", () => invoke("switch_channel", { index }));
    }
    head.replaceChildren(el("span", "", "🔊 " + channel.name));
    if (!channel.current) head.append(el("span", "join-hint", "katılmak için tıkla"));
    head.classList.toggle("current", channel.current);
    wanted.push(head);
    for (const peer of channel.members) {
      let row = root.querySelector(`.peer[data-id="${CSS.escape(peer.id)}"][data-channel="${index}"]`);
      if (!row) {
        row = peerRow(peer);
        row.dataset.channel = String(index);
      }
      updatePeerRow(row, peer);
      wanted.push(row);
    }
  });
  // Yalnızca sıra ya da içerik değiştiyse DOM'a dokun.
  const same = wanted.length === root.children.length && wanted.every((node, i) => root.children[i] === node);
  if (!same) root.replaceChildren(...wanted);
}

let lastChatKey = "";

function renderChat(lines, channelName) {
  $("chat-channel").textContent = "# " + channelName;
  const key = channelName + "|" + lines.length + "|" + (lines.length ? lines[lines.length - 1].text : "");
  if (key === lastChatKey) return;
  lastChatKey = key;
  const box = $("chat-lines");
  const atBottom = box.scrollHeight - box.scrollTop - box.clientHeight < 40;
  box.replaceChildren(
    ...lines.map((line) => {
      const node = el("div", line.notice ? "line notice" : "line");
      if (line.notice) {
        node.textContent = "· " + line.text;
      } else {
        node.append(el("span", "who", line.who + ":"), document.createTextNode(line.text));
      }
      return node;
    }),
  );
  if (atBottom) box.scrollTop = box.scrollHeight;
}

let pttKey = "";
let muteKey = "";

function render(view) {
  screen = view.screen;
  $("tab-main").textContent = screen === 2 ? "Oda" : "Bağlan";
  showTab(activeTab);

  $("status").textContent = view.status;
  $("error").textContent = view.error;
  $("host").disabled = screen !== 0;
  $("join").disabled = screen !== 0 || $("join-target").value.trim() === "";
  if (view.settingsStatus) $("s-status").textContent = view.settingsStatus;

  if (screen !== 2) return;
  coordinating = view.coordinating;
  $("room-title").textContent = view.roomTitle;
  $("invite").value = view.passphrase ? `${view.inviteCode}  ·  parola: ${view.passphrase}` : view.inviteCode;
  renderChannels(view.channels);
  renderChat(view.chat, view.chatChannel);

  $("mute").textContent = (view.muted ? "🎙 Mikrofon kapalı" : "🎙 Mikrofon açık") + (muteKey ? ` (${muteKey})` : "");
  $("mute").classList.toggle("on", view.muted);
  $("deafen").textContent = view.deafened ? "🎧 Kulaklık kapalı" : "🎧 Kulaklık açık";
  $("deafen").classList.toggle("on", view.deafened);
  const ptt = $("ptt");
  ptt.classList.toggle("active", view.pttActive);
  ptt.textContent = pttKey === ""
    ? "Mikrofon sürekli açık (sesle etkinleşir)"
    : view.pttActive ? `● Konuşuyorsun (${pttKey})` : `Konuşmak için ${pttKey} basılı tut`;
  $("link").textContent = view.linkText;
  $("voice-error").textContent = view.voiceError ? "Ses açılamadı, yalnızca yazışma: " + view.voiceError : "";
  $("net-hint").textContent = view.networkHint ? "Bağlantı ipucu: " + view.networkHint : "";
}

// ── Ayarlar ──────────────────────────────────────────────────────────────────
function showReleaseText() {
  $("s-ptt-release-text").textContent = $("s-ptt-release").value + " ms";
}
$("s-ptt-release").addEventListener("input", showReleaseText);

// Kısayol kutuları: tuşun adı yazılmaz, kutuya tıklayıp tuşa basılır. Adlar
// `hotkey::Key` ile aynıdır (KeyboardEvent.code → droc tuş adı).
const KEY_NAMES = {
  Space: "Space", Enter: "Enter", Backspace: "Backspace", CapsLock: "CapsLock",
  PageUp: "PageUp", PageDown: "PageDown", End: "End", Home: "Home",
  Insert: "Insert", Delete: "Delete", Pause: "Pause", ScrollLock: "ScrollLock",
  ArrowLeft: "Left", ArrowUp: "Up", ArrowRight: "Right", ArrowDown: "Down",
  ShiftLeft: "LShift", ShiftRight: "RShift", ControlLeft: "LCtrl", ControlRight: "RCtrl",
  AltLeft: "LAlt", AltRight: "RAlt", Backquote: "Backquote",
  NumpadMultiply: "NumpadMultiply", NumpadAdd: "NumpadAdd", NumpadSubtract: "NumpadSubtract",
  NumpadDecimal: "NumpadDecimal", NumpadDivide: "NumpadDivide",
};
const MOUSE_NAMES = { 1: "Mouse3", 3: "Mouse4", 4: "Mouse5" };

function keyName(e) {
  const code = e.code;
  if (Object.hasOwn(KEY_NAMES, code)) return KEY_NAMES[code];
  let m = /^Key([A-Z])$/.exec(code) || /^Digit([0-9])$/.exec(code);
  if (m) return m[1];
  m = /^Numpad([0-9])$/.exec(code);
  if (m) return "Numpad" + m[1];
  const fkey = (name) => {
    const f = /^F([0-9]{1,2})$/.exec(name);
    return f && Number(f[1]) >= 1 && Number(f[1]) <= 24 ? "F" + f[1] : null;
  };
  if (code) return fkey(code);
  // Bazı klavyeler ve sürücüler nadir tuşlarda (Pause, ScrollLock, F13–F24) `code`
  // alanını boş gönderir; o zaman tuşun adına bakılır. Harfler için bakılmaz: ad
  // klavye düzenine göre değişir.
  if (Object.hasOwn(KEY_NAMES, e.key) && KEY_NAMES[e.key] === e.key) return e.key;
  return fkey(e.key);
}

for (const input of document.querySelectorAll(".key-capture")) {
  input.addEventListener("keydown", (e) => {
    if (e.code === "Tab") return; // klavyeyle bir sonraki alana geçilebilsin
    e.preventDefault();
    if (e.code === "Escape") {
      input.value = "";
      return;
    }
    const name = keyName(e);
    if (name) input.value = name;
    else $("s-status").textContent = "Bu tuş kısayol olamaz, başka bir tuş seç.";
  });
  input.addEventListener("mousedown", (e) => {
    const name = MOUSE_NAMES[e.button];
    if (!name) return;
    e.preventDefault();
    input.focus();
    input.value = name;
  });
  // Yan fare tuşları tarayıcıda "geri/ileri" anlamına da gelir: kutudayken engelle.
  input.addEventListener("mouseup", (e) => {
    if (MOUSE_NAMES[e.button]) e.preventDefault();
  });
  input.addEventListener("auxclick", (e) => e.preventDefault());
}

function fillSettings(s) {
  $("nickname").value = s.nickname;
  $("s-ptt-key").value = s.pttKey;
  $("s-ptt-release").value = String(Math.min(s.pttReleaseMs, 500));
  $("s-mute-key").value = s.muteKey;
  $("s-profile").value = s.profile;
  $("s-denoise").checked = s.denoise;
  $("s-agc").checked = s.agc;
  $("s-echo").checked = s.echoCancel;
  $("s-relays").value = s.relays;
  $("s-n0").checked = s.useN0Relays;
  pttKey = s.pttKey;
  muteKey = s.muteKey;
  showReleaseText();
}

$("s-save").addEventListener("click", () => {
  const settings = {
    nickname: $("nickname").value,
    pttKey: $("s-ptt-key").value.trim(),
    pttReleaseMs: Number($("s-ptt-release").value),
    muteKey: $("s-mute-key").value.trim(),
    profile: $("s-profile").value,
    agc: $("s-agc").checked,
    echoCancel: $("s-echo").checked,
    denoise: $("s-denoise").checked,
    relays: $("s-relays").value,
    useN0Relays: $("s-n0").checked,
  };
  pttKey = settings.pttKey;
  muteKey = settings.muteKey;
  invoke("apply_settings", { settings });
});

// ── Başlangıç ────────────────────────────────────────────────────────────────
(async () => {
  fillSettings(await invoke("get_settings"));
  await listen("view", (event) => render(event.payload));
  render(await invoke("current_view"));
})();
