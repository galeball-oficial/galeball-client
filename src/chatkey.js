// Lógica pura da tecla do chat da Galeball: UM toque abre e fecha o chat
// rapidão (sequência rápida, como dois cliques ao mesmo tempo) — não é
// toggle em dois toques. Usada pela UI, pelo script injetado (cópia
// embutida em lib.rs) e pelos testes.
//
// Configuração (string salva nas configurações / localStorage):
//   "ambas"        -> tecla ~ ^ (til/circunflexo) E Shift direito (padrão)
//   "til"          -> só a tecla ~ ^
//   "shift"        -> só o Shift direito
//   "padrao"       -> nenhuma tecla nova (só o Tab/Enter do próprio jogo)
//   "custom:<code>"-> tecla escolhida pelo jogador (KeyboardEvent.code)
//
// A tecla ~ ^ do ABNT2 é dead key: o keydown chega com key "Dead" e
// code "Quote" (posição do ' " no layout americano). Em layout americano
// o til é Shift+` e chega com key "~". O circunflexo é Shift+~^.

export const CHAT_KEY_DEFAULT = "ambas";
export const CHAT_KEY_OPTIONS = ["ambas", "til", "shift", "padrao"];

export function normalizeChatKeyConfig(value) {
  if (typeof value !== "string") return CHAT_KEY_DEFAULT;
  const v = value.trim();
  if (CHAT_KEY_OPTIONS.includes(v)) return v;
  const m = /^custom:([A-Za-z][A-Za-z0-9]*)$/.exec(v);
  if (m) return "custom:" + m[1];
  return CHAT_KEY_DEFAULT;
}

export function isTildeKey(ev) {
  if (!ev) return false;
  if (ev.key === "~" || ev.key === "^") return true;
  // Dead key do ABNT2: ~ sozinho e ^ com Shift, ambos key "Dead".
  return ev.key === "Dead" && ev.code === "Quote";
}

export function isShiftRightKey(ev) {
  if (!ev) return false;
  return ev.code === "ShiftRight" || (ev.key === "Shift" && ev.location === 2);
}

// ev: { key, code, location, repeat, ctrlKey, altKey, metaKey }
export function isChatOpenKey(ev, config) {
  if (!ev || ev.repeat) return false;
  // Combos com Ctrl/Alt/Meta são atalhos do sistema/navegador: nunca abrir.
  // Shift é permitido: o circunflexo precisa dele e o Shift direito é ele.
  if (ev.ctrlKey || ev.altKey || ev.metaKey) return false;
  const cfg = normalizeChatKeyConfig(config);
  if (cfg === "padrao") return false;
  if (cfg === "til") return isTildeKey(ev);
  if (cfg === "shift") return isShiftRightKey(ev);
  if (cfg === "ambas") return isTildeKey(ev) || isShiftRightKey(ev);
  // custom:<code>
  return ev.code === cfg.slice("custom:".length);
}

export const isChatFlashKey = isChatOpenKey;

// Um toque = abre e fecha rapidão. Sem timer: o fechamento vai numa
// microtask (0 ms de espera), ainda no mesmo frame e antes da pintura,
// mas depois que a abertura síncrona já registrou o foco no chat.
export const CHAT_FLASH_CLOSE_MS = 0;

export function scheduleChatFlashClose(callback) {
  if (typeof queueMicrotask === "function") queueMicrotask(callback);
  else Promise.resolve().then(callback);
}

// Plano da sequência para um toque na tecla do chat.
// - typing: jogador já digitando no chat/campo -> a tecla é texto, sem plano.
// - flashing: sequência anterior ainda rodando -> ignora, sem intercalar.
// Caso contrário: abrir agora e fechar após CHAT_FLASH_CLOSE_MS.
export function chatFlashPlan(state) {
  const { typing = false, flashing = false } = state || {};
  if (typing || flashing) return null;
  return { actions: ["open", "close"], closeAfterMs: CHAT_FLASH_CLOSE_MS };
}

export function describeChatKey(config) {
  const cfg = normalizeChatKeyConfig(config);
  switch (cfg) {
    case "til": return "~ ^";
    case "shift": return "Shift direito";
    case "padrao": return "Tab/Enter";
    case "ambas": return "~ ^ + Shift direito";
    default: return cfg.slice("custom:".length);
  }
}
