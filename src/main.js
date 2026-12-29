// UI da Galeball: barra superior, toggles persistidos (via Rust), painel opcional.
// Sem Tauri (abrir no navegador), cai para localStorage — só para desenvolvimento.
import { CURRENT_VERSION, checkForUpdate, detectPlatform } from "./update.js";
import { normalizeChatKeyConfig, describeChatKey } from "./chatkey.js";

const invoke = window.__TAURI__?.core?.invoke;

const state = { adblock: true, boost: false, low: false, panel: false, chat_key: "ambas" };
const $ = (id) => document.getElementById(id);

async function loadSettings() {
  try {
    if (invoke) Object.assign(state, await invoke("get_settings"));
    else Object.assign(state, JSON.parse(localStorage.getItem("galeball") || "{}"));
  } catch { /* mantém padrões */ }
  state.panel = false; // painel sempre começa desligado
  state.chat_key = normalizeChatKeyConfig(state.chat_key);
  render();
}
async function saveSettings() {
  try {
    if (invoke) await invoke("save_settings", { settings: state });
    else localStorage.setItem("galeball", JSON.stringify(state));
  } catch { /* configuração é conforto, nunca quebra o jogo */ }
}

function toast(msg) {
  const el = $("toast");
  el.textContent = msg;
  el.hidden = false;
  clearTimeout(toast._t);
  toast._t = setTimeout(() => (el.hidden = true), 3500);
}

function render() {
  const map = [
    ["btn-adblock", state.adblock],
    ["btn-boost", state.boost],
    ["btn-low", state.low],
    ["btn-panel", state.panel],
  ];
  for (const [id, on] of map) {
    const b = $(id);
    b.setAttribute("aria-pressed", String(on));
    const s = b.querySelector(".state");
    if (s) s.textContent = on ? "ON" : "OFF";
  }
  document.body.classList.toggle("low", state.low);
  document.body.classList.toggle("boost-on", state.boost);
  $("panel").hidden = !state.panel;
  const custom = state.chat_key.startsWith("custom:");
  $("sel-chatkey").value = custom ? "personalizada" : state.chat_key;
  const captureBtn = $("btn-chatkey-capture");
  captureBtn.hidden = !custom;
  if (custom) captureBtn.textContent = "Tecla: " + describeChatKey(state.chat_key);
}

async function applyNative() {
  if (!invoke) return;
  try {
    await invoke("set_adblock", { enabled: state.adblock });
    await invoke("set_boost", { enabled: state.boost });
    await invoke("set_chat_key", { key: state.chat_key });
  } catch (e) {
    toast("Não consegui aplicar no sistema: " + e);
  }
}

function bindToggle(id, key, after) {
  $(id).addEventListener("click", async () => {
    state[key] = !state[key];
    render();
    await saveSettings();
    if (after) await after();
  });
}
bindToggle("btn-adblock", "adblock", async () => {
  await applyNative();
  toast(state.adblock ? "Bloqueio de anúncios ligado" : "Bloqueio de anúncios desligado");
});
bindToggle("btn-boost", "boost", async () => {
  await applyNative();
  toast(state.boost ? "GAME BOOST ligado" : "GAME BOOST desligado");
});
bindToggle("btn-low", "low");
bindToggle("btn-panel", "panel", async () => (state.panel ? startPanel() : stopPanel()));

// ---------- Tecla do chat: um toque abre e fecha rapidão ----------
async function applyChatKey() {
  render();
  await saveSettings();
  if (invoke) {
    try { await invoke("set_chat_key", { key: state.chat_key }); } catch { /* vale na próxima carga */ }
  }
  toast("Chat abre e fecha rapidão com: " + describeChatKey(state.chat_key));
}
function captureChatKey() {
  toast("Aperte a tecla que vai abrir e fechar o chat rapidão (Esc cancela)");
  const onKey = async (ev) => {
    ev.preventDefault();
    ev.stopPropagation();
    if (ev.key === "Escape") {
      document.removeEventListener("keydown", onKey, true);
      render(); // volta o seletor para a configuração atual
      return;
    }
    if (ev.code === "F11") { toast("F11 é a tela cheia, aperta outra tecla"); return; }
    document.removeEventListener("keydown", onKey, true);
    state.chat_key = "custom:" + ev.code;
    await applyChatKey();
  };
  document.addEventListener("keydown", onKey, true);
}
$("sel-chatkey").addEventListener("change", async (ev) => {
  if (ev.target.value === "personalizada") { captureChatKey(); return; }
  state.chat_key = ev.target.value;
  await applyChatKey();
});
$("btn-chatkey-capture").addEventListener("click", captureChatKey);

$("btn-reload").addEventListener("click", async () => {
  if (invoke) { try { await invoke("reload_game"); } catch { /* ignore */ } }
});
$("btn-full").addEventListener("click", async () => {
  if (invoke) { try { await invoke("toggle_fullscreen"); } catch { /* ignore */ } }
});

// F11 alterna tela cheia (Esc não sai), também com o foco na barra superior.
// (Com o foco dentro do jogo, quem trata é o AcceleratorKeyPressed no Rust.)
document.addEventListener("keydown", async (ev) => {
  if (!invoke) return;
  if (ev.key === "F11") {
    ev.preventDefault();
    try { await invoke("toggle_fullscreen"); } catch { /* ignore */ }
  }
  // Esc não sai da tela cheia: só F11/botão alternam.
});

// ---------- Painel (só mede quando ligado; desligado = zero monitoramento) ----------
let panelTimer = null, rafId = null, frames = 0, lastFpsT = 0;
let pingSamples = [], pingFails = 0, pingTries = 0;

function fpsLoop(t) {
  frames++;
  if (t - lastFpsT >= 1000) {
    $("m-fps").textContent = String(Math.round((frames * 1000) / (t - lastFpsT)));
    frames = 0; lastFpsT = t;
  }
  rafId = requestAnimationFrame(fpsLoop);
}

async function measureOnce() {
  // Ping estimado: RTT de um HEAD até o site (não é o ping da sala).
  pingTries++;
  const t0 = performance.now();
  try {
    await fetch("https://www.haxball.com/", { method: "HEAD", mode: "no-cors", cache: "no-store" });
    const rtt = performance.now() - t0;
    pingSamples.push(rtt);
    if (pingSamples.length > 20) pingSamples.shift();
    const avg = pingSamples.reduce((a, b) => a + b, 0) / pingSamples.length;
    const jitter = pingSamples.length > 1
      ? pingSamples.slice(1).reduce((a, v, i) => a + Math.abs(v - pingSamples[i]), 0) / (pingSamples.length - 1)
      : 0;
    $("m-ping").textContent = Math.round(avg) + " ms";
    $("m-jitter").textContent = Math.round(jitter) + " ms";
  } catch {
    pingFails++;
  }
  $("m-loss").textContent = pingTries ? Math.round((pingFails / pingTries) * 100) + "%" : "—";
  if (invoke) {
    try {
      const m = await invoke("process_metrics");
      $("m-ram").textContent = m.ram_mb != null ? m.ram_mb.toFixed(0) + " MB" : "—";
      $("m-cpu").textContent = m.cpu_percent != null ? m.cpu_percent.toFixed(1) + "%" : "—";
    } catch { /* painel é opcional */ }
  }
}

function startPanel() {
  frames = 0; lastFpsT = performance.now();
  rafId = requestAnimationFrame(fpsLoop);
  measureOnce();
  panelTimer = setInterval(measureOnce, state.low ? 5000 : 2000);
}
function stopPanel() {
  if (rafId) cancelAnimationFrame(rafId);
  if (panelTimer) clearInterval(panelTimer);
  rafId = panelTimer = null;
}

loadSettings().then(applyNative);

// ---------- Atualização (aviso discreto, download em um clique) ----------
// Ao abrir, consulta a release mais recente do GitHub. Se houver versão
// maior, aparece o botão laranja na barra; clicar baixa o instalador/APK
// no navegador padrão. Silencioso em qualquer erro, nunca trava o jogo.
async function checkUpdate() {
  let current = CURRENT_VERSION;
  try {
    const v = await window.__TAURI__?.app?.getVersion?.();
    if (v) current = v;
  } catch { /* usa a versão embutida */ }
  const up = await checkForUpdate({
    currentVersion: current,
    platform: detectPlatform(navigator.userAgent),
  });
  if (!up) return;
  $("update-version").textContent = "v" + up.version;
  const btn = $("btn-update");
  btn.hidden = false;
  btn.onclick = async () => {
    try {
      if (invoke) await invoke("open_external", { url: up.url });
      else window.open(up.url, "_blank");
      toast("Baixando a Galeball v" + up.version + " — é só instalar por cima");
    } catch {
      toast("Não consegui abrir o download: " + up.pageUrl);
    }
  };
}
setTimeout(checkUpdate, 3000);
